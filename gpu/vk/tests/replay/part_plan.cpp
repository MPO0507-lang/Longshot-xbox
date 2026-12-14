// RX_VK_PART_PLAN (vk_replay.cpp plan_run, cut; parallel-replay.md): a walk of a command buffer ahead of its replay, with the
// state alone, that says where its parts end and the state each begins with, against a model of the replay on made-up op
// streams. Both paths use apply_state and can group consecutive updates through apply_state_run.
#include "check.h"
#include "source_text.h"
#include "std_all.h"
#include <array>
#include <cstddef>
#include <map>
#include <memory>
#include <new>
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
static bool fail_signal_apply;
static uint64_t signal_key(uint64_t key) {
    if (fail_signal_apply) throw std::bad_alloc();
    return key;
}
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
#include "cut/part_draw_args.inc"
;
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
static unsigned short_copies, clear_calls, mesh_checks;
#include "cut/part_payload.inc"
#include "cut/wo_decode_clear.inc"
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
static std::atomic<const nvn_lifecycle_ops*> published_lifecycle_ops{nullptr};
#include "cut/part_walk.inc"

#ifdef LS_NVN_PARITY
extern "C" void hos_nvn_emit_vertices(uint8_t*, nvn_cmd*, const void*, uint32_t, int, int);
extern "C" void hos_nvn_bind_state(uint8_t*, const void*, int, size_t);
extern "C" void hos_nvn_push_const(uint8_t*, const void*, uint32_t, uint32_t);
extern "C" void hos_nvn_update_ub(uint8_t*, const void*, uint32_t, uint64_t);
extern "C" void hos_nvn_copy_image(uint8_t*, const void*, const void*, int);
extern "C" nvn_p_update_ub hos_nvn_replay_update(const uint8_t*, uint32_t);
extern "C" uint32_t hos_nvn_replay_signal(const nvn_p_signal*, uint32_t*, uint32_t, int (*)(uint64_t, void*, uint64_t));
extern "C" nvn_events_create_fn hos_nvn_events_create;
extern "C" nvn_events_destroy_fn hos_nvn_events_destroy;
extern "C" nvn_events_apply_fn hos_nvn_events_apply;
extern "C" nvn_events_status_fn hos_nvn_events_status;
extern "C" nvn_events_signal_fn hos_nvn_events_signal;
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
extern "C" void hos_nvn_query_copy(uint64_t*, const volatile uint64_t*, uint64_t, size_t);
extern "C" void hos_nvn_query_clear(volatile uint64_t*, size_t);
extern "C" uint64_t hos_nvn_report_next(nvn_report_slot*, uint64_t*, uint64_t);
extern "C" int hos_nvn_query_begin(void*, uint64_t*, uint64_t, uint64_t, uint64_t (*)());
extern "C" void hos_nvn_query_reset(void*, int);
extern "C" int hos_nvn_query_take(void*, int, int (*)());
extern "C" size_t hos_nvn_plan_counters(void*, uint64_t*, const uint8_t*, size_t);
extern "C" nvn_reset_counter_fn hos_nvn_reset_counter;
extern "C" nvn_wait_fn hos_nvn_replay_wait;
extern "C" nvn_clear_buffer_fn hos_nvn_replay_clear_buffer;
extern "C" nvn_copy_cpu_fn hos_nvn_replay_copy_cpu;
extern "C" nvn_fill_cpu_fn hos_nvn_replay_fill_cpu;
extern "C" nvn_copy_layout_fn hos_nvn_replay_copy_layout;
extern "C" nvn_copy_region_fn hos_nvn_replay_copy_region;
extern "C" nvn_clear_area_fn hos_nvn_replay_clear_area;
extern "C" nvn_copy_action_fn hos_nvn_replay_copy_action;
extern "C" nvn_bc_copy_fn hos_nvn_replay_bc_copy;
extern "C" nvn_texels_fn hos_nvn_replay_texels;
extern "C" nvn_vk_format_fn hos_nvn_replay_format;
extern "C" nvn_swizzle_fn hos_nvn_replay_swizzle;
extern "C" nvn_view_range_fn hos_nvn_replay_view_range;
extern "C" nvn_texture_key_fn hos_nvn_replay_texture_key;
extern "C" nvn_view_format_fn hos_nvn_replay_view_format;
extern "C" nvn_buffer_view_fn hos_nvn_replay_buffer_view;
extern "C" nvn_sampler_fn hos_nvn_replay_sampler;
extern "C" nvn_handle_bank_fn hos_nvn_replay_handle_bank;
extern "C" nvn_constant_bank_fn hos_nvn_replay_constant_bank;
extern "C" nvn_pointer_table_fn hos_nvn_replay_pointer_table;
extern "C" nvn_control_layout_fn hos_nvn_replay_control_layout;
extern "C" nvn_bank_word_fn hos_nvn_replay_bank_word;
extern "C" nvn_sampler_store_fn hos_nvn_replay_sampler_store;
extern "C" nvn_texture_store_fn hos_nvn_replay_texture_store;
extern "C" nvn_texture_answer_fn hos_nvn_replay_texture_answer;
extern "C" nvn_handle_table_fn hos_nvn_replay_handle_table;
extern "C" nvn_bank_range_fn hos_nvn_replay_bank_range;
extern "C" nvn_pick_key_fn hos_nvn_replay_pick_key;
extern "C" nvn_match_pick_fn hos_nvn_replay_match_pick;
extern "C" nvn_stage_end_fn hos_nvn_replay_stage_end;
extern "C" nvn_code_key_fn hos_nvn_replay_code_key;
extern "C" nvn_stage_info_fn hos_nvn_replay_stage_info;
extern "C" nvn_handle_pair_fn hos_nvn_replay_handle_pair;
extern "C" nvn_inline_range_fn hos_nvn_replay_inline_range;
extern "C" nvn_user_words_fn hos_nvn_replay_user_words;
extern "C" nvn_ub_gap_fn hos_nvn_replay_ub_gap;
extern "C" nvn_ub_word_fn hos_nvn_replay_ub_word;
extern "C" nvn_ub_slot_fn hos_nvn_replay_ub_slot;
extern "C" nvn_game_barrier_fn hos_nvn_replay_game_barrier;
extern "C" nvn_mesh_scan_fn hos_nvn_replay_mesh_scan;
extern "C" nvn_mesh_copies_fn hos_nvn_replay_mesh_copies;
extern "C" nvn_mesh_direct_fn hos_nvn_replay_mesh_direct;
extern "C" nvn_fragment_mask_fn hos_nvn_replay_fragment_mask;
extern "C" nvn_vertex_formats_fn hos_nvn_replay_vertex_formats;
extern "C" nvn_quad_indices_fn hos_nvn_replay_quad_indices;
extern "C" nvn_u8_extent_fn hos_nvn_replay_u8_extent;
extern "C" nvn_u8_widen_fn hos_nvn_replay_u8_widen;
extern "C" const nvn_draw_maps hos_nvn_replay_draw_maps_v2;
extern "C" const int8_t hos_nvn_replay_topology[16];
extern "C" nvn_buffer_run_fn hos_nvn_replay_buffer_run;
extern "C" nvn_handle_run_fn hos_nvn_replay_handle_run;
extern "C" nvn_descriptor_run_fn hos_nvn_replay_descriptor_run;
extern "C" nvn_dynamic_fn hos_nvn_replay_dynamic;
extern "C" nvn_raster_values_fn hos_nvn_replay_raster_values;
extern "C" nvn_clear_rect_fn hos_nvn_replay_clear_rect;
extern "C" nvn_state_run_fn hos_nvn_replay_state_run;
static int count_mesh_checks(const uint8_t* a, uint32_t n) {
    ++mesh_checks;
    return hos_nvn_replay_mesh_direct(a, n);
}
static unsigned counter_batches;
static size_t count_counters(void* state, uint64_t* samples, const uint8_t* p, size_t limit) {
    ++counter_batches;
    return hos_nvn_plan_counters(state, samples, p, limit);
}
extern "C" nvn_report_visible_fn hos_nvn_report_visible;
extern "C" nvn_query_publish_fn hos_nvn_query_publish;
extern "C" size_t hos_nvn_query_span(const nvn_query_report*, size_t, size_t);
extern "C" void hos_nvn_replay_draw(void*, uint32_t, const uint8_t*, uint32_t);
extern "C" uint64_t hos_nvn_replay_dispatch(uint32_t*, uint32_t, const uint8_t*, uint32_t);
extern "C" int hos_nvn_replay_clear(void*, uint32_t, const uint8_t*, uint32_t);
extern "C" nvn_counter_fn hos_nvn_replay_counter;
extern "C" nvn_counter_report_fn hos_nvn_counter_report;
extern "C" nvn_wait_command_fn hos_nvn_wait_command;
extern "C" const nvn_answer_maps hos_nvn_answer_maps;
extern "C" nvn_desc_plan_fn hos_nvn_desc_plan;
static int count_clear(void* dst, uint32_t op, const uint8_t* a, uint32_t n) {
    ++clear_calls;
    return hos_nvn_replay_clear(dst, op, a, n);
}
extern "C" void hos_nvn_viewports(uint8_t*, const void*, int, int);
extern "C" void hos_nvn_stencil(uint8_t*, const uint64_t*, int);
extern "C" void hos_nvn_emit_array(uint8_t*, nvn_cmd*, const void*, uint32_t, int, int, int, uint64_t, int);
extern "C" void hos_nvn_bind_ranges(uint8_t*, nvn_cmd*, const void*, const uint64_t*, uint32_t, unsigned,
                                    const NVNbufferRange*);
extern "C" void hos_nvn_emit_program(uint8_t*, nvn_cmd*, const void*, int, int);
extern "C" void hos_nvn_targets(uint8_t*, int, const nvn_attachment*);
extern "C" void hos_nvn_replay_targets(nvn_p_set_rt*, uint64_t*, const uint8_t*, uint32_t);
extern "C" uint32_t hos_nvn_replay_condition(nvn_p_render_cond*, const uint8_t*, uint32_t, const void*, nvn_condition_read);
extern "C" void hos_nvn_replay_inputs(void*, uint32_t, const uint8_t*, uint32_t);
extern "C" void hos_nvn_replay_raster(void*, uint32_t, const uint8_t*, uint32_t);
extern "C" int32_t hos_nvn_replay_handles(void*, uint64_t*, uint64_t*, uint32_t, const uint8_t*, uint32_t);
extern "C" int32_t hos_nvn_replay_buffers(void*, uint64_t*, uint64_t*, uint32_t, const uint8_t*, uint32_t);
static unsigned scalar_binds, buffer_runs, scalar_handles, handle_runs, descriptor_runs;
static unsigned scalar_state, state_runs;
static size_t count_state_run(void* inputs, void* raster, const uint8_t* p, size_t limit) {
    ++state_runs;
    return hos_nvn_replay_state_run(inputs, raster, p, limit);
}
static void count_inputs(void* dst, uint32_t op, const uint8_t* p, uint32_t size) {
    ++scalar_state;
    hos_nvn_replay_inputs(dst, op, p, size);
}
static void count_raster(void* dst, uint32_t op, const uint8_t* p, uint32_t size) {
    ++scalar_state;
    hos_nvn_replay_raster(dst, op, p, size);
}
static int32_t count_handles(void* dst, uint64_t* gen, uint64_t* stages, uint32_t op, const uint8_t* a, uint32_t n) {
    ++scalar_handles;
    return hos_nvn_replay_handles(dst, gen, stages, op, a, n);
}
static size_t count_handle_run(void* dst, uint64_t* gen, uint64_t* stages, const uint8_t* p, size_t limit) {
    ++handle_runs;
    return hos_nvn_replay_handle_run(dst, gen, stages, p, limit);
}
static int32_t count_bind(void* dst, uint64_t* gen, uint64_t* storage, uint32_t op, const uint8_t* a, uint32_t n) {
    ++scalar_binds;
    return hos_nvn_replay_buffers(dst, gen, storage, op, a, n);
}
static size_t count_buffer_run(void* dst, uint64_t* gen, uint64_t* storage, uint64_t* uniform, const uint8_t* p, size_t limit) {
    ++buffer_runs;
    return hos_nvn_replay_buffer_run(dst, gen, storage, uniform, p, limit);
}
static size_t count_descriptor_run(void* buffers, void* handles, uint64_t* gen, uint64_t* storage, uint64_t* uniform,
                                   uint64_t* tex, const uint8_t* p, size_t limit) {
    ++descriptor_runs;
    return hos_nvn_replay_descriptor_run(buffers, handles, gen, storage, uniform, tex, p, limit);
}
extern "C" nvn_program_update hos_nvn_replay_program(nvn_prog*, uint64_t*, uint32_t, const uint8_t*, uint32_t);
extern "C" uint32_t hos_nvn_replay_push(uint8_t*, uint32_t*, const uint8_t*, uint32_t);
static uint32_t track_push(uint8_t* dst, uint32_t* used, const uint8_t* payload, uint32_t len) {
    auto written = hos_nvn_replay_push(dst, used, payload, len);
    push_bytes += written;
    return written;
}
static const nvn_replay_ops test_ops{count_inputs, track_push, count_raster, count_handles,
                                     count_bind, hos_nvn_replay_program, hos_nvn_replay_targets,
                                     hos_nvn_replay_condition, hos_nvn_replay_update, hos_nvn_replay_signal,
                                     count_submit, hos_nvn_capture_signal, hos_nvn_capture_pending, hos_nvn_report_first,
                                     hos_nvn_query_copy, hos_nvn_query_clear,
                                     hos_nvn_report_next, hos_nvn_query_begin,
                                     hos_nvn_query_reset, hos_nvn_query_take, count_counters, hos_nvn_report_visible,
                                     hos_nvn_query_publish, hos_nvn_query_span, hos_nvn_replay_draw, hos_nvn_replay_dispatch,
                                     count_clear, hos_nvn_replay_counter, hos_nvn_reset_counter, hos_nvn_replay_wait,
                                     hos_nvn_replay_clear_buffer, hos_nvn_replay_copy_cpu, hos_nvn_replay_fill_cpu,
                                     hos_nvn_replay_copy_layout, hos_nvn_replay_copy_region, hos_nvn_replay_clear_area,
                                     hos_nvn_replay_copy_action, hos_nvn_replay_bc_copy, hos_nvn_replay_texels,
                                     hos_nvn_replay_format, hos_nvn_replay_swizzle, hos_nvn_replay_view_range,
                                     hos_nvn_replay_texture_key, hos_nvn_replay_view_format, hos_nvn_replay_buffer_view,
                                     hos_nvn_replay_sampler, hos_nvn_replay_handle_bank, hos_nvn_replay_constant_bank,
                                     hos_nvn_replay_pointer_table, hos_nvn_replay_control_layout, hos_nvn_replay_bank_word,
                                     hos_nvn_replay_sampler_store, hos_nvn_replay_texture_store, hos_nvn_replay_texture_answer,
                                     hos_nvn_replay_handle_table, hos_nvn_replay_bank_range, hos_nvn_replay_pick_key,
                                     hos_nvn_replay_stage_end, hos_nvn_replay_code_key, hos_nvn_replay_stage_info,
                                     hos_nvn_replay_handle_pair, hos_nvn_replay_inline_range, hos_nvn_replay_user_words,
                                     hos_nvn_replay_ub_gap, hos_nvn_replay_ub_word, hos_nvn_replay_ub_slot,
                                     hos_nvn_replay_game_barrier, hos_nvn_replay_mesh_scan, hos_nvn_replay_mesh_copies,
                                     count_mesh_checks, hos_nvn_replay_fragment_mask, hos_nvn_replay_vertex_formats,
                                     hos_nvn_replay_quad_indices, &hos_nvn_replay_draw_maps_v2, hos_nvn_replay_topology,
                                     count_buffer_run, count_handle_run, count_state_run, hos_nvn_replay_match_pick,
                                     count_descriptor_run, hos_nvn_replay_dynamic, hos_nvn_replay_raster_values,
                                     hos_nvn_replay_clear_rect, sizeof(nvn_draw_maps),
                                     hos_nvn_replay_u8_extent, hos_nvn_replay_u8_widen};

