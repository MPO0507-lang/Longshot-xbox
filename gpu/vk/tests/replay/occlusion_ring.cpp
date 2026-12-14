// Real occlusion counts (RX_VK_OCC_QUERIES): vk_replay.cpp's query ring and vk_draw.cpp's OccGuard, cut, over a fake pool,
// command buffer and guest memory. A count not known for sure stays "visible" (4096): a wrong 0 hides an object in view.
// Covers the ring's numbering across queues, its harvest and resets, the slot's newest report, occlusion_copy's reads.
#include "check.h"
#include "std_all.h"
#include "src_rules.h"
#include "gpu/render/rx_nvn.h"
#include <regex>
#include <span>
#define EXPECT(x) CHECK_MESSAGE((x), #x)
typedef struct VkQueryPool_T* VkQueryPool;
typedef struct VkCommandBuffer_T* VkCommandBuffer;
typedef int VkResult;
typedef struct VkDevice_T* VkDevice;
typedef struct VkBuffer_T* VkBuffer;
typedef struct VmaAllocation_T* VmaAllocation;
#define VK_NULL_HANDLE nullptr
#define VK_SUCCESS 0
#define VK_NOT_READY 1
#define VK_QUERY_RESULT_64_BIT 1
#define VK_QUERY_RESULT_WITH_AVAILABILITY_BIT 4
#define VK_QUERY_CONTROL_PRECISE_BIT 1
#define VK_DRIVER_ID_INTEL_PROPRIETARY_WINDOWS 5
#define VK_PHYSICAL_DEVICE_TYPE_DISCRETE_GPU 2
void logf(const char*, ...) {}
void occ_list_log() {}
struct {
    VkDevice device = nullptr;
    bool occlusion_precise = true;
    struct { bool occ_copy = true; } policy;
} dev;
struct NvnState {
    bool render_enabled = true, raster_discard = false;
    struct { uint32_t mask = 0; } chmask;   // (no colour written: the game's depth-only boxes)
    uint64_t samples_passed = 0;
    uint64_t occ_next = 0, occ_first = 0, occ_limit = 0;
    bool occ_on = false, occ_overflow = false, occ_color = false;
};
struct DrawArgs {
    bool indirect = false;
    int groups[3] = {0, 1, 1};
    uint32_t first_task = 0;
    VkQueryPool occ_pool = VK_NULL_HANDLE;
    uint32_t occ_query = 0;
};
struct Q { uint64_t count = 0; bool avail = false; };
std::vector<Q> gpu(1 << 16);
std::map<uint64_t, uint64_t> guest;
uint64_t done_value = 0, rec_part_next = 0;
uint64_t completed() { return done_value; }
size_t guest_reads, retries_left;
struct {
    static int gpu_read(uint64_t a, void* d, uint64_t n) {
        ++guest_reads;
        uint64_t v = guest[a];
        std::memcpy(d, &v, n);
        return 1;
    }
    uint64_t gpu_guest(uint64_t a) { return a; }
} host_obj, *host = &host_obj;
int guest_cpu_write(uint64_t a, const void* s, uint64_t n) {
    EXPECT(retries_left == 0);
    uint64_t v = 0;
    std::memcpy(&v, s, n);
    guest[a] = v;
    return 0;
}
void memory_cpu_owned(uint64_t, uint64_t) {}
bool env_on(const char*) { return false; }
static bool queries_enabled = true;
bool occ_queries_on() { return queries_enabled; }
void occ_draw_counts(uint64_t out[3]);
int resets = 0, reads = 0;
std::vector<uint64_t> sent_in(1 << 16);   // (each query's submission value, 0: not taken since its reset)
void vkResetQueryPool(VkDevice, VkQueryPool, uint32_t first, uint32_t n) {
    resets++;
    for (uint32_t i = 0; i < n; i++) {
        if (sent_in[first + i] > done_value) {
            std::fprintf(stderr, "query %u reset while its submission %llu is not done (done %llu)\n", first + i,
                         (unsigned long long)sent_in[first + i], (unsigned long long)done_value);
            std::exit(1);
        }
        gpu[first + i] = {}, sent_in[first + i] = 0;
    }
}
VkResult vkGetQueryPoolResults(VkDevice, VkQueryPool, uint32_t first, uint32_t n, size_t, void* data, uint64_t stride, int) {
    reads++;
    if (retries_left) {
        EXPECT(n <= retries_left);
        retries_left -= n;
    }
    VkResult r = VK_SUCCESS;
    for (uint32_t i = 0; i < n; i++) {
        uint64_t* w = (uint64_t*)((char*)data + i * stride);
        w[1] = gpu[first + i].avail;
        if (gpu[first + i].avail) w[0] = gpu[first + i].count;
        else r = VK_NOT_READY;
    }
    return r;
}
std::set<uint32_t> open_q, begun_q;
int begins = 0, ends = 0;
bool begun_twice = false;
std::map<uint32_t, uint64_t> drawn;
void vkCmdBeginQuery(VkCommandBuffer, VkQueryPool, uint32_t q, int) {
    begins++;
    if (begun_q.count(q)) begun_twice = true;
    begun_q.insert(q), open_q.insert(q), drawn[q] = 0;
}
void vkCmdEndQuery(VkCommandBuffer, VkQueryPool, uint32_t q) { ends++; open_q.erase(q); }
#define VK_STRUCTURE_TYPE_MEMORY_BARRIER_2 1000314000
#define VK_STRUCTURE_TYPE_DEPENDENCY_INFO 1000314003
#define VK_PIPELINE_STAGE_2_ALL_TRANSFER_BIT 0x1000ull
#define VK_PIPELINE_STAGE_2_HOST_BIT 0x4000ull
#define VK_ACCESS_2_TRANSFER_WRITE_BIT 0x1000ull
#define VK_ACCESS_2_HOST_READ_BIT 0x2000ull
struct VkMemoryBarrier2 {
    int sType;
    const void* pNext = nullptr;
    uint64_t srcStageMask = 0, srcAccessMask = 0, dstStageMask = 0, dstAccessMask = 0;
};
struct VkDependencyInfo {
    int sType;
    const void* pNext = nullptr;
    int dependencyFlags = 0;
    uint32_t memoryBarrierCount = 0;
    const VkMemoryBarrier2* pMemoryBarriers = nullptr;
};
struct Copy { uint32_t first, n; };
std::vector<Copy> copies_recorded;
int copies = 0, host_barriers = 0;
void vkCmdCopyQueryPoolResults(VkCommandBuffer, VkQueryPool, uint32_t first, uint32_t n, VkBuffer, uint64_t offset, uint64_t stride,
                               int flags) {
    EXPECT(stride == 16 && offset == (uint64_t)first * 16 && first + n <= (1u << 16));
    EXPECT(flags == (VK_QUERY_RESULT_64_BIT | VK_QUERY_RESULT_WITH_AVAILABILITY_BIT));   // (no WAIT: a query never begun would hang it)
    copies++, copies_recorded.push_back({first, n});
}
void vkCmdPipelineBarrier2(VkCommandBuffer, const VkDependencyInfo* d) {
    EXPECT(d->memoryBarrierCount == 1 && d->pMemoryBarriers[0].dstStageMask == VK_PIPELINE_STAGE_2_HOST_BIT);
    host_barriers++;
}
std::vector<uint64_t> host_mem(2u << 16);
void gpu_copies() {
    for (const Copy& c : copies_recorded)
        for (uint32_t i = 0; i < c.n; i++) {
            if (gpu[c.first + i].avail) host_mem[2 * (c.first + i)] = gpu[c.first + i].count;
            host_mem[2 * (c.first + i) + 1] = gpu[c.first + i].avail;
        }
    copies_recorded.clear();
}
static size_t sum_visits, scratch_zeros, room_visits, span_visits, take_calls, publish_calls;
static std::atomic<const nvn_dispatch_ops*> dispatch_ops{nullptr};
#ifdef LS_NVN_PARITY
extern "C" void hos_nvn_query_copy(uint64_t*, const volatile uint64_t*, uint64_t, size_t);
extern "C" void hos_nvn_query_clear(volatile uint64_t*, size_t);
extern "C" uint64_t hos_nvn_report_next(nvn_report_slot*, uint64_t*, uint64_t);
extern "C" nvn_report_visible_fn hos_nvn_report_visible;
extern "C" nvn_query_publish_fn hos_nvn_query_publish;
extern "C" size_t hos_nvn_query_span(const nvn_query_report*, size_t, size_t);
extern "C" int hos_nvn_query_begin(void*, uint64_t*, uint64_t, uint64_t, uint64_t (*)());
extern "C" void hos_nvn_query_reset(void*, int);
extern "C" int hos_nvn_query_take(void*, int, int (*)());
extern "C" nvn_reset_counter_fn hos_nvn_reset_counter;
extern "C" nvn_counter_fn hos_nvn_replay_counter;
extern "C" nvn_counter_report_fn hos_nvn_counter_report;
static unsigned command_reports;
static const nvn_dispatch_ops report_ops = [] {
    nvn_dispatch_ops ops{};
    ops.counter_report = [](void* query, const uint8_t* payload, uint32_t bytes, uint64_t samples,
                            nvn_counter_clock* clock, uint64_t anchor, uint64_t (*ticks)(), nvn_counter_update* out) {
        ++command_reports;
        hos_nvn_counter_report(query, payload, bytes, samples, clock, anchor, ticks, out);
        nvn_p_counter expected{};
        std::memcpy(&expected, payload, std::min<size_t>(bytes, sizeof expected));
        EXPECT(out->log_type == uint32_t(expected.type));
        EXPECT(out->timestamp_only == ((expected.type & NVN_COUNTER_WRITTEN) != 0));
    };
    return ops;
}();
static const nvn_replay_ops test_ops = [] {
    nvn_replay_ops ops{};
    ops.query_copy = hos_nvn_query_copy;
    ops.query_clear = hos_nvn_query_clear;
    ops.report_next = hos_nvn_report_next;
    ops.report_visible = hos_nvn_report_visible;
    ops.query_span = [](const nvn_query_report* rows, size_t count, size_t known) {
        const auto n = hos_nvn_query_span(rows, count, known);
        span_visits += n - known + (n < count);
        return n;
    };
    ops.query_publish = [](const nvn_query_report* reports, size_t count, uint64_t* pairs, size_t queries,
                           uint64_t done, uint64_t part, const nvn_report_slot* slots, nvn_query_stats* stats,
                           decltype(&host_obj.gpu_read) read, decltype(&guest_cpu_write) write, nvn_query_retry retry) {
        ++publish_calls;
        return hos_nvn_query_publish(reports, count, pairs, queries, done, part, slots, stats, read, write, retry);
    };
    ops.query_begin = hos_nvn_query_begin;
    ops.query_reset = hos_nvn_query_reset;
    ops.query_take = [](void* state, int color, int (*count_color)()) {
        ++take_calls;
        return hos_nvn_query_take(state, color, count_color);
    };
    ops.reset_counter = hos_nvn_reset_counter;
    ops.counter = hos_nvn_replay_counter;
    return ops;
}();
static std::atomic<const nvn_replay_ops*> replay_ops{&test_ops};
#else
static std::atomic<const nvn_replay_ops*> replay_ops{nullptr};
#endif
static NvnState state;
static std::unordered_map<uint64_t, NvnState> qstates;
static NvnState* cur_state = &state;
static size_t open_scans;
#include "cut/occ_ring.inc"
#include "cut/occ_payload.inc"
#include "cut/occ_guard.inc"
struct Program { bool fallback_task = false; } prog;
uint32_t task_batch = 0;
uint32_t fallback_task_groups(const Program&) { return task_batch; }
#define SKIP_HERE() return
enum Path { kDraws, kReturnsEarly, kVertexMissing } path = kDraws;
uint64_t samples_each = 0;
void draw(VkCommandBuffer cmd, NvnState& s, const DrawArgs& d) {
    Program& p = prog;
    (void)s;
#include "cut/occ_batch.inc"
    OccGuard occ(cmd, d);
    if (path == kVertexMissing) occ.drop(kOccVertexInput);
    if (path == kReturnsEarly) return;   // (a way out after the pass began: a missing sampler, a buffer not bound...)
    occ.issue();
    for (uint32_t q : open_q) drawn[q] += samples_each;   // (the draw command)
}
VkCommandBuffer cmd = (VkCommandBuffer)1;
void gpu_runs() {
    for (uint32_t q : begun_q) gpu[q] = {drawn[q], true};
    begun_q.clear();
}
NvnState S;
uint64_t value = 10;   // (rec_cur_value)
void reset(NvnState& s = S, uint64_t type = NVN_COUNTER_TYPE_SAMPLES_PASSED, uint32_t avail = sizeof(nvn_p_counter)) {
    const nvn_p_counter c0{type, 0};
    const auto* a = reinterpret_cast<const uint8_t*>(&c0);
    const uint64_t rec_cur_value = value;
    switch (uint32_t op = NOP_RESET_COUNTER; op) {
#include "cut/occ_reset_counter.inc"
    }
}
std::vector<uint32_t> draws(int n, NvnState& s = S) {
    std::vector<uint32_t> q;
    for (int i = 0; i < n; i++) {
        DrawArgs da;
        occ_take(s, da);
        if (da.occ_pool) q.push_back(da.occ_query), sent_in[da.occ_query] = value;
    }
    return q;
}
void report(uint64_t addr, uint64_t ts, NvnState& s = S) {
    nvn_counter_clock clock{1.0, 4096, 0, 0};
    uint64_t words[2];
    const auto run = counter_words(s, NVN_COUNTER_TYPE_SAMPLES_PASSED, clock, 0, [] { return uint64_t{}; }, words);
    guest[addr] = 4096, guest[addr + 8] = ts;   // (the replay's "visible", and its timestamp)
    occ_reported(run, addr, ts, false, value);
}
void ran(const std::vector<uint32_t>& q, std::vector<uint64_t> counts) {
    for (size_t i = 0; i < q.size(); i++) gpu[q[i]] = {counts[i], true};
}
uint64_t oldest_other(const NvnState& a, const NvnState& b) { return b.occ_on ? b.occ_first : UINT64_MAX; (void)a; }
void begin(NvnState& s, const NvnState& other) { occ_begin_buffer(s, value, oldest_other(s, other)); }
bool occ_room(uint64_t oldest_open) {
    NvnState empty{};
    occ_begin_buffer(empty, 0, oldest_open);
    return empty.occ_limit != 0;
}

