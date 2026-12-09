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
import subprocess
import sys
import tempfile
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent))   # (tests/srccut.py: python -I leaves this folder off the path)
from srccut import block   # noqa: E402

RUN_ALL_ARGS = ["--cxx", "{cxx}"]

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
    wanted = block(draw, "bool tie_bias_wanted(")
    for part in (
        'const char* e = getenv("RX_VK_JITTER_TIE_BIAS");',
        "return !(e && env_value_off(e));",
        "t.switch_on = true;",
        "t.tests = s.ds.dt, t.writes = s.ds.dw;",
        "t.ties_win = compare_op(s.ds.df) == VK_COMPARE_OP_LESS_OR_EQUAL;",
        "t.own_bias = s.poly.offset_en != 0;",
        "t.reads_destination = tie_reads_destination(s, at, p, i);",
        "t.own_bias = hooks->bias(p.key,",
        "at.depth_level == 0 && at.depth_layer == 0 &&",
        "temporal_scene_depth_jittered(at.depth) || fsr3_inputs::scene_depth_jittered(at.depth)",
        "return jitter_tie::wanted(t);",
    ):
        if part not in wanted:
            raise SystemExit("tie_bias_wanted lacks %r" % part)
    reads = block(draw, "bool tie_reads_destination(")
    for part in ("target_write_mask(p, s, i)", "VK_BLEND_OP_MIN", "VK_BLEND_OP_MAX", "blend_factor(dst) != VK_BLEND_FACTOR_ZERO",
                 "VK_BLEND_FACTOR_DST_COLOR", "VK_COLOR_COMPONENT_A_BIT", "part(b.src_a, b.dst_a, b.eq_a)"):
        if part not in reads:
            raise SystemExit("tie_reads_destination lacks %r" % part)
    state = block(draw, "void dynamic_state(VkCommandBuffer cmd")
    decide = "const bool tie = tie_bias_wanted(s, at, p, hooks, pipeline_hooks);"
    if decide not in state or not state.index(decide) < state.index("if (!dump_on() && !(pipeline_hooks"):
        raise SystemExit("dynamic_state must decide the tie bias before its fast path")
    # (each scene camera publishes the answer in one atomic store when it is taken, only with a jitter on it; a draw reads it
    # in one load, no lock: the chain's and FSR 3.1's own inputs')
    publish = ("s.jittered_scene.store(k.jitter[0] != 0.0f || k.jitter[1] != 0.0f ? jitter_tie::scene_key(now, depth->id) : 0,")
    read = "st().jittered_scene.load(std::memory_order_acquire) == jitter_tie::scene_key(texture_frame_no(), depth->id)"
    for path, name in ((VK / "vk_temporal.cpp", "bool temporal_scene_depth_jittered("),
                       (VK / "vk_fsr3_inputs.cpp", "bool scene_depth_jittered(")):
        text = path.read_text(encoding="utf-8")
        body = block(text, name)
        if read not in body or "lock" in body:
            raise SystemExit("%s: %s does not read the published key without a lock" % (path.name, name))
        if text.count(publish) != 1 or not text.index("k.jitter[0] = -c[0x78 / 4]") < text.index(publish):
            raise SystemExit("%s: the scene camera does not publish its key after its jitter is read" % path.name)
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


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--cxx", default="g++")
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
    print("jitter tie bias ok")


if __name__ == "__main__":
    main()
