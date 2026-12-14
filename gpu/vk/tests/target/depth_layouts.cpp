// Depth/stencil optimal layouts and the fast Z-clear (cut from vk_texture.cpp, vk_draw.cpp, vk_xfer.cpp, each over its
// own stand-ins): create's UNDEFINED -> TRANSFER_DST -> clear -> ATTACHMENT, texture_transition_layout and
// UploadLayoutGuard's r.upload/r.cmd order, begin_pass/clear_depth_stencil (Rule 5), the transfers' layouts.
#define VK_NO_PROTOTYPES
#include <vulkan/vulkan_core.h>
#include "check.h"
#include "source_text.h"
#include "std_all.h"
#include "gpu/render/rx_nvn.h"
constexpr VkImageLayout UNDEF = VK_IMAGE_LAYOUT_UNDEFINED, GEN = VK_IMAGE_LAYOUT_GENERAL, ATT = VK_IMAGE_LAYOUT_DEPTH_STENCIL_ATTACHMENT_OPTIMAL,
                        RO = VK_IMAGE_LAYOUT_DEPTH_STENCIL_READ_ONLY_OPTIMAL, SRC = VK_IMAGE_LAYOUT_TRANSFER_SRC_OPTIMAL,
                        DST = VK_IMAGE_LAYOUT_TRANSFER_DST_OPTIMAL;
constexpr VkImageAspectFlags DEPTH = VK_IMAGE_ASPECT_DEPTH_BIT, DS = VK_IMAGE_ASPECT_DEPTH_BIT | VK_IMAGE_ASPECT_STENCIL_BIT;
template <class T> static bool is_depth_texture(const T* t) { return t && (t->aspect & DS) != 0; }

namespace create_init {
std::vector<VkImageMemoryBarrier2> barriers;
std::vector<std::pair<bool, VkImageLayout>> clears;   // (depth?, layout)
std::string order;   // (b a barrier, c a clear)
VkCommandBuffer upload_cmd() { return reinterpret_cast<VkCommandBuffer>(0x201); }
bool is_bc(VkFormat f) { return f == VK_FORMAT_BC3_UNORM_BLOCK; }
bool is_astc(VkFormat f) { return f == VK_FORMAT_ASTC_4x4_UNORM_BLOCK; }
void vkCmdPipelineBarrier2(VkCommandBuffer, const VkDependencyInfo* di) {
  REQUIRE(di->imageMemoryBarrierCount == 1);
  barriers.push_back(di->pImageMemoryBarriers[0]), order += 'b';
}
void vkCmdClearDepthStencilImage(VkCommandBuffer, VkImage, VkImageLayout l, const VkClearDepthStencilValue*, uint32_t, const VkImageSubresourceRange*) {
  clears.push_back({true, l}), order += 'c';
}
void vkCmdClearColorImage(VkCommandBuffer, VkImage, VkImageLayout l, const VkClearColorValue*, uint32_t, const VkImageSubresourceRange*) {
  clears.push_back({false, l}), order += 'c';
}
struct FakeTex { VkImage image; VkFormat format; VkImageAspectFlags aspect; VkImageLayout layout; };
VkImageLayout run(VkFormat format, bool depth, VkImageAspectFlags aspect) {
  barriers.clear(), clears.clear(), order.clear();
  FakeTex x{reinterpret_cast<VkImage>(0x101), format, aspect, GEN};
#include "cut/depth_create_init.inc"
  return x.layout;
}
}  // namespace create_init

TEST_CASE("create: depth images go UNDEFINED -> TRANSFER_DST, cleared, -> ATTACHMENT; colour stays GENERAL") {
  using namespace create_init;
  for (auto [f, a] : {std::pair{VK_FORMAT_D32_SFLOAT, DEPTH}, std::pair{VK_FORMAT_D24_UNORM_S8_UINT, DS}}) {
    CHECK(run(f, true, a) == ATT);
    REQUIRE(barriers.size() == 2);
    REQUIRE(clears.size() == 1);
    CHECK((barriers[0].oldLayout == UNDEF && barriers[0].newLayout == DST));
    CHECK((clears[0].first && clears[0].second == DST));
    CHECK((barriers[1].oldLayout == DST && barriers[1].newLayout == ATT));
  }
  CHECK(run(VK_FORMAT_R8G8B8A8_UNORM, false, VK_IMAGE_ASPECT_COLOR_BIT) == GEN);
  CHECK((barriers.size() == 2 && barriers[0].newLayout == GEN && barriers[1].newLayout == GEN));
  CHECK((clears.size() == 1 && !clears[0].first && clears[0].second == GEN));
  run(VK_FORMAT_BC3_UNORM_BLOCK, false, VK_IMAGE_ASPECT_COLOR_BIT);
  CHECK((barriers.size() == 1 && barriers[0].newLayout == GEN && clears.empty()));
}

