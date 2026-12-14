// build_graphics (vk_draw.cpp) with pipeline creation intercepted: the mesh fallback's vertex stage reads records by
// vertex index, with no vertex bindings, so it must not ask for dynamic binding stride (VUID-vkCmdDrawIndirect-pStrides-
// 04913) but keeps dynamic topology and primitive restart; ordinary vertex input keeps all three, native mesh none. And the
// draw's pipeline and vertex binds replayed for ordinary, fallback and ordinary draws with the same buffers.
#define _CRT_SECURE_NO_WARNINGS
#include "check.h"
#include "settings_stand_in.h"
#include <vulkan/vulkan.h>
#include "std_all.h"
#include <utility>
#include "compat/longshot_env.h"
#include "gpu/render/rx_nvn.h"
#include "draw_key.h"
#include "jitter_tie_bias.h"

// Only the collaborators outside pipeline-state construction are stood in.
namespace Shader {
struct Info {
    struct Loads {
        uint32_t mask = 0;
        bool Generic(uint32_t i) const { return (mask & (1u << i)) != 0; }
    } loads;
};
}
struct Stage {
    VkShaderStageFlagBits vk_stage;
    VkShaderModule module = VK_NULL_HANDLE;
    Shader::Info info{};
    int nvn_stage = 0;
};
struct Program {
    uint64_t key = 1;
    bool mesh = false, fallback = false;
    std::vector<Stage> stages;
    VkPipelineLayout layout = VK_NULL_HANDLE;
    VkShaderStageFlags push_stages = 0;
};
constexpr uint32_t kPushSize = 128;   // (vk_draw.cpp's is the SPIR-V back end's: no push is made here)
bool cmd_fast_on() { return true; }   // (RX_VK_CMD_FAST, as shipped)
bool program_modules_dropped(const Program&) { return false; }
struct NvnState {
    uint32_t vattr[16]{};
    int nvattr = 0;
    struct Stream { uint32_t stride = 0, divisor = 0; } vstream[16];
    struct Buffer { uint64_t address = 0, size = 0; } vbuf[16];
    bool depth_clamp = false;
    struct { uint32_t mode = 2; } poly;
    struct { bool a2c = false; } ms;
    struct { uint32_t blend_en = 0; } color;
    nvn_blend_st blend[8]{};
    uint64_t tex_gen[8]{}, ssbo_gen[8]{}, bind_gen{};
};
struct Texture;
#include "cut/pstate_targets.inc"
;
struct {
    bool vertex_divisor = false, eds3_clamp = false, eds3_polygon = false;
    bool provoking_vertex = false, eds3_a2c = false, eds3_blend = false;
    bool task_mesh_fallback = false;
    uint32_t max_vertex_divisor = 0;
    VkPhysicalDeviceProperties props{};
    VkDriverId driver_id = VK_DRIVER_ID_INTEL_OPEN_SOURCE_MESA;
    VkPhysicalDevice physical = VK_NULL_HANDLE;
} dev;
void logf(const char*, ...) {}
void pin_subgroup(VkPipelineShaderStageCreateInfo&) {}
thread_local VkShaderModule rt_xfb_vertex = VK_NULL_HANDLE;   // (the ray tracing's transform feedback capture: unset here)
unsigned format_requests, format_searches;
VkFormat vertex_format(int fmt) { ++format_searches; return mkwvk::vertex_format(fmt); }
#ifdef LS_NVN_PARITY
extern "C" const nvn_draw_maps hos_nvn_replay_draw_maps_v2;
const nvn_draw_maps* transfer_draw_maps() { return &hos_nvn_replay_draw_maps_v2; }
extern "C" nvn_vertex_formats_fn hos_nvn_replay_vertex_formats;
const nvn_vertex_formats* transfer_vertex_formats() { ++format_requests; return hos_nvn_replay_vertex_formats(); }
#else
const nvn_draw_maps* transfer_draw_maps() { return nullptr; }
const nvn_vertex_formats* transfer_vertex_formats() { ++format_requests; return nullptr; }
#endif
#include "cut/draw_maps.inc"
VkFormat supported_vertex_format(VkFormat fmt) { return fmt; }
uint64_t program_wm_sig(const Program&) { return 0; }
uint32_t target_write_mask(uint64_t, const NvnState&, int) { return 15; }
bool depth_aspect(VkFormat) { return false; }
bool has_stencil(VkFormat) { return false; }
bool gpl_libs_cached() { return false; }
bool driver_faults_on() { return false; }
namespace driver_faults {
struct Quarantine {
    enum { kReady, kBusy, kFaulted };
    int begin(uint64_t, bool) { return kReady; }
    bool end(uint64_t, bool) { return false; }
};
}
driver_faults::Quarantine& fault_quarantine() { static driver_faults::Quarantine q; return q; }
std::string driver_faults_path() { return {}; }
void driver_fault_note(uint64_t) {}
constexpr VkResult kDriverFault = static_cast<VkResult>(-77);
bool driver_cache_only = false, quick_build = false, gate_busy = false, slow_full_build = false;
int test_slow_ms() { return 0; }
VkPipelineCache pcache = VK_NULL_HANDLE, driver_ask_cache = VK_NULL_HANDLE;
uint64_t pcache_built_since_save = 0, st_pipelines = 0, st_pipeline_us = 0;

