// A repeated pool-start/end lookup in the same guest pool skips the pool lock (vk_memory.cpp guest_span_covers, cut): the
// locked lookup was ~8% of replay time. A span is reused only inside its generation.
#include "check.h"
#include "source_text.h"
#include "std_all.h"
#include "gpu/render/rx_nvn.h"
#include "cut/guest_span_covers.inc"

TEST_CASE("a pool span is reused only inside its generation") {
    CHECK(guest_span_covers(150, 100, 200, 4, 4));
    CHECK(guest_span_covers(100, 100, 200, 4, 4));
    CHECK(!guest_span_covers(200, 100, 200, 4, 4));
    CHECK(!guest_span_covers(150, 100, 200, 4, 5));
    CHECK(!guest_span_covers(150, 200, 100, 4, 4));
    CHECK(!guest_span_covers(150, 100, 100, 1, 1));
}

TEST_CASE("the lookups ask the span cache before the lock; a refresh drops it") {
    const std::string src = read_repo_file("gpu/vk/vk_memory.cpp");
    const std::string body = src_block(src, "nvn_pool_bounds gpu_pool_bounds(");
    CHECK(src_at(body, "guest_span_cached(") < src_at(body, "std::lock_guard lk(pools_mu);"));
    for (const char* fn : {"uint64_t gpu_pool_end(", "uint64_t gpu_pool_start("})
        CHECK(src_block(src, fn).find("gpu_pool_bounds(") != std::string::npos);
    const std::string sync = src_block(src, "void memory_sync(");
    CHECK(sync.substr(src_at(sync, "guest_pools.swap(next);"), 200).find("guest_pools_gen") != std::string::npos);
}

