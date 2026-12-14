// A graphics pipeline's key keeps its value: keys are on players' disks (state list, predicted keys, notes), and a key one bit
// off is a pipeline rebuilt at every player's next start. draw_key.h (included first: it compiles alone) and vk_draw.cpp's
// key_inputs/pipeline_key (cut) are held to a restatement here and to keys pinned when the key moved to draw_key.h.
#include "gpu/vk/draw_key.h"
#include "check.h"
#include "source_text.h"
#include "gpu/render/rx_nvn.h"
#include <array>
#include <atomic>
#include <iterator>
#include <random>

namespace mkwvk {
struct NvnState {   // (the fields the key reads)
    nvn_blend_st blend[8]{};
    nvn_ds_st ds{};
    nvn_color_st color{};
    nvn_chmask_st chmask{0xffffffffu};
    nvn_ms_st ms{};
    nvn_poly_st poly{};
    uint32_t vattr[16]{};
    int nvattr = 0;
    nvn_vs_st vstream[16]{};
    bool depth_clamp = false, restart = false;
};
static_assert(sizeof(nvn_blend_st) == 8, "a target's blend state is the 8 bytes the key mixes");
}
namespace Shader {
enum class AttributeType : uint8_t { Float, SignedInt, UnsignedInt, SignedScaled, UnsignedScaled };
struct Info {
    struct { uint32_t mask = 0; bool Generic(int i) const { return (mask >> i & 1) != 0; } } loads;
    std::array<bool, 8> stores_frag_color{};
    std::array<uint8_t, 8> frag_color_components{};
};
}
namespace mkwvk {
struct Stage { VkShaderStageFlagBits vk_stage = VK_SHADER_STAGE_VERTEX_BIT; Shader::Info info; };
struct Program {
    uint64_t key = 0, variant = 0;
    bool mesh = false, fallback = false;
    std::vector<Stage> stages;
    mutable std::atomic<int64_t> wm_sig{-1};
};
struct Texture;
#include "cut/key_targets.inc"
;
struct { bool eds3_blend = false, eds3_polygon = false, eds3_clamp = false, eds3_a2c = false; } dev;
unsigned fragment_scans, signature_reads;
#include "cut/key_attribute.inc"
#ifdef LS_NVN_PARITY
extern "C" nvn_fragment_mask_fn hos_nvn_replay_fragment_mask;
extern "C" nvn_vertex_formats_fn hos_nvn_replay_vertex_formats;
extern "C" const nvn_draw_maps hos_nvn_replay_draw_maps_v2;
extern "C" const int8_t hos_nvn_replay_topology[16];
static const nvn_draw_maps* transfer_draw_maps() { return &hos_nvn_replay_draw_maps_v2; }
static nvn_fragment_mask_fn* transfer_fragment_mask() { return hos_nvn_replay_fragment_mask; }
#else
static const nvn_draw_maps* transfer_draw_maps() { return nullptr; }
static nvn_fragment_mask_fn* transfer_fragment_mask() { return nullptr; }
#endif
#include "cut/draw_maps.inc"
#include "cut/key_draw.inc"
}
using namespace mkwvk;

#ifdef LS_NVN_PARITY
TEST_CASE("all NVN vertex formats pair the Vulkan fetch with the shader's input type") {
    const auto* table = hos_nvn_replay_vertex_formats();
    REQUIRE(table != nullptr);
    for (unsigned fmt = 0; fmt < 256; ++fmt) {
        CAPTURE(fmt);
        CHECK(table->vk[fmt] == vertex_format(fmt));
        CHECK(attribute_type_of(0xffffff00u | fmt, table) == attribute_type_of(fmt));
        CHECK(attribute_type_of(0xffffff00u | fmt, nullptr) == attribute_type_of(fmt));
    }
}
#endif

