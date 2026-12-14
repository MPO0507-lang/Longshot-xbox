// Actual texture_get with the renderer's two caches and a CPU-only image factory.
#include "check.h"
#include "std_all.h"
#include <cmath>
#define VK_NO_PROTOTYPES
#include <vulkan/vulkan_core.h>
#include "gpu/render/rx_nvn.h"
#include "tex_btree_get_fast.h"

namespace mkwvk {
struct Texture { uint64_t gpu; unsigned id, layers; };
struct VkFormatInfo { VkFormat format; bool astc; int block_w, block_h; };
struct { bool maintenance5, astc, rgb5; } dev;
int astc_native() { return dev.astc; }
int r5g5b5a1_sampled() { return dev.rgb5; }
unsigned formats, blocks, pitches, created, touches, keys;
bool rust;
extern "C" nvn_texture_key_fn hos_nvn_replay_texture_key;
extern "C" nvn_image_shape_fn hos_nvn_image_shape;
nvn_image_shape_fn* transfer_image_shape() { return rust ? hos_nvn_image_shape : nullptr; }
extern "C" nvn_buffer_view_fn hos_nvn_replay_buffer_view;
nvn_texture_key_fn* transfer_texture_key() { ++keys; return rust ? hos_nvn_replay_texture_key : nullptr; }
nvn_vk_format_fn* transfer_format() { ++formats; return nullptr; }
struct Host {
    int fmt_bpb(int id, int* bw, int* bh) { ++blocks; return nvn_fmt_bpb(id, bw, bh); }
    unsigned tex_linear_stride(const nvn_texdesc* d) { ++pitches; return nvn_tex_linear_stride(d); }
} fixture, *host = &fixture;
#include "cut/portable_astc.inc"
#include "cut/portable_formats.inc"
#include "cut/tex_storage_blocks.inc"
uint64_t mix(uint64_t a, uint64_t b) { return a ^ b; }
#include "cut/tex_storage.inc"

TexGetMemo tex_get_memo{};
std::unordered_map<Key, std::unique_ptr<Texture>, KeyHash> textures;
std::unordered_multimap<uint64_t, Texture*> by_gpu;
int mode = 1, bursts_logged;
uint64_t destroy_gen, st_pool_reused, st_pool_resized, st_pool_made, burst_count, frame_no;
std::atomic<uint64_t> chk_checks, chk_hits, chk_tex_get_hits, chk_mismatches;
std::vector<std::string> burst_lines;
int tex_btree_fast_cur_mode() { return mode; }
int burst_minimum() { return 0; }
const char* getenv(const char*) { return nullptr; }
bool env_on(const char*) { return false; }
void logf(const char*, ...) {}
Texture* create(const Key& k, const nvn_tex*, VkFormat, bool, int, int, int, bool) {
    auto& t = textures[k];
    t = std::make_unique<Texture>(Texture{k.gpu, ++created, k.depth});
    return t.get();
}
bool texture_touch_quick_inline(Texture*, bool) { return false; }
Texture* texture_touch(Texture* tex, bool) { ++touches; return tex; }
#define PROF_HOT(x) ((void)0)
#include "cut/tex_lookup.inc"
#undef PROF_HOT

static void check_memo(bool use_rust) {
    rust = use_rust;
    nvn_tex t{};
    t.gpu = 4096;
    t.d = {NVN_TEXTURE_TARGET_2D, NVN_FORMAT_RGBA8, 0x10, 1, 21, 64, 1, 1};
    formats = blocks = pitches = created = touches = keys = 0;
    chk_tex_get_hits = 0;
    ++destroy_gen;
    textures.clear();
    mode = 1;
    auto first = texture_get(&t, true);
    REQUIRE(first);
    for (int i = 0; i < 32; ++i) CHECK(texture_get(&t, true) == first);
    CHECK(keys == 1);
    CHECK(formats == (rust ? 0u : 1u));
    CHECK(blocks == formats);
    CHECK(pitches == formats);
    CHECK(touches == 33);
    ++destroy_gen;
    textures.clear();
    auto* second = texture_get(&t, true);
    REQUIRE(second);
    CHECK(second->id == 2);
    mode = 2;
    CHECK(texture_get(&t, false) == second);
    CHECK(chk_tex_get_hits.load() == 1);
    CHECK(chk_mismatches.load() == 0);
    mode = 0;
    CHECK(texture_get(&t, true) == second);
    CHECK(keys == 4);
    CHECK(formats == (rust ? 0u : 4u));
    CHECK(blocks == formats);
    CHECK(pitches == formats);
    CHECK(touches == 36);
}

TEST_CASE("raw hits bypass normalization, destruction invalidates hits, check mode compares cached images") {
    check_memo(false);
    check_memo(true);
}

TEST_CASE("NVN image shape separates array layers from spatial mip dimensions") {
    for (int target = -1; target <= NVN_TEXTURE_TARGET_BUFFER + 1; ++target) {
        for (int flags : {0, 0x10, 0x40, 0x50, 0x80}) {
            for (uint32_t dim : {0u, 1u, 5u, 6u, 7u, 12u, 31u, 32u, 33u, UINT32_MAX}) {
                for (uint32_t levels : {0u, 3u, UINT32_MAX}) {
                    INFO("target " << target << " flags " << flags << " dim " << dim << " levels " << levels);
                    const nvn_texdesc d{target, NVN_FORMAT_RGBA8, flags, 1, dim / 2, dim / 3, dim, levels};
                    rust = false;
                    const auto ref = image_shape(d);
                    rust = true;
                    const auto got = image_shape(d);
                    CHECK(got.type == ref.type);
                    CHECK(got.width == ref.width);
                    CHECK(got.height == ref.height);
                    CHECK(got.depth == ref.depth);
                    CHECK(got.layers == ref.layers);
                    CHECK(got.levels == ref.levels);
                }
            }
        }
    }
}

TEST_CASE("only spatial dimensions extend the NVN mip chain") {
    for (bool use_rust : {false, true}) {
        rust = use_rust;
        const auto shape = [](int target, int flags = 0) {
            return image_shape({target, NVN_FORMAT_RGBA8, flags, 1, 2, 32, 1024, 99});
        };
        const auto row = shape(NVN_TEXTURE_TARGET_1D_ARRAY);
        CHECK(row.height == 1);
        CHECK(row.layers == 32);
        CHECK(row.levels == 2);
        const auto plane = shape(NVN_TEXTURE_TARGET_2D_ARRAY);
        CHECK(plane.layers == 1024);
        CHECK(plane.levels == 6);
        const auto volume = shape(NVN_TEXTURE_TARGET_3D);
        CHECK(volume.layers == 1);
        CHECK(volume.depth == 1024);
        CHECK(volume.levels == 11);
        CHECK(shape(NVN_TEXTURE_TARGET_2D, 0x40).levels == 1);
        CHECK(shape(NVN_TEXTURE_TARGET_CUBEMAP).layers == 6);
        CHECK(shape(NVN_TEXTURE_TARGET_CUBEMAP_ARRAY).layers == 1024);
    }
}

TEST_CASE("NVN storage keys preserve the physical layout and image sharing classes") {
    rust = true;
    nvn_tex t{};
    t.gpu = UINT64_MAX - 100;
    t.L.tileH = 3, t.L.tileD = 2;
    for (unsigned caps = 0; caps < 8; ++caps) {
        dev = {bool(caps & 1), bool(caps & 2), bool(caps & 4)};
        for (int id = -1; id <= 0x9d; ++id) {
            for (int target = 0; target < NVN_TEXTURE_TARGET_BUFFER; ++target) {
                for (int flags : {0, 0x10, 0x40, 0x50}) {
                    INFO("format " << id << " target " << target << " flags " << flags << " caps " << caps);
                    t.d = {target, id, flags, target == 5 ? 4 : -1, flags == 0x40 ? UINT32_MAX : 131u, 57, 12,
                           flags ? 1u : 0u, flags == 0x50 ? 512u : 0u};
                    Key a{}, b{};
                    a.gpu = b.gpu = 17;
                    const auto ref = texture_key_cpp(&t, a), got = texture_key(&t, b);
                    CHECK(std::memcmp(&ref, &got, sizeof got) == 0);
                    CHECK(a == b);
                }
            }
        }
    }
}

TEST_CASE("texel buffers keep physical bytes and clamp only the view") {
    for (unsigned caps = 0; caps < 8; ++caps) {
        dev = {bool(caps & 1), bool(caps & 2), bool(caps & 4)};
        for (int id = -1; id <= 0x9d; ++id) {
            const auto f = vk_format_cpp(id).format;
            int bw, bh;
            const int bpb = f == VK_FORMAT_UNDEFINED ? 0 : nvn_fmt_bpb(id, &bw, &bh);
            for (uint32_t width : {0u, 17u, UINT32_MAX}) {
                for (uint32_t limit : {0u, 8u, UINT32_MAX}) {
                    INFO("format " << id << " caps " << caps << " width " << width << " limit " << limit);
                    const auto plan = hos_nvn_replay_buffer_view(id, width, limit, dev.maintenance5, astc_native, r5g5b5a1_sampled);
                    const uint64_t size = (uint64_t)std::max(1u, width) * bpb;
                    CHECK(plan.vk == (uint32_t)f);
                    CHECK(plan.size == size);
                    CHECK(plan.range == std::min(size, (uint64_t)limit * bpb));
                }
            }
        }
    }
}

TEST_CASE("cube faces share storage with arrays, HDR window textures keep their own format") {
    for (bool route : {false, true}) {
        rust = route;
        mode = 1;
        ++destroy_gen;
        textures.clear();
        nvn_tex t{};
        t.gpu = 2048;
        t.d = {NVN_TEXTURE_TARGET_CUBEMAP, NVN_FORMAT_RGBA8, 0, 1, 128, 128, 1, 1};
        auto* cube = texture_get(&t, true);
        REQUIRE(cube);
        t.d.target = NVN_TEXTURE_TARGET_2D_ARRAY, t.d.depth = 6;
        CHECK(texture_get(&t, true) == cube);
        t.d.target = NVN_TEXTURE_TARGET_2D, t.d.depth = 1;
        auto* sdr = texture_get(&t, false);
        REQUIRE(sdr);
        t.d.format = NVN_FORMAT_RGB10A2;
        auto* hdr = texture_get(&t, false);
        REQUIRE(hdr);
        CHECK(hdr != sdr);
    }
}
} // namespace mkwvk