TEST_CASE("occlusion counts: summed once done, visible when not known for sure, one numbering, read from the copies") {
    occ_pool = (VkQueryPool)1;
    NvnState none;
    none.occ_on = false;
    begin(S, none);
    EXPECT(S.occ_limit == kOccBuffer);
    value = 10;
    reset();
    auto a = draws(3);
    EXPECT(a.size() == 3 && a[0] == 0 && a[2] == 2);
    report(0x100, 7);
    occ_collect();
    EXPECT(guest[0x100] == 4096 && occ_pending.live().size() == 1 && resets == 0);   // (not run: waits, nothing reset)
    ran({a[0], a[1]}, {0, 5});
    occ_collect();
    EXPECT(guest[0x100] == 4096 && occ_pending.live().size() == 1);   // (two of three ended: waits)
    ran({a[2]}, {0});
    occ_collect();
    EXPECT(guest[0x100] == 5 && occ_pending.live().empty());   // (written as soon as its queries are done...)
    EXPECT(gpu[0].avail && resets == 0 && occ_freeing.size() == 1);   // (... reset only once the submission is: not yet)
    occ_next_all = kOccPool - kOccBuffer + 1;   // (the ring's room counts them: a command buffer's worth past them is too much)
    EXPECT(!occ_room(UINT64_MAX));
    occ_next_all = S.occ_next;
    done_value = 10;
    occ_collect();
    EXPECT(!gpu[0].avail && !gpu[1].avail && resets == 1 && occ_freeing.empty());   // (the ring's queries reset once read and done)
    value = 11;
    reset();
    auto b = draws(2);
    report(0x200, 8);
    ran(b, {0, 0});
    done_value = 11;
    occ_collect();
    EXPECT(guest[0x200] == 0);
    value = 12;
    reset();
    auto c = draws(2);
    report(0x300, 9);
    gpu[c[0]] = {0, true};
    occ_collect();
    EXPECT(occ_pending.live().size() == 1);   // (the GPU not past it yet: waits)
    done_value = 12;
    occ_collect();
    EXPECT(guest[0x300] == 4096 && occ_pending.live().empty());
    value = 13;
    reset();
    auto d = draws(1);
    report(0x400, 20);
    guest[0x408] = 21;
    ran(d, {0});
    done_value = 13;
    occ_collect();
    EXPECT(guest[0x400] == 4096);
    value = 14;
    reset();
    auto e1 = draws(1);
    report(0x480, 30);
    reset();
    S.chmask.mask = 0xf;
    EXPECT(draws(1).empty() && S.occ_overflow);
    S.chmask.mask = 0;
    report(0x480, 30);
    ran(e1, {0});
    done_value = 14;
    occ_collect();
    EXPECT(guest[0x480] == 4096 && occ_pending.live().empty());
    reset();
    auto e2 = draws(1);
    report(0x4c0, 31);
    // Both reports supersede the pending count even when neither needs a write.
    const uint64_t repeated[] = {0, 8, 0x4c0, 1, 0, 0x4c0};
    auto visible = [&] {
        if (const auto decode = replay_ops.load()) {
            occ_st.ahead += decode->report_visible(occ_slots.data(), &occ_seq, repeated, 2, 0, 0, kOccVisible,
                                                   host->gpu_read, guest_cpu_write);
        } else {
            occ_slot_visible(repeated[2]);
            occ_slot_visible(repeated[5]);
        }
    };
    const uint64_t writes_before = occ_st.ahead;
    occ_seq = UINT64_MAX - 1;
    visible();
    EXPECT(guest[0x4c0] == 4096 && occ_st.ahead == writes_before);
    EXPECT(occ_seq == 0 && occ_slot(0x4c0).seq == 0);
    guest[0x4c0] = 0;   // (even if something wrote the word since)
    visible();
    EXPECT(occ_seq == 2 && occ_slot(0x4c0).seq == 2 && occ_st.ahead == writes_before + 1);
    ran(e2, {0});
    occ_collect();
    EXPECT(guest[0x4c0] == 4096 && occ_pending.live().empty());
    {
        uint64_t other = 0x5010;
        while (&occ_slot(other) != &occ_slot(0x5000)) other += 0x10;
        reset();
        auto x1 = draws(1);
        report(0x5000, 33);
        reset();
        auto x2 = draws(1);
        report(other, 34);
        ran(x1, {0}), ran(x2, {0});
        occ_collect();
        EXPECT(guest[0x5000] == 4096 && guest[other] == 0 && occ_pending.live().empty());
    }
    value = 40;
    reset();
    auto v = draws(1);
    report(0x4e0, 32);
    EXPECT(occ_pending.live().back().value == 40);
    done_value = 39;   // (an earlier value done, as a present's)
    occ_collect();
    EXPECT(occ_pending.live().size() == 1 && guest[0x4e0] == 4096);
    done_value = 40;
    occ_collect();
    EXPECT(occ_pending.live().empty() && guest[0x4e0] == 4096);
    (void)v;
    value = 41;
    std::vector<std::vector<uint32_t>> runs;
    for (int i = 0; i < 40; i++) {
        reset();
        runs.push_back(draws(1 + i % 3));
        report(0x1000 + 16 * i, 100 + i);
        std::vector<uint64_t> k(runs.back().size(), 0);
        k[0] = i % 2;
        ran(runs.back(), k);
    }
    value = 42;
    reset();
    auto later = draws(1);
    report(0x800, 50);
    reset();
    auto after = draws(1);
    report(0x810, 51);
    ran(after, {0});
    reads = resets = 0;
    occ_collect();
    EXPECT(reads == 1 && resets == 0 && occ_pending.live().size() == 2 && occ_freeing.size() == 1);
    for (int i = 0; i < 40; i++) EXPECT(guest[0x1000 + 16 * i] == (uint64_t)(i % 2));
    EXPECT(guest[0x800] == 4096 && guest[0x810] == 4096);
    ran(later, {9});
    occ_collect();
    EXPECT(guest[0x800] == 9 && guest[0x810] == 0 && occ_pending.live().empty() && occ_freeing.size() == 2 && resets == 0);
    done_value = 41;   // (the first batch's submission done, the second's not: one reset, in order)
    occ_collect();
    EXPECT(resets == 1 && occ_freeing.size() == 1 && !gpu[runs[0][0]].avail && gpu[after[0]].avail);
    done_value = 42;
    occ_collect();
    EXPECT(resets == 2 && occ_freeing.empty() && !gpu[after[0]].avail);
    value = 43;
    reset();
    auto f = draws((int)kOccRun + 5);
    EXPECT(f.size() == kOccRun && S.occ_overflow);
    report(0x700, 40);
    std::vector<uint64_t> zeros(f.size(), 0);
    ran(f, zeros);
    done_value = 43;
    occ_collect();
    EXPECT(guest[0x700] == 4096 && occ_pending.live().empty() && !gpu[f[0]].avail);
    reset();
    auto box = draws(1);
    S.chmask.mask = 0xf;
    auto real = draws(1);
    S.chmask.mask = 0;
    EXPECT(box.size() == 1 && real.empty() && S.occ_overflow);
    EXPECT(draws(1).empty());   // (no more queries for a run already unknown)
    report(0x780, 41);
    ran(box, {0});
    occ_collect();
    EXPECT(guest[0x780] == 4096 && occ_pending.live().empty() && !gpu[box[0]].avail);
    value = 44;
    reset();
    auto g = draws(2);
    reset();
    EXPECT(occ_pending.live().size() == 1 && occ_pending.live().front().addr == 0);
    ran(g, {1, 1});
    done_value = 44;
    occ_collect();
    EXPECT(occ_pending.live().empty() && !gpu[g[0]].avail);
    occ_end_buffer(S);
    {
        NvnState A = S, B = S;
        occ_state_copied(B);
        std::set<uint32_t> in_use;
        auto take = [&](NvnState& s, int n) {
            auto q = draws(n, s);
            for (uint32_t x : q) { EXPECT(!in_use.count(x)); in_use.insert(x); }
            return q;
        };
        value = 50;
        begin(A, B);
        reset(A);
        auto qa = take(A, 3);
        report(0x2000, 60, A);
        occ_end_buffer(A);
        begin(B, A);
        reset(B);
        auto qb = take(B, 2);
        report(0x2010, 61, B);
        occ_end_buffer(B);
        EXPECT(qb[0] == qa[2] + 1);   // (B goes on from A's numbers: each queue counting for itself handed out A's again)
        begin(A, B);
        reset(A);
        auto qa2 = take(A, 2);
        occ_end_buffer(A);
        begin(B, A);
        EXPECT(B.occ_limit && B.occ_limit - B.occ_next == kOccBuffer);
        reset(B);
        auto qb2 = take(B, 2);
        report(0x2020, 62, B);
        occ_end_buffer(B);
        const auto splits = occ_st.split, first_a = A.occ_first;
        const auto pending = occ_pending.live().size();
        begin(A, B);
        EXPECT(A.occ_overflow && A.occ_first == A.occ_next);   // (split: its count would not be the game's)
        EXPECT(occ_st.split == splits + 1 && occ_pending.live().size() == pending + 1);
        const auto& abandoned = occ_pending.live().back();
        EXPECT(!abandoned.addr && abandoned.first == first_a && abandoned.n == 2);
        EXPECT(abandoned.value == value && abandoned.part == rec_part_next);
        // A queue switch during an empty run still invalidates its count once.
        // Disabling new queries never revives or retires that run a second time.
        NvnState empty = A;
        empty.occ_overflow = false;
        empty.occ_first = --empty.occ_next;
        begin(empty, A);
        EXPECT(empty.occ_overflow && empty.occ_first == occ_next_all && occ_st.split == splits + 2);
        queries_enabled = false;
        empty.occ_first = --empty.occ_next;
        begin(empty, A);
        queries_enabled = true;
        EXPECT(!empty.occ_limit && empty.occ_next == occ_next_all && empty.occ_first == occ_next_all);
        EXPECT(occ_st.split == splits + 2 && occ_pending.live().size() == pending + 1);
        auto qa3 = take(A, 1);
        EXPECT(qa3.empty());
        report(0x2030, 63, A);
        occ_end_buffer(A);
        ran(qa, {0, 0, 0}), ran(qb, {0, 0}), ran(qa2, {0, 0}), ran(qb2, {4, 0});
        done_value = 50;
        for (int i = 0; i < 4; i++) occ_collect();   // (out of order: a gap ends a batch)
        EXPECT(occ_pending.live().empty());
        EXPECT(guest[0x2000] == 0 && guest[0x2010] == 0 && guest[0x2020] == 4 && guest[0x2030] == 4096);
        for (uint32_t x : in_use) EXPECT(!gpu[x].avail);   // (all freed)
        begin(A, B);
        reset(A);
        take(A, 1);
        NvnState C = A;
        occ_state_copied(C);
        EXPECT(!C.occ_on && C.occ_first == C.occ_next);
        occ_end_buffer(A);
        occ_pending.consume(occ_pending.live().size());
        occ_next_all = A.occ_first + kOccPool - kOccBuffer + 1;
        B.occ_on = false;
        begin(B, A);
        EXPECT(B.occ_limit == 0);   // (A's open run is the ring's tail: no room)
        A.occ_on = false;
        begin(B, A);
        EXPECT(B.occ_limit != 0);
        S = B;
        occ_end_buffer(S);
    }
    {
        occ_pending.consume(occ_pending.live().size());
        for (auto& q : gpu) q = {};
        S.occ_on = false, S.occ_overflow = false;
        begin(S, none);
        value = 60;
        auto one = [&](uint64_t addr, Path how, int groups = 0) {
            reset();
            DrawArgs da;
            da.groups[0] = groups;
            occ_take(S, da);
            EXPECT(da.occ_pool);
            sent_in[da.occ_query] = value;
            path = how;
            draw(cmd, S, da);
            report(addr, 70);
        };
        samples_each = 0;   // (every draw hidden: an empty query would read 0, as a hidden box does)
        one(0x3000, kDraws);
        one(0x3010, kReturnsEarly);
        one(0x3020, kVertexMissing);
        prog.fallback_task = true, task_batch = 2;
        one(0x3030, kDraws, 5);   // (5 task groups in batches of 2: three draws of the batch path)
        prog.fallback_task = false;
        EXPECT(!begun_twice && open_q.empty() && begins == ends && begins == 1);
        uint64_t nd[3];
        occ_draw_counts(nd);
        EXPECT(nd[0] == 1 && nd[1] == 1 && nd[2] == 1);
        gpu_runs();
        done_value = 60;
        occ_collect();
        EXPECT(occ_pending.live().empty());
        EXPECT(guest[0x3000] == 0);      // (drew, hidden)
        EXPECT(guest[0x3010] == 4096);   // (returned after the pass began: no query, not a 0)
        EXPECT(guest[0x3020] == 4096);   // (zero_buffer for a stream: its count means nothing)
        EXPECT(guest[0x3030] == 4096);   // (task batches: one query cannot be begun in each)
        samples_each = 3;
        one(0x3040, kDraws);
        gpu_runs();
        occ_collect();
        EXPECT(guest[0x3040] == 3);
        occ_end_buffer(S);
    }
    occ_pending.consume(occ_pending.live().size());
    S.occ_on = false;
    occ_next_all = kOccPool - 2;
    S.occ_next = 0;
    begin(S, none);
    EXPECT(S.occ_next == kOccPool - 2 && S.occ_limit);
    value = 61;
    reset();
    auto h = draws(4);
    EXPECT(h.size() == 4 && h[0] == kOccPool - 2 && h[3] == 1);
    report(0x900, 60);
    ran(h, {0, 0, 0, 2});
    done_value = 61;
    reads = resets = 0;
    occ_collect();
    EXPECT(guest[0x900] == 2 && reads == 2 && resets == 2 && !gpu[kOccPool - 1].avail && !gpu[1].avail);
    occ_end_buffer(S);
    begin(S, none);
    reset();
    const NvnState before = S;
    auto w = draws(4);
    EXPECT(w.size() == 4 && w[0] == before.occ_next % kOccPool);
    S = before;
    S.raster_discard = true;
    EXPECT(draws(2).empty() && S.occ_next == before.occ_next);
    S.raster_discard = false;
    S.occ_limit = 0;
    reset();
    EXPECT(!S.occ_on && draws(2).empty());
    occ_pending.consume(occ_pending.live().size());
    occ_pending.push_back({0, 0, 1000, 1, value, rec_part_next, 0, 0});
    occ_next_all = 1000 + kOccPool - kOccBuffer + 1;
    EXPECT(!occ_room(UINT64_MAX));
    occ_next_all = 1000 + kOccPool - kOccBuffer;
    EXPECT(occ_room(UINT64_MAX));
    occ_pending.consume(occ_pending.live().size());
    {
        for (auto& q : gpu) q = {};
        for (auto& v : sent_in) v = 0;
        occ_freeing.clear();
        S = NvnState{};
        occ_next_all = 0;
        occ_host = host_mem.data();
        occ_host_clear(0, kOccPool);
        begin(S, none);
        value = 70;
        reset();
        auto a = draws(3);
        report(0xA00, 80);
        EXPECT(occ_part_lo == a[0] && occ_part_hi == a[2] + 1u);   // (the queries the recording being made took)
        ran(a, {0, 2, 0});
        reads = 0;
        occ_collect();
        EXPECT(guest[0xA00] == 4096 && occ_pending.live().size() == 1 && reads == 0);   // (done, not copied yet: waits, no pool read)
        occ_copy_part(cmd);
        EXPECT(copies == 1 && host_barriers == 1 && occ_part_hi == 0 && occ_part_lo == UINT64_MAX);
        gpu_copies();
        occ_collect();
        EXPECT(guest[0xA00] == 2 && occ_pending.live().empty() && reads == 0);
        done_value = 70;
        occ_collect();   // (reset once the submission is done: their words read "not copied" again)
        EXPECT(!gpu[a[0]].avail && host_mem[2 * a[0]] == kOccUnread && host_mem[2 * a[0] + 1] == 0);
        value = 71;
        reset();
        auto b = draws(2);
        report(0xA10, 81);
        ran({b[0]}, {0});
        occ_copy_part(cmd);
        gpu_copies();
        ran({b[1]}, {0});
        occ_collect();
        EXPECT(guest[0xA10] == 4096 && occ_pending.live().size() == 1 && reads == 0);
        done_value = 71;
        occ_collect();
        EXPECT(guest[0xA10] == 0 && occ_pending.live().empty() && reads == 1);
        value = 72;
        reset();
        auto c = draws(1);
        report(0xA20, 82);
        occ_part_lo = UINT64_MAX, occ_part_hi = 0;
        ran(c, {7});
        reads = 0;
        occ_collect();
        EXPECT(guest[0xA20] == 4096 && occ_pending.live().size() == 1 && reads == 0);
        done_value = 72;
        occ_collect();
        EXPECT(guest[0xA20] == 7 && occ_pending.live().empty() && reads == 1);
        value = 73;
        reset();
        draws(1);
        report(0xA30, 83);
        occ_copy_part(cmd);
        gpu_copies();
        done_value = 73;
        occ_collect();
        EXPECT(guest[0xA30] == 4096 && occ_pending.live().empty());
        value = 74;
        reset();
        auto e = draws(1);
        report(0xA40, 84);
        ran(e, {0});
        host_mem[2 * e[0] + 1] = 1;
        reads = 0;
        occ_collect();
        EXPECT(guest[0xA40] == 4096 && occ_pending.live().size() == 1 && reads == 0);
        occ_copy_part(cmd);
        gpu_copies();
        occ_collect();
        EXPECT(guest[0xA40] == 0 && occ_pending.live().empty() && reads == 0);
        done_value = 74;
        occ_collect();
        occ_end_buffer(S);
        occ_next_all = kOccPool - 1;
        begin(S, none);
        value = 75;
        reset();
        auto w2 = draws(2);
        EXPECT(w2.size() == 2 && w2[0] == kOccPool - 1 && w2[1] == 0);
        report(0xA50, 85);
        copies = 0;
        occ_copy_part(cmd);
        EXPECT(copies == 2);
        ran(w2, {0, 3});
        gpu_copies();
        occ_collect();
        EXPECT(guest[0xA50] == 3 && occ_pending.live().empty() && reads == 0);
        done_value = 75;
        occ_collect();
        EXPECT(host_mem[2 * (kOccPool - 1)] == kOccUnread && host_mem[1] == 0);
        occ_host = nullptr;
        occ_end_buffer(S);
    }
    // Consecutive runs spanning the ring boundary. Include wrapping totals,
    // unavailable words and incomplete copies recovered from the pool.
    for (unsigned mode : {0, 1, 2}) {
        uint64_t first = kOccPool - 17;
        done_value = ++value;
        if (mode == 2) {
            occ_host = host_mem.data();
            occ_host_clear(0, kOccPool);
        }
        for (uint64_t n = 1; n <= kOccRun; ++n) {
            const uint64_t addr = 0x9000 + n * 16;
            guest[addr] = 4096;
            guest[addr + 8] = n;
            for (uint64_t i = 0; i < n; ++i)
                gpu[(first + i) % kOccPool] = {UINT64_MAX, mode != 1 || i != n / 2};
            occ_reported({first, n, true, false}, addr, n, false, value);
            first += n;
        }
        sum_visits = publish_calls = 0;
        const auto retries_before = occ_st.fell_back;
        // Every missing mapped word must be recovered before the first guest write.
        if (mode == 2) retries_left = kOccRun * (kOccRun + 1) / 2;
        occ_collect();
        EXPECT(retries_left == 0);
        EXPECT(occ_pending.live().empty() && occ_freeing.empty());
        for (uint64_t n = 1; n <= kOccRun; ++n)
            EXPECT(guest[0x9000 + n * 16] == (mode == 1 ? 4096 : 0 - n));
        std::printf("query results: mode %u, %zu second-pass visits\n", mode, sum_visits);
        std::printf("query publication calls: %zu\n", publish_calls);
        EXPECT(publish_calls == (replay_ops.load() ? 1 : 0));
        EXPECT(sum_visits == (replay_ops.load() ? 0 : kOccRun * (kOccRun + 1) / 2));
        EXPECT(occ_st.fell_back - retries_before == (mode == 2 ? kOccRun * (kOccRun + 1) / 2 : 0));
        occ_host = nullptr;
    }
    // Keep a blocked suffix while consuming a prefix, append behind it and
    // stop at the gap. A report without a waitable value cannot be retired early.
    for (bool copied : {false, true}) {
        occ_host = copied ? host_mem.data() : nullptr;
        const auto retries_before = occ_st.fell_back;
        const uint64_t first = UINT64_MAX - 2;
        const uint64_t a = 0x19000;
        const auto queue = [&](uint64_t i, uint64_t q) {
            guest[a + 16 * i] = 4096;
            guest[a + 16 * i + 8] = i;
            const auto at = q % kOccPool;
            gpu[at] = {i, i != 1 && i != 4};
            host_mem[2 * at] = i;
            host_mem[2 * at + 1] = gpu[at].avail;
            occ_reported({q, 1, true, true}, a + 16 * i, i, false, i == 1 ? 0 : value);
        };
        const auto before_unknown = occ_st.unknown, before_lag = occ_st.lag;
        const auto before_color = occ_st.creal, before_zero = occ_st.czero;
        for (unsigned i = 0; i < 5; ++i) queue(i, first + i);
        ++rec_part_next;
        occ_collect();
        EXPECT(occ_pending.live().size() == 4 && occ_pending.live().front().first == first + 1);
        EXPECT(guest[a] == 0 && guest[a + 32] == 4096 && occ_st.czero == before_zero + 1);
        queue(5, 6);
        occ_collect();
        EXPECT(occ_pending.live().size() == 5 && guest[a + 80] == 4096);
        EXPECT(occ_st.fell_back == retries_before);
        gpu[(first + 1) % kOccPool].avail = true;
        host_mem[2 * ((first + 1) % kOccPool) + 1] = 1;
        occ_collect();
        EXPECT(occ_st.fell_back == retries_before + copied);
        EXPECT(occ_pending.live().size() == 1 && occ_pending.live().front().first == 6);
        EXPECT(guest[a + 16] == 1 && guest[a + 48] == 3 && guest[a + 64] == 4096);
        EXPECT(occ_st.unknown == before_unknown + 1 && occ_st.creal == before_color + 3);
        EXPECT(occ_st.lag == before_lag + 4 && guest[a + 80] == 4096);
        occ_collect();
        EXPECT(occ_pending.live().empty() && guest[a + 80] == 5);
        occ_host = nullptr;
    }
    // Reuse the larger scratch allocation. Either word of the copy can arrive first.
    occ_host = host_mem.data();
    scratch_zeros = reads = resets = 0;
    constexpr uint64_t start = (1ull << 40) - 100, addr = 0xb000;
    for (uint64_t t = 0; t < 32; ++t) {
        guest[addr] = 4096;
        guest[addr + 8] = ++value;
        occ_reported({start, kOccRun, true, false}, addr, value, false, value);
        for (uint64_t i = 0; i < kOccRun; ++i) {
            const auto at = (start + i) % kOccPool;
            sent_in[at] = value;
            host_mem[2 * at] = i + t;
            host_mem[2 * at + 1] = 1ull << 40;
        }
        host_mem[2 + t % 2] = t % 2 ? 0 : kOccUnread;
        occ_collect();
        EXPECT(guest[addr] == 4096 && occ_pending.live().size() == 1 && reads == 0);
        host_mem[2] = 101 + t;
        host_mem[3] = 1;
        occ_collect();
        EXPECT(guest[addr] == kOccRun * (kOccRun - 1 + 2 * t) / 2 && occ_pending.live().empty());
        EXPECT(occ_freeing.size() == 1 && resets == 2 * (int)t && reads == 0);
        done_value = value;
        occ_collect();
        EXPECT(occ_freeing.empty() && host_mem[2] == kOccUnread && !host_mem[3]);
    }
    std::printf("query copy: %zu scratch words cleared before overwrite\n", scratch_zeros);
    EXPECT(scratch_zeros == (replay_ops.load() ? 0 : 32 * 4 * kOccRun));
    occ_host = nullptr;

    // Same-tick reuse and eviction. Only the last report in each group can publish.
    guest_reads = 0;
    const uint64_t stale = occ_st.stale;
    uint64_t other = addr + 16;
    while (&occ_slot(other) != &occ_slot(addr)) other += 16;
    occ_seq = UINT64_MAX - 2;
    for (unsigned t = 0; t < 128; ++t) {
        guest[addr] = guest[other] = kOccVisible;
        guest[addr + 8] = guest[other + 8] = t;
        for (unsigned i = 0; i < 4; ++i) {
            gpu[i] = {i, true};
            occ_reported({i, 1, true, false}, i == 1 ? other : addr, t, false, value);
        }
        occ_collect();
        EXPECT(guest[addr] == 3 && guest[other] == kOccVisible && occ_pending.live().empty());
    }
    EXPECT(occ_st.stale == stale + 384);
    std::printf("report slots: %zu timestamp reads, 384 stale\n", guest_reads);
    EXPECT(guest_reads == (replay_ops.load() ? 128 : 512));

    // Two queues report out of order. Completed batches still awaiting reset
    // and a third queue's open run both constrain the next buffer.
    constexpr uint64_t base = 1ull << 42, capacity = kOccPool - kOccBuffer;
    ++value;
    occ_freeing.push_back({base + 64, 64, 1});
    occ_freeing.push_back({base, 64, 2});
    for (unsigned i = 0; i < 1536; ++i)
        occ_pending.push_back({0, 0, base + 128 + (i + 768) % 1536, 1, value, 0, 0, 0});
    room_visits = 0;
    occ_next_all = base + 1664;
    for (unsigned i = 0; i < 64; ++i) {
        EXPECT(occ_room(base - 16));
        occ_pending.push_back({0, 0, occ_next_all++, 1, value, 0, 0, 0});
    }
    std::printf("query capacity: %zu records inspected in 64 buffers\n", room_visits);
    EXPECT(room_visits == (replay_ops.load() ? 1538 : 100448));
    occ_next_all = base + capacity;
    EXPECT(!occ_room(base - 16) && occ_room(UINT64_MAX));
    ++occ_next_all;
    EXPECT(!occ_room(UINT64_MAX));
    occ_freeing.clear();
    EXPECT(occ_room(UINT64_MAX));
    occ_next_all = base + 128 + capacity;
    EXPECT(occ_room(UINT64_MAX));
    ++occ_next_all;
    EXPECT(!occ_room(UINT64_MAX));
    // A gap separates three batches. Keep polling the pool while the first
    // submission stalls, then publish each batch on its own recording.
    gpu[896].avail = false;
    reads = resets = span_visits = 0;
    for (int i = 0; i < 8; ++i) occ_collect();
    EXPECT(reads == 8 && resets == 0 && occ_pending.live().size() == 1600);
    done_value = value;
    occ_collect();
    EXPECT(occ_pending.live().size() == 832 && occ_pending.live().front().first == base + 128);
    occ_collect();
    EXPECT(occ_pending.live().size() == 64 && occ_pending.live().front().first == base + 1664);
    occ_collect();
    EXPECT(occ_pending.live().empty() && reads == 11 && resets == 3);
    std::printf("query ranges: %zu records inspected in 11 polls\n", span_visits);
    EXPECT(span_visits == (replay_ops.load() ? 769 + 769 + 64 : 9 * 769 + 769 + 64));
    EXPECT(occ_room(UINT64_MAX));
}

