// clear_tex (vk_xfer.cpp) over recorded Vulkan commands: a partial clear of a view's level and layers touches only that
// mip and those layers (a texture's skipped levels taken off), a BC volume's clear goes through its block image slice by
// slice, and an image kept in ASTC blocks is not cleared.
#include "check.h"
#define VK_NO_PROTOTYPES
#include <vulkan/vulkan_core.h>
#include "std_all.h"
#include "gpu/render/rx_nvn.h"
struct Texture {
    VkImage image = (VkImage)1;
    VkImageType type = VK_IMAGE_TYPE_2D;
    VkFormat format = VK_FORMAT_R8G8B8A8_UNORM;
    VkImageAspectFlags aspect = VK_IMAGE_ASPECT_COLOR_BIT;
    VkImageLayout layout = VK_IMAGE_LAYOUT_GENERAL;
    uint64_t gpu = 0x1000;
    uint32_t width = 64, height = 32, depth = 1, layers = 4, levels = 4, skip = 0;
    int nvn_format = 1;
    int block_w = 1, block_h = 1, bpb = 4;
    bool bc = false, astc = false, sparse = false, gpu_written = false, released = false, only_cleared = false;
} tex;
inline bool is_depth_texture(const Texture* t) {
    return t && (t->aspect & (VK_IMAGE_ASPECT_DEPTH_BIT | VK_IMAGE_ASPECT_STENCIL_BIT)) != 0;
}
void texture_transition_layout(VkCommandBuffer, Texture* t, VkImageLayout target, bool = false) {
    if (is_depth_texture(t) && t->image) t->layout = target;
}
struct NvnState { int64_t copy_stride = 0; };
struct TextureAttachment { VkImageView view; VkFormat format; VkImage blocks; };
unsigned selected_mip, expected_mip, first_layer, clear_count, whole_count, touched[4][4], block_copies;
void warn(int, const char*) {}
template <typename... T> void logf(const char*, T...) {}
Texture* texture_get(const nvn_tex*, bool) { return &tex; }
unsigned view_formats;
int view_nvn_format(const nvn_tex*, const nvn_view*) { ++view_formats; return 1; }
unsigned level_reads, resident_calls;
std::array<uint32_t, 7> resident;
void texture_resident(Texture* t, uint32_t level, uint32_t layer, uint32_t count, uint32_t x, uint32_t y, uint32_t w, uint32_t h) {
    CHECK(t == &tex);
    ++resident_calls;
    resident = {level, layer, count, x, y, w, h};
}
void end_pass(VkCommandBuffer) {}
unsigned area_calcs, barriers;
void full_barrier(VkCommandBuffer) { ++barriers; }
struct GprofSpan { GprofSpan(VkCommandBuffer, const char*) {} };
void texture_written(Texture* t) { t->gpu_written = true; }
#include "cut/tex_view_levels.inc"
TextureAttachment texture_attachment(Texture* t, const nvn_tex*, const nvn_view* view) {
    selected_mip = image_level(t, view_level(view)), first_layer = view_layer(view);
    CHECK(view->nlevels == 1);
    CHECK(view->nlayers == 1);
    return {(VkImageView)1, t->format, t->format == VK_FORMAT_BC4_UNORM_BLOCK ? (VkImage)2 : VK_NULL_HANDLE};
}
void vkCmdCopyImage(VkCommandBuffer, VkImage src, VkImageLayout sl, VkImage dst, VkImageLayout dl, uint32_t count, const VkImageCopy* r) {
    const bool load = block_copies % 2 == 0;   // (into the block image, then back)
    const int32_t slice = 2 + block_copies / 2;
    CHECK(barriers == 3 * (block_copies / 2) + (load ? 2 : 4));
    CHECK((sl == VK_IMAGE_LAYOUT_GENERAL && dl == VK_IMAGE_LAYOUT_GENERAL && count == 1));
    CHECK((src == (VkImage)(uintptr_t)(load ? 1 : 2) && dst == (VkImage)(uintptr_t)(load ? 2 : 1)));
    CHECK((r->srcSubresource.mipLevel == (load ? 1u : 0u) && r->dstSubresource.mipLevel == (load ? 0u : 1u)));
    CHECK((r->srcSubresource.baseArrayLayer == 0 && r->dstSubresource.baseArrayLayer == 0));
    CHECK((r->srcSubresource.layerCount == 1 && r->dstSubresource.layerCount == 1));
    CHECK((r->srcOffset.z == slice && r->dstOffset.z == slice));
    CHECK((r->extent.width == (load ? 63u : 16u) && r->extent.height == (load ? 31u : 8u) && r->extent.depth == 1));
    ++block_copies;
}
void vkCmdBeginRendering(VkCommandBuffer, const VkRenderingInfo* info) {
    CHECK(selected_mip == expected_mip);
    if (tex.format == VK_FORMAT_BC4_UNORM_BLOCK) {
        CHECK(block_copies == 2 * clear_count + 1);
        CHECK(barriers == 3 * clear_count + 3);
        CHECK((info->renderArea.extent.width == 16 && info->renderArea.extent.height == 8));
    } else {
        CHECK(info->renderArea.extent.width == std::max(1u, tex.width >> selected_mip));
        CHECK(info->renderArea.extent.height == std::max(1u, tex.height >> selected_mip));
    }
}
void vkCmdClearAttachments(VkCommandBuffer, uint32_t, const VkClearAttachment*, uint32_t, const VkClearRect* clear) {
    if (tex.format == VK_FORMAT_BC4_UNORM_BLOCK) {
        CHECK((clear->rect.offset.x == 1 && clear->rect.offset.y == 1));
        CHECK((clear->rect.extent.width == 1 && clear->rect.extent.height == 1));
    }
    ++clear_count, ++touched[selected_mip][first_layer];
}
void vkCmdEndRendering(VkCommandBuffer) {}
void vkCmdClearColorImage(VkCommandBuffer, VkImage, VkImageLayout, const VkClearColorValue*, uint32_t, const VkImageSubresourceRange* r) {
    CHECK(r->baseMipLevel == expected_mip);
    ++whole_count;
}
void vkCmdClearDepthStencilImage(VkCommandBuffer, VkImage, VkImageLayout, const VkClearDepthStencilValue*, uint32_t,
                                 const VkImageSubresourceRange*) { CHECK(false); }