extern "C" const nvn_dispatch_masks hos_nvn_dispatch_v1;
extern "C" const nvn_memo_maps hos_nvn_memo_maps;
extern "C" const nvn_view_defaults hos_nvn_replay_view_defaults;
extern "C" nvn_report_walk_fn hos_nvn_report_walk;
static uint32_t test_stages(uint32_t, const uint64_t*, const uint64_t*, const uint64_t*,
                            const uint64_t*, const uint64_t*, const uint64_t*) {
    return 0;
}
static nvn_image_shape test_shape(const nvn_texdesc*) { return {}; }
static nvn_image_storage test_storage(uint32_t, int) { return {}; }
static void test_registers(uint32_t*, uint32_t, uint32_t, uint32_t, uint32_t, uint32_t, uint32_t) {}
static uint64_t test_answers(const void*, size_t, size_t, uint32_t*) { return 0; }
static const nvn_dispatch_ops test_dispatch{&hos_nvn_dispatch_v1, test_stages, test_shape, hos_nvn_report_walk,
                                            test_registers, test_answers, test_storage, &hos_nvn_memo_maps,
                                            &hos_nvn_replay_view_defaults, hos_nvn_counter_report,
                                            hos_nvn_wait_command, &hos_nvn_answer_maps, hos_nvn_desc_plan};

TEST_CASE("dispatch v1 checks all routes and resets on every replay installation") {
    const auto install = [] { return mkwvk_nvn_dispatch_v1(&test_dispatch, sizeof test_dispatch); };
    mkwvk_nvn_replay_v2(nullptr, 0);
    CHECK_FALSE(install());
    CHECK(dispatch_masks() == nullptr);
    mkwvk_nvn_replay_v2(&test_ops, sizeof test_ops);
    REQUIRE(install());
    CHECK_FALSE(mkwvk_nvn_dispatch_v1(&test_dispatch, sizeof test_dispatch - 1));
    CHECK(dispatch_masks() == nullptr);
    REQUIRE(install());
    CHECK_FALSE(mkwvk_nvn_dispatch_v1(&test_dispatch, offsetof(nvn_dispatch_ops, portable_answers)));
    CHECK(dispatch_masks() == nullptr);
    REQUIRE(install());
    CHECK_FALSE(mkwvk_nvn_dispatch_v1(&test_dispatch, offsetof(nvn_dispatch_ops, image_storage)));
    CHECK(dispatch_masks() == nullptr);
    REQUIRE(install());
    CHECK_FALSE(mkwvk_nvn_dispatch_v1(&test_dispatch, offsetof(nvn_dispatch_ops, memo_maps)));
    CHECK(dispatch_masks() == nullptr);
    REQUIRE(install());
    CHECK_FALSE(mkwvk_nvn_dispatch_v1(&test_dispatch, offsetof(nvn_dispatch_ops, view_defaults)));
    CHECK(dispatch_masks() == nullptr);
    REQUIRE(install());
    CHECK_FALSE(mkwvk_nvn_dispatch_v1(&test_dispatch, offsetof(nvn_dispatch_ops, counter_report)));
    CHECK(dispatch_masks() == nullptr);
    REQUIRE(install());
    CHECK_FALSE(mkwvk_nvn_dispatch_v1(&test_dispatch, offsetof(nvn_dispatch_ops, wait_command)));
    CHECK(dispatch_masks() == nullptr);
    REQUIRE(install());
    CHECK_FALSE(mkwvk_nvn_dispatch_v1(&test_dispatch, offsetof(nvn_dispatch_ops, answer_maps)));
    CHECK(dispatch_masks() == nullptr);
    REQUIRE(install());
    CHECK_FALSE(mkwvk_nvn_dispatch_v1(&test_dispatch, offsetof(nvn_dispatch_ops, desc_plan)));
    CHECK(dispatch_masks() == nullptr);
    const nvn_dispatch_masks bad_state{hos_nvn_dispatch_v1.fallback_state ^ (uint64_t{1} << NOP_BARRIER),
                                       hos_nvn_dispatch_v1.work};
    const nvn_dispatch_masks bad_work{hos_nvn_dispatch_v1.fallback_state, hos_nvn_dispatch_v1.work | (uint64_t{1} << 63)};
    auto missing_masks = test_dispatch, missing_stages = test_dispatch;
    auto missing_shape = test_dispatch, missing_walk = test_dispatch;
    auto missing_registers = test_dispatch, missing_answers = test_dispatch;
    auto missing_storage = test_dispatch, missing_defaults = test_dispatch;
    auto missing_report = test_dispatch;
    missing_report.counter_report = nullptr;
    auto missing_wait = test_dispatch, missing_answers_map = test_dispatch;
    missing_wait.wait_command = nullptr;
    missing_answers_map.answer_maps = nullptr;
    auto missing_plan = test_dispatch;
    missing_plan.desc_plan = nullptr;
    auto missing_maps = test_dispatch, wrong_slot = test_dispatch;
    auto bad_maps = hos_nvn_memo_maps;
    bad_maps.handles[0] = 0x180;  // texture slot 128
    missing_maps.memo_maps = nullptr;
    wrong_slot.memo_maps = &bad_maps;
    auto wrong_state = test_dispatch, wrong_work = test_dispatch;
    missing_masks.masks = nullptr;
    missing_stages.desc_stages = nullptr;
    missing_shape.image_shape = nullptr;
    missing_walk.report_walk = nullptr;
    missing_registers.mesh_registers = nullptr;
    missing_answers.portable_answers = nullptr;
    missing_storage.image_storage = nullptr;
    missing_defaults.view_defaults = nullptr;
    wrong_state.masks = &bad_state;
    wrong_work.masks = &bad_work;
    for (const auto& bad : {missing_masks, missing_stages, missing_shape, missing_walk, missing_registers,
                            missing_answers, missing_storage, missing_maps, missing_defaults, missing_report,
                            missing_wait, missing_answers_map, missing_plan, wrong_slot, wrong_state, wrong_work}) {
        REQUIRE(install());
        CHECK_FALSE(mkwvk_nvn_dispatch_v1(&bad, sizeof bad));
        CHECK(dispatch_masks() == nullptr);
        CHECK(replay_ops.load() == &test_ops);
    }
    REQUIRE(install());
    CHECK_FALSE(mkwvk_nvn_dispatch_v1(nullptr, 0));
    CHECK(dispatch_masks() == nullptr);
    REQUIRE(install());
    mkwvk_nvn_replay_v2(&test_ops, sizeof test_ops);
    CHECK(dispatch_masks() == nullptr);
    REQUIRE(install());
    mkwvk_nvn_replay_v2(&test_ops, sizeof test_ops - 1);
    CHECK(dispatch_masks() == nullptr);
    CHECK_FALSE(install());
    mkwvk_nvn_replay_v2(nullptr, 0);
}

TEST_CASE("dispatch v1 agrees with standalone replay for all 51 opcodes and unknown values") {
    static_assert(NOP_COUNT_ == 51);
    std::array<FallbackStep, NOP_COUNT_> steps{};
    std::array<bool, NOP_COUNT_> work{};
    mkwvk_nvn_replay_v2(nullptr, 0);
    const uint8_t bytes[sizeof(nvn_p_draw_mesh)]{};
    for (uint32_t op = 0; op < NOP_COUNT_; ++op) {
        steps[op] = fallback_step(op, bytes, sizeof bytes, nullptr);
        work[op] = op_is_work(op, nullptr);
    }
    CHECK(std::count(steps.begin(), steps.end(), FallbackStep::State) == 29);
    CHECK(std::count(work.begin(), work.end(), true) == 6);
    mkwvk_nvn_replay_v2(&test_ops, sizeof test_ops);
    REQUIRE(mkwvk_nvn_dispatch_v1(&test_dispatch, sizeof test_dispatch));
    const auto* masks = dispatch_masks();
    REQUIRE(masks == &hos_nvn_dispatch_v1);
    for (uint32_t op = 0; op < NOP_COUNT_; ++op) {
        CHECK(fallback_step(op, bytes, sizeof bytes, masks) == steps[op]);
        CHECK(op_is_work(op, masks) == work[op]);
    }
    for (uint32_t op : {uint32_t(NOP_COUNT_), 63u, 64u, 64u + NOP_BEGIN, 64u + NOP_DRAW, UINT32_MAX}) {
        CHECK(fallback_step(op, nullptr, 0, masks) == FallbackStep::Flush);
        CHECK_FALSE(op_is_work(op, masks));
    }
    mkwvk_nvn_replay_v2(nullptr, 0);
    CHECK(dispatch_masks() == nullptr);
}

TEST_CASE("a shorter host table or draw map clears the installed routes") {
    mkwvk_nvn_replay_v2(&test_ops, sizeof test_ops);
    CHECK(replay_ops.load() == &test_ops);
    mkwvk_nvn_replay_v2(&test_ops, offsetof(nvn_replay_ops, draw_maps_bytes));
    CHECK(replay_ops.load() == nullptr);
    mkwvk_nvn_replay_v2(&test_ops, offsetof(nvn_replay_ops, u8_extent));
    CHECK(replay_ops.load() == nullptr);
    auto old = test_ops;
    old.u8_widen = nullptr;
    mkwvk_nvn_replay_v2(&old, sizeof old);
    CHECK(replay_ops.load() == nullptr);
    old = test_ops;
    old.draw_maps_bytes = offsetof(nvn_draw_maps, cull);
    mkwvk_nvn_replay_v2(&old, sizeof old);
    CHECK(replay_ops.load() == nullptr);
    mkwvk_nvn_replay_v2(nullptr, 0);
}

TEST_CASE("a failed pending signal or recapture does not unwind through the Rust wait decoder") {
    constexpr uint64_t gpu = 0xffeeddccbbaa9900ull;
    const nvn_p_wait_event wait{gpu, 0, 7};
    const auto* bytes = reinterpret_cast<const uint8_t*>(&wait);
    static unsigned entries;
    static const nvn_replay_ops probe = [] {
        auto ops = test_ops;
        ops.wait = [](const uint8_t* a, uint32_t n, uint32_t (*read)(uint64_t), int (*recapture)(uint64_t)) {
            ++entries;
            // Catch a regression before a throwing test callback can enter Rust.
            if (ev_cpu_any.load() || recapture) return nvn_wait_result{0, NVN_WAIT_UNMET};
            return hos_nvn_replay_wait(a, n, read, nullptr);
        };
        return ops;
    }();
    static const nvn_dispatch_ops command_probe = [] {
        auto ops = test_dispatch;
        ops.wait_command = [](const uint8_t* a, uint32_t n, uint32_t stop, uint32_t resumed, uint32_t (*read)(uint64_t)) {
            ++entries;
            if (ev_cpu_any.load()) return nvn_wait_command{{}, 0, NVN_WAIT_UNMET};
            return hos_nvn_wait_command(a, n, stop, resumed, read);
        };
        return ops;
    }();
    for (int route : {0, 1, 2}) {
        const auto* ops = route ? &probe : nullptr;
        mkwvk_nvn_replay_v2(ops, ops ? sizeof probe : 0);
        if (route == 2) REQUIRE(mkwvk_nvn_dispatch_v1(&command_probe, sizeof command_probe));
        const auto dispatch = dispatch_ops.load();
        const auto capture = +[](uint64_t) -> int { throw std::bad_alloc(); };
        ev_values.clear();
        cpu_events.clear();
        event_reads = event_lookups = entries = 0;
        ev_cpu_pending = {{gpu, 7}};
        ev_cpu_any = true;
        fail_signal_apply = true;
        bool caught = false;
        try {
            replay_wait_command(dispatch, bytes, sizeof wait, true, false, capture);
        } catch (const std::bad_alloc&) {
            caught = true;
        }
        fail_signal_apply = false;
        CHECK(caught);
        CHECK(entries == 0);
        CHECK(ev_cpu_any.load());
        CHECK(ev_cpu_pending.size() == 1);
        CHECK(event_lookups == 0);
        caught = false;
        try {
            replay_wait_command(dispatch, bytes, sizeof wait, true, false, capture);
        } catch (const std::bad_alloc&) {
            caught = true;
        }
        CHECK(caught);
        CHECK_FALSE(ev_cpu_any.load());
        CHECK(ev_cpu_pending.empty());
        CHECK(cpu_events.count(gpu) == 1);
        const auto retry = replay_wait_command(dispatch, bytes, sizeof wait, true, true, capture);
        CHECK(retry.action == NVN_WAIT_READY);
        CHECK(retry.have == 7);
        CHECK(entries == (ops ? 2 : 0));
        CHECK(event_lookups == 2);
        CHECK(event_reads == 0);
    }
    mkwvk_nvn_replay_v2(nullptr, 0);
    ev_values.clear();
    cpu_events.clear();
}

