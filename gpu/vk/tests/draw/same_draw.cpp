// A draw keeps the last program, pipeline and dynamic state when they did not change: prog_same (vk_shader.cpp, cut),
// draw_key.h's pipe_same and dyn_same (what vk_draw.cpp includes), each asked before the key is hashed or the state built.
#include "check.h"
#include "gpu/vk/draw_key.h"
#include "gpu/vk/jitter_tie_bias.h"
#include "gpu/vk/vk_state.h"
#include <vulkan/vulkan.h>
#include "std_all.h"
#include <regex>
namespace mkwvk {
struct Program {};
static unsigned signatures, candidates;
#ifdef LS_NVN_PARITY
extern "C" nvn_pick_key_fn hos_nvn_replay_pick_key;
extern "C" nvn_match_pick_fn hos_nvn_replay_match_pick;
nvn_pick_key_fn* transfer_pick_key() { return hos_nvn_replay_pick_key; }
nvn_match_pick_fn* transfer_match_pick() { ++candidates; return hos_nvn_replay_match_pick; }
#else
nvn_pick_key_fn* transfer_pick_key() { return nullptr; }
nvn_match_pick_fn* transfer_match_pick() { ++candidates; return nullptr; }
#endif
#include "cut/same_prog.inc"
struct Targets {
    uint32_t width = 1920, height = 1080;
    int n = 2;
    void* depth = nullptr;
    VkFormat depth_format = VK_FORMAT_D32_SFLOAT, color_format[8]{};
};
#ifdef LS_NVN_PARITY
extern "C" nvn_dynamic_fn hos_nvn_replay_dynamic;
extern "C" nvn_raster_values_fn hos_nvn_replay_raster_values;
extern "C" nvn_clear_rect_fn hos_nvn_replay_clear_rect;
nvn_dynamic_fn* transfer_dynamic() { return hos_nvn_replay_dynamic; }
nvn_raster_values_fn* transfer_raster_values() { return hos_nvn_replay_raster_values; }
nvn_clear_rect_fn* transfer_clear_rect() { return hos_nvn_replay_clear_rect; }
#else
nvn_dynamic_fn* transfer_dynamic() { return nullptr; }
nvn_raster_values_fn* transfer_raster_values() { return nullptr; }
nvn_clear_rect_fn* transfer_clear_rect() { return nullptr; }
#endif
#include "cut/tie_dyn_types.inc"
#include "cut/dyn_probe.inc"
#include "cut/draw_clear_rect.inc"
}
using namespace mkwvk;

TEST_CASE("the same material keeps its program and pipeline") {
    NvnState s{};
    ProgFast f{};
    auto& va = s.vattr;
    auto& vb = f.inputs.vattr;
    uint32_t fm[8]{}, fn[8]{}, dv[16]{}, dw[16]{};
    uint8_t ct[8]{};
    auto& cu = f.inputs.ct;
    uint64_t bl[8]{}, bm[8]{};
    va[3] = vb[3] = 7, ct[1] = cu[1] = 2, fm[0] = fn[0] = 9, dv[1] = dw[1] = 4, bl[0] = bm[0] = 11;
    s.prog.serial = f.inputs.prog.serial = 5;
    s.nvattr = f.inputs.nvattr = 2;
    s.bind_gen = f.bind = 3;
    f.kind = 1, f.reg = 4, f.ub = 8, f.inputs.amask = ~0u;
    auto same = [&] { return prog_same(s, 1, 4, 8, ct, f); };
    CHECK(same());
    f.bind = 99;
    CHECK_FALSE(same());
    f.bind = 3;
    CHECK_FALSE(prog_same(s, 1, 4, 1, ct, f));
    CHECK_FALSE(prog_same(s, 1, 5, 8, ct, f));
    CHECK_FALSE(prog_same(s, 0, 4, 8, ct, f));
    ++s.nvattr;
    CHECK_FALSE(same());
    --s.nvattr;
    for (auto& word : vb) {
        word ^= 0x80000000u;
        CHECK_FALSE(same());
        word ^= 0x80000000u;
    }
    for (auto& color : cu) {
        color ^= 0x80;
        CHECK_FALSE(same());
        color ^= 0x80;
    }
    cu[1] = 3;
    CHECK_FALSE(same());
    CHECK(pipe_same(1, 2, 3, 4, 1, 5, fm, 6, va, dv, 7, bl, 8, 9, 0, 1, 1, 2, 3, 4, 1, 5, fn, 6, vb, dw, 7, bm, 8, 9, 0, 1));
    CHECK(!pipe_same(1, 2, 3, 4, 1, 5, fm, 6, va, dv, 7, bl, 8, 9, 0, 1, 1, 99, 3, 4, 1, 5, fn, 6, vb, dw, 7, bm, 8, 9, 0, 1));
    fn[0] = 10;
    CHECK(!pipe_same(1, 2, 3, 4, 1, 5, fm, 6, va, dv, 7, bl, 8, 9, 0, 1, 1, 2, 3, 4, 1, 5, fn, 6, vb, dw, 7, bm, 8, 9, 0, 1));
}

