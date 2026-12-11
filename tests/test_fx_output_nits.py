"""Output effects' last pass has a pipeline in the format the HDR nits stage draws in (gpu/vk/vk_effects.cpp make_output,
nits_format, fx_output_run; docs/modding/gfx.md's nitsFormat).

While the game presents HDR, every output effect with `hdr` runs at the nits stage, and fx_output_run draws that stage in
ONE format, nits_format's: full floats (RGBA32F) as soon as one running effect of it asked for them (nitsFormat "rgba32f",
Colour vision's) on a GPU that is not small, half floats (RGBA16F) otherwise. It binds each effect's last pass's pipeline
in that format. make_output made the RGBA32F one only for an effect that asked for full floats itself, so a second effect
with `hdr: true` alone (a mod's, beside Colour vision) had a null pipeline bound and drawn with: invalid Vulkan, a driver
crash or a lost device.

The check compiles the real code, cut out of vk_effects.cpp with stand-ins for Vulkan: make_output's loop that makes a
pass's pipelines, runs, in_stage, nits_format, and fx_output_run's two lines that choose the format a last pass is bound
in. For two effects of each kind (SDR only, hdr, hdr in full floats), each way the game presents, both stages and a small
GPU or not, the driver refusing one effect's full-float pipeline or not, and either effect switched off: the stage is drawn in the format it should
be (RGBA8 for the SDR picture; in nits, full floats only while an effect asks for them on a GPU that is not small and no
effect of the stage lost that pipeline), every effect the stage runs has a pipeline in that format, an effect whose
full-float pipeline was refused is still made, and an effect makes no full-float pipeline it can never draw with (none on
a small or integrated GPU, which keeps nits in half floats, none for an SDR-only effect).
python -I -B tests/test_fx_output_nits.py [--cxx COMPILER]   (default: $CXX, else g++, else clang++; a command with flags too)
"""
import argparse
from pathlib import Path
import subprocess
import sys
import tempfile

sys.path.insert(0, str(Path(__file__).resolve().parent))   # (python -I leaves the check's own folder off the path)
from compiler_command import compiler_command, parse_compiler  # noqa: E402
from srccut import between, block  # noqa: E402

RUN_ALL_ARGS = ["--cxx", "{cxx_command}"]

ROOT = Path(__file__).resolve().parents[1]