TEST_CASE("a program searches for the fragment stage once across targets and channel changes") {
    Program p;
    p.stages.resize(3);
    p.stages[1].vk_stage = p.stages[2].vk_stage = VK_SHADER_STAGE_FRAGMENT_BIT;
    auto& fs = p.stages.back().info;
    fs.stores_frag_color.fill(true);
    fs.stores_frag_color[4] = false;
    fs.frag_color_components = {0, 1, 2, 4, 8, 15, 16, 255};
    NvnState s;
    fragment_scans = 0;
    Targets at{};
    at.n = 8;
    dev.eds3_blend = false;
    signature_reads = 0;
    for (uint32_t mask = 0; mask < 16; ++mask) {
        s.chmask.mask = mask * 0x11111111u;
        const auto key = key_inputs(p, s, at, VK_PRIMITIVE_TOPOLOGY_TRIANGLE_LIST);
        for (int i = 0; i < 8; ++i) {
            const auto written = fs.frag_color_components[i];
            const uint32_t expected = i == 4 ? 0 : mask & (written ? written : 15u);
            CHECK(((key.write_masks >> (4 * i)) & 15u) == expected);
            CHECK(target_write_mask(p, s, i) == expected);
        }
    }
    CHECK(signature_reads == 16 + 128); // one per key, plus the per-target reference
    signature_reads = 0;
    dev.eds3_blend = true;
    CHECK(key_inputs(p, s, at, VK_PRIMITIVE_TOPOLOGY_TRIANGLE_LIST).write_masks == 0);
    dev.eds3_blend = false;
    at.n = 0;
    CHECK(key_inputs(p, s, at, VK_PRIMITIVE_TOPOLOGY_TRIANGLE_LIST).write_masks == 0);
    CHECK(target_write_mask(p, s, -1) == 0);
    CHECK(target_write_mask(p, s, 8) == 0);
    CHECK(signature_reads == 0);
    CHECK(program_wm_sig(p) == (1ull | 7ull << 6 | 11ull << 12 | 19ull << 18 | 63ull << 30 | 3ull << 36 | 63ull << 42));
    CHECK(fragment_scans == 1);
}

TEST_CASE("raster modes preserve winding, debug overrides and topology-specific restart") {
    const auto& maps = draw_maps();
    NvnState s;
    struct { bool no_cull; } switches{};
    const auto sw = [&] { return switches; };
    struct {
        VkCullModeFlags cull;
        VkFrontFace front;
        VkPrimitiveTopology topo;
        VkBool32 restart;
        VkPolygonMode poly;
    } d{};
    for (unsigned bits = 0; bits < 1024; ++bits) {
        s.poly.cull = bits & 3, s.poly.front = bits >> 2 & 1, s.poly.mode = bits >> 3 & 3;
        s.restart = bits & 32;
        switches.no_cull = bits & 64;
        const bool mesh = bits & 128, fp = bits & 256, fp_lines = bits & 512;
        for (unsigned t = 0; t <= 11; ++t) {
            const auto topo = t == 11 ? VK_PRIMITIVE_TOPOLOGY_MAX_ENUM : (VkPrimitiveTopology)t;
#include "cut/key_raster.inc"
            CHECK(d.cull == (fp || switches.no_cull ? 0u : (bits & 3)));
            CHECK(d.front == (s.poly.front ? VK_FRONT_FACE_COUNTER_CLOCKWISE : VK_FRONT_FACE_CLOCKWISE));
            CHECK(d.poly == (fp && fp_lines ? VK_POLYGON_MODE_LINE : s.poly.mode == 0 ? VK_POLYGON_MODE_POINT
                               : s.poly.mode == 1 ? VK_POLYGON_MODE_LINE : VK_POLYGON_MODE_FILL));
            CHECK(d.topo == (mesh ? VK_PRIMITIVE_TOPOLOGY_MAX_ENUM : topo));
            CHECK(d.restart == (!mesh && s.restart && t != 0 && t != 1 && t != 3 && t != 10));
        }
    }
}

