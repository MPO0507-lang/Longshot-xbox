// Compare c0 and c2 uploads against the scalar reader, including uniform_range's cache.
#include "check.h"
#include "std_all.h"
#include "gpu/render/rx_nvn.h"

namespace {
using VkBuffer = unsigned;
constexpr VkBuffer VK_NULL_HANDLE = 0;
struct Program;
#include "cut/bank_cache.inc"

constexpr int kNvnStages = 8;
struct NvnState {
    nvn_p_bind_buf ubo[kNvnStages][16]{}, ssbo[kNvnStages][16]{};
    uint8_t cs_push[1024]{};
    uint32_t cs_push_n{};
    uint64_t tex[kNvnStages][128]{}, img[kNvnStages][32]{}, samp[kNvnStages][128]{};
    uint64_t tex_gen[kNvnStages]{}, ssbo_gen[kNvnStages]{}, bind_gen{};
    uint32_t grid[3]{};
};
#ifdef LS_NVN_PARITY
extern "C" nvn_control_layout_fn hos_nvn_replay_control_layout;
nvn_control_layout_fn* transfer_control_layout() { return hos_nvn_replay_control_layout; }
#else
nvn_control_layout_fn* transfer_control_layout() { return nullptr; }
#endif
#include "cut/bank_layout.inc"
unsigned cpp_bytes, layouts, pointers, fills;
unsigned bank_words, bank_ranges;
CsLayout layout;
CsLayout cs_layout(const NvnState&) { ++layouts; return layout; }
using PointerEntry = nvn_bank_range;
constexpr uint32_t kPointerTable = 0x880, kPointerEntries = 3;
const PointerEntry* pointer_table(const NvnState& s, int stage) {
    static PointerEntry entries[] = {{0, 0x100000004ull}, {8, 24}, {0x1234567887654321ull, 256}};
    REQUIRE((stage == 5 || stage == 6 || stage == 7));
    entries[0].addr = 0x211223344ull + s.ubo[stage][0].addr;
    ++pointers;
    return entries;
}
#ifdef LS_NVN_PARITY
extern "C" nvn_handle_bank_fn hos_nvn_replay_handle_bank;
extern "C" nvn_handle_pair_fn hos_nvn_replay_handle_pair;
extern "C" nvn_constant_bank_fn hos_nvn_replay_constant_bank;
extern "C" nvn_bank_word_fn hos_nvn_replay_bank_word;
extern "C" nvn_bank_range_fn hos_nvn_replay_bank_range;
nvn_bank_range_fn* transfer_bank_range() { return hos_nvn_replay_bank_range; }
nvn_bank_word_fn* transfer_bank_word() { return hos_nvn_replay_bank_word; }
nvn_constant_bank_fn* transfer_constant_bank() { return hos_nvn_replay_constant_bank; }
nvn_handle_bank_fn* transfer_handle_bank() { return hos_nvn_replay_handle_bank; }
#else
nvn_constant_bank_fn* transfer_constant_bank() { return nullptr; }
nvn_bank_word_fn* transfer_bank_word() { return nullptr; }
nvn_bank_range_fn* transfer_bank_range() { return nullptr; }
nvn_handle_bank_fn* transfer_handle_bank() { return nullptr; }
#endif
#include "cut/tdm_bank.inc"
#include "cut/bank_texture_fill.inc"

using u32 = uint32_t;
namespace Shader { enum class Stage { Graphics, Compute }; }
struct PointerEnv {
    const NvnState& s;
    struct Code { int stage; std::vector<uint8_t> c1; } nvn;
    Shader::Stage stage;
    struct Tokens { u32 lo, hi; };
    const Tokens* forced = nullptr;
    bool seed = false;
    bool has_seed_cs_control() const { return seed; }
    bool seed_cs_buffer_word(u32 offset) const { return offset == 0x40; }
    std::unordered_map<uint64_t, bool> pointer_answers;
    struct Host {
        unsigned reads = 0, checks = 0;
        uint64_t last = 0;
        void gpu_read(uint64_t a, void* dst, uint64_t n) {
            ++reads;
            REQUIRE(n == 4);
            const uint32_t value = a == 0x5000 ? 0x100u : 7u;
            std::memcpy(dst, &value, 4);
        }
        bool gpu_guest(uint64_t value) {
            ++checks;
            last = value;
            return value != 8;
        }
    } memory;
    Host* host = &memory;
    uint64_t gpu_pool_end(uint64_t value) const { return value == 12 ? value : value + 1; }
    PointerEnv(const NvnState& state, int ns) : s(state), nvn{ns, {}},
        stage(ns == 5 ? Shader::Stage::Compute : Shader::Stage::Graphics) {}
#include "cut/bank_pointer.inc"
};

struct Stage { int nvn_stage; };
struct Range { VkBuffer buf; uint64_t at, size; };
struct Recording { VkBuffer stream = 1; uint8_t mapped[0x3000]{}; uint64_t used = 0; };
int desc_reuse_level() { return 1; }
bool env_on(const char*) { return false; }
#define FINE_N(...) ((void)0)
#define logf(...) ((void)0)
Range range(Recording* cur, BankCache& c, const NvnState& s, uint32_t n, uint32_t index = 2, int stage = 0) {
    constexpr uint32_t align = 16;
    const Stage st{stage};
    const Range bi{};
    auto stream_alloc = [&](uint32_t len, uint32_t) {
        const auto at = cur->used;
        if (at + len > sizeof(cur->mapped)) return UINT64_MAX;
        cur->used += len;
        return at;
    };
#include "cut/bank_cache_range.inc"
}
#undef logf
#undef FINE_N
}

