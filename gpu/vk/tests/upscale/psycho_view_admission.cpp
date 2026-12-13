enum {
#include "cut/psycho_view_mapping_values.inc"
};

#include <algorithm>
#include <cstdint>
#include <cstdio>
#include <cstring>
#include <memory>
#include <vector>
#include "../../vk_program_hooks.h"
namespace mkwvk {
program_hooks::Table active_hooks;
const program_hooks::Table* program_hooks_now() { return &active_hooks; }
}
using mkwvk::signed_scene_programs;
using VkImage = uint64_t;
using VkImageView = uint64_t;
using VkCommandBuffer = uint64_t;
using VkPipeline = uint64_t;
using VkFormat = int;
using VkDescriptorType = int;
constexpr int VK_NULL_HANDLE = 0, VK_IMAGE_VIEW_TYPE_2D = 1, VK_FORMAT_UNDEFINED = 0;
constexpr int VK_FORMAT_R16G16B16A16_UNORM = 91, VK_FORMAT_R16G16B16A16_SFLOAT = 97, VK_FORMAT_R8G8B8A8_UNORM = 37, VK_SAMPLE_COUNT_1_BIT = 1;
constexpr int VK_DESCRIPTOR_TYPE_COMBINED_IMAGE_SAMPLER = 1, VK_DESCRIPTOR_TYPE_STORAGE_IMAGE = 3;
constexpr uint64_t kRetainedAaProgram = 11, kQualityUpscaleProgram = 12;
enum class ViewUse { Sample, Storage };

struct Texture {
    VkImage image;
    uint64_t upload_gen = 7;
    uint32_t id = 1, width = 1067, height = 598, levels = 1, layers = 1;
    int samples = VK_SAMPLE_COUNT_1_BIT, format = VK_FORMAT_R16G16B16A16_SFLOAT;
    bool pack = false;
};
struct nvn_texdesc {
    unsigned swizzle_r = NVN_TEXTURE_SWIZZLE_R, swizzle_g = NVN_TEXTURE_SWIZZLE_G;
    unsigned swizzle_b = NVN_TEXTURE_SWIZZLE_B, swizzle_a = NVN_TEXTURE_SWIZZLE_A;
};
struct nvn_tex { nvn_texdesc d; };
struct nvn_view {
    bool set_swizzle = false;
    unsigned swz[4] = {NVN_TEXTURE_SWIZZLE_R, NVN_TEXTURE_SWIZZLE_G, NVN_TEXTURE_SWIZZLE_B, NVN_TEXTURE_SWIZZLE_A};
};
int view_nvn_format(const nvn_tex*, const nvn_view*) { return NVN_FORMAT_RGBA16F; }
bool is_bc5(const Texture&) { return false; }
struct { bool maintenance5 = true; } dev;
bool env_on(const char*) { return false; }

Texture scene{101}, weights{102}, output{103};
struct Slot {
    Texture* texture;
    VkImageView view;
    bool registered = true, has_view = true;
    nvn_view mapping{};
    VkFormat sampled_format = VK_FORMAT_R16G16B16A16_SFLOAT;
    uint32_t level = 0;
};
thread_local VkFormat last_view_format = VK_FORMAT_UNDEFINED;
Slot slots[] = {{&scene, 201}, {&weights, 202}, {&output, 203}};
bool texture_of(int id, nvn_tex* t, nvn_view* v, bool* has_view) {
    if (id < 1 || id > 3 || !slots[id - 1].registered) return false;
    *t = {}, *v = slots[id - 1].mapping, *has_view = slots[id - 1].has_view;
    return true;
}
VkImageView texture_view_of(uint32_t handle, int, ViewUse use, VkFormat, Texture** out = nullptr, uint32_t* level = nullptr) {
    const auto& slot = slots[(handle & 0xFFFFF) - 1];
    if (use == ViewUse::Storage && !slot.registered) return VK_NULL_HANDLE;
    if (out) *out = slot.texture;
    if (level) *level = slot.level;
    last_view_format = use == ViewUse::Sample ? slot.sampled_format : slot.texture->format;
    return slot.view;
}
struct NvnState { uint32_t handles[3] = {0x800001, 0x800002, 3}; };
struct Descriptor { int index, count = 1, format = VK_FORMAT_R16G16B16A16_SFLOAT, type = VK_IMAGE_VIEW_TYPE_2D; bool is_written = true; };
struct Stage {
    struct {
        std::vector<Descriptor> texture_descriptors, image_descriptors;
        bool uses_cooperative_matrix = true;
    } info;
};
struct Program { uint64_t key; std::vector<Stage> stages; };
uint32_t handle_of(const NvnState& s, const Stage&, const Descriptor& d, uint32_t) { return s.handles[d.index]; }
VkFormat image_format(VkFormat format) { return format; }
int view_type(int type) { return type; }