TEST_CASE("wait recapture uses the same zero-extended address in standalone, Rust and renderer calls") {
    static uint64_t seen;
    static unsigned captures;
    const auto recapture = +[](uint64_t gpu) { ++captures; seen = gpu; return 1; };
    const nvn_p_wait_event wait{0xffeeddccbbaa9988ull, 0, 0};
    uint8_t payload[sizeof wait + 1]{};
    std::memcpy(payload + 1, &wait, sizeof wait);
    for (uint32_t n = 0; n <= sizeof wait; ++n) {
        uint64_t expected = 0;
        std::memcpy(&expected, payload + 1, std::min<size_t>(n, sizeof expected));
        ev_values[expected] = 0;
        for (int route : {0, 1, 2}) {
            mkwvk_nvn_replay_v2(route ? &test_ops : nullptr, route ? sizeof test_ops : 0);
            captures = event_lookups = event_reads = 0;
            const auto answer = route == 2
                ? hos_nvn_replay_wait(payload + 1, n, [](uint64_t at) { return event_value_in(ev_values, at); }, recapture)
                : replay_wait(payload + 1, n, recapture);
            CHECK(answer.action == NVN_WAIT_RECAPTURE);
            CHECK(answer.have == 0);
            CHECK(captures == 1);
            CHECK(seen == expected);
            CHECK(event_lookups == 1);
            CHECK(event_reads == 0);
        }
        ev_values.clear();
    }
    mkwvk_nvn_replay_v2(nullptr, 0);
}

TEST_CASE("wait command decisions keep short operands and retry even a resumed unmet wait") {
    static unsigned captures;
    static uint64_t captured;
    const auto recapture = +[](uint64_t gpu) { ++captures; captured = gpu; return 1; };
    ev_values.clear();
    for (int route : {0, 1, 2}) {
        mkwvk_nvn_replay_v2(route ? &test_ops : nullptr, route ? sizeof test_ops : 0);
        if (route == 2) REQUIRE(mkwvk_nvn_dispatch_v1(&test_dispatch, sizeof test_dispatch));
        const auto dispatch = dispatch_ops.load();
        unsigned commands = 0, expected_copies = 0;
        short_copies = event_reads = event_lookups = 0;
        for (uint32_t mode : {0u, 1u, ~0u}) {
            const nvn_p_wait_event wait{0xffeeddccbbaa9900ull, mode, 0x87654321u};
            alignas(uint64_t) uint8_t raw[1 + sizeof wait];
            std::memcpy(raw + 1, &wait, sizeof wait);
            for (uint32_t n = 0; n <= sizeof wait; ++n) {
                nvn_p_wait_event w{};
                std::memcpy(&w, raw + 1, n);
                for (uint32_t delta : {0u, 1u, ~0u, 0x7fffffffu, 0x80000000u}) {
                    const uint32_t have = w.value + delta;
                    ev_values[w.gpu] = have;
                    const bool met = event_wait_met(have, w.mode, w.value);
                    for (bool stop : {false, true}) for (bool resumed : {false, true}) {
                        captures = 0;
                        const auto cmd = replay_wait_command(dispatch, raw + 1, n, stop, resumed, recapture);
                        const bool check = met && stop && !resumed;
                        const auto action = met ? (check ? NVN_WAIT_RECAPTURE : NVN_WAIT_READY)
                                                : (stop ? NVN_WAIT_UNMET : NVN_WAIT_SKIP);
                        CHECK(cmd.have == have);
                        CHECK(cmd.action == uint32_t(action));
                        CHECK(captures == unsigned(check));
                        if (check) CHECK(captured == w.gpu);
                        if (dispatch) CHECK(std::memcmp(&cmd.event, &w, sizeof w) == 0);
                        ++commands;
                        expected_copies += (route == 0 && n < sizeof wait) || (route == 1 && check && n < sizeof w.gpu);
                    }
                }
            }
        }
        CHECK(commands == 1020);
        CHECK(event_lookups == commands);
        CHECK(event_reads == 0);
        CHECK(short_copies == expected_copies);
        std::printf("wait command route %d, %u commands, %u event lookups, %u short C++ copies\n",
                    route, commands, event_lookups, short_copies);
        ev_values.clear();
    }
    mkwvk_nvn_replay_v2(nullptr, 0);
}

TEST_CASE("wait replay samples once, rechecks guest memory and stops only once for a late CPU signal") {
    constexpr uint64_t gpu = 0x10000;
    struct { nvn_op_hdr h; nvn_p_wait_event w; } op{{NOP_WAIT_EVENT, 24}, {gpu, 0, 7}};
    const auto* p = reinterpret_cast<const uint8_t*>(&op);
    for (int route : {0, 1, 2}) {
        const auto* ops = route ? &test_ops : nullptr;
        mkwvk_nvn_replay_v2(ops, ops ? sizeof test_ops : 0);
        if (route == 2) REQUIRE(mkwvk_nvn_dispatch_v1(&test_dispatch, sizeof test_dispatch));
        ev_values.clear();
        cpu_events.clear();
        event_reads = event_lookups = 0;
        event_words[0] = 6;
        event_words[1] = 7;
        op.w = {gpu, 0, 7};
        CHECK(wait_at(p).gpu == gpu);
        CHECK(event_reads == 0);
        CHECK(event_lookups == 0);
        CHECK_FALSE(wait_met_at(p));
        CHECK(wait_met_at(p));
        CHECK(event_reads == 2);
        CHECK(ev_values.empty());
        static unsigned checks, locks;
        static bool serial, late;
        checks = locks = 0;
        serial = late = true;
        static constexpr auto met_wait_capture_on = [] { ++checks; return serial; };
        static constexpr auto cpu_signal_uncaptured = [](uint64_t at) { ++locks; return at == gpu && late; };
        const uint8_t *met_resumed_at = nullptr, *suspend_at = nullptr;
        bool suspend_ok = true;
        int64_t st_met_stops = 0, st_waits_met = 0, st_waits_unmet = 0, st_submits = 0;
        auto replay = [&] {
            const auto* a = p + 8;
            const uint32_t avail = op.h.size - 8;
            suspend_at = nullptr;
            switch (op.h.op) {
#include "cut/part_wait.inc"
            }
        };
        replay();
        CHECK(suspend_at == p);
        CHECK(checks == 0);
        ev_cpu_pending.emplace_back(gpu, 7);
        ev_cpu_any = true;
        replay();
        CHECK(suspend_at == p);
        CHECK(st_met_stops == 1);
        CHECK(cpu_events.count(gpu) == 1);
        met_resumed_at = p;
        replay();
        CHECK_FALSE(suspend_at);
        CHECK(locks == 1);
        met_resumed_at = nullptr;
        serial = false;
        replay();
        CHECK_FALSE(suspend_at);
        CHECK(locks == 1);
        serial = true;
        late = false;
        op.w = {gpu, 1, ~0u};
        replay();
        CHECK_FALSE(suspend_at);
        CHECK(st_waits_met == 3);
        op.w.value = 0x80000007u;
        replay();
        CHECK(suspend_at == p);
        suspend_ok = false;
        replay();
        CHECK_FALSE(suspend_at);
        CHECK(st_waits_unmet == 1);
        CHECK(locks == 2);
        CHECK(checks == 3);
        CHECK(event_reads == 3);
        CHECK(event_lookups == 9);
        op.w = {gpu, 0, 7};
        op.h.size = 23;
        short_copies = 0;
        CHECK(wait_met_at(p));
        replay();
        CHECK(st_waits_met == 4);
        CHECK(short_copies == (ops ? 0 : 2));
        op.h.size = 24;
    }
    ev_values.clear();
    cpu_events.clear();
    mkwvk_nvn_replay_v2(nullptr, 0);
}

TEST_CASE("clear planning checks the same masks as replay and preserves raw float bits") {
    mkwvk_nvn_replay_v2(&test_ops, sizeof test_ops);
    for (uint32_t mask : {0u, 1u, 0x10u, 0x80000000u, ~0u}) {
        const uint32_t words[]{0x80000000u, mask, 0x7fc01234u, ~mask, 0x80000000u, 0xff800000u};
        uint8_t bytes[1 + sizeof words];
        std::memcpy(bytes + 1, words, sizeof words);
        const auto* a = bytes + 1;
        for (unsigned n = 0; n <= sizeof words; ++n) {
            const auto color = payload<nvn_p_clear_color>(a, n);
            const auto ds = payload<nvn_p_clear_ds>(a, n);
            const bool writes_color = color.mask & 15, writes_ds = ds.depth_mask || ds.stencil_mask;
            nvn_p_clear_color out;
            nvn_p_clear_ds depth;
            CHECK(decode_clear<nvn_p_clear_color>(a, n) == writes_color);
            CHECK(decode_clear<nvn_p_clear_ds>(a, n) == writes_ds);
            CHECK(decode_clear(a, n, &out) == writes_color);
            CHECK(decode_clear(a, n, &depth) == writes_ds);
            CHECK(!std::memcmp(&out, &color, sizeof out));
            CHECK(!std::memcmp(&depth, &ds, sizeof depth));
        }
    }
    mkwvk_nvn_replay_v2(nullptr, 0);
}

TEST_CASE("topology keeps quads distinguishable and rejects out-of-range primitives without folding to a byte") {
    mkwvk_nvn_replay_v2(&test_ops, sizeof test_ops);
    for (int prim : {INT32_MIN, -1, 0, 2, 4, 7, 8, 9, 14, 15, 16, 260, INT32_MAX}) {
        for (auto op : {NOP_DRAW, NOP_DRAW_IDX, NOP_DRAW_INDIRECT}) {
            std::array<uint8_t, sizeof(nvn_p_draw_indirect)> bytes{};
            const auto offset = op == NOP_DRAW_INDIRECT ? offsetof(nvn_p_draw_indirect, prim) : 0;
            std::memcpy(bytes.data() + offset, &prim, 4);
            DrawArgs d;
            decode_draw(d, op, bytes.data(), bytes.size());
            CHECK(d.prim == prim);
            const int want = prim == 0 ? 0 : prim == 4 || prim == 7 ? 3 : prim == 9 ? 5 : prim == 14 ? 10 : -1;
            CHECK(d.vk_topology == want);
        }
    }
    mkwvk_nvn_replay_v2(nullptr, 0);
}

TEST_CASE("draw replay agrees through every truncated field and preserves the query") {
    const auto fields = [](const DrawArgs& d) {
        return std::tie(d.prim, d.indexed, d.itype, d.count, d.first, d.base_vertex, d.base_instance, d.instances,
                        d.ibuf, d.indirect, d.count_addr, d.max, d.stride, d.mesh, d.groups[0], d.groups[1], d.groups[2],
                        d.first_task, d.occ_pool, d.occ_query, d.op);
    };
    alignas(8) uint8_t bytes[57];
    auto* a = bytes + 1;   // also accept unaligned records
    unsigned control_copies = 0, rust_copies = 0;
    mkwvk_nvn_replay_v2(nullptr, 0);
    for (uint32_t op : {NOP_DRAW, NOP_DRAW_IDX, NOP_DRAW_INDIRECT, NOP_DRAW_MESH}) {
        for (int kind : {0, 1, 2}) {
            for (int i = 0; i < 56; ++i) a[i] = uint8_t(137 * i + 191 + kind * 47);
            if (op == NOP_DRAW_MESH) std::memcpy(a + offsetof(nvn_p_draw_mesh, kind), &kind, 4);
            if (op == NOP_DRAW_INDIRECT && !kind) std::memset(a, 0, 4);
            for (unsigned n = 0; n <= 56; ++n) {
                DrawArgs oracle, actual;
                actual.occ_pool = oracle.occ_pool = reinterpret_cast<VkQueryPool>(bytes);
                actual.occ_query = oracle.occ_query = 65535;
                actual.op = oracle.op = bytes;
                short_copies = 0;
                decode_draw(oracle, op, a, n);
                control_copies += short_copies;
                mkwvk_nvn_replay_v2(&test_ops, sizeof test_ops);
                short_copies = 0;
                decode_draw(actual, op, a, n);
                mkwvk_nvn_replay_v2(nullptr, 0);
                rust_copies += short_copies;
                INFO("op ", op, " kind ", kind, " length ", n);
                REQUIRE((fields(oracle) == fields(actual)));
                CHECK(oracle.vk_topology == -2);
                CHECK(actual.vk_topology == (actual.mesh ? -2 : hos_nvn_replay_topology[std::min((uint32_t)actual.prim, 15u)]));
            }
        }
    }
    // Both sides using the C++ decoder would also compare equal.
    REQUIRE(control_copies == 3 * (sizeof(nvn_p_draw) + sizeof(nvn_p_draw_idx) +
                                   sizeof(nvn_p_draw_indirect) + sizeof(nvn_p_draw_mesh)));
    REQUIRE(rust_copies == 0);
}