TEST_CASE("open runs on other queues share the capacity scan and survive a rewind") {
    const uint64_t saved_next = occ_next_all, saved_splits = occ_st.split;
    const bool saved_queries = queries_enabled;
    auto pending = std::move(occ_pending);
    auto freeing = std::move(occ_freeing);
    occ_pending = {};
    occ_freeing.clear();
    constexpr uint64_t base = 1ull << 50, capacity = kOccPool - kOccBuffer;
    NvnState& stopped = qstates[7];
    NvnState& running = qstates[0x100000007ull];
    stopped.occ_on = true;
    stopped.occ_first = base;
    stopped.occ_next = occ_next_all = base + 1;
    cur_state = &running;
    queries_enabled = true;
    // Replay the original eager expression against the same starting states.
    const auto* decode = replay_ops.exchange(nullptr);
    open_scans = 0;
    for (unsigned i = 0; i < 128; ++i) {
        occ_begin_buffer(running, value, occ_open_oldest(&running));
        CHECK(running.occ_limit == occ_next_all + kOccBuffer);
    }
    CHECK(open_scans == 128);
    running = {};
    replay_ops.store(decode);
    open_scans = 0;
    for (unsigned i = 0; i < 128; ++i) {
        occ_begin_current(*cur_state, value);
        CHECK(running.occ_limit == occ_next_all + kOccBuffer);
    }
    std::printf("open queue scans over 128 starts, eager 128, current %zu\n", open_scans);
    CHECK(open_scans == (decode ? 1u : 128u));
    open_scans = 0;
    NvnState independent{};
    occ_begin_current(independent, value);
    CHECK(open_scans == 1);
    CHECK(independent.occ_limit == occ_next_all + kOccBuffer);
    open_scans = 0;
    queries_enabled = false;
    occ_begin_current(*cur_state, value);
    CHECK(running.occ_limit == 0);
    CHECK(open_scans == 0);
    queries_enabled = true;
    occ_next_all = base + capacity;
    occ_begin_current(*cur_state, value);
    CHECK(running.occ_limit == occ_next_all + kOccBuffer);
    ++occ_next_all;
    occ_begin_current(*cur_state, value);
    CHECK(running.occ_limit == 0);

    // Resuming the stopped queue retires its previous run before scanning.
    cur_state = &stopped;
    occ_begin_current(*cur_state, value);
    occ_begin_current(*cur_state, value);
    CHECK(stopped.occ_limit == 0);
    CHECK(occ_st.split == saved_splits + 1);
    CHECK(occ_pending.live().size() == 1);
    if (!occ_pending.live().empty()) {
        CHECK(occ_pending.live().front().first == base);
        occ_pending.consume(1);
    }
    occ_freeing.push_back({base, 1, value});
    occ_begin_current(*cur_state, value);
    CHECK(stopped.occ_limit == 0);
    occ_freeing.clear();
    occ_begin_current(*cur_state, value);
    CHECK(stopped.occ_limit == occ_next_all + kOccBuffer);

    // A lower next number invalidates the remembered floor. The queue-less
    // state, too, can own a run outside the newly available window.
    occ_next_all = base + 3;
    state.occ_on = true;
    state.occ_first = occ_next_all - capacity - 1;
    open_scans = 0;
    occ_begin_current(*cur_state, value);
    CHECK(open_scans == 1);
    CHECK(stopped.occ_limit == 0);
    state.occ_on = false;
    occ_begin_current(*cur_state, value);
    CHECK(stopped.occ_limit == occ_next_all + kOccBuffer);
    cur_state = &state;
    state = {};
    qstates.clear();
    occ_pending = std::move(pending);
    occ_freeing = std::move(freeing);
    occ_next_all = saved_next;
    occ_st.split = saved_splits;
    queries_enabled = saved_queries;
}

