// Texture views that fail to be made (vk_texture.cpp make_view, cached_image_view and the view routes): a transient failure
// retried next frame and throttled within it, a permanent one cached, a failed cache commit rolled back, BC's single-layer
// fallback. One process per route and case.
#define VK_NO_PROTOTYPES
#include "self_run.h"
#include <vulkan/vulkan.h>
#include "gpu/render/rx_nvn.h"
#include "std_all.h"
#include <exception>
#include <new>
#include <utility>

namespace fixture {
void require(bool ok, const char* why) { if (!ok) { fprintf(stderr, "FAIL: %s\n", why); std::exit(1); } }
bool fail_commit = false;
struct ViewMap : std::unordered_map<uint64_t, VkImageView> {
    auto emplace(uint64_t key, VkImageView view) {
        if (fail_commit) { fail_commit = false; throw std::bad_alloc(); }
        return std::unordered_map<uint64_t, VkImageView>::emplace(key, view);
    }
};
struct PackImage;   // (a texture pack's image: none here, pack_view below)
struct Texture {
    VkImage image = reinterpret_cast<VkImage>(uintptr_t(1));
    VkImageUsageFlags usage = VK_IMAGE_USAGE_SAMPLED_BIT | VK_IMAGE_USAGE_STORAGE_BIT | VK_IMAGE_USAGE_COLOR_ATTACHMENT_BIT;
    VkFormat format = VK_FORMAT_R8G8B8A8_UNORM; VkImageType type = VK_IMAGE_TYPE_2D;
    VkFormat sampled_format = VK_FORMAT_UNDEFINED;
    int nvn_format = 0;
    VkImageAspectFlags aspect = VK_IMAGE_ASPECT_COLOR_BIT;
    uint32_t width=64, height=64, levels=4, skip=0, layers=2, depth=8, id=1;
    uint64_t gpu=0x1000, view_failed_frame=0; bool astc=false, bc=false, cube=false;
    ViewMap views;
    PackImage* pack = nullptr;
};
int astc_native() { return 0; }
int r5g5b5a1_sampled() { return 0; }
#ifdef LS_NVN_PARITY
extern "C" nvn_view_format_fn hos_nvn_replay_view_format;
extern "C" const nvn_view_defaults hos_nvn_replay_view_defaults;
const nvn_view_defaults* transfer_view_defaults() { return &hos_nvn_replay_view_defaults; }
nvn_view_format_fn* transfer_view_format() { return hos_nvn_replay_view_format; }
extern "C" nvn_swizzle_fn hos_nvn_replay_swizzle;
extern "C" nvn_view_range_fn hos_nvn_replay_view_range;
nvn_swizzle_fn* transfer_swizzle() { return hos_nvn_replay_swizzle; }
nvn_view_range_fn* transfer_view_range() { return hos_nvn_replay_view_range; }
#else
nvn_view_format_fn* transfer_view_format() { return nullptr; }
const nvn_view_defaults* transfer_view_defaults() { return nullptr; }
nvn_swizzle_fn* transfer_swizzle() { return nullptr; }
nvn_view_range_fn* transfer_view_range() { return nullptr; }
#endif
enum class ViewUse { Sample, Attachment, Storage };
struct { VkDevice device{}; bool view_2d_of_3d=true, maintenance5=false; struct { bool bc_array_no_cube = false; } policy; } dev;   // (policy: device_policy.h's, #2821's cube rule)
uint64_t frame_no=1;
uint64_t mix(uint64_t a, uint64_t b) { return (a ^ (b + 0x9e3779b97f4a7c15ull + (a << 6) + (a >> 2))); }
int view_nvn_format(const nvn_tex* t, const nvn_view*) { return t->d.format; }
struct Format { VkFormat format; };
Format vk_format(int) { return {VK_FORMAT_R8G8B8A8_UNORM}; }
VkFormat linear_twin(VkFormat f) { return f; }
VkFormatProperties format_props(VkFormat) { VkFormatProperties p{}; p.optimalTilingFeatures=VK_FORMAT_FEATURE_STORAGE_IMAGE_BIT; return p; }
bool is_bc(VkFormat f) { return f == VK_FORMAT_BC3_UNORM_BLOCK || f == VK_FORMAT_BC3_SRGB_BLOCK; }
bool is_bc5(const Texture&) { return false; }   // (RX_VK_ASTC_BC5: no BC5 texture here)
bool is_depth_format(VkFormat f) { return f == VK_FORMAT_D32_SFLOAT; }
bool is_astc(VkFormat f) { return f >= VK_FORMAT_ASTC_4x4_UNORM_BLOCK && f <= VK_FORMAT_ASTC_12x12_SRGB_BLOCK; }
void logf(const char*, ...) {}
VkImageView pack_view(Texture*, VkImageViewType, VkFormat, const unsigned*, uint32_t, uint32_t, uint32_t, uint32_t, VkFormat*) {
    return VK_NULL_HANDLE;   // (texture packs, vk_texture.cpp: never reached, no texture has one here)
}
// Diagnostic toggles are outside this allocation/cache fixture; do not inherit the runner's environment.
const char* getenv(const char*) { return nullptr; }
bool env_on(const char* name) { const char* v = getenv(name); return v && !env_value_off(v); }   // (the switches through the stand-in)
std::vector<VkResult> results;
std::vector<VkImageViewCreateInfo> creates;
std::set<VkImageView> live;
unsigned next_handle=10, destroyed=0;
VkResult vkCreateImageView(VkDevice, const VkImageViewCreateInfo* ci, const VkAllocationCallbacks*, VkImageView* out) {
    creates.push_back(*ci);
    VkResult result=VK_SUCCESS;
    if (!results.empty()) { result=results.front(); results.erase(results.begin()); }
    if (result != VK_SUCCESS) { *out=reinterpret_cast<VkImageView>(uintptr_t(0xdead)); return result; }
    *out=reinterpret_cast<VkImageView>(uintptr_t(next_handle++)); live.insert(*out); return VK_SUCCESS;
}
void vkDestroyImageView(VkDevice, VkImageView v, const VkAllocationCallbacks*) {
    require(live.erase(v) == 1, "destroy only a newly owned live view, exactly once"); destroyed++;
}
#include "cut/view_retry_texture.inc"
bool unswizzle_view(Texture& tex, uint32_t level, VkFormat vf) {
#include "cut/view_retry_unswizzle.inc"
        if (!view) return false;
    return true;
}

VkImageView route(Texture& tex, const std::string& name, uint32_t level=0) {
    if (name == "astc-all") return astc_target_view(&tex, level);
    if (name == "astc-layer") return astc_level_view(&tex, level, 1);
    if (name == "unswizzle") {
        if (!unswizzle_view(tex, level, VK_FORMAT_R8G8B8A8_UNORM)) return VK_NULL_HANDLE;
        return tex.views.at(mix(0x5B1Cu, mix(level, (uint64_t)VK_FORMAT_R8G8B8A8_UNORM)));
    }
    nvn_tex input{};
    input.d.format=NVN_FORMAT_RGBA8; input.d.swizzle_g=1; input.d.swizzle_b=2; input.d.swizzle_a=3;
    nvn_view v{}; v.set_levels=true; v.base_level=level; v.nlevels=1;
    const auto use=name=="sample" ? ViewUse::Sample : name=="storage" ? ViewUse::Storage : ViewUse::Attachment;
    return texture_view(&tex,&input,&v,VK_IMAGE_VIEW_TYPE_2D_ARRAY,use,nullptr,VK_FORMAT_UNDEFINED,nullptr);
}
void verify_cache(const Texture& t) {
    for (auto [key,v] : t.views) { (void)key; require(!v || live.count(v), "cache owns only live handles"); }
}
int run(const std::string& name,const std::string& test) {
    Texture t;
    if (name == "sample") {
        t.nvn_format = NVN_FORMAT_RGBA8;
        t.sampled_format = VK_FORMAT_R8G8B8A8_UNORM;
    }
    if (name == "factory") {
        VkResult result=VK_SUCCESS;
        t.format=VK_FORMAT_BC3_UNORM_BLOCK;
        uint32_t mips=1, layers=2;
        if (test=="fallback-success") results={VK_ERROR_FORMAT_NOT_SUPPORTED,VK_SUCCESS};
        else if (test=="fallback-oom") results={VK_ERROR_FORMAT_NOT_SUPPORTED,VK_ERROR_OUT_OF_DEVICE_MEMORY};
        else if (test=="fallback-mixed") results={VK_ERROR_OUT_OF_HOST_MEMORY,VK_ERROR_FORMAT_NOT_SUPPORTED};
        else if (test=="invalid-usage") t.usage=0;
        else if (test=="invalid-block-mips") mips=2;
        else if (test=="subresources") { t.format=VK_FORMAT_R8G8B8A8_UNORM; mips=2; layers=1; }
        else require(false,"known factory case");
        const VkComponentMapping cm{VK_COMPONENT_SWIZZLE_B,VK_COMPONENT_SWIZZLE_G,VK_COMPONENT_SWIZZLE_R,VK_COMPONENT_SWIZZLE_ONE};
        auto v=make_view(&t,VK_IMAGE_VIEW_TYPE_2D_ARRAY,VK_FORMAT_R8G8B8A8_UNORM,VK_IMAGE_ASPECT_COLOR_BIT,1,mips,0,layers,cm,VK_IMAGE_USAGE_STORAGE_BIT,&result);
        if (test=="fallback-success") {
            require(v && result==VK_SUCCESS && creates.size()==2,"BC single-layer fallback succeeds");
            require(creates.back().viewType==VK_IMAGE_VIEW_TYPE_2D && creates.back().subresourceRange.layerCount==1,"fallback view shape preserved");
        } else if (test=="fallback-oom") require(!v && result==VK_ERROR_OUT_OF_DEVICE_MEMORY,"fallback OOM remains transient");
        else if (test=="fallback-mixed") require(!v && result==VK_ERROR_OUT_OF_HOST_MEMORY,"earlier transient error survives failed compatibility fallback");
        else if (test=="subresources") {
            require(v && creates.size()==1 && creates.back().subresourceRange.baseMipLevel==1 && creates.back().subresourceRange.levelCount==2 && creates.back().components.r==VK_COMPONENT_SWIZZLE_B,"view description preserved");
        } else require(!v && result==VK_ERROR_FORMAT_NOT_SUPPORTED && creates.empty(),"invalid view rejects before Vulkan");
        return 0;
    }
    if (test=="healthy") {
        auto a=route(t,name); auto b=route(t,name); require(a && a==b && creates.size()==1,"healthy cached handle reused");
    } else if (test=="host-oom" || test=="device-oom") {
        results={test=="host-oom" ? VK_ERROR_OUT_OF_HOST_MEMORY : VK_ERROR_OUT_OF_DEVICE_MEMORY};
        require(!route(t,name) && t.views.empty(),"transient failure is not permanent cache entry");
        require(!route(t,name) && !route(t,name,1) && creates.size()==1,"uncached views throttled within failed frame");
        frame_no++;
        auto a=route(t,name); require(a && creates.size()==2 && route(t,name)==a,"retry succeeds next frame");
    } else if (test=="permanent") {
        results={VK_ERROR_FORMAT_NOT_SUPPORTED}; require(!route(t,name),"unsupported view fails"); frame_no++;
        require(!route(t,name) && creates.size()==1,"permanent negative cache remains bounded");
    } else if (test=="commit-failure") {
        fail_commit=true; require(!route(t,name) && t.views.empty() && live.empty() && destroyed==1,"uncommitted view rolled back");
        require(!route(t,name) && creates.size()==1,"failed commit throttled without allocation");frame_no++;
        require(route(t,name) && creates.size()==2,"commit failure retry succeeds");
    } else if (test=="negative-commit-failure") {
        results={VK_ERROR_FORMAT_NOT_SUPPORTED}; fail_commit=true;
        require(!route(t,name) && t.views.empty() && live.empty() && destroyed==0,"failed negative-cache commit owns no view");
        require(!route(t,name) && creates.size()==1,"negative-cache commit failure throttled"); frame_no++;
        require(route(t,name) && creates.size()==2,"negative-cache commit retry succeeds");
    } else if (test=="independent") {
        auto a=route(t,name); results={VK_ERROR_OUT_OF_DEVICE_MEMORY};
        require(a && !route(t,name,1) && route(t,name)==a && live.count(a),"existing cached handle survives another key failure");
        Texture other; require(route(other,name) && creates.size()==3,"other texture is not throttled");
    } else require(false,"known cache case");
    verify_cache(t); return 0;
}
} // namespace fixture
static int run_case(const char* c) {
    const std::string s = c;
    return fixture::run(s.substr(0, s.find(':')), s.substr(s.find(':') + 1));
}

