"""A present's copy the driver refuses on every try is never dropped: the game ends with a report instead of freezing.

present_image resets its frame slot's fence (f.done) and submits the copy into the window's image with it, through
submit_or_retry. A copy refused on every try (for want of memory, three tries, or one with RX_VK_SUBMIT_RETRY=0) was
dropped, and present_image went on as if it had been made: the image was presented, its present waiting for a semaphore
nothing signals, and at the slot's next present, three presents later, vkWaitForFences(f.done, UINT64_MAX) waited for a
fence nothing would signal any more. The render thread stopped there with present_image_mu held: no frame again, and no
report (the GPU hang watch reads the timeline, which owed nothing).

Dropping the copy is not safe either: its command buffer holds more than the copy (the overlays' uploads, the first layouts
of the output images made for it, the pop-outs' reads), all counted as made once recorded. So a copy refused on every try
ends the game with a report (replay_fatal).

present_image's slot fence wait, its acquire up to the command pool's reset, its copy's submit info and everything after the
queue's lock is taken (the submit, frame generation's present ahead, the present) are cut out of gpu/vk/vk_replay.cpp with
the helpers before present_image (the image's fence, the held image, the retired acquires), and compiled against a model of
the queue (a submit's waits, signals and fence, the fence signalled once a wait looks at it; submit_or_retry's tries as one
call, refused on every try when asked) and of a presentation engine that hands images back at once. Each platform's side
of the source's _WIN32 lines is compiled on its own (on Windows the acquire signals a semaphore too, NVIDIA's). Checked:

- a copy refused for want of device memory, or of host memory, or for another reason: the game ends with a report and a log
  line, the image not presented, no wait without end;
- the same with frame generation's present ahead (present_defer_into): the refused copy not handed to present_commit;
- the frames before it shown, one per present, a present ahead's among them.

Not modelled: submit_or_retry's tries themselves (tests/test_submit_oom.py), the present gate, the presenter thread's
hand-over, the frame log, what the command buffer holds besides the copy, and RX_VK_TEST_SUBMIT_REFUSE.

Broken variants that must fail are in BROKEN below.

No GPU.

python -I -B tests/test_present_copy_refused.py [--cxx "<compiler command>"]
"""
import argparse
import subprocess
import sys
import tempfile
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent))   # (tests/srccut.py: python -I leaves this folder off the path)
from compiler_command import compiler_command, parse_compiler   # noqa: E402
from srccut import between, block   # noqa: E402
from test_present_image_free import platform_side   # noqa: E402

RUN_ALL_ARGS = ["--cxx", "{cxx_command}"]
ROOT = Path(__file__).resolve().parents[1]
INCLUDE = ROOT / "gpu/vk"

