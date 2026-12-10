"""FSR 3.1 frame generation whose made frame's image cannot be allocated stops asking for it, every present.

gpu/vk/vk_fsr3fi.cpp ensure_made makes the made frames' images a set asks for (at 8x, seven at the display's size). When
one could not be made it kept those made before (g.ready) and set no g.failed, unlike every other allocation failure in
prepare: the caller (vk_framegen.cpp fsr3fi_frames) throws away a set with fewer frames than it asked, so the next present
asked as many again and ensure_made tried the same allocation again, with two log lines, every present. With the first one
refused (g.ready 0) prepare failed each present while the 25 or so display-sized images it had made stayed, and release(),
which looks at g.ready alone, did not let them go when frame generation stopped.

ensure_made, prepare, release and the image lists are cut out of vk_fsr3fi.cpp and run over a stand-in allocator that
refuses one made frame's image, at 8x in 4K. Each case: the next presents' set of seven is not prepared (no passes recorded
for it) and the allocation is not tried again; with four made, a set of four (5x) is still prepared, with no new
allocation; after release() no image is left.

    python -I -B tests/test_fsr3fi_made_failure.py --headers <Vulkan-Headers> [--cxx g++]
"""
import argparse
import os
from pathlib import Path
import subprocess
import sys
import tempfile

sys.path.insert(0, str(Path(__file__).resolve().parent))
from srccut import block  # noqa: E402

RUN_ALL_ARGS = ["--cxx", "{cxx}", "--headers", "{vulkan_headers}"]
ROOT = Path(__file__).resolve().parents[1]

HARNESS = r'''
#include <algorithm>
#include <cmath>
#include <cstdint>
#include <cstdio>
#include <cstdlib>
#include <vector>
#define VK_NO_PROTOTYPES
#define VK_USE_64_BIT_PTR_DEFINES 0
#include <vulkan/vulkan.h>

using VmaAllocation = void*;
constexpr uint32_t kFsr3fiMaxMade = 7;
constexpr uint32_t kMaxMade = kFsr3fiMaxMade;
constexpr uint32_t kOfLevels = 7;
constexpr uint32_t kOfBlockSize = 8;
constexpr uint32_t kPyramidMips = 13;
constexpr uint32_t kScdHistogramWidth = 256 * (3 * 3);
constexpr uint32_t kCountersBytes = 16;

enum PassId { P_COUNT = 1 };
static int PASSES[P_COUNT] = {};
struct Pipeline { VkPipeline pipeline = VK_NULL_HANDLE; };
struct {
    VkPhysicalDevice physical = (VkPhysicalDevice)(uintptr_t)1;
    VkPhysicalDeviceProperties props{};
} dev;

static void logf(const char*, ...) {}
static bool capable() { return true; }
static void make_uniform_layout() {}
static bool make_sampler() { return true; }
static bool create_buffer(VkDeviceSize, VkBufferUsageFlags, bool, VkBuffer& b, VmaAllocation&, void*) {
    b = (VkBuffer)(uintptr_t)0x5000;
    return true;
}
static bool make_pipeline(Pipeline& p, int) { p.pipeline = (VkPipeline)(uintptr_t)0x6000; return true; }
static void vkGetPhysicalDeviceFormatProperties(VkPhysicalDevice, VkFormat, VkFormatProperties* p) {
    p->optimalTilingFeatures = VK_FORMAT_FEATURE_STORAGE_IMAGE_BIT | VK_FORMAT_FEATURE_SAMPLED_IMAGE_BIT;
}

@STRUCTS@

static State g;
static uint64_t next_img_id = 0x1000;
static int live_images = 0, made_tries = 0;
static int refuse_made = -1;   /* (the made frame whose image the device has no memory for) */
static std::vector<int> dead;
static void free_dead() {}

static void drop_image(Image& t) {
    if (t.image) live_images--;
    t = {};
}
static bool make_image(Image& t, VkFormat fmt, uint32_t w, uint32_t h, uint32_t levels = 1) {
    drop_image(t);
    const int made = &t >= g.made && &t < g.made + kMaxMade ? (int)(&t - g.made) : -1;
    if (made >= 0) {
        made_tries++;
        if (made == refuse_made) return false;
    }
    t.image = (VkImage)(uintptr_t)(next_img_id++);
    t.view = (VkImageView)(uintptr_t)(next_img_id++);
    t.width = w, t.height = h, t.level_count = levels, t.format = fmt;
    t.levels.resize(levels, t.view);
    live_images++;
    return true;
}

@FUNCTIONS@

int main(int argc, char** argv) {
    if (argc != 2) return 2;
    refuse_made = atoi(argv[1]);
    int fail = 0;
    prepare(3840, 2160, 2560, 1440, VK_FORMAT_A2B10G10R10_UNORM_PACK32, 7);   /* (8x: seven made frames) */
    const int tries = made_tries;
    for (int present = 0; present < 3; present++) {   /* (the next presents ask for the same set) */
        const bool prepared = prepare(3840, 2160, 2560, 1440, VK_FORMAT_A2B10G10R10_UNORM_PACK32, 7);
        /* (some made: a set past them is prepared all the same, its history kept, and generate takes none of it: g.made_most
           is what it reads. None made: not prepared) */
        if (prepared != (refuse_made > 0) || (refuse_made > 0 && g.made_most != (uint32_t)refuse_made)) {
            std::fprintf(stderr, "FAIL: made frame %d refused: a set of 7 %s (made_most %u)\n", refuse_made + 1,
                         prepared ? "prepared with no cap kept" : "not prepared though some were made", g.made_most);
            fail = 1;
            break;
        }
    }
    if (made_tries != tries) {
        std::fprintf(stderr, "FAIL: made frame %d refused: its allocation tried %d more times over 3 presents\n",
                     refuse_made + 1, made_tries - tries);
        fail = 1;
    }
    /* (a set that fits what was made, 5x after the player lowers the multiplier: still FSR 3.1's, with no new allocation) */
    const bool fits = prepare(3840, 2160, 2560, 1440, VK_FORMAT_A2B10G10R10_UNORM_PACK32, 4);
    if (refuse_made > 0 && (!fits || made_tries != tries)) {
        std::fprintf(stderr, "FAIL: made frame %d refused: a set of 4 %s\n", refuse_made + 1,
                     fits ? "allocated again" : "was not prepared, though 4 were made");
        fail = 1;
    }
    if (refuse_made == 0) {
        /* (the first image refused: not for good. Not again at once, again after a wait at that size, and at once at another) */
        if (g.failed) {
            std::fprintf(stderr, "FAIL: the first made frame refused: frame generation is off for the run\n");
            fail = 1;
        }
        refuse_made = -1;   /* (the old images retired: the memory is there) */
        int calls = 0;
        while (calls < 400 && !prepare(3840, 2160, 2560, 1440, VK_FORMAT_A2B10G10R10_UNORM_PACK32, 7)) calls++;
        if (calls < 100 || calls > 150) {
            std::fprintf(stderr, "FAIL: the first made frame refused: tried again after %d presents, not about 120\n", calls);
            fail = 1;
        }
        release();
        refuse_made = 0;
        prepare(3840, 2160, 2560, 1440, VK_FORMAT_A2B10G10R10_UNORM_PACK32, 7);   /* (refused again) */
        refuse_made = -1;
        if (!prepare(2560, 1440, 1706, 960, VK_FORMAT_A2B10G10R10_UNORM_PACK32, 7)) {
            std::fprintf(stderr, "FAIL: the first made frame refused at 4K: not tried at once at another size\n");
            fail = 1;
        }
    }
    release();   /* (frame generation stopped) */
    if (live_images) {
        std::fprintf(stderr, "FAIL: made frame %d refused: %d images left after release()\n", refuse_made + 1, live_images);
        fail = 1;
    }
    return fail;
}
'''