TEST_CASE("all packed factors, blend operations, depth and stencil functions match draw_key.h") {
    const auto& maps = draw_maps();
#ifdef LS_NVN_PARITY
    CHECK(&maps == &hos_nvn_replay_draw_maps_v2);
#endif
    for (unsigned i = 0; i < 128; ++i) CHECK(maps.factor[i] == blend_factor(i));
    for (unsigned i = 0; i < 8; ++i) CHECK(maps.op[i] == blend_op(i));
    for (unsigned i = 0; i < 16; ++i) {
        CHECK(maps.compare[i] == compare_op(i));
        CHECK(maps.stencil[i] == stencil_op(i));
    }

    Program p;
    p.stages.push_back({VK_SHADER_STAGE_FRAGMENT_BIT, {}});
    p.stages.back().info.stores_frag_color.fill(true);
    p.stages.back().info.frag_color_components = {0, 1, 2, 4, 8, 15, 16, 255};
    NvnState s;
    s.chmask.mask = 0xabcdef97;
    s.ds.df = 3, s.ds.sf_f = 7, s.ds.sf_b = 14;
    s.ds.fail_f = 1, s.ds.zpass_f = 2, s.ds.zfail_f = 3;
    s.ds.fail_b = 4, s.ds.zpass_b = 8, s.ds.zfail_b = 15;
    s.color.blend_en = 0x55;
    Targets at{};
    at.n = 8;
    for (int i = 0; i < at.n; ++i) {
        if (i != 2) at.color_format[i] = VK_FORMAT_R8G8B8A8_UNORM;
        s.blend[i] = {(unsigned)i, 1u + i, 9u + i, 16u + i, 97u + i, (unsigned)i, 7u - i};
    }
    struct {
        VkCompareOp dop, scmpop[2];
        VkStencilOp sops[2][3];
        int n;
        VkBool32 en[8];
        VkColorBlendEquationEXT eq[8];
        VkColorComponentFlags wm[8];
    } d{};
    dev.eds3_blend = true;
    signature_reads = 0;
#include "cut/key_dynamic.inc"
    CHECK(signature_reads == 1);
    dev.eds3_blend = false;
    CHECK(d.dop == compare_op(3));
    CHECK((d.scmpop[0] == compare_op(7) && d.scmpop[1] == compare_op(14)));
    CHECK((d.sops[0][0] == stencil_op(1) && d.sops[0][1] == stencil_op(2) && d.sops[0][2] == stencil_op(3)));
    CHECK((d.sops[1][0] == stencil_op(4) && d.sops[1][1] == stencil_op(8) && d.sops[1][2] == stencil_op(15)));
    REQUIRE(d.n == 8);
    for (int i = 0; i < d.n; ++i) {
        const auto& eq = d.eq[i];
        CHECK(d.en[i] == VkBool32(i % 2 == 0 && i != 2));
        CHECK(d.wm[i] == target_write_mask(p, s, i));
        CHECK((eq.srcColorBlendFactor == blend_factor(1 + i) && eq.dstColorBlendFactor == blend_factor(9 + i)));
        CHECK((eq.srcAlphaBlendFactor == blend_factor(16 + i) && eq.dstAlphaBlendFactor == blend_factor(97 + i)));
        CHECK((eq.colorBlendOp == blend_op(i) && eq.alphaBlendOp == blend_op(7 - i)));
    }
}