TEST_CASE("a failed view is retried next frame, a permanent failure cached, a commit rolled back") {
    for (const char* route : {"astc-all", "astc-layer", "unswizzle", "sample", "storage", "attachment"})
        for (const char* c : {"healthy", "host-oom", "device-oom", "permanent", "commit-failure", "negative-commit-failure", "independent"}) {
            const std::string name = std::string(route) + ":" + c;
            CAPTURE(name);
            CHECK(run_self(name).status == 0);
        }
    for (const char* c : {"fallback-success", "fallback-oom", "fallback-mixed", "invalid-usage", "invalid-block-mips", "subresources"}) {
        CAPTURE(c);
        CHECK(run_self(std::string("factory:") + c).status == 0);
    }
}

TEST_CASE("a volume attachment selects a single slice, an unavailable sampled view never reaches Vulkan") {
    using namespace fixture;
    Texture t;
    t.type = VK_IMAGE_TYPE_3D, t.layers = 1, t.depth = 12, t.skip = 2;
    nvn_tex guest{};
    guest.d.format = NVN_FORMAT_RGBA8;
    nvn_view v{};
    v.set_layers = 1, v.min_layer = 8, v.set_levels = 1, v.base_level = 3;
    creates.clear();
    dev.view_2d_of_3d = false;
    uint32_t level = UINT32_MAX;
    CHECK_FALSE(texture_view(&t, &guest, &v, VK_IMAGE_VIEW_TYPE_2D, ViewUse::Sample, nullptr, VK_FORMAT_UNDEFINED, &level));
    CHECK(level == UINT32_MAX);
    CHECK(creates.empty());
    dev.view_2d_of_3d = true;
    REQUIRE(texture_view(&t, &guest, &v, VK_IMAGE_VIEW_TYPE_3D, ViewUse::Attachment, nullptr, VK_FORMAT_UNDEFINED, &level));
    CHECK(level == image_level(&t, view_level(&v)));
    CHECK(view_layer(&v) == 8);
    level = UINT32_MAX;
    REQUIRE(texture_view(&t, &guest, &v, VK_IMAGE_VIEW_TYPE_3D, ViewUse::Attachment, nullptr, VK_FORMAT_UNDEFINED, &level));
    CHECK(level == 1);
    REQUIRE(creates.size() == 1);
    CHECK(creates[0].viewType == VK_IMAGE_VIEW_TYPE_2D);
    CHECK(creates[0].subresourceRange.baseMipLevel == 1);
    CHECK(creates[0].subresourceRange.baseArrayLayer == 5);
    CHECK(creates[0].subresourceRange.layerCount == 1);
}