// The Windows-only optimizer workaround is not the behavior under test.
VKAPI_ATTR void VKAPI_CALL vkGetPhysicalDeviceProperties2(VkPhysicalDevice, VkPhysicalDeviceProperties2*) {}

struct Observed {
    unsigned calls = 0;
    bool vertex_input = false, input_assembly = false;
    uint32_t bindings = 0, attributes = 0;
    VkVertexInputBindingDescription binding{};
    std::vector<VkVertexInputAttributeDescription> inputs;
    VkPipelineColorBlendAttachmentState color{};
    VkPrimitiveTopology topology = VK_PRIMITIVE_TOPOLOGY_POINT_LIST;
    VkPolygonMode polygon = VK_POLYGON_MODE_MAX_ENUM;
    std::vector<VkDynamicState> dynamic;
    std::vector<VkShaderStageFlagBits> stages;
} observed;
std::vector<std::pair<VkPipeline, bool>> stride_modes;
VkResult graphics_with(VkPipelineCache, const VkGraphicsPipelineCreateInfo* ci, VkPipeline* out) {
    ++observed.calls;
    if (ci->pColorBlendState && ci->pColorBlendState->attachmentCount)
        observed.color = ci->pColorBlendState->pAttachments[0];
    observed.vertex_input = ci->pVertexInputState != nullptr;
    observed.input_assembly = ci->pInputAssemblyState != nullptr;
    if (const auto* vi = ci->pVertexInputState) {
        observed.bindings = vi->vertexBindingDescriptionCount;
        observed.attributes = vi->vertexAttributeDescriptionCount;
        if (observed.bindings) observed.binding = vi->pVertexBindingDescriptions[0];
        if (observed.attributes) observed.inputs.assign(vi->pVertexAttributeDescriptions, vi->pVertexAttributeDescriptions + observed.attributes);
    }
    if (ci->pInputAssemblyState) observed.topology = ci->pInputAssemblyState->topology;
    if (ci->pRasterizationState) observed.polygon = ci->pRasterizationState->polygonMode;
    observed.dynamic.assign(ci->pDynamicState->pDynamicStates,
                            ci->pDynamicState->pDynamicStates + ci->pDynamicState->dynamicStateCount);
    for (uint32_t i = 0; i < ci->stageCount; ++i) observed.stages.push_back(ci->pStages[i].stage);
    *out = reinterpret_cast<VkPipeline>(uintptr_t{stride_modes.size() + 1});
    const bool static_stride = ci->pVertexInputState &&
        std::find(observed.dynamic.begin(), observed.dynamic.end(), VK_DYNAMIC_STATE_VERTEX_INPUT_BINDING_STRIDE) == observed.dynamic.end();
    stride_modes.emplace_back(*out, static_stride);
    return VK_SUCCESS;
}
#include "cut/pstate_build.inc"