TEST_CASE("the Intel EQUAL margin only checks blending for a read-only EQUAL depth pass") {
    const auto& maps = draw_maps();
    Program p;
    p.stages.push_back({VK_SHADER_STAGE_FRAGMENT_BIT, {}});
    p.stages.back().info.stores_frag_color.fill(true);
    NvnState s;
    s.color.blend_en = 255;
    Targets at{};
    at.n = 8;
    for (int i = 0; i < at.n; ++i) {
        at.color_format[i] = VK_FORMAT_R8G8B8A8_UNORM;
        s.blend[i].src_rgb = NVN_BLEND_FUNC_ONE;
        s.blend[i].dst_rgb = NVN_BLEND_FUNC_ZERO;
    }
    unsigned mask_reads = 0;
    const uint64_t wm_sig = program_wm_sig(p);
    auto apply = [&](float eq_bias, bool test, bool write, VkCompareOp op) {
        struct {
            bool dt, dw;
            VkCompareOp dop;
            VkBool32 bias_en = VK_FALSE;
            float bias[3] = {1, 2, 3};
        } d{test, write, op};
#include "cut/key_depth_margin.inc"
        if (d.bias_en) {
            CHECK(d.dop == VK_COMPARE_OP_LESS_OR_EQUAL);
            CHECK((d.bias[0] == -eq_bias && d.bias[1] == 0 && d.bias[2] == 0));
        } else {
            CHECK(d.dop == op);
            CHECK((d.bias[0] == 1 && d.bias[1] == 2 && d.bias[2] == 3));
        }
        return d.bias_en != VK_FALSE;
    };
    CHECK_FALSE(apply(0, true, false, VK_COMPARE_OP_EQUAL));
    CHECK_FALSE(apply(64, false, false, VK_COMPARE_OP_EQUAL));
    CHECK_FALSE(apply(64, true, true, VK_COMPARE_OP_EQUAL));
    CHECK_FALSE(apply(64, true, false, VK_COMPARE_OP_LESS_OR_EQUAL));
    CHECK(mask_reads == 0);
    CHECK(apply(64, true, false, VK_COMPARE_OP_EQUAL)); // ONE, ZERO terrain
    CHECK(mask_reads == 0);
    s.blend[7].src_rgb = NVN_BLEND_FUNC_SRC_ALPHA;
    CHECK_FALSE(apply(64, true, false, VK_COMPARE_OP_EQUAL)); // haze
    CHECK(mask_reads == 1);
    s.chmask.mask &= 0x0fffffffu;
    CHECK(apply(64, true, false, VK_COMPARE_OP_EQUAL));
    s.chmask.mask = ~0u;
    at.color_format[7] = VK_FORMAT_UNDEFINED;
    CHECK(apply(64, true, false, VK_COMPARE_OP_EQUAL));
    at.color_format[7] = VK_FORMAT_R8G8B8A8_UNORM;
    s.color.blend_en = 0;
    CHECK(apply(64, true, false, VK_COMPARE_OP_EQUAL));
    s.color.blend_en = 128;
    s.blend[7].src_rgb = NVN_BLEND_FUNC_ONE;
    s.blend[7].dst_rgb = NVN_BLEND_FUNC_ONE;
    CHECK_FALSE(apply(64, true, false, VK_COMPARE_OP_EQUAL));
    CHECK(mask_reads == 3);
}

struct Case {   // (an ordinary program's draw into one RGBA8 target with D24S8, every dynamic state)
    uint64_t key = 0x0123456789ABCDEF, variant = 0xFEDCBA9876543210;
    bool mesh = false, fallback = false, fragment = true;
    uint32_t loads = 0x0007;
    std::array<bool, 8> stores{true};
    std::array<uint8_t, 8> comps{0xF};
    std::array<uint32_t, 16> vattr{0x00000125, 0x00018225, 0x0802001D}, divisor{};
    int nvattr = 3;
    std::array<uint64_t, 8> blend{0x0000000C0CC89A08};
    uint32_t blend_en = 1, chmask = 0xFFFFFFFF, poly_mode = 2, depth_clamp = 0, a2c = 0;
    int n = 1;
    std::array<int, 8> formats{37};
    int depth = 129, samples = 1, topo = VK_PRIMITIVE_TOPOLOGY_TRIANGLE_LIST;
    bool eds3_blend = true, eds3_polygon = true, eds3_clamp = true, eds3_a2c = true;
};