// (test_texture_init_barrier, #228: the clear finishes before what follows writes the image; BC/ASTC are not cleared)
TEST_CASE("create: the whole image, then the clear, then a transfer-write dependency before anything else") {
  using namespace create_init;
  for (auto [f, depth] : std::initializer_list<std::pair<VkFormat, bool>>{{VK_FORMAT_R8_UNORM, false}, {VK_FORMAT_R8G8B8A8_UNORM, false}, {VK_FORMAT_D32_SFLOAT, true},
                          {VK_FORMAT_BC3_UNORM_BLOCK, false}, {VK_FORMAT_ASTC_4x4_UNORM_BLOCK, false}}) {
    CAPTURE(f);
    run(f, depth, depth ? DEPTH : VK_IMAGE_ASPECT_COLOR_BIT);
    const bool compressed = f == VK_FORMAT_BC3_UNORM_BLOCK || f == VK_FORMAT_ASTC_4x4_UNORM_BLOCK;
    CHECK(order == (compressed ? "b" : "bcb"));
    for (const auto& b : barriers) {
      CHECK(b.image == reinterpret_cast<VkImage>(0x101));
      CHECK((b.subresourceRange.baseMipLevel == 0 && b.subresourceRange.levelCount == VK_REMAINING_MIP_LEVELS));
      CHECK((b.subresourceRange.baseArrayLayer == 0 && b.subresourceRange.layerCount == VK_REMAINING_ARRAY_LAYERS));
      CHECK((b.srcQueueFamilyIndex == VK_QUEUE_FAMILY_IGNORED && b.dstQueueFamilyIndex == VK_QUEUE_FAMILY_IGNORED));
    }
    if (compressed) continue;
    const auto& b = barriers[1];
    CHECK((b.srcStageMask & VK_PIPELINE_STAGE_2_ALL_TRANSFER_BIT));
    CHECK((b.srcAccessMask & VK_ACCESS_2_TRANSFER_WRITE_BIT));
    CHECK((b.dstStageMask & VK_PIPELINE_STAGE_2_ALL_COMMANDS_BIT));
    const VkAccessFlags2 rw = VK_ACCESS_2_MEMORY_READ_BIT | VK_ACCESS_2_MEMORY_WRITE_BIT;
    CHECK((b.dstAccessMask & rw) == rw);
  }
}

namespace transition {
struct Texture {
  VkImage image = VK_NULL_HANDLE;
  VkImageAspectFlags aspect = VK_IMAGE_ASPECT_COLOR_BIT;
  VkImageLayout layout = GEN;
  uint64_t layout_cmd_rec = 0;
  VkImageLayout layout_before_cmd = GEN;
};
VkCommandBuffer up_cmd = reinterpret_cast<VkCommandBuffer>(0x99);
uint64_t up_rec_id = 1;
std::vector<VkImageMemoryBarrier2> barriers;
void vkCmdPipelineBarrier2(VkCommandBuffer, const VkDependencyInfo* di) {
  for (uint32_t i = 0; i < di->imageMemoryBarrierCount; i++) barriers.push_back(di->pImageMemoryBarriers[i]);
}
void texture_transition_layout(VkCommandBuffer cmd, Texture* tex, VkImageLayout target, bool discard = false);
#include "cut/depth_transition.inc"
static bool one(VkImageLayout from, VkImageLayout to, size_t i = 0) {
  return barriers.size() > i && barriers[i].oldLayout == from && barriers[i].newLayout == to;
}
}  // namespace transition

TEST_CASE("texture_transition_layout and UploadLayoutGuard") {
  using namespace transition;
  const VkCommandBuffer cmd = reinterpret_cast<VkCommandBuffer>(0x10);
  Texture color{reinterpret_cast<VkImage>(0x20), VK_IMAGE_ASPECT_COLOR_BIT, GEN};
  Texture depth{reinterpret_cast<VkImage>(0x30), DS, ATT};
  texture_transition_layout(cmd, &color, SRC);
  CHECK((barriers.empty() && color.layout == GEN));   // (colour: no-op)
  texture_transition_layout(cmd, &depth, ATT);
  CHECK(barriers.empty());   // (same layout)
  texture_transition_layout(cmd, &depth, RO);
  REQUIRE(barriers.size() == 1);
  const auto& b = barriers[0];
  CHECK(one(ATT, RO));
  CHECK((b.srcAccessMask & VK_ACCESS_2_DEPTH_STENCIL_ATTACHMENT_WRITE_BIT) != 0);
  const VkPipelineStageFlags2 gc = VK_PIPELINE_STAGE_2_ALL_GRAPHICS_BIT | VK_PIPELINE_STAGE_2_COMPUTE_SHADER_BIT;
  const VkAccessFlags2 rd = VK_ACCESS_2_DEPTH_STENCIL_ATTACHMENT_READ_BIT | VK_ACCESS_2_SHADER_SAMPLED_READ_BIT;
  CHECK((b.dstStageMask & gc) == gc);
  CHECK((b.dstAccessMask & rd) == rd);
  CHECK(b.subresourceRange.aspectMask == DS);
  CHECK(depth.layout == RO);
  barriers.clear();
  texture_transition_layout(cmd, &depth, ATT, true);   // (discard: from UNDEFINED, still waiting on prior stages)
  REQUIRE(one(UNDEF, ATT));
  CHECK((barriers[0].srcStageMask != VK_PIPELINE_STAGE_2_NONE && barriers[0].srcAccessMask == 0));
  CHECK(barriers[0].dstStageMask == (VK_PIPELINE_STAGE_2_EARLY_FRAGMENT_TESTS_BIT | VK_PIPELINE_STAGE_2_LATE_FRAGMENT_TESTS_BIT));
  barriers.clear();
  for (VkImageLayout l : {SRC, DST, GEN, ATT}) texture_transition_layout(cmd, &depth, l);
  REQUIRE(barriers.size() == 4);
  CHECK((barriers[0].newLayout == SRC && barriers[0].dstAccessMask == VK_ACCESS_2_TRANSFER_READ_BIT));
  CHECK((barriers[1].newLayout == DST && barriers[1].srcAccessMask == 0 && barriers[1].dstAccessMask == VK_ACCESS_2_TRANSFER_WRITE_BIT));
  CHECK((barriers[2].newLayout == GEN && (barriers[2].srcAccessMask & VK_ACCESS_2_TRANSFER_WRITE_BIT) != 0));
  CHECK(one(GEN, ATT, 3));
  // r.upload against r.cmd: the upload restores what the recording had before its first transition
  up_rec_id = 7, depth.layout = ATT, depth.layout_cmd_rec = 0;
  barriers.clear();
  texture_transition_layout(cmd, &depth, RO);
  CHECK((depth.layout_cmd_rec == 7 && depth.layout_before_cmd == ATT));
  barriers.clear();
  {
    UploadLayoutGuard lg;
    lg.begin(up_cmd, &depth, DST, false);
    lg.begin(up_cmd, &depth, DST, false);   // (several arenas: one barrier)
    CHECK((barriers.size() == 1 && one(ATT, DST)));
  }
  CHECK((barriers.size() == 2 && one(DST, ATT, 1) && depth.layout == RO));
  barriers.clear();
  { UploadLayoutGuard lg(up_cmd, &depth, DST, true); CHECK((barriers.size() == 1 && one(UNDEF, DST))); }
  CHECK((barriers.size() == 2 && one(DST, ATT, 1) && depth.layout == RO));
  up_rec_id = 8;   // (untouched in this recording: no restore)
  barriers.clear();
  { UploadLayoutGuard lg(up_cmd, &depth, DST, true); }
  CHECK((barriers.size() == 1 && one(UNDEF, DST) && depth.layout == DST));
  up_rec_id = 9, depth.layout = RO, depth.layout_cmd_rec = 0;   // (a same-layout r.cmd use still stamps the recording)
  barriers.clear();
  texture_transition_layout(cmd, &depth, RO);
  CHECK((barriers.empty() && depth.layout_cmd_rec == 9 && depth.layout_before_cmd == RO));
  { UploadLayoutGuard lg(up_cmd, &depth, DST, false); CHECK((barriers.size() == 1 && one(RO, DST))); }
  CHECK((barriers.size() == 2 && one(DST, RO, 1) && depth.layout == RO));
  depth.layout = ATT;   // (a same-layout discard still discards)
  barriers.clear();
  texture_transition_layout(cmd, &depth, ATT, true);
  CHECK((barriers.size() == 1 && one(UNDEF, ATT) && barriers[0].srcAccessMask == 0));
}