FIXTURE_HEAD = r'''
#include <atomic>
#include <cstdint>
#include <cstdio>
#include <cstring>
#include <mutex>
#include <string>
#include <utility>
#include <vector>
using VkResult = int;
using VkFence = uint64_t; using VkSemaphore = uint64_t; using VkSwapchainKHR = uint64_t; using VkCommandBuffer = uint64_t;
using VkCommandPool = uint64_t; using VkImage = uint64_t; using VkImageView = uint64_t; using VkFormat = int;
struct PresentRect;   // (the helpers' declaration of vk_framegen.cpp's framegen_hudless_for_dlssg)
constexpr uint64_t VK_NULL_HANDLE = 0;
constexpr VkResult VK_SUCCESS = 0, VK_NOT_READY = 1, VK_TIMEOUT = 2, VK_ERROR_OUT_OF_HOST_MEMORY = -1,
    VK_ERROR_OUT_OF_DEVICE_MEMORY = -2, VK_ERROR_UNKNOWN = -13,
    VK_ERROR_DEVICE_LOST = -4, VK_ERROR_SURFACE_LOST_KHR = -1000000000, VK_SUBOPTIMAL_KHR = 1000001003,
    VK_ERROR_OUT_OF_DATE_KHR = -1000001004, VK_ERROR_FULL_SCREEN_EXCLUSIVE_MODE_LOST_EXT = -1000255000;
constexpr int VK_TRUE = 1, VK_STRUCTURE_TYPE_FENCE_CREATE_INFO = 8, VK_STRUCTURE_TYPE_SEMAPHORE_CREATE_INFO = 9,
    VK_STRUCTURE_TYPE_SEMAPHORE_SUBMIT_INFO = 1000314005, VK_STRUCTURE_TYPE_COMMAND_BUFFER_SUBMIT_INFO = 1000314006,
    VK_STRUCTURE_TYPE_SUBMIT_INFO_2 = 1000314004;
constexpr uint64_t VK_PIPELINE_STAGE_2_ALL_COMMANDS_BIT = 0x10000;
struct VkFenceCreateInfo { int sType; const void* pNext = nullptr; int flags = 0; };
struct VkSemaphoreCreateInfo { int sType; };
struct VkSemaphoreSubmitInfo { int sType; const void* pNext = nullptr; VkSemaphore semaphore = 0; uint64_t value = 0;
    uint64_t stageMask = 0; uint32_t deviceIndex = 0; };
struct VkCommandBufferSubmitInfo { int sType; const void* pNext = nullptr; VkCommandBuffer commandBuffer = 0; uint32_t deviceMask = 0; };
struct VkSubmitInfo2 { int sType; const void* pNext = nullptr; int flags = 0; uint32_t waitSemaphoreInfoCount = 0;
    const VkSemaphoreSubmitInfo* pWaitSemaphoreInfos = nullptr; uint32_t commandBufferInfoCount = 0;
    const VkCommandBufferSubmitInfo* pCommandBufferInfos = nullptr; uint32_t signalSemaphoreInfoCount = 0;
    const VkSemaphoreSubmitInfo* pSignalSemaphoreInfos = nullptr; };
struct Extent { uint32_t width = 1920, height = 1080; };
struct QueueLock { bool held = false; void lock() { held = true; } void unlock() { held = false; } };   // (dev.present_mu)
enum class Sw { acquire_ahead };
struct Policy { bool acquire_ahead = false; bool set(Sw) const { return false; } };
constexpr int kImages = 4;
struct Device { int device = 1; VkSwapchainKHR swapchain = 1; uint64_t swapchain_generation = 0; Extent swap_extent;
    struct { uint32_t vendorID = 0x10de; } props;   // (NVIDIA's: on Windows the acquire signals a semaphore too)
    std::vector<VkSemaphore> swap_rendered{901, 902, 903, 904}; QueueLock present_mu; Policy policy; } dev;
namespace fps_stats { enum { kGpuWait, kPace }; }
namespace gpu_wait_stats { struct Exclude { Exclude() {} }; }
namespace ui { void popouts_fence_done(VkFence) {} }
#include "submit_retry.h"
struct FpsRtWait { explicit FpsRtWait(int) {} };
void fps_wait(int, int64_t) {}
int64_t now_ns = 0;
int64_t fps_clock() { return now_ns; }
int refused_lines = 0;
template<class... T> void logf(const char* f, T...) { if (std::strstr(f, "refused")) ++refused_lines; }
int problems = 0;
void problem(const char* what) { if (++problems <= 12) std::printf("FAIL (%s): %s\n", PLATFORM, what); }
struct Lost {};
struct Frozen {};
[[noreturn]] void device_lost(const char* = nullptr) { throw Lost{}; }   // (the report, then the process ends)
std::string fatal_why;
[[noreturn]] void replay_fatal(const char* why) { fatal_why = why ? why : ""; throw Lost{}; }
void present_thread_drain() {}
bool invalidate_lost_surface(VkResult) { return true; }
bool swapchain_made_ready() { return true; }
void retire_swapchain() {}
bool create_swapchain(uint32_t, uint32_t) { return true; }

// ---- the queue and the presentation engine. A fence or a semaphore is signalled once its submit or acquire is made (the
// GPU and the engine are done by the next look). An acquire hands the next image not acquired back at once ----
template<class T> bool has(const std::vector<T>& v, T x) { for (T y : v) if (y == x) return true; return false; }
template<class T> void drop(std::vector<T>& v, T x) { for (size_t i = 0; i < v.size(); i++) if (v[i] == x) { v.erase(v.begin() + (long)i); return; } }
std::vector<VkFence> signaled;          // (fences signalled)
std::vector<VkFence> in_flight;         // (fences of copies submitted, signalled once a wait looks at them: the GPU's time)
std::vector<VkSemaphore> sem_signaled;  // (binary semaphores signalled and not waited for yet)
bool acquired[kImages];
int next_image = 0, copies = 0, shown_frames = 0;
VkResult refuse_with = VK_SUCCESS;   // (the next copy refused on every try with it)
uint64_t next_handle = 500;
VkResult vkCreateSemaphore(int, const VkSemaphoreCreateInfo*, void*, VkSemaphore* made) { *made = ++next_handle; return VK_SUCCESS; }
void vkDestroySemaphore(int, VkSemaphore s, void*) { drop(sem_signaled, s); }
VkResult vkCreateFence(int, const VkFenceCreateInfo*, void*, VkFence* made) { *made = ++next_handle; return VK_SUCCESS; }
void vkDestroyFence(int, VkFence, void*) {}
VkResult vkWaitForFences(int, uint32_t, const VkFence* f, int, uint64_t timeout) {
    if (has(in_flight, *f)) drop(in_flight, *f), signaled.push_back(*f);
    if (has(signaled, *f)) return VK_SUCCESS;
    if (timeout == UINT64_MAX) {
        problem("a wait without end for the fence of a copy that was never submitted: the game frozen, with no report");
        throw Frozen{};
    }
    now_ns += (int64_t)timeout;
    return VK_TIMEOUT;
}
VkResult vkResetFences(int, uint32_t, const VkFence* f) {
    if (has(in_flight, *f)) problem("a fence reset while its copy may still run (VUID-vkResetFences-pFences-01123)");
    drop(in_flight, *f);
    drop(signaled, *f);
    return VK_SUCCESS;
}
VkResult vkEndCommandBuffer(VkCommandBuffer) { return VK_SUCCESS; }
VkResult vkAcquireNextImageKHR(int, VkSwapchainKHR, uint64_t, VkSemaphore sem, VkFence fence, uint32_t* index) {
    if (!fence || has(signaled, fence)) problem("the acquire's fence is signaled (VUID-vkAcquireNextImageKHR-fence-01287)");
    if (sem && has(sem_signaled, sem))
        problem("the acquire's semaphore still has a signal nothing waited for (VUID-vkAcquireNextImageKHR-semaphore-01286)");
    int i = 0;
    while (i < kImages && acquired[(next_image + i) % kImages]) i++;
    if (i == kImages) {
        problem("every image of the swapchain acquired and none presented: the images of refused copies never given back");
        throw Frozen{};
    }
    *index = (uint32_t)((next_image + i) % kImages);
    next_image = (int)(*index + 1) % kImages;
    acquired[*index] = true;
    signaled.push_back(fence);
    if (sem) sem_signaled.push_back(sem);
    return VK_SUCCESS;
}
/// (vk_replay.cpp's, made by the GPU: the model's) its tries, refused on every one when refuse_with says so. A refused
/// submit changes nothing: its waits, signals and fence untouched
VkResult submit_or_retry(const VkSubmitInfo2& si, VkFence fence) {
    if (const VkResult r = refuse_with) {
        refuse_with = VK_SUCCESS;
        return r;
    }
    for (uint32_t i = 0; i < si.waitSemaphoreInfoCount; i++) {
        const VkSemaphore s = si.pWaitSemaphoreInfos[i].semaphore;
        if (!has(sem_signaled, s)) problem("a copy waits for a semaphore nothing signals");
        drop(sem_signaled, s);
    }
    for (uint32_t i = 0; i < si.signalSemaphoreInfoCount; i++) {
        const VkSemaphore s = si.pSignalSemaphoreInfos[i].semaphore;
        if (has(sem_signaled, s)) problem("a copy signals a semaphore whose signal nothing waited for");
        sem_signaled.push_back(s);
    }
    if (has(signaled, fence) || has(in_flight, fence))
        problem("a copy submitted with its fence signaled or in use (VUID-vkQueueSubmit2-fence-04894)");
    in_flight.push_back(fence);
    copies++;
    return VK_SUCCESS;
}
// (frame generation's present ahead, NVIDIA Reflex, AMD Anti-Lag 2, DLSS-G: none here)
struct PendingPresent { bool used = false; uint32_t index = 0; VkFence done = 0; VkSwapchainKHR swapchain = 0;
    uint64_t reflex_frame = 0, antilag_frame = 0, swapchain_generation = 0; };
PendingPresent* present_defer_into = nullptr;
struct OutputTrialSource { uint64_t generation = 0; };
uint64_t reflex_present_frame = 0, antilag_present_frame = 0;
void reflex_submit_ends() {}
const void* reflex_submit_id(const void*, uint64_t) { return nullptr; }
bool async_on() { return false; }
bool dlssg_active() { return false; }
void dlssg_hold(int64_t, int64_t) {}
void dlssg_before_present(bool) {}
int64_t present_shown_at = 0, present_shown_wait = 0;
bool present_acquire_ahead = false;
bool acquire_ahead_wanted() { return false; }
VkFence present_copy_done = VK_NULL_HANDLE;
struct { VkFence copy_fence = VK_NULL_HANDLE; } probe;
bool framelog_on() { return false; }
struct LogSlot { bool used = false; };
LogSlot log_slots[8];
/// The image's present, by the presenter or at once: it waits for the copy's semaphore, and gives the image back
bool present_out(uint32_t index, std::unique_lock<QueueLock>&, OutputTrialSource = {}, bool = false) {
    if (!has(sem_signaled, dev.swap_rendered[index]))
        problem("an image presented whose copy was never submitted: its present waits for a semaphore nothing signals");
    drop(sem_signaled, dev.swap_rendered[index]);
    if (!acquired[index]) problem("an image presented that is not acquired");
    acquired[index] = false;
    shown_frames++;
    return true;
}
'''

