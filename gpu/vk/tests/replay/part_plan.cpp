// RX_VK_PART_PLAN (vk_replay.cpp plan_run, cut; parallel-replay.md): a walk of a command buffer ahead of its replay, with the
// state alone, that says where its parts end and the state each begins with, against a model of the replay on made-up op
// streams; its mutants are the old controls. And the replay applies every state op through apply_state, which the walk shares.
#include "check.h"
#include "source_text.h"
#include "std_all.h"
#include <array>
#include <cstddef>
#include "gpu/vk/vk_state.h"
#include "gpu/vk/part_adaptive_fast.h"
#include <regex>
#include <random>
#include <type_traits>
using namespace mkwvk;
namespace part_adaptive_fast = mkwvk::part_adaptive_fast;

static bool trace_binds;
static bool force_condition;
static unsigned bind_logs, traced_reads;
[[maybe_unused]] static void logf(const char*, ...) { if (trace_binds) ++bind_logs; }
[[maybe_unused]] static bool env_on(const char* key) {
    if (!std::strcmp(key, "RX_VK_COND_ALWAYS")) return force_condition;
    return trace_binds && (!std::strcmp(key, "RX_VK_LOG_DEFERRED") || !std::strcmp(key, "RX_VK_LOG_MESH_BINDS"));
}
[[maybe_unused]] static bool dump_on() { return false; }
[[maybe_unused]] static int dump_seq() { return 0; }
static unsigned bad_stages;
[[maybe_unused]] static void log_stage_bind(uint32_t, int) { ++bad_stages; }
struct CondNote { int64_t present; uint64_t addr, x, y; int mode; bool on; };
[[maybe_unused]] static CondNote cond_ring[1 << 15];
[[maybe_unused]] static uint32_t cond_ring_at = 0;
[[maybe_unused]] static int64_t presents_now = 0;
static std::vector<uint8_t> mem(1 << 15);   // (the guest's memory: GPU addresses 0 to 32 KB)
static unsigned event_lookups, event_reads;
static unsigned signal_scans, present_scans;
static uint32_t event_words[2];
struct Host {
    static int gpu_read(uint64_t a, void* d, uint64_t n) {
        if (n == 4 && a >= 0x10000) {
            std::memcpy(d, &event_words[event_reads++ % 2], a & 1 ? 2 : 4);
            return !(a & 1);
        }
        if (trace_binds) ++traced_reads;
        if (a > mem.size() || n > mem.size() - a) return false;
        std::memcpy(d, mem.data() + a, n);
        return true;
    }
};
static Host the_host;
static Host* host = &the_host;
struct FixtureSettings { int32_t part_min_draws = 0, part_max_draws = 0, part_first_draws = 0; };
static const FixtureSettings& settings_start() { static const FixtureSettings s; return s; }
struct Recording { int adaptive_mode = 0; };
static Recording the_rec;
static Recording* rec_cur = &the_rec;
static int rec_parts = 0;
static int64_t part_work = 0;
static bool part_end_wanted = false;
static bool pass_open_now = false, before_draw = false;
static bool draw_pass_open() { return pass_open_now; }
static bool part_ends_before_draw() { return before_draw; }
typedef struct VkQueryPool_T* VkQueryPool;
#define VK_NULL_HANDLE nullptr
struct DrawArgs { VkQueryPool occ_pool = nullptr; uint32_t occ_query = 0; };
static uint64_t rec_part_next = 0;
static volatile uint64_t* occ_host = nullptr;
static uint64_t occ_part_lo = UINT64_MAX, occ_part_hi = 0;
static bool occ_on_now = false;   // (RX_VK_OCC_QUERIES: real occlusion counts, which occ_collect writes over the reports)
static bool occ_queries_on() { return occ_on_now; }
static int64_t ub_gen = 0;
static uint64_t the_gens[8] = {1, 2, 3, 4, 5, 6, 7, 8};
static const uint64_t* ubo_gen_for(const NvnState&) { return the_gens; }
static unsigned rebound_calls;
static nvn_prog last_rebound;
static void note_rebound(const nvn_prog& at) {
    ++rebound_calls;
    last_rebound = at;
}
#include "cut/part_max_parts.inc"
;
constexpr uint64_t kOccPool = 1 << 16;
#include "cut/part_occ_run.inc"
;
static VkQueryPool occ_pool = VK_NULL_HANDLE;
#include "cut/part_occ_report.inc"
;
static std::deque<OccReport> occ_pending;
static unsigned short_copies;
#include "cut/part_payload.inc"
#include "cut/part_occ_struct.inc"
;
static unsigned push_bytes, view_temps, handle_stores, buffer_stores, program_stores;
static struct { int64_t walk_ns; } bh_st;
static int64_t bh_now() { return 0; }
static bool refuse_list;
static bool occ_list_grow(std::vector<uint64_t>& list) {
    if (refuse_list && !list.empty()) {
        std::vector<uint64_t>{}.swap(list);
        return false;
    }
    list.reserve(std::max(list.size() + 3, 2 * list.capacity()));
    return true;
}
#include "cut/part_walk.inc"

#ifdef LS_NVN_PARITY
extern "C" void hos_nvn_vertex(uint8_t*, const void*, uint32_t, int, int);
extern "C" void hos_nvn_bind_state(uint8_t*, const void*, int, size_t);
extern "C" void hos_nvn_push_const(uint8_t*, const void*, uint32_t, uint32_t);
extern "C" void hos_nvn_update_ub(uint8_t*, const void*, uint32_t, uint64_t);
extern "C" nvn_p_update_ub hos_nvn_replay_update(const uint8_t*, uint32_t);
extern "C" uint32_t hos_nvn_replay_signal(const nvn_p_signal*, uint32_t*, uint32_t, int (*)(uint64_t, void*, uint64_t));
extern "C" int hos_nvn_capture_submit(const uint64_t*, int, void*, nvn_append_reports);
static unsigned capture_calls;
static unsigned report_calls;
static nvn_append_reports append_reports;
static int count_report(void* list, const uint64_t* words, size_t n) {
    ++report_calls;
    return append_reports(list, words, n);
}
static int count_submit(const uint64_t* handles, int n, void* list, nvn_append_reports append) {
    ++capture_calls;
    append_reports = append;
    return hos_nvn_capture_submit(handles, n, list, count_report);
}
extern "C" int hos_nvn_capture_signal(uint64_t, uint32_t);
extern "C" int hos_nvn_capture_pending();
extern "C" size_t hos_nvn_report_first(const uint64_t*, size_t, uint64_t, uint64_t);
extern "C" int hos_nvn_query_sum(uint64_t*, size_t);
extern "C" void hos_nvn_query_copy(uint64_t*, const volatile uint64_t*, uint64_t, size_t);
extern "C" void hos_nvn_query_clear(volatile uint64_t*, size_t);
extern "C" uint64_t hos_nvn_report_next(nvn_report_slot*, uint64_t*, uint64_t);
extern "C" int hos_nvn_query_room(uint64_t*, uint64_t, uint64_t, uint64_t (*)());
extern "C" int hos_nvn_report_current(const nvn_report_slot*, uint64_t, uint64_t, uint64_t, int (*)(uint64_t, void*, uint64_t));
extern "C" void hos_nvn_viewports(uint8_t*, const void*, int, int);
extern "C" void hos_nvn_stencil(uint8_t*, const uint64_t*, int);
extern "C" void hos_nvn_bind_array(uint8_t*, const void*, uint32_t, int, int, int, uint64_t, int);
extern "C" void hos_nvn_buffers(uint8_t*, const NVNbufferRange*, uint32_t, int, int, int);
extern "C" void hos_nvn_bind_program(uint8_t*, const void*, int, int);
extern "C" void hos_nvn_targets(uint8_t*, int, const nvn_attachment*);
extern "C" void hos_nvn_replay_targets(nvn_p_set_rt*, uint64_t*, const uint8_t*, uint32_t);
extern "C" uint32_t hos_nvn_replay_condition(nvn_p_render_cond*, const uint8_t*, uint32_t, const void*, nvn_condition_read);
extern "C" void hos_nvn_replay_inputs(void*, uint32_t, const uint8_t*, uint32_t);
extern "C" void hos_nvn_replay_raster(void*, uint32_t, const uint8_t*, uint32_t);
extern "C" int32_t hos_nvn_replay_handles(void*, uint64_t*, uint64_t*, uint32_t, const uint8_t*, uint32_t);
extern "C" int32_t hos_nvn_replay_buffers(void*, uint64_t*, uint64_t*, uint32_t, const uint8_t*, uint32_t);
extern "C" nvn_program_update hos_nvn_replay_program(nvn_prog*, uint64_t*, uint32_t, const uint8_t*, uint32_t);
extern "C" uint32_t hos_nvn_replay_push(uint8_t*, uint32_t*, const uint8_t*, uint32_t);
static uint32_t track_push(uint8_t* dst, uint32_t* used, const uint8_t* payload, uint32_t len) {
    auto written = hos_nvn_replay_push(dst, used, payload, len);
    push_bytes += written;
    return written;
}
static const nvn_replay_ops test_ops{hos_nvn_replay_inputs, track_push, hos_nvn_replay_raster, hos_nvn_replay_handles,
                                     hos_nvn_replay_buffers, hos_nvn_replay_program, hos_nvn_replay_targets,
                                     hos_nvn_replay_condition, hos_nvn_replay_update, hos_nvn_replay_signal,
                                     count_submit, hos_nvn_capture_signal, hos_nvn_capture_pending, hos_nvn_report_first,
                                     hos_nvn_query_sum, hos_nvn_query_copy, hos_nvn_query_clear,
                                     hos_nvn_report_next, hos_nvn_report_current, hos_nvn_query_room};