namespace pass {
struct Texture {
  VkImage image = VK_NULL_HANDLE;
  VkFormat format = VK_FORMAT_UNDEFINED;
  VkImageAspectFlags aspect = VK_IMAGE_ASPECT_COLOR_BIT;
  VkImageLayout layout = GEN;
  uint32_t width = 1280, height = 720, levels = 1, layers = 1;
};
struct Targets {
  Texture* color[8]{};
  VkImageView color_view[8]{};
  VkImage block_image[8]{};
  VkFormat color_format[8]{};
  uint32_t color_level[8]{}, color_layer[8]{}, depth_level = 0, depth_layer = 0;
  Texture* depth = nullptr;
  VkImageView depth_view = VK_NULL_HANDLE;
  VkFormat depth_format = VK_FORMAT_UNDEFINED;
  VkImageLayout depth_layout = ATT;
  int n = 0;
  bool has_block_images = false;
  uint32_t width = 1280, height = 720;
  VkSampleCountFlagBits samples = VK_SAMPLE_COUNT_1_BIT;
  uint64_t rt_serial = ~0ull;
};
#include "cut/depth_pending_struct.inc"
;
struct Pass {
  bool open = false;
  VkImageView color[8]{};
  VkImage block_image[8]{};
  bool has_block_images = false;
  Texture* tex[8]{};
  uint32_t level[8]{}, layer[8]{};
  Texture* depth_tex = nullptr;
  uint32_t depth_level = 0, depth_layer = 0;
  VkImageView depth = VK_NULL_HANDLE;
  VkImageLayout depth_layout = UNDEF;
  int n = 0;
  uint32_t width = 0, height = 0, wm_or = 0, wm_n = 0;
  int draws = 0, clears = 0;
  uint64_t first_prog = 0;
  VkFormat format0 = VK_FORMAT_UNDEFINED;
  std::vector<const Texture*> sampled;
  uint16_t sampled_targets = 0, written = 0;
  uint64_t rt_serial = ~0ull;
  PendingClears pending;
};
bool cmd_fast_on() { return true; }
bool g_clear_load_op = false;
bool clear_load_op_on() { return g_clear_load_op; }
struct NvnState { VkRect2D scissor{{0, 0}, {1280, 720}}; };
Pass g_pass;
Targets g_targets;
Pass& pass() { return g_pass; }
Targets targets(NvnState&) { return g_targets; }
VkRect2D clear_rect(const NvnState& s, uint32_t, uint32_t) { return s.scissor; }
bool work_since_barrier = false;
int64_t st_passes = 0, st_clears = 0, st_load_op_clears = 0;
struct Trans { Texture* tex; VkImageLayout from, to; bool discard; };
struct Begin {
  VkImageLayout color0, depth_layout;
  VkAttachmentLoadOp depth_load, stencil_load;
  VkAttachmentStoreOp depth_store;
  float clear_depth;
};
std::vector<Trans> transitions;
std::vector<Begin> begins;
int clear_atts = 0, ends = 0;
void end_pass(VkCommandBuffer) { if (g_pass.open) g_pass.open = false, ends++; }
void clear_after_draws(VkCommandBuffer cmd) { if (g_pass.open && g_pass.draws > 0) end_pass(cmd); }
void full_barrier(VkCommandBuffer, const char* = "") {}
void pass_start_barrier(VkCommandBuffer) {}
void copy_block_attachment(VkCommandBuffer, const Texture&, VkImage, uint32_t, uint32_t, bool) {}
void texture_written(Texture*, const char*) {}
void texture_rendered(Texture*) {}
void gprof_begin(VkCommandBuffer) {}
void logf(const char*, ...) {}
bool depth_aspect(VkFormat f) { return f == VK_FORMAT_D32_SFLOAT || f == VK_FORMAT_D24_UNORM_S8_UINT; }
bool has_stencil(VkFormat f) { return f == VK_FORMAT_D24_UNORM_S8_UINT || f == VK_FORMAT_S8_UINT; }
void texture_transition_layout(VkCommandBuffer, Texture* tex, VkImageLayout target, bool discard = false) {
  if (!is_depth_texture(tex) || !tex->image || (tex->layout == target && !discard)) return;
  transitions.push_back({tex, tex->layout, target, discard});
  tex->layout = target;
}
void vkCmdBeginRendering(VkCommandBuffer, const VkRenderingInfo* ri) {
  Begin r{};
  r.color0 = ri->colorAttachmentCount ? ri->pColorAttachments[0].imageLayout : UNDEF;
  if (const auto* d = ri->pDepthAttachment)
    r.depth_layout = d->imageLayout, r.depth_load = d->loadOp, r.depth_store = d->storeOp, r.clear_depth = d->clearValue.depthStencil.depth;
  if (ri->pStencilAttachment) r.stencil_load = ri->pStencilAttachment->loadOp;
  begins.push_back(r);
}
void vkCmdClearAttachments(VkCommandBuffer, uint32_t n, const VkClearAttachment*, uint32_t, const VkClearRect*) { clear_atts += n; }
#include "cut/depth_pass.inc"
void reset() { transitions.clear(), begins.clear(), clear_atts = ends = 0; }
}  // namespace pass