TEST_CASE("the two recent draws keep their order and the full program signature contract") {
    Program a, b, c;
    prog_fast[0].on = prog_fast[1].on = false;
    auto& first = remember_program(&a);
    first.inputs = {};
    first.inputs.prog.serial = 1;
    first.inputs.prog.nstage = 1;
    first.inputs.prog.sd[0] = {23, 45};
    first.inputs.amask = 0x1f;
    auto& second = remember_program(&b);
    second.inputs = first.inputs;
    second.inputs.prog.serial++;
    CHECK(&remember_program(&b) == &second);
    CHECK(prog_fast[prog_first ^ 1].p == &a);
    NvnState s{};
    s.bind_gen = 1;
    uint8_t ct[8]{};
    auto matches = [&](const ProgFast& f) { return prog_same(s, 0, 0, 0, ct, f); };
    signatures = candidates = 0;
    for (unsigned i = 0; i < 128; ++i) {
        s.prog = (i & 1 ? first : second).inputs.prog;
        CHECK(matches(prog_fast[prog_first]) == !(i & 1));
        if (i & 1) CHECK(matches(prog_fast[prog_first ^ 1]));
    }
    for (unsigned i = 0; i < 128; ++i) {
        s.prog.serial = 3;
        CHECK_FALSE(matches(first));
        CHECK_FALSE(matches(second));
    }
    std::printf("128 alternating hits, 128 serial misses: %u candidates, slot %zu bytes\n", candidates, sizeof(ProgFast));
    CHECK(candidates == 128);
    CHECK(signatures == 0);
    auto& saved = first.inputs.prog;
    for (unsigned bit = 0; bit < sizeof(nvn_prog) * 8; ++bit) {
        s.prog = saved;
        reinterpret_cast<uint8_t*>(&s.prog)[bit / 8] ^= 1u << (bit % 8);
        const bool same = s.prog.serial == saved.serial && prog_stage_sig(s.prog) == prog_stage_sig(saved);
        CHECK(matches(first) == same);
    }
    s.prog = saved;
    s.prog.sd[5] = {2, 1};
    CHECK(matches(first));
    for (unsigned mask = 0; mask < 32; ++mask) {
        first.inputs.amask = mask;
        for (unsigned changed = 0; changed < 256; ++changed) {
            for (int k = 0; k < kNvnStages; ++k) s.tex_gen[k] = (changed >> k & 1u) ? UINT64_MAX : 0;
            REQUIRE(matches(first) == ((mask & changed) == 0));
        }
    }
    CHECK(&remember_program(&c) == &first);
    CHECK(prog_fast[prog_first ^ 1].p == &b);
}

TEST_CASE("graphics picks mix all attributes and colours while compute uses the serial") {
    NvnState s{};
    uint8_t ct[8]{};
    uint64_t bits = 1;
    auto next = [&] { return bits = bits * 6364136223846793005ull + 1; };
    for (unsigned i = 0; i < 4096; ++i) {
        s.prog.serial = next();
        s.nvattr = int(i % 18) - 1;
        uint64_t h = 0x9E37, colors;
        for (auto& v : s.vattr) {
            v = uint32_t(next() >> 32);
            h = h * 1099511628211ull ^ v;
        }
        colors = next();
        std::memcpy(ct, &colors, 8);
        h = h * 1099511628211ull ^ uint64_t(s.nvattr);
        h = h * 1099511628211ull ^ colors;
        CHECK(program_pick_key(s, ct) == (h * 1099511628211ull ^ s.prog.serial));
        CHECK(program_pick_key(s, nullptr) == (0x5EEDull * 1099511628211ull ^ s.prog.serial));
    }
}