TEST_CASE("compute dispatch keeps the split before launch and passes indirect addresses unchanged") {
    const uint32_t words[]{0x80000001u, 0xabcdef98u, 0xffffffffu, 0xfeedbeefu};
    uint8_t bytes[21]{};
    const auto* a = bytes + 1;
    std::memcpy(bytes + 1, words, sizeof words);
    for (bool rust : {false, true}) {
        mkwvk_nvn_replay_v2(rust ? &test_ops : nullptr, rust ? sizeof test_ops : 0);
        for (bool enabled : {false, true}) {
            short_copies = 0;
            for (uint32_t op : {NOP_DISPATCH, NOP_DISPATCH_INDIRECT}) {
                for (uint32_t avail = 0; avail <= 20; ++avail) {
                    const nvn_op_hdr h{op, avail + 8};
                    struct { bool render_enabled; } s{enabled};
                    int cmd = 0, turf_actor = 19;
                    auto skip_tail_before_dispatch = [](int& part, auto&) { CHECK(part++ == 0); };
                    auto dispatch = [&](int& part, auto&, uint32_t x, uint32_t y, uint32_t z, uint64_t addr, int turf) {
                        CHECK(part++ == 1);
                        CHECK(turf == turf_actor);
                        uint32_t grid[3]{1, 1, 1};
                        uint64_t indirect = 0;
                        if (op == NOP_DISPATCH) {
                            std::memset(grid, 0, sizeof grid);
                            std::memcpy(grid, a, std::min<size_t>(avail, sizeof grid));
                        } else std::memcpy(&indirect, a, std::min<size_t>(avail, sizeof indirect));
                        CHECK((grid[0] == x && grid[1] == y && grid[2] == z && indirect == addr));
                    };
                    switch (h.op) {
#include "cut/part_dispatch.inc"
                    }
                    CHECK(cmd == (enabled ? 2 : 0));
                }
            }
            std::printf("dispatch: rust %d enabled %d C++ short copies %u\n", rust, enabled, short_copies);
            CHECK(short_copies == (enabled && !rust ? sizeof(nvn_p_dispatch) + sizeof(nvn_p_dispatch_indirect) : 0));
        }
        mkwvk_nvn_replay_v2(nullptr, 0);
    }
}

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
        mkwvk_nvn_replay_v2(&test_ops, sizeof test_ops);
        const bool got = apply_state<true>(actual, op, a, bytes, gens, cond);
        mkwvk_nvn_replay_v2(nullptr, 0);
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
            nvn_cmd cmd{};
            hos_nvn_emit_vertices(record, &cmd, src, op, 0, n);
            nvn_op_hdr h;
            std::memcpy(&h, record, sizeof h);
            REQUIRE(h.op == op);
            REQUIRE(cmd.cmd_used == h.size);
            REQUIRE(cmd.hw_used == (op == NOP_BIND_VATTR ? 68u : 4u * (16 + n)));
            REQUIRE(run(op, record + 8, h.size - 8));
        }
        for (int first = 0; first <= 16 - n; ++first) {
            nvn_cmd cmd{};
            hos_nvn_emit_vertices(record, &cmd, src, NOP_BIND_VBUF, first, n);
            nvn_op_hdr h;
            std::memcpy(&h, record, sizeof h);
            REQUIRE(h.op == NOP_BIND_VBUF);
            REQUIRE(cmd.cmd_used == h.size);
            REQUIRE(cmd.hw_used == 24u * n);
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
    auto handle_array = [&](uint32_t op, int stage, int first, int n, uint64_t guest) {
        nvn_cmd cmd{};
        hos_nvn_emit_array(record, &cmd, handles, op, stage, first, n, guest, op != NOP_BIND_TEX);
        REQUIRE(cmd.cmd_used == 32 + 8u * n);
        REQUIRE(cmd.hw_used == 16 + (op == NOP_BIND_TEX ? 4u : 8u) * n);
    };
    for (unsigned i = 0; i < 32; ++i) handles[i] = UINT64_MAX - i;
    reference.bind_gen = UINT64_MAX;
    for (uint32_t op : {NOP_BIND_TEX, NOP_BIND_SAMP, NOP_BIND_IMG}) {
        handle_array(op, 7, 0, 32, UINT64_MAX);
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
                for (int n = 0; n <= 32; ++n) {
                    handles[n % 32] ^= (uint64_t(n) + 1) << 32;
                    handle_array(op, stage, first, n, 0);
                    REQUIRE(run(op, record + 8, 24 + n * 8));
                }
            }
        }
        handle_array(op, 5, 0, 32, UINT64_MAX);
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
    CHECK(bad_stages == 3 * 2 * 5 * 33);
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
                        mkwvk_nvn_replay_v2(&test_ops, sizeof test_ops);
                        const bool plan = apply_state<false>(planner, NOP_RENDER_COND, buf + 1, len, gens, read);
                        const bool quiet = ordered && calls == want && cond_ring_at == at + 1;
                        calls = 0;
                        const bool got = apply_state<true>(actual, NOP_RENDER_COND, buf + 1, len, gens, read);
                        mkwvk_nvn_replay_v2(nullptr, 0);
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
        if (rust) mkwvk_nvn_replay_v2(&test_ops, sizeof test_ops);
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
        mkwvk_nvn_replay_v2(nullptr, 0);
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

static unsigned event_drops;
static const nvn_lifecycle_ops event_ops = [] {
    nvn_lifecycle_ops ops{};
    ops.events_create = hos_nvn_events_create;
    ops.events_destroy = [](nvn_replay_events* p) { ++event_drops; hos_nvn_events_destroy(p); };
    ops.events_apply = hos_nvn_events_apply;
    ops.events_status = hos_nvn_events_status;
    ops.events_signal = hos_nvn_events_signal;
    return ops;
}();

// Each renderer normally chooses a stream owner once. Isolate that global
// in this single-threaded source cut so each route starts with a fresh map.
struct ScopedEvents {
    ReplayEvents saved;
    const nvn_lifecycle_ops* previous;
    explicit ScopedEvents(bool rust) : previous(published_lifecycle_ops.exchange(rust ? &event_ops : nullptr)) {
        swap_owner();
    }
    ~ScopedEvents() {
        swap_owner();
        published_lifecycle_ops.store(previous);
    }
    void swap_owner() {
        std::swap(saved.chosen, replay_events.chosen);
        std::swap(saved.ops, replay_events.ops);
        std::swap(saved.history, replay_events.history);
    }
};

TEST_CASE("event signals drain pending CPU writes and keep stream and GPU values distinct") {
    unsigned lookups[3]{}, reads[3]{};
    for (int rust : {0, 1, 2}) {
        ScopedEvents owner(rust == 2);
        ev_values.clear();
        cpu_events.clear();
        event_lookups = 0;
        if (rust) mkwvk_nvn_replay_v2(&test_ops, sizeof test_ops);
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
                const nvn_p_signal op{gpu, mode, value};
                const auto written = replay_signal_command(reinterpret_cast<const uint8_t*>(&op), sizeof op);
                const auto add = mode == NVN_EVENT_SIGNAL_MODE_ADD;
                stream = add ? (missing ? event_words[0] & mask : stream) + value : value;
                const uint32_t want = add ? (event_words[missing] & mask) + value : value;
                REQUIRE(written.gpu == gpu);
                REQUIRE(written.value == want);
                REQUIRE(stream_event_known(gpu));
                REQUIRE(cpu_event_known(gpu) == pending);
                const auto queued = rust == 2 ? replay_events.status(gpu).value : ev_values.at(gpu);
                REQUIRE(queued == stream);
                REQUIRE((ev_cpu_pending.empty() && !ev_cpu_any.load()));
                REQUIRE(event_reads == unsigned(missing && (!rust || add)) + unsigned(add));
                reads[rust] += event_reads;
            }
        }
        lookups[rust] = event_lookups;
        std::printf("event route %d, C++ stream entries %zu, CPU entries %zu, guest reads %u\n",
                    rust, ev_values.size(), cpu_events.size(), reads[rust]);
        CHECK(ev_values.size() == (rust == 2 ? 0u : 2048u));
        CHECK(cpu_events.size() == (rust == 2 ? 0u : 1024u));
        mkwvk_nvn_replay_v2(nullptr, 0);
    }
    std::printf("event signals: 4096 pairs, map lookups %u and %u, guest reads %u and %u\n",
                lookups[0], lookups[1], reads[0], reads[1]);
    CHECK(lookups[1] == 4096);
    CHECK(reads[1] == 1280);
    CHECK(lookups[2] == 0);
    CHECK(reads[2] == reads[1]);
}

TEST_CASE("the replay event owner is pinned and a first ADD publishes its slot before each guest read") {
    const unsigned drops = event_drops;
    {
        ScopedEvents owner(true);
        static uint32_t seen[3];
        static unsigned reads;
        reads = 0;
        const auto read = +[](uint64_t gpu, void* dst, uint64_t) {
            const auto slot = replay_events.status(gpu);
            if (reads >= 3 || slot.flags != NVN_EVENT_HAS_VALUE) return 0;
            seen[reads++] = slot.value;
            const uint32_t guest = 10 * reads;
            std::memcpy(dst, &guest, 4);
            return 1;
        };
        replay_events.choose(published_lifecycle_ops);
        REQUIRE(replay_events.ops == &event_ops);
        const auto events = replay_events.history;
        REQUIRE(hos_nvn_events_apply(events, nullptr, 0, NVN_EVENT_HAS_VALUE));
        const nvn_cpu_signal invalid{2, 1, 0};
        for (auto flags : {0u, 4u, ~0u}) {
            CHECK_FALSE(hos_nvn_events_apply(events, &invalid, 1, flags));
            CHECK(replay_events.status(2).flags == 0);
        }
        const nvn_p_signal add{0x100000002ull, NVN_EVENT_SIGNAL_MODE_ADD, 7};
        alignas(uint64_t) uint8_t raw[1 + sizeof add];
        std::memcpy(raw + 1, &add, sizeof add);
        CHECK(replay_events.signal(raw + 1, sizeof add, read).value == 27);
        published_lifecycle_ops.store(nullptr);
        replay_events.choose(published_lifecycle_ops);
        REQUIRE(replay_events.history == events);
        CHECK(replay_events.signal(raw + 1, sizeof add, read).value == 37);
        REQUIRE(reads == 3);
        CHECK(seen[0] == 0);
        CHECK(seen[1] == 17);
        CHECK(seen[2] == 24);
        CHECK_FALSE(cpu_event_known(add.gpu));
        const nvn_cpu_signal cpu{add.gpu, 99, 0};
        replay_events.apply(&cpu, 1, NVN_EVENT_CPU_KNOWN);
        CHECK(cpu_event_known(add.gpu));
        CHECK(event_value_in(ev_values, add.gpu) == 24);
        replay_events.apply(&cpu, 1, NVN_EVENT_HAS_VALUE);
        CHECK(event_value_in(ev_values, add.gpu) == 99);
        // A wait remains a guest read until the first value, even when
        // membership was marked before the threaded capture.
        const nvn_cpu_signal fresh{0x20000, 13, 0};
        replay_events.apply(&fresh, 1, NVN_EVENT_CPU_KNOWN);
        CHECK(cpu_event_known(fresh.gpu));
        CHECK_FALSE(stream_event_known(fresh.gpu));
        const nvn_p_wait_event wait{fresh.gpu, 0, 13};
        event_words[0] = 12;
        event_words[1] = 13;
        event_reads = 0;
        const auto probe = [&] {
            return replay_wait_command(&test_dispatch, reinterpret_cast<const uint8_t*>(&wait), sizeof wait,
                                       true, true, [](uint64_t) { return 0; });
        };
        CHECK(probe().action == NVN_WAIT_UNMET);
        CHECK(probe().action == NVN_WAIT_READY);
        replay_events.apply(&fresh, 1, NVN_EVENT_HAS_VALUE);
        CHECK(probe().action == NVN_WAIT_READY);
        CHECK(event_reads == 2);
    }
    CHECK(event_drops == drops + 1);
    auto refused = event_ops;
    refused.events_create = []() -> nvn_replay_events* { return nullptr; };
    std::atomic<const nvn_lifecycle_ops*> offered{&refused};
    ReplayEvents control;
    control.choose(offered);
    offered = &event_ops;
    control.choose(offered);
    CHECK(control.chosen);
    CHECK_FALSE(control.ops);
    CHECK_FALSE(control.history);
}

TEST_CASE("texture copies retain texture identities and snapshot both views and regions") {
    nvn_tex from{}, to{};
    alignas(8) uint8_t record[8 + sizeof(nvn_p_copy_tt)];
    {
        nvn_view src{}, dst{};
        src.set_levels = dst.set_layers = true;
        src.base_level = 3;
        dst.min_layer = 0x4321;
        NVNcopyRegion r{2, 4, 6, 8, 10, 12};
        struct Image { nvn_attachment attachment; const void* region; };
        const Image a{{&from, &src}, &r}, b{{&to, &dst}, &r};
        hos_nvn_copy_image(record, &a, &b, 17);
        src.base_level = dst.min_layer = 0;
        r.width = 0;
    }
    // A replay segment can start at an unaligned address. Keep the pointers
    // complete while truncating either view, then check zero extension.
    alignas(8) uint8_t bytes[1 + sizeof(nvn_p_copy_tt)];
    std::memcpy(bytes + 1, record + 8, sizeof bytes - 1);
    const auto full = payload<nvn_p_copy_tt>(bytes + 1, sizeof bytes - 1);
    CHECK((full.src == &from && full.dst == &to && full.has_sv && full.has_dv));
    CHECK((full.sv.set_levels && full.sv.base_level == 3 && full.dv.set_layers && full.dv.min_layer == 0x4321));
    CHECK((full.sr.width == 8 && full.dr.width == 8 && full.flags == 17));
    for (unsigned n = 0; n <= 2 * sizeof(nvn_view); ++n) {
        const auto prefix = payload<nvn_p_copy_tt>(bytes + 1, offsetof(nvn_p_copy_tt, sv) + n);
        uint8_t expected[2 * sizeof(nvn_view)]{};
        std::memcpy(expected, bytes + 1 + offsetof(nvn_p_copy_tt, sv), n);
        CHECK(std::memcmp(&prefix.sv, expected, sizeof(nvn_view)) == 0);
        CHECK(std::memcmp(&prefix.dv, expected + sizeof(nvn_view), sizeof(nvn_view)) == 0);
        CHECK((!prefix.has_sv && !prefix.has_dv));
    }
}