TEST_CASE("state agrees across planner, replay, packed producer and short payloads") {
    static NvnState reference{}, actual{};
    alignas(8) uint8_t src[1024], record[1040]{};
    unsigned pairs = 0, before = 0, after = 0, ref_bytes = 0, got_bytes = 0;
    unsigned ref_views = 0, got_views = 0;
    unsigned ref_stores = 0, got_stores = 0;
    auto run = [&](uint32_t op, const uint8_t* a, uint32_t bytes) {
        std::memcpy(&actual, &reference, sizeof actual);
        const auto gens = [] { return the_gens; };
        const auto cond = [](uint64_t, uint64_t&) { std::abort(); };
        short_copies = push_bytes = view_temps = handle_stores = 0;
        const bool ref = apply_state<false>(reference, op, a, bytes, gens, cond);
        before += short_copies;
        ref_bytes += push_bytes;
        ref_views += view_temps;
        ref_stores += handle_stores;
        short_copies = push_bytes = view_temps = handle_stores = 0;
        mkwvk_nvn_replay_v1(&test_ops, sizeof test_ops);
        const bool got = apply_state<true>(actual, op, a, bytes, gens, cond);
        mkwvk_nvn_replay_v1(nullptr, 0);
        after += short_copies;
        got_bytes += push_bytes;
        got_views += view_temps;
        got_stores += handle_stores;
        ++pairs;
        if (!ref || !got || std::memcmp(&actual, &reference, sizeof actual)) {
            std::fprintf(stderr, "input mismatch op %u bytes %u pair %u\n", op, bytes, pairs);
            return false;
        }
        return true;
    };
    for (int n = 16; n >= 0; --n) {
        for (size_t i = 0; i < sizeof src; ++i) src[i] = uint8_t(137 * i + n);
        for (uint32_t op : {NOP_BIND_VATTR, NOP_BIND_VSTREAM}) {
            hos_nvn_vertex(record, src, op, 0, n);
            nvn_op_hdr h;
            std::memcpy(&h, record, sizeof h);
            REQUIRE(h.op == op);
            REQUIRE(run(op, record + 8, h.size - 8));
        }
        for (int first = 0; first <= 16 - n; ++first) {
            hos_nvn_vertex(record, src, NOP_BIND_VBUF, first, n);
            nvn_op_hdr h;
            std::memcpy(&h, record, sizeof h);
            REQUIRE(h.op == NOP_BIND_VBUF);
            REQUIRE(run(h.op, record + 8, h.size - 8));
        }
        const size_t widths[] = {8, 4, 4, 10, 4, 8};
        for (int kind = 0; kind < 6; ++kind) {
            hos_nvn_bind_state(record, src, kind, widths[kind]);
            REQUIRE(run(NOP_BIND_STATE, record + 8, 32));
        }
    }
    // At 15 attributes the alignment word fills the 16th slot.
    CHECK(before == 15 + 16 + 152);
    CHECK(after == 0);
    // Every possible truncation. Full and partial records can be unaligned.
    uint8_t* a = record + 1;
    for (int n : {-1, 0, 1, 2, 3, 4, 5, 6, 15, 16, 17, INT32_MAX}) {
        for (size_t i = 0; i < sizeof record; ++i) record[i] = uint8_t(197 * i + unsigned(n));
        std::memcpy(a, &n, 4);
        std::memcpy(a + 4, &n, 4);
        for (uint32_t bytes = 0; bytes <= sizeof(nvn_p_bind_vbuf); ++bytes) {
            REQUIRE(run(NOP_BIND_VBUF, a, bytes));
            if (bytes <= sizeof(nvn_p_bind_vstream)) REQUIRE(run(NOP_BIND_VSTREAM, a, bytes));
            if (bytes <= sizeof(nvn_p_bind_vattr)) REQUIRE(run(NOP_BIND_VATTR, a, bytes));
            if (bytes <= sizeof(nvn_p_bind_state)) REQUIRE(run(NOP_BIND_STATE, a, bytes));
        }
    }
    // The producer rejects these starts. Neither replay path can index before
    // the buffer table even if a malformed record reaches the decoder.
    for (int first : {INT32_MIN, -1, 16, INT32_MAX}) {
        const nvn_p_bind_vbuf b{first, 1, {{1, 2}}};
        NvnState saved;
        std::memcpy(&saved, &reference, sizeof saved);
        REQUIRE(run(NOP_BIND_VBUF, reinterpret_cast<const uint8_t*>(&b), sizeof b));
        CHECK(!std::memcmp(&saved, &reference, sizeof saved));
    }
    std::printf("input replay: %u pairs, payload_short calls %u and %u\n", pairs, before, after);
    CHECK(before > 0);
    CHECK(after == 0);
    reference.bind_gen = UINT64_MAX;
    hos_nvn_push_const(record, src, 64, 0);
    for (unsigned i = 0; i < 128; ++i) REQUIRE(run(NOP_PUSH_CONST, record + 8, 72));
    std::printf("repeat push bytes: %u and %u\n", ref_bytes, got_bytes);
    CHECK(ref_bytes == 128 * 64);
    CHECK(got_bytes == 64);
    CHECK(reference.bind_gen == 0);
    std::memset(src, 0, sizeof src);
    for (unsigned n : {1u, 3u, 4u, 63u, 64u, 1024u}) {
        for (unsigned off : {0u, 1u, 128u, 1024u - n, 1024u}) {
            hos_nvn_push_const(record, src, n, off);
            REQUIRE(run(NOP_PUSH_CONST, record + 8, 8 + n));
            REQUIRE(run(NOP_PUSH_CONST, record + 8, 7 + n));
            REQUIRE(run(NOP_PUSH_CONST, record + 8, 8 + n));
        }
    }
    CHECK(reference.cs_push_n == 1024);
    for (nvn_p_push_const u : {nvn_p_push_const{0, 1}, {UINT32_MAX, 1}, {1, UINT32_MAX}}) {
        std::memcpy(record + 1, &u, sizeof u);
        for (unsigned len = 0; len <= 9; ++len) REQUIRE(run(NOP_PUSH_CONST, record + 1, len));
    }
    const unsigned start = pairs;
    for (int first = 0; first <= 16; ++first) {
        for (int n = 0; n <= 16 - first; ++n) {
            for (int i = 0; i < 256; ++i) src[i] = uint8_t(137 * i + n + 21 * first);
            hos_nvn_viewports(record, src, first, n);
            REQUIRE(run(NOP_VIEWPORTS, record + 8, sizeof(nvn_p_viewports)));
        }
    }
    std::printf("viewport temporaries: %u and %u\n", ref_views, got_views);
    CHECK(ref_views == 153);
    CHECK(got_views == 0);
    for (int first : {INT32_MIN, -1, 16, INT32_MAX}) {
        const nvn_p_viewports v{first, 1, {{3.0f}}};
        NvnState saved;
        std::memcpy(&saved, &reference, sizeof saved);
        REQUIRE(run(NOP_VIEWPORTS, reinterpret_cast<const uint8_t*>(&v), sizeof v));
        CHECK(!std::memcmp(&saved, &reference, sizeof saved));
    }
    for (int n : {-1, 0, 1, 15, 16, INT32_MAX}) {
        const int first = 1;
        std::memcpy(a, &first, 4);
        std::memcpy(a + 4, &n, 4);
        std::memcpy(a + 8, src, 256);
        for (unsigned len = 0; len <= sizeof(nvn_p_viewports); ++len) REQUIRE(run(NOP_VIEWPORTS, a, len));
    }
    for (uint64_t face = 0; face < 8; ++face) {
        for (int which : {0, 1, 2}) {
            uint64_t x[8]{0, face, (face << 24) | (0xff80u + which)};
            hos_nvn_stencil(record, x, which);
            REQUIRE(run(NOP_STENCIL, record + 8, 24));
        }
    }
    for (uint32_t pattern : {0u, 1u, 0x80000000u, 0x7fc01234u, UINT32_MAX}) {
        const uint32_t words[]{pattern, ~pattern, 0x7f801234, 0x80000000, pattern, 0};
        std::memcpy(a, words, sizeof words);
        for (uint32_t op : {NOP_SCISSOR, NOP_DEPTH_RANGE, NOP_STENCIL, NOP_POLY_OFFSET, NOP_BLEND_COLOR,
                            NOP_PRIMITIVE_RESTART, NOP_DEPTH_CLAMP, NOP_RASTER_DISCARD, NOP_RENDER_ENABLE, NOP_COPY_STRIDE})
            for (unsigned len = 0; len <= sizeof words; ++len) REQUIRE(run(op, a, len));
    }
    std::printf("raster replay: %u pairs\n", pairs - start);
    const unsigned binds = pairs;
    uint64_t handles[32];
    for (unsigned i = 0; i < 32; ++i) handles[i] = UINT64_MAX - i;
    reference.bind_gen = UINT64_MAX;
    for (uint32_t op : {NOP_BIND_TEX, NOP_BIND_SAMP, NOP_BIND_IMG}) {
        hos_nvn_bind_array(record, handles, op, 7, 0, 32, UINT64_MAX, 0);
        for (int i = 0; i < 128; ++i) REQUIRE(run(op, record + 8, 280));
    }
    CHECK(reference.bind_gen == 2);
    CHECK(reference.tex_gen[7] == 2);
    std::printf("repeated C++ handle stores: %u and %u\n", ref_stores, got_stores);
    CHECK(ref_stores == 3 * 128 * 32);
    CHECK(got_stores == 0);
    bad_stages = 0;
    for (uint32_t op : {NOP_BIND_TEX, NOP_BIND_SAMP, NOP_BIND_IMG}) {
        const int limit = op == NOP_BIND_IMG ? 32 : 128;
        for (int stage : {-1, 0, 1, 2, 3, 4, 5, 6, 7, 8, INT32_MAX}) {
            for (int first : {-1, 0, 1, limit - 1, limit}) {
                for (int n : {0, 1, 2, 7, 16, 31, 32}) {
                    handles[n % 32] ^= (uint64_t(n) + 1) << 32;
                    hos_nvn_bind_array(record, handles, op, stage, first, n, 0, 0);
                    REQUIRE(run(op, record + 8, 24 + n * 8));
                }
            }
        }
        hos_nvn_bind_array(record, handles, op, 5, 0, 32, UINT64_MAX, 0);
        std::memmove(a, record + 8, 280);
        for (unsigned len = 0; len <= 280; ++len) REQUIRE(run(op, a, len));
        for (int first : {0, limit - 1, INT32_MAX}) {
            std::memcpy(a + 4, &first, 4);
            for (int n : {INT32_MIN, -1, 33, INT32_MAX}) {
                std::memcpy(a + 8, &n, 4);
                REQUIRE(run(op, a, 280));
            }
        }
    }
    CHECK(bad_stages == 3 * 2 * 5 * 7);
    for (uint32_t op : {NOP_SET_TEX_POOL, NOP_SET_SAMP_POOL}) {
        REQUIRE(run(op, a, 0));
        REQUIRE(run(op, a, 8));
        for (auto gen : reference.tex_gen) CHECK(gen == reference.bind_gen);
    }
    std::printf("handle replay: %u pairs\n", pairs - binds);
}

