"""Frame generation runs at the multiplier the settings snapshot's own Frame generation by and Upscaler allow.

gpu/vk/settings/framegen.cpp's `framegen` applier capped a fixed multiplier at what DLSS FG makes (fixed_top(dlss_fg_most()))
when it took it. dlss_fg_most() reads opts.framegen_by (vk_dlss.cpp fg_chosen) and the Upscaler (temporal_wanted), which
other appliers take from the same snapshot: `framegen_rows` after it in the same file, `upscaler` in settings/upscaler.cpp,
whose place in the run follows the link order. The cap read the snapshot before's rows: on an RTX 40 (DLSS-G makes 2x at
most) at a fixed 4x, going from DLSS FG back to Built-in FG, or turning the Upscaler off under DLSS FG, stored 2x, and the
game sends no new snapshot until a setting moves, so the renderer's frame generation ran 2x while the menu said 4x.

The two appliers are cut out of framegen.cpp in the order the file has them, with settings_apply.h's ON_SETTINGS and
take_setting, then an Upscaler applier registered after them as a stand-in for upscaler.cpp's, over a dlss_fg_most() that
reads the rows as vk_dlss.cpp does. Each step is one snapshot; after it, the multiplier that runs (vk_framegen.cpp
framegen_capped of the stored value, as framegen_now does) must be the one the snapshot's own rows allow.

    python -I -B tests/test_framegen_applier_order.py [--cxx g++]
"""
import argparse
import os
from pathlib import Path
import subprocess
import sys
import tempfile

sys.path.insert(0, str(Path(__file__).resolve().parent))   # (python -I leaves the check's own folder off the path)
from srccut import block, between  # noqa: E402

RUN_ALL_ARGS = ["--cxx", "{cxx}"]
ROOT = Path(__file__).resolve().parents[1]

FIXTURE = r"""
#include <algorithm>
#include <cstdio>
#include <initializer_list>
#include <vector>
#include "gpu/vk/framegen_rows.h"
struct LsSettings {
    int frame_generation = 0, frame_generation_multiplier = 2, frame_generation_by = 0, nvidia_reflex = 0, amd_anti_lag_2 = 0;
    int dlss = 1;
};
namespace mkwvk {
struct { int framegen = 0, framegen_by = 0, reflex = 0, dlss = 1; } opts;
static int most_known = 1;   /* (an RTX 40: DLSS-G makes one frame between two of the game's, 2x at most) */
/* (vk_dlss.cpp dlss_fg_most: DLSS FG's most only while it is chosen, fg_chosen: opts.framegen_by == 0, and an upscaler's
   engine runs, temporal_wanted: here the Upscaler row on) */
int dlss_fg_most() { return opts.framegen_by == 0 && opts.dlss ? most_known : 0; }
void framegen_row_publish(int) {}
void reflex_row_publish(int) {}
void antilag_row_changed(int) {}
bool value_held(const int*) { return false; }
namespace settings_reg {
using SettingsApply = void (*)(const LsSettings& now, const LsSettings& at_start);
static std::vector<SettingsApply> appliers;
int add_settings_applier(const char*, std::initializer_list<const char*>, SettingsApply apply) {
    appliers.push_back(apply);
    return 0;
}
bool starting() { return false; }
}
@TAKE@
namespace fgr = framegen_rows;
}
@MACRO@
namespace mkwvk {
@APPLIERS@
/* (settings/upscaler.cpp's applier, linked after framegen.cpp: the Upscaler row) */
ON_SETTINGS(upscaler, "dlss") { take_setting(opts.dlss, now.dlss); }
@CAPPED@
}
int main() {
    using namespace mkwvk;
    struct Step { int by, upscaler, want; const char* what; };
    /* (Fixed at 4x throughout; by 0 DLSS FG, 1 Built-in FG; the Upscaler on (an engine) or off) */
    const Step steps[] = {
        {1, 1, 4, "Built-in FG at a fixed 4x"},
        {0, 1, 2, "DLSS FG chosen: 2x, what it makes here"},
        {1, 1, 4, "Built-in FG again: the 4x the menu shows"},
        {0, 1, 2, "DLSS FG again"},
        {0, 0, 4, "the Upscaler off: no DLSS FG, the renderer's own 4x"},
    };
    LsSettings now;
    now.frame_generation = 2, now.frame_generation_multiplier = 4;
    opts.framegen_by = 1, opts.framegen = 4;   /* (the snapshot before: Built-in FG at 4x, the Upscaler on) */
    int fail = 0;
    for (const Step& s : steps) {
        now.frame_generation_by = s.by, now.dlss = s.upscaler;
        for (auto apply : settings_reg::appliers) apply(now, now);   /* (settings.cpp: every applier, in order, a snapshot) */
        const int runs = framegen_capped(opts.framegen, dlss_fg_most());   /* (vk_framegen.cpp framegen_now) */
        if (runs != s.want) {
            std::fprintf(stderr, "FAIL: %s: runs at %dx, want %dx (capped by the rows of the snapshot before)\n", s.what,
                         runs, s.want);
            fail = 1;
        }
    }
    return fail;
}
"""


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--cxx", default="g++")
    args = parser.parse_args()
    module = (ROOT / "gpu/vk/settings/framegen.cpp").read_text(encoding="utf-8")
    capped = block((ROOT / "gpu/vk/vk_framegen.cpp").read_text(encoding="utf-8"),
                   "int framegen_capped(int framegen, int dlss_most) {")
    apply_h = (ROOT / "gpu/vk/settings/settings_apply.h").read_text(encoding="utf-8")
    take = block(apply_h, "inline bool take_setting(")
    macro = between(apply_h, "#define ON_SETTINGS(name, ...)", "/// RENDERER_ACTION")
    markers = ['ON_SETTINGS(framegen, "frame_generation"', "ON_SETTINGS(framegen_rows,"]
    for m in markers:
        if module.count(m) != 1:
            raise SystemExit("FAIL: gpu/vk/settings/framegen.cpp: %s is not there once" % m)
    appliers = "\n".join(block(module, m) for m in sorted(markers, key=module.index))   # (in the file's order)
    source = FIXTURE.replace("@TAKE@", take).replace("@MACRO@", macro).replace("@APPLIERS@", appliers) \
        .replace("@CAPPED@", capped)
    with tempfile.TemporaryDirectory(prefix="framegen-applier-order-") as tmp:
        cpp = Path(tmp) / "fixture.cpp"
        exe = Path(tmp) / ("fixture.exe" if os.name == "nt" else "fixture")
        cpp.write_text(source, encoding="utf-8")
        subprocess.run([args.cxx, "-std=c++20", "-Wall", "-Wextra", "-Werror", "-I", str(ROOT), str(cpp), "-o", str(exe)],
                       check=True)
        if subprocess.run([str(exe)]).returncode:
            raise SystemExit("FAIL: Frame generation's multiplier capped by the rows of the snapshot before")
    print("PASS: the fixed multiplier runs as its own snapshot's rows allow (DLSS FG 2x; Built-in FG, or no upscaler, 4x)")


if __name__ == "__main__":
    main()
