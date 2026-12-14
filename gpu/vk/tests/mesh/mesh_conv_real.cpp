// The real mesh_indirect_convert and fallback_record (vk_draw.cpp, cut) over stand-ins: a draw's count words copied into its
// ring slot, the slot published, and the compute fallback dispatching from it (RX_VK_MESH_CONV).
#include "std_all.h"
#include "check.h"
#include "gpu/vk/mesh_conv.h"

using VkCommandBuffer = void*;
using VkBuffer = uint64_t;
using VkDeviceSize = uint64_t;
using VkDeviceAddress = uint64_t;
using VkPipeline = int;
using VkDescriptorSet = int;
using VkPipelineLayout = int;
using VkShaderStageFlags = int;
constexpr VkBuffer VK_NULL_HANDLE = 0;
constexpr uint32_t kPushSize = 16;
constexpr int VK_STRUCTURE_TYPE_MEMORY_BARRIER_2 = 1, VK_STRUCTURE_TYPE_DEPENDENCY_INFO = 2;
constexpr int VK_PIPELINE_STAGE_2_ALL_COMMANDS_BIT = 1, VK_PIPELINE_STAGE_2_ALL_TRANSFER_BIT = 2;
constexpr int VK_PIPELINE_STAGE_2_DRAW_INDIRECT_BIT = 4, VK_PIPELINE_STAGE_2_COMPUTE_SHADER_BIT = 8;
constexpr int VK_PIPELINE_STAGE_2_VERTEX_SHADER_BIT = 16, VK_PIPELINE_STAGE_2_FRAGMENT_SHADER_BIT = 32;
constexpr int VK_ACCESS_2_MEMORY_WRITE_BIT = 1, VK_ACCESS_2_TRANSFER_READ_BIT = 2, VK_ACCESS_2_TRANSFER_WRITE_BIT = 4;
constexpr int VK_ACCESS_2_INDIRECT_COMMAND_READ_BIT = 8, VK_ACCESS_2_SHADER_READ_BIT = 16, VK_ACCESS_2_SHADER_WRITE_BIT = 32;
constexpr int VK_ACCESS_2_UNIFORM_READ_BIT = 64;
constexpr int VK_PIPELINE_BIND_POINT_COMPUTE = 1, VK_SHADER_STAGE_COMPUTE_BIT = 1;
struct VkMemoryBarrier2 { int type; int srcStageMask = 0, srcAccessMask = 0, dstStageMask = 0, dstAccessMask = 0; };
struct VkDependencyInfo { int type; int memoryBarrierCount = 0; VkMemoryBarrier2* pMemoryBarriers = nullptr; };
struct VkBufferCopy { uint64_t srcOffset, dstOffset, size; };
struct DrawArgs {
    bool mesh = true;
    uint64_t indirect = 1, count_addr = 0;
    int max = 2, stride = 8, groups[3] = {};
    uint32_t first_task = 0;
    const void* op = nullptr;
};
struct BufferRef { VkBuffer buffer = 0; uint64_t offset = 0; explicit operator bool() const { return buffer != 0; } };
struct Program { bool fallback_task = false; uint32_t fallback_task_threads = 1; uint64_t key = 0;
    struct Stage { int vk_stage; }; std::vector<Stage> stages{{VK_SHADER_STAGE_COMPUTE_BIT}};
    std::vector<int> fallback_compute{1};
    VkPipelineLayout layout = 0; bool uses_push = false; VkShaderStageFlags push_stages = 0; };
struct NvnState { int dummy = 0; };
struct VkWriteDescriptorSet { int dummy = 0; };
struct FallbackPending {
    NvnState s;
    DrawArgs d;
    VkBuffer records = 0;
    VkDeviceSize offset = 0;
    VkDeviceAddress payload_address = 0, records_address = 0, indirect_input = 0;
    uint32_t fit_shift = 0;
};
struct FallbackCompute {
    Program* p = nullptr;
    VkBuffer records = 0;
    VkDeviceSize offset = 0;
    VkPipeline task = 0, mesh = 0;
    VkDescriptorSet set = 0;
    std::vector<VkWriteDescriptorSet> writes;
    uint32_t task_n = 0, mesh_n = 0;
    uint8_t push[kPushSize] = {};
};
struct FallbackBuffers { VkBuffer records = 3, payload = 0; uint64_t payload_address = 0, records_address = 3, records_bytes = 0;
    bool warp_counters_cleared = false, dropped_cleared = false; };