struct VkDescriptorImageInfo { uint64_t sampler; VkImageView imageView; };
struct VkWriteDescriptorSet {
    uint32_t dstBinding, dstArrayElement;
    VkDescriptorType descriptorType;
    uint32_t descriptorCount;
    const VkDescriptorImageInfo* pImageInfo;
};
struct { std::vector<VkDescriptorImageInfo> imgs; std::vector<VkWriteDescriptorSet> writes; } bindings;
auto& dw() { return bindings; }
std::vector<const Texture*> sampled{&scene, &weights, &output};
auto& draw_sampled() { return sampled; }

struct Witness {
    VkImage stock_image = scene.image, private_image = 301;
    uint64_t frame = 10, recording = 12, epoch = 13, stock_upload_gen = scene.upload_gen;
    uint32_t stock_id = scene.id, width = scene.width, height = scene.height;
    VkCommandBuffer command = 4;
};
struct WideAaImage {
    Texture texture{301};
    VkImageView view = 401;
    bool submitted = true;
};
struct Recording {
    Witness fit_aa, wide_upscale;
    std::shared_ptr<WideAaImage> fit_coverage = std::make_shared<WideAaImage>(), borrowed_fit;
} recording;
Recording* cur = &recording;
uint64_t rec_value = 12, work_epoch = 14;
uint64_t texture_frame_no() { return 10; }
const WideAaImage* wide_aa_candidate(const Recording& r) { return r.fit_coverage.get(); }

bool temporal_wanted() { return true; }
bool temporal_spatial() { return false; }
bool temporal_fg_inputs() { return false; }
bool gameplay_network(uint64_t key) { return key == kQualityUpscaleProgram; }
bool temporal_colour_pair(VkFormat in, VkFormat out) { return in == out; }
bool wide_fixed_basis_requested() { return true; }
bool scene_rgba16f() { return true; }
bool fx_any() { return false; }
bool fx_output_on() { return false; }
namespace rt { bool on() { return false; } }
struct Bound { void reset() {} };
Bound bound() { return {}; }
unsigned private_aa_dispatches = 0, quality_dispatches = 0;
VkImageView quality_stock = 0, quality_wide = 0;
bool quality_fixed = false;
void record_private_fit_aa(VkCommandBuffer, VkPipeline, const Program&, const Texture&, const Texture&,
                          const WideAaImage& fit, uint32_t, uint32_t, uint32_t, bool) {
    if (fit.submitted) ++private_aa_dispatches;
}
bool temporal_upscale(VkCommandBuffer, uint64_t, bool, Texture*, VkImageView stock, Texture*, VkImageView,
                      uint32_t, VkImageView wide, bool fixed) {
    ++quality_dispatches;
    quality_stock = stock, quality_wide = wide, quality_fixed = fixed;
    return true;
}

#include "cut/psycho_view_mapping.inc"
#include "cut/psycho_view_joins.inc"
void run_aa(const NvnState& state, const Program& p) { replay_wide_fit_aa(4, 1, state, p, 67, 38, 1); }

int failures = 0;
void check(bool ok, const char* reason) {
    if (!ok) { std::fprintf(stderr, "FAIL: %s\n", reason); ++failures; }
}