namespace {
using PointerEntry = nvn_bank_range;
constexpr uint32_t kPointerEntries = 3;
struct NvnState { nvn_p_bind_buf ssbo[8][16]{}; uint64_t bind_gen = 0; };
struct Pool { uint64_t lo, hi; };
constexpr uint64_t base = 1ull << 34, span = 128ull << 20;
Pool imported{base + 3 * span, base + 3 * span + 4096};
std::atomic<uint64_t> guest_pools_gen{1};
std::mutex pools_mu;
unsigned probes, locked, reads;
std::array<std::pair<uint64_t, uint64_t>, 16> requests;
bool game_pool_of(uint64_t gpu, uint64_t& lo, uint64_t& hi) {
    ++locked;
    if (gpu < base || gpu >= base + 3 * span) return false;
    lo = gpu & ~(span - 1);
    hi = lo + span;
    return true;
}
const Pool* pool_of(uint64_t gpu, uint64_t) {
    return gpu >= imported.lo && gpu < imported.hi ? &imported : nullptr;
}
#include "cut/guest_span_lookup.inc"
struct { struct { struct { uint32_t maxStorageBufferRange = UINT32_MAX; } limits; } props; } dev;
uint64_t translate(uint64_t v) { return v == base + 8 ? 0 : v; }
struct Host { uint64_t (*gpu_guest)(uint64_t) = translate; } backing, *host = &backing;
uint64_t captured[16][32];
bool memory_read_as_submitted(uint64_t addr, void* dst, uint64_t n) {
    requests.at(reads++) = {addr, n};
    if (addr < 1 || addr > 16 || n > sizeof captured[0]) return false;
    std::memcpy(dst, captured[addr - 1], n);
    return true;
}
#ifdef LS_NVN_PARITY
extern "C" nvn_pointer_table_fn hos_nvn_replay_pointer_table;
bool rust = true;
nvn_pointer_table_fn* transfer_pointer_table() { return rust ? hos_nvn_replay_pointer_table : nullptr; }
#else
nvn_pointer_table_fn* transfer_pointer_table() { return nullptr; }
#endif
#include "cut/bank_pointer_table.inc"

TEST_CASE("pointer slots keep whole guest pools, ordered imports and the 32 candidate limit") {
    NvnState s{};
    ++guest_pools_gen;
    for (int stage : {5, 6, 7}) {
        s.ssbo[stage][0] = {stage, 0, 1, 256};
        s.ssbo[stage][1] = {stage, 1, 2, 8};
        for (int i = 0; i < 32; ++i) captured[0][i] = imported.lo + 4 * (31 - i);
        captured[1][0] = base + 16; // beyond the cap, even though it sorts first
        probes = locked = reads = 0;
        const auto* table = pointer_table(s, stage);
        REQUIRE(table[0].addr == imported.lo);
        CHECK(table[0].size == 4096);
        CHECK(table[1].size == 0);
        CHECK(table[2].size == 0);
        CHECK(reads == 2);
        CHECK(probes == (transfer_pointer_table() ? 32u : 64u));
        CHECK(locked == probes);
        CHECK(pointer_table(s, stage) == table);
        CHECK(reads == 2);

        captured[0][0] = base + 2 * span + 8;
        captured[0][1] = base + span + 12;
        captured[0][2] = base + 24;
        captured[0][3] = base + 32;
        ++s.bind_gen;
        ++guest_pools_gen;
        probes = locked = reads = 0;
        table = pointer_table(s, stage);
        for (int i = 0; i < 3; ++i) {
            CHECK(table[i].addr == base + i * span);
            CHECK(table[i].size == span);
        }
        CHECK(probes == (transfer_pointer_table() ? 4u : 8u));
        CHECK(locked == 3);
    }
}

TEST_CASE("the pool cache reloads after a refresh and never caches imports") {
    ++guest_pools_gen;
    locked = 0;
    CHECK(gpu_pool_start(base + 4) == base);
    CHECK(gpu_pool_end(base + 8) == base + span);
    CHECK(locked == 1);
    ++guest_pools_gen;
    CHECK(gpu_pool_bounds(base).hi == base + span);
    CHECK(locked == 2);
    CHECK(gpu_pool_bounds(imported.lo).lo == imported.lo);
    CHECK(gpu_pool_bounds(imported.hi - 1).hi == imported.hi);
    CHECK(gpu_pool_bounds(imported.hi).hi == 0);
    CHECK(locked == 5);
}

TEST_CASE("graphics pointers split at 64 MiB, trim the suffix and reject bound or unmapped words") {
    NvnState s{};
    s.bind_gen = 20;
    auto& slots = s.ssbo[0];
    slots[0] = {0, 0, 1, 103};
    slots[1] = {0, 1, 2, 7};
    slots[2] = {0, 2, 3, 257};
    slots[3] = {0, 3, base + 12, 260};
    slots[4] = {0, 4, 17, 24};
    const uint64_t start = base + 272, split = start + (64ull << 20);
    const uint64_t words[] = {base + 8, base + 12, base + 268, base + 5, base - 4, 1ull << 40,
                              split, start, split - 4, start, imported.hi - 4, 12};
    std::memcpy(captured[0], words, sizeof words);
    reads = probes = 0;
    const auto* table = pointer_table(s, 0);
    CHECK(reads == 3);
    CHECK((requests[0] == std::pair<uint64_t, uint64_t>{1, 96}));
    CHECK((requests[1] == std::pair<uint64_t, uint64_t>{2, 0}));
    CHECK((requests[2] == std::pair<uint64_t, uint64_t>{17, 24}));
    CHECK(probes == 4); // no pool for base - 4
    CHECK(table[0].addr == start);
    CHECK(table[0].size == (65ull << 20) - 4);
    CHECK(table[1].addr == split);
    CHECK(table[1].size == (1ull << 20));
    CHECK(table[2].addr == imported.hi - 4);
    CHECK(table[2].size == 4);
}

#ifdef LS_NVN_PARITY
TEST_CASE("the two decoders agree on table bytes and submitted reads for mixed bindings") {
    NvnState s{};
    s.bind_gen = 100;
    uint32_t seed = 0x7d1b;
    auto next = [&] { return seed = seed * 1664525u + 1013904223u; };
    for (int i = 0; i < 2048; ++i) {
        const int stage = i % 8;
        const uint32_t limits[] = {0, 255, 256, 511, UINT32_MAX, next()};
        dev.props.limits.maxStorageBufferRange = limits[i % 6];
        for (int j = 0; j < 16; ++j) {
            s.ssbo[stage][j] = {stage, j, uint64_t(j + 1), next() % 310};
            for (auto& v : captured[j]) {
                const uint64_t candidates[] = {next(), base + (next() & 0x1fffffff),
                    imported.lo + (next() & 4092), base + (next() & 0x0ffffffc), (1ull << 40) + next(), base + 8};
                v = candidates[next() % 6];
            }
        }
        auto run = [&](bool use_rust) {
            rust = use_rust;
            ++s.bind_gen;
            reads = 0;
            requests.fill({});
            nvn_pointer_table out;
            std::memcpy(out.entries, pointer_table(s, stage), sizeof out.entries);
            return out;
        };
        const auto cpp = run(false);
        const auto expected = requests;
        const auto actual = run(true);
        CHECK(expected == requests);
        CHECK(std::memcmp(&cpp, &actual, sizeof cpp) == 0);
    }
    dev.props.limits.maxStorageBufferRange = UINT32_MAX;
}
#endif
} // namespace