static uint64_t ref_mix(uint64_t h, uint64_t v) { h ^= v + 0x9E3779B97F4A7C15ull + (h << 6) + (h >> 2); return h * 0xFF51AFD7ED558CCDull; }
static int ref_class(int t) { return t == 0 ? 0 : (t == 1 || t == 2 || t == 6 || t == 7) ? 1 : t == 10 ? 3 : 2; }
static uint64_t ref_mask(const Case& c, int i) {
    if (!c.fragment || i >= 8 || !c.stores[i]) return 0;
    return (c.chmask >> (4 * i)) & 0xF & (c.comps[i] ? c.comps[i] : 0xF);
}
static uint64_t ref_key(const Case& c) {
    if (c.n < 0 || c.n > 8) return 0;
    uint64_t key = ref_mix(ref_mix(c.key, c.variant), (uint64_t)ref_class(c.topo) << 8 | (uint64_t)c.samples);
    if (!c.mesh && !c.fallback) {
        for (int i = 0; i < 16; i++)
            if (c.loads >> i & 1) key = ref_mix(key, (uint64_t)c.vattr[i] << 8 | (i < c.nvattr ? 1 : 0));
        for (int i = 0; i < 16; i++) key = ref_mix(key, c.divisor[i]);
    }
    for (int i = 0; i < c.n; i++) {
        key = ref_mix(key, (uint64_t)c.formats[i]);
        if (!c.eds3_blend) key = ref_mix(key, c.blend_en >> i & 1 ? c.blend[i] : 0);
    }
    key = ref_mix(key, (uint64_t)c.depth);
    if (!c.eds3_blend) {
        uint64_t wm = 0;
        for (int i = 0; i < c.n; i++) wm |= ref_mask(c, i) << (4 * i);
        key = ref_mix(key, wm << 8 | c.blend_en);
    }
    if (!c.eds3_polygon) key = ref_mix(key, c.poly_mode);
    if (!c.eds3_clamp) key = ref_mix(key, c.depth_clamp);
    if (!c.eds3_a2c) key = ref_mix(key, c.a2c);
    return key;
}

static uint64_t header_key(const Case& c) {   // (draw_key.h's, from the inputs key_inputs is to read)
    KeyInputs k;
    k.prog = c.key, k.variant = c.variant, k.topo_class = ref_class(c.topo), k.samples = c.samples;
    k.vertex_input = !c.mesh && !c.fallback, k.loads = c.loads;
    for (int i = 0; i < 16; i++) k.vattr[i] = c.vattr[i], k.divisor[i] = c.divisor[i];
    for (int i = 0; i < 8; i++) k.color_format[i] = c.formats[i], k.blend[i] = c.blend[i];
    uint64_t wm = 0;
    if (!c.eds3_blend)
        for (int i = 0; i < std::max(0, std::min(c.n, 8)); i++) wm |= ref_mask(c, i) << (4 * i);
    k.nvattr = c.nvattr, k.n = c.n, k.depth_format = c.depth, k.blend_en = c.blend_en, k.write_masks = wm;
    k.poly_mode = c.poly_mode, k.depth_clamp = c.depth_clamp, k.a2c = c.a2c;
    k.eds3_blend = c.eds3_blend, k.eds3_polygon = c.eds3_polygon, k.eds3_clamp = c.eds3_clamp, k.eds3_a2c = c.eds3_a2c;
    return pipeline_key(k);
}

static uint64_t draw_key(const Case& c) {   // (vk_draw.cpp's, from a program, a state, targets and a device)
    Program p;
    p.key = c.key, p.variant = c.variant, p.mesh = c.mesh, p.fallback = c.fallback;
    if (c.mesh) p.stages.push_back(Stage{VK_SHADER_STAGE_MESH_BIT_EXT, {}});
    if (c.fallback) p.stages.push_back(Stage{VK_SHADER_STAGE_COMPUTE_BIT, {}});
    Stage v;
    v.info.loads.mask = c.loads;   // (a mesh program has none in the game: the key must not read it)
    p.stages.push_back(v);
    if (c.fragment) {
        Stage f{VK_SHADER_STAGE_FRAGMENT_BIT, {}};
        f.info.stores_frag_color = c.stores, f.info.frag_color_components = c.comps;
        p.stages.push_back(f);
    }
    NvnState s;
    for (int i = 0; i < 16; i++) s.vattr[i] = c.vattr[i], s.vstream[i].divisor = c.divisor[i], s.vstream[i].stride = 16;
    std::memcpy(s.blend, c.blend.data(), sizeof s.blend);
    s.nvattr = c.nvattr, s.color.blend_en = c.blend_en, s.chmask.mask = c.chmask, s.poly.mode = c.poly_mode;
    s.depth_clamp = c.depth_clamp, s.ms.a2c = (uint8_t)c.a2c;
    Targets at;
    for (int i = 0; i < 8; i++) at.color_format[i] = (VkFormat)c.formats[i];
    at.n = c.n, at.depth_format = (VkFormat)c.depth, at.samples = (VkSampleCountFlagBits)c.samples;
    dev.eds3_blend = c.eds3_blend, dev.eds3_polygon = c.eds3_polygon, dev.eds3_clamp = c.eds3_clamp, dev.eds3_a2c = c.eds3_a2c;
    return pipeline_key(p, s, at, (VkPrimitiveTopology)c.topo);
}