int main() {
    mkwvk::active_hooks.signed_scene = {21, 22, kRetainedAaProgram, kQualityUpscaleProgram};
    mkwvk::active_hooks.signed_scene_has_curve = true;
    const NvnState state;
    const Program aa{kRetainedAaProgram, {Stage{{{{0}, {1}}, {{2}}, true}}}};
    const Program quality{kQualityUpscaleProgram, {Stage{{{{0}}, {{2}}, true}}}};
    weights.format = VK_FORMAT_R8G8B8A8_UNORM;
    constexpr unsigned unorm_view = 5, unknown_format = 6;
    for (unsigned arm = 0; arm <= unknown_format; ++arm) {
        const auto keep = arm == 0;
        slots[0].registered = arm != 2;
        scene.pack = arm == 3;
        slots[0].mapping.set_swizzle = arm == 1;
        slots[0].mapping.swz[0] = arm == 1 ? NVN_TEXTURE_SWIZZLE_B : NVN_TEXTURE_SWIZZLE_R;
        slots[0].mapping.swz[2] = arm == 1 ? NVN_TEXTURE_SWIZZLE_R : NVN_TEXTURE_SWIZZLE_B;
        slots[0].view = arm == 1 ? 211 : 201;
        slots[0].sampled_format = VK_FORMAT_R16G16B16A16_SFLOAT;
        if (arm == unorm_view) slots[0].sampled_format = VK_FORMAT_R16G16B16A16_UNORM;
        if (arm == unknown_format) slots[0].sampled_format = VK_FORMAT_UNDEFINED;
        const auto bound_colour = arm == 4 ? 221 : slots[0].view;
        recording.fit_aa = {}, recording.wide_upscale = {};
        check(recording.fit_coverage->submitted && recording.fit_aa.stock_image == scene.image &&
              recording.fit_aa.stock_upload_gen == scene.upload_gen, "control lost its matching submitted witness");
        VkDescriptorImageInfo colour{1, bound_colour}, weight{2, slots[1].view}, store{0, slots[2].view};
        bindings.writes = {{1, 0, VK_DESCRIPTOR_TYPE_COMBINED_IMAGE_SAMPLER, 1, &colour},
                           {2, 0, VK_DESCRIPTOR_TYPE_COMBINED_IMAGE_SAMPLER, 1, &weight},
                           {3, 0, VK_DESCRIPTOR_TYPE_STORAGE_IMAGE, 1, &store}};
        private_aa_dispatches = quality_dispatches = 0;
        run_aa(state, aa);
        check(private_aa_dispatches == unsigned(keep),
              arm == 1 ? "retained AA substituted an identity view for the same image's R/B-swizzled view"
                       : arm >= unorm_view ? "retained AA substituted FP16 for a different or unknown sampled format"
                       : "retained AA admitted an unproven source or declined its identity control");
        bindings.imgs = {colour, store};
        temporal_stand_in(4, state, quality);
        check(quality_dispatches == 1 && quality_fixed && quality_stock == slots[0].view,
              "Quality lost its registered stock input or the established colour basis");
        check((quality_wide != 0) == keep,
              arm == 1 ? "Quality substituted an identity view for the same image's R/B-swizzled view"
                       : arm >= unorm_view ? "Quality substituted FP16 for a different or unknown sampled format"
                       : "Quality admitted an unproven source or declined its identity control");
    }
    slots[0].sampled_format = VK_FORMAT_R16G16B16A16_SFLOAT;
    for (unsigned arm = 0; arm < 5; ++arm) {
        slots[2].level = arm == 2 ? 1 : 0;
        slots[2].texture = arm == 3 ? &weights : &output;
        slots[2].registered = arm != 4;
        recording.fit_aa = {};
        VkDescriptorImageInfo colour{1, slots[0].view}, weight{2, slots[1].view};
        VkDescriptorImageInfo store{0, arm == 1 ? 231 : slots[2].view};
        bindings.writes = {{1, 0, VK_DESCRIPTOR_TYPE_COMBINED_IMAGE_SAMPLER, 1, &colour},
                           {2, 0, VK_DESCRIPTOR_TYPE_COMBINED_IMAGE_SAMPLER, 1, &weight},
                           {3, 0, VK_DESCRIPTOR_TYPE_STORAGE_IMAGE, 1, &store}};
        private_aa_dispatches = 0;
        run_aa(state, aa);
        check(private_aa_dispatches == unsigned(arm == 0),
              "retained AA must use the bound base-level storage view of the observed live output");
    }
    return failures != 0;
}