static void check_bank(int bank, int stage, const NvnState& s) {
    constexpr uint32_t size = 0xA00;
    uint8_t expected[size]{};
    const bool uses_pointers = stage == 6 || stage == 7 || (stage == 5 && layout.end() <= kPointerTable);
    for (uint32_t off = 0; off < size; off += 4) {
        const auto word = driver_bank_word(s, bank, stage, off);
        pointers = layouts = 0;
        CHECK(shader_bank_word(s, bank, stage, off) == word);
#ifdef LS_NVN_PARITY
        if (bank == 2 && stage >= 0 && stage < kNvnStages) {
            const auto other = (off + 0x400) % size;
            const auto left = (off / 4) % 32, right = 31 - left;
            const auto second = driver_bank_word(s, 2, stage, other);
            const auto pair = hos_nvn_replay_handle_pair(s.tex[stage], s.img[stage], s.samp[stage], off, other, left, right);
            CHECK(pair == ((word << left) | (second << right)));
        }
#endif
        CHECK(layouts == unsigned(bank == 0 && stage == 5));
        CHECK(pointers == unsigned(bank == 0 && uses_pointers && off >= kPointerTable && off < kPointerTable + 48));
        std::memcpy(expected + off, &word, 4);
    }
    layouts = pointers = 0;
    for (uint32_t off : {1u, 3u, 0x881u, size, UINT32_MAX - 3, UINT32_MAX})
        CHECK(shader_bank_word(s, bank, stage, off) == 0);
    CHECK((!layouts && !pointers));
    if (bank == 0) {
        for (auto off : {4u, 0x884u, size, UINT32_MAX - 15}) {
            nvn_bank_range slot{11, 22};
            CHECK_FALSE(try_shader_bank_range(s, stage, off, slot));
            CHECK((slot.addr == 11 && slot.size == 22));
        }
        CHECK((!layouts && !pointers));
        for (uint32_t off = 0; off < size; off += 4) {
            const uint64_t addr = driver_bank_word(s, 0, stage, off) | uint64_t{driver_bank_word(s, 0, stage, off + 4)} << 32;
            const auto len = driver_bank_word(s, 0, stage, off + 8);
            layouts = pointers = 0;
            const auto actual = shader_bank_range(s, stage, off);
            CHECK(actual.addr == addr);
            CHECK(actual.size == len);
            if ((off & 15) == 0) {
                const auto reads = transfer_bank_range() ? 1u : 3u;
                CHECK(layouts == (stage == 5 ? reads : 0));
                CHECK(pointers == (uses_pointers && off >= kPointerTable && off < kPointerTable + 48 ? reads : 0));
            }
        }
    }
    uint8_t full[size];
    layouts = pointers = 0;
    driver_bank(s, bank, stage, full);
    CHECK(std::memcmp(expected, full, size) == 0);
    CHECK(layouts == unsigned(bank == 0 && stage == 5));
    CHECK(pointers == unsigned(bank == 0 && uses_pointers));
    for (uint32_t n = 0; n <= size; ++n) {
        INFO("bank " << bank << " stage " << stage << " bytes " << n);
        uint8_t actual[size + 2];
        std::memset(actual, 0xa5, sizeof actual);
        cpp_bytes = layouts = pointers = 0;
        driver_bank_fill(s, bank, stage, actual + 1, n);
        CHECK(actual[0] == 0xa5);
        CHECK(actual[n + 1] == 0xa5);
        CHECK(std::memcmp(expected, actual + 1, n & ~3u) == 0);
        for (auto i = n & ~3u; i < n; ++i) CHECK(actual[1 + i] == 0);
        CHECK(layouts == unsigned(bank == 0 && stage == 5));
        CHECK(pointers == unsigned(bank == 0 && uses_pointers && n > kPointerTable));
        if (n == size && bank == 2 && stage == 0) CHECK(cpp_bytes == (transfer_handle_bank() ? 0u : size + 297 * 4));
        if (n == size && bank == 0 && stage == 5 && layout.push == 96)
            CHECK(cpp_bytes == (transfer_constant_bank() ? 0u : size + 12 + 96 + 5 * 12 + 5 * 4 + 3 * 12));
    }
}