FIXTURE_TAIL = r'''
@@FRAME@@;
uint32_t frame_index = 0;
void present_image(Frame* frames, VkImage src) {
    const uint32_t slot = frame_index % 3;   // (3 slots: frame generation off)
    Frame& f = frames[slot];
    const int log_slot = (int)slot;
    frame_index = (slot + 1) % 3;
    const OutputTrialSource trial;
    const bool preview_path = false;
    const int64_t fence_t0 = 0;
@@WAIT@@
@@ACQUIRE@@
@@SUBMIT@@
    std::unique_lock qk(dev.present_mu);
@@AFTER@@

Frame frames[3];
bool frozen = false, lost = false;
void present() {
    if (frozen || lost) return;
    now_ns += 16000000;
    try {
        present_image(frames, 1);
    } catch (const Frozen&) {
        frozen = true;
    } catch (const Lost&) {
        lost = true;
    }
}
/// n presents, each copied and shown
void expect_shown(int n, const char* what) {
    const int was = shown_frames;
    for (int i = 0; i < n; i++) present();
    if (!frozen && shown_frames != was + n) problem(what);
}
/// a present whose copy is refused on every try: the game ends with a report, its image not presented
void expect_ended(VkResult refused, const char* what) {
    const int was = shown_frames, lines = refused_lines;
    refuse_with = refused;
    present();
    if (!lost) problem(what);
    if (shown_frames != was) problem("a refused copy's image presented");
    if (lost && refused_lines == lines) problem("the game ended over a refused copy without a log line saying so");
    if (lost) {
        char code[32];
        std::snprintf(code, sizeof code, "VkResult %d", (int)refused);
        if (fatal_why.find(code) == std::string::npos) problem("the fatal's reason does not name the VkResult");
        const bool host = fatal_why.find("out of host memory") != std::string::npos;
        const bool device = fatal_why.find("out of graphics memory") != std::string::npos;
        if (host != (refused == VK_ERROR_OUT_OF_HOST_MEMORY) || device != (refused == VK_ERROR_OUT_OF_DEVICE_MEMORY))
            problem("the fatal's reason names out of memory wrongly for this refusal");
    }
}

int main(int argc, char** argv) {
    for (int i = 0; i < 3; i++) {
        frames[i].done = 101 + (uint64_t)i;
        signaled.push_back(frames[i].done);   // (made signaled: vk_replay.cpp's VK_FENCE_CREATE_SIGNALED_BIT)
    }
    expect_shown(6, "before any refusal: not one frame shown each present");
    {   // frame generation's present ahead: a copy made handed to present_commit
        PendingPresent p;
        present_defer_into = &p;
        present();
        present_defer_into = nullptr;
        if (!p.used) problem("a copy made not handed to present_commit (present ahead)");
        else {
            std::unique_lock qk(dev.present_mu);
            present_out(p.index, qk);
        }
    }
    expect_shown(4, "not one frame shown each present");
    const int mode = argc > 1 ? argv[1][0] - '0' : 0;
    const VkResult refused = mode == 1 ? VK_ERROR_OUT_OF_HOST_MEMORY : mode == 2 ? VK_ERROR_UNKNOWN : VK_ERROR_OUT_OF_DEVICE_MEMORY;
    PendingPresent ahead;
    if (mode == 3) present_defer_into = &ahead;   // (frame generation's present ahead: the refused copy's)
    expect_ended(refused, "a copy refused on every try: the game neither shows it nor ends with a report");
    present_defer_into = nullptr;
    if (ahead.used) problem("a refused copy handed to present_commit (frame generation's present ahead)");
    if (ahead.used && !lost) {
        std::unique_lock qk(dev.present_mu);
        present_out(ahead.index, qk);
    }
    for (int i = 0; i < 3; i++) present();   // (only where the game went on: the refused copy's slot again)
    if (frozen) problem("the game frozen");
    if (problems) return 1;
    std::printf("PASS (%s, VkResult %d%s): a copy refused on every try ends the game with a report, never presented without "
                "it nor waited for without end\n", PLATFORM, refused, mode == 3 ? ", present ahead" : "");
    return 0;
}
'''