namespace Shader::Backend::SPIRV {
constexpr uint32_t MESH_FALLBACK_CAPACITY = 64, MESH_FALLBACK_DISPATCH_WORD = 5, MESH_FALLBACK_HEADER_WORDS = 8;
constexpr uint32_t MESH_FALLBACK_DROPPED_WORD = 64;
constexpr uint64_t MESH_FALLBACK_POOL_OFFSET = 100, MESH_FALLBACK_POOL_BYTES = 100, MESH_FALLBACK_POOL_HEADER_BYTES = 4;
constexpr uint64_t WARP_COUNTER_BYTES = 4;
bool MeshFallbackCounters() { return false; }
uint64_t MeshFallbackRecordsBytes() { return 128; }
}
struct { bool mesh_shader = false; } dev;
constexpr uint64_t kMeshRing = 4ull << 20;
VkBuffer mesh_ring = 2, mesh_conv_buf = 0, fallback_draw_records = 0;
uint64_t mesh_conv_off = 0, fallback_indirect_input = 0, fallback_payload_address = 0, fallback_records_address = 0;
VkDeviceSize fallback_draw_offset = 0;   // (RX_VK_FALLBACK_OVERLAP's slice: 0 here)
uint32_t fallback_fit_shift = 0;
int mesh_mode = 2;
std::atomic<bool> mesh_ring_filled{true};
std::atomic<uint64_t> mesh_ring_pos{0};
mesh_conv::Batch mesh_batch;
enum { kMcOne, kMcBatched, kMcStale, kMcFallback, kMcNoMesh, kMcCount };
std::atomic<int64_t> st_mc[kMcCount];
bool mesh_args_rewrite() { return false; }
uint32_t mesh_count_word() { return 0; }
BufferRef gpu_buffer_bind(uint64_t, uint64_t, bool) { return {1, 16}; }
bool mesh_ring_slot(uint32_t, uint64_t* off, uint64_t* start) { *off = 48; *start = 48; return true; }
void end_pass(VkCommandBuffer) {}
struct GprofSpan { GprofSpan(VkCommandBuffer, const char*) {} };
#define PROF_EXACT() ((void)0)
struct StageBarrier { uint64_t src_stage, src_access, dst_stage, dst_access; std::string label; };
std::vector<StageBarrier> stage_barriers;
void full_barrier(VkCommandBuffer, const char* = nullptr) {}
void stage_barrier(VkCommandBuffer, uint64_t ss, uint64_t sa, uint64_t ds, uint64_t da, const char* label = nullptr) {
    stage_barriers.push_back({ss, sa, ds, da, label ? label : ""});
}
void note_pass_start_clean(VkCommandBuffer) {}
bool writes_memory(const Program&) { return false; }
void vkCmdPipelineBarrier2(VkCommandBuffer, const VkDependencyInfo*) {}
struct Fill { VkBuffer buffer; uint64_t offset, size; uint32_t data; };
std::vector<Fill> fills;
void vkCmdFillBuffer(VkCommandBuffer, VkBuffer b, uint64_t off, uint64_t size, uint32_t data) { fills.push_back({b, off, size, data}); }
std::vector<VkBufferCopy> copies;
VkBuffer copy_src = 0, copy_dst = 0, dispatch_buf = 0;
uint64_t dispatch_off = 0;
void vkCmdCopyBuffer(VkCommandBuffer, VkBuffer src, VkBuffer dst, uint32_t n, const VkBufferCopy* regions) {
    copy_src = src; copy_dst = dst; copies.assign(regions, regions + n);
}
void vkCmdDispatchIndirect(VkCommandBuffer, VkBuffer b, uint64_t off) { dispatch_buf = b; dispatch_off = off; }
void vkCmdDispatch(VkCommandBuffer, uint32_t, uint32_t, uint32_t) {}
void vkCmdBindPipeline(VkCommandBuffer, int, int) {}
struct { Program* prog = nullptr; } descriptors;
auto& dw() { return descriptors; }
FallbackBuffers buffers;
bool fallback_buffers_of(Program&, FallbackBuffers*& f) { f = &buffers; return true; }
std::vector<FallbackBuffers>& fallback_buffers() { static std::vector<FallbackBuffers> sets; return sets; }   // (the thread's sets before `buffers`)
bool fallback_pipelines_ready(Program&) { return true; }
uint64_t fallback_buffer_address(VkBuffer b) { return b; }
bool gprof_on() { return false; }
bool bind_descriptors(VkCommandBuffer, int, Program&) { return true; }
void push_constants(VkCommandBuffer, Program&, void*, uint32_t) {}
void fallback_warp_counters(VkCommandBuffer, const FallbackBuffers&) {}
void fallback_dropped(VkCommandBuffer) {}
namespace rt {   // (vk_rt.h: ray tracing off here)
bool on() { return false; }
void scene_fallback_recorded(VkCommandBuffer, const Program&) {}
}
template<class... T> void logf(const char*, T...) {}
enum LogLevel : int { log_error, log_warn, log_info, log_debug, log_trace };   // (vk_internal.h's)
template<class... T> void logf_at(int, const char*, T...) {}
std::vector<FallbackPending>& fallback_batch() { static std::vector<FallbackPending> b; return b; }
std::vector<FallbackCompute>& fallback_computes() { static std::vector<FallbackCompute> c; return c; }
std::atomic<int64_t> st_fb_batches{0}, st_fb_batched{0}, st_fb_alone{0};
VkBuffer fallback_batch_records = VK_NULL_HANDLE;
bool other_work_since_barrier = false;
VkCommandBuffer barrier_cmd_state = nullptr;
uint64_t barrier_epoch_state = 1, shader_write_barrier_epoch = UINT64_MAX;
bool frag_clean_state = true;
bool fallback_narrow_barriers_on() { return true; }
bool barrier_cmd_is(VkCommandBuffer cmd) { return cmd == barrier_cmd_state; }
uint64_t barrier_last_epoch() { return barrier_epoch_state; }
bool barrier_or_frag_clean(VkCommandBuffer cmd) { return cmd == barrier_cmd_state && frag_clean_state; }
void frame_overlap_op(bool) {}
void checkpoint(VkCommandBuffer, const Program&, char) {}
void vkCmdBindDescriptorSets(VkCommandBuffer, int, VkPipelineLayout, uint32_t, uint32_t, const VkDescriptorSet*, uint32_t, const uint32_t*) {}
void vkCmdPushDescriptorSetKHR(VkCommandBuffer, int, VkPipelineLayout, uint32_t, uint32_t, const VkWriteDescriptorSet*) {}
void vkCmdPushConstants(VkCommandBuffer, VkPipelineLayout, VkShaderStageFlags, uint32_t, uint32_t, const void*) {}
void descriptors_disturbed() {}
int batch_draws_executed = 0;
void draw(VkCommandBuffer, NvnState&, const DrawArgs&) { batch_draws_executed++; }
uint64_t texture_frame_no() { return 0; }