TEST_CASE("reset compares the entire counter type and retires only an abandoned range") {
    NvnState s;
    s.samples_passed = 70;
    s.occ_on = s.occ_color = s.occ_overflow = true;
    s.occ_first = 7, s.occ_next = 12, s.occ_limit = 24;
    REQUIRE(occ_pending.live().empty());
    reset(s, NVN_COUNTER_TYPE_SAMPLES_PASSED | NVN_COUNTER_WRITTEN);
    reset(s, NVN_COUNTER_TYPE_SAMPLES_PASSED, 0);
    EXPECT(s.samples_passed == 70 && s.occ_first == 7 && s.occ_color && s.occ_overflow && occ_pending.live().empty());
    reset(s, NVN_COUNTER_TYPE_SAMPLES_PASSED | NVN_COUNTER_WRITTEN, 4);
    EXPECT(!s.samples_passed && s.occ_on && s.occ_first == 12 && !s.occ_color && !s.occ_overflow);
    reset(s);
    REQUIRE(occ_pending.live().size() == 1);
    const auto& freed = occ_pending.live().front();
    EXPECT(freed.first == 7 && freed.n == 5 && freed.value == value && !freed.addr && freed.part == rec_part_next);
    occ_pending.consume(1);
}

TEST_CASE("counter commands close before the tick and own both guest words before retirement") {
    const auto pool = occ_pool;
    occ_pool = (VkQueryPool)1;
    REQUIRE(occ_pending.live().empty());
    static NvnState s;
    static unsigned phase;
    static bool samples;
    static uint64_t seq;
    struct Clock {
        static uint64_t ticks() {
            EXPECT(phase == 0 && s.occ_on == !samples && seq == occ_seq);
            phase = 1;
            return 5000;
        }
        static uint64_t gpu_guest(uint64_t addr) { return addr + 0x1000; }
    } clock;
    const auto* host = &clock;
    static const auto getenv = [](const char*) -> const char* { return nullptr; };
    const uint64_t ts_anchor_ns = 60000, rec_cur_value = 720;
    static const auto settings_start = [] { struct Config { int timestamp_scale_milli = 0; }; return Config{}; };
    const auto dump_on = [] { return false; };
    const auto dump_seq = [] { return 0; };
    unsigned written = 0, owned = 0;
    const auto command = [&](uint64_t type, uint32_t avail) {
        const nvn_p_counter raw{type, UINT64_MAX - 7};
        alignas(uint64_t) uint8_t bytes[1 + sizeof raw]{};
        std::memcpy(bytes + 1, &raw, sizeof raw);
        const auto* a = bytes + 1;
        nvn_p_counter input{};
        std::memcpy(&input, a, avail);
        samples = (uint32_t)input.type == NVN_COUNTER_TYPE_SAMPLES_PASSED;
        const bool flag = (input.type & NVN_COUNTER_WRITTEN) != 0;
        s.occ_first = 7, s.occ_next = 12, s.occ_on = true, s.occ_overflow = false;
        seq = occ_seq;
        phase = 0;
        auto guest_cpu_write = [&](uint64_t at, const uint64_t* rec, uint64_t bytes) {
            EXPECT(phase == 1 && seq == occ_seq);
            EXPECT(at == input.addr + (flag ? 8 : 0) && bytes == (flag ? 8 : 16));
            if (!flag) EXPECT(rec[0] == (samples ? kOccVisible : 0));
            EXPECT(rec[flag ? 0 : 1] == 1344);  // (60000 + (160000 - 60000) / 10) * 12 / 625
            ++written;
            phase = 2;
            return 0;
        };
        auto memory_cpu_owned = [&](uint64_t guest_addr, uint64_t bytes) {
            EXPECT(phase == 2 && seq == occ_seq && occ_pending.live().empty());
            EXPECT(guest_addr == input.addr + 0x1000 && bytes == 16);
            ++owned;
            phase = 3;
        };
        switch (uint32_t op = NOP_REPORT_COUNTER; op) {
#include "cut/occ_counter.inc"
        }
        EXPECT(phase == 3 && occ_seq == seq + 1);
        const auto pending = occ_pending.live();
        REQUIRE(pending.size() == size_t(samples));
        if (samples) {
            const auto& r = pending.front();
            EXPECT(r.addr == (flag ? 0 : input.addr) && r.first == 7 && r.n == 5);
            EXPECT(r.ts == 1344 && r.seq == occ_seq && r.value == rec_cur_value);
            occ_pending.consume(1);
        }
    };
    const auto prefixes = [&] {
        written = owned = 0;
        constexpr uint64_t types[] = {1, 1 | NVN_COUNTER_WRITTEN, 0, NVN_COUNTER_WRITTEN, (uint64_t{1} << 34) | 1};
        for (auto type : types)
            for (uint32_t n = 0; n <= sizeof(nvn_p_counter); ++n) command(type, n);
        EXPECT(written == 85 && owned == 85);
    };
    const auto* prior = replay_ops.exchange(nullptr);
    prefixes();
    replay_ops.store(prior);
#ifdef LS_NVN_PARITY
    command_reports = 0;
    prefixes();   // v2 receives the subtype from replay.
    EXPECT(command_reports == 0);
    dispatch_ops.store(&report_ops);
    prefixes();   // v1 receives the unaligned command itself.
    dispatch_ops.store(nullptr);
    EXPECT(command_reports == 85);
#endif
    occ_pool = pool;
}