#include "cut/tex_copy_block_attachment.inc"
#include "cut/xfer_sub.inc"
;
#ifdef LS_NVN_PARITY
extern "C" nvn_copy_region_fn hos_nvn_replay_copy_region;
extern "C" nvn_clear_area_fn hos_nvn_replay_clear_area;
static nvn_copy_region_fn* transfer_region() { return hos_nvn_replay_copy_region; }
static nvn_clear_area_fn* transfer_clear_area() { return hos_nvn_replay_clear_area; }
#else
static nvn_copy_region_fn* transfer_region() { return nullptr; }
static nvn_clear_area_fn* transfer_clear_area() { return nullptr; }
#endif
#include "cut/xfer_clear.inc"

static void reset(Texture t, unsigned mip) {
    tex = t, expected_mip = mip, clear_count = whole_count = block_copies = 0;
    area_calcs = barriers = 0;
    std::memset(touched, 0, sizeof touched);
}

TEST_CASE("copies use the resolved storage blocks except for decoded ASTC texels") {
    reset(Texture{}, 0);
    nvn_tex in{};
    in.gpu = tex.gpu;
    nvn_view view{};
    for (auto block : {std::array{1, 1, 3}, std::array{4, 4, 8}, std::array{5, 4, 16}, std::array{12, 12, 16}}) {
        tex.block_w = block[0], tex.block_h = block[1], tex.bpb = block[2];
        for (auto decoded : {false, true}) {
            if (decoded && tex.bpb != 16) continue;
            tex.astc = decoded;
            for (int i = 0; i < 32; ++i) {
                Sub sub;
                REQUIRE(resolve(&in, &view, i & 1, {0, 0, 0, 13, 9, 1}, sub));
                CHECK(sub.bw == (decoded ? 1 : tex.block_w));
                CHECK(sub.bh == (decoded ? 1 : tex.block_h));
                CHECK(sub.bpb == (decoded ? 4u : (uint32_t)tex.bpb));
            }
        }
    }
}