#include "cut/mesh_conv_real.inc"

TEST_CASE("the fallback copies, publishes and dispatches the converted arguments") {
    VkCommandBuffer cmd = reinterpret_cast<VkCommandBuffer>(1);
    DrawArgs d;
    Program p;
    descriptors.prog = &p;
    stage_barriers.clear();
    CHECK((mesh_indirect_convert(cmd, d)));
    CHECK((copy_src == 1 && copy_dst == mesh_ring && copies.size() == 2));
    CHECK((copies[0].srcOffset == 16 && copies[0].dstOffset == 48 && copies[0].size == 4));
    CHECK((copies[1].srcOffset == 24 && copies[1].dstOffset == 60 && copies[1].size == 4));
    CHECK((mesh_conv_buf == mesh_ring && mesh_conv_off == 48));
    // Verify mesh_indirect_convert published the transfer writes to indirect command reads.
    REQUIRE(!stage_barriers.empty());
    CHECK((stage_barriers.back().src_stage & VK_PIPELINE_STAGE_2_ALL_TRANSFER_BIT) != 0);
    CHECK((stage_barriers.back().src_access & VK_ACCESS_2_TRANSFER_WRITE_BIT) != 0);
    CHECK((stage_barriers.back().dst_stage & VK_PIPELINE_STAGE_2_DRAW_INDIRECT_BIT) != 0);
    CHECK((stage_barriers.back().dst_access & VK_ACCESS_2_INDIRECT_COMMAND_READ_BIT) != 0);
    stage_barriers.clear();
    CHECK((fallback_record(cmd, p, d)));
    CHECK((dispatch_buf == mesh_ring && dispatch_off == 48));
    // Verify fallback_record published header transfer writes to compute shader + indirect reads.
    bool saw_header = false;
    for (const StageBarrier& b : stage_barriers) {
        if ((b.src_stage & VK_PIPELINE_STAGE_2_ALL_TRANSFER_BIT) &&
            (b.src_access & VK_ACCESS_2_TRANSFER_WRITE_BIT) &&
            (b.dst_stage & VK_PIPELINE_STAGE_2_COMPUTE_SHADER_BIT) &&
            (b.dst_stage & VK_PIPELINE_STAGE_2_DRAW_INDIRECT_BIT) &&
            (b.dst_access & VK_ACCESS_2_SHADER_READ_BIT) &&
            (b.dst_access & VK_ACCESS_2_SHADER_WRITE_BIT) &&
            (b.dst_access & VK_ACCESS_2_INDIRECT_COMMAND_READ_BIT))
            saw_header = true;
    }
    CHECK_MESSAGE(saw_header, "fallback_record must publish header transfer writes to compute/indirect stages");

    // Verify task-to-mesh and mesh-to-draw barriers publish compute writes to uniform reads as well as SSBO/indirect reads (F16).
    Program task_prog;
    task_prog.fallback_task = true;
    task_prog.stages = {{VK_SHADER_STAGE_COMPUTE_BIT}, {VK_SHADER_STAGE_COMPUTE_BIT}};
    task_prog.fallback_compute = {1, 2};
    descriptors.prog = &task_prog;
    stage_barriers.clear();
    CHECK((fallback_record(cmd, task_prog, d)));
    REQUIRE(stage_barriers.size() == 3);
    CHECK(stage_barriers[0].label == "barrier (fallback header)");
    CHECK(stage_barriers[1].label == "barrier (fallback mesh)");
    CHECK((stage_barriers[1].src_stage & VK_PIPELINE_STAGE_2_COMPUTE_SHADER_BIT) != 0);
    CHECK((stage_barriers[1].src_access & VK_ACCESS_2_SHADER_WRITE_BIT) != 0);
    CHECK((stage_barriers[1].dst_stage & VK_PIPELINE_STAGE_2_DRAW_INDIRECT_BIT) != 0);
    CHECK((stage_barriers[1].dst_stage & VK_PIPELINE_STAGE_2_COMPUTE_SHADER_BIT) != 0);
    CHECK((stage_barriers[1].dst_access & VK_ACCESS_2_INDIRECT_COMMAND_READ_BIT) != 0);
    CHECK((stage_barriers[1].dst_access & VK_ACCESS_2_SHADER_READ_BIT) != 0);
    CHECK((stage_barriers[1].dst_access & VK_ACCESS_2_SHADER_WRITE_BIT) != 0);
    CHECK_MESSAGE((stage_barriers[1].dst_access & VK_ACCESS_2_UNIFORM_READ_BIT) != 0,
                  "task-to-mesh barrier must make task shader writes visible to mesh uniform reads");
    CHECK(stage_barriers[2].label == "barrier (fallback draw)");
    CHECK((stage_barriers[2].src_stage & VK_PIPELINE_STAGE_2_COMPUTE_SHADER_BIT) != 0);
    CHECK((stage_barriers[2].src_access & VK_ACCESS_2_SHADER_WRITE_BIT) != 0);
    CHECK((stage_barriers[2].dst_stage & VK_PIPELINE_STAGE_2_VERTEX_SHADER_BIT) != 0);
    CHECK((stage_barriers[2].dst_stage & VK_PIPELINE_STAGE_2_FRAGMENT_SHADER_BIT) != 0);
    CHECK((stage_barriers[2].dst_access & VK_ACCESS_2_UNIFORM_READ_BIT) != 0);
    CHECK((stage_barriers[2].dst_access & VK_ACCESS_2_SHADER_READ_BIT) != 0);
    CHECK((stage_barriers[2].dst_access & VK_ACCESS_2_INDIRECT_COMMAND_READ_BIT) != 0);
}