#ifdef LS_NVN_PARITY
TEST_CASE("counter clocks use the same anchor, rounding and fixed counts across reports") {
    static uint64_t now;
    const auto ticks = [] { return now; };
    for (double scale : {0.0, 0.001, 0.1, 1.0, 1.25}) {
        for (bool global : {false, true}) {
            for (int fixed : {-1, 0, 4096}) {
                nvn_counter_clock ref{scale, fixed, 0, (uint8_t)global}, rust = ref;
                for (uint64_t t : {0ull, 1ull, 41ull, 177ull, 0x10000003ull, (1ull << 49) + 99, ~0ull}) {
                    if (scale > 1 && t == UINT64_MAX) continue;  // outside the C++ integer conversion range
                    now = t;
                    const uint64_t anchor = t & 1 ? 3001 : 0;
                    NvnState s;
                    s.samples_passed = (1ull << 32) + 7;
                    s.occ_on = s.occ_color = true;
                    s.occ_first = UINT64_MAX - 4, s.occ_next = 3, s.occ_overflow = t == 41;
                    NvnState copy = s;
                    uint64_t a[2], b[2];
                    replay_ops.store(nullptr);
                    const auto oracle = counter_words(s, 1, ref, anchor, ticks, a);
                    replay_ops.store(&test_ops);
                    const auto actual = counter_words(copy, 1, rust, anchor, ticks, b);
                    EXPECT(a[0] == b[0] && a[1] == b[1] && ref.base == rust.base);
                    EXPECT(oracle.first == actual.first && oracle.n == actual.n && oracle.counted == actual.counted &&
                           oracle.color == actual.color && !copy.occ_on && !copy.occ_overflow);
                }
            }
        }
    }
}
#endif