TEST_CASE("transfer resolution clips sparse mips and distinguishes volume slices from array layers") {
    reset(Texture{}, 0);
    nvn_tex in{};
    in.gpu = 0x1000;
    tex.sparse = true;
    tex.skip = 2;
    nvn_view view{};
    view.set_levels = view.set_layers = true;
    view.base_level = 3;
    view.min_layer = 1;
    level_reads = resident_calls = view_formats = 0;
    Sub array;
    REQUIRE(resolve(&in, &view, true, {29, 13, 1, 200, 0, 7}, array));
    CHECK(level_reads == (transfer_region() ? 0 : 1));
    CHECK(resident_calls == 1);
    CHECK((resident == std::array<uint32_t, 7>{1, 2, 2, 29, 13, 3, 3}));
    CHECK((array.z == 0 && array.d == 1));
    view.base_level = 0;
    Sub scaled;
    REQUIRE(resolve(&in, &view, true, {8, 4, -1, 3, 12, 0}, scaled, true));
    CHECK(scaled.down == 2);
    CHECK((resident == std::array<uint32_t, 7>{0, 1, 1, 2, 1, 1, 3}));
    Sub invalid;
    CHECK_FALSE(resolve(&in, &view, true, {}, invalid));
    tex.bc = true;
    CHECK_FALSE(resolve(&in, &view, true, {}, invalid, true));
    tex.bc = false;
    view.base_level = 6;
    CHECK_FALSE(resolve(&in, &view, true, {}, invalid, true));
    view.base_level = 2;
    CHECK_FALSE(resolve(&in, &view, true, {-1, 0}, invalid));
    CHECK_FALSE(resolve(&in, &view, true, {64, 0}, invalid));
    CHECK_FALSE(resolve(&in, &view, true, {0, 0, INT32_MAX}, invalid));
    CHECK(resident_calls == 2);
    tex.type = VK_IMAGE_TYPE_3D;
    tex.depth = 9;
    view.base_level = 3;
    view.min_layer = UINT16_MAX;
    Sub volume;
    REQUIRE(resolve(&in, &view, true, {0, 0, 2, -1, -1, 8}, volume));
    CHECK((volume.z == 2 && volume.d == 2));
    CHECK((resident == std::array<uint32_t, 7>{1, 0, 1, 0, 0, 32, 16}));
    CHECK_FALSE(resolve(&in, &view, true, {0, 0, 4}, invalid));
    CHECK(resident_calls == 3);
    CHECK(view_formats == 0);   // only the optional copy log needs the view format here
}

#ifdef LS_NVN_PARITY
TEST_CASE("clear planning preserves view bits and covers both partial edge blocks") {
    nvn_view v{};
    std::memset(&v, 0xa4, sizeof v);
    for (auto raw : {false, true}) {
        for (auto volume : {false, true}) {
            for (auto has_view : {false, true}) {
                for (auto x : {0, 1, 3, 4, 59, 62}) {
                    for (auto w : {1u, 3u, 4u, 5u, 63u}) {
                        nvn_copy_box b{2, 65538, 4, x, x / 2, 3, std::min(w, 63u - x), 31u - x / 2, 2, 0};
                        const auto* view = has_view ? &v : nullptr;
                        nvn_clear_area ref{}, got{};
                        const int whole = clear_area_cpp(&b, view, 63, 31, 3, volume, raw, &ref);
                        REQUIRE(transfer_clear_area()(&b, view, 63, 31, 3, volume, raw, &got) == whole);
                        if (!whole) CHECK(!std::memcmp(&ref, &got, sizeof got));
                    }
                }
            }
        }
    }
}

TEST_CASE("Rust and C++ agree on retained levels, out-of-range layers and clipped axes") {
    const auto fields = [](const nvn_copy_box& b) {
        return std::tie(b.level, b.layer, b.layers, b.x, b.y, b.z, b.w, b.h, b.d, b.down);
    };
    for (auto type : {VK_IMAGE_TYPE_2D, VK_IMAGE_TYPE_3D}) {
        Texture t;
        t.type = type;
        t.width = 129, t.height = 63, t.depth = 13, t.layers = 5, t.levels = 4;
        for (auto skip : {0u, 2u, 5u}) {
            t.skip = skip;
            for (bool scale : {false, true}) {
                const nvn_copy_image img{t.width, t.height, t.depth, t.layers, t.levels, t.skip,
                                         type == VK_IMAGE_TYPE_3D, scale && type == VK_IMAGE_TYPE_2D};
                for (int level : {-1, 0, 1, 2, 4, 5, 6, 8, 255}) {
                    nvn_view view{};
                    view.set_levels = view.set_layers = true;
                    view.base_level = (uint8_t)level;
                    const auto* v = level < 0 ? nullptr : &view;
                    for (auto layer : {0, 3, 65535}) {
                        view.min_layer = (uint16_t)layer;
                        for (const auto& r : {NVNcopyRegion{}, NVNcopyRegion{1, 2, 1, 1, 2, 3},
                                              NVNcopyRegion{-1, 2, -3, 9, 0, -3}, NVNcopyRegion{127, 59, 2, 9, 6, 99},
                                              NVNcopyRegion{INT32_MIN, INT32_MAX, INT32_MAX, INT32_MAX, -1, 1}}) {
                            Sub ref;
                            ref.tex = &t;
                            nvn_copy_box got{};
                            const auto status = resolve_region_cpp(v, r, ref, scale);
                            REQUIRE(transfer_region()(&img, v, &r, &got) == status);
                            if (status == NVN_REGION_OK) CHECK(fields(got) == fields(ref));
                        }
                    }
                }
            }
        }
    }
}
#endif