// Replay actual cache decisions; buffer resolution and Vulkan calls are authored stand-ins.
#define FINE_SCOPE(...)
#define FINE_N(...)
// (what the command buffer has bound: vk_draw.cpp's CmdBound and the structs it is made of, as they are there)
#include "cut/pstate_bound_parts.inc"
#include "cut/pstate_cmd_bound.inc"
;
CmdBound bound_state{};
namespace {
constexpr int kNvnStages = 8;
struct { const Program* prog; uint64_t build_id; } writer;
auto& dw() { return writer; }
uint64_t stamps[8]{};
const uint64_t* generations = stamps;
const uint64_t* state_ubo_gen(const NvnState&) { return generations; }
bool enable_delta = true;
bool desc_delta_on() { return enable_delta; }
unsigned stage_queries;
#ifdef LS_NVN_PARITY
extern "C" nvn_desc_stages_fn hos_nvn_desc_stages;
nvn_desc_stages_fn* transfer_desc_stages() { ++stage_queries; return hos_nvn_desc_stages; }
#else
nvn_desc_stages_fn* transfer_desc_stages() { ++stage_queries; return nullptr; }
#endif
unsigned fingerprint_reads, slot_version;
bool desc_fp_on = true, desc_fp_dummy = false;
uint64_t desc_samp_seen = 2, desc_destroy_seen = 3;
uint64_t sampler_registrations_generation() { return desc_samp_seen; }
uint64_t texture_destroy_generation() { return desc_destroy_seen; }
uint32_t texture_slot_version(int) { return slot_version; }
const std::vector<uint64_t>& desc_fp() {
    static const std::vector<uint64_t> slots{7, 9};
    ++fingerprint_reads;
    return slots;
}
#include "cut/pstate_descriptors.inc"

TEST_CASE("descriptor generations compare the active NVN stages and reject compute") {
    NvnState s{};
    DescBound k{};
    uint64_t ug[8]{};
    for (unsigned mask = 0; mask < 256; ++mask) {
        k.stage_mask = static_cast<uint8_t>(mask);
        const bool compute = (mask & (1u << 5)) != 0;
        const auto unchanged = compute ? DescReuse::Rebuild : DescReuse::Keep;
        CHECK(desc_stages_match(k, s, ug) == unchanged);
        CHECK(desc_stages_match(k, s, nullptr) == (compute ? DescReuse::Rebuild : DescReuse::Uniforms));
        for (int i = 0; i < 8; ++i) {
            const bool active = (mask & (1u << i)) != 0;
            ug[i] = UINT64_MAX;
            CHECK(desc_stages_match(k, s, ug) == (active && !compute ? DescReuse::Uniforms : unchanged));
            ug[i] = 0;
            const auto changed = active ? DescReuse::Rebuild : unchanged;
            s.tex_gen[i] = uint64_t{1} << 48;
            CHECK(desc_stages_match(k, s, ug) == changed);
            s.tex_gen[i] = 0;
            k.ssbo_gen[i] = 1;
            CHECK(desc_stages_match(k, s, ug) == changed);
            k.ssbo_gen[i] = 0;
        }
    }
}

TEST_CASE("one stage check covers uniform refresh and a later incompatible binding") {
    NvnState s{};
    DescBound k{};
    k.stage_mask = (1 << 1) | (1 << 7);
    stage_queries = 0;
    CHECK(desc_reuse(k, s, 0, 0, false) == DescReuse::Keep);
    CHECK(stage_queries == 0);
    ++s.bind_gen;
    ++k.ubo_gen[1];
    CHECK(desc_reuse(k, s, 0, 0, false) == DescReuse::Uniforms);
    CHECK(stage_queries == 1);
    ++s.tex_gen[7];
    CHECK(desc_reuse(k, s, 0, 0, false) == DescReuse::Rebuild);
    CHECK(stage_queries == 2);
    --s.tex_gen[7];
    --k.ubo_gen[1];
    CHECK(desc_reuse(k, s, 0, 0, false) == DescReuse::Keep);
    CHECK(desc_reuse(k, s, 1, 0, false) == DescReuse::Uniforms);
    CHECK(desc_reuse(k, s, 1, 1, false) == DescReuse::Rebuild);
    CHECK(desc_reuse(k, s, 1, 0, true) == DescReuse::Rebuild);   // no fingerprint
    generations = nullptr;
    CHECK(desc_reuse(k, s, 0, 0, false) == DescReuse::Uniforms);
    generations = stamps;
    enable_delta = false;
    CHECK(desc_reuse(k, s, 0, 0, false) == DescReuse::Rebuild);
    k.bind = s.bind_gen;
    CHECK(desc_reuse(k, s, 1, 0, false) == DescReuse::Rebuild);
    CHECK(desc_reuse(k, s, 0, 0, false) == DescReuse::Keep);
    enable_delta = true;
    CHECK(desc_reuse(k, s, 1, 0, false) == DescReuse::Uniforms);
}

TEST_CASE("uniform-only publication keeps the same build's slot and stage checks") {
    Program p, other;
    p.stages.push_back({VK_SHADER_STAGE_FRAGMENT_BIT});
    p.stages[0].nvn_stage = 1;
    NvnState s{};
    CmdBound cb{};
    auto& k = cb.desc;
    writer = {&p, 1};
    desc_record_build(k, s, p, false);
    k.prog = &p;
    fingerprint_reads = 0;
    for (unsigned i = 1; i <= 128; ++i) {
        stamps[1] = i;
        ++s.tex_gen[7];   // unused by this program
        REQUIRE(desc_stages_match(k, s, generations) == DescReuse::Uniforms);
        desc_record_build(k, s, p, true);
        CHECK(desc_stages_match(k, s, generations) == DescReuse::Keep);
        CHECK(desc_slots_kept(k, 0));
    }
    CHECK(fingerprint_reads == 0);
    CHECK(desc_slots_kept(k, 1));
    k.fp_dummy = true;
    CHECK_FALSE(desc_slots_kept(k, 1));
    k.fp_dummy = false;
    ++slot_version;
    CHECK_FALSE(desc_slots_kept(k, 0));
    --slot_version;
    ++desc_samp_seen;
    CHECK_FALSE(desc_slots_kept(k, 0));
    --desc_samp_seen;
    ++desc_destroy_seen;
    CHECK_FALSE(desc_slots_kept(k, 0));
    ++s.ssbo_gen[1];
    CHECK(desc_stages_match(k, s, generations) == DescReuse::Rebuild);
    ++writer.build_id;
    desc_record_build(k, s, p, true);
    CHECK(desc_slots_kept(k, 0));
    CHECK(desc_stages_match(k, s, generations) == DescReuse::Keep);
    generations = nullptr;
    desc_record_build(k, s, p, true);
    CHECK(k.ubo_gen[1] == 0);
    CHECK(desc_stages_match(k, s, generations) == DescReuse::Uniforms);
    generations = stamps;
    other.stages.push_back({VK_SHADER_STAGE_MESH_BIT_EXT});
    other.stages[0].nvn_stage = 7;
    writer.prog = &other;
    desc_record_build(k, s, other, true);
    CHECK(k.stage_mask == (1 << 7));
    CHECK(k.tex_gen[7] == s.tex_gen[7]);
    k.prog = &other;
    cb.reset();
    ++s.tex_gen[7];
    desc_record_build(k, s, other, false);
    CHECK(k.tex_gen[7] == s.tex_gen[7]);
    writer.prog = &p;
    ++s.tex_gen[7];
    desc_record_build(k, s, other, true);
    CHECK(k.tex_gen[7] == s.tex_gen[7]);
    writer = {};
    desc_destroy_seen = 3;
    stamps[1] = 0;
    fingerprint_reads = 0;
}
}
struct BufferRef {
    VkBuffer buffer = VK_NULL_HANDLE;
    VkDeviceSize offset = 0;
    explicit operator bool() const { return buffer != VK_NULL_HANDLE; }
};
#include "cut/pstate_kept_vertex.inc"
KeptVertex kept_vb[16]{};
using mkwvk::vertex_bind_reuse;
using mkwvk::vertex_set_same;
using mkwvk::vertex_bind_range;
unsigned vertex_binds = 0, pipeline_binds = 0, buffer_lookups = 0, binding_errors = 0;
bool model_stride_valid = false;
VkBuffer zero_buffer = reinterpret_cast<VkBuffer>(uintptr_t{1});
uint64_t gpu_bind_stamp() { return 1; }
uint64_t lean_bind_stamp() { return gpu_bind_stamp(); }   // (RX_VK_DRAW_OVERHEAD_LEAN: =0's, the stamp itself)
BufferRef gpu_buffer_bind(uint64_t addr, uint64_t, bool) {
    ++buffer_lookups;
    return {reinterpret_cast<VkBuffer>(static_cast<uintptr_t>(addr)), 16};
}
VKAPI_ATTR void VKAPI_CALL vkCmdBindPipeline(VkCommandBuffer, VkPipelineBindPoint point, VkPipeline pl) {
    ++pipeline_binds;
    if (point != VK_PIPELINE_BIND_POINT_GRAPHICS) ++binding_errors;
    const auto found = std::find_if(stride_modes.begin(), stride_modes.end(), [pl](const auto& item) { return item.first == pl; });
    if (found == stride_modes.end()) ++binding_errors;
    else if (found->second) model_stride_valid = false;
}
VKAPI_ATTR void VKAPI_CALL vkCmdBindVertexBuffers2(VkCommandBuffer, uint32_t first, uint32_t count,
    const VkBuffer* buffers, const VkDeviceSize* offsets, const VkDeviceSize* sizes, const VkDeviceSize* strides) {
    ++vertex_binds;
    if (first != 0 || count != 16 || !buffers || !offsets || !sizes || !strides) ++binding_errors;
    else if (buffers[2] != reinterpret_cast<VkBuffer>(uintptr_t{0x1000}) ||
             offsets[2] != 16 || sizes[2] != 64 || strides[2] != 16) ++binding_errors;
    model_stride_valid = true;
}
void replay_vertex_binding(const Program& p, VkPipeline pl, const NvnState& s) {
    VkCommandBuffer cmd = reinterpret_cast<VkCommandBuffer>(uintptr_t{1});
    CmdBound& cb = bound_state;
#include "cut/pstate_bind_pipeline.inc"
    if (p.mesh || p.fallback) return; // These draw paths return before ordinary vertex-buffer binding.
#include "cut/pstate_bind_vertices.inc"
    (void)vertex_complete;
}