TEST_CASE("BC block attachments select the requested slice within the retained mip") {
    using namespace fixture;
    Texture t;
    t.type = VK_IMAGE_TYPE_3D;
    t.format = VK_FORMAT_BC3_UNORM_BLOCK;
    t.layers = 1;
    t.levels = 5;
    for (unsigned d : {1u, 5u, 17u, 32u}) {
        t.depth = d;
        for (unsigned skip : {0u, 2u, 5u}) {
            t.skip = skip;
            for (unsigned mip : {0u, 1u, 3u, 5u, 6u, 255u}) {
                for (unsigned layer : {0u, 1u, 4u, 16u, 65535u}) {
                    nvn_view v{};
                    v.set_levels = 1, v.base_level = mip;
                    v.set_layers = 1, v.min_layer = layer;
                    const uint32_t old_level = image_level(&t, view_level(&v));
                    const uint32_t old_depth = std::max(1u, d >> old_level);
                    uint32_t level, depth, slice;
                    REQUIRE(block_attachment_slice(&t, &v, level, depth, slice));
                    CHECK(level == old_level);
                    CHECK(depth == old_depth);
                    CHECK(slice == std::min(view_layer(&v), old_depth - 1));
                }
            }
        }
    }
    uint32_t level, depth, slice;
    REQUIRE(block_attachment_slice(&t, nullptr, level, depth, slice));
    CHECK((level == 0 && depth == t.depth && slice == 0));
    t.levels = 0;
    CHECK_FALSE(block_attachment_slice(&t, nullptr, level, depth, slice));
}

