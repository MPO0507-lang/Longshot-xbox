// Compare the guest access sequence, including partial GOB runs and whole-write notification.
#include "check.h"
#include "std_all.h"
#include "gpu/render/rx_nvn.h"

struct Texture { bool gpu_written = true; uint64_t checked_epoch = 1; };
std::unordered_multimap<uint64_t, Texture*> by_gpu;
using Access = std::tuple<char, uint64_t, uint64_t, uint64_t>;
std::vector<Access> trace;
uint8_t buffer[262144];
int formats;
int nvn_block_size(int id, int* w, int* h) {
    ++formats;
    return nvn_fmt_bpb(id, w, h);
}
template <typename... T> void logf(const char*, T...) {}
void guest_cpu_wrote(uint64_t a, uint64_t n) { trace.emplace_back('G', a, 0, n); }
void memory_stamp(uint64_t a, uint64_t n) { trace.emplace_back('S', a, 0, n); }
struct Host {
    decltype(&nvn_tex_level_offset) tex_level_offset = nvn_tex_level_offset;
    decltype(&nvn_tex_level_tiles) tex_level_tiles = nvn_tex_level_tiles;
    decltype(&nvn_tex_linear_stride) tex_linear_stride = nvn_tex_linear_stride;
    static uint64_t gpu_guest(uint64_t gpu) { return gpu + 256; }
    static int gpu_read(uint64_t a, void* p, uint64_t n) {
        trace.emplace_back('R', a, static_cast<uint8_t*>(p) - buffer, n);
        return 0;
    }
    static int gpu_write(uint64_t a, const void* p, uint64_t n) {
        trace.emplace_back('W', a, static_cast<const uint8_t*>(p) - buffer, n);
        return 0;
    }
} fixture, *host = &fixture;
extern "C" nvn_texels_fn hos_nvn_replay_texels;
static bool rust;
static nvn_texels_fn* transfer_texels() { return rust ? hos_nvn_replay_texels : nullptr; }
#include "cut/texel_access.inc"

TEST_CASE("ASTC rows end at the final partial block") {
    nvn_tex t{};
    t.gpu = 4096;
    t.d = {1, 0x79, 0, 1, 32, 32, 1, 1};
    nvn_tex_layout(&t.d, &t.L);
    NVNcopyRegion region{0, 0, 0, 9, 5, 1};
    for (bool route : {false, true}) {
        rust = route;
        Texture texture;
        by_gpu.emplace(t.gpu, &texture);
        trace.clear();
        CHECK_FALSE(texture_read_texels(&t, 0, 0, &region, buffer, 64, 0, true, 111));
        CHECK_FALSE(texture_read_texels(&t, 0, 0, &region, buffer, UINT64_MAX, 0, true, UINT64_MAX));
        CHECK(trace.empty());
        CHECK(texture.gpu_written);
        formats = 0;
        REQUIRE(texture_read_texels(&t, 0, 0, &region, buffer, 64, 0, true, 112));
        CHECK(formats == (rust ? 0 : 1));
        REQUIRE(trace.size() == 8);
        CHECK(trace[5] == Access{'W', 4096 + 256 + 16, 96, 16});
        CHECK(trace[6] == Access{'G', t.gpu, 0, t.L.size});
        CHECK(trace[7] == Access{'S', t.gpu + 256, 0, t.L.size});
        CHECK_FALSE(texture.gpu_written);
        CHECK(texture.checked_epoch == 0);
        by_gpu.clear();
    }
}

TEST_CASE("CPU access traces agree across formats, layers, mip selection and failed guest runs") {
    nvn_tex t{};
    t.gpu = UINT64_MAX - 8192;
    for (int id = 0; id <= 0x9d; ++id) {
        for (auto [target, flags, package] : {std::tuple{1, 0, 0}, {2, 0, 0x34}, {2, 0, 0},
                                             {2, 0x10, 0}, {2, 0x40, 0}, {3, 0, 0},
                                             {4, 0x200, 0}, {4, 0x10, 0}, {1, 0x40, 0}, {9, 0, -89}}) {
            t.d = {target, id, flags, 1, 271, 207, 16, 5, flags == 0x10 ? 4096u : 0u};
            t.d.pkg_block_h = package;
            nvn_tex_layout(&t.d, &t.L);
            for (unsigned level : {0u, 2u, 4u}) {
                for (bool write : {false, true}) {
                    INFO("format " << id << " target " << target << " flags " << flags << " package " << package
                         << " level " << level << " write " << write);
                    NVNcopyRegion region{5, 3, 2, 37, 17, 3};
                    const auto run = [&](bool use_rust) {
                        trace.clear();
                        rust = use_rust;
                        return texture_read_texels(&t, level, 1, &region, buffer, write ? 701 : 0,
                                                   write ? 15671 : 0, write, sizeof buffer);
                    };
                    REQUIRE(run(false));
                    const auto expected = trace;
                    REQUIRE(run(true));
                    CHECK(trace == expected);
                }
            }
        }
    }
}

TEST_CASE("Empty transfers still publish writes, unknown formats and overflowing spans do not") {
    nvn_tex t{};
    t.gpu = 4096;
    for (bool route : {false, true}) {
        rust = route;
        trace.clear();
        NVNcopyRegion r{-1, -1, -1, 0, 4, 3};
        REQUIRE(texture_read_texels(&t, 0, 0, &r, nullptr, 0, 0, true, 0));
        CHECK(trace.empty());
        t.d = {1, 0x25, 0, 1, 32, 32, 1, 1};
        REQUIRE(texture_read_texels(&t, 0, 0, &r, nullptr, 0, 0, true, 0));
        CHECK(trace.size() == 2);
        trace.clear();
        r.width = INT32_MAX;
        CHECK_FALSE(texture_read_texels(&t, 0, 0, &r, buffer, 0, 0, true, UINT64_MAX));
        r.width = 3;
        CHECK_FALSE(texture_read_texels(&t, 0, 0, &r, buffer, 0, UINT64_MAX, true, UINT64_MAX));
        CHECK(trace.empty());
        t.d = {};
    }
}