TEST_CASE("fallback_batch_flush covers prior fragment SSBO writes and publishes task writes to mesh uniform reads") {
    VkCommandBuffer cmd = reinterpret_cast<VkCommandBuffer>(1);
    VkCommandBuffer other_cmd = reinterpret_cast<VkCommandBuffer>(2);
    Program p;
    p.fallback_task = true;
    p.stages = {{VK_SHADER_STAGE_COMPUTE_BIT}, {VK_SHADER_STAGE_COMPUTE_BIT}};
    p.fallback_compute = {1, 2};
    auto queue_one = [&] {
        fallback_batch().clear();
        fallback_computes().clear();
        FallbackPending pend{};
        pend.records = 3;
        fallback_batch().push_back(pend);
        FallbackCompute comp{};
        comp.p = &p;
        comp.records = 3;
        comp.task = 1;
        comp.mesh = 2;
        comp.task_n = 1;
        fallback_computes().push_back(comp);
        stage_barriers.clear();
        batch_draws_executed = 0;
    };

    // 1) Clean prior pass (no fragment/shader SSBO write at the current barrier epoch): narrow header barrier is allowed,
    // and both the header and task-to-mesh barriers publish to uniform reads.
    barrier_cmd_state = cmd;
    barrier_epoch_state = 5;
    shader_write_barrier_epoch = 4;
    other_work_since_barrier = false;
    frag_clean_state = true;
    queue_one();
    fallback_batch_flush(cmd);
    CHECK(batch_draws_executed == 1);
    REQUIRE(stage_barriers.size() == 4);
    CHECK(stage_barriers[1].label == "barrier (fallback batch header)");
    CHECK((stage_barriers[1].src_stage & VK_PIPELINE_STAGE_2_ALL_COMMANDS_BIT) == 0);
    CHECK((stage_barriers[1].src_stage & VK_PIPELINE_STAGE_2_ALL_TRANSFER_BIT) != 0);
    CHECK((stage_barriers[1].src_stage & VK_PIPELINE_STAGE_2_COMPUTE_SHADER_BIT) != 0);
    CHECK((stage_barriers[1].dst_access & VK_ACCESS_2_UNIFORM_READ_BIT) != 0);
    CHECK(stage_barriers[2].label == "barrier (fallback batch mesh)");
    CHECK((stage_barriers[2].dst_access & VK_ACCESS_2_UNIFORM_READ_BIT) != 0);
    CHECK(stage_barriers[3].label == "barrier (fallback batch draw)");
    CHECK((stage_barriers[3].dst_access & VK_ACCESS_2_UNIFORM_READ_BIT) != 0);

    // 2) Fragment/shader SSBO write followed by a fallback batch: pass-start barrier bumps epoch to 6, draw() stamps
    // shader_write_barrier_epoch = barrier_last_epoch() (6) after begin_pass(); fallback_batch_flush must escalate the
    // header barrier to ALL_COMMANDS so fragment SSBO writes are visible to fallback compute/indirect/uniform reads.
    barrier_cmd_state = cmd;
    barrier_epoch_state = 6;
    shader_write_barrier_epoch = barrier_last_epoch();
    other_work_since_barrier = false;
    queue_one();
    fallback_batch_flush(cmd);
    CHECK(batch_draws_executed == 1);
    REQUIRE(stage_barriers.size() == 4);
    CHECK(stage_barriers[1].label == "barrier (fallback batch header)");
    CHECK_MESSAGE((stage_barriers[1].src_stage & VK_PIPELINE_STAGE_2_ALL_COMMANDS_BIT) != 0,
                  "fallback batch after a fragment/shader SSBO write must barrier ALL_COMMANDS");
    CHECK((stage_barriers[1].src_access & VK_ACCESS_2_SHADER_WRITE_BIT) != 0);
    CHECK((stage_barriers[1].src_access & VK_ACCESS_2_TRANSFER_WRITE_BIT) != 0);
    CHECK((stage_barriers[1].dst_stage & VK_PIPELINE_STAGE_2_COMPUTE_SHADER_BIT) != 0);
    CHECK((stage_barriers[1].dst_stage & VK_PIPELINE_STAGE_2_DRAW_INDIRECT_BIT) != 0);
    CHECK((stage_barriers[1].dst_access & VK_ACCESS_2_SHADER_READ_BIT) != 0);
    CHECK((stage_barriers[1].dst_access & VK_ACCESS_2_SHADER_WRITE_BIT) != 0);
    CHECK((stage_barriers[1].dst_access & VK_ACCESS_2_UNIFORM_READ_BIT) != 0);
    CHECK((stage_barriers[1].dst_access & VK_ACCESS_2_INDIRECT_COMMAND_READ_BIT) != 0);

    // 3) Unrelated command buffer (no prior barrier on this cmd): must also escalate to ALL_COMMANDS.
    barrier_cmd_state = cmd;
    shader_write_barrier_epoch = 4;
    queue_one();
    fallback_batch_flush(other_cmd);
    REQUIRE(stage_barriers.size() == 4);
    CHECK((stage_barriers[1].src_stage & VK_PIPELINE_STAGE_2_ALL_COMMANDS_BIT) != 0);
}

