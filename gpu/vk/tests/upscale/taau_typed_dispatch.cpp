// vk_draw.cpp's typed_upscale (cut) with Vulkan spies: a format change resets the history and takes the other typed
// pipeline, old history images retire only after 120 presents, and a refused format or scene dispatches nothing.
// A spatial call (a fixed share's network or the full-size pass, temporal=false) is the spatial shader: no history
// image is made or bound, two descriptors are pushed, and an allocation failure cannot turn it away, while the
// temporal call (the 75% network's stand-in) keeps its RGBA/packed history and FXAA. Push bits: 1 the history bound,
// 2 FXAA (the gameplay stand-in's alone). The scene's format being off turns away both call modes.
#define VK_NO_PROTOTYPES
#include <vulkan/vulkan.h>
#include "check.h"
#include "std_all.h"
#include "gpu/vk/shaders/taau_upscale_comp_spv.h"
#include "gpu/vk/shaders/taau_upscale_rgba_comp_spv.h"
// (the spatial variants' modules: their real SPIR-V is checked in rgba16f_scene.cpp, this fixture only tells the four
// apart; defined here so the check compiles on the tree before the spatial variants exist)
static const uint32_t TAAU_UPSCALE_SPATIAL_COMP_SPV[] = {0x07230203u};
static const uint32_t TAAU_UPSCALE_RGBA_SPATIAL_COMP_SPV[] = {0x07230204u};
using VmaAllocation = void*;
struct Texture { uint32_t width = 128, height = 64; VkFormat format = VK_FORMAT_B10G11R11_UFLOAT_PACK32; };
struct { bool push_descriptor = true; VkDevice device = nullptr; } dev;
template <class T> T handle(uintptr_t n) { return reinterpret_cast<T>(n); }
uintptr_t next_handle = 100;
uint64_t frame = 10;
bool tone = true;
bool expect_temporal = true;
unsigned shader_creates = 0, images = 0, retired = 0, dispatches = 0, disturbed = 0;
uint32_t push_bits = 0;
VkFormat history_format = VK_FORMAT_UNDEFINED;
VkPipeline bound = nullptr;
bool fail_image = false;
const uint32_t* expected_module = nullptr;
VkPipelineLayout last_layout = nullptr, layout_packed = nullptr, layout_rgba = nullptr,
                 layout_packed_spatial = nullptr, layout_rgba_spatial = nullptr, expected_layout = nullptr;
bool scene_rgba16f() { return tone; }
bool env_on(const char* name) { return !strcmp(name, "RX_VK_TAAU_CLAMP"); }
uint64_t texture_frame_no() { return frame; }
struct IntelDriverGate {};
struct BuiltinSpv { const uint32_t* code; size_t size; };
#define BUILTIN_SPV(words) BuiltinSpv{words, sizeof words}
VkResult vkCreateDescriptorSetLayout(VkDevice, const VkDescriptorSetLayoutCreateInfo* info, const VkAllocationCallbacks*, VkDescriptorSetLayout* p) {
  REQUIRE(info->bindingCount == (expect_temporal ? 3u : 2u));
  *p = handle<VkDescriptorSetLayout>(++next_handle);
  return VK_SUCCESS;
}
VkResult vkCreatePipelineLayout(VkDevice, const VkPipelineLayoutCreateInfo*, const VkAllocationCallbacks*, VkPipelineLayout* p) {
  *p = last_layout = handle<VkPipelineLayout>(++next_handle);
  return VK_SUCCESS;
}
VkResult guarded_shader_module(const VkShaderModuleCreateInfo* info, VkShaderModule* p) {
  ++shader_creates;
  const uint32_t* code = info->pCode;
  REQUIRE(code == expected_module);   // (the exact variant this call must build, not just any of the four)
  if (code == TAAU_UPSCALE_COMP_SPV) layout_packed = expected_layout = last_layout;
  else if (code == TAAU_UPSCALE_RGBA_COMP_SPV) layout_rgba = expected_layout = last_layout;
  else if (code == TAAU_UPSCALE_SPATIAL_COMP_SPV) layout_packed_spatial = expected_layout = last_layout;
  else layout_rgba_spatial = expected_layout = last_layout;
  *p = handle<VkShaderModule>(++next_handle);
  return VK_SUCCESS;
}
VkResult texture_compute_pipeline(const VkComputePipelineCreateInfo&, VkPipeline& p) { p = handle<VkPipeline>(++next_handle); return VK_SUCCESS; }
void vkDestroyShaderModule(VkDevice, VkShaderModule, const VkAllocationCallbacks*) {}
VkResult vkCreateSampler(VkDevice, const VkSamplerCreateInfo*, const VkAllocationCallbacks*, VkSampler* p) { *p = handle<VkSampler>(++next_handle); return VK_SUCCESS; }
void vkDestroyImageView(VkDevice, VkImageView, const VkAllocationCallbacks*) {}
void destroy_image(VkImage, VmaAllocation) { ++retired; }
bool create_image(const VkImageCreateInfo& info, VkImage& image, VmaAllocation& mem) {
  ++images, history_format = info.format;
  REQUIRE((info.extent.width == 128 && info.extent.height == 64));
  if (fail_image) return false;
  image = handle<VkImage>(++next_handle), mem = handle<void*>(++next_handle);
  return true;
}
VkResult vkCreateImageView(VkDevice, const VkImageViewCreateInfo* info, const VkAllocationCallbacks*, VkImageView* p) {
  REQUIRE(info->format == history_format);
  *p = handle<VkImageView>(++next_handle);
  return VK_SUCCESS;
}
void vkCmdPipelineBarrier2(VkCommandBuffer, const VkDependencyInfo*) {}
void vkCmdBindPipeline(VkCommandBuffer, VkPipelineBindPoint, VkPipeline pipe) { bound = pipe; }
void VKAPI_CALL push(VkCommandBuffer, VkPipelineBindPoint, VkPipelineLayout layout, uint32_t, uint32_t count, const VkWriteDescriptorSet* w) {
  REQUIRE(layout == expected_layout);   // (the pipeline layout pushed is this call variant's own)
  REQUIRE(count == (expect_temporal ? 3u : 2u));
  REQUIRE((w[0].pImageInfo->imageView == handle<VkImageView>(31) && w[1].pImageInfo->imageView == handle<VkImageView>(32)));
  if (expect_temporal) REQUIRE(w[2].pImageInfo->imageView != nullptr);
}
PFN_vkCmdPushDescriptorSetKHR vkCmdPushDescriptorSetKHR = push;
void vkCmdPushConstants(VkCommandBuffer, VkPipelineLayout, VkShaderStageFlags, uint32_t, uint32_t bytes, const void* p) {
  REQUIRE(bytes == 12);
  push_bits = static_cast<const uint32_t*>(p)[2];
}
void vkCmdDispatch(VkCommandBuffer, uint32_t x, uint32_t y, uint32_t z) { REQUIRE((x == 16 && y == 8 && z == 1)); ++dispatches; }
void descriptors_disturbed() { ++disturbed; }
template <class... T> void logf(const char*, T...) {}
template <class... T> void probe_image(T...) {}
#include "cut/taau_typed_upscale.inc"