template <bool Force>
static void check_conditions() {
    NvnState reference{}, actual{}, planner{};
    std::memcpy(&actual, &reference, sizeof actual);
    std::memcpy(&planner, &reference, sizeof planner);
    unsigned pairs = 0, snapped_reads = 0, live_reads = 0, before = 0, after = 0;
    cond_ring_at = UINT32_MAX;
    for (int mode : {0, 1, -1, INT32_MAX}) {
        for (int snapped : {0, 1, -1}) {
            for (uint64_t addr : {uint64_t(0), uint64_t(0x128), UINT64_MAX - 7}) {
                for (uint64_t y : {uint64_t(1), UINT64_MAX}) {
                    nvn_p_render_cond payload{mode, snapped, addr, 1, y};
                    uint8_t buf[33];
                    std::memcpy(buf + 1, &payload, sizeof payload);
                    for (unsigned len = 0; len <= 32; ++len) {
                        nvn_p_render_cond r{};
                        std::memcpy(&r, buf + 1, len);
                        const unsigned want = r.snapped ? 0 : 2;
                        unsigned calls = 0;
                        bool ordered = true;
                        auto read = [&](uint64_t address, uint64_t& word) {
                            ordered &= address == r.addr + calls * 16;
                            if (calls++ == 0) word ^= 0x100000000ull;  // leave the second word as a failed read would
                        };
                        const auto gens = [] { return the_gens; };
                        const uint32_t at = cond_ring_at;
                        const auto note = [&] { return cond_ring[(cond_ring_at - 1) % (1 << 15)]; };
                        force_condition = Force;
                        short_copies = 0;
                        const bool ref = apply_state<true>(reference, NOP_RENDER_COND, buf + 1, len, gens, read);
                        const auto expected = note();
                        const bool oracle = ordered && calls == want && cond_ring_at == at + 1;
                        before += short_copies;
                        short_copies = calls = 0;
                        mkwvk_nvn_replay_v1(&test_ops, sizeof test_ops);
                        const bool plan = apply_state<false>(planner, NOP_RENDER_COND, buf + 1, len, gens, read);
                        const bool quiet = ordered && calls == want && cond_ring_at == at + 1;
                        calls = 0;
                        const bool got = apply_state<true>(actual, NOP_RENDER_COND, buf + 1, len, gens, read);
                        mkwvk_nvn_replay_v1(nullptr, 0);
                        force_condition = false;
                        after += short_copies;
                        (r.snapped ? snapped_reads : live_reads) += calls;
                        const auto seen = note();
                        REQUIRE((ref && got && plan && oracle && quiet && ordered && calls == want));
                        REQUIRE(cond_ring_at == at + 2);
                        REQUIRE((seen.present == expected.present && seen.addr == expected.addr && seen.mode == expected.mode));
                        REQUIRE((seen.x == expected.x && seen.y == expected.y && seen.on == expected.on));
                        REQUIRE(actual.render_enabled == (Force || seen.on));
                        REQUIRE(!std::memcmp(&actual, &reference, sizeof actual));
                        REQUIRE(!std::memcmp(&planner, &reference, sizeof planner));
                        ++pairs;
                    }
                }
            }
        }
    }
    std::printf("condition replay: %u pairs, force %d, live reads %u, snapped reads %u, short calls %u and %u\n",
                pairs, Force, live_reads, snapped_reads, before, after);
    CHECK(before > 0);
    CHECK(after == 0);
}

TEST_CASE("live and snapped conditions preserve read order, planner and replay-only diagnostics") {
    check_conditions<false>();
    check_conditions<true>();
}

TEST_CASE("the capture ring retains the last 256 unmet waits, including shared and wrapped values") {
    std::vector<uint8_t> reference;
    for (int rust : {0, 1}) {
        std::fill_n(bh_waits, 256, BhWait{});
        bh_waits_n = signal_scans = present_scans = 0;
        bh_cpu_value.clear();
        if (rust) mkwvk_nvn_replay_v1(&test_ops, sizeof test_ops);
        std::vector<uint8_t> answers;
        const auto signal = [&](uint64_t gpu, uint32_t value) {
            const bool met = bh_signal_meets(gpu, value);
            answers.push_back(met);
            answers.push_back(bh_cpu_wait_open());
            return met;
        };
        const auto wait = [&](uint64_t gpu, uint32_t mode, uint32_t want) {
            const struct { nvn_op_hdr h; nvn_p_wait_event w; nvn_op_hdr end; } stream{{NOP_WAIT_EVENT, 24}, {gpu, mode, want}, {NOP_END, 8}};
            const uint64_t handle = reinterpret_cast<uint64_t>(&stream);
            bh_note_waits(&handle, 1);
            answers.push_back(bh_cpu_wait_open());
        };
        REQUIRE(!signal(0, 99));
        REQUIRE(!bh_cpu_wait_open());
        wait(0, 0, 100);
        REQUIRE(bh_cpu_wait_open());
        for (unsigned i = 0; i < 255; ++i) {
            wait(i + 1, 0, 7);
            wait(0, 0, 99);  // already met, leaves the cursor alone
        }
        REQUIRE(bh_cpu_wait_open());
        wait(256, 0, 7);
        REQUIRE(!bh_cpu_wait_open());
        REQUIRE(!signal(0, 100));
        REQUIRE(!signal(256, 6));
        REQUIRE(bh_cpu_wait_open());
        REQUIRE(signal(256, 7));
        REQUIRE(!bh_cpu_wait_open());
        wait(UINT64_MAX, 1, UINT32_MAX);
        wait(UINT64_MAX, 2, 0);
        wait(UINT64_MAX, 0, 0x80000000);
        REQUIRE(signal(UINT64_MAX, 0));
        REQUIRE(bh_cpu_wait_open());
        REQUIRE(!signal(UINT64_MAX, 0));
        REQUIRE(signal(UINT64_MAX, 0x80000000));
        REQUIRE(!bh_cpu_wait_open());
        std::mt19937 rng(919);
        for (unsigned i = 0; i < 8192; ++i) {
            const auto gpu = (uint64_t(rng() % 41) << 32) | (rng() % 3);
            const auto value = rng();
            if (i % 3 == 0) signal(gpu, value);
            else wait(gpu, i % 4, value);
        }
        mkwvk_nvn_replay_v1(nullptr, 0);
        std::printf("capture ring: mode %d, %zu decisions, signal scans %u, present scans %u\n",
                    rust, answers.size(), signal_scans, present_scans);
        if (!rust) reference = answers;
        else {
            CHECK(answers == reference);
            CHECK(signal_scans == 0);
            CHECK(present_scans == 0);
        }
    }
}

