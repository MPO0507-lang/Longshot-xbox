"""FSR 3.1 or the temporal upscaler draws the full-size gameplay pass at 100% Render resolution where it does not translate.

gpu/vk/vk_draw.cpp upscale_stub takes an output of the input's size from the gameplay networks (gameplay_network): at 100%
Render resolution the full-size pass, 9dc98871eb7fc101, reads the 3D at the picture's own size. Where that network is left
out (a GPU without f16 shaders: GTX 10, Polaris on RADV; or RX_VK_FORCE_UPSCALE_STUB=2), temporal_rejected_network offers
the pass to FSR 3.1 and the temporal upscaler, as fsr3_stand_in and temporal_stand_in do for the networks that translated.
It gave them known=false, and both turn away a network they do not know whose output is no larger than its input
(vk_fsr3.cpp fsr3_upscale, vk_temporal.cpp temporal_upscale): at 100% the chosen upscaler never drew, the typed fallback
(a stretch and FXAA) did. At 67% and below the output is larger and known=false passed.

temporal_rejected_network is cut out of vk_draw.cpp with gameplay_network, over stand-ins for FSR 3.1 and the temporal
upscaler that turn an unknown network away as theirs do. Each case gives a key, the sizes and which upscaler is wanted.

    python -I -B tests/test_upscale_stub_known.py [--cxx g++]
"""
import argparse
import os
from pathlib import Path
import subprocess
import sys
import tempfile

sys.path.insert(0, str(Path(__file__).resolve().parent))   # (python -I leaves the check's own folder off the path)
from srccut import block  # noqa: E402

RUN_ALL_ARGS = ["--cxx", "{cxx}"]
ROOT = Path(__file__).resolve().parents[1]

FIXTURE = r"""
#include <cstdint>
#include <cstdio>
#include <cstdlib>
#include <mutex>
#include <string>
#include <unordered_set>
using VkCommandBuffer = uintptr_t;
using VkImageView = uintptr_t;
using VkFormat = uint32_t;
using VkImageViewType = uint32_t;
constexpr uint32_t VK_IMAGE_VIEW_TYPE_2D = 1;
constexpr VkFormat VK_FORMAT_UNDEFINED = 0, VK_FORMAT_B10G11R11_UFLOAT_PACK32 = 122, VK_FORMAT_E5B9G9R9_UFLOAT_PACK32 = 123,
                   VK_FORMAT_R16G16B16A16_SFLOAT = 97;
struct Texture { VkFormat format = VK_FORMAT_B10G11R11_UFLOAT_PACK32; uint32_t width = 0, height = 0; };
struct nvn_tex {};
struct nvn_view {};
enum class ViewUse { Sample, Storage };
VkImageView texture_view(Texture* t, const nvn_tex*, const nvn_view*, VkImageViewType, ViewUse, VkFormat* f,
                         VkFormat forced = VK_FORMAT_UNDEFINED) {
    *f = forced ? forced : t->format;
    return 1;
}
void end_pass(VkCommandBuffer) {}
void full_barrier(VkCommandBuffer) {}
void texture_written(Texture*) {}
void logf(const char*, ...) {}
struct Bound { void reset() {} };
Bound& bound() { static Bound b; return b; }
static bool temporal_colour_pair(VkFormat in, VkFormat out) {
    return in == VK_FORMAT_B10G11R11_UFLOAT_PACK32 && out == VK_FORMAT_B10G11R11_UFLOAT_PACK32;
}
namespace fsr3_inputs { bool colour_pair(VkFormat in, VkFormat out) { return temporal_colour_pair(in, out); } }
namespace upscaler_rows { enum { GAME = 0, FSR3 = 3 }; }
static bool fsr3 = false, temporal = false;   /* (which upscaler the Upscaler row wants) */
static int drew = 0;
int temporal_mode() { return temporal ? 1 : upscaler_rows::GAME; }
bool temporal_wanted() { return temporal; }
bool temporal_spatial() { return false; }
bool temporal_fg_inputs() { return false; }
/* (vk_fsr3.cpp fsr3_upscale and vk_temporal.cpp temporal_upscale: another network of the upscale's shape only when its
   picture is larger than its input) */
bool fsr3_upscale(VkCommandBuffer, uint64_t, bool known, Texture* in, VkImageView, Texture* out, VkImageView, uint32_t level) {
    if (!fsr3 || (!known && (out->width >> level) <= in->width)) return false;
    return drew = 1, true;
}
bool temporal_upscale(VkCommandBuffer, uint64_t, bool known, Texture* in, VkImageView, Texture* out, VkImageView,
                      uint32_t level) {
    if (!temporal || (!known && (out->width >> level) <= in->width)) return false;
    return drew = 2, true;
}
@GAMEPLAY@
@REJECTED@
int main(int argc, char** argv) {
    if (argc != 6) return 2;
    const uint64_t key = std::strtoull(argv[1], nullptr, 16);
    Texture src, dst;
    src.width = (uint32_t)atoi(argv[2]), dst.width = (uint32_t)atoi(argv[3]);
    src.height = src.width * 9 / 16, dst.height = dst.width * 9 / 16;
    fsr3 = std::string(argv[4]) == "fsr3", temporal = std::string(argv[4]) == "temporal";
    const int want = atoi(argv[5]);
    nvn_tex in, out;
    const bool done = temporal_rejected_network(0, key, &src, &in, &dst, &out);
    if (done != (want != 0) || drew != want) {
        std::fprintf(stderr, "FAIL: network %s, %ux%u -> %ux%u, %s wanted: drawn by %d (0 none: the typed fallback), want %d\n",
                     argv[1], src.width, src.height, dst.width, dst.height, argv[4], drew, want);
        return 1;
    }
    return 0;
}
"""