FIXTURE = r"""
#include <cstdint>
#include <cstdio>
#include <set>
#include <string>
#include <vector>
#include "mod_gfx.h"
#include "../../game/game.h"

// (Vulkan as far as the cut code uses it)
typedef const void* VkPipeline;
typedef int VkShaderModule;
typedef int VkFormat;
#define VK_NULL_HANDLE nullptr
struct { void* device = nullptr; } dev;
static void vkDestroyShaderModule(void*, VkShaderModule, const void*) {}
static VkFormat out_format(int f) { return f; }

struct OutStep {
    GameOutStep out{};
    VkPipeline pipe[3]{};
};
struct Effect {
    MkwVkEffect e{};
    VkPipeline pipe = VK_NULL_HANDLE;
    std::vector<OutStep> steps;
    int hdr = 0;
    bool failed = false;
    std::string why;
};
struct State {
    std::vector<Effect> fx;
    std::set<uint64_t> player_off;
    int olayout = 0;
};
struct Taken { GameOutStep out{}; };

[[maybe_unused]] static void logf(const char*, ...) {}

static const char token = 0;
static bool refuse32 = false;   // (the driver of the case refuses this effect's RGBA32F pipeline)
static VkPipeline graphics(State&, VkShaderModule, int, VkFormat f) { return refuse32 && f == GAME_OUT_RGBA32F ? nullptr : &token; }
static bool small_now = false;   // (the GPU of the case: small_gpu as the device policy would answer)
static bool small_gpu() { return small_now; }
static bool full_floats_here(State&) { return !small_gpu(); }

/// make_output's loop for one pass: its pipelines, as the source makes them
static bool make_pass(State& s, Effect& ef, const Taken& t, bool last) {
    VkShaderModule frag{};
    OutStep st;
    st.out = t.out;
#include "cut_loop.inc"
    ef.steps.push_back(st);
    return true;
}

#include "cut_state.inc"

/// The format fx_output_run binds an effect's last pass in, at that stage
static int bound_format(State& s, int stage, int present) {
    struct { int present; } f{present};
    const int c = stage == MKWVK_FX_STAGE_NITS ? 1 : 0;
#include "cut_stage.inc"
    const bool last = true;
    OutStep st;
    st.out.format = GAME_OUT_RGBA16F;
#include "cut_fi.inc"
    (void)stage_fi;
    return fi;
}

static int failed = 0;
static const char* const kHdr[] = {"SDR only", "hdr", "hdr in rgba32f"};
static const char* const kPresent[] = {"SDR", "Expanded HDR", "Native HDR"};
static const char* const kFormat[] = {"RGBA16F", "RGBA8", "RGBA32F"};

int main() {
    // (refused: 0 none, 1 the first effect's RGBA32F pipeline refused by the driver, 2 the second's)
    for (int small = 0; small < 2; small++)
        for (int refused = 0; refused < 3; refused++)
        for (int a = 0; a < 3; a++)
            for (int b = 0; b < 3; b++) {
                State s;
                small_now = small;
                s.player_off.clear();
                for (int hdr : {a, b}) {
                    refuse32 = refused == (int)s.fx.size() + 1;
                    Effect ef;
                    ef.e.id = s.fx.size() + 1, ef.e.on = 1, ef.e.point = MKWVK_FX_OUTPUT, ef.hdr = hdr;
                    Taken first, second;
                    first.out.format = GAME_OUT_RGBA16F;
                    if (!make_pass(s, ef, first, false) || !make_pass(s, ef, second, true)) {
                        std::printf("FAIL: an effect (%s) was not made%s: %s\n", kHdr[hdr],
                                    refuse32 ? " (its full-float pipeline refused)" : "", ef.why.c_str());
                        failed++;
                    }
                    const OutStep& last = ef.steps.back();
                    if (last.pipe[GAME_OUT_RGBA32F] && (small || !hdr)) {
                        std::printf("FAIL: an effect (%s) on a %s GPU makes a full-float pipeline it never draws with\n",
                                    kHdr[hdr], small ? "small" : "big");
                        failed++;
                    }
                    s.fx.push_back(ef);
                }
                // (off: a mask of the effects the player switched off: the format follows the ones still running)
                for (int off = 0; off < 4; off++)
                for (int present = MKWVK_FX_PRESENT_SDR; present <= MKWVK_FX_PRESENT_NATIVE; present++)
                    for (int stage = MKWVK_FX_STAGE_SDR; stage <= MKWVK_FX_STAGE_NITS; stage++) {
                        s.player_off.clear();
                        for (int k = 0; k < 2; k++)
                            if (off >> k & 1) s.player_off.insert(k + 1);
                        const int fi = bound_format(s, stage, present);
                        // (the format it should be: RGBA8 for the SDR picture; in nits, full floats while an effect of the
                        // stage asks for them on a GPU that is not small and none of its effects lost that pipeline)
                        bool asked = false, lost = false;
                        for (const Effect& ef : s.fx)
                            if (runs(s, ef) && in_stage(ef, stage, present))
                                asked |= ef.hdr == 2, lost |= refused == (int)ef.e.id && ef.hdr;
                        const int want = stage == MKWVK_FX_STAGE_SDR ? GAME_OUT_RGBA8
                                         : asked && !small && !lost ? GAME_OUT_RGBA32F : GAME_OUT_RGBA16F;
                        if (fi != want) {
                            std::printf("FAIL: %s and %s on a %s GPU%s, %s, the %s stage: drawn in %s, not %s\n", kHdr[a],
                                        kHdr[b], small ? "small" : "big", refused ? ", a full-float pipeline refused" : "",
                                        kPresent[present], stage ? "nits" : "SDR", kFormat[fi], kFormat[want]);
                            failed++;
                        }
                        for (const Effect& ef : s.fx) {
                            if (!runs(s, ef) || !in_stage(ef, stage, present)) continue;
                            if (!ef.steps.back().pipe[fi]) {
                                std::printf("FAIL: %s and %s on a %s GPU%s, %s, the %s stage: the %s effect's last pass "
                                            "is bound in %s, a null pipeline\n", kHdr[a], kHdr[b], small ? "small" : "big",
                                            refused ? ", a full-float pipeline refused" : "", kPresent[present],
                                            stage ? "nits" : "SDR", kHdr[ef.hdr], kFormat[fi]);
                                failed++;
                            }
                        }
                    }
            }
    {   // (a pass before the last draws its own image, in the format it asked for: refused there, the effect is not made)
        State s;
        small_now = false, refuse32 = true;
        Effect ef;
        ef.e.id = 1, ef.e.on = 1, ef.e.point = MKWVK_FX_OUTPUT, ef.hdr = 1;
        Taken first;
        first.out.format = GAME_OUT_RGBA32F;
        if (make_pass(s, ef, first, false)) {
            std::printf("FAIL: a pass before the last whose RGBA32F pipeline is refused is kept, with no pipeline to draw with\n");
            failed++;
        }
    }
    if (failed) return 1;
    std::printf("PASS: every output effect a stage runs has its last pass's pipeline in the stage's format\n");
    return 0;
}
"""