TEST_CASE("event signals drain pending CPU writes and keep stream and GPU values distinct") {
    unsigned lookups[2]{}, reads[2]{};
    for (int rust : {0, 1}) {
        ev_values.clear();
        cpu_events.clear();
        event_lookups = 0;
        if (rust) mkwvk_nvn_replay_v1(&test_ops, sizeof test_ops);
        for (unsigned i = 0; i < 2048; ++i) {
            const uint64_t gpu = 0x10000 + i;
            const uint32_t mask = i & 1 ? 0xffffu : UINT32_MAX;
            const uint32_t mode = (i >> 1) % 4;
            const uint32_t value = UINT32_MAX - i;
            const bool pending = i & 8;
            if (pending) {
                ev_cpu_pending.emplace_back(gpu, 41);
                ev_cpu_pending.emplace_back(gpu, 42);
                ev_cpu_any.store(true);
            }
            uint32_t stream = 42;
            for (int repeat : {0, 1}) {
                const bool missing = !pending && !repeat;
                event_reads = 0;
                event_words[0] = 0x1234aaaa;
                event_words[1] = 0xfedcbbbb;
                const auto written = replay_signal({gpu, mode, value});
                const auto add = mode == NVN_EVENT_SIGNAL_MODE_ADD;
                stream = add ? (missing ? event_words[0] & mask : stream) + value : value;
                const uint32_t want = add ? (event_words[missing] & mask) + value : value;
                REQUIRE(written == want);
                REQUIRE(ev_values.at(gpu) == stream);
                REQUIRE(cpu_events.count(gpu) == unsigned(pending));
                REQUIRE((ev_cpu_pending.empty() && !ev_cpu_any.load()));
                REQUIRE(event_reads == unsigned(missing && (!rust || add)) + unsigned(add));
                reads[rust] += event_reads;
            }
        }
        lookups[rust] = event_lookups;
        mkwvk_nvn_replay_v1(nullptr, 0);
    }
    std::printf("event signals: 4096 pairs, map lookups %u and %u, guest reads %u and %u\n",
                lookups[0], lookups[1], reads[0], reads[1]);
    CHECK(lookups[1] == 4096);
    CHECK(reads[1] == 1280);
}

TEST_CASE("uniform updates borrow exactly the recorded bytes, excluding alignment padding") {
    std::vector<uint8_t> data(65536, 0x5a), record(data.size() + 25, 0xcc);
    uint8_t* const a = record.data() + 9;   // unaligned
    unsigned pairs = 0;
    const auto compare = [&](uint32_t len, uint64_t dst, uint64_t n) {
        const auto ref = decode_update(a, len);
        mkwvk_nvn_replay_v1(&test_ops, sizeof test_ops);
        const auto got = decode_update(a, len);
        mkwvk_nvn_replay_v1(nullptr, 0);
        REQUIRE((got.dst == ref.dst && got.size == ref.size));
        REQUIRE(got.size == n);
        if (n) {
            REQUIRE(got.dst == dst);
            REQUIRE(!std::memcmp(data.data(), a + sizeof got, n));
        }
        ++pairs;
    };
    for (uint32_t n : {0, 1, 7, 8, 9, 15, 16, 17, 47, 48, 49, 255, 256, 4095, 65535, 65536}) {
        const uint64_t dst = UINT64_MAX - n;
        hos_nvn_update_ub(record.data() + 1, data.data(), n, dst);
        for (uint32_t len = 0; len < 16; ++len) compare(len, 0, 0);
        if (n) compare(15 + n, 0, 0);
        compare(16 + n, dst, n);
        compare(16 + ((n + 7) & ~7u), dst, n);
    }
    for (uint64_t size : {uint64_t(0x10001), uint64_t(1) << 32, UINT64_MAX}) {
        std::memcpy(a + 8, &size, 8);
        compare(16 + 65536, 0, 0);
    }
    std::printf("uniform update replay: %u pairs\n", pairs);
}

TEST_CASE("every render target command changes the serial, even a repeated clear or identical set") {
    NvnState reference{}, actual{};
    reference.rt_serial = UINT64_MAX;
    std::memcpy(&actual, &reference, sizeof actual);  // identical initial padding for the byte comparison
    nvn_tex textures[9]{};
    nvn_view views[9]{};
    nvn_attachment slots[9]{};
    alignas(8) uint8_t record[248]{};
    unsigned pairs = 0, before = 0, after = 0;
    auto run = [&](const uint8_t* a, uint32_t len) {
        const auto gens = [] { return the_gens; };
        const auto cond = [](uint64_t, uint64_t&) { std::abort(); };
        short_copies = 0;
        const bool ref = apply_state<false>(reference, NOP_SET_RT, a, len, gens, cond);
        before += short_copies;
        short_copies = 0;
        mkwvk_nvn_replay_v1(&test_ops, sizeof test_ops);
        const bool got = apply_state<true>(actual, NOP_SET_RT, a, len, gens, cond);
        mkwvk_nvn_replay_v1(nullptr, 0);
        after += short_copies;
        const auto expected = pairs++;
        return ref && got && actual.rt_serial == expected && !std::memcmp(&actual, &reference, sizeof actual);
    };
    for (int n = 8; n >= 0; --n) {
        for (unsigned mask = 0; mask < 512; ++mask) {
            for (int i = 0; i < 9; ++i) {
                std::memset(&views[i], i * 19, sizeof(nvn_view));
                slots[i] = {mask & (1u << (8 - i)) ? &textures[i] : nullptr, mask & (1u << i) ? &views[i] : nullptr};
            }
            hos_nvn_targets(record, n, slots);
            REQUIRE(run(record + 8, 240));
            REQUIRE(run(record + 8, 240));
        }
    }
    hos_nvn_targets(record, 8, slots);
    std::memmove(record + 1, record + 8, 240);
    for (unsigned len = 0; len <= 240; ++len) REQUIRE(run(record + 1, len));
    std::printf("target replay: %u pairs, short temporaries %u and %u\n", pairs, before, after);
    CHECK(before == 240);
    CHECK(after == 0);
}

TEST_CASE("snapshot and pointer program replay retain bind generations and replay-only release notices") {
    static NvnState reference{}, actual{}, planner{};
    alignas(8) uint8_t record[136]{};
    unsigned pairs = 0, ref_stores = 0, got_stores = 0;
    auto run = [&](const uint8_t* a, uint32_t bytes, bool snapshot) {
        const auto gens = [] { return the_gens; };
        const auto cond = [](uint64_t, uint64_t&) { std::abort(); };
        program_stores = rebound_calls = 0;
        const bool ref = apply_state<false>(reference, NOP_BIND_PROGRAM, a, bytes, gens, cond);
        ref_stores += program_stores;
        program_stores = 0;
        mkwvk_nvn_replay_v1(&test_ops, sizeof test_ops);
        const bool plan = apply_state<false>(planner, NOP_BIND_PROGRAM, a, bytes, gens, cond);
        const bool quiet = rebound_calls == 0;
        program_stores = 0;
        const bool got = apply_state<true>(actual, NOP_BIND_PROGRAM, a, bytes, gens, cond);
        mkwvk_nvn_replay_v1(nullptr, 0);
        got_stores += program_stores;
        ++pairs;
        return ref && plan && got && quiet && rebound_calls == unsigned(snapshot) &&
               (!snapshot || !std::memcmp(&last_rebound, &reference.prog, sizeof last_rebound)) &&
               !std::memcmp(&reference, &planner, sizeof reference) && !std::memcmp(&reference, &actual, sizeof reference);
    };
    nvn_prog live{};
    live.magic = 0x474f5250;
    live.nstage = 1;
    live.sd[0] = {0x7000, 0x8000};
    live.serial = 17;
    hos_nvn_bind_program(record, &live, 0x1f, 1);
    live.serial = 18;
    for (unsigned i = 0; i < 128; ++i) REQUIRE(run(record + 8, 128, true));
    CHECK(reference.prog.serial == 17);
    CHECK(reference.bind_gen == 1);
    std::printf("program replay: repeated C++ stores %u and %u\n", ref_stores, got_stores);
    CHECK(ref_stores == 128);
    CHECK(got_stores == 0);
    // The full object counts, including unused stages and the serial. Snapshots
    // shorter than the full object fall back to the currently live program.
    std::memmove(record + 1, record + 8, 128);
    for (unsigned len = 0; len <= 128; ++len) REQUIRE(run(record + 1, len, len == 128));
    for (unsigned i = 0; i < sizeof live; ++i) {
        record[17 + i] ^= 0x80;
        REQUIRE(run(record + 1, 128, true));
    }
    live.nstage = 0;
    hos_nvn_bind_program(record, &live, 0, 0);
    const auto old = reference.bind_gen;
    REQUIRE(run(record + 8, 16, false));
    REQUIRE(run(record + 8, 16, false));
    CHECK(reference.bind_gen == old + 2);
    CHECK(!reference.has_prog);
    hos_nvn_bind_program(record, nullptr, 0, 0);
    REQUIRE(run(record + 8, 128, false));
    CHECK(reference.bind_gen == old + 2);
    CHECK(reference.prog.serial == 18);
    std::printf("program pairs: %u\n", pairs);
}