PRESENT = ("void present_image_with_trial(VkImage src, uint32_t sw, uint32_t sh, const int crop[4], VkImageView view,\n"
           "                              bool source_srgb, bool allow_scale, OutputTrialSource trial, VkFormat framegen_format) {")
WAIT = ("    const VkResult copy_ready", "    framelog_collect(log_slot);")
ACQUIRE = ("    uint32_t index = 0;", "    if (vkResetCommandPool(dev.device, f.pool, 0)")
SUBMIT = ("    if (vkEndCommandBuffer(f.cmd) == VK_ERROR_DEVICE_LOST) device_lost();", "    std::unique_lock qk(dev.present_mu);")
AFTER = "    reflex_submit_ends();"

# (what it breaks, the source's text, what it is replaced with): each must fail
BROKEN = [
    ("a refused copy presented anyway (main before this check)",
     "    if (res != VK_SUCCESS) {\n        logf(\"vk: the window's copy", "    if (false) {\n        logf(\"vk: the window's copy"),
    ("only a refusal for want of memory ends the game",
     "    if (res != VK_SUCCESS) {\n        logf(\"vk: the window's copy",
     "    if (submit_retry::refused_for_memory((int)res)) {\n        logf(\"vk: the window's copy"),
    ("only a refusal for want of device memory ends the game",
     "    if (res != VK_SUCCESS) {\n        logf(\"vk: the window's copy",
     "    if (res == VK_ERROR_OUT_OF_DEVICE_MEMORY) {\n        logf(\"vk: the window's copy"),
    ("a refused copy handed to frame generation's present ahead",
     "    if (res != VK_SUCCESS) {\n        logf(\"vk: the window's copy",
     "    if (res != VK_SUCCESS && !present_defer_into) {\n        logf(\"vk: the window's copy"),
    ("a refused copy logged but the game not ended",
     "        replay_fatal(why);\n    }\n    if (present_defer_into)", "    }\n    if (present_defer_into)"),
]