TEST_CASE("the same dynamic state is not built again") {
    float fp[2]{1.f, 2.f}, cfp[2]{1.f, 2.f};
    uint32_t up[2]{3, 4}, cup[2]{3, 4};
    uint8_t raw[2]{5, 6}, craw[2]{5, 6};
    CHECK(dyn_same(fp, 2, up, 2, raw, 2, cfp, cup, craw));
    cfp[1] = 9.f;
    CHECK(!dyn_same(fp, 2, up, 2, raw, 2, cfp, cup, craw));
    cfp[1] = 2.f, cup[0] = 8;
    CHECK(!dyn_same(fp, 2, up, 2, raw, 2, cfp, cup, craw));
    cup[0] = 3, cup[1] = 4 | 1u << 31;   // (the words compared whole)
    CHECK(!dyn_same(fp, 2, up, 2, raw, 2, cfp, cup, craw));
    cup[1] = 4, craw[1] = 7;
    CHECK(!dyn_same(fp, 2, up, 2, raw, 2, cfp, cup, craw));
    craw[1] = 6, cfp[0] = -0.f, fp[0] = 0.f;   // (the floats by value: -0 is 0)
    CHECK(dyn_same(fp, 2, up, 2, raw, 2, cfp, cup, craw));
    CHECK(!dyn_same(fp, 0, up, 2, raw, 2, cfp, cup, craw));
}

TEST_CASE("dynamic replay matches every saved input and publishes only misses") {
    NvnState s{};
    Targets at;
    at.depth = &s;
    for (int i = 0; i < 8; ++i) {
        at.color_format[i] = VkFormat(i + 1);
        s.blend[i].src_rgb = 1 + i;
    }
    s.viewport[0][1] = -9, s.viewport[0][2] = 123, s.viewport[0][3] = 987;
    s.depth_near = 0.1f, s.depth_far = 0.9f;
    for (int i = 0; i < 4; ++i) s.scissor[i] = i - 2, s.blend_color[i] = float(i + 6);
    for (int i = 0; i < 3; ++i) s.poly_offset[i] = float(i + 12);
    for (int i = 0; i < 2; ++i) {
        s.stencil_ref[i] = 77 + i, s.stencil_mask[i] = 99 + i, s.stencil_value_mask[i] = ~uint32_t(i);
    }
    s.ms.a2c = 17, s.color.blend_en = 0xaa, s.chmask.mask = 0xf0f0f0f0;
    s.poly = {3, 1, 2, 5};
    s.ds.dt = 1, s.restart = true, s.raster_discard = false, s.depth_clamp = true;
    const uint64_t sig = 0x1234567887654321ull;
    const auto topo = VK_PRIMITIVE_TOPOLOGY_LINE_STRIP;
    DynFast old{};
    old.nb = dyn_pack(s, at, topo, true, sig, old.inputs.fp, old.inputs.up, old.raw);
    REQUIRE(old.nb == 80);
    unsigned packed = 0;
    auto check = [&](const DynFast* previous, bool hit) {
        nvn_dynamic_key out{};
        uint8_t bytes[kDynBytes]{};
        const int n = dyn_probe(previous, s, at, topo, true, sig, out, bytes);
        REQUIRE(n == (hit ? 0 : old.nb));
        if (hit && !out.up[10]) {
            nvn_dynamic_key zero{};
            CHECK(!std::memcmp(&out, &zero, sizeof out));
            CHECK(std::all_of(std::begin(bytes), std::end(bytes), [](auto v) { return !v; }));
            return;
        }
        ++packed;
        CHECK(!std::memcmp(&out, &old.inputs, sizeof out));
        CHECK(!std::memcmp(bytes, old.raw, old.nb));
    };
    for (int i = 0; i < 128; ++i) check(&old, true);
    std::printf("dynamic replay: 128 hits, %u full packs\n", packed);
    CHECK(packed == (transfer_dynamic() ? 0u : 128u));
    check(nullptr, false);
    auto other = old;
    auto differs = [&](auto& value) {
        const auto was = value;
        value = was + 1;
        check(&other, false);
        value = was;
    };
    for (auto& f : other.inputs.fp) differs(f);
    for (auto& u : other.inputs.up) differs(u);
    for (int i = 0; i < other.nb; ++i) differs(other.raw[i]);
    differs(other.nb);
    old.inputs.fp[0] = -0.f;
    nvn_dynamic_key next{};
    uint8_t raw[kDynBytes]{};
    CHECK(dyn_probe(&old, s, at, topo, true, sig, next, raw) == 0);
    old.inputs.fp[0] = s.viewport[0][0] = std::numeric_limits<float>::quiet_NaN();
    check(&old, false);
}