TEST_CASE("occlusion runs: a planner reset never frees queries, and a copied queue inherits none") {
    NvnState s{};
    s.occ_next = kOccPool - 1;
    s.occ_limit = s.occ_next + 2;
    const auto pending = occ_pending.live().size();
    const auto lo = occ_part_lo, hi = occ_part_hi;
    const auto pool = occ_pool;
    occ_pool = (VkQueryPool)1;
    DrawArgs da;
    take_calls = 0;
    for (int i = 0; i < 1024; ++i) occ_take(s, da);
    EXPECT(!da.occ_pool && s.occ_next == kOccPool - 1);
    occ_counter_reset(s, 42, true);
    s.render_enabled = false;
    occ_take(s, da);
    s.render_enabled = true;
    s.raster_discard = true;
    occ_take(s, da);
    s.raster_discard = false;
    EXPECT(!da.occ_pool && !s.occ_color && s.occ_next == s.occ_first);
    EXPECT(!take_calls);
    occ_take(s, da, true);
    EXPECT(da.occ_pool == occ_pool && da.occ_query == kOccPool - 1);
    EXPECT(!occ_close(s, false).counted && s.occ_on);
    NvnState plan = s;
    occ_counter_reset(plan, 42, true);
    EXPECT(occ_pending.live().size() == pending && plan.occ_on && plan.occ_first == kOccPool);
    const auto empty = occ_close(plan, true);
    EXPECT(empty.counted && !empty.n && !empty.color && empty.first == kOccPool);
    occ_take(s, da, true);
    EXPECT(da.occ_query == 0 && s.occ_next == s.occ_limit);
    DrawArgs full;
    occ_take(s, full, true);
    s.chmask.mask = 1;
    occ_take(s, full, true);
    EXPECT(!full.occ_pool && s.occ_overflow && s.occ_color);
    for (int i = 0; i < 1024; ++i) occ_take(s, full, true);
    EXPECT(take_calls == (replay_ops.load() ? 4 : 0));
    EXPECT(!full.occ_pool && s.occ_next == s.occ_limit);
    NvnState copy = s;
    occ_state_copied(copy);
    EXPECT(!copy.occ_on && !copy.occ_overflow && !copy.occ_color && copy.occ_first == s.occ_next);
    const auto unknown = occ_close(s, true);
    EXPECT(!unknown.counted && unknown.color && unknown.n == 2 && unknown.first == kOccPool - 1);
    EXPECT(!s.occ_on && !s.occ_overflow && s.occ_color && !occ_close(s, true).color);
    occ_counter_reset(s, 42);
    EXPECT(!s.occ_on && !s.occ_color && s.occ_first == s.occ_next);
    EXPECT(occ_pending.live().size() == pending && occ_part_lo == lo && occ_part_hi == hi);
    occ_pool = pool;
}