TEST_CASE("begin_pass and clear_depth_stencil: optimal depth layouts, Rule 5, the fast Z-clear") {
  using namespace pass;
  const VkCommandBuffer cmd = reinterpret_cast<VkCommandBuffer>(0x1);
  auto tex = [](uintptr_t image, VkFormat f, VkImageAspectFlags a, VkImageLayout l, uint32_t layers) {
    return Texture{reinterpret_cast<VkImage>(image), f, a, l, 1280, 720, 1, layers};
  };
  Texture col = tex(0x10, VK_FORMAT_R8G8B8A8_UNORM, VK_IMAGE_ASPECT_COLOR_BIT, GEN, 1), d32 = tex(0x20, VK_FORMAT_D32_SFLOAT, DEPTH, RO, 1),
          d24s8 = tex(0x30, VK_FORMAT_D24_UNORM_S8_UINT, DS, RO, 1), darr = tex(0x40, VK_FORMAT_D32_SFLOAT, DEPTH, RO, 4);
  auto use_depth = [](Texture& d, uintptr_t view) { g_targets.depth = &d, g_targets.depth_view = reinterpret_cast<VkImageView>(view), g_targets.depth_format = d.format; };
  g_targets.n = 1, g_targets.color[0] = &col, g_targets.color_view[0] = reinterpret_cast<VkImageView>(0x100), g_targets.color_format[0] = col.format;
  use_depth(d32, 0x200);
  begin_pass(cmd, g_targets);
  REQUIRE(begins.size() == 1);
  CHECK(begins[0].color0 == GEN);
  CHECK(begins[0].depth_layout == ATT);
  CHECK((begins[0].depth_load == VK_ATTACHMENT_LOAD_OP_LOAD && begins[0].depth_store == VK_ATTACHMENT_STORE_OP_STORE));
  CHECK(d32.layout == ATT);
  reset();   // (read-only depth, sampled: Rule 5)
  g_targets.depth_layout = RO;
  begin_pass(cmd, g_targets);
  REQUIRE((ends == 1 && begins.size() == 1));
  CHECK(begins[0].depth_layout == RO);
  CHECK(begins[0].depth_store == VK_ATTACHMENT_STORE_OP_NONE);
  CHECK(d32.layout == RO);
  reset();   // (a full-rect clear in an open read-only pass: reopened in ATTACHMENT with LOAD_OP_CLEAR, discarding)
  NvnState s{};
  clear_depth_stencil(cmd, s, 1.0f, true, 0, 0);
  REQUIRE((ends == 1 && begins.size() == 1));
  CHECK(clear_atts == 0);
  CHECK(begins[0].depth_layout == ATT);
  CHECK(begins[0].depth_load == VK_ATTACHMENT_LOAD_OP_CLEAR);
  CHECK(begins[0].clear_depth == 1.0f);
  CHECK((transitions.size() == 1 && transitions[0].discard));
  reset();   // (already open and writable: vkCmdClearAttachments)
  clear_depth_stencil(cmd, s, 0.5f, true, 0, 0);
  CHECK((begins.empty() && clear_atts == 1));
  end_pass(cmd), reset();   // (a partial rect: LOAD_OP_LOAD and vkCmdClearAttachments)
  s.scissor = {{10, 10}, {200, 100}};
  clear_depth_stencil(cmd, s, 1.0f, true, 0, 0);
  CHECK((begins.size() == 1 && begins[0].depth_load == VK_ATTACHMENT_LOAD_OP_LOAD && clear_atts == 1));
  end_pass(cmd), reset();   // (depth only on D24S8: the stencil kept, no discard)
  s.scissor = {{0, 0}, {1280, 720}};
  use_depth(d24s8, 0x300);
  clear_depth_stencil(cmd, s, 1.0f, true, 0, 0);
  REQUIRE((begins.size() == 1 && clear_atts == 0));
  CHECK((begins[0].depth_load == VK_ATTACHMENT_LOAD_OP_CLEAR && begins[0].stencil_load == VK_ATTACHMENT_LOAD_OP_LOAD));
  CHECK((transitions.size() == 1 && !transitions[0].discard));
  end_pass(cmd), reset();   // (a layered depth array: the other layers kept)
  use_depth(darr, 0x400);
  clear_depth_stencil(cmd, s, 1.0f, true, 0, 0);
  CHECK((begins.size() == 1 && begins[0].depth_load == VK_ATTACHMENT_LOAD_OP_CLEAR && clear_atts == 0));
  CHECK((transitions.size() == 1 && !transitions[0].discard));
  CHECK(depth_attachment_layout(false, true, false) == ATT);
  CHECK(depth_attachment_layout(true, false, false) == RO);
  CHECK(depth_attachment_layout(false, false, true) == RO);
  CHECK(depth_attachment_layout(true, true, false) == GEN);   // (self-feedback)
  // (RX_VK_CLEAR_LOAD_OP=1: a deferred depth clear still gets the optimal layout and the discard rule when its pass begins)
  g_clear_load_op = true;
  end_pass(cmd);
  d32.layout = RO;
  use_depth(d32, 0x200);
  g_targets.depth_layout = RO;
  begin_pass(cmd, g_targets);
  reset();
  clear_depth_stencil(cmd, s, 1.0f, true, 0, 0);
  CHECK((ends == 1 && begins.empty() && g_pass.pending.active));   // (the READ_ONLY pass closed, LOAD_OP_CLEAR waiting)
  g_targets.depth_layout = ATT;
  begin_pass(cmd, g_targets);
  REQUIRE((begins.size() == 1 && clear_atts == 0 && !g_pass.pending.active));   // (begin_pass takes the waiting clear)
  CHECK(begins[0].depth_layout == ATT);
  CHECK(begins[0].depth_load == VK_ATTACHMENT_LOAD_OP_CLEAR);
  CHECK(begins[0].clear_depth == 1.0f);
  CHECK((transitions.size() == 1 && transitions[0].discard));   // (single mip, single layer, every aspect)
  end_pass(cmd);
  g_clear_load_op = false;
  // (a deferred clear flushed by the real end_pass, D24S8 depth-only too: gpu/vk/tests/draw/clear_load_op.cpp)
}

