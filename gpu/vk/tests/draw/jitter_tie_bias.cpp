// The see-through effects the game lays on a surface (the Master Sword cutscene's light wall, LESS_OR_EQUAL, blended, no
// depth write or bias) win the depth test at every jitter step: jitter_tie_bias.h's rule, tie_bias_wanted (vk_draw.cpp,
// cut) over each condition, and (TIE_REPLAY) dynamic_state's bias lines with the scene camera's published key over draws
// and frames. RX_VK_JITTER_TIE_BIAS is read once: its off side runs in a process of its own.
#include "self_run.h"
#include "std_all.h"
#include "gpu/vk/draw_key.h"
#include "gpu/vk/compat/longshot_env.h"
#include "gpu/vk/jitter_tie_bias.h"
#include "gpu/vk/vk_state.h"
namespace mkwvk {
#ifdef LS_NVN_PARITY
extern "C" const nvn_draw_maps hos_nvn_replay_draw_maps_v2;
const nvn_draw_maps* transfer_draw_maps() { return &hos_nvn_replay_draw_maps_v2; }
#else
const nvn_draw_maps* transfer_draw_maps() { return nullptr; }
#endif
#include "cut/draw_maps.inc"
struct Texture { uint32_t id = 7; };
struct Targets {
    int n = 1;
    VkFormat color_format[8] = {VK_FORMAT_B10G11R11_UFLOAT_PACK32};
    Texture* depth = nullptr;
    VkFormat depth_format = VK_FORMAT_D32_SFLOAT;
    uint32_t depth_level = 0, depth_layer = 0, width = 3840, height = 2160;
};
struct Program { uint64_t key = 0x123; };
uint32_t write_mask = 0xf;
unsigned mask_reads;
uint32_t target_write_mask(uint64_t signature, const NvnState&, int) { ++mask_reads; return (uint32_t)signature; }
struct { bool no_depth = false; } switches;
decltype(switches)& sw() { return switches; }
bool depth_aspect(VkFormat) { return true; }
namespace program_hooks {
struct Targets { uint32_t colors = 0; bool depth = false; uint32_t width = 0, height = 0; };
struct Bias { float constant, clamp, slope; bool on; };
struct Table {
    bool pipelines_by_program = false, matches = false;
    uint64_t generation = 0;
    bool bias(uint64_t, const Targets&, Bias& b) const { return matches && (b.on = true); }
};
}  // namespace program_hooks
#ifdef TIE_REPLAY
enum { FC_DYN_FAST, FC_DYN_FULL, FC_DYN_CALLS };
#define FINE_N(c, n) ((void)0)
#define FINE_X(c, n) ((void)0)
uint64_t frame_no = 100;
uint64_t texture_frame_no() { return frame_no; }
struct Camera { bool valid = false; const Texture* depth = nullptr; uint64_t frame = 0; float jitter[2] = {0, 0}; float projection[16]{}; };
MkwVkJitter engine{};   // (what the chain hands out: 0 with Upscaler Off)
struct State { std::mutex mu; Camera cam; uint64_t cam_takes = 0, tie_seen = 0; std::atomic<uint64_t> jittered_scene{0}; } chain;
State& st() { return chain; }
MkwVkJitter temporal_jitter_sample() { return engine; }
#include "cut/tie_camera.inc"
namespace fsr3_inputs {   // (FSR 3.1's own inputs: no camera here)
State own;
State& st() { return own; }
MkwVkJitter jitter_sample() { return {}; }
#include "cut/tie_camera_fsr3.inc"
}  // namespace fsr3_inputs
#else
bool chain_jittered = true, fsr3_jittered = false;
bool temporal_scene_depth_jittered(const Texture* d) { return d && chain_jittered; }
namespace fsr3_inputs { bool scene_depth_jittered(const Texture* d) { return d && fsr3_jittered; } }
#endif
#ifdef TIE_REPLAY
#include "cut/tie_fns_replay.inc"
#else
#include "cut/tie_fns.inc"
#endif
#ifdef TIE_REPLAY
#include "cut/tie_dyn_types.inc"
#ifdef LS_NVN_PARITY
extern "C" nvn_dynamic_fn hos_nvn_replay_dynamic;
extern "C" nvn_raster_values_fn hos_nvn_replay_raster_values;
nvn_dynamic_fn* transfer_dynamic() { return hos_nvn_replay_dynamic; }
nvn_raster_values_fn* transfer_raster_values() { return hos_nvn_replay_raster_values; }
#else
nvn_dynamic_fn* transfer_dynamic() { return nullptr; }
nvn_raster_values_fn* transfer_raster_values() { return nullptr; }
#endif
#include "cut/dyn_probe.inc"
struct CmdBound { DynState dyn{}; bool dyn_valid = false; DynFast dyn_fast; } cb;
struct { uint32_t wm_or = 0, wm_n = 0; } ps;
bool dumping = false;
bool dump_on() { return dumping; }
unsigned rebuilt = 0;
int bias_calls = 0;
float bias_set[3] = {0, 0, 0};
VkBool32 enable_set = 0;
void vkCmdSetDepthBias(int, float c, float k, float sl) { bias_calls++, bias_set[0] = c, bias_set[1] = k, bias_set[2] = sl; }
void vkCmdSetDepthBiasEnable(int, VkBool32 v) { enable_set = v; }
void draw(const NvnState& s, const Targets& at, const program_hooks::Table* hooks = nullptr) {
    const int cmd = 1;
    const Program p;
    nvn_dynamic_key next;
    uint8_t db[kDynBytes] = {};
    const auto topo = VK_PRIMITIVE_TOPOLOGY_TRIANGLE_LIST;
    const bool mesh = false;
    const uint64_t wm_sig = write_mask;
    const bool pipeline_hooks = hooks != nullptr;
    const uint64_t hooks_gen = hooks ? hooks->generation : 0;
#include "cut/tie_state_head.inc"
    ++rebuilt;
    DynState d;
#include "cut/tie_state_tail.inc"
}
#endif
}  // namespace mkwvk
using namespace mkwvk;
[[maybe_unused]] static Texture scene_depth{7}, other_depth{8};
static NvnState wall() {   // (alpha-blended, LESS_OR_EQUAL (NVN 4), depth test on, no write, no offset)
    NvnState s;
    s.ds.dt = 1, s.ds.dw = 0, s.ds.df = 4;
    s.color.blend_en = 1;
    s.blend[0] = {0, NVN_BLEND_FUNC_SRC_ALPHA, NVN_BLEND_FUNC_ONE_MINUS_SRC_ALPHA, NVN_BLEND_FUNC_ONE,
                  NVN_BLEND_FUNC_ZERO, NVN_BLEND_EQUATION_ADD, NVN_BLEND_EQUATION_ADD};
    return s;
}
#define NEED(x) do { if (!(x)) { std::fprintf(stderr, "FAIL line %d: %s\n", __LINE__, #x); return 1; } } while (0)
#ifdef TIE_REPLAY
static float wide = 0.0f;
// (a frame: the scene camera taken on scene_depth, a projection with the offset it carries; then that draw publishes)
static void frame(float p02, float p12, uint32_t level = 0, uint32_t layer = 0, float ratio = 16.0f / 9.0f) {
    frame_no++;
    chain.cam = {true, &scene_depth, frame_no, {-p02, -p12}, {}};
    float* p = chain.cam.projection;
    p[0] = 1.0f, p[5] = ratio, p[2] = p02, p[6] = p12, p[10] = -1.0f, p[11] = -0.2f, p[14] = -1.0f;
    chain.cam_takes++;
    temporal_note_tie_scene(&scene_depth, level, layer, wide);
}
static float host(int axis, unsigned f) {   // (the host's own jitter for phase f)
    float px[2];
    dlss_jitter_pixels(f, (int)engine.phases, px);
    return 2.0f * px[axis] / (float)(axis ? engine.height : engine.width);
}
static bool biased() { return enable_set == 1 && bias_set[0] == -5.0f && bias_set[1] == 0.0f && bias_set[2] == -0.5f; }
static int run_case(const char* c) {
    engine = {1920, 1080, 8};   // (DLSS Quality at 4K)
    Targets at, other;
    at.depth = &scene_depth, other.depth = &other_depth;
    frame(host(0, 3), host(1, 3));
    draw(wall(), at);
    if (!std::strcmp(c, "off")) {
        NEED(!biased() && bias_set[0] == 0.0f && enable_set == 0);
        return 0;
    }
    NEED(biased());
    const int n = bias_calls;
    draw(wall(), at);
    NEED(biased() && bias_calls == n);   // (the fast path keeps it)
    draw(wall(), other);
    NEED(!biased());                     // (another depth: taken back)
    draw(wall(), at);
    NEED(biased());
    struct Step { float x, y; uint32_t layer; float ratio, wide; bool want; };
    const Step steps[] = {
        {host(0, 5) + 0.25f, host(1, 5), 0, 16.0f / 9, 0, false},   // (a mod's lens shift plus the jitter)
        {0.003f, -0.002f, 0, 16.0f / 9, 0, false},                  // (the game's own offset)
        {host(0, 2), host(1, 6), 0, 16.0f / 9, 0, false},           // (x of one phase, y of another)
        {host(0, 6), host(1, 6), 0, 16.0f / 9, 0, true},
    };
    for (const Step& s : steps) {
        frame(s.x, s.y, 0, s.layer, s.ratio);
        draw(wall(), at);
        NEED(biased() == s.want);
    }
    temporal_note_tie_scene(&scene_depth, 0, 1, wide);   // (a layer-1 draw that did not take the camera: the key stays)
    draw(wall(), at);
    NEED(biased());
    frame(host(0, 6), host(1, 6), 0, 1);
    draw(wall(), at);
    NEED(!biased());                     // (the scene taken on layer 1: none on layer 0)
    temporal_note_tie_scene(&scene_depth, 0, 0, wide);
    draw(wall(), at);
    NEED(!biased());
    frame(host(0, 2), host(1, 2), 0, 0, 21.0f / 9.0f);
    draw(wall(), at);
    NEED(!biased());                     // (a 21:9 view the hook leaves alone at 16:9)
    wide = 21.0f / 9.0f;
    frame(host(0, 2), host(1, 2), 0, 0, 21.0f / 9.0f);
    draw(wall(), at);
    NEED(biased());                      // (with the host's wide ratio 21:9)
    wide = 0.0f;
    frame(host(0, 1), host(1, 1));
    engine = {};
    frame(host(0, 1), host(1, 1));
    draw(wall(), at);
    NEED(!biased());                     // (Upscaler Off)
    engine = {1920, 1080, 8};
    frame(host(0, 4), host(1, 4));
    draw(wall(), at);
    NEED(biased());
    frame_no++;                          // (a new frame before its camera is taken)
    draw(wall(), at);
    NEED(!biased());
    return 0;
}