// (#3920) The count of meshlets left out, in a task draw's payload: a thread's first payload starts it at 0 when first used;
// a payload it grew to takes the count of the newest one before it, so the newest holds the thread's whole count (which
// fallback_dropped reads alone); a payload already in use is left alone
namespace {
constexpr uint64_t kDroppedByte = uint64_t{Shader::Backend::SPIRV::MESH_FALLBACK_DROPPED_WORD} * 4;
bool FilledAtZero(VkBuffer payload) {
    for (const Fill& f : fills)
        if (f.buffer == payload && f.offset == kDroppedByte && f.size == 4 && f.data == 0) return true;
    return false;
}
bool FilledAtAll(VkBuffer payload) {
    for (const Fill& f : fills)
        if (f.buffer == payload) return true;
    return false;
}
void Draw(bool task) {
    VkCommandBuffer cmd = reinterpret_cast<VkCommandBuffer>(1);
    DrawArgs d;
    Program p;
    p.fallback_task = task;
    p.stages = {{VK_SHADER_STAGE_COMPUTE_BIT}, {VK_SHADER_STAGE_COMPUTE_BIT}};
    p.fallback_compute = {1, 1};
    descriptors.prog = &p;
    mesh_conv_buf = mesh_ring, mesh_conv_off = 48;   // (an indirect draw's converted arguments: this case alone, too)
    fills.clear(), copies.clear(), copy_src = copy_dst = 0;
    CHECK((fallback_record(cmd, p, d)));
}
} // namespace