namespace xfer {
#ifdef LS_NVN_PARITY
extern "C" nvn_clear_area_fn hos_nvn_replay_clear_area;
extern "C" nvn_copy_action_fn hos_nvn_replay_copy_action;
extern "C" nvn_bc_copy_fn hos_nvn_replay_bc_copy;
nvn_bc_copy_fn* transfer_bc_copy() { return hos_nvn_replay_bc_copy; }
static nvn_copy_action_fn* choose_copy = hos_nvn_replay_copy_action;
nvn_copy_action_fn* transfer_copy_action() { return choose_copy; }
nvn_clear_area_fn* transfer_clear_area() { return hos_nvn_replay_clear_area; }
#else
nvn_copy_action_fn* transfer_copy_action() { return nullptr; }
nvn_bc_copy_fn* transfer_bc_copy() { return nullptr; }
nvn_clear_area_fn* transfer_clear_area() { return nullptr; }
#endif
struct Texture {
  VkImage image = VK_NULL_HANDLE;
  VkFormat format = VK_FORMAT_UNDEFINED;
  VkImageType type = VK_IMAGE_TYPE_2D;
  VkImageAspectFlags aspect = VK_IMAGE_ASPECT_COLOR_BIT;
  VkImageLayout layout = GEN;
  VkSampleCountFlagBits samples = VK_SAMPLE_COUNT_1_BIT;
  uint32_t width = 64, height = 64, depth = 1, levels = 2, layers = 2, skip = 0;
  uint64_t gpu = 0;
  int nvn_format = 0;
  uint32_t id = 1;
  bool astc = false, bc = false, bc_resized = false, gpu_written = false, uploaded = false, released = false, only_cleared = false,
       image_empty = false;
};
struct TextureAttachment { VkImageView view = VK_NULL_HANDLE; VkFormat format = VK_FORMAT_UNDEFINED; VkImage blocks = VK_NULL_HANDLE; };
struct Sub : nvn_copy_box {
  Sub() : nvn_copy_box{} { layers = d = 1; }
  Texture* tex = nullptr;
  VkImageAspectFlags aspect = 0;
  uint32_t bpb = 4;
  int bw = 1, bh = 1;
};
struct BufferRef { VkBuffer buffer = reinterpret_cast<VkBuffer>(0x99); uint64_t offset = 0; explicit operator bool() const { return buffer != VK_NULL_HANDLE; } };
struct NvnState { int64_t copy_stride = 0; };
struct HostStub {
  const uint8_t* gpu_ptr(uint64_t, uint64_t*) { return nullptr; }
  uint64_t gpu_guest(uint64_t) { return 0; }
} host_obj, *host = &host_obj;
struct { VkPhysicalDevice physical = VK_NULL_HANDLE; } dev;
struct GprofSpan { uint64_t bytes = 0; GprofSpan(VkCommandBuffer, const char*) {} };
bool env_on(const char* key) { return !std::strcmp(key, "RX_VK_LOG_COPY"); }
void logf(const char*, ...) {}
unsigned skips, barriers, writes, probes, blits, resolves, physical_queries, bc_skips, encodes;
VkFilter selected_filter;
void warn(int code, const char*) {
  if (code == 13) ++skips;
  if (code == 10) ++bc_skips;
}
void log_big_copy(const char*, const Texture*, uint32_t, uint32_t, int, int, uint32_t, uint32_t, uint64_t) {}
void end_pass(VkCommandBuffer) {}
void full_barrier(VkCommandBuffer, const char* = "") { ++barriers; }
void texture_written(Texture*, const char* = "?") { ++writes; }
void memory_stamp_gpu(uint64_t, uint64_t) {}
void texture_gpu_wrote(uint64_t, uint64_t) {}
void copy_block_attachment(VkCommandBuffer, const Texture&, VkImage, uint32_t, uint32_t, bool) {}
std::vector<Texture*> prepared;
Texture* refused;
bool texture_for_copy(Texture* t) {
  prepared.push_back(t);
  if (t == refused) return false;
  t->image_empty = false;
  if (t->format == VK_FORMAT_BC5_UNORM_BLOCK || t->format == VK_FORMAT_BC1_RGBA_UNORM_BLOCK)
    t->format = VK_FORMAT_BC3_UNORM_BLOCK;
  return true;
}
bool texture_copy_into_bc(VkCommandBuffer, Texture*, uint32_t, uint32_t, int, int, Texture*, uint32_t, uint32_t, int, int, uint32_t, uint32_t, uint32_t) {
  ++encodes;
  return true;
}
bool texture_read_texels(const nvn_tex*, unsigned, unsigned, const NVNcopyRegion*, uint8_t*, uint64_t, uint64_t, bool, uint64_t) { return false; }
struct VkFmtInfo { bool astc = false; };
VkFmtInfo vk_format(int) { return {}; }
unsigned default_formats, layer_formats;
int view_nvn_format(const nvn_tex*, const nvn_view* v) {
  if (!v) ++default_formats;
  else if (v->set_layers && v->min_layer == 1) ++layer_formats;
  return 0;
}
unsigned view_level(const nvn_view* v) { return v && v->set_levels ? v->base_level : 0; }
unsigned view_layer(const nvn_view* v) { return v && v->set_layers ? v->min_layer : 0; }
VkImageSubresourceLayers layers(const Sub& s) { return {s.aspect, s.level, s.layer, s.layers}; }
VkOffset3D offset(const Sub& s) { return {s.x, s.y, s.z}; }
VkExtent3D extent(const Sub& s) { return {s.w, s.h, s.d}; }
constexpr VkFormatFeatureFlags supported = VK_FORMAT_FEATURE_BLIT_SRC_BIT | VK_FORMAT_FEATURE_BLIT_DST_BIT |
                                            VK_FORMAT_FEATURE_SAMPLED_IMAGE_FILTER_LINEAR_BIT;
VkFormatFeatureFlags allowed = supported;
bool cache_features;
VkFormat last_queried;
void vkGetPhysicalDeviceFormatProperties(VkPhysicalDevice, VkFormat f, VkFormatProperties* fp) {
  ++physical_queries;
  last_queried = f;
  fp->optimalTilingFeatures = allowed;
}
#include "cut/depth_tiling.inc"
VkFormatFeatureFlags tiling_features(VkFormat f) {
  ++probes;
  return cache_features ? cached_tiling_features(f) : allowed;
}
bool buffer_side(const NvnState&, const Sub&, uint64_t, uint64_t& size, VkBufferImageCopy&, BufferRef& span, bool) {
  size = 64 * 64 * 4, span = BufferRef{};
  return true;
}
Texture* lookup_tex(const nvn_tex* t) { return reinterpret_cast<Texture*>(static_cast<uintptr_t>(t->gpu)); }
Texture* texture_get(const nvn_tex* t, bool) { return lookup_tex(t); }
bool resolve(const nvn_tex* t, const nvn_view* v, bool has_v, const NVNcopyRegion& r, Sub& s, bool = false) {
  s.tex = lookup_tex(t);
  s.aspect = s.tex->aspect == DS ? (VkImageAspectFlags)DEPTH : s.tex->aspect;
  s.level = has_v && v->set_levels ? v->base_level : 0;
  s.layer = has_v && v->set_layers ? v->min_layer : 0;
  s.layers = 1, s.x = r.xoffset, s.y = r.yoffset, s.z = 0, s.w = (uint32_t)r.width, s.h = (uint32_t)r.height, s.d = 1;
  return true;
}
TextureAttachment texture_attachment(Texture* t, const nvn_tex*, const nvn_view*) { return {reinterpret_cast<VkImageView>(0x500), t->format, VK_NULL_HANDLE}; }
VkImageLayout b2t = UNDEF, t2b = UNDEF, copy_src = UNDEF, copy_dst = UNDEF, blit_src = UNDEF, blit_dst = UNDEF, clear_ds = UNDEF,
              clear_col = UNDEF, rend_ds = UNDEF;
void texture_transition_layout(VkCommandBuffer, Texture* tex, VkImageLayout target, bool = false) {
  if (is_depth_texture(tex) && tex->image) tex->layout = target;
}
void vkCmdCopyBufferToImage(VkCommandBuffer, VkBuffer, VkImage, VkImageLayout l, uint32_t, const VkBufferImageCopy*) { b2t = l; }
void vkCmdCopyImageToBuffer(VkCommandBuffer, VkImage, VkImageLayout l, VkBuffer, uint32_t, const VkBufferImageCopy*) { t2b = l; }
void vkCmdCopyImage(VkCommandBuffer, VkImage, VkImageLayout sl, VkImage, VkImageLayout dl, uint32_t, const VkImageCopy*) { copy_src = sl, copy_dst = dl; }
void vkCmdBlitImage(VkCommandBuffer, VkImage, VkImageLayout sl, VkImage, VkImageLayout dl, uint32_t, const VkImageBlit*, VkFilter f) {
  ++blits, selected_filter = f, blit_src = sl, blit_dst = dl;
}
void vkCmdResolveImage(VkCommandBuffer, VkImage, VkImageLayout sl, VkImage, VkImageLayout dl, uint32_t, const VkImageResolve*) {
  ++resolves, copy_src = sl, copy_dst = dl;
}
void vkCmdClearDepthStencilImage(VkCommandBuffer, VkImage, VkImageLayout l, const VkClearDepthStencilValue*, uint32_t, const VkImageSubresourceRange*) { clear_ds = l; }
void vkCmdClearColorImage(VkCommandBuffer, VkImage, VkImageLayout l, const VkClearColorValue*, uint32_t, const VkImageSubresourceRange*) { clear_col = l; }
void vkCmdBeginRendering(VkCommandBuffer, const VkRenderingInfo* ri) { if (ri->pDepthAttachment) rend_ds = ri->pDepthAttachment->imageLayout; }
void vkCmdClearAttachments(VkCommandBuffer, uint32_t, const VkClearAttachment*, uint32_t, const VkClearRect*) {}
void vkCmdEndRendering(VkCommandBuffer) {}
#include "cut/depth_xfer.inc"
}  // namespace xfer