def fixture(replay, windows):
    present = block(replay, PRESENT)
    after = present[present.index(AFTER):]
    if present.count(AFTER) != 1:
        raise SystemExit("FAIL: '%s' is in present_image_with_trial %d times, not once" % (AFTER.strip(), present.count(AFTER)))
    helpers = between(replay, "static VkFence acquire_fence = VK_NULL_HANDLE;", "void present_image(VkImage src,")
    body = (FIXTURE_TAIL.replace("@@WAIT@@", between(present, *WAIT))
            .replace("@@ACQUIRE@@", platform_side(between(present, *ACQUIRE), windows))
            .replace("@@SUBMIT@@", between(present, *SUBMIT))
            .replace("@@AFTER@@", after)
            .replace("@@FRAME@@", block(replay, "struct Frame {")))
    return ('#define PLATFORM "%s"\n' % ("Windows" if windows else "Linux") + FIXTURE_HEAD
            + platform_side(helpers, windows) + body)


def build_and_run(cxx, replay, windows, temp, name, quiet=False):
    """Whether the fixture compiled and passed, its copy refused for want of device memory, of host memory, or for another
    reason, or with frame generation's present ahead (None: it did not compile)"""
    cpp, exe = Path(temp) / (name + ".cpp"), Path(temp) / (name + ".exe")
    cpp.write_text(fixture(replay, windows), encoding="utf-8")
    c = subprocess.run([*cxx, "-std=c++20", "-O1", "-Wall", "-Wextra", "-Werror", "-Wno-unused-variable",
                        "-Wno-unused-parameter", "-Wno-unused-function", "-Wno-missing-field-initializers", "-I" + str(INCLUDE), str(cpp), "-o",
                        str(exe)], capture_output=quiet, text=True)
    if c.returncode:
        print("FAIL (%s): the fixture does not compile" % name)
        return None
    return all([subprocess.run([str(exe), mode], timeout=60, capture_output=quiet, text=True).returncode == 0
                for mode in ("0", "1", "2", "3")])