void check(bool ok, const char* kind, int part, const char* what) {
    CAPTURE(kind);
    CAPTURE(part);
    CHECK_MESSAGE(ok, what);
}
bool dynamic(VkDynamicState state) {
    return std::find(observed.dynamic.begin(), observed.dynamic.end(), state) != observed.dynamic.end();
}
TEST_CASE("fallback, native mesh and ordinary pipelines' state; the vertex cache across them") {
    NvnState state{};
    state.nvattr = 1;
    nvn_va_st attribute{};
    attribute.fmt = 1;
    attribute.stream = 2;
    std::memcpy(&state.vattr[0], &attribute, sizeof attribute);
    state.vstream[2].stride = 16;
    Targets targets{};
    dev.props.vendorID = 0x8086;
    VkPipeline pipelines[3]{};
    for (int kind = 0; kind < 3; ++kind) {
        const char* name = kind == 0 ? "ordinary" : kind == 1 ? "native mesh" : "fallback";
        Program p;
        p.mesh = kind == 1;
        p.fallback = kind == 2;
        if (kind == 1) {
            p.stages = {{VK_SHADER_STAGE_TASK_BIT_EXT}, {VK_SHADER_STAGE_MESH_BIT_EXT}, {VK_SHADER_STAGE_FRAGMENT_BIT}};
        } else {
            if (p.fallback) p.stages = {{VK_SHADER_STAGE_COMPUTE_BIT}, {VK_SHADER_STAGE_COMPUTE_BIT}};
            p.stages.push_back({VK_SHADER_STAGE_VERTEX_BIT});
            p.stages.back().info.loads.mask = 1;
            p.stages.push_back({VK_SHADER_STAGE_FRAGMENT_BIT});
        }
        for (int part : {-1, 0}) {
            if (p.mesh && part == 0) continue; // Native mesh has no vertex-input library.
            observed = {};
            format_requests = 0;
            const auto pipeline = build_graphics(p, state, targets, VK_PRIMITIVE_TOPOLOGY_TRIANGLE_LIST, part, nullptr);
            CHECK(format_requests == unsigned(kind == 0));
            if (part == -1) pipelines[kind] = pipeline;
            check(pipeline != VK_NULL_HANDLE && observed.calls == 1, name, part, "pipeline creation reached once");
            check(observed.vertex_input == !p.mesh, name, part, "vertex-input state presence");
            check(observed.input_assembly == !p.mesh, name, part, "input-assembly state presence");
            check(observed.bindings == (kind == 0 ? 1u : 0u), name, part, "vertex binding count");
            check(observed.attributes == (kind == 0 ? 1u : 0u), name, part, "vertex attribute count");
            if (kind == 0)
                check(observed.binding.binding == 2 && observed.binding.stride == 16, name, part, "ordinary vertex binding preserved");
            if (!p.mesh)
                check(observed.topology == VK_PRIMITIVE_TOPOLOGY_TRIANGLE_LIST, name, part, "input-assembly topology preserved");
            check(dynamic(VK_DYNAMIC_STATE_VERTEX_INPUT_BINDING_STRIDE) == (kind == 0), name, part,
                  "dynamic stride only for ordinary vertex input");
            check(dynamic(VK_DYNAMIC_STATE_PRIMITIVE_TOPOLOGY) == !p.mesh, name, part,
                  "dynamic topology retained for non-mesh graphics");
            check(dynamic(VK_DYNAMIC_STATE_PRIMITIVE_RESTART_ENABLE) == !p.mesh, name, part,
                  "dynamic primitive restart retained for non-mesh graphics");
            const std::vector<VkShaderStageFlagBits> expected = part == 0 ? std::vector<VkShaderStageFlagBits>{}
                : p.mesh ? std::vector<VkShaderStageFlagBits>{VK_SHADER_STAGE_TASK_BIT_EXT, VK_SHADER_STAGE_MESH_BIT_EXT,
                                                             VK_SHADER_STAGE_FRAGMENT_BIT}
                         : std::vector<VkShaderStageFlagBits>{VK_SHADER_STAGE_VERTEX_BIT, VK_SHADER_STAGE_FRAGMENT_BIT};
            check(observed.stages == expected, name, part, "graphics stages preserved without fallback compute stages");
        }
    }
    state.vbuf[2].address = 0x1000;
    state.vbuf[2].size = 64;
    Program ordinary, fallback, native_mesh;
    fallback.fallback = true;
    native_mesh.mesh = true;
    replay_vertex_binding(ordinary, pipelines[0], state);
    check(vertex_binds == 1 && model_stride_valid, "sequence", -1, "first ordinary draw sets strides");
    replay_vertex_binding(fallback, pipelines[2], state);
    check(vertex_binds == 1 && !model_stride_valid, "sequence", -1, "fallback invalidates stride without a vertex bind");
    replay_vertex_binding(ordinary, pipelines[0], state);
    check(vertex_binds == 2 && model_stride_valid, "sequence", -1, "third draw rebinds identical buffers after fallback");
    check(buffer_lookups == 1, "sequence", -1, "resolved buffer reference remains cached");
    replay_vertex_binding(ordinary, pipelines[0], state);
    check(vertex_binds == 2 && pipeline_binds == 3, "sequence", -1, "repeated ordinary draw still skips redundant binds");
    replay_vertex_binding(native_mesh, pipelines[1], state);
    replay_vertex_binding(ordinary, pipelines[0], state);
    check(vertex_binds == 2 && model_stride_valid, "sequence", -1, "native mesh without vertex-input state preserves strides");
    check(binding_errors == 0, "sequence", -1, "intercepted bind arguments are intact");
}