TEST_CASE("buffer replay preserves each changed slot and the queue's separate UBO generations") {
    static NvnState reference{}, actual{};
    std::array<uint64_t, 8> ref_gen{}, got_gen{};
    unsigned pairs = 0, ref_lookups = 0, got_lookups = 0, ref_stores = 0, got_stores = 0;
    auto run = [&](uint32_t op, const uint8_t* a, uint32_t bytes) {
        const auto cond = [](uint64_t, uint64_t&) { std::abort(); };
        buffer_stores = 0;
        const bool ref = apply_state<false>(reference, op, a, bytes, [&] { ++ref_lookups; return ref_gen.data(); }, cond);
        ref_stores += buffer_stores;
        buffer_stores = 0;
        mkwvk_nvn_replay_v1(&test_ops, sizeof test_ops);
        const bool got = apply_state<true>(actual, op, a, bytes, [&] { ++got_lookups; return got_gen.data(); }, cond);
        mkwvk_nvn_replay_v1(nullptr, 0);
        got_stores += buffer_stores;
        ++pairs;
        if (!ref || !got || ref_gen != got_gen || std::memcmp(&actual, &reference, sizeof actual)) {
            std::fprintf(stderr, "buffer mismatch op %u bytes %u pair %u\n", op, bytes, pairs);
            return false;
        }
        return true;
    };
    alignas(8) uint8_t record[512]{};
    NVNbufferRange r[16];
    for (unsigned i = 0; i < 16; ++i) r[i] = {UINT64_MAX - i * 0x100u, i + 1};
    reference.bind_gen = actual.bind_gen = UINT64_MAX - 7;
    hos_nvn_bind_array(record, r, NOP_BIND_BUFS, 5, 0, 16, 0x128, 0);
    for (int i = 0; i < 128; ++i) REQUIRE(run(NOP_BIND_BUFS, record + 8, 280));
    CHECK(ref_gen[5] == 8);
    CHECK(reference.bind_gen == 8);
    std::printf("buffer replay: UBO lookups %u and %u, C++ stores %u and %u\n",
                ref_lookups, got_lookups, ref_stores, got_stores);
    CHECK(ref_lookups == 16);
    CHECK(got_lookups == 1);
    CHECK(ref_stores == 128 * 16);
    CHECK(got_stores == 0);
    bad_stages = 0;
    for (int ssbo : {0, 1}) {
        const uint32_t op = ssbo ? NOP_BIND_SSBO : NOP_BIND_UBO;
        for (int stage : {-1, 0, 1, 2, 3, 4, 5, 6, 7, 8, INT32_MAX}) {
            for (int first : {INT32_MIN, -2, -1, 0, 1, 14, 15, 16, INT32_MAX}) {
                for (int n : {0, 1, 2, 7, 15, 16}) {
                    r[n % 16].size ^= 0x8000000000000000ull;
                    hos_nvn_bind_array(record, r, NOP_BIND_BUFS, stage, first, n, 0x128, ssbo);
                    REQUIRE(run(NOP_BIND_BUFS, record + 8, 24 + n * 16));
                    hos_nvn_buffers(record, r, op, stage, first, n);
                    for (int j = 0; j < n; ++j) REQUIRE(run(op, record + 8 + 32 * j, 24));
                }
            }
        }
        hos_nvn_bind_array(record, r, NOP_BIND_BUFS, 6, 0, 16, 0x128, ssbo);
        std::memmove(record + 1, record + 8, 280);
        for (unsigned len = 0; len <= 280; ++len) REQUIRE(run(NOP_BIND_BUFS, record + 1, len));
        hos_nvn_buffers(record, r, op, 7, 14, 1);
        std::memmove(record + 1, record + 8, 24);
        for (unsigned len = 0; len <= 24; ++len) REQUIRE(run(op, record + 1, len));
    }
    CHECK(bad_stages == 2 * 2 * 9 * (1 + 2 + 7 + 15 + 16));
    std::printf("buffer pairs: %u\n", pairs);
}

TEST_CASE("deferred diagnostics read the current array but replay the submitted ranges") {
    for (bool rust : {false, true}) {
        NvnState s{};
        uint64_t stamps[8]{};
        bind_logs = traced_reads = 0;
        trace_binds = true;
        if (rust) mkwvk_nvn_replay_v1(&test_ops, sizeof test_ops);
        auto run = [&](int stage) {
            nvn_p_bind_bufs b{0, stage, 14, 2, 0x128, {{0x1234, 256}, {0x2345, 512}}};
            return apply_state<true>(s, NOP_BIND_BUFS, reinterpret_cast<const uint8_t*>(&b), 56,
                                     [&] { return stamps; }, [](uint64_t, uint64_t&) { std::abort(); });
        };
        const bool ok = run(5) && run(7);
        mkwvk_nvn_replay_v1(nullptr, 0);
        trace_binds = false;
        CHECK(ok);
        CHECK(traced_reads == 1);
        CHECK(bind_logs == 3);  // two compute slots and the non-256-byte mesh range
        CHECK(s.ubo[5][14].addr == 0x1234);
        CHECK(s.ubo[7][15].addr == 0x2345);
        CHECK(stamps[5] == 2);
        CHECK(stamps[7] == 4);
    }
}
#endif

struct Stream {
    std::vector<uint8_t> b;
    size_t raw(uint32_t code, const void* p, uint32_t n, const void* extra = nullptr, uint32_t extra_n = 0) {
        const size_t at = b.size();
        const uint32_t size = (8 + n + extra_n + 7) & ~7u;
        const nvn_op_hdr h{code, size};
        b.resize(at + size);
        std::memcpy(&b[at], &h, 8);
        if (n) std::memcpy(&b[at + 8], p, n);
        if (extra_n) std::memcpy(&b[at + 8 + n], extra, extra_n);
        return at;
    }
    template <class T> size_t op(uint32_t code, const T& p) { return raw(code, &p, sizeof p); }
    size_t draw() { return op(NOP_DRAW, nvn_p_draw{0, 0, 3, 0, 1}); }
    size_t mesh() { return op(NOP_DRAW_MESH, nvn_p_draw_mesh{0, 1, 1, 0, 0, 0, 0, 0}); }
    size_t dispatch() { return op(NOP_DISPATCH, nvn_p_dispatch{2, 3, 4, 0}); }
    size_t tex(int first, uint64_t handle) {
        nvn_p_bind_handles t{};
        t.stage = 1, t.first = first, t.n = 1, t.h[0] = handle;
        return op(NOP_BIND_TEX, t);
    }
    size_t report(uint64_t addr, uint64_t type = NVN_COUNTER_TYPE_SAMPLES_PASSED) { return op(NOP_REPORT_COUNTER, nvn_p_counter{type, addr}); }
    size_t reset() { return op(NOP_RESET_COUNTER, nvn_p_counter{NVN_COUNTER_TYPE_SAMPLES_PASSED, 0}); }
    size_t cond(uint64_t addr) { return op(NOP_RENDER_COND, nvn_p_render_cond{0, 0, addr, 0, 0}); }
    size_t render_on() { return op(NOP_RENDER_COND, nvn_p_render_cond{0, 1, 0, 0, 0}); }   // (snapped, equal: drawn)
    size_t draws(int n) { size_t at = 0; for (int i = 0; i < n; i++) at = draw(); return at; }
    size_t end() { return raw(NOP_END, nullptr, 0); }
    const uint8_t* at(size_t off) const { return b.data() + off; }
};

#ifdef LS_NVN_PARITY
TEST_CASE("report batches preserve the original three words across handles and growth boundaries") {
    size_t entries = 0;
    report_calls = 0;
    for (unsigned n : {0, 1, 2, 15, 16, 17, 31, 32, 33, 63, 64, 65, 1500}) {
        Stream a, b;
        for (unsigned i = 0; i < n; ++i) {
            auto& stream = i < n / 2 ? a : b;
            stream.draw();
            stream.report(UINT64_MAX - i);
            stream.report(i, NVN_COUNTER_TYPE_SAMPLES_PASSED | NVN_COUNTER_WRITTEN);
        }
        a.end();
        b.end();
        const uint64_t handles[]{reinterpret_cast<uint64_t>(a.b.data()), 0, reinterpret_cast<uint64_t>(b.b.data())};
        for (size_t reserve : {size_t(0), size_t(7), size_t(n) * 3}) {
            std::vector<uint64_t> ref, got;
            ref.reserve(reserve);
            got.reserve(reserve);
            REQUIRE(bh_note_waits(handles, 3, &ref));
            const auto before = report_calls;
            mkwvk_nvn_replay_v1(&test_ops, sizeof test_ops);
            const bool listed = bh_note_waits(handles, 3, &got);
            mkwvk_nvn_replay_v1(nullptr, 0);
            REQUIRE(listed);
            REQUIRE(report_calls - before == (n + 31) / 32);
            REQUIRE(got == ref);
            REQUIRE(got.size() == n * 3);
            REQUIRE(got.capacity() == ref.capacity());
            entries += n;
        }
    }
    std::printf("report batches: %zu records, %u callbacks\n", entries, report_calls);
}

TEST_CASE("a report-list refusal leaves later waits in the submission visible") {
    for (bool rust : {false, true}) {
        if (rust) mkwvk_nvn_replay_v1(&test_ops, sizeof test_ops);
        capture_calls = 0;
        for (int mode : {0, 1, 2}) {
            const uint64_t gpu = 0xabcdef000000ull + mode;
            Stream a, b;
            a.report(1, NVN_COUNTER_TYPE_SAMPLES_PASSED | NVN_COUNTER_WRITTEN);
            const size_t first = a.report(UINT64_MAX);
            if (mode == 2) for (int i = 0; i < 64; ++i) a.report(i);
            for (int i = 0; i < 128; ++i) a.op(NOP_WAIT_EVENT, nvn_p_wait_event{gpu, 0, 1});
            a.end();
            b.raw(NOP_REPORT_COUNTER, nullptr, 0);
            const size_t second = b.report(0x100000005ull);
            b.op(NOP_WAIT_EVENT, nvn_p_wait_event{gpu, 0, 2});
            b.end();
            const uint64_t handles[]{0, reinterpret_cast<uint64_t>(a.b.data()), 0, reinterpret_cast<uint64_t>(b.b.data())};
            std::vector<uint64_t> list{7};
            refuse_list = mode == 2;
            const auto before = report_calls;
            const bool listed = bh_note_waits(handles, 4, mode ? &list : nullptr);
            refuse_list = false;
            if (rust) REQUIRE(report_calls - before == unsigned(mode != 0));
            REQUIRE(listed == (mode == 1));
            if (listed) REQUIRE((list == std::vector<uint64_t>{1, first, UINT64_MAX, 3, second, 0x100000005ull}));
            if (mode == 2) REQUIRE(list.empty());
            REQUIRE(bh_signal_meets(gpu, 1));
            REQUIRE(!bh_signal_meets(gpu, 1));
            REQUIRE(bh_signal_meets(gpu, 2));
        }
        mkwvk_nvn_replay_v1(nullptr, 0);
        std::printf("submit waits: 3 submissions with 387 waits, mode %d, %u decoder calls\n", rust, capture_calls);
        CHECK(capture_calls == (rust ? 3u : 0u));
    }
}
#endif