TEST_CASE("draw and clear rectangles differ at the far edge and retain the same scissor inputs") {
    NvnState s{};
    Targets at;
    s.stencil_ref[0] = 0x1234, s.stencil_ref[1] = 0x4567;
    s.stencil_value_mask[0] = ~0u, s.stencil_mask[1] = 0x200;
    s.poly.offset_en = 3;
    s.poly_offset[0] = 2, s.poly_offset[1] = -1, s.poly_offset[2] = 0.25f;
    s.blend_color[0] = -0.f, s.blend_color[2] = 0.5f;
    s.depth_near = -1, s.depth_far = 2;
    s.viewport[0][0] = 7, s.viewport[0][1] = 12;
    auto compare = [&] {
        nvn_dynamic_key key;
        uint8_t bytes[kDynBytes];
        REQUIRE(dyn_probe(nullptr, s, at, VK_PRIMITIVE_TOPOLOGY_TRIANGLE_LIST, false, 0, key, bytes) == kDynBytes);
        DynState got, ref;
        std::memset(&got, 0xa5, sizeof got);
        std::memset(&ref, 0, sizeof ref);
        dyn_values_cpp(ref, s, at);
        dyn_values(got, key, s, at);
        CHECK(!std::memcmp(&got, &ref, sizeof got));
        const auto clear = clear_rect(s, at.width, at.height);
        const auto expected = scissor_rect(s.scissor, at.width, at.height, true);
        CHECK(!std::memcmp(&clear, &expected, sizeof clear));
        return got;
    };
    auto full = compare();
    CHECK(full.vp.y == 1080);
    CHECK(full.vp.height == -1080);
    CHECK(full.vp.minDepth == 0);
    CHECK(full.vp.maxDepth == 1);
    CHECK(full.sref[0] == 0x34);
    CHECK(full.scmp[0] == 0xff);
    CHECK(full.swm[1] == 0);
    CHECK(full.bias[0] == -1);
    CHECK(full.bias[1] == .25f);
    CHECK(full.bias[2] == 2);
    CHECK(full.bias_en == 1);
    s.viewport[0][3] = 24;
    s.scissor[0] = 1921, s.scissor[1] = -5, s.scissor[2] = 3, s.scissor[3] = 9;
    auto edge = compare();
    CHECK(edge.vp.y == 36);
    CHECK(edge.vp.width == 0);
    CHECK(edge.sc.offset.x == 1921);
    CHECK(edge.sc.extent.width == 0);
    CHECK(edge.sc.extent.height == 4);
    CHECK(clear_rect(s, at.width, at.height).offset.x == 1920);
    s.depth_near = -0.f, s.depth_far = std::numeric_limits<float>::quiet_NaN();
    s.viewport[0][2] = -0.f, s.viewport[0][3] = -0.f;
    compare();
    s.depth_near = 0.75f, s.depth_far = 0.1f;
    s.viewport[0][2] = 14, s.viewport[0][3] = -12;
    s.poly.offset_en = 0;
    for (int x : {INT32_MIN, -30, -1, 0, 3, 1919, 1920, 1921, INT32_MAX})
        for (int w : {-1, 0, 1, 2, 1920, INT32_MAX}) {
            s.scissor[0] = x, s.scissor[1] = 4, s.scissor[2] = w, s.scissor[3] = INT32_MAX;
            compare();
        }
}