TEST_CASE("uniform updates borrow exactly the recorded bytes, excluding alignment padding") {
    std::vector<uint8_t> data(65536, 0x5a), record(data.size() + 25, 0xcc);
    uint8_t* const a = record.data() + 9;   // unaligned
    unsigned pairs = 0;
    const auto compare = [&](uint32_t len, uint64_t dst, uint64_t n) {
        const auto ref = decode_update(a, len);
        mkwvk_nvn_replay_v2(&test_ops, sizeof test_ops);
        const auto got = decode_update(a, len);
        mkwvk_nvn_replay_v2(nullptr, 0);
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
        mkwvk_nvn_replay_v2(&test_ops, sizeof test_ops);
        const bool got = apply_state<true>(actual, NOP_SET_RT, a, len, gens, cond);
        mkwvk_nvn_replay_v2(nullptr, 0);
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
        mkwvk_nvn_replay_v2(&test_ops, sizeof test_ops);
        const bool plan = apply_state<false>(planner, NOP_BIND_PROGRAM, a, bytes, gens, cond);
        const bool quiet = rebound_calls == 0;
        program_stores = 0;
        const bool got = apply_state<true>(actual, NOP_BIND_PROGRAM, a, bytes, gens, cond);
        mkwvk_nvn_replay_v2(nullptr, 0);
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
    nvn_cmd cmd{};
    hos_nvn_emit_program(record, &cmd, &live, 0x1f, 1);
    REQUIRE(cmd.cmd_used == 136);
    REQUIRE(cmd.hw_used == 24);
    REQUIRE(cmd.last_rec == 24);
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
    hos_nvn_emit_program(record, &cmd, &live, 0, 0);
    REQUIRE(cmd.cmd_used == 160);
    REQUIRE(cmd.hw_used == 48);
    REQUIRE(cmd.last_rec == 24);
    const auto old = reference.bind_gen;
    REQUIRE(run(record + 8, 16, false));
    REQUIRE(run(record + 8, 16, false));
    CHECK(reference.bind_gen == old + 2);
    CHECK(!reference.has_prog);
    hos_nvn_emit_program(record, &cmd, nullptr, 0, 0);
    REQUIRE(cmd.cmd_used == 184);
    REQUIRE(cmd.hw_used == 72);
    REQUIRE(cmd.last_rec == 24);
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
        mkwvk_nvn_replay_v2(&test_ops, sizeof test_ops);
        const bool got = apply_state<true>(actual, op, a, bytes, [&] { ++got_lookups; return got_gen.data(); }, cond);
        mkwvk_nvn_replay_v2(nullptr, 0);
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
    auto deferred = [&](int stage, int first, int n, int ssbo) {
        nvn_cmd cmd{};
        hos_nvn_emit_array(record, &cmd, r, NOP_BIND_BUFS, stage, first, n, 0x128, ssbo);
        REQUIRE(cmd.cmd_used == 32 + 16u * n);
        REQUIRE(cmd.hw_used == 16 + 16u * n);
    };
    auto immediate = [&](uint32_t op, int stage, int first, unsigned n) {
        nvn_cmd cmd{};
        const uint64_t x[]{0, uint64_t(stage), uint64_t(first)};
        if (n) hos_nvn_bind_ranges(record, &cmd, r, x, op, n, nullptr);
        REQUIRE(cmd.cmd_used == 32 * n);
        REQUIRE(cmd.hw_used == 20 * n);
        REQUIRE(cmd.last_rec == (n ? 20u : 0u));
    };
    for (unsigned i = 0; i < 16; ++i) r[i] = {UINT64_MAX - i * 0x100u, i + 1};
    reference.bind_gen = actual.bind_gen = UINT64_MAX - 7;
    deferred(5, 0, 16, 0);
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
                for (int n = 0; n <= 16; ++n) {
                    r[n % 16].size ^= 0x8000000000000000ull;
                    deferred(stage, first, n, ssbo);
                    REQUIRE(run(NOP_BIND_BUFS, record + 8, 24 + n * 16));
                    immediate(op, stage, first, n);
                    for (int j = 0; j < n; ++j) REQUIRE(run(op, record + 8 + 32 * j, 24));
                }
            }
        }
        for (int first : {-2, 0, 15}) {
            deferred(6, first, 16, ssbo);
            std::memmove(record + 1, record + 8, 280);
            for (unsigned len = 0; len <= 280; ++len) REQUIRE(run(NOP_BIND_BUFS, record + 1, len));
        }
        immediate(op, 7, 14, 1);
        std::memmove(record + 1, record + 8, 24);
        for (unsigned len = 0; len <= 24; ++len) REQUIRE(run(op, record + 1, len));
    }
    CHECK(bad_stages == 2 * 2 * 9 * (16 * 17 / 2));
    std::printf("buffer pairs: %u\n", pairs);
}

