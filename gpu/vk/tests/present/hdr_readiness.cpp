// HDR readiness (#3344): with the menu's HDR off the swapchain's HDR10 surface is still probed, once per (surface, monitor)
// and again on a Recheck HDR; what it found is published as one snapshot (hdr_swap_state_publish), which the capabilities'
// LS_CAP_HDR bit and the HDR sub-rows' lock read instead of the swapchain's own fields (vk_main.cpp, settings/caps.cpp,
// settings/settings.cpp).
#include "check.h"
#include "settings_stand_in.h"
#include "std_all.h"
#include <utility>
#include <vector>
enum VkFormat { VK_FORMAT_B8G8R8A8_UNORM = 44, VK_FORMAT_A2R10G10B10_UNORM_PACK32 = 58, VK_FORMAT_A2B10G10R10_UNORM_PACK32 = 64 };
enum VkColorSpaceKHR { VK_COLOR_SPACE_SRGB_NONLINEAR_KHR = 0, VK_COLOR_SPACE_HDR10_ST2084_EXT = 1000104008 };
struct VkSurfaceFormatKHR { VkFormat format; VkColorSpaceKHR colorSpace; };
#include "cut/hdr_sdr_enum.inc"
;
struct Device { bool swapchain_colorspace = true, hdr = false; HdrSdrWhy hdr_sdr_why = hdr_sdr_none; void* surface = (void*)0x1000; } dev;
struct Options { int hdr = 0; } opts;
namespace headset { bool is = false; bool on() { return is; } }   // (vk_headset.h)
struct HdrSwapState { bool active = false; HdrSdrWhy sdr_why = hdr_sdr_none; };
HdrSwapState published{};
int publish_calls = 0;
HdrSwapState hdr_swap_state_load() { return published; }
void hdr_swap_state_publish(bool active, HdrSdrWhy why) { published = HdrSwapState{active, why}, publish_calls++; }
uintptr_t cur_monitor = 0x1;
bool recheck_pending = false;
uintptr_t hdr_probe_monitor() { return cur_monitor; }
bool hdr_recheck_take() { return std::exchange(recheck_pending, false); }
int windows_says = 0;   // (system_hdr_on's answer: 1 on, 0 off, -1 not known)
int sys_calls = 0;
int system_hdr_on(std::string* display) {
    sys_calls++;
    if (display) *display = "Monitor A";
    return windows_says;
}
int lines = 0;
void logf(const char*, ...) { lines++; }
VkFormat pick(const std::vector<VkSurfaceFormatKHR>& formats) {
    VkSurfaceFormatKHR fmt = formats[0];
#include "cut/hdr_sdr_pick.inc"
    return fmt.format;
}
enum : uint32_t { LS_CAP_HDR = 1u << 11 };
struct CapsOut { uint32_t has = 0; };
uint32_t cap_bit(bool active, int opt_hdr, HdrSdrWhy why) {
    published = HdrSwapState{active, why};
    opts.hdr = opt_hdr;
    CapsOut cap;
    CapsOut* out = &cap;
#include "cut/hdr_cap_bit.inc"
    return out->has;
}
#include "cut/hdr_lock.inc"

TEST_CASE("the capabilities keep the HDR bit unless HDR is on and the swapchain says there is none to be had") {
    for (HdrSdrWhy why : {hdr_sdr_none, hdr_sdr_os_off, hdr_sdr_no_extension, hdr_sdr_driver, hdr_sdr_unknown, hdr_sdr_headset})
        CHECK(cap_bit(false, 0, why) == LS_CAP_HDR);   // (HDR off: as before, whatever the upfront probe saw)
    CHECK(cap_bit(false, 1, hdr_sdr_no_extension) == 0);
    CHECK(cap_bit(false, 1, hdr_sdr_driver) == 0);
    CHECK(cap_bit(false, 1, hdr_sdr_os_off) == LS_CAP_HDR);
    CHECK(cap_bit(true, 1, hdr_sdr_none) == LS_CAP_HDR);
}

