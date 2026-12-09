"""The see-through effects the game lays on a surface win the depth test at every camera jitter step (gpu/vk/jitter_tie_bias.h,
vk_draw.cpp tie_bias_wanted and dynamic_state).

The light wall in the Master Sword cutscene stands on the platform's rim with no depth bias of its own: blended over what is
there, testing the scene's depth LESS_OR_EQUAL, not writing it. Without the temporal upscalers' camera jitter, which of the
two equal depths wins never changes. With it the winner flips every frame and the wall's foot goes dark in flashes, with
every temporal upscaler and never with Upscaler Off. Its LESS_OR_EQUAL is the game asking to win such a tie: while the
scene's camera carries a jitter it gets the game's own decal bias (constant -5, slope -0.5). A draw with a bias of its own
(the game's or a mod's), one that writes depth, does not read what is under it, tests anything else or draws on another
depth, and every draw while no jitter is on, keeps what the game set. RX_VK_JITTER_TIE_BIAS=0 turns it off.

Three parts:
- the rule (C++, tests/test_jitter_tie_bias.cpp): every condition, the switch's included;
- dynamic_state's own lines (C++, cut out of vk_draw.cpp: its fast path, the game's bias, the tie bias, the bias commands
  and what it remembers) run over consecutive draws with stand-ins for the Vulkan calls: the bias the command buffer gets
  follows each draw's decision, also when the next draw's packed state is the same (the fast path compares the decision);
- the glue (Python, by the source): tie_bias_wanted asks what the rule needs before the fast path, the scene's camera for
  its jitter at level 0 layer 0 (the chain's and FSR 3.1's own), a mod's bias override as the draw's own; the switch's row.
No game or GPU required.

python -I -B tests/test_jitter_tie_bias.py [--cxx g++]
"""
import argparse
import os
import subprocess
import sys
import tempfile
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent))   # (tests/srccut.py: python -I leaves this folder off the path)
from srccut import block   # noqa: E402

RUN_ALL_ARGS = ["--cxx", "{cxx}", "--headers", "{vulkan_headers}"]   # (draw_key.h includes Vulkan's)

ROOT = Path(__file__).resolve().parents[1]
VK = ROOT / "gpu" / "vk"


def cut(text, start, end, after=0):
    """text from the line that starts with start up to and including the first line after it that starts with end"""
    i = text.index(start, after)
    lines = text[i:].split("\n")
    for n, line in enumerate(lines[1:], 1):
        if line.startswith(end):
            return "\n".join(lines[:n + 1]) + "\n"
    raise SystemExit("no line starting %r after %r" % (end, start))


def check_glue(draw):
    state = block(draw, "void dynamic_state(VkCommandBuffer cmd")
    decide = "const bool tie = tie_bias_wanted(s, at, p, hooks, pipeline_hooks);"
    if decide not in state or not state.index(decide) < state.index("if (!dump_on() && !(pipeline_hooks"):
        raise SystemExit("dynamic_state must decide the tie bias before its fast path")
    # (each scene camera publishes the answer in one atomic store when it is taken, only with a jitter on it; a draw reads it
    # in one load, no lock: the chain's and FSR 3.1's own inputs')
    publish = "s.jittered_scene.store(jittered ? jitter_tie::scene_key(now, depth->id) : 0, std::memory_order_release);"
    # (an offset on the camera while an engine hands out a jitter: not an off-centre projection of the game's own)
    guards = {"vk_temporal.cpp": "&& temporal_jitter_sample().width != 0;", "vk_fsr3_inputs.cpp": "&& jitter_sample().width != 0;"}
    read = "st().jittered_scene.load(std::memory_order_acquire) == jitter_tie::scene_key(texture_frame_no(), depth->id)"
    for path, name in ((VK / "vk_temporal.cpp", "bool temporal_scene_depth_jittered("),
                       (VK / "vk_fsr3_inputs.cpp", "bool scene_depth_jittered(")):
        text = path.read_text(encoding="utf-8")
        body = block(text, name)
        if read not in body or "lock" in body:
            raise SystemExit("%s: %s does not read the published key without a lock" % (path.name, name))
        if text.count(publish) != 1 or not text.index("k.jitter[0] = -c[0x78 / 4]") < text.index(publish):
            raise SystemExit("%s: the scene camera does not publish its key after its jitter is read" % path.name)
        if guards[path.name] not in text[text.index("k.jitter[0] = -c[0x78 / 4]"):text.index(publish)]:
            raise SystemExit("%s: the key is published without an engine's jitter running" % path.name)
    switches = (VK / "switches.def").read_text(encoding="utf-8")
    if "SW(RX_VK_JITTER_TIE_BIAS, kill, bool," not in switches:
        raise SystemExit("switches.def has no row for RX_VK_JITTER_TIE_BIAS")


