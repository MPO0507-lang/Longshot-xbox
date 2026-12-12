#include <cstdint>
#include <cstdio>
using VkPipeline = int;
using VkPipelineLayout = int;
enum { VK_IMAGE_LAYOUT_GENERAL, VK_NULL_HANDLE, VK_STRUCTURE_TYPE_WRITE_DESCRIPTOR_SET,
       VK_DESCRIPTOR_TYPE_COMBINED_IMAGE_SAMPLER, VK_DESCRIPTOR_TYPE_STORAGE_IMAGE,
       VK_PIPELINE_BIND_POINT_COMPUTE, VK_SHADER_STAGE_COMPUTE_BIT };
struct VkDescriptorImageInfo { int sampler, view, layout; };
struct VkWriteDescriptorSet {
    int structure, dstBinding = 0, descriptorCount = 0, descriptorType = 0;
    const VkDescriptorImageInfo* pImageInfo = nullptr;
};
int bound, descriptors, pushed, dispatched;
void checkpoint_mark(int, int, char) {}
void vkCmdBindPipeline(int, int, int pipe) { bound = pipe; }
void vkCmdPushDescriptorSetKHR(int, int, int layout, int, int, const VkWriteDescriptorSet*) { descriptors = layout; }
void vkCmdPushConstants(int, int layout, int, int, unsigned, const int32_t*) { pushed = layout; }
void vkCmdDispatch(int, unsigned, unsigned, unsigned) { ++dispatched; }

bool check(bool fixed_basis, bool rgba, bool hdr, int expected) {
    const struct {
        int out = 11, out_hdr = 12, out_rgba = 13, out_wide = 14;
        int out_layout = 21, out_hdr_layout = 22, out_rgba_layout = 23, out_wide_layout = 24;
        int linear = 1, point = 2;
    } s;
    const bool native = true;
    const struct { int view = 1; } final_picture;
    const int cmd = 1, key = 2, out_view = 3, ow = 1920, oh = 1080;
    bound = descriptors = pushed = dispatched = 0;

#include "cut/psycho_out_bind.inc"
    return bound == expected && descriptors == expected + 10 && pushed == descriptors && dispatched == 1;
}
int main() {
    if (!check(false, false, false, 11) || !check(false, false, true, 12) ||
        !check(false, true, true, 13) || !check(true, true, true, 14)) {
        std::fprintf(stderr, "wrong bound output route or layout\n");
        return 1;
    }
}