FULL, SHARE, OTHER = "9dc98871eb7fc101", "6676619641320ba7", "0123456789abcdef"
# (key, input width, output width, the upscaler wanted, who draws: 0 none, 1 FSR 3.1, 2 the temporal upscaler)
CASES = [
    (FULL, 2560, 2560, "fsr3", 1),       # (100% Render resolution, FSR 3.1)
    (FULL, 2560, 2560, "temporal", 2),   # (100%, a temporal upscaler's engine)
    (SHARE, 1712, 2560, "fsr3", 1),      # (67%: larger, as before)
    (SHARE, 1712, 2560, "temporal", 2),
    (OTHER, 2560, 2560, "fsr3", 0),      # (another network of that size: not the gameplay upscale)
    (OTHER, 2560, 2560, "temporal", 0),
    (FULL, 2560, 2560, "none", 0),
]


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--cxx", default="g++")
    args = parser.parse_args()
    draw = (ROOT / "gpu/vk/vk_draw.cpp").read_text(encoding="utf-8")
    rejected = block(draw[draw.rindex("static bool temporal_rejected_network("):], "static bool temporal_rejected_network(")
    source = FIXTURE.replace("@GAMEPLAY@", block(draw, "bool gameplay_network(uint64_t key)")).replace("@REJECTED@", rejected)
    failed = []
    with tempfile.TemporaryDirectory(prefix="upscale-stub-known-") as tmp:
        cpp = Path(tmp) / "fixture.cpp"
        exe = Path(tmp) / ("fixture.exe" if os.name == "nt" else "fixture")
        cpp.write_text(source, encoding="utf-8")
        subprocess.run([args.cxx, "-std=c++20", "-Wall", "-Wextra", "-Werror", "-Wno-unused-function",
                        "-Wno-unused-parameter", str(cpp), "-o", str(exe)], check=True)
        for case in CASES:
            if subprocess.run([str(exe)] + [str(v) for v in case]).returncode:
                failed.append("%s %s->%s %s" % case[:4])
    if failed:
        raise SystemExit("FAIL: a gameplay network that did not translate is not drawn by the upscaler chosen: " +
                         "; ".join(failed))
    print("PASS: the full-size pass at 100%% is drawn by FSR 3.1 or the temporal upscaler; other networks of that size are "
          "not (%d cases)" % len(CASES))


if __name__ == "__main__":
    main()