static int failures = 0;
#define PCHECK(cond, ...) do { if (!(cond)) { failures++; std::printf("FAIL %s: ", __func__); std::printf(__VA_ARGS__); std::printf("\n"); } } while (0)

static void put64(uint64_t a, uint64_t v) { std::memcpy(mem.data() + a, &v, 8); }

static int replay_model(const Stream& st, size_t from, const NvnState& s0, const uint64_t* gens0, const PartPlan& plan,
                        bool exact_only = true) {
    static NvnState r;
    std::memcpy(&r, &s0, sizeof r);
    std::array<uint64_t, 8> gens;
    std::copy_n(gens0, 8, gens.begin());
    uint64_t ub = 0;
    size_t next = 0;
    int differ = 0;
    const uint8_t* p = st.at(from);
    for (;;) {
        nvn_op_hdr h;
        std::memcpy(&h, p, 8);
        if (next < plan.n && p == plan.cuts[next].at) {
            const PlanCut& c = plan.cuts[next++];
            if (c.exact || !exact_only)
                if (const char* what = plan_differs(c, r, gens.data(), ub)) {
                    differ++;
                    std::printf("  (cut %d differs: %s)\n", (int)next, what);
                }
        }
        const uint8_t* a = p + 8;
        const uint32_t avail = h.size - 8;
        switch (h.op) {
        case NOP_END: return next == plan.n ? differ : -1;
        case NOP_WAIT_EVENT: case NOP_DISPATCH_INDIRECT: break;
        case NOP_REPORT_COUNTER:
            occ_close(r, (uint32_t)payload<nvn_p_counter>(a, avail).type == NVN_COUNTER_TYPE_SAMPLES_PASSED);
            break;
        case NOP_RESET_COUNTER:
            if (payload<nvn_p_counter>(a, avail).type == NVN_COUNTER_TYPE_SAMPLES_PASSED) {
                r.samples_passed = 0;
                occ_counter_reset(r, 0);
            }
            break;
        case NOP_UPDATE_UB: {
            const auto u = payload<nvn_p_update_ub>(a, avail);
            if (avail >= sizeof u && u.size && u.size <= avail - sizeof u) ub++;
            break;
        }
        case NOP_DRAW: case NOP_DRAW_IDX: case NOP_DRAW_INDIRECT: case NOP_DRAW_MESH: {
            DrawArgs da;
            occ_take(r, da);
            r.samples_passed += 16;
            break;
        }
        case NOP_DISPATCH: {   // (dispatch() writes the grid; the compare leaves it out)
            const auto d = payload<nvn_p_dispatch>(a, avail);
            r.grid[0] = (uint32_t)d.x, r.grid[1] = (uint32_t)d.y, r.grid[2] = (uint32_t)d.z;
            break;
        }
        default:
            apply_state<false>(r, h.op, a, avail, [&] { return gens.data(); }, [](uint64_t at, uint64_t& v) { host->gpu_read(at, &v, 8); });
            break;
        }
        p += h.size;
    }
}

static PartPlan plan;
static void fresh(bool want_before_draw = false) {
    std::fill(mem.begin(), mem.end(), 0);
    rec_parts = 0, part_work = 0, part_end_wanted = false, pass_open_now = false, before_draw = want_before_draw;
    occ_pending.clear();
    occ_on_now = false;
    occ_part_lo = UINT64_MAX, occ_part_hi = 0;
    plan.fallback_capacity = 0;
}
std::atomic<int64_t> st_skip_tail_splits{0};
int part_plan_mode() { return 1; }
static NvnState s0;
static const uint64_t gens0[8] = {1, 2, 3, 4, 5, 6, 7, 8};

static void placement() {
    fresh();
    Stream st;
    st.tex(0, 1);
    st.draws(40);
    st.dispatch();
    const size_t c1 = st.tex(1, 2);
    st.draws(130);
    st.dispatch();
    const size_t c2 = st.tex(2, 3);
    st.draws(512);
    const size_t c3 = st.draw();   // (the 513th: the part ended at 512 draws, inside a pass)
    st.tex(3, 4);
    st.draws(87);
    st.end();
    plan_run(plan, s0, gens0, st.at(0), nullptr, false);
    PCHECK(plan.n == 3, "%d cuts planned, not 3", (int)plan.n);
    if (plan.n >= 3) {
        PCHECK(plan.cuts[0].at == st.at(c1), "the first part does not end after the dispatch past 32 draws");
        PCHECK(plan.cuts[1].at == st.at(c2), "the second part does not end after the dispatch past 120 draws");
        PCHECK(plan.cuts[2].at == st.at(c3), "the third part does not end at 512 draws");
        PCHECK(!plan.cuts[0].pass_open && !plan.cuts[1].pass_open && plan.cuts[2].pass_open, "the passes at the cuts");
        PCHECK(plan.cuts[0].exact && plan.cuts[1].exact && plan.cuts[2].exact, "a cut not exact");
    }
    PCHECK(plan.stop == nullptr, "a stop with no wait");
    const int d = replay_model(st, 0, s0, gens0, plan);
    PCHECK(d == 0, "%d cuts differ from the replay (-1: one not reached)", d);
}

static void fallback_batch_case() {
    static NvnState s;
    std::memcpy(&s, &s0, sizeof s);
    s.has_prog = true;
    const uint8_t data[16] = {1};
    const nvn_p_update_ub ub{0x500, 16};
    struct Case { uint32_t capacity; bool state_between; bool cut_at_mesh; const char* what; };
    for (const Case& c : {Case{8, true, true, "queued, a texture bind between"},
                          Case{8, false, false, "a uniform update between draws the batch"},
                          Case{1, true, false, "a batch of one: the second draws the first"},
                          Case{0, true, false, "no batching"}}) {
        fresh();
        plan.fallback_capacity = c.capacity;
        Stream st;
        for (int i = 0; i < 30; i++) st.dispatch();
        st.mesh();
        if (c.state_between) st.tex(1, 2);
        else st.raw(NOP_UPDATE_UB, &ub, sizeof ub, data, 16);
        st.mesh();
        const size_t after = st.tex(2, 3);
        st.draws(5);
        st.dispatch();
        const size_t last = st.end();
        plan_run(plan, s, gens0, st.at(0), nullptr, false);
        PCHECK(plan.n == 1 && plan.cuts[0].at == st.at(c.cut_at_mesh ? after : last),
              "%s: the part does not end %s (%d cuts)", c.what, c.cut_at_mesh ? "after the second mesh draw" : "after the dispatch",
              (int)plan.n);
        const int d = replay_model(st, 0, s, gens0, plan);
        PCHECK(d == 0, "%s: %d cuts differ from the replay", c.what, d);
    }
}

static void before_draw_case() {
    fresh(true);
    put64(0x3000, 1);   // (the condition below: 1 against 0, not drawn)
    Stream st;
    st.draws(40);
    st.dispatch();
    st.tex(1, 2);
    st.mesh();
    st.cond(0x3000);
    st.draw();   // (a plain draw that is not drawn: the part does not begin here)
    st.render_on();
    const size_t c1 = st.draw();
    st.draws(10);
    st.end();
    plan_run(plan, s0, gens0, st.at(0), nullptr, false);
    PCHECK(plan.n == 1 && plan.cuts[0].at == st.at(c1), "the part does not begin with the next plain draw (%d cuts)", (int)plan.n);
    const int d = replay_model(st, 0, s0, gens0, plan, false);
    PCHECK(d == 0, "%d cuts differ from the replay", d);
}

static size_t tail(Stream& st) {   // (a part past 32 draws, ended by a dispatch: one cut, at the bind after it)
    st.draws(40);
    st.dispatch();
    const size_t at = st.tex(1, 2);
    st.end();
    return at;
}
static bool one_exact_cut(const Stream& st, const NvnState& s = s0) {
    plan_run(plan, s, gens0, st.at(0), nullptr, false);
    return plan.n == 1 && plan.cuts[0].exact;
}
static bool one_inexact_cut(const Stream& st, const NvnState& s = s0) {
    plan_run(plan, s, gens0, st.at(0), nullptr, false);
    return plan.n == 1 && !plan.cuts[0].exact;
}
static void conditions() {
    fresh();
    Stream snapped;
    snapped.render_on();
    tail(snapped);
    PCHECK(one_exact_cut(snapped), "a cut after a snapped condition is not exact");
    fresh();
    Stream snapped_off;
    snapped_off.op(NOP_RENDER_COND, nvn_p_render_cond{0, 1, 0, 1, 0});   // (snapped, 1 against 0: not drawn)
    tail(snapped_off);
    PCHECK(one_exact_cut(snapped_off) && !plan.cuts[0].s.render_enabled, "a snapped condition's own words not taken");
    fresh();
    put64(0x1000, 1);   // (1 against 0 at 0x1010: not drawn)
    Stream live;
    live.cond(0x1000);
    tail(live);
    PCHECK(one_inexact_cut(live), "a cut after a condition on live memory is exact");
    PCHECK(plan.n == 1 && !plan.cuts[0].s.render_enabled, "the walk did not read the condition's words from memory");
    const int d = replay_model(live, 0, s0, gens0, plan, false);
    PCHECK(d == 0, "%d cuts differ from the replay", d);
    fresh();
    put64(0x1010, 1);   // (0 against 1: not drawn)
    Stream second;
    second.cond(0x1000);
    tail(second);
    PCHECK(one_inexact_cut(second) && !plan.cuts[0].s.render_enabled, "a live condition's second word not read");
    fresh();
    Stream after;
    after.cond(0x1000);   // (0 == 0: drawn)
    after.render_on();    // (a snapped one after it: still inexact)
    tail(after);
    PCHECK(one_inexact_cut(after), "a snapped condition made the cuts after a live one exact again");
}