#ifdef LS_NVN_PARITY
TEST_CASE("view ranges agree for trimmed levels, array spans, volumes and cube compatibility") {
    using namespace fixture;
    Texture t;
    t.depth = 17;
    for (auto image : {VK_IMAGE_TYPE_1D, VK_IMAGE_TYPE_2D, VK_IMAGE_TYPE_3D})
        for (auto use : {ViewUse::Sample, ViewUse::Storage, ViewUse::Attachment})
            for (int type = VK_IMAGE_VIEW_TYPE_1D; type <= VK_IMAGE_VIEW_TYPE_CUBE_ARRAY; ++type)
                for (unsigned flags = 0; flags < 8; ++flags) {
                    t.type = image, t.cube = flags & 1, t.skip = flags & 2;
                    dev.view_2d_of_3d = flags & 4;
                    for (unsigned layers : {1u, 5u, 6u, 13u}) {
                        t.layers = layers;
                        for (unsigned k : {0u, 1u, 2u, 3u, 6u, 12u, 255u}) {
                            nvn_view v{};
                            v.set_levels = 1, v.base_level = k, v.nlevels = k == 1 ? 0 : k;
                            v.set_layers = 1, v.min_layer = k, v.nlayers = k == 1 ? 0 : k;
                            const nvn_view* view = k ? &v : nullptr;
                            INFO("image " << image << " use " << (int)use << " type " << type
                                 << " flags " << flags << " layers " << layers << " view " << k);
                            nvn_view_range ref{}, got{};
                            const int expected = view_range_cpp(&t, view, (VkImageViewType)type, use, ref);
                            REQUIRE(texture_view_range(&t, view, (VkImageViewType)type, use, got) == expected);
                            if (expected == NVN_VIEW_OK) CHECK(std::memcmp(&got, &ref, sizeof got) == 0);
                        }
                    }
                }
    dev.view_2d_of_3d = true;
}
#endif

LS_SELF_MAIN(run_case)