TEST_CASE("dynamic_state's bias over consecutive draws and frames, the switch on and off") {
    ScopedEnv on("RX_VK_JITTER_TIE_BIAS", nullptr);
    CHECK(run_self("on").status == 0);
    ScopedEnv off("RX_VK_JITTER_TIE_BIAS", "0");
    CHECK(run_self("off").status == 0);
}
TEST_CASE("a repeated draw rechecks the camera but retains the blend decision") {
    cb = {};
    switches.no_depth = false;
    rebuilt = mask_reads = 0;
    write_mask = 0xf;
    engine = {1920, 1080, 8};
    Targets at;
    at.depth = &scene_depth;
    auto s = wall();
    frame(host(0, 3), host(1, 3));
    for (int i = 0; i < 128; ++i) draw(s, at);
    CHECK(biased());
    CHECK(rebuilt == 1);
    std::printf("128 equal draws: %u blend mask reads, DynFast %zu bytes\n", mask_reads, sizeof(DynFast));
    CHECK(mask_reads == 1);

    // Numeric equality accepts opposite signs of zero, but rebuilding when the
    // scene changes must publish the actual floats supplied on that draw.
    s.blend_color[0] = -0.f;
    at.depth = &other_depth;
    draw(s, at);
    CHECK(!biased());
    CHECK(std::signbit(cb.dyn.blend[0]));
    at.depth = &scene_depth;
    draw(s, at);
    CHECK(biased());
    switches.no_depth = true;
    draw(s, at);
    CHECK(!biased());
    switches.no_depth = false;
    draw(s, at);
    CHECK(biased());
    CHECK(mask_reads == 1);

    // Each of these changes invalidates the stored NVN inputs.
    write_mask = 0;
    draw(s, at);
    CHECK(!biased());
    write_mask = 0xf;
    draw(s, at);
    CHECK(biased());
    s.blend[0].dst_rgb = s.blend[0].dst_a = NVN_BLEND_FUNC_ZERO;
    draw(s, at);
    CHECK(!biased());
    s.blend[0].eq_rgb = NVN_BLEND_EQUATION_MAX;
    draw(s, at);
    CHECK(biased());
    at.color_format[0] = VK_FORMAT_UNDEFINED;
    draw(s, at);
    CHECK(!biased());
    cb = {};
}