static void clears() {
    fresh();
    static NvnState s;
    std::memcpy(&s, &s0, sizeof s);
    s.raster_discard = true;   // (the draws record nothing and open no pass)
    for (int mask : {0, 0xF}) {
        Stream st;
        st.op(NOP_CLEAR_COLOR, nvn_p_clear_color{0, mask, {0, 0, 0, 0}});
        st.draws(40);
        st.end();
        plan_run(plan, s, gens0, st.at(0), nullptr, false);
        PCHECK((int)plan.n == (mask ? 0 : 1), "a colour clear of mask %#x: %d cuts, not %d", mask, (int)plan.n, mask ? 0 : 1);
    }
}

static int64_t run_hook(const Stream& st, const std::vector<size_t>& ends, size_t tail_end = SIZE_MAX,
                        size_t want_from = SIZE_MAX) {
    plan_st = decltype(plan_st){};
    plan_start(plan, s0, st.at(0), nullptr);
    for (size_t off = 0;;) {
        const uint8_t* q = st.at(off);
        if (off == want_from) part_end_wanted = true;   // (maybe_split asked, after the op before: ended before a draw)
        if (std::find(ends.begin(), ends.end(), off) != ends.end() || off == tail_end) {   // (split_part)
            rec_parts++, part_work = 0, part_end_wanted = false, pass_open_now = false;
            if (off == tail_end) st_skip_tail_splits++;
        }
        plan_at(plan, s0, q, nullptr);
        nvn_op_hdr h;
        std::memcpy(&h, q, 8);
        if (h.op == NOP_END) break;
        off += h.size;
    }
    PCHECK(plan_st.real == (int64_t)ends.size() + (tail_end != SIZE_MAX), "%lld part ends counted", (long long)plan_st.real);
    return plan_st.real_planned;
}
static void hooks() {
    fresh(true);   // (a part ends before a plain draw)
    pass_open_now = true;
    Stream st;
    st.draws(512);   // (the ceiling in a pass: the part ends before the next plain draw)
    const size_t w = st.op(NOP_WAIT_EVENT, nvn_p_wait_event{0x4000, 0, 1});
    const size_t d = st.draw();
    st.draws(3);
    st.end();
    PCHECK(run_hook(st, {d}, SIZE_MAX, w) == 1, "the part end before the draw after a met wait was not planned");
    fresh();
    Stream ts;
    ts.draws(31);
    const size_t disp = ts.dispatch();   // (the 32nd: the plan ends the part after it; skip-tail ended it before it)
    ts.tex(1, 2);
    ts.draws(3);
    ts.end();
    nvn_op_hdr h;
    std::memcpy(&h, ts.at(disp), 8);
    PCHECK(run_hook(ts, {}, disp + h.size) == 0, "skip-tail's part end, before its dispatch, counted where the plan's is");
    fresh();
    Stream wc;
    wc.draws(31);
    wc.dispatch();   // (the 32nd, the pass closed: the part ends after it, at the wait)
    const size_t at_wait = wc.op(NOP_WAIT_EVENT, nvn_p_wait_event{0x4000, 0, 1});
    wc.draws(3);
    wc.end();
    PCHECK(run_hook(wc, {at_wait}) == 1 && plan_st.checked == 1, "a cut planned at a wait was not checked (%lld)",
          (long long)plan_st.checked);
    PCHECK(plan_st.differ == 1, "the cut at the wait was not compared (%lld differ)", (long long)plan_st.differ);
}

static void adaptive() {
    fresh();
    the_rec.adaptive_mode = 1;
    Stream st;
    st.draws(40);
    st.dispatch();
    const size_t c1 = st.tex(1, 2);
    st.draws(130);
    st.dispatch();
    const size_t c2 = st.tex(2, 3);
    st.draws(130);
    st.dispatch();   // (131: a part of 120 would end here, one of 240 goes on)
    st.draws(107);
    st.dispatch();   // (239)
    st.dispatch();   // (240: the part ends here, not one op before or after)
    const size_t c3 = st.tex(3, 4);
    st.draws(10);
    st.dispatch();   // (251)
    st.end();
    plan_run(plan, s0, gens0, st.at(0), nullptr, false);
    the_rec.adaptive_mode = 0;
    PCHECK(plan.n == 3 && plan.cuts[0].at == st.at(c1) && plan.cuts[1].at == st.at(c2) && plan.cuts[2].at == st.at(c3),
          "the parts are not 32, 120 and 240 long with RX_VK_PART_ADAPTIVE on (%d cuts)", (int)plan.n);
    const int d = replay_model(st, 0, s0, gens0, plan);
    PCHECK(d == 0, "%d cuts differ from the replay", d);
}

static void wait() {
    fresh();
    Stream st;
    st.draws(10);
    const size_t w = st.op(NOP_WAIT_EVENT, nvn_p_wait_event{0x4000, 0, 1});
    const size_t after = st.draws(1);
    st.draws(21);   // (10 + 22 draws and the dispatch: past 32 only with the replay's count)
    st.dispatch();
    const size_t c1 = st.tex(1, 2);
    st.end();
    plan_run(plan, s0, gens0, st.at(0), nullptr, false);
    PCHECK(plan.stop == st.at(w) && plan.n == 0, "the walk did not stop at the wait (%d cuts)", (int)plan.n);
    part_work = 10;   // (the replay's count when it is past the wait)
    plan_run(plan, s0, gens0, st.at(after), nullptr, false);
    PCHECK(plan.stop == nullptr && plan.n == 1 && plan.cuts[0].at == st.at(c1), "walked again after the wait: %d cuts", (int)plan.n);
    const int d = replay_model(st, after, s0, gens0, plan);
    PCHECK(d == 0, "%d cuts differ from the replay", d);
}

static void uniform_updates() {
    fresh();
    Stream st;
    const uint8_t data[16] = {1};
    const nvn_p_update_ub none{0x500, 0}, one{0x500, 16}, short_one{0x500, 64};
    st.raw(NOP_UPDATE_UB, &none, sizeof none);
    st.raw(NOP_UPDATE_UB, &one, sizeof one, data, 16);
    st.raw(NOP_UPDATE_UB, &short_one, sizeof short_one, data, 16);   // (says 64 bytes, has 16)
    // Missing part of the length field. Never count the following draws as update data.
    for (uint32_t len = 0; len < sizeof one; ++len) {
        const auto at = st.raw(NOP_UPDATE_UB, &one, len);
        const nvn_op_hdr h{NOP_UPDATE_UB, 8 + len};
        std::memcpy(&st.b[at], &h, sizeof h);
        st.b.resize(at + h.size);
    }
    st.draws(40);
    st.dispatch();
    st.tex(1, 2);
    st.end();
    plan_run(plan, s0, gens0, st.at(0), nullptr, false);
    PCHECK(plan.n == 1 && plan.cuts[0].ub_n == 1, "%lld uniform updates before the cut, not 1", plan.n ? (long long)plan.cuts[0].ub_n : -1ll);
    const int d = replay_model(st, 0, s0, gens0, plan);
    PCHECK(d == 0, "%d cuts differ from the replay", d);
}

static void occlusion() {
    fresh();
    static volatile uint64_t host_counts[1 << 17];
    occ_host = host_counts;
    static NvnState s;
    std::memcpy(&s, &s0, sizeof s);
    s.occ_limit = 100;
    Stream st;
    st.reset();
    nvn_p_bind_state depth_only{};
    depth_only.kind = 2;   // (the channel mask: no colour written)
    st.op(NOP_BIND_STATE, depth_only);
    st.draws(40);
    st.reset();            // (a run with no report: queued to be freed, by the replay)
    st.dispatch();
    st.tex(1, 2);
    st.end();
    plan_run(plan, s, gens0, st.at(0), nullptr, false);
    PCHECK(occ_pending.empty() && occ_part_lo == UINT64_MAX, "the walk queued %d runs or noted the part's queries",
          (int)occ_pending.size());
    PCHECK(plan.n == 1 && plan.cuts[0].s.occ_next == 40 && plan.cuts[0].s.occ_on, "the walk's state took no queries");
    const int d = replay_model(st, 0, s, gens0, plan);
    PCHECK(d == 0, "%d cuts differ from the replay", d);
    PCHECK(!occ_pending.empty() && occ_part_lo == 0, "the model of the replay queued nothing (the case proves nothing)");
    occ_host = nullptr;
}

