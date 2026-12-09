"""The see-through effects the game lays on a surface win the depth test at every camera jitter step (gpu/vk/jitter_tie_bias.h,
vk_draw.cpp dynamic_state).

The light wall around the Chamber of Sages' platform stands on the platform's rim with no depth bias of its own: blended,
testing the scene's depth LESS_OR_EQUAL, not writing it. Without the temporal upscalers' camera jitter, which of the two
equal depths wins never changes. With it the winner flips every frame and the wall's foot goes dark in flashes, with every
temporal upscaler and never with Upscaler Off. Its LESS_OR_EQUAL is the game asking to win such a tie: while the jitter is
on it gets the game's own decal bias (constant -5, slope -0.5). A draw the game biases itself, one that writes depth, does
not blend, tests LESS (ties left to the surface) or keeps the farther, or draws on another depth, and every draw while no
jitter is on, keeps what the game set. RX_VK_JITTER_TIE_BIAS=0 turns it off.

The C++ part plays the wall's draw and the draws it must leave alone through the rule; the Python part checks that
dynamic_state hands it the draw as described, after the game's bias and compare op are read and before the bias is set,
only with the switch on, and that the switch has its row. No game or GPU required.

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


def check_sources():
    vk = ROOT / "gpu" / "vk"
    draw = (vk / "vk_draw.cpp").read_text(encoding="utf-8")
    state = block(draw, "void dynamic_state(VkCommandBuffer cmd")
    call = "jitter_tie::apply(tie, d.bias, bias_on);"
    if call not in state:
        raise SystemExit("dynamic_state gives a see-through draw on the scene's depth no bias while the jitter is on: "
                         "its foot flickers with every temporal upscaler (the Chamber of Sages' light wall)")
    # (the draw as the rule needs it: the game's bias and compare op read first, the bias set after)
    for line in ("d.bias_en = s.poly.offset_en != 0;", "d.dop = compare_op(s.ds.df);"):
        if not state.index(line) < state.index(call):
            raise SystemExit("dynamic_state: %r must come before the tie bias" % line)
    if not state.index(call) < state.index("if (DYN_CHANGED(bias)) vkCmdSetDepthBias("):
        raise SystemExit("dynamic_state: the tie bias must come before the bias is set")
    rule = block(state, "if (tie_on && blends && d.dt && !d.dw")
    for part in (
        "tie.own_bias = s.poly.offset_en != 0;",
        "tie.ties_win = d.dop == VK_COMPARE_OP_LESS_OR_EQUAL;",
        "tie.scene_depth = tie_scene_depth(at.depth);",
        "tie.jitter = tie_jitter_on();",
        "d.bias_en = bias_on ? VK_TRUE : VK_FALSE;",
    ):
        if part not in rule:
            raise SystemExit("dynamic_state's tie bias lacks %r" % part)
    # (the switch: on unless it says off, read once; its row)
    if 'const char* e = getenv("RX_VK_JITTER_TIE_BIAS");' not in draw or "return !(e && env_value_off(e));" not in draw:
        raise SystemExit("RX_VK_JITTER_TIE_BIAS is not read as an on-unless-off switch")
    switches = (vk / "switches.def").read_text(encoding="utf-8")
    if "SW(RX_VK_JITTER_TIE_BIAS, kill, bool," not in switches:
        raise SystemExit("switches.def has no row for RX_VK_JITTER_TIE_BIAS")
    # (the jitter as the host gets it: the chain's, else FSR 3.1's own inputs', as jitter_option in vk_replay.cpp)
    jitter = block(draw, "bool tie_jitter_on()")
    if "temporal_jitter_size(0) != 0 || fsr3_inputs::jitter_size(0) != 0" not in jitter:
        raise SystemExit("tie_jitter_on does not ask the chain and FSR 3.1 as the host's jitter does")


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--cxx", default="g++")
    args = parser.parse_args()
    check_sources()
    with tempfile.TemporaryDirectory(prefix="jitter-tie-bias-") as tmp:
        exe = Path(tmp) / "jitter-tie-bias"
        subprocess.run([args.cxx, "-std=c++20", "-Wall", "-Wextra", "-Werror", str(ROOT / "tests" / "test_jitter_tie_bias.cpp"),
                        "-o", str(exe)], check=True)
        subprocess.run([str(exe)], check=True)
    print("jitter tie bias ok")


if __name__ == "__main__":
    main()