TEST_CASE("a grown payload carries the count of meshlets left out of the one it outgrew (#3920)") {
    auto& sets = fallback_buffers();
    sets.clear();
    buffers = FallbackBuffers{};
    buffers.payload = 9;   // (the thread's first payload)
    Draw(true);
    CHECK_MESSAGE(FilledAtZero(9), "a thread's first payload does not start its count at 0");
    CHECK_MESSAGE(copy_src == 0, "a thread's first payload copies a count from nowhere");
    CHECK(buffers.dropped_cleared);

    Draw(true);   // (in use: left alone, its count growing)
    CHECK_MESSAGE(!FilledAtZero(9), "a payload's count went back to 0 at a later draw");
    CHECK(copy_src == 0);

    // (grown twice: two sets before it, the newest of them the one it outgrew; its own count not set yet)
    sets = {FallbackBuffers{}, FallbackBuffers{}};
    sets[0].payload = 5, sets[0].dropped_cleared = true;
    sets[1].payload = 7, sets[1].dropped_cleared = true;
    buffers = FallbackBuffers{};
    buffers.payload = 11;
    Draw(true);
    CHECK_MESSAGE((copy_src == 7 && copy_dst == 11), "a grown payload does not take the count of the one it outgrew");
    REQUIRE(copies.size() == 1);
    CHECK((copies[0].srcOffset == kDroppedByte && copies[0].dstOffset == kDroppedByte && copies[0].size == 4));
    CHECK_MESSAGE(!FilledAtAll(11), "a grown payload's count starts again at 0");
    CHECK(buffers.dropped_cleared);

    // (a set whose count was never set is not one outgrown, nor is a set with no payload, a mesh-only program's)
    sets = {FallbackBuffers{}, FallbackBuffers{}, FallbackBuffers{}};
    sets[0].payload = 5, sets[0].dropped_cleared = true;
    sets[1].payload = 7, sets[1].dropped_cleared = false;
    sets[2].payload = 0, sets[2].dropped_cleared = true;
    buffers = FallbackBuffers{};
    buffers.payload = 13;
    Draw(true);
    CHECK_MESSAGE((copy_src == 5 && copy_dst == 13), "a grown payload takes the count of a set whose count was never set");

    // (a mesh draw with no payload: nothing)
    sets.clear();
    buffers = FallbackBuffers{};
    Draw(false);
    CHECK(copy_src == 0);
    CHECK(!buffers.dropped_cleared);
    sets.clear();
    buffers = FallbackBuffers{};
}