static std::vector<std::pair<Case, uint64_t>> pinned() {
    std::vector<std::pair<Case, uint64_t>> out;
    out.push_back({Case{}, 0x37F544B111B166C4});
    Case c;
    c.eds3_blend = c.eds3_polygon = c.eds3_clamp = c.eds3_a2c = false, c.depth_clamp = 1, c.a2c = 1, c.chmask = 0xFFFFFF7F;
    out.push_back({c, 0x71016158448EB905});
    c = Case{};
    c.mesh = true, c.n = 3, c.formats = {97, 37, 122}, c.stores = {true, true, true}, c.comps = {0xF, 0x7, 0}, c.depth = 126, c.samples = 4;
    c.eds3_blend = false, c.blend_en = 5, c.blend = {0x11, 0x22, 0x33};
    out.push_back({c, 0xDF1809A5234809DC});
    c = Case{};
    c.n = 0, c.formats = {}, c.depth = 130, c.topo = VK_PRIMITIVE_TOPOLOGY_LINE_STRIP, c.divisor = {0, 1};
    out.push_back({c, 0x86829E887C91ADE7});
    return out;
}

static std::vector<Case> made_up() {   // (every branch of the key, many times, from a fixed seed)
    std::mt19937_64 r(1340);
    auto pick = [&](std::initializer_list<uint64_t> l) { return *(l.begin() + r() % l.size()); };
    auto chance = [&](double p) { return (r() % 1000) < p * 1000; };
    std::vector<Case> out;
    for (int i = 0; i < 160; i++) {
        Case c;
        const int kind = (int)(r() % 4);
        c.key = r(), c.variant = r(), c.mesh = kind == 2, c.fallback = kind == 3, c.fragment = chance(0.9), c.loads = r() & 0xFFFF;
        for (int k = 0; k < 8; k++) c.stores[k] = chance(0.7), c.comps[k] = (uint8_t)pick({0, 0xF, 0x7, 0x1, 0x8, 0x10, 0xF3});
        for (int k = 0; k < 16; k++) c.vattr[k] = (uint32_t)r(), c.divisor[k] = (uint32_t)pick({0, 0, 1, 2, 0xFFFFFFFF});
        c.nvattr = (int)(r() % 17), c.n = (int)pick({0, 1, 1, 2, 3, 4, 8});
        for (int k = 0; k < 8; k++)
            c.blend[k] = r() & ((1ull << 37) - 1), c.formats[k] = k < c.n ? (int)pick({0, 9, 37, 43, 44, 50, 64, 97, 109, 122}) : 0;
        c.blend_en = r() & 0xFF, c.chmask = (uint32_t)r(), c.poly_mode = r() % 4, c.depth_clamp = r() % 2, c.a2c = (uint32_t)pick({0, 1, 1, 0xFF});
        c.depth = (int)pick({0, 124, 126, 129, 130}), c.samples = (int)pick({1, 1, 4, 8}), c.topo = (int)(r() % 11);
        c.eds3_blend = chance(0.5), c.eds3_polygon = chance(0.5), c.eds3_clamp = chance(0.5), c.eds3_a2c = chance(0.5);
        if (i < 4) c.eds3_blend = c.eds3_polygon = c.eds3_clamp = c.eds3_a2c = i % 2 == 0;   // (the devices at the two ends)
        out.push_back(c);
    }
    return out;
}