TEST_CASE("BC transfers prepare the destination first and query the resulting source format") {
  using namespace xfer;
  Texture src, dst;
  nvn_tex from{}, to{};
  from.gpu = reinterpret_cast<uintptr_t>(&src), to.gpu = reinterpret_cast<uintptr_t>(&dst);
  NvnState state;
  const NVNcopyRegion region{0, 0, 0, 64, 64, 1};
  nvn_p_copy_tt p{&from, &to, {}, {}, 0, 0, region, region, 0};
  auto copy = [&] {
    prepared.clear();
    bc_skips = barriers = writes = blits = encodes = 0;
    copy_t2t(VK_NULL_HANDLE, state, p);
  };
  src.bc = true;
  src.format = VK_FORMAT_BC1_RGBA_UNORM_BLOCK;
  dst.format = VK_FORMAT_R8G8B8A8_UNORM;
  dev.physical = reinterpret_cast<VkPhysicalDevice>(1);
  cache_features = true;
  physical_queries = 0;
  for (int i = 0; i < 4; ++i) {
    copy();
    CHECK(prepared.empty());
    CHECK((blits == 1 && selected_filter == VK_FILTER_NEAREST && writes == 1 && barriers == 2));
  }
  CHECK(physical_queries == 1);
  dev.physical = reinterpret_cast<VkPhysicalDevice>(2);
  allowed = 0;
  copy();
  CHECK((physical_queries == 2 && bc_skips == 1 && !writes && !blits));
  dev.physical = reinterpret_cast<VkPhysicalDevice>(1);
  allowed = supported;
  copy();
  CHECK((physical_queries == 2 && blits == 1 && prepared.empty()));
  src.format = VK_FORMAT_BC5_UNORM_BLOCK;
  copy();
  CHECK((prepared == std::vector<Texture*>{&src}));
  CHECK((physical_queries == 3 && last_queried == VK_FORMAT_BC3_UNORM_BLOCK && writes == 1));
  src.format = VK_FORMAT_BC1_RGBA_UNORM_BLOCK;
  src.image_empty = true;
  copy();
  CHECK((prepared == std::vector<Texture*>{&src}));
  CHECK((src.format == VK_FORMAT_BC3_UNORM_BLOCK && physical_queries == 3 && blits == 1));
  src.bc_resized = true;
  copy();
  CHECK((bc_skips == 1 && !blits && !writes && barriers == 2));
  src.bc_resized = false;
  dst.bc = true;
  dst.format = VK_FORMAT_BC1_RGBA_UNORM_BLOCK;
  refused = &dst;
  copy();
  CHECK((prepared == std::vector<Texture*>{&dst, &src}));
  CHECK((bc_skips == 1 && !writes && !barriers));
  refused = nullptr;
  copy();
  CHECK((prepared == std::vector<Texture*>{&dst, &src}));
  CHECK((!bc_skips && writes == 1 && barriers == 2 && !encodes && !blits));
  src.bc = false;
  src.format = VK_FORMAT_R8G8B8A8_UNORM;
  copy();
  CHECK((prepared == std::vector<Texture*>{&dst}));
  CHECK((encodes == 1 && writes == 1 && barriers == 2));
  p.dr.width = 32;
  copy();
  CHECK((bc_skips == 1 && !encodes && !blits && !writes && barriers == 2));
  cache_features = false;
}