TEST_CASE("the wiring: every draw takes its query before it is recorded; each draw command right after its query's issue") {
    const std::string replay = read_repo_file("gpu/vk/vk_replay.cpp"), draw = read_repo_file("gpu/vk/vk_draw.cpp");
    CHECK(src_has(src_block(replay, "bool occ_copy_wanted()"), "return dev.policy.occ_copy;"));
    const std::string loop = src_block(replay, "void replay(VkCommandBuffer& cmd, NvnState& s, const uint8_t* p");
    const auto mesh = src_block(loop, "case NOP_DRAW_MESH: {");
    CHECK(src_has(mesh, "[[fallthrough]];"));
    CHECK(!src_has(mesh, "break;"));
    const auto draws = src_block(loop, "case NOP_DRAW: case NOP_DRAW_IDX: case NOP_DRAW_INDIRECT: {");
    src_in_order(draws, {"DrawArgs da;", "occ_take(s, da);", "if (s.render_enabled && !s.raster_discard) {",
                        "decode_draw(da, h.op, a, avail);", "if (da.mesh) da.op = p;", "draw(cmd, s, da);", "s.samples_passed += 16;"});
    CHECK(!src_has(draws.substr(std::min(draws.size(), draws.find("occ_take(s, da);"))), "DrawArgs da;"));
    src_in_order(src_block(loop, "case NOP_REPORT_COUNTER: {"),
                 {"dispatch->counter_report(", "counter_words(s, ", "guest_cpu_write(", "memory_cpu_owned(",
                  "occ_reported(report.run, report.addr, report.words[1], report.timestamp_only != 0, rec_cur_value);"});
    CHECK(src_has(src_block(loop, "case NOP_RESET_COUNTER: {"), "occ_counter_reset(s, rec_cur_value);"));
    CHECK(!src_has(replay, "occ_value"));
    const std::string handle = src_block(replay, "const uint8_t* replay_handle(");
    src_in_order(handle, {"occ_begin_current(state, rec_cur_value);", "replay(cmd, state, h, turf_actor);"});
    src_in_order(handle, {"~OccEnd() { occ_end_buffer(s); }", "replay(cmd, state, h, turf_actor);"});
    CHECK(src_has(src_block(replay, "void bench_replay("), "occ_begin_current(*cur_state, value);"));
    CHECK(src_has(src_block(replay, "void use_queue_state(uint64_t queue) {"), "occ_state_copied(it->second);"));
    src_in_order(src_block(replay, "bool run_submit("), {"if (value > q.ahead_upto) {", "occ_visible_ahead(handles, n, cb, stop, occ_list);"});
    src_in_order(src_block(replay, "void submit_job("), {"occ_visible_ahead(", "later.push_back("});
    CHECK(src_has(src_block(replay, "Recording& begin_recording(uint64_t value)"), "occ_collect();"));
    for (auto [marker, c] : {std::pair{"void split_part(VkCommandBuffer& cmd) {", "cmd"}, {"void finish_recording(uint64_t value) {", "r.cmd"}}) {
        CAPTURE(marker);
        src_in_order(src_block(replay, marker), {("full_barrier(" + std::string(c) + ", \"barrier (recording end)\");").c_str(),
                                                  ("occ_copy_part(" + std::string(c) + ");").c_str(), "submit_recording("});
    }
    CHECK(src_has(src_block(replay, "void submit_recording("), "occ_part_lo = UINT64_MAX, occ_part_hi = 0;"));
    const std::string fn = src_block(draw, "void draw(VkCommandBuffer cmd, NvnState& s, const DrawArgs& d) {");
    const size_t guard = src_at(fn, "OccGuard occ(cmd, d);");
    src_in_order(fn, {"StatsQuery stats_query(cmd, p, d);", "OccGuard occ(cmd, d);"});
    src_in_order(fn, {"begin_pass(cmd, at);", "OccGuard occ(cmd, d);"});
    std::string before = fn.substr(0, guard);
    for (size_t at; (at = before.find("batch.occ_pool")) != std::string::npos;) before.erase(at, 14);
    CHECK(!src_has(fn, "vkCmdBeginQuery"));
    CHECK(!src_has(before, "d.occ_pool"));
    CHECK(src_has(fn, "if (!vertex_complete) occ.drop(kOccVertexInput);"));
    const std::string body = fn.substr(std::min(guard, fn.size()));
    std::vector<size_t> calls, issues;
    const std::regex call(R"(\bvkCmdDraw\w*\()");
    for (auto it = std::sregex_iterator(body.begin(), body.end(), call); it != std::sregex_iterator(); ++it) calls.push_back(it->position());
    for (size_t at = body.find("occ.issue();"); at != std::string::npos; at = body.find("occ.issue();", at + 1)) issues.push_back(at);
    CHECK(calls.size() >= 12);
    const auto no_way_out = [&](size_t from, size_t to) {
        const std::string between = body.substr(from, to - from);
        return !src_has(between, "SKIP_HERE") && !src_has(between, "return");
    };
    for (size_t at : calls) {
        const size_t issue = body.rfind("occ.issue();", at);
        CHECK(issue != std::string::npos);
        if (issue != std::string::npos) CHECK(no_way_out(issue, at));
    }
    for (size_t at : issues) {   // (and each issue reaches a draw command with no way out first)
        const auto next = std::upper_bound(calls.begin(), calls.end(), at);
        CHECK(next != calls.end());
        if (next != calls.end()) CHECK(no_way_out(at, *next));
    }
    src_in_order(src_block(fn, "if (p.fallback_task && !d.indirect) {"), {"batch.occ_pool = VK_NULL_HANDLE", "draw(cmd, s, batch);"});
}