TEST_CASE("typed_upscale: format changes reset and retire history; the spatial call makes no history; FXAA only for the temporal call") {
  Texture out;
  auto run = [&](bool temporal = true) {
      expect_temporal = temporal;
      const bool rgba = out.format == VK_FORMAT_R16G16B16A16_SFLOAT;
      expected_module = rgba ? (temporal ? TAAU_UPSCALE_RGBA_COMP_SPV : TAAU_UPSCALE_RGBA_SPATIAL_COMP_SPV)
                             : (temporal ? TAAU_UPSCALE_COMP_SPV : TAAU_UPSCALE_SPATIAL_COMP_SPV);
      expected_layout = rgba ? (temporal ? layout_rgba : layout_rgba_spatial)
                             : (temporal ? layout_packed : layout_packed_spatial);
      return typed_upscale(nullptr, handle<VkImageView>(31), handle<VkImageView>(32), &out, 0, 1, "test", temporal);
  };
  CHECK((run() && push_bits == 2 && images == 1));
  const VkPipeline packed = bound;
  ++frame;
  CHECK((run() && push_bits == 3 && images == 1));
  out.format = VK_FORMAT_R16G16B16A16_SFLOAT, ++frame;
  CHECK((run() && push_bits == 2 && images == 2 && shader_creates == 2 && bound != packed));
  const VkPipeline rgba = bound;
  ++frame;
  CHECK((run() && push_bits == 3 && bound == rgba));
  out.format = VK_FORMAT_B10G11R11_UFLOAT_PACK32, ++frame;
  CHECK((run() && push_bits == 2 && images == 3 && shader_creates == 2 && bound == packed && retired == 0));
  frame = 200;   // (the in-flight images retire after 120 presents)
  CHECK((run() && push_bits == 2 && retired == 2));
  // (a spatial call has no history: no image made, two descriptors pushed, a pipeline of its own)
  CHECK((run(false) && push_bits == 0 && images == 3 && shader_creates == 3 && bound != packed));
  const VkPipeline packed_spatial = bound;
  out.format = VK_FORMAT_R16G16B16A16_SFLOAT;
  CHECK((run(false) && push_bits == 0 && images == 3 && shader_creates == 4 && bound != rgba));
  const VkPipeline rgba_spatial = bound;
  CHECK((packed_spatial != rgba_spatial && packed_spatial != packed && rgba_spatial != rgba));
  // (an allocation failure cannot turn a spatial call away: it makes none)
  fail_image = true;
  CHECK((run(false) && push_bits == 0 && images == 3));
  fail_image = false;
  tone = false;
  CHECK((!run() && !run(false)));
  tone = true;
  const unsigned before = dispatches;
  out.format = VK_FORMAT_R8G8B8A8_UNORM;
  CHECK_FALSE(run());
  CHECK((dispatches == before && disturbed == dispatches && shader_creates == 4));
}
