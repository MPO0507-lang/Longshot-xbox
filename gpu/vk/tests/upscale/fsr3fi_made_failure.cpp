// FSR 3.1 frame generation (vk_fsr3fi.cpp ensure_made, prepare, release) when the device refuses a made frame's image: the
// next presents do not ask again at once, a set that fits what was made is still prepared, a refused first image keeps the
// history and is tried again after a wait, a refused later one keeps the history too, a refused scratch rebuild is not for
// good either, off() (every present frame generation is off) forgets the wait and the cap with the images kept, and release()
// leaves no image and no wait behind. The real functions over a stand-in allocator.
#include "check.h"
#include "std_all.h"
#include <cmath>
#include <utility>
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

#include "cut/fsr3fi_mf_image.inc"
;
#include "cut/fsr3fi_mf_state.inc"
;

static State g;
static uint64_t next_img_id = 0x1000;
static int live_images = 0, made_tries = 0;
static int refuse_made = -1;     // (the made frame whose image the device has no memory for)
static bool refuse_scratch = false;   // (every other image refused)
static std::vector<int> dead;   // (the retirement queue release() sweeps: drop_image here frees at once)
static void free_dead() { dead.clear(); }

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
    } else if (refuse_scratch) {
        return false;
    }
    t.image = (VkImage)(uintptr_t)(next_img_id++);
    t.view = (VkImageView)(uintptr_t)(next_img_id++);
    t.width = w, t.height = h, t.level_count = levels, t.format = fmt;
    t.levels.resize(levels, t.view);
    live_images++;
    return true;
}

#include "cut/fsr3fi_mf_fns.inc"

static const VkFormat kFmt = VK_FORMAT_A2B10G10R10_UNORM_PACK32;
static bool prep(uint32_t w, uint32_t h, uint32_t rw, uint32_t rh, uint32_t made) { return prepare(w, h, rw, rh, kFmt, made); }

static void clean() {
    release();
    g = State{};
    refuse_made = -1, refuse_scratch = false;
    live_images = made_tries = 0;
}

TEST_CASE("a made frame refused after four were made: a set of seven is prepared with none of it, and nothing is tried again") {
    clean();
    refuse_made = 4;
    CHECK(prep(3840, 2160, 2560, 1440, 7));   // (prepared: the history passes still run, generate makes none of the set)
    const int tries = made_tries;
    CHECK(g.made_most == 4);
    CHECK(g.ready == 4);
    CHECK(g.of_luma[0].image != VK_NULL_HANDLE);          // (the history kept)
    CHECK(g.fi_previous_source.image != VK_NULL_HANDLE);
    for (int present = 0; present < 3; present++) {
        CHECK(prep(3840, 2160, 2560, 1440, 7));
        CHECK(g.made_most == 4);
    }
    CHECK(made_tries == tries);
    CHECK(prep(3840, 2160, 2560, 1440, 4));   // (5x: still prepared, no new allocation)
    CHECK(made_tries == tries);
    release();
    CHECK(live_images == 0);
}

TEST_CASE("the first made frame refused: the history is kept, the wait runs, then it is tried again, and another size at once") {
    clean();
    refuse_made = 0;
    CHECK(prep(3840, 2160, 2560, 1440, 7));   // (prepared: the history passes still run, generate makes none)
    CHECK(g.ready == 0);
    CHECK(g.made_most == 0);
    CHECK(!g.failed);
    CHECK(g.of_luma[0].image != VK_NULL_HANDLE);          // (the history kept)
    CHECK(g.fi_previous_source.image != VK_NULL_HANDLE);
    const int tries = made_tries;
    refuse_made = -1;   // (the memory is there again)
    int calls = 0;
    while (calls < 400 && g.ready == 0) calls++, prep(3840, 2160, 2560, 1440, 7);
    CHECK(calls >= 100);
    CHECK(calls <= 150);
    CHECK(g.ready == 7);
    CHECK(made_tries > tries);
    // (refused again: the wait doubles, and a new size is tried at once)
    release();
    refuse_made = 0;
    prep(3840, 2160, 2560, 1440, 7);
    CHECK(g.retry_wait == 120);
    refuse_made = -1;
    CHECK(prep(2560, 1440, 1706, 960, 7));
    CHECK(g.ready == 7);
    release();
    CHECK(live_images == 0);
}

TEST_CASE("frame generation off and on at once forgets a refused first made frame, before release lets the images go") {
    clean();
    refuse_made = 0;
    prep(3840, 2160, 2560, 1440, 7);
    CHECK(g.made_most == 0);
    CHECK(g.retry_in > 0);
    off();   // (one present off: framegen_idle, long before its release)
    CHECK(g.made_most == kMaxMade);
    CHECK(g.retry_in == 0);
    CHECK(g.retry_wait == 0);
    CHECK(g.sized);   // (the images kept)
    refuse_made = -1;
    CHECK(prep(3840, 2160, 2560, 1440, 7));   // (on: at once, no wait)
    CHECK(g.ready == 7);
    release();
    CHECK(live_images == 0);
}

TEST_CASE("frame generation off and on at once forgets a set's cap after four were made") {
    clean();
    refuse_made = 4;
    CHECK(prep(3840, 2160, 2560, 1440, 7));
    CHECK(g.made_most == 4);
    off();
    refuse_made = -1;
    CHECK(prep(3840, 2160, 2560, 1440, 7));   // (on: the three more tried at once)
    CHECK(g.ready == 7);
    release();
    CHECK(live_images == 0);
}

TEST_CASE("release forgets a refused first made frame and lets every image go") {
    clean();
    refuse_made = 0;
    prep(3840, 2160, 2560, 1440, 7);
    release();
    CHECK(g.made_most == kMaxMade);
    CHECK(g.retry_in == 0);
    CHECK(g.retry_wait == 0);
    CHECK(live_images == 0);
    refuse_made = -1;
    CHECK(prep(3840, 2160, 2560, 1440, 7));
    CHECK(g.ready == 7);
    release();
    CHECK(live_images == 0);
}

TEST_CASE("the scratch images refused: no end for good, tried again after a wait") {
    clean();
    refuse_scratch = true;
    CHECK(!prep(3840, 2160, 2560, 1440, 7));
    CHECK(!g.failed);
    CHECK(g.retry_wait == 120);
    CHECK(live_images == 0);
    refuse_scratch = false;
    int calls = 0;
    while (calls < 400 && !prep(3840, 2160, 2560, 1440, 7)) calls++;
    CHECK(calls >= 100);
    CHECK(calls <= 150);
    CHECK(g.ready == 7);
    release();
    CHECK(live_images == 0);
}