def fixture(draw):
    """dynamic_state's own lines for the bias, with stand-ins for what they call"""
    state = block(draw, "void dynamic_state(VkCommandBuffer cmd")
    macro = next(line for line in draw.splitlines() if line.startswith("#define DYN_CHANGED"))
    dynfast = cut(draw, "constexpr int kDynF", "};")
    fast = cut(state, "    if (!dump_on() && !(pipeline_hooks", "    }")
    game = cut(state, "    d.bias[0] = s.poly_offset[1]", "    d.bias_en = s.poly.offset_en != 0;")
    tie = cut(state, "        if (tie) {", "        }")
    commands = cut(state, "    if (DYN_CHANGED(bias)) vkCmdSetDepthBias(", "    if (DYN_CHANGED(bias_en))")
    remember = cut(state, "    cb.dyn = d;", "    ps.wm_or |= cb.dyn_fast.wm0")
    if "cb.dyn_fast.tie" not in remember:
        raise SystemExit("dynamic_state does not remember the tie decision for its fast path")
    return r'''#include <cstdint>
#include <cstdio>
#include <cstdlib>
#include <cstring>
#include "jitter_tie_bias.h"
namespace jitter_tie = mkwvk::jitter_tie;
typedef uint32_t VkBool32;
typedef uint32_t VkColorComponentFlags;
#define VK_TRUE 1u
#define VK_FALSE 0u
enum { FC_DYN_FAST, FC_DYN_FULL, FC_DYN_CALLS };
#define FINE_N(c, n) ((void)0)
#define FINE_X(c, n) ((void)0)
struct DynState { float bias[3]; VkBool32 bias_en; int n; VkColorComponentFlags wm[8]; };
''' + dynfast + r'''
struct CmdBound { DynState dyn{}; bool dyn_valid = false; DynFast dyn_fast; } cb;
struct { uint32_t wm_or = 0, wm_n = 0; } ps;
struct Hooks { bool pipelines_by_program = false; uint64_t generation = 0; };
bool dump_on() { return false; }
bool dyn_same(const float* f, int nf, const uint32_t* u, int nu, const uint8_t* r, int nr, const float* cf, const uint32_t* cu,
              const uint8_t* cr) {
    return !std::memcmp(f, cf, sizeof(float) * nf) && !std::memcmp(u, cu, sizeof(uint32_t) * nu) && !std::memcmp(r, cr, nr);
}
int bias_calls = 0, enable_calls = 0;
float bias_set[3] = {0, 0, 0};
VkBool32 enable_set = 0;
void vkCmdSetDepthBias(int, float c, float k, float sl) { bias_calls++, bias_set[0] = c, bias_set[1] = k, bias_set[2] = sl; }
void vkCmdSetDepthBiasEnable(int, VkBool32 v) { enable_calls++, enable_set = v; }
''' + macro + r'''
struct Poly { uint32_t offset_en; };
struct Nvn { float poly_offset[3]; Poly poly; };
// (one draw with the same packed state each time: only the tie decision and the game's own bias change)
void draw(bool tie, bool game_bias = false) {
    const int cmd = 1;
    float df[kDynF] = {};
    uint32_t du[kDynU] = {};
    uint8_t db[160] = {};
    const int nb = 16;
    Nvn s{{game_bias ? -0.5f : 0.0f, game_bias ? -5.0f : 0.0f, 0.0f}, {game_bias ? 1u : 0u}};
    const Hooks* hooks = nullptr;
    const bool pipeline_hooks = false;
    const uint64_t hooks_gen = 0;
    (void)hooks;
''' + fast + r'''
    DynState d;
    std::memset(&d, 0, sizeof d);
''' + game + tie + commands + remember + r'''
}
#define CHECK(x) do { if (!(x)) { std::fprintf(stderr, "FAIL line %d: %s\n", __LINE__, #x); std::exit(1); } } while (0)
int main() {
    draw(true);   // (the light wall's draw: the tie bias set)
    CHECK(enable_set == 1 && bias_set[0] == -5.0f && bias_set[1] == 0.0f && bias_set[2] == -0.5f);
    const int b = bias_calls, e = enable_calls;
    draw(true);   // (the same again: the fast path, nothing set)
    CHECK(bias_calls == b && enable_calls == e);
    draw(false);   // (the same packed state, no tie bias: an offscreen pass, or the jitter off: the bias taken back)
    CHECK(enable_set == 0 && bias_set[0] == 0.0f && bias_set[2] == 0.0f);
    const int b2 = bias_calls;
    draw(false);   // (the same again: the fast path)
    CHECK(bias_calls == b2);
    draw(true);   // (on the scene again: set again)
    CHECK(enable_set == 1 && bias_set[0] == -5.0f && bias_set[2] == -0.5f);
    draw(false, true);   // (a draw with the game's own bias: the game's, as it set it)
    CHECK(enable_set == 1 && bias_set[0] == -5.0f && bias_set[2] == -0.5f && bias_calls > b2);
    cb.dyn_valid = false;   // (a new command buffer: everything set anew)
    draw(true);
    CHECK(enable_set == 1 && bias_set[0] == -5.0f);
    std::puts("dynamic_state's bias over consecutive draws: ok");
}
'''