def vulkan_headers():
    if os.environ.get("LONGSHOT_VULKAN_HEADERS"):
        return os.environ["LONGSHOT_VULKAN_HEADERS"]
    headers = os.environ.get("LONGSHOT_HEADERS")
    found = sorted(Path(headers).glob("vulkanheaders/*/include/vulkan/vulkan.h")) if headers else []
    return str(found[-1].parents[1]) if found else None


def main():
    p = argparse.ArgumentParser(description=__doc__)
    p.add_argument("--cxx", default="g++")
    p.add_argument("--headers", help="Vulkan-Headers include directory")
    a = p.parse_args()
    headers = a.headers or vulkan_headers()
    if not headers:
        raise SystemExit("no Vulkan headers: pass --headers or set LONGSHOT_VULKAN_HEADERS")
    inc = Path(headers) / "include" if (Path(headers) / "include").is_dir() else Path(headers)

    fi = (ROOT / "gpu/vk/vk_fsr3fi.cpp").read_text(encoding="utf-8")
    structs = "\n".join([block(fi, "struct Image {") + ";", block(fi, "struct State {") + ";"])
    fns = "\n".join(block(fi, m) for m in (
        "bool optical_flow_half_res(",
        "std::vector<Image*> display_images()",
        "std::vector<Image*> render_images()",
        "std::vector<Image*> all_images()",
        "bool ensure_made(",
        "bool prepare(",
        "void release()",
    ))
    # (generate, which a harness cannot run: a set past what was made at this size makes none of it, its history still kept)
    if "if (count > g.made_most) count = 0;" not in block(fi, "uint32_t generate(VkCommandBuffer cmd, const Inputs& in"):
        raise SystemExit("FAIL: vk_fsr3fi.cpp generate: a set past made_most must make none (history kept), not return early")
    code = HARNESS.replace("@STRUCTS@", structs).replace("@FUNCTIONS@", fns)
    failed = []
    with tempfile.TemporaryDirectory(prefix="fsr3fi-made-failure-") as tmp:
        cpp = Path(tmp) / "test.cpp"
        exe = Path(tmp) / ("test.exe" if os.name == "nt" else "test")
        cpp.write_text(code, encoding="utf-8")
        subprocess.run([a.cxx, "-std=c++20", "-O1", "-Wall", "-Wextra", "-Werror",
                        "-Wno-missing-field-initializers", "-Wno-unused-function",
                        "-I" + str(inc), str(cpp), "-o", str(exe)], check=True)
        for refused in (4, 0):   # (the fifth of seven: four made before it; the first: none)
            if subprocess.run([str(exe), str(refused)]).returncode:
                failed.append("made frame %d refused" % (refused + 1))
    if failed:
        raise SystemExit("FAIL: FSR 3.1's made frame not allocated: " + "; ".join(failed))
    print("PASS: a made frame's image refused: FSR 3.1 frame generation gives up once, and no image is left after release()")


if __name__ == "__main__":
    main()