TEST_CASE("deferred diagnostics read the current array but replay the submitted ranges") {
    for (bool rust : {false, true}) {
        NvnState s{};
        uint64_t stamps[8]{};
        bind_logs = traced_reads = 0;
        trace_binds = true;
        if (rust) mkwvk_nvn_replay_v2(&test_ops, sizeof test_ops);
        auto run = [&](int stage) {
            nvn_p_bind_bufs b{0, stage, 14, 2, 0x128, {{0x1234, 256}, {0x2345, 512}}};
            return apply_state<true>(s, NOP_BIND_BUFS, reinterpret_cast<const uint8_t*>(&b), 56,
                                     [&] { return stamps; }, [](uint64_t, uint64_t&) { std::abort(); });
        };
        const bool ok = run(5) && run(7);
        mkwvk_nvn_replay_v2(nullptr, 0);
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
TEST_CASE("immediate buffer runs preserve every queue stamp and stop before observable commands") {
    Stream st;
    for (int i = 0; i < 16; ++i) {
        const nvn_p_bind_buf b{i % 8, i, UINT64_MAX - i, uint64_t(i + 1)};
        st.op(NOP_BIND_UBO, b);
        st.op(NOP_BIND_UBO, b); // unchanged
        st.op(NOP_BIND_SSBO, b);
    }
    st.op(NOP_BIND_UBO, nvn_p_bind_buf{-1, 0, 7, 9});
    st.op(NOP_BIND_SSBO, nvn_p_bind_buf{2, 16, 7, 9});
    const auto stop = st.op(NOP_BIND_UBO, nvn_p_bind_buf{8, 1, 7, 9}); // log_stage_bind
    const auto resume = st.op(NOP_BIND_UBO, nvn_p_bind_buf{7, 15, 7, 9});
    const auto wait = st.raw(NOP_WAIT_EVENT, nullptr, 0);
    const auto short_bind = st.raw(NOP_BIND_SSBO, nullptr, 0);
    const auto last = st.op(NOP_BIND_SSBO, nvn_p_bind_buf{7, 15, 7, 9});
    const auto end = st.end();
    st.b.insert(st.b.begin(), 0); // unaligned
    const auto* start = st.at(1);
    static NvnState ref{}, got{};
    std::array<uint64_t, 8> ref_gen{}, got_gen{};
    ref.bind_gen = UINT64_MAX - 7;
    static NvnState initial{};
    std::memcpy(&initial, &ref, sizeof ref); // include identical padding in the byte comparison
    unsigned scalar_lookups = 0;
    for (size_t limit = 0; limit <= end + 8; ++limit) {
        CAPTURE(limit);
        if (limit && limit <= stop && limit % 32 == 0) {
            nvn_op_hdr h;
            std::memcpy(&h, start + limit - 32, sizeof h);
            REQUIRE(apply_state<false>(ref, h.op, start + limit - 24, 24,
                                       [&] { ++scalar_lookups; return ref_gen.data(); },
                                       [](uint64_t, uint64_t&) { std::abort(); }));
        }
        std::memcpy(&got, &initial, sizeof got);
        got_gen.fill(0);
        const size_t n = hos_nvn_replay_buffer_run(buffer_slots(got), &got.bind_gen, got.ssbo_gen, got_gen.data(), start, limit);
        REQUIRE(n == std::min(stop, limit / 32 * 32));
        REQUIRE(ref_gen == got_gen);
        REQUIRE(!std::memcmp(&ref, &got, sizeof got));
    }
    REQUIRE(scalar_lookups == 16);
    CHECK(got.bind_gen == 24);
    auto run = [&](size_t at) {
        const uint8_t* p = start + at;
        nvn_op_hdr h;
        std::memcpy(&h, p, sizeof h);
        unsigned lookups = 0;
        mkwvk_nvn_replay_v2(&test_ops, sizeof test_ops);
        const bool ok = apply_state_run(got, h, p, nullptr, [&] { ++lookups; return got_gen.data(); });
        mkwvk_nvn_replay_v2(nullptr, 0);
        CHECK(ok == (p != start + at));
        CHECK(lookups <= 1);
        return size_t(p - start);
    };
    CHECK(run(0) == stop);
    CHECK(got.bind_gen == 24);
    CHECK(run(stop) == stop);
    CHECK(run(resume) == wait);
    CHECK(got_gen[7] == 25);
    CHECK(run(wait) == wait);
    CHECK(run(short_bind) == short_bind);
    CHECK(run(last) == end);
    CHECK(got.ssbo_gen[7] == 26);
    CHECK(run(end) == end);
}

TEST_CASE("submitted descriptor runs stop at the same byte and generation as scalar replay") {
    mkwvk_nvn_replay_v2(nullptr, 0);
    Stream st;
    const nvn_p_bind_bufs b{0, 5, -1, 3, UINT64_MAX, {{3, 5}, {6, 8}, {7, 9}}};
    st.raw(NOP_BIND_BUFS, &b, 72);
    st.raw(NOP_BIND_BUFS, &b, 72);   // unchanged, first source slot skipped
    const auto single = st.op(NOP_BIND_SSBO, nvn_p_bind_buf{7, 15, 123, 32});
    const nvn_p_bind_bufs next{1, 7, 15, 16, UINT64_MAX, {{55, 66}}};
    const auto array = st.op(NOP_BIND_BUFS, next);
    const nvn_p_bind_bufs empty{};
    st.raw(NOP_BIND_BUFS, &empty, 24);
    const nvn_p_bind_handles handles{7, 31, 2, 0, UINT64_MAX, {11, 12}};
    const auto stop = st.raw(NOP_BIND_IMG, &handles, 40);
    st.raw(NOP_BIND_IMG, &handles, 40);   // repeated, second slot outside image table
    st.op(NOP_BIND_UBO, nvn_p_bind_buf{5, 0, 7, 32});
    st.raw(NOP_BIND_SAMP, &handles, 40);
    st.raw(NOP_BIND_TEX, &handles, 40);
    st.raw(NOP_BIND_BUFS, &b, 72);
    const auto pool = st.op(NOP_SET_SAMP_POOL, nvn_p_set_pool{});
    const auto tex_pool = st.op(NOP_SET_TEX_POOL, nvn_p_set_pool{});
    const auto high_handle = st.op(NOP_BIND_TEX, nvn_p_bind_handles{8, 0, 1, 0, 0, {}});
    const auto short_bind = st.raw(NOP_BIND_IMG, &handles, 32);
    const auto short_prefix = st.raw(NOP_BIND_SAMP, &handles, 16);
    const auto high = st.op(NOP_BIND_UBO, nvn_p_bind_buf{8, 1, 7, 9});
    const auto short_array = st.raw(NOP_BIND_BUFS, &b, 56);
    const auto short_header = st.raw(NOP_BIND_BUFS, &b, 16);
    const auto extra = st.raw(NOP_BIND_BUFS, &b, 88);
    const auto end = st.end();
    st.b.insert(st.b.begin(), 0);   // unaligned
    const auto* start = st.at(1);
    static NvnState ref{}, got{}, initial{};
    ref.bind_gen = UINT64_MAX - 1;
    std::memcpy(&initial, &ref, sizeof ref);
    std::array<uint64_t, 8> ref_gen{}, got_gen{};
    auto buffers = [&](size_t off, size_t limit) {
        return hos_nvn_replay_buffer_run(buffer_slots(got), &got.bind_gen, got.ssbo_gen, got_gen.data(), start + off, limit);
    };
    auto descriptors = [&](size_t off, size_t limit) {
        return hos_nvn_replay_descriptor_run(buffer_slots(got), handle_slots(got), &got.bind_gen, got.ssbo_gen,
                                             got_gen.data(), got.tex_gen, start + off, limit);
    };
    auto prefixes = [&](auto run, size_t until) {
        std::memcpy(&ref, &initial, sizeof ref);
        ref_gen.fill(0);
        size_t at = 0;
        for (size_t limit = 0; limit <= end + 8; ++limit) {
            CAPTURE(limit);
            nvn_op_hdr h;
            std::memcpy(&h, start + at, sizeof h);
            if (at < until && at + h.size == limit) {
                REQUIRE(apply_state<false>(ref, h.op, start + at + 8, h.size - 8, [&] { return ref_gen.data(); },
                                           [](uint64_t, uint64_t&) { std::abort(); }));
                at += h.size;
            }
            std::memcpy(&got, &initial, sizeof got);
            got_gen.fill(0);
            REQUIRE(run(0, limit) == at);
            REQUIRE(got_gen == ref_gen);
            REQUIRE(!std::memcmp(&got, &ref, sizeof got));
        }
    };
    prefixes(buffers, stop);
    CHECK(got.bind_gen == 2);
    CHECK(buffers(0, SIZE_MAX) == stop);
    CHECK(buffers(single, SIZE_MAX) == array - single);   // immediate-only caller
    prefixes(descriptors, pool);
    CHECK(got.bind_gen == 7);
    CHECK(got_gen[5] == 7);
    CHECK(got.ssbo_gen[7] == 2);
    CHECK(got.tex_gen[7] == 6);
    CHECK(descriptors(0, SIZE_MAX) == pool);
    for (size_t off : {pool, tex_pool, high_handle, short_bind, short_prefix, high, short_array, short_header, extra, end}) {
        CHECK(buffers(off, SIZE_MAX) == 0);
        CHECK(descriptors(off, SIZE_MAX) == 0);
    }
}

TEST_CASE("alternating bind dispatch needs a complete next header and stops before a pool") {
    Stream st;
    const nvn_p_bind_handles slot{1, 0, 1, 0, UINT64_MAX, {11}};
    const auto image = st.raw(NOP_BIND_IMG, &slot, 32);
    const auto uniform = st.op(NOP_BIND_UBO, nvn_p_bind_buf{2, 0, 42, 16});
    st.raw(NOP_BIND_SAMP, &slot, 32);
    const auto pool = st.op(NOP_SET_TEX_POOL, nvn_p_set_pool{});
    const auto invalid = st.raw(NOP_BIND_TEX, &slot, 24);   // one handle claimed, none supplied
    st.op(NOP_BIND_SSBO, nvn_p_bind_buf{1, 0, 11, 12});
    st.end();
    st.b.insert(st.b.begin(), 0);   // unaligned
    const auto* start = st.at(1);
    mkwvk_nvn_replay_v2(&test_ops, sizeof test_ops);
    for (auto first : {image, uniform}) {
        nvn_op_hdr h;
        std::memcpy(&h, start + first, sizeof h);
        for (size_t stop = first + h.size; stop <= first + h.size + sizeof h; ++stop) {
            NvnState s{};
            uint64_t stamps[8]{};
            const auto* p = start + first;
            descriptor_runs = 0;
            CHECK(apply_state_run(s, h, p, start + stop, [&] { return stamps; }));
            CHECK(p == start + first + h.size);
            CHECK(descriptor_runs == unsigned(stop == first + h.size + sizeof h));
        }
        NvnState s{};
        uint64_t stamps[8]{};
        const auto* p = start + first;
        unsigned lookups = 0;
        auto gens = [&] { ++lookups; return stamps; };
        if (first == image) {
            CHECK(apply_state_run(s, h, p, nullptr, gens));
            CHECK(p == start + uniform);
            CHECK(lookups == 0);
            std::memcpy(&h, start + uniform, sizeof h);
        }
        CHECK(apply_state_run(s, h, p, nullptr, gens));
        CHECK(p == start + pool);
        CHECK(lookups == 1);
        CHECK(s.bind_gen == (first == image ? 3 : 2));
        CHECK(stamps[2] == s.bind_gen - 1);
        CHECK(s.tex_gen[1] == s.bind_gen);
        p = start + invalid;
        std::memcpy(&h, p, sizeof h);
        CHECK_FALSE(apply_state_run(s, h, p, nullptr, gens));
        CHECK(p == start + invalid);
        CHECK(lookups == 1);
    }
    mkwvk_nvn_replay_v2(nullptr, 0);
}

TEST_CASE("input and raster runs match scalar state up to each byte limit and stop before observable work") {
    mkwvk_nvn_replay_v2(nullptr, 0);
    Stream st;
    const uint32_t fields[]{1, 2, 3, 4, 0, 6};
    for (uint32_t op : {NOP_BIND_STATE, NOP_BIND_VATTR, NOP_BIND_VSTREAM, NOP_BIND_VBUF, NOP_VIEWPORTS, NOP_SCISSOR,
                        NOP_DEPTH_RANGE, NOP_STENCIL, NOP_POLY_OFFSET, NOP_BLEND_COLOR, NOP_PRIMITIVE_RESTART,
                        NOP_DEPTH_CLAMP, NOP_RASTER_DISCARD, NOP_RENDER_ENABLE, NOP_COPY_STRIDE}) {
        REQUIRE(fallback_step(op, nullptr, 0, dispatch_masks()) == FallbackStep::State);
        st.raw(op, fields, sizeof fields);
        st.raw(op, nullptr, 0);
    }
    const auto stop = st.cond(23);
    const auto end = st.end();
    st.b.insert(st.b.begin(), 0);
    const auto* start = st.at(1);
    static NvnState ref{}, got{}, initial{};
    std::memcpy(&initial, &ref, sizeof ref);
    size_t at = 0;
    for (size_t limit = 0; limit <= end + 8; ++limit) {
        CAPTURE(limit);
        nvn_op_hdr h;
        std::memcpy(&h, start + at, sizeof h);
        if (at < stop && at + h.size == limit) {
            REQUIRE(apply_state<false>(ref, h.op, start + at + 8, h.size - 8, [] { return the_gens; },
                                       [](uint64_t, uint64_t&) { std::abort(); }));
            at += h.size;
        }
        std::memcpy(&got, &initial, sizeof got);
        REQUIRE(hos_nvn_replay_state_run(input_slots(got), raster_slots(got), start, limit) == at);
        REQUIRE(!std::memcmp(&ref, &got, sizeof got));
    }
    REQUIRE(hos_nvn_replay_state_run(input_slots(got), raster_slots(got), start, SIZE_MAX) == stop);
    for (uint32_t op : {NOP_END, NOP_DRAW, NOP_DRAW_MESH, NOP_SET_RT, NOP_BIND_PROGRAM, NOP_WAIT_EVENT, NOP_BARRIER}) {
        const nvn_op_hdr h{op, 8};
        REQUIRE(hos_nvn_replay_state_run(input_slots(got), raster_slots(got), (const uint8_t*)&h, SIZE_MAX) == 0);
    }
    for (uint32_t size : {0u, 7u, 9u, UINT32_MAX}) {
        const nvn_op_hdr h{NOP_SCISSOR, size};
        REQUIRE(hos_nvn_replay_state_run(input_slots(got), raster_slots(got), (const uint8_t*)&h, sizeof h) == 0);
    }
}

TEST_CASE("a bind run stops before a pool and a flushed pool run stops before a diagnostic") {
    Stream st;
    for (uint32_t op : {NOP_BIND_TEX, NOP_BIND_SAMP, NOP_BIND_IMG}) {
        for (int n : {0, 1, 2, 31, 32}) {
            nvn_p_bind_handles b{n % 8, op == NOP_BIND_IMG ? 31 : 127, n, 0, UINT64_MAX, {}};
            b.h[0] = 100 + n;
            st.raw(op, &b, 24 + n * 8);
        }
    }
    const auto stop = st.op(NOP_SET_TEX_POOL, nvn_p_set_pool{});
    const auto sampler = st.op(NOP_SET_SAMP_POOL, nvn_p_set_pool{});
    const auto high = st.op(NOP_BIND_IMG, nvn_p_bind_handles{8, 0, 1, 0, 0, {3}});
    const nvn_p_bind_handles pair{2, 0, 2, 0, UINT64_MAX, {11, 12}};
    const auto short_bind = st.raw(NOP_BIND_SAMP, &pair, 32);
    const auto last = st.op(NOP_BIND_TEX, pair);
    const auto end = st.end();
    st.b.insert(st.b.begin(), 0);
    const auto* start = st.at(1);
    static NvnState ref{}, got{}, initial{};
    ref.bind_gen = UINT64_MAX - 2;
    std::memcpy(&initial, &ref, sizeof ref);
    size_t at = 0;
    for (size_t limit = 0; limit <= end + 8; ++limit) {
        nvn_op_hdr h;
        std::memcpy(&h, start + at, 8);
        if (at < stop && at + h.size == limit) {
            REQUIRE(apply_state<false>(ref, h.op, start + at + 8, h.size - 8, [] { return the_gens; },
                                       [](uint64_t, uint64_t&) { std::abort(); }));
            at += h.size;
        }
        std::memcpy(&got, &initial, sizeof got);
        REQUIRE(hos_nvn_replay_handle_run(handle_slots(got), &got.bind_gen, got.tex_gen, start, limit) == at);
        REQUIRE(!std::memcmp(&ref, &got, sizeof got));
    }
    CHECK(got.bind_gen == 9);
    const auto run = [&](size_t off) {
        return hos_nvn_replay_handle_run(handle_slots(got), &got.bind_gen, got.tex_gen, start + off, SIZE_MAX);
    };
    // Neither a partial pool pointer nor an incomplete header invalidates
    // any stage. Complete records invalidate every stage even across wrap.
    for (size_t n = 0; n <= high - stop; ++n) {
        got.bind_gen = UINT64_MAX;
        std::fill_n(got.tex_gen, 8, 41);
        const auto pools = n / (sampler - stop);
        REQUIRE(hos_nvn_replay_handle_run(handle_slots(got), &got.bind_gen, got.tex_gen, start + stop, n) ==
                pools * (sampler - stop));
        CHECK(got.bind_gen == UINT64_MAX + pools);
        for (auto stamp : got.tex_gen) CHECK(stamp == (pools ? got.bind_gen : 41));
    }
    const auto before = got.bind_gen;
    CHECK(run(stop) == high - stop);
    CHECK(run(sampler) == high - sampler);
    CHECK(run(high) == 0);
    CHECK(run(short_bind) == 0);
    CHECK(run(last) == end - last);
    CHECK(got.tex[2][1] == 12);
    CHECK(got.tex_gen[2] == before + 4);   // three pool invalidations and the last bind
    CHECK(run(end) == 0);
}

TEST_CASE("counter batches stop before waits, incomplete records and the explicit end") {
    Stream st;
    const uint64_t passed = NVN_COUNTER_TYPE_SAMPLES_PASSED;
    const uint64_t written = passed | NVN_COUNTER_WRITTEN;
    st.raw(NOP_RESET_COUNTER, &written, 8);
    const size_t reset = st.raw(NOP_RESET_COUNTER, &passed, 8);
    const size_t report = st.report(0x100, written);
    const size_t stop = st.op(NOP_WAIT_EVENT, nvn_p_wait_event{});
    const size_t resume = st.reset();
    const size_t end = st.end();
    static NvnState s;
    for (size_t limit = 0; limit <= st.b.size(); ++limit) {
        s.samples_passed = 71;
        s.occ_on = false, s.occ_first = 2, s.occ_next = 12, s.occ_limit = 24;
        const auto n = hos_nvn_plan_counters(query_state(s), &s.samples_passed, st.at(0), limit);
        const auto expected = limit >= stop ? stop : limit >= report ? report : limit >= reset ? reset : 0;
        CHECK(n == expected);
        CHECK(s.samples_passed == (limit >= report ? 0u : 71u));
        CHECK(s.occ_first == (limit >= report ? 12u : 2u));
        CHECK(s.occ_on == (limit >= report && limit < stop));
    }
    CHECK(hos_nvn_plan_counters(query_state(s), &s.samples_passed, st.at(resume), SIZE_MAX) == end - resume);
    CHECK(s.occ_on);
    CHECK(hos_nvn_plan_counters(query_state(s), &s.samples_passed, st.at(end), SIZE_MAX) == 0);
    const nvn_op_hdr malformed{NOP_REPORT_COUNTER, 4};
    CHECK(hos_nvn_plan_counters(query_state(s), &s.samples_passed, reinterpret_cast<const uint8_t*>(&malformed), 8) == 0);
    CHECK(s.occ_on);
}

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
            mkwvk_nvn_replay_v2(&test_ops, sizeof test_ops);
            const bool listed = bh_note_waits(handles, 3, &got);
            mkwvk_nvn_replay_v2(nullptr, 0);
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
        if (rust) mkwvk_nvn_replay_v2(&test_ops, sizeof test_ops);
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
        mkwvk_nvn_replay_v2(nullptr, 0);
        std::printf("submit waits: 3 submissions with 387 waits, mode %d, %u decoder calls\n", rust, capture_calls);
        CHECK(capture_calls == (rust ? 3u : 0u));
    }
}
#endif