def main():
    p = argparse.ArgumentParser(description=__doc__)
    p.add_argument("--cxx", help="the C++ compiler (a command with flags too); default $CXX, else g++, else clang++")
    a = p.parse_args()
    cxx = parse_compiler(a.cxx) if a.cxx else compiler_command("CXX", "g++", "clang++")
    if not cxx or not cxx[0]:
        raise SystemExit("FAIL: no C++ compiler (--cxx, CXX, g++ or clang++)")
    fx = (ROOT / "gpu/vk/vk_effects.cpp").read_text(encoding="utf-8")
    make = block(fx, "bool make_output(State& s, Effect& ef, ")
    run = block(fx, "bool fx_output_run(VkCommandBuffer cmd, ")
    cuts = {
        "cut_loop.inc": block(make, "for (int f = 0; f < 3; f++) {"),
        "cut_state.inc": "\n".join([block(fx, "bool runs(const State& s, const Effect& ef) {"),
                                    block(fx, "bool in_stage(const Effect& ef, int stage, int present) {"),
                                    block(fx, "int nits_format(State& s, int present) {")]),
        "cut_stage.inc": between(run, "const int stage_fi = ", "\n"),
        "cut_fi.inc": between(run, "const int fi = ", "\n"),
    }
    with tempfile.TemporaryDirectory(prefix="fx-output-nits-") as folder:
        folder = Path(folder)
        for name, text in cuts.items():
            (folder / name).write_text(text + "\n", encoding="utf-8")
        src = folder / "fx_output_nits_test.cpp"
        src.write_text(FIXTURE, encoding="utf-8")
        exe = folder / "t"
        r = subprocess.run([*cxx, "-std=c++17", "-O0", "-Wall", "-Wextra", "-Werror", "-I", str(folder), "-I",
                            str(ROOT / "gpu/vk"), str(src), "-o", str(exe)], capture_output=True, text=True, timeout=120)
        if r.returncode:
            raise SystemExit("FAIL: the cut of vk_effects.cpp does not compile\n" + r.stdout + r.stderr)
        r = subprocess.run([str(exe)], capture_output=True, text=True, timeout=60)
        print(r.stdout, end="")
        if r.returncode:
            raise SystemExit("FAIL: an output effect is bound with no pipeline in its stage's format")


if __name__ == "__main__":
    main()