TEST_CASE("the HDR sub-rows are locked while HDR is on and the swapchain is not HDR") {
    for (int hdr : {0, 1, 2}) {
        published.active = true;
        opts.hdr = hdr;
        CHECK(lock_hdr_subrow() == nullptr);
    }
    published.active = false;
    opts.hdr = 0;
    CHECK(lock_hdr_subrow() == nullptr);
    for (int hdr : {1, 2}) {
        opts.hdr = hdr;
        REQUIRE(lock_hdr_subrow());
        CHECK(std::strcmp(lock_hdr_subrow(), "hdr_inactive") == 0);
    }
}

TEST_CASE("with HDR off, the swapchain's HDR readiness is probed once and kept until something changes") {
    mkwvk::test_settings().hdr_paper_white = 200, mkwvk::test_settings().hdr_peak_brightness = 1000;
    const std::vector<VkSurfaceFormatKHR> sdr{{VK_FORMAT_B8G8R8A8_UNORM, VK_COLOR_SPACE_SRGB_NONLINEAR_KHR}};
    std::vector<VkSurfaceFormatKHR> hdr = sdr;
    hdr.push_back({VK_FORMAT_A2B10G10R10_UNORM_PACK32, VK_COLOR_SPACE_HDR10_ST2084_EXT});
    auto sdr_because = [&](HdrSdrWhy why) {
        return pick(sdr) == VK_FORMAT_B8G8R8A8_UNORM && !dev.hdr && dev.hdr_sdr_why == why;
    };
    // (1. an SDR-only surface: probed once, published, and no line in the log)
    opts.hdr = 0, windows_says = 0;
    CHECK(sdr_because(hdr_sdr_os_off));
    CHECK((publish_calls == 1 && !published.active && published.sdr_why == hdr_sdr_os_off));
    CHECK((sys_calls == 1 && lines == 0));
    // (2. the swapchain made again on the same surface and monitor: the cached answer, no new Windows query)
    windows_says = 1;
    CHECK(sdr_because(hdr_sdr_os_off));
    CHECK((sys_calls == 1 && lines == 0));
    // (3. the monitor changed: one fresh probe)
    cur_monitor = 0x2;
    CHECK(sdr_because(hdr_sdr_driver));
    CHECK((sys_calls == 2 && lines == 0));
    // (4. the surface changed: one fresh probe)
    dev.surface = (void*)0x2000, windows_says = -1;
    CHECK(sdr_because(hdr_sdr_unknown));
    CHECK((sys_calls == 3 && lines == 0));
    // (5. Recheck HDR: a fresh probe on the same surface and monitor)
    windows_says = 0, recheck_pending = true;
    CHECK(sdr_because(hdr_sdr_os_off));
    CHECK((sys_calls == 4 && lines == 0));
    // (6. an HDR10 surface listed with HDR off: ready, Windows not asked)
    CHECK((pick(hdr) == VK_FORMAT_B8G8R8A8_UNORM && !dev.hdr && dev.hdr_sdr_why == hdr_sdr_none));
    CHECK((sys_calls == 4 && lines == 0));
    // (and back to SDR on the same surface and monitor: the stale answer is dropped, one fresh probe)
    windows_says = 1;
    CHECK(sdr_because(hdr_sdr_driver));
    CHECK((sys_calls == 5 && lines == 0));
    CHECK((pick(hdr) == VK_FORMAT_B8G8R8A8_UNORM && dev.hdr_sdr_why == hdr_sdr_none));
    windows_says = 0;
    CHECK(sdr_because(hdr_sdr_os_off));
    CHECK((sys_calls == 6 && lines == 0));
    // (7. the headset on and off: its own reason, Windows not asked, then one fresh probe)
    headset::is = true;
    CHECK(sdr_because(hdr_sdr_headset));
    CHECK((sys_calls == 6 && lines == 0));
    headset::is = false, windows_says = 1;
    CHECK(sdr_because(hdr_sdr_driver));
    CHECK((sys_calls == 7 && lines == 0));
    // (8. HDR turned on: the HDR10 surface, published active, said once)
    opts.hdr = 1;
    CHECK((pick(hdr) == VK_FORMAT_A2B10G10R10_UNORM_PACK32 && dev.hdr && dev.hdr_sdr_why == hdr_sdr_none));
    CHECK((published.active && published.sdr_why == hdr_sdr_none && lines == 1));
}