TEST_CASE("a clear of a view's level and two layers") {
    struct Run { unsigned skip, logical, layer; bool whole; };
    for (const Run& r : {Run{1, 2, 1, false}, Run{2, 3, 1, false}, Run{1, 1, 0, false}, Run{0, 2, 1, false},
                         Run{0, 0, 0, false}, Run{1, 2, 1, true}}) {
        const unsigned skip = r.skip, logical = r.logical, layer = r.layer;
        const bool whole = r.whole;
        CAPTURE(skip);
        CAPTURE(logical);
        Texture t;
        t.skip = skip;
        reset(t, logical - skip);
        nvn_tex in{};
        in.gpu = 0x1000;
        nvn_p_clear_tex p{&in};
        p.has_view = 1, p.mask = 15;
        p.view.set_levels = p.view.set_layers = true;
        p.view.base_level = (uint8_t)logical, p.view.nlevels = 1, p.view.min_layer = (uint16_t)layer, p.view.nlayers = 2;
        p.r.xoffset = p.r.yoffset = whole ? 0 : 1;
        p.r.width = whole ? (int32_t)(tex.width >> expected_mip) : 2;
        p.r.height = whole ? (int32_t)(tex.height >> expected_mip) : 2;
        p.r.depth = 2;
        NvnState s;
        clear_tex(VK_NULL_HANDLE, s, p);
        CHECK(tex.gpu_written);
        CHECK(whole_count == (whole ? 1u : 0u));
        CHECK(clear_count == (whole ? 0u : 2u));
        if (!whole)
            for (unsigned mip = 0; mip < 4; ++mip)
                for (unsigned l = 0; l < 4; ++l) CHECK(touched[mip][l] == unsigned(mip == expected_mip && l >= layer && l < layer + 2));
    }
}

TEST_CASE("a BC volume through its block image; an ASTC-kept image not at all") {
    Texture bc;
    bc.type = VK_IMAGE_TYPE_3D, bc.format = VK_FORMAT_BC4_UNORM_BLOCK, bc.width = 126, bc.height = 62, bc.depth = 8, bc.layers = 1;
    bc.block_w = bc.block_h = 4, bc.bpb = 8;
    reset(bc, 1);
    nvn_tex in{};
    in.gpu = 0x1000;
    nvn_p_clear_tex c{&in};
    c.has_view = 1, c.mask = 15;
    c.view.set_levels = true, c.view.base_level = 1, c.view.nlevels = 1;
    c.r = {4, 4, 2, 3, 3, 2};
    NvnState s;
    clear_tex(VK_NULL_HANDLE, s, c);
    CHECK((tex.gpu_written && clear_count == 2 && whole_count == 0 && block_copies == 4));
    CHECK(area_calcs == 1);
    CHECK(barriers == 8);
    CHECK((touched[1][0] == 0 && touched[1][1] == 0 && touched[1][2] == 1 && touched[1][3] == 1));
    Texture astc;
    astc.format = VK_FORMAT_ASTC_4x4_UNORM_BLOCK;
    astc.block_w = astc.block_h = 4, astc.bpb = 16;
    reset(astc, 0);
    nvn_p_clear_tex a{&in};
    a.has_view = 1, a.mask = 15;
    a.view.set_levels = a.view.set_layers = true;
    a.view.nlevels = a.view.nlayers = 1;
    a.r.width = 64, a.r.height = 32;
    clear_tex(VK_NULL_HANDLE, s, a);
    CHECK((!tex.gpu_written && clear_count == 0 && whole_count == 0 && block_copies == 0));
    CHECK(area_calcs == 0);
    CHECK(barriers == 1);
}