TEST_CASE("shader pointer classification resolves aligned c0 once, preserving seed and scalar cases") {
    NvnState s{};
    layout = {};
    unsigned old_calls = 0, new_calls = 0;
    for (int stage = 0; stage < kNvnStages; ++stage) {
        PointerEnv env(s, stage);
        for (unsigned i = 0; i < 16; ++i) {
            s.ssbo[stage][i].addr = i < 4 ? i * 4 : 0x1212340000ull + 3u * i;
            s.ssbo[stage][i].size = i * 4;
        }
        const auto check = [&](uint32_t off) {
            bank_words = bank_ranges = 0;
            const auto v = env.ReadCbufValue(0, off) | (uint64_t)env.ReadCbufValue(0, off + 4) << 32;
            const bool aligned = !(off & 15u) && off < 0xa00 && stage != 5;
            if (aligned) old_calls += bank_words;
            const bool asked = v && !(v & 3);
            const bool expected = asked && v != 8 && v != 12;
            bank_words = bank_ranges = pointers = layouts = 0;
            env.memory = {};
            CHECK(env.IsCbufStorageBufferPointer(0, off) == expected);
            if (aligned) new_calls += bank_words + bank_ranges;
            const bool captured = aligned && transfer_bank_range();
            CHECK(bank_ranges == unsigned(captured));
            CHECK(bank_words == (captured ? 0u : 2u));
            CHECK(env.memory.checks == unsigned(asked));
            if (asked) CHECK(env.memory.last == v);
            if (off == kPointerTable && stage >= 5) CHECK(pointers == (captured ? 1u : 2u));
            if (stage == 5 && off == 0) CHECK(layouts == 2);
            bank_words = bank_ranges = 0;
            CHECK(env.IsCbufStorageBufferPointer(0, off) == expected);
            CHECK((!bank_words && !bank_ranges && env.memory.checks == unsigned(asked)));
        };
        for (uint32_t off = 0; off < 0xa00; off += 4) check(off);
        for (auto off : {1u, 3u, 0xa00u, UINT32_MAX - 15, UINT32_MAX - 3}) check(off);
    }
    CHECK(old_calls == 2 * 7 * 160);
    CHECK(new_calls == (transfer_bank_range() ? old_calls / 2 : old_calls));
    std::printf("aligned shader pointer bank calls %u -> %u\n", old_calls, new_calls);
    PointerEnv compute(s, 5);
    compute.seed = true;
    bank_words = bank_ranges = 0;
    CHECK(compute.IsCbufStorageBufferPointer(0, 0x40));
    CHECK_FALSE(compute.IsCbufStorageBufferPointer(1, 0x40));
    CHECK_FALSE(compute.IsCbufStorageBufferPointer(3, 0x40));
    CHECK((!bank_words && !bank_ranges && compute.pointer_answers.empty()));
    compute.seed = false;
    const PointerEnv::Tokens tokens{0x40, 0x50};
    compute.forced = &tokens;
    CHECK(compute.IsCbufStorageBufferPointer(0, 0x40));
    CHECK((compute.memory.last == 0x8040 && !bank_ranges && bank_words == 1));
    s.ubo[5][0].addr = 0x5000;
    s.ubo[5][0].size = 8;
    CHECK(compute.IsCbufStorageBufferPointer(3, 0));
    CHECK((compute.memory.last == 0x700000100ull && compute.memory.reads == 2));
    s.ubo[5][1].addr = 0x5000;
    CHECK_FALSE(compute.IsCbufStorageBufferPointer(4, 0)); // zero size is not unbounded in the translator
    CHECK(compute.memory.reads == 2);
}

TEST_CASE("every c0 and c2 prefix matches full low words, zero padding and guard bytes") {
    NvnState s{};
    for (int stage = 0; stage < kNvnStages; ++stage) {
        uint64_t value = 0xabcdef1200001234ull + stage * 1000;
        for (auto& b : s.ubo[stage]) b = {stage, 0, ++value, value + 2048};
        for (auto& b : s.ssbo[stage]) b = {stage, 0, ++value, value + 4096};
        for (auto& h : s.tex[stage]) h = ++value;
        for (auto& h : s.img[stage]) h = ++value;
        for (auto& h : s.samp[stage]) h = ++value;
    }
    s.grid[0] = 11, s.grid[1] = 39, s.grid[2] = 7;
    for (auto& byte : s.cs_push) byte = uint8_t(&byte - s.cs_push + 5);
    layout = {};
    for (int stage = -1; stage <= kNvnStages; ++stage) {
        check_bank(2, stage, s);
        check_bank(0, stage, s);
    }
    auto compute = [&](uint8_t push, uint8_t ubo, uint8_t ssbo, uint8_t tex, uint8_t img, unsigned used) {
        uint8_t control[0xd8]{};
        control[0xa9] = push, control[0xb1] = ubo, control[0xb2] = ssbo, control[0xb3] = tex, control[0xb6] = img;
        layout = cs_layout_of(control + 0x58);
        s.cs_push_n = used;
        check_bank(0, 5, s);
    };
    compute(21, 2, 3, 4, 1, 69);
    compute(15, 17, 18, 129, 34, 128);
    compute(255, 0, 0, 128, 14, 1024); // ends exactly at the pointer table
    compute(255, 0, 0, 128, 15, 0);
    compute(0, 255, 255, 255, 255, 0);
    compute(1, 1, 1, 255, 255, 3);
}