TEST_CASE("recording reset, capture and pipeline hooks force fresh dynamic state") {
    cb = {};
    rebuilt = 0;
    Targets at;
    auto s = wall();
    program_hooks::Table hooks{};
    hooks.generation = 1;
    draw(s, at, &hooks);
    draw(s, at, &hooks);
    CHECK(rebuilt == 1);
    ++hooks.generation;
    draw(s, at, &hooks);
    CHECK(rebuilt == 2);
    hooks.pipelines_by_program = true;
    draw(s, at, &hooks);
    draw(s, at, &hooks);
    CHECK(rebuilt == 4);
    hooks.pipelines_by_program = false;
    dumping = true;
    draw(s, at, &hooks);
    dumping = false;
    CHECK(rebuilt == 5);
    cb.dyn_valid = false;
    draw(s, at, &hooks);
    CHECK(rebuilt == 6);
}
#else
static bool ask(const NvnState& s, Targets at = {}, const program_hooks::Table* hooks = nullptr) {
    if (!at.depth) at.depth = &scene_depth;
    return tie_bias_wanted(tie_draw(s, at, write_mask, draw_maps()), at, Program{}, hooks, hooks != nullptr);
}
static int run_case(const char*) { return ask(wall()) ? 1 : 0; }   // (RX_VK_JITTER_TIE_BIAS=0: none)