static void program_copy() {
    static nvn_prog at_bind, live;
    std::memset(&at_bind, 0, sizeof at_bind);
    std::memset(&live, 0, sizeof live);
    at_bind.nstage = 2, at_bind.serial = 0x11;
    live.nstage = 2, live.serial = 0x12;
    const nvn_p_bind_program_at with_copy{{&live, 0x1f}, at_bind};
    fresh();
    Stream st;
    st.op(NOP_BIND_PROGRAM, with_copy);
    tail(st);
    plan_run(plan, s0, gens0, st.at(0), nullptr, false);
    PCHECK(plan.n == 1, "the copy: %d cuts, not 1", (int)plan.n);
    if (plan.n == 1) {
        const NvnState& c = plan.cuts[0].s;
        PCHECK(c.has_prog && c.prog.serial == 0x11, "the walk begins the part with serial 0x%llx, the bind's was 0x11",
              (unsigned long long)c.prog.serial);
        PCHECK(c.bind_gen == s0.bind_gen + 1, "the copy: bind_gen %llu, not %llu", (unsigned long long)c.bind_gen,
              (unsigned long long)s0.bind_gen + 1);
    }
    PCHECK(replay_model(st, 0, s0, gens0, plan) == 0, "the copy: the walk's cut differs from the replay");
    static NvnState bound;
    std::memcpy(&bound, &s0, sizeof bound);
    bound.prog = at_bind, bound.has_prog = true;
    fresh();
    Stream again;
    again.op(NOP_BIND_PROGRAM, with_copy);
    tail(again);
    plan_run(plan, bound, gens0, again.at(0), nullptr, false);
    PCHECK(plan.n == 1 && plan.cuts[0].s.bind_gen == bound.bind_gen && plan.cuts[0].s.prog.serial == 0x11,
          "the same program again: %d cuts, bind_gen %llu (was %llu), serial 0x%llx", (int)plan.n,
          plan.n ? (unsigned long long)plan.cuts[0].s.bind_gen : 0ull, (unsigned long long)bound.bind_gen,
          plan.n ? (unsigned long long)plan.cuts[0].s.prog.serial : 0ull);
    fresh();
    Stream pointer;
    pointer.op(NOP_BIND_PROGRAM, nvn_p_bind_program{&live, 0x1f});
    tail(pointer);
    plan_run(plan, s0, gens0, pointer.at(0), nullptr, false);
    PCHECK(plan.n == 1 && plan.cuts[0].s.has_prog && plan.cuts[0].s.prog.serial == 0x12,
          "the pointer alone: %d cuts, serial 0x%llx, not the object's 0x12", (int)plan.n,
          plan.n ? (unsigned long long)plan.cuts[0].s.prog.serial : 0ull);
    PCHECK(replay_model(pointer, 0, s0, gens0, plan) == 0, "the pointer alone: the walk's cut differs from the replay");
}

static void fault() {
    fresh();
    Stream st;
    st.draws(40);
    st.dispatch();
    st.tex(1, 2);
    st.draws(130);
    st.dispatch();
    st.tex(2, 3);
    st.end();
    plan_run(plan, s0, gens0, st.at(0), nullptr, true);
    const int d = replay_model(st, 0, s0, gens0, plan);
    PCHECK(d > 0, "=check-fault's walk did not differ from the replay");
}

static void fields() {
    static PlanCut c;
    std::memcpy(&c.s, &s0, sizeof c.s);
    std::copy_n(gens0, 8, c.ubo_gen.begin());
    c.ub_n = 3;
    PCHECK(plan_differs(c, s0, gens0, 3) == nullptr, "a state differs from itself");
    int named = 0;
    for (const auto& f : kPlanFields) {
        static NvnState t;
        std::memcpy(&t, &s0, sizeof t);
        reinterpret_cast<uint8_t*>(&t)[f.at + f.n - 1] ^= 0x5a;
        const char* what = plan_differs(c, t, gens0, 3);
        PCHECK(what && !std::strcmp(what, f.name), "%s changed: %s", f.name, what ? what : "the same");
        named++;
    }
    uint64_t g[8];
    std::copy_n(gens0, 8, g);
    g[7]++;
    PCHECK(plan_differs(c, s0, g, 3) != nullptr, "the ubo gens not compared");
    PCHECK(plan_differs(c, s0, gens0, 4) != nullptr, "the uniform update count not compared");
    PCHECK(named > 0, "no field named");
}

TEST_CASE("the part plan's walk against a model of the replay") {
    const auto walk = [] {
        for (void (*c)() : {placement, adaptive, before_draw_case, fallback_batch_case, conditions, wait, uniform_updates, program_copy,
                            occlusion, clears, hooks, fault, fields})
            c();
    };
    walk();
#ifdef LS_NVN_PARITY
    mkwvk_nvn_replay_v1(&test_ops, sizeof test_ops);
    walk();
    mkwvk_nvn_replay_v1(nullptr, 0);
#endif
    CHECK(failures == 0);
}

static std::vector<std::string> state_members() {   // (vk_state.h's NvnState members, by name)
    std::string body = src_block(read_repo_file("gpu/vk/vk_state.h"), "struct NvnState {");
    body = body.substr(body.find('{') + 1, body.rfind('}') - body.find('{') - 1);
    body = std::regex_replace(body, std::regex("//[^\n]*"), "");
    for (std::string was; was != body;) was = body, body = std::regex_replace(body, std::regex("\\{[^{}]*\\}"), "");
    body = std::regex_replace(std::regex_replace(body, std::regex("\\[[^\\]]*\\]"), ""), std::regex("=[^,;]*"), "");
    std::vector<std::string> names;
    const std::regex word("\\w+");
    const std::regex sep("[;,]");
    for (std::sregex_token_iterator s(body.begin(), body.end(), sep, -1), e; s != e; ++s) {
        const std::string part = *s;
        std::string last;
        for (std::sregex_iterator w(part.begin(), part.end(), word), we; w != we; ++w) last = w->str();
        if (!last.empty()) names.push_back(last);
    }
    return names;
}

static std::string source_problem(const std::string& replay) {   // ("" when the replay's source is as the walk needs it)
    const auto members = state_members();
    if (members.size() < 40) return "the NvnState parse is broken";
    const size_t at = replay.find("const struct {\n    const char* name;");
    const std::string table = replay.substr(at, replay.find("#undef PLAN_FIELD", at) - at);
    std::vector<std::string> fields;
    const std::regex field("PLAN_FIELD\\((\\w+)\\)");
    for (std::sregex_iterator m(table.begin(), table.end(), field), e; m != e; ++m) fields.push_back((*m)[1]);
    for (const auto& m : members)
        if (m != "grid" && std::find(fields.begin(), fields.end(), m) == fields.end()) return "not compared: " + m;
    for (const auto& f : fields)
        if (f == "grid" || std::find(members.begin(), members.end(), f) == members.end()) return "kPlanFields has " + f;
    const std::string loop = src_block(replay, "void replay(VkCommandBuffer& cmd, NvnState& s, const uint8_t* p, const TurfActorSnapshot& turf_actor");
    if (!src_has(loop, "apply_state<true>(s, h.op, a, avail,")) return "replay() does not apply the state ops with apply_state";
    const size_t from = replay.find("inline bool apply_state(");
    const std::string apply = replay.substr(from, replay.find("\n// ---- the part plan (RX_VK_PART_PLAN): a walk", from) - from);
    const std::string walk = src_block(replay, "void plan_run(PartPlan& plan, const NvnState& s0, const uint64_t* ubo_gen0, const uint8_t* p, const uint8_t* end, bool fault) {");
    int ops = 0;
    const std::regex op("case (NOP_\\w+):");
    for (std::sregex_iterator m(apply.begin(), apply.end(), op), e; m != e; ++m, ops++)
        if (src_has(loop, "case " + (*m)[1].str() + ":") || src_has(walk, "case " + (*m)[1].str() + ":")) return "a state op of its own: " + (*m)[1].str();
    if (ops < 25) return "too few state ops";
    const std::string hook = "        if (plan_on) plan_at(plan, s, p, end);";
    if (src_count(loop, hook) != 1 || !(loop.find("split_part(cmd);") < loop.find(hook) && loop.find(hook) < loop.find("switch (h.op) {")))
        return "plan_at is not called once an op, after the part end a draw asks for, before the op";
    const std::string split = src_block(replay, "void maybe_split(VkCommandBuffer& cmd) {");
    if (!src_has(split, "const PartLimits& lim = part_limits();") || !src_has(split, "part_ramps(mode)")) return "maybe_split's limits";
    return "";
}

TEST_CASE("the replay's state ops are apply_state's, every NvnState member compared but grid") {
    const std::string replay = read_repo_file("gpu/vk/vk_replay.cpp");
    CHECK(source_problem(replay) == "");
    CHECK(src_has(replay, "constexpr uint64_t kOccPool = 1 << 16;"));
    const std::pair<const char*, const char*> controls[] = {   // (the source check has teeth)
        {"PLAN_FIELD(tex), ", ""},
        {"        case NOP_BEGIN: case NOP_JUMP: case NOP_CALL: break;\n        // ---- memory the stream writes",
         "        case NOP_BEGIN: case NOP_JUMP: case NOP_CALL: break;\n        case NOP_STENCIL: break;\n        // ---- memory the stream writes"}};
    for (const auto& [from, to] : controls) {
        REQUIRE(src_count(replay, from) == 1);
        std::string broken = replay;
        broken.replace(broken.find(from), std::strlen(from), to);
        CHECK(source_problem(broken) != "");
    }
}