TEST_CASE("static polygon modes and the dynamic pipeline placeholder") {
    Program p;
    p.stages.push_back({VK_SHADER_STAGE_VERTEX_BIT});
    NvnState s{};
    Targets targets{};
    for (bool enabled : {true, false}) {
        dev.eds3_polygon = enabled;
        for (unsigned mode = 0; mode < 4; ++mode) {
            observed = {};
            s.poly.mode = mode;
            REQUIRE(build_graphics(p, s, targets, VK_PRIMITIVE_TOPOLOGY_TRIANGLE_LIST, -1, nullptr) != VK_NULL_HANDLE);
            CHECK(dynamic(VK_DYNAMIC_STATE_POLYGON_MODE_EXT) == enabled);
            CHECK(observed.polygon == (enabled || mode > 1 ? VK_POLYGON_MODE_FILL
                                      : mode == 0 ? VK_POLYGON_MODE_POINT : VK_POLYGON_MODE_LINE));
        }
    }
}

TEST_CASE("ordinary input uses one table and reserves stream 15 for missing or invalid attributes") {
    NvnState s{};
    s.nvattr = 3;
    s.color.blend_en = 1;
    s.blend[0] = {0, 5, 6, 16, 97, 3, 5};
    const nvn_va_st inputs[] = {{1, 0x7fff, 2}, {1, 1, 15}, {255, 2, 3}, {1, 3, 4}};
    static_assert(sizeof(nvn_va_st) == sizeof(s.vattr[0]));
    std::memcpy(s.vattr, inputs, sizeof inputs);
    Program p;
    p.stages.push_back({VK_SHADER_STAGE_VERTEX_BIT});
    p.stages.back().info.loads.mask = 15;
    observed = {};
    format_requests = format_searches = 0;
    Targets targets{};
    targets.n = 1;
    targets.color_format[0] = VK_FORMAT_R8G8B8A8_UNORM;
    REQUIRE(build_graphics(p, s, targets, VK_PRIMITIVE_TOPOLOGY_TRIANGLE_LIST, -1, nullptr) != VK_NULL_HANDLE);
    const auto& c = observed.color;
    CHECK((c.blendEnable && c.colorWriteMask == 15));
    CHECK((c.srcColorBlendFactor == VK_BLEND_FACTOR_SRC_ALPHA && c.dstColorBlendFactor == VK_BLEND_FACTOR_ONE_MINUS_SRC_ALPHA));
    CHECK((c.srcAlphaBlendFactor == VK_BLEND_FACTOR_SRC1_COLOR && c.dstAlphaBlendFactor == VK_BLEND_FACTOR_CONSTANT_COLOR));
    CHECK((c.colorBlendOp == VK_BLEND_OP_REVERSE_SUBTRACT && c.alphaBlendOp == VK_BLEND_OP_MAX));
    CHECK(format_requests == 1);
#ifdef LS_NVN_PARITY
    CHECK(format_searches == 0);
#else
    CHECK(format_searches == 3);
#endif
    CHECK(observed.bindings == 2);
    REQUIRE(observed.inputs.size() == 4);
    CHECK(observed.inputs[0].binding == 2);
    CHECK(observed.inputs[0].format == VK_FORMAT_R8_UNORM);
    CHECK(observed.inputs[0].offset == 0x3fff);
    for (unsigned i = 1; i < 4; ++i) {
        CHECK(observed.inputs[i].binding == 15);
        CHECK(observed.inputs[i].format == VK_FORMAT_R32_SFLOAT);
        CHECK(observed.inputs[i].offset == 0);
    }
}