TEST_CASE("task and mesh c0 ranges reuse only the storage prefix across unrelated binds") {
    for (int stage : {6, 7}) {
        NvnState s;
        Recording rec;
        BankCache cache;
        cache.at = UINT64_MAX;
        const auto upload = [&](uint32_t n) { return range(&rec, cache, s, n, 0, stage); };
        const auto first = upload(kPointerTable);
        REQUIRE(first.size == kPointerTable);
        fills = pointers = 0;
        for (unsigned i = 0; i < 128; ++i) {
            ++s.ubo[stage][0].addr;
            ++s.bind_gen;
            CHECK(upload(kPointerTable).at == first.at);
        }
        CHECK(fills == 0);
        CHECK(pointers == 0);
        s.ssbo[stage][15].addr = 0x100000008ull;
        s.ssbo_gen[stage] = ++s.bind_gen;
        const auto changed = upload(kPointerTable);
        REQUIRE(changed.at != first.at);
        const auto wide = upload(kPointerTable + 16);
        REQUIRE(wide.size == kPointerTable + 16);
        ++s.ubo[stage][0].addr;
        ++s.bind_gen;
        CHECK(upload(kPointerTable).at == wide.at);
        const auto next = upload(kPointerTable + 16);
        REQUIRE(next.size == wide.size);
        CHECK_MESSAGE(next.at != wide.at, "task or mesh reused stale pointer bytes");
        CHECK(pointers == 2);
    }
}

TEST_CASE("compute c0 still follows uniform and grid changes before the pointer table") {
    NvnState s;
    Recording rec;
    BankCache cache;
    cache.at = UINT64_MAX;
    layout = {};
    layout.ubo = 1;
    const auto first = range(&rec, cache, s, 32, 0, 5);
    REQUIRE(first.size == 32);
    s.ubo[5][0].addr = 0x1234;
    ++s.bind_gen;
    const auto second = range(&rec, cache, s, 32, 0, 5);
    CHECK(first.at != second.at);
    ++s.grid[2];
    CHECK(range(&rec, cache, s, 32, 0, 5).at != second.at);
}

TEST_CASE("a shorter c2 comparison cannot confirm changed handles outside the prefix") {
    NvnState s;
    Recording rec;
    BankCache cache;
    cache.at = UINT64_MAX;
    s.tex[0][2] = 17;  // slot 2 is at byte 48
    const auto old = range(&rec, cache, s, 64);
    REQUIRE(old.size == 64);
    s.tex[0][2] = 41;
    s.tex_gen[0] = ++s.bind_gen;
    const auto prefix = range(&rec, cache, s, 48);
    REQUIRE(prefix.at == old.at);
    CHECK(prefix.size == 48);
    ++s.bind_gen;  // another program, still the same stage's texture bindings
    const auto longer = range(&rec, cache, s, 64);
    REQUIRE(longer.size == 64);
    uint32_t handle;
    std::memcpy(&handle, rec.mapped + longer.at + 48, sizeof(handle));
    CHECK_MESSAGE(handle == 41, "the wider range returned a stale texture handle");
    CHECK(range(&rec, cache, s, 64).at == longer.at);
}

TEST_CASE("a shorter c2 comparison keeps an unchanged wider upload") {
    NvnState s;
    Recording rec;
    BankCache cache;
    cache.at = UINT64_MAX;
    s.tex[0][2] = 17;
    const auto old = range(&rec, cache, s, 64);
    REQUIRE(old.size == 64);
    s.tex[0][4] = 41;  // slot 4 starts at byte 64, outside both reads
    s.tex_gen[0] = ++s.bind_gen;
    REQUIRE(range(&rec, cache, s, 48).at == old.at);
    ++s.bind_gen;
    const auto wider = range(&rec, cache, s, 64);
    REQUIRE(wider.size == 64);
    CHECK_MESSAGE(wider.at == old.at, "the wider read uploaded identical bytes again");
    CHECK(rec.used == 64);
}