TEST_CASE("texture copies validate blits before recording or marking a destination written") {
  using namespace xfer;
  Texture src, dst;
  nvn_tex from{}, to{};
  from.gpu = reinterpret_cast<uintptr_t>(&src), to.gpu = reinterpret_cast<uintptr_t>(&dst);
  NvnState state;
  nvn_p_copy_tt p{&from, &to, {}, {}, 0, 0, {0, 0, 0, 64, 64, 1}, {0, 0, 0, 32, 32, 1}, NVN_COPY_FLAGS_LINEAR_FILTER_BIT};
  auto copy = [&] {
    probes = skips = barriers = writes = blits = resolves = 0;
    copy_t2t(VK_NULL_HANDLE, state, p);
    CHECK(barriers == 2);
    CHECK(writes == (skips ? 0u : 1u));
  };
  src.format = dst.format = VK_FORMAT_R8G8B8A8_UNORM;
  allowed = supported;
  copy();
  CHECK((blits == 1 && selected_filter == VK_FILTER_LINEAR));
  CHECK(probes == (transfer_copy_action() ? 1u : 3u));
  dst.format = VK_FORMAT_B8G8R8A8_UNORM;
  copy();
  CHECK((blits == 1 && selected_filter == VK_FILTER_LINEAR));
  CHECK(probes == (transfer_copy_action() ? 2u : 3u));
  dst.format = src.format;
  allowed = supported & ~VK_FORMAT_FEATURE_SAMPLED_IMAGE_FILTER_LINEAR_BIT;
  copy();
  CHECK((blits == 1 && selected_filter == VK_FILTER_NEAREST));
  for (auto bit : {VK_FORMAT_FEATURE_BLIT_SRC_BIT, VK_FORMAT_FEATURE_BLIT_DST_BIT}) {
    allowed = supported & ~bit;
    copy();
    CHECK((skips == 1 && !blits));
  }
  allowed = supported;
  src.format = dst.format = VK_FORMAT_R8_UINT;
  copy();
  CHECK((blits == 1 && selected_filter == VK_FILTER_NEAREST));
  dst.format = VK_FORMAT_R8_SINT;
  copy();
  CHECK((skips == 1 && !blits));
  src.format = dst.format = VK_FORMAT_R8_UNORM;
  src.samples = VK_SAMPLE_COUNT_4_BIT;
  copy();
  CHECK((skips == 1 && !blits));
  p.dr = p.sr;
  copy();
  CHECK((resolves == 1 && !probes && !blits));
  src.samples = VK_SAMPLE_COUNT_1_BIT;
  copy();
  CHECK((!resolves && !probes && !blits));
}