def main():
    p = argparse.ArgumentParser(description=__doc__)
    p.add_argument("--source", type=Path, default=ROOT)
    p.add_argument("--cxx", help="the C++ compiler command (default: CXX, else clang++ or g++)")
    a = p.parse_args()
    cxx = parse_compiler(a.cxx) if a.cxx else compiler_command("CXX", "clang++", "g++")
    if not cxx or not cxx[0]:
        print("FAIL: no C++ compiler (--cxx, CXX, clang++ or g++)")
        raise SystemExit(1)
    global INCLUDE
    INCLUDE = a.source / "gpu/vk"   # (submit_retry.h)
    replay = (INCLUDE / "vk_replay.cpp").read_text(encoding="utf-8")
    failed = False
    with tempfile.TemporaryDirectory(prefix="present-copy-refused-") as temp:
        for windows in (True, False):
            failed |= not build_and_run(cxx, replay, windows, temp, "Windows" if windows else "Linux")
        for what, old, new in BROKEN:
            if replay.count(old) != 1:
                print("FAIL: the broken variant '%s' finds its place %d times, not once (the source changed?)" % (what, replay.count(old)))
                failed = True
                continue
            ran = [build_and_run(cxx, replay.replace(old, new), windows, temp, "broken", quiet=True) for windows in (True, False)]
            if None in ran or all(ran):
                print("FAIL: the broken variant '%s' %s" % (what, "does not compile" if None in ran else
                                                            "passes: the check does not see it"))
                failed = True
            else:
                print("ok: the broken variant '%s' fails" % what)
    raise SystemExit(1 if failed else 0)


if __name__ == "__main__":
    main()