TEST_CASE("the keys on players' disks: restated, from draw_key.h alone and from a draw") {
    CHECK(mix(0, 0) == 0x2E72B4654E79D8D1);
    CHECK(mix(1, 2) == 0x02305A38913298DE);
    CHECK(mix(0x0123456789ABCDEF, 0xFEDCBA9876543210) == 0x1DD0346BF10E3683);
    std::vector<Case> cases;
    for (const auto& [c, want] : pinned()) {
        CHECK(ref_key(c) == want);
        cases.push_back(c);
    }
    for (const Case& c : made_up()) cases.push_back(c);
    for (size_t i = 0; i < cases.size(); i++) {
        CAPTURE(i);
        const uint64_t want = ref_key(cases[i]);
        CHECK(header_key(cases[i]) == want);
        CHECK(draw_key(cases[i]) == want);
    }
    KeyInputs k;
    for (int n : {9, -1}) {
        k.n = n;
        CHECK(pipeline_key(k) == 0);
    }   // (more colour targets than a pipeline has, or fewer than none)
    Case c;
    for (int n : {9, -1}) {
        c.n = n;
        CHECK(draw_key(c) == 0);
    }
}

TEST_CASE("the NVN to Vulkan maps that moved with the key") {
    for (int prim = -1; prim <= 16; ++prim) {
        VkPrimitiveTopology expected = VK_PRIMITIVE_TOPOLOGY_MAX_ENUM;
        VkPrimitiveTopology actual = expected;
        const bool ok = topology(prim, expected);
#ifdef LS_NVN_PARITY
        const int mapped = hos_nvn_replay_topology[std::min((uint32_t)prim, 15u)];
#else
        const int mapped = -2;
#endif
        CHECK(draw_topology(prim, mapped, actual) == ok);
        CHECK(actual == expected);
    }
    VkPrimitiveTopology t = VK_PRIMITIVE_TOPOLOGY_MAX_ENUM;
    const std::pair<int, VkPrimitiveTopology> topologies[] = {
        {NVN_DRAW_PRIMITIVE_POINTS, VK_PRIMITIVE_TOPOLOGY_POINT_LIST}, {NVN_DRAW_PRIMITIVE_TRIANGLES, VK_PRIMITIVE_TOPOLOGY_TRIANGLE_LIST},
        {NVN_DRAW_PRIMITIVE_TRIANGLE_STRIP, VK_PRIMITIVE_TOPOLOGY_TRIANGLE_STRIP}, {NVN_DRAW_PRIMITIVE_POLYGON, VK_PRIMITIVE_TOPOLOGY_TRIANGLE_FAN},
        {NVN_DRAW_PRIMITIVE_QUADS, VK_PRIMITIVE_TOPOLOGY_TRIANGLE_LIST}, {NVN_DRAW_PRIMITIVE_PATCHES, VK_PRIMITIVE_TOPOLOGY_PATCH_LIST},
        {NVN_DRAW_PRIMITIVE_LINE_STRIP_ADJACENCY, VK_PRIMITIVE_TOPOLOGY_LINE_STRIP_WITH_ADJACENCY}};
    for (const auto& [nvn, vk] : topologies) CHECK((topology(nvn, t) && t == vk));
    t = VK_PRIMITIVE_TOPOLOGY_MAX_ENUM;
    CHECK((!topology(NVN_DRAW_PRIMITIVE_LINE_LOOP, t) && !topology(NVN_DRAW_PRIMITIVE_QUAD_STRIP, t)));
    CHECK((!topology(-1, t) && !topology(1000, t) && t == VK_PRIMITIVE_TOPOLOGY_MAX_ENUM));
    CHECK((topology_class(VK_PRIMITIVE_TOPOLOGY_POINT_LIST) == 0 && topology_class(VK_PRIMITIVE_TOPOLOGY_LINE_STRIP) == 1));
    CHECK((topology_class(VK_PRIMITIVE_TOPOLOGY_TRIANGLE_FAN) == 2 && topology_class(VK_PRIMITIVE_TOPOLOGY_PATCH_LIST) == 3));
    CHECK((blend_factor(NVN_BLEND_FUNC_ZERO) == VK_BLEND_FACTOR_ZERO && blend_factor(NVN_BLEND_FUNC_ONE) == VK_BLEND_FACTOR_ONE));
    CHECK(blend_factor(NVN_BLEND_FUNC_SRC_ALPHA) == VK_BLEND_FACTOR_SRC_ALPHA);
    CHECK(blend_factor(NVN_BLEND_FUNC_ONE_MINUS_SRC_ALPHA) == VK_BLEND_FACTOR_ONE_MINUS_SRC_ALPHA);
    CHECK(blend_factor(NVN_BLEND_FUNC_ONE_MINUS_SRC1_ALPHA) == VK_BLEND_FACTOR_ONE_MINUS_SRC1_ALPHA);
    CHECK((blend_factor(0) == VK_BLEND_FACTOR_ONE && blend_factor(0x7F) == VK_BLEND_FACTOR_ONE));
    CHECK((blend_op(NVN_BLEND_EQUATION_SUB) == VK_BLEND_OP_SUBTRACT && blend_op(NVN_BLEND_EQUATION_MAX) == VK_BLEND_OP_MAX));
    CHECK((blend_op(NVN_BLEND_EQUATION_REVERSE_SUB) == VK_BLEND_OP_REVERSE_SUBTRACT && blend_op(NVN_BLEND_EQUATION_MIN) == VK_BLEND_OP_MIN));
    CHECK((blend_op(0) == VK_BLEND_OP_ADD && blend_op(7) == VK_BLEND_OP_ADD));
    const std::pair<int, VkFormat> formats[] = {{0x01, VK_FORMAT_R8_UNORM}, {0x04, VK_FORMAT_R8_SINT}, {0x05, VK_FORMAT_R16_SFLOAT},
        {0x0A, VK_FORMAT_R32_SFLOAT}, {0x16, VK_FORMAT_R32G32_SFLOAT}, {0x22, VK_FORMAT_R32G32B32_SFLOAT}, {0x25, VK_FORMAT_R8G8B8A8_UNORM},
        {0x30, VK_FORMAT_R32G32B32A32_SINT}, {0x51, VK_FORMAT_R8_UINT}, {0x52, VK_FORMAT_R8_SINT}, {0x67, VK_FORMAT_R32G32B32A32_UINT},
        {0x68, VK_FORMAT_R32G32B32A32_SINT}, {NVN_FORMAT_RGB10A2, VK_FORMAT_A2B10G10R10_UNORM_PACK32}, {NVN_FORMAT_BGRA8, VK_FORMAT_B8G8R8A8_UNORM},
        {0, VK_FORMAT_UNDEFINED}};
    for (const auto& [nvn, vk] : formats) CHECK(vertex_format(nvn) == vk);
    CHECK((compare_op(1) == VK_COMPARE_OP_NEVER && compare_op(8) == VK_COMPARE_OP_ALWAYS && compare_op(4) == VK_COMPARE_OP_LESS_OR_EQUAL));
    CHECK((compare_op(0) == VK_COMPARE_OP_ALWAYS && compare_op(9) == VK_COMPARE_OP_ALWAYS));
    CHECK((stencil_op(1) == VK_STENCIL_OP_KEEP && stencil_op(8) == VK_STENCIL_OP_DECREMENT_AND_WRAP));
    CHECK((stencil_op(0) == VK_STENCIL_OP_KEEP && stencil_op(9) == VK_STENCIL_OP_KEEP));
}

TEST_CASE("draw_key.h is the one place of the arithmetic") {
    const std::string draw = read_repo_file("gpu/vk/vk_draw.cpp"), key_h = read_repo_file("gpu/vk/draw_key.h");
    for (const char* fn : {"uint64_t mix(uint64_t h, uint64_t v) {", "uint64_t pipeline_key(const KeyInputs& k) {"})
        CHECK_MESSAGE((!src_has(draw, fn) && src_count(key_h, fn) == 1), fn);
    const std::string wrapper = src_block(draw, "uint64_t pipeline_key(const Program& p, const NvnState& s, const Targets& at, VkPrimitiveTopology topo) {");
    CHECK((src_has(wrapper, "return pipeline_key(key_inputs(p, s, at, topo));") && !src_has(wrapper, "mix(")));
    CHECK(!src_has(src_block(draw, "KeyInputs key_inputs("), "mix("));
}