#ifdef LS_NVN_PARITY
TEST_CASE("copy decisions agree across format classes, block widths, samples and scaling") {
  using namespace xfer;
  Texture src, dst;
  Sub s, d;
  s.tex = &src, d.tex = &dst;
  const VkFormat formats[]{VK_FORMAT_R8_UNORM, VK_FORMAT_R8G8B8A8_UNORM, VK_FORMAT_R32_SFLOAT, VK_FORMAT_R8_UINT,
                           VK_FORMAT_B8G8R8_UINT, VK_FORMAT_R8_SINT, VK_FORMAT_R64G64_SINT, VK_FORMAT_S8_UINT};
  for (auto a : formats) for (auto b : formats) {
    src.format = a, dst.format = b;
    for (unsigned bits = 0; bits < 256; ++bits) {
      src.samples = bits & 1 ? VK_SAMPLE_COUNT_4_BIT : VK_SAMPLE_COUNT_1_BIT;
      dst.samples = bits & 2 ? VK_SAMPLE_COUNT_4_BIT : VK_SAMPLE_COUNT_1_BIT;
      const bool same_size = bits & 4, color = bits & 8;
      d.bw = bits & 16 ? 4 : 1;
      d.down = bits & 32 ? 2 : 0;
      const uint32_t flags = bits & 64 ? NVN_COPY_FLAGS_LINEAR_FILTER_BIT : 0;
      allowed = bits & 128 ? supported : supported & ~VK_FORMAT_FEATURE_SAMPLED_IMAGE_FILTER_LINEAR_BIT;
      choose_copy = nullptr;
      const int reference = copy_action(s, d, same_size, color, flags);
      choose_copy = hos_nvn_replay_copy_action;
      probes = 0;
      REQUIRE(copy_action(s, d, same_size, color, flags) == reference);
      CHECK(probes <= (a == b ? 1u : 2u));
    }
  }
  allowed = supported;
}
#endif

TEST_CASE("vk_xfer: depth copies and clears in TRANSFER_SRC/DST, a same-image copy in GENERAL, colour in GENERAL") {
  using namespace xfer;
  const VkCommandBuffer cmd = reinterpret_cast<VkCommandBuffer>(0x1);
  NvnState st{};
  Texture d1{reinterpret_cast<VkImage>(0x11), VK_FORMAT_D32_SFLOAT, VK_IMAGE_TYPE_2D, DEPTH, ATT};
  Texture d2{reinterpret_cast<VkImage>(0x12), VK_FORMAT_D32_SFLOAT, VK_IMAGE_TYPE_2D, DEPTH, ATT};
  Texture c1{reinterpret_cast<VkImage>(0x13), VK_FORMAT_R8G8B8A8_UNORM, VK_IMAGE_TYPE_2D, VK_IMAGE_ASPECT_COLOR_BIT, GEN};
  nvn_tex nt_d1{}, nt_d2{}, nt_c1{};
  nt_d1.gpu = reinterpret_cast<uintptr_t>(&d1), nt_d2.gpu = reinterpret_cast<uintptr_t>(&d2), nt_c1.gpu = reinterpret_cast<uintptr_t>(&c1);
  const NVNcopyRegion full{0, 0, 0, 64, 64, 1}, half{0, 0, 0, 32, 32, 1};
  nvn_p_copy_bt bt{0x1000, &nt_d1, {}, 0, full, 0}, btc{0x1000, &nt_c1, {}, 0, full, 0};
  copy_b2t(cmd, st, bt, true);
  CHECK((b2t == DST && d1.layout == DST));
  copy_b2t(cmd, st, bt, false);
  CHECK((t2b == SRC && d1.layout == SRC));
  copy_b2t(cmd, st, btc, true);
  CHECK(b2t == GEN);
  nvn_p_copy_tt tt{&nt_d1, &nt_d2, {}, {}, 0, 0, full, full, 0}, ttb{&nt_d1, &nt_d2, {}, {}, 0, 0, full, half, 0};
  copy_t2t(cmd, st, tt);
  CHECK((copy_src == SRC && copy_dst == DST));
  copy_t2t(cmd, st, ttb);
  CHECK((blit_src == SRC && blit_dst == DST));
  nvn_view v1{};
  v1.set_layers = 1, v1.min_layer = 1;
  nvn_p_copy_tt tts{&nt_d1, &nt_d1, {}, v1, 0, 1, full, full, 0};
  default_formats = layer_formats = 0;
  copy_t2t(cmd, st, tts);
  CHECK((default_formats == 1 && layer_formats == 1));
  CHECK((copy_src == GEN && copy_dst == GEN && d1.layout == GEN));
  nvn_p_clear_tex cd{&nt_d1, {}, 0, 0, full, 0xf, {{1.0f, 0, 0, 0}}}, cdp{&nt_d1, {}, 0, 0, half, 0xf, {{1.0f, 0, 0, 0}}},
      cc{&nt_c1, {}, 0, 0, full, 0xf, {{0, 0, 0, 0}}};
  clear_tex(cmd, st, cd);
  CHECK((clear_ds == DST && d1.layout == DST));
  clear_tex(cmd, st, cdp);
  CHECK((rend_ds == ATT && d1.layout == ATT));
  clear_tex(cmd, st, cc);
  CHECK(clear_col == GEN);
}