namespace queue_fixture {
static std::mutex replay_mu;
#include "cut/part_lifecycle.inc"
#include "cut/part_queues.inc"

#ifdef LS_NVN_PARITY
extern "C" nvn_lifecycle* hos_nvn_lifecycle_create();
extern "C" void hos_nvn_lifecycle_destroy(nvn_lifecycle*);
extern "C" void hos_nvn_lifecycle_select(nvn_lifecycle*, uint64_t*, uint64_t*, uint64_t*, uint64_t*, uint64_t*);
extern "C" void hos_nvn_lifecycle_release(nvn_lifecycle*, uint64_t);
extern "C" int hos_nvn_lifecycle_contains(const nvn_lifecycle*, uint64_t);
extern "C" nvn_ub_append_fn hos_nvn_lifecycle_ub_append;
extern "C" nvn_ub_trim_fn hos_nvn_lifecycle_ub_trim;
extern "C" nvn_ub_entry_fn hos_nvn_lifecycle_ub_entry;
extern "C" nvn_ub_search_fn hos_nvn_lifecycle_ub_search;
extern "C" nvn_ub_apply_fn hos_nvn_lifecycle_ub_apply;
extern "C" nvn_fence_create_fn hos_nvn_fence_create;
extern "C" nvn_fence_destroy_fn hos_nvn_fence_destroy;
extern "C" nvn_fence_submit_fn hos_nvn_fence_submit;
extern "C" nvn_fence_lookup_fn hos_nvn_fence_lookup;
extern "C" nvn_signals_create_fn hos_nvn_signals_create;
extern "C" nvn_signals_destroy_fn hos_nvn_signals_destroy;
extern "C" nvn_signals_enqueue_fn hos_nvn_signals_enqueue;
extern "C" nvn_signals_pending_fn hos_nvn_signals_pending;
extern "C" nvn_signals_ack_fn hos_nvn_signals_ack;
extern "C" nvn_signals_uncaptured_fn hos_nvn_signals_uncaptured;
static unsigned created, destroyed;
static const nvn_lifecycle_ops lifecycle_ops{
    [] { ++created; return hos_nvn_lifecycle_create(); },
    [](nvn_lifecycle* p) { ++destroyed; hos_nvn_lifecycle_destroy(p); },
    hos_nvn_lifecycle_select, hos_nvn_lifecycle_release, hos_nvn_lifecycle_contains,
    hos_nvn_lifecycle_ub_append, hos_nvn_lifecycle_ub_trim, hos_nvn_lifecycle_ub_entry,
    hos_nvn_lifecycle_ub_search, hos_nvn_lifecycle_ub_apply,
    hos_nvn_fence_create, hos_nvn_fence_destroy, hos_nvn_fence_submit, hos_nvn_fence_lookup,
    hos_nvn_signals_create, hos_nvn_signals_destroy, hos_nvn_signals_enqueue,
    hos_nvn_signals_pending, hos_nvn_signals_ack, hos_nvn_signals_uncaptured,
    hos_nvn_events_create, hos_nvn_events_destroy, hos_nvn_events_apply, hos_nvn_events_status, hos_nvn_events_signal};

TEST_CASE("the queue lifecycle chooses one owner before any write and returns it exactly once") {
    const unsigned before = created, dropped = destroyed;
    const auto install = [](ReplayLifecycle& l) { return l.install(&lifecycle_ops, sizeof lifecycle_ops, &test_ops); };
    auto other = lifecycle_ops;
    ReplayLifecycle control;
    CHECK_FALSE(control.install(nullptr, 0, &test_ops));
    CHECK_FALSE(control.install(&lifecycle_ops, sizeof lifecycle_ops, nullptr));
    CHECK_FALSE(control.install(&lifecycle_ops, sizeof lifecycle_ops - 1, &test_ops));
    CHECK_FALSE(control.install(&lifecycle_ops, offsetof(nvn_lifecycle_ops, ub_append), &test_ops));
    CHECK_FALSE(control.install(&lifecycle_ops, offsetof(nvn_lifecycle_ops, fence_create), &test_ops));
    CHECK_FALSE(control.install(&lifecycle_ops, offsetof(nvn_lifecycle_ops, signals_create), &test_ops));
    CHECK_FALSE(control.install(&lifecycle_ops, offsetof(nvn_lifecycle_ops, events_create), &test_ops));
    for (int field = 0; field < 20; ++field) {
        other = lifecycle_ops;
        switch (field) {
        case 0: other.ub_append = nullptr; break;
        case 1: other.ub_trim = nullptr; break;
        case 2: other.ub_entry = nullptr; break;
        case 3: other.ub_search = nullptr; break;
        case 4: other.ub_apply = nullptr; break;
        case 5: other.fence_create = nullptr; break;
        case 6: other.fence_destroy = nullptr; break;
        case 7: other.fence_submit = nullptr; break;
        case 8: other.fence_lookup = nullptr; break;
        case 9: other.signals_create = nullptr; break;
        case 10: other.signals_destroy = nullptr; break;
        case 11: other.signals_enqueue = nullptr; break;
        case 12: other.signals_pending = nullptr; break;
        case 13: other.signals_ack = nullptr; break;
        case 14: other.signals_uncaptured = nullptr; break;
        case 15: other.events_create = nullptr; break;
        case 16: other.events_destroy = nullptr; break;
        case 17: other.events_apply = nullptr; break;
        case 18: other.events_status = nullptr; break;
        case 19: other.events_signal = nullptr; break;
        }
        CHECK_FALSE(control.install(&other, sizeof other, &test_ops));
    }
    ReplayLifecycle inline_first;
    CHECK(inline_first.uniform_ops(true) == nullptr);
    CHECK_FALSE(install(inline_first));
    other = lifecycle_ops;
    other.contains = nullptr;
    CHECK_FALSE(control.install(&other, sizeof other, &test_ops));
    other = lifecycle_ops;
    other.create = []() -> nvn_lifecycle* { return nullptr; };
    CHECK_FALSE(control.install(&other, sizeof other, &test_ops));
    control.release(17);
    CHECK_FALSE(install(control));
    CHECK(control.contains(17));
    CHECK(created == before);
    {
        ReplayLifecycle rust;
        REQUIRE(install(rust));
        rust.release(42);
        REQUIRE(install(rust));
        other = lifecycle_ops;
        CHECK_FALSE(rust.install(&other, sizeof other, &test_ops));
        const auto other_host = test_ops;
        CHECK_FALSE(rust.install(&lifecycle_ops, sizeof lifecycle_ops, &other_host));
        CHECK_FALSE(rust.install(nullptr, 0, nullptr));
        CHECK(rust.contains(42));
        CHECK_FALSE(rust.contains(17));
        CHECK(created == before + 1);
        CHECK(destroyed == dropped);
    }
    CHECK(destroyed == dropped + 1);
}
#endif

namespace fence_fixture {
// Instrument the control's reverse map only, excluding any map sentinel
// allocated during construction. Rust checks its own capacity across wraps.
static size_t allocations;
template <class T> struct NodeAlloc {
    using value_type = T;
    NodeAlloc() = default;
    template <class U> NodeAlloc(const NodeAlloc<U>&) noexcept {}
    template <class U> bool operator==(const NodeAlloc<U>&) const noexcept { return true; }
    T* allocate(size_t n) {
        ++allocations;
        return std::allocator<T>{}.allocate(n);
    }
    void deallocate(T* p, size_t n) noexcept { std::allocator<T>{}.deallocate(p, n); }
};
using CountedOwners = std::map<uint64_t, uint64_t, std::less<uint64_t>, NodeAlloc<std::pair<const uint64_t, uint64_t>>>;
static std::mutex sync_order_mu;
static std::atomic<const nvn_lifecycle_ops*> published_lifecycle_ops;
static bool threaded, ordered = true, disabled;
bool async_on() { return threaded; }
bool sync_waits_on() { return ordered; }
bool per_queue_fences_off() { return disabled; }
uint64_t fence() { return 100; }
struct Run {
    uint64_t value;
    bool blocked() const { return value != 0; }
    uint64_t oldest() const { return value; }
};
static std::unordered_map<uint64_t, Run> qruns;
#include "cut/part_fences.inc"

#ifdef LS_NVN_PARITY
static unsigned made, dropped;
static bool reject_create, reject_submit;
static const nvn_lifecycle_ops counted = [] {
    auto table = lifecycle_ops;
    table.fence_create = []() -> nvn_fence_history* {
        if (reject_create) return nullptr;
        ++made;
        return hos_nvn_fence_create();
    };
    table.fence_destroy = [](nvn_fence_history* p) {
        ++dropped;
        hos_nvn_fence_destroy(p);
    };
    table.fence_submit = [](nvn_fence_history* p, uint64_t queue, uint64_t value) {
        return reject_submit ? 0 : hos_nvn_fence_submit(p, queue, value);
    };
    return table;
}();

TEST_CASE("the first named submission pins fence ownership even after a reset or refusal") {
    const unsigned start = made, end = dropped;
    published_lifecycle_ops = &counted;
    QueueFences fallback;
    reject_create = true;
    fallback.submit(1, 21);
    reject_create = false;
    fallback.submit(1, 22);
    uint64_t out = 0;
    CHECK((fallback.lookup(1, true, out) && out == 22 && made == start));
    {
        QueueFences rust;
        rust.submit(1, 10);
        REQUIRE(made == start + 1);
        published_lifecycle_ops = nullptr;
        reject_submit = true;
        bool refused = false;
        try {
            rust.submit(1, 11);
        } catch (const std::bad_alloc&) {
            refused = true;
        }
        reject_submit = false;
        CHECK(refused);
        CHECK((rust.lookup(1, true, out) && out == 10));
        CHECK_FALSE(rust.lookup(11, false, out));
        CHECK(out == 10);
        rust.submit(1, 12);
        CHECK((rust.lookup(12, false, out) && out == 1));
        CHECK((made == start + 1 && dropped == end));
    }
    CHECK(dropped == end + 1);
}
#endif

TEST_CASE("per-queue fence lookups retain the largest 8192 values and never force unrelated waits") {
    constexpr uint64_t a = 7, b = 0x100000007ull, c = 9;
    published_lifecycle_ops = nullptr;
    QueueFences control;
    control.submit(a, 0);
    queue_fences.submit(0, 77);
    CHECK(fence_q(a) == 100);
#ifdef LS_NVN_PARITY
    const unsigned before = made;
    published_lifecycle_ops = &counted;
#endif
    queue_fences.submit(a, 0);
#ifdef LS_NVN_PARITY
    REQUIRE(made == before + 1);
#endif
    CHECK(fence_q(a) == 0);
    CHECK(fence_q(0) == 100);
    CHECK_FALSE(queue_recorded(77));
    threaded = true;
    CHECK(fence_q(a) == 100);
    threaded = false;
    ordered = false;
    CHECK(fence_q(a) == 100);
    ordered = true;
    disabled = true;
    CHECK(fence_q(a) == 100);
    disabled = false;

    size_t old_nodes = 0, new_nodes = 0;
    const auto compare = [&](uint64_t key, bool by_queue) {
        uint64_t old = 42, now = 42;
        const bool found = control.lookup(key, by_queue, old);
        REQUIRE(queue_fences.lookup(key, by_queue, now) == found);
        REQUIRE(now == old);
    };
    const auto submit = [&](uint64_t queue, uint64_t value) {
        const auto start = allocations;
        control.submit(queue, value);
        const auto mid = allocations;
        queue_fences.submit(queue, value);
        old_nodes += mid - start;
        new_nodes += allocations - mid;
        compare(queue, true);
        compare(value, false);
    };
    for (uint64_t i = 1; i <= 3 * 8192; ++i) {
        submit(i & 1 ? b : c, i * 3);
        compare(i * 3 - 1, false);   // a hole
        if (i >= 8192) compare((i - 8192) * 3, false);
    }
    std::printf("24576 named submits, C++ reverse-map allocations %zu -> %zu\n", old_nodes, new_nodes);
    CHECK(old_nodes >= 24576);
#ifdef LS_NVN_PARITY
    CHECK(new_nodes == 0);
#else
    CHECK(new_nodes == old_nodes);
#endif
    CHECK(fence_q(a) == 0);   // Its last submission no longer has a reverse entry.
    CHECK_FALSE(queue_recorded(0));
    // Replace a duplicate, fill a hole, and wrap. Evict by value, not age.
    submit(b, 60000);
    submit(c, 60001);
    submit(b, UINT64_MAX);
    submit(c, 1);
    for (uint64_t v = 49000; v < 74000; ++v) compare(v, false);
    CHECK_FALSE(queue_recorded(1));
    CHECK(fence_q(c) == 1);
    qruns[c].value = 1;
    CHECK(queue_recorded(60000));
    CHECK_FALSE(queue_recorded(60001));
    qruns[b].value = 60000;
    CHECK_FALSE(queue_recorded(60000));
    qruns[b].value = 60001;
    CHECK(queue_recorded(60000));
    qruns[b].value = 0;
    CHECK(queue_recorded(UINT64_MAX));
}
}  // namespace fence_fixture

TEST_CASE("queue switches clone bindings once and keep query runs and all stage stamps separate") {
    constexpr uint64_t a = 7, b = 0x100000007ull;
    const nvn_replay_ops* routes[] = {nullptr,
#ifdef LS_NVN_PARITY
                                      &test_ops,
#endif
    };
    for (const auto* ops : routes) {
        mkwvk_nvn_replay_v2(ops, ops ? sizeof *ops : 0);
        REQUIRE(cur_state == &state);
#ifdef LS_NVN_PARITY
        if (ops) REQUIRE(mkwvk_nvn_lifecycle_v1(&lifecycle_ops, sizeof lifecycle_ops));
        if (ops) CHECK(published_lifecycle_ops.load() == &lifecycle_ops);
#endif
        uint64_t epoch = 0;
        const auto change = [&](uint64_t queue) {
            use_queue_state(queue);
            epoch += uint64_t{1} << 32;
            CHECK(cur_state->bind_gen == epoch);
            CHECK(cur_state->rt_serial == epoch);
            CHECK(state_ubo_gen(*cur_state) == cur_ubo_gen);
            for (int k = 0; k < kNvnStages; ++k) {
                CHECK(cur_state->tex_gen[k] == epoch);
                CHECK(cur_state->ssbo_gen[k] == epoch);
                CHECK(cur_ubo_gen[k] == epoch);
            }
        };
        state.tex[7][127] = 17;
        state.occ_on = state.occ_color = state.occ_overflow = true;
        state.occ_first = 30;
        state.occ_next = 31;
        state_ubo_gen_arr.fill(123);
        change(a);
        auto* const first = cur_state;
        auto* const stamps = cur_ubo_gen;
        CHECK(first->tex[7][127] == 17);
        CHECK_FALSE(first->occ_on);
        CHECK_FALSE(first->occ_overflow);
        CHECK_FALSE(first->occ_color);
        CHECK(first->occ_first == 31);
        CHECK(occ_open_oldest(first) == 30);
        first->occ_on = true;
        first->occ_first = 8;
        first->tex[7][127] = 29;
        stamps[7] = 42;
        use_queue_state(a);
        CHECK(cur_state == first);
        CHECK(cur_state->bind_gen == epoch);
        CHECK(cur_ubo_gen[7] == 42);
        change(b);
        CHECK(cur_state->tex[7][127] == 29);
        CHECK_FALSE(cur_state->occ_on);
        CHECK(occ_open_oldest(cur_state) == 8);
        cur_state->tex[7][127] = 51;
        qstates.rehash(qstates.bucket_count() * 2);
        q_ubo_gens.rehash(q_ubo_gens.bucket_count() * 2);
        CHECK(state_ubo_gen(*first) == stamps);
        CHECK(ubo_gen_for(*first)[7] == 42);
        CHECK(state_ubo_gen(state)[7] == 123);
        change(a);
        CHECK(cur_state == first);
        CHECK(cur_ubo_gen == stamps);
        CHECK(cur_state->tex[7][127] == 29);
        CHECK(cur_state->occ_on);
        change(0);
        CHECK(cur_state == &state);
        CHECK(cur_state->tex[7][127] == 17);
        CHECK(qstates.size() == 2);
        CHECK(q_ubo_gens.size() == 2);
        q_ubo_gens.clear();
        qstates.clear();
        mkwvk_nvn_replay_v2(nullptr, 0);
#ifdef LS_NVN_PARITY
        CHECK_FALSE(mkwvk_nvn_lifecycle_v1(&lifecycle_ops, sizeof lifecycle_ops));
        mkwvk_nvn_replay_v2(&test_ops, sizeof test_ops);
        CHECK(mkwvk_nvn_lifecycle_v1(&lifecycle_ops, sizeof lifecycle_ops) == int(ops != nullptr));
        change(a);
        change(0);
        q_ubo_gens.clear();
        qstates.clear();
        mkwvk_nvn_replay_v2(nullptr, 0);
#endif
        // Emulate a fresh renderer for the other arm. Production never switches a live owner.
        std::destroy_at(&replay_lifecycle);
        std::construct_at(&replay_lifecycle);
    }
}
}  // namespace queue_fixture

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
    // Test every prefix, including partial addresses and ignored bytes beyond the record.
    uint8_t bytes[49]{};
    for (uint32_t at = 0; at < 48; ++at) {
        bytes[at + 1] = 0x80;
        for (uint32_t n = 0; n <= 48; ++n) {
            const bool direct = at < 24 || at >= 40 || n <= at;
            const auto step = fallback_step(NOP_DRAW_MESH, bytes + 1, n, dispatch_masks());
            CHECK(step == (direct ? FallbackStep::Direct : FallbackStep::Flush));
            unsigned queries = 0;
            CHECK_FALSE(fallback_batch_goes_on(step, [&] { ++queries; return false; }));
            CHECK(queries == unsigned(direct));
        }
        bytes[at + 1] = 0;
    }
    for (const uint32_t op : {uint32_t(NOP_RESET_COUNTER), uint32_t(NOP_REPORT_COUNTER), uint32_t(NOP_BIND_TEX),
                              uint32_t(NOP_SET_TEX_POOL), uint32_t(NOP_SET_SAMP_POOL),
                              uint32_t(NOP_UPDATE_UB), uint32_t(NOP_BARRIER), uint32_t(NOP_WAIT_EVENT), UINT32_MAX}) {
        const auto step = fallback_step(op, nullptr, 0, dispatch_masks());
        const bool state = op == NOP_RESET_COUNTER || op == NOP_REPORT_COUNTER || op == NOP_BIND_TEX;
        CHECK(step == (state ? FallbackStep::State : FallbackStep::Flush));
        CHECK(fallback_batch_goes_on(step, [] { FAIL("only a direct mesh draw can query room"); return true; }) == state);
    }
    static NvnState s;
    std::memcpy(&s, &s0, sizeof s);
    s.has_prog = true;
    // The address fields of a short mesh record are zero. Deciding whether to
    // flush the previous batch and queue this draw needs only one decode.
    fresh();
    plan.fallback_capacity = 8;
    Stream run;
    const nvn_p_draw_mesh mesh{1, 1, 1, 0, 0, 0, 0, 0};
    for (int i = 0; i < 128; ++i) run.raw(NOP_DRAW_MESH, &mesh, offsetof(nvn_p_draw_mesh, indirect));
    run.end();
    short_copies = mesh_checks = 0;
    plan_run(plan, s, gens0, run.at(0), nullptr, false);
    CHECK(short_copies + mesh_checks == 128);
    const uint8_t data[16] = {1};
    const nvn_p_update_ub ub{0x500, 16};
    struct Case { uint32_t capacity; bool state_between; bool cut_at_mesh; const char* what; uint32_t pool = 0; };
    for (const Case& c : {Case{8, true, true, "queued, a texture bind between"},
                          Case{8, true, false, "texture pool after a bind draws the batch", NOP_SET_TEX_POOL},
                          Case{8, true, false, "sampler pool after a bind draws the batch", NOP_SET_SAMP_POOL},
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
        if (c.pool) st.op(c.pool, nvn_p_set_pool{});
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
    for (int mask : {0, 0xF, 0x10, -1}) {
        Stream st;
        st.op(NOP_CLEAR_COLOR, nvn_p_clear_color{0, mask, {0, 0, 0, 0}});
        st.draws(40);
        st.end();
        plan_run(plan, s, gens0, st.at(0), nullptr, false);
        const int cuts = (mask & 0xF) ? 0 : 1;
        PCHECK((int)plan.n == cuts, "a colour clear of mask %#x: %d cuts, not %d", mask, (int)plan.n, cuts);
    }
    for (int mask : {0, 1, 0x100, -1}) {
        Stream st;
        st.op(NOP_CLEAR_DS, nvn_p_clear_ds{0.25f, 0, 3, mask});
        st.draws(40);
        st.end();
        plan_run(plan, s, gens0, st.at(0), nullptr, false);
        PCHECK((int)plan.n == !mask, "a stencil mask %#x led to %d cuts", mask, (int)plan.n);
    }
    // Both operations are short. Once a pass is open, later clears cannot
    // change the planner's decision until another command closes the pass.
    Stream repeated;
    const uint32_t words[]{0, 1};
    for (int i = 0; i < 128; ++i) {
        repeated.raw(NOP_CLEAR_COLOR, words, sizeof words);
        repeated.raw(NOP_CLEAR_DS, words, sizeof words);
    }
    repeated.end();
    for (bool enabled : {false, true}) {
        s.render_enabled = enabled;
        short_copies = clear_calls = 0;
        plan_run(plan, s, gens0, repeated.at(0), nullptr, false);
        std::printf("plan clears: enabled %d, %u short copies, %u Rust calls\n", enabled, short_copies, clear_calls);
        PCHECK(short_copies == unsigned(enabled && !replay_ops.load()), "unexpected clear copies %u", short_copies);
        PCHECK(clear_calls == unsigned(enabled && replay_ops.load()), "unexpected clear calls %u", clear_calls);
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

static void planned_binds() {
    fresh();
    Stream st;
    for (int i = 0; i < 128; ++i)
        st.op(i % 2 ? NOP_BIND_UBO : NOP_BIND_SSBO, nvn_p_bind_buf{i % 8, i % 16, uint64_t(i + 1), 256});
    for (int i = 0; i < 128; ++i) {
        const uint32_t ops[]{NOP_BIND_TEX, NOP_BIND_SAMP, NOP_BIND_IMG};
        if (i % 16 == 0) st.op(i % 32 ? NOP_SET_SAMP_POOL : NOP_SET_TEX_POOL, nvn_p_set_pool{});
        const nvn_p_bind_handles b{i % 8, i % 32, 1, 0, UINT64_MAX, {uint64_t(i + 1)}};
        st.raw(ops[i % 3], &b, 32);
    }
    for (int i = 0; i < 64; ++i) {
        st.op(NOP_BIND_STATE, nvn_p_bind_state{2, {uint8_t(i + 1)}});
        st.op(NOP_SCISSOR, nvn_p_scissor{i, 1, 200, 300});
    }
    st.dispatch();
    const auto at = st.end();
    part_work = 31;
#ifdef LS_NVN_PARITY
    scalar_binds = buffer_runs = scalar_handles = handle_runs = 0;
    scalar_state = state_runs = 0;
#endif
    plan_run(plan, s0, gens0, st.at(0), st.at(at), false);
    PCHECK(plan.n == 1 && plan.cuts[0].at == st.at(at), "immediate binds moved a cut");
#ifdef LS_NVN_PARITY
    const unsigned planned = scalar_handles;
#endif
    const int d = replay_model(st, 0, s0, gens0, plan);
    PCHECK(d == 0, "%d cuts differ after immediate binds", d);
#ifdef LS_NVN_PARITY
    if (replay_ops.load()) {
        std::printf("immediate buffer callbacks: scalar replay %u, planner runs %u\n", scalar_binds, buffer_runs);
        PCHECK(scalar_binds == 128 && buffer_runs == 1, "scalar replay and planner did not visit the same run");
        std::printf("handle callbacks: scalar replay %u, planner scalar %u, runs %u\n",
                    scalar_handles - planned, planned, handle_runs);
        PCHECK(scalar_handles - planned == 136 && planned == 0 && handle_runs == 1, "unexpected handle calls");
        std::printf("state callbacks: scalar replay %u, planner runs %u\n", scalar_state, state_runs);
        PCHECK(scalar_state == 128 && state_runs == 1, "input and raster updates were not grouped");
    }
#endif
}

static void planned_descriptor_binds(uint32_t first) {
    fresh();
    Stream st;
    for (int i = 0; i < 64; ++i) {
        const nvn_p_bind_bufs b{i % 2, i % 8, i % 16, 2, UINT64_MAX,
                                {{uint64_t(i + 1), 256}, {uint64_t(i + 2), 128}}};
        const nvn_p_bind_handles h{i % 8, i % 32, 1, 0, UINT64_MAX, {uint64_t(i + 4)}};
        const uint32_t ops[]{NOP_BIND_TEX, NOP_BIND_IMG, NOP_BIND_SAMP};
        if (first == NOP_BIND_BUFS) st.raw(NOP_BIND_BUFS, &b, 56);
        if (first == NOP_BIND_TEX) st.raw(ops[i % 3], &h, 32);
        st.op(i % 2 ? NOP_BIND_UBO : NOP_BIND_SSBO, nvn_p_bind_buf{i % 8, i % 16, uint64_t(i + 3), 64});
        if (first != NOP_BIND_TEX) st.raw(ops[i % 3], &h, 32);
    }
    st.dispatch();
    const auto at = st.end();
    part_work = 31;
#ifdef LS_NVN_PARITY
    scalar_binds = buffer_runs = scalar_handles = handle_runs = descriptor_runs = 0;
#endif
    plan_run(plan, s0, gens0, st.at(0), st.at(at), false);
    PCHECK(plan.n == 1 && plan.cuts[0].at == st.at(at), "submitted binds moved a cut");
#ifdef LS_NVN_PARITY
    const unsigned planned = scalar_binds + scalar_handles;
#endif
    const int d = replay_model(st, 0, s0, gens0, plan);
    PCHECK(d == 0, "%d cuts differ after submitted binds", d);
#ifdef LS_NVN_PARITY
    if (replay_ops.load()) {
        std::printf("mixed descriptor callbacks: scalar replay %u, planner scalar %u, runs %u\n",
                    scalar_binds + scalar_handles - planned, planned, buffer_runs + handle_runs + descriptor_runs);
        const unsigned binds = first == NOP_BIND_BUFS ? 128 : 64;
        PCHECK(scalar_binds == binds && scalar_handles == 64 && planned == 0 && !buffer_runs && !handle_runs && descriptor_runs == 1,
               "first op %u: replay %u buffers and %u handles, planner %u scalar, %u buffer, %u handle, %u mixed",
               first, scalar_binds, scalar_handles, planned, buffer_runs, handle_runs, descriptor_runs);
    }
#endif
}

static void planned_buffer_arrays() {
    for (auto first : {NOP_BIND_BUFS, NOP_BIND_SSBO, NOP_BIND_TEX}) planned_descriptor_binds(first);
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

static void planned_counters() {
    fresh();
    static NvnState s;
    std::memcpy(&s, &s0, sizeof s);
    s.samples_passed = 574;
    s.occ_on = s.occ_color = s.occ_overflow = true;
    s.occ_first = 2, s.occ_next = 12, s.occ_limit = 24;
    const uint64_t passed = NVN_COUNTER_TYPE_SAMPLES_PASSED;
    const uint64_t written = passed | NVN_COUNTER_WRITTEN;
    for (unsigned pairs : {0u, 128u}) {
        Stream st;
        for (unsigned i = 0; i < pairs; ++i) {
            st.raw(NOP_RESET_COUNTER, &passed, 8);
            st.raw(NOP_REPORT_COUNTER, &written, 8);
        }
        st.raw(NOP_REPORT_COUNTER, &written, 8);  // close despite the high bit
        st.raw(NOP_RESET_COUNTER, &written, 8);   // never reset with that bit
        st.dispatch();
        const auto end = st.end();
        part_work = 31;
        short_copies = 0;
#ifdef LS_NVN_PARITY
        counter_batches = 0;
#endif
        plan_run(plan, s, gens0, st.at(0), nullptr, false);
        PCHECK(plan.n == 1 && plan.cuts[0].at == st.at(end), "counter sequence moved a cut");
        if (!plan.n) continue;
        const auto& out = plan.cuts[0].s;
        PCHECK(!out.occ_on && !out.occ_overflow && out.occ_color == !pairs, "bad report close");
        PCHECK(out.occ_next == 12 && out.occ_first == (pairs ? 12 : 2), "bad reset range");
        PCHECK(out.samples_passed == (pairs ? 0u : 574u), "bad reset of the draw count");
        PCHECK(occ_pending.empty(), "planning retired live queries");
        std::printf("counter plan: %u records, %u short copies\n", 2 * pairs + 2, short_copies);
        PCHECK(short_copies == (replay_ops.load() ? 0u : 2 * pairs + 2), "unexpected counter copies %u", short_copies);
#ifdef LS_NVN_PARITY
        PCHECK(counter_batches == unsigned(replay_ops.load() != nullptr), "unexpected counter batches %u", counter_batches);
#endif
    }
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
    // A run starting on a sampler must not consume the deliberately skipped texture.
    st.op(NOP_BIND_SAMP, nvn_p_bind_handles{1, 0, 1, 0, 0, {3}});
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
                            occlusion, planned_binds, planned_buffer_arrays, planned_counters, clears, hooks, fault, fields})
            c();
    };
    walk();
#ifdef LS_NVN_PARITY
    mkwvk_nvn_replay_v2(&test_ops, sizeof test_ops);
    REQUIRE(mkwvk_nvn_dispatch_v1(&test_dispatch, sizeof test_dispatch));
    walk();
    mkwvk_nvn_replay_v2(nullptr, 0);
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
    if (!src_has(loop, "group_state = !note_ops && !plan_on && !env_on(\"RX_VK_LOG_MESH_BINDS\") && !env_on(\"RX_VK_LOG_DEFERRED\")") ||
        !src_has(loop, "if (group_state && apply_state_run(s, h, p, end,"))
        return "state runs must preserve per-op diagnostics and readback splits";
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

TEST_CASE("replay and planner share state updates and compare every NvnState member but grid") {
    const std::string replay = read_repo_file("gpu/vk/vk_replay.cpp");
    CHECK(source_problem(replay) == "");
    CHECK(src_has(replay, "constexpr uint64_t kOccPool = 1 << 16;"));
    const std::pair<const char*, const char*> controls[] = {   // (the source check has teeth)
        {"PLAN_FIELD(tex), ", ""},
        {"group_state = !note_ops && !plan_on", "group_state = !plan_on"},
        {" && !env_on(\"RX_VK_LOG_DEFERRED\")", ""},
        {"        case NOP_BEGIN: case NOP_JUMP: case NOP_CALL: break;\n        // ---- memory the stream writes",
         "        case NOP_BEGIN: case NOP_JUMP: case NOP_CALL: break;\n        case NOP_STENCIL: break;\n        // ---- memory the stream writes"}};
    for (const auto& [from, to] : controls) {
        REQUIRE(src_count(replay, from) == 1);
        std::string broken = replay;
        broken.replace(broken.find(from), std::strlen(from), to);
        CHECK(source_problem(broken) != "");
    }
}