TEST_CASE("tie_bias_wanted over the light wall's draw and each condition") {
    {
        ScopedEnv off("RX_VK_JITTER_TIE_BIAS", "0");
        CHECK(run_self("off").status == 0);
    }
    ScopedEnv on("RX_VK_JITTER_TIE_BIAS", nullptr);
    CHECK(ask(wall()));
    chain_jittered = false;
    CHECK(!ask(wall()));          // (no jittered scene camera)
    fsr3_jittered = true;
    CHECK(ask(wall()));           // (FSR 3.1's own camera)
    fsr3_jittered = false, chain_jittered = true;
    NvnState s = wall();
    s.ds.df = 2; CHECK(!ask(s));  // (LESS)
    s.ds.df = 7; CHECK(!ask(s));  // (GREATER_OR_EQUAL)
    s = wall(), s.ds.dw = 1; CHECK(!ask(s));
    s = wall(), s.ds.dt = 0; CHECK(!ask(s));
    s = wall(), s.poly.offset_en = 1; CHECK(!ask(s));
    program_hooks::Table hook;
    hook.matches = true; CHECK(!ask(wall(), {}, &hook));   // (a mod's bias override)
    hook.matches = false; CHECK(ask(wall(), {}, &hook));
    s = wall(), s.color.blend_en = 0; CHECK(!ask(s));
    s = wall(), s.blend[0].src_rgb = NVN_BLEND_FUNC_ONE, s.blend[0].dst_rgb = NVN_BLEND_FUNC_ZERO;
    CHECK(!ask(s));                                         // (ONE, ZERO: does not read what is under it)
    s.blend[0].eq_rgb = NVN_BLEND_EQUATION_MAX; CHECK(ask(s));
    s = wall(), s.blend[0].src_rgb = NVN_BLEND_FUNC_DST_COLOR, s.blend[0].dst_rgb = NVN_BLEND_FUNC_ZERO;
    CHECK(ask(s));                                          // (a multiply)
    s = wall(), s.blend[0].src_rgb = NVN_BLEND_FUNC_ONE, s.blend[0].dst_rgb = NVN_BLEND_FUNC_ZERO;
    s.blend[0].src_a = NVN_BLEND_FUNC_SRC_ALPHA_SATURATE; CHECK(!ask(s));   // (1 for the alpha)
    s.blend[0].dst_a = NVN_BLEND_FUNC_ONE; CHECK(ask(s));
    write_mask = 0x7; CHECK(!ask(s));                       // (the alpha not written)
    s = wall(), write_mask = 0; CHECK(!ask(s));
    write_mask = 0xf;
    Targets at;
    at.depth = &scene_depth, at.depth_layer = 1; CHECK(!ask(wall(), at));
    at.depth_layer = 0, at.depth_level = 1; CHECK(!ask(wall(), at));
    switches.no_depth = true; CHECK(!ask(wall()));
}

TEST_CASE("the rule: each condition, the bias it applies, the published key") {
    namespace jt = mkwvk::jitter_tie;
    jt::Draw w;
    w.switch_on = w.scene_jittered = w.tests = w.reads_destination = w.ties_win = true, w.writes = w.own_bias = false;
    CHECK(jt::wanted(w));
    float b[3] = {0, 0, 0}, g[3] = {-2.0f, 0.0f, -1.0f};
    bool on = false, g_on = true;
    jt::apply(true, b, on);
    CHECK((on && b[0] == -5.0f && b[1] == 0.0f && b[2] == -0.5f));
    jt::apply(false, g, g_on);
    CHECK((g_on && g[0] == -2.0f && g[2] == -1.0f));
    for (bool jt::Draw::*f : {&jt::Draw::switch_on, &jt::Draw::scene_jittered, &jt::Draw::tests, &jt::Draw::reads_destination,
                              &jt::Draw::ties_win}) {
        jt::Draw d = w;
        d.*f = false;
        CHECK(!jt::wanted(d));
    }
    for (bool jt::Draw::*f : {&jt::Draw::writes, &jt::Draw::own_bias}) {
        jt::Draw d = w;
        d.*f = true;
        CHECK(!jt::wanted(d));
    }
    CHECK((jt::scene_key(1, 0) != 0 && jt::scene_key(7, 42) == jt::scene_key(7, 42)));
    CHECK((jt::scene_key(7, 42) != jt::scene_key(8, 42) && jt::scene_key(7, 42) != jt::scene_key(7, 43)));
}
#endif
LS_SELF_MAIN(run_case)