def decision(draw):
    """tie_bias_wanted and tie_reads_destination as vk_draw.cpp has them, with draw_key.h's own NVN-to-Vulkan mapping and
    longshot_env.h's own switch words; the game's state, the hooks and the scene cameras' published answer as stand-ins"""
    reads = block(draw, "bool tie_reads_destination(")
    wanted = block(draw, "bool tie_bias_wanted(")
    return r'''#include <cstdint>
#include <cstdio>
#include <cstdlib>
#include <cstring>
#include "draw_key.h"
#include "compat/longshot_env.h"
#include "jitter_tie_bias.h"
namespace mkwvk {
struct Texture { uint32_t id = 7; };
struct nvn_blend_st { uint8_t src_rgb, dst_rgb, eq_rgb, src_a, dst_a, eq_a; };
struct NvnState {
    struct { uint32_t dt, dw, df; } ds{};
    struct { uint32_t offset_en; } poly{};
    struct { uint32_t blend_en; } color{};
    nvn_blend_st blend[8]{};
};
struct Targets {
    int n = 1;
    VkFormat color_format[8] = {VK_FORMAT_B10G11R11_UFLOAT_PACK32};
    Texture* depth = nullptr;
    VkFormat depth_format = VK_FORMAT_D32_SFLOAT;
    uint32_t depth_level = 0, depth_layer = 0, width = 3840, height = 2160;
};
struct Program { uint64_t key = 0x123; };
uint32_t write_mask = 0xf;
uint32_t target_write_mask(const Program&, const NvnState&, int) { return write_mask; }
struct { bool no_depth = false; } switches;
decltype(switches)& sw() { return switches; }
bool depth_aspect(VkFormat) { return true; }
bool chain_jittered = true, fsr3_jittered = false;
bool temporal_scene_depth_jittered(const Texture* d) { return d && chain_jittered; }
namespace fsr3_inputs { bool scene_depth_jittered(const Texture* d) { return d && fsr3_jittered; } }
namespace program_hooks {
struct Targets { uint32_t colors = 0; bool depth = false; uint32_t width = 0, height = 0; };
struct Bias { float constant, clamp, slope; bool on; };
struct Table { bool matches = false; bool bias(uint64_t, const Targets&, Bias& b) const { if (matches) b.on = true; return matches; } };
}
''' + reads + "\n" + wanted + r'''
}
using namespace mkwvk;
#define CHECK(x) do { if (!(x)) { std::fprintf(stderr, "FAIL line %d: %s\n", __LINE__, #x); std::exit(1); } } while (0)
Texture scene_depth;
// (the light wall's draw: alpha-blended over what is there, LESS_OR_EQUAL (NVN 4), depth test on, no write, no offset)
NvnState wall() {
    NvnState s;
    s.ds.dt = 1, s.ds.dw = 0, s.ds.df = 4;
    s.color.blend_en = 1;
    s.blend[0] = {NVN_BLEND_FUNC_SRC_ALPHA, NVN_BLEND_FUNC_ONE_MINUS_SRC_ALPHA, NVN_BLEND_EQUATION_ADD,
                  NVN_BLEND_FUNC_ONE, NVN_BLEND_FUNC_ZERO, NVN_BLEND_EQUATION_ADD};
    return s;
}
bool ask(const NvnState& s, Targets at = {}, const program_hooks::Table* hooks = nullptr) {
    if (!at.depth) at.depth = &scene_depth;
    return tie_bias_wanted(s, at, Program{}, hooks, hooks != nullptr);
}
int main(int argc, char** argv) {
    const bool off = argc > 1 && !std::strcmp(argv[1], "off");
    if (off) {   // (RX_VK_JITTER_TIE_BIAS=0: the light wall's own draw gets none)
        CHECK(!ask(wall()));
        std::puts("tie_bias_wanted with the switch off: ok");
        return 0;
    }
    CHECK(ask(wall()));
    chain_jittered = false;
    CHECK(!ask(wall()));                 // (no jittered scene camera: Upscaler Off, the game's own, MAKO, another view)
    fsr3_jittered = true;
    CHECK(ask(wall()));                  // (FSR 3.1 on its own: its camera's answer)
    fsr3_jittered = false, chain_jittered = true;
    NvnState s = wall();
    s.ds.df = 2;  CHECK(!ask(s));        // (LESS: ties left to the surface)
    s.ds.df = 7;  CHECK(!ask(s));        // (GREATER_OR_EQUAL)
    s = wall(); s.ds.dw = 1;  CHECK(!ask(s));          // (writes depth)
    s = wall(); s.ds.dt = 0;  CHECK(!ask(s));          // (no depth test)
    s = wall(); s.poly.offset_en = 1;  CHECK(!ask(s)); // (the game's own bias)
    program_hooks::Table hook; hook.matches = true;
    CHECK(!ask(wall(), {}, &hook));                    // (a mod's bias override)
    hook.matches = false;
    CHECK(ask(wall(), {}, &hook));                     // (hooks listed, none for it)
    s = wall(); s.color.blend_en = 0;  CHECK(!ask(s)); // (no blending)
    s = wall(); s.blend[0].src_rgb = NVN_BLEND_FUNC_ONE, s.blend[0].dst_rgb = NVN_BLEND_FUNC_ZERO;
    CHECK(!ask(s));                                    // (ONE, ZERO: the colour does not read what is under it)
    s.blend[0].eq_rgb = NVN_BLEND_EQUATION_MAX;  CHECK(ask(s));   // (MAX with ONE, ZERO reads it)
    s = wall(); s.blend[0].src_rgb = NVN_BLEND_FUNC_DST_COLOR, s.blend[0].dst_rgb = NVN_BLEND_FUNC_ZERO;
    CHECK(ask(s));                                     // (a multiply: DST_COLOR, ZERO)
    s = wall(); s.blend[0].src_rgb = NVN_BLEND_FUNC_ONE, s.blend[0].dst_rgb = NVN_BLEND_FUNC_ZERO;
    s.blend[0].src_a = NVN_BLEND_FUNC_SRC_ALPHA_SATURATE;
    CHECK(!ask(s));                                    // (SRC_ALPHA_SATURATE is 1 for the alpha)
    s.blend[0].dst_a = NVN_BLEND_FUNC_ONE;  CHECK(ask(s));        // (the alpha reads what is under it)
    write_mask = 0x7;  CHECK(!ask(s));                 // (but the alpha is not written)
    write_mask = 0xf;
    s = wall(); write_mask = 0;  CHECK(!ask(s));       // (nothing written)
    write_mask = 0xf;
    Targets at; at.depth = &scene_depth; at.depth_layer = 1;  CHECK(!ask(wall(), at));   // (another layer)
    at.depth_layer = 0, at.depth_level = 1;  CHECK(!ask(wall(), at));                  // (another level)
    at = {}; at.depth = nullptr; at.n = 1;
    switches.no_depth = true;  CHECK(!ask(wall()));   // (RX_VK_NO_DEPTH: no depth)
    std::puts("tie_bias_wanted over the light wall's draw and each condition: ok");
}
'''


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--cxx", default="g++")
    parser.add_argument("--headers", type=Path, help="the Vulkan headers, where the compiler does not find them itself")
    args = parser.parse_args()
    draw = (VK / "vk_draw.cpp").read_text(encoding="utf-8")
    check_glue(draw)
    with tempfile.TemporaryDirectory(prefix="jitter-tie-bias-") as tmp:
        exe = Path(tmp) / "jitter-tie-bias"
        subprocess.run([args.cxx, "-std=c++20", "-Wall", "-Wextra", "-Werror", str(ROOT / "tests" / "test_jitter_tie_bias.cpp"),
                        "-o", str(exe)], check=True)
        subprocess.run([str(exe)], check=True)
        src = Path(tmp) / "dynamic_state.cpp"
        src.write_text(fixture(draw), encoding="utf-8")
        exe2 = Path(tmp) / "dynamic-state"
        subprocess.run([args.cxx, "-std=c++20", "-Wall", "-Wextra", "-Werror", "-Wno-unused-variable", "-I", str(VK), str(src),
                        "-o", str(exe2)], check=True)
        subprocess.run([str(exe2)], check=True)
        # (the decision itself, the switch on (unset) and off, each in its own process: the switch is read once)
        src3 = Path(tmp) / "decision.cpp"
        src3.write_text(decision(draw), encoding="utf-8")
        exe3 = Path(tmp) / "decision"
        subprocess.run([args.cxx, "-std=c++20", "-Wall", "-Wextra", "-Werror", "-Wno-unused-parameter", "-I", str(VK),
                        *(["-I", str(args.headers)] if args.headers else []), str(src3), "-o", str(exe3)], check=True)
        env = {k: v for k, v in os.environ.items() if k != "RX_VK_JITTER_TIE_BIAS"}
        subprocess.run([str(exe3)], check=True, env=env)
        subprocess.run([str(exe3), "off"], check=True, env={**env, "RX_VK_JITTER_TIE_BIAS": "0"})
    print("jitter tie bias ok")


if __name__ == "__main__":
    main()
