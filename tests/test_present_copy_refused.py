"""A present's copy the driver refuses for want of memory, and drops, no longer freezes the game three presents later.

present_image resets its frame slot's fence (f.done) and submits the copy into the window's image with it, through
submit_or_retry. A copy refused for want of memory on every try (three, or one with RX_VK_SUBMIT_RETRY=0) was dropped, and
present_image went on as if it had been made: the image was presented, its present waiting for a semaphore nothing signals,
and at the slot's next present, three presents later, vkWaitForFences(f.done, UINT64_MAX) waited for a fence nothing would
signal any more. The render thread stopped there with present_image_mu held: no frame again, and no report (the GPU hang watch
reads the timeline, which owed nothing).

present_image's slot fence wait, its acquire up to the command pool's reset, its copy's submit info and everything after the
queue's lock is taken (the submit, frame generation's present ahead, the present) are cut out of gpu/vk/vk_replay.cpp with
the helpers before present_image (the image's fence, the held image, the retired acquires), and compiled against a model of
the queue (a submit's waits, signals and fence, the fence signalled once a wait looks at it) and of a presentation engine
that hands images back at once. Each platform's side of the source's _WIN32 lines is compiled on its own: on Windows the
acquire signals a semaphore too (NVIDIA's; other vendors' Windows code is the Linux side's, its timeout aside). Checked:

- one copy dropped: no wait without end, no image presented without its copy, the frames after it shown, one per present;
- three copies dropped in a row (every slot), and a copy dropped every third present for 60 presents: the same, and no image
  or acquire semaphore lost (the engine's images run out otherwise);
- frame generation's present ahead (present_defer_into): a dropped copy is not handed to present_commit;
- the swapchain made again while the image of a dropped copy is held: its acquire fence and semaphore are not lost.

Not modelled: an image held because the engine has not given it back (#1376) together with a dropped copy, acquire ahead,
the presenter thread's hand-over, the frame log, the overlays and the pop-out windows (what the dropped command buffer held
for them is lost with it).

Broken variants that must fail are in BROKEN below.

No GPU.

python -I -B tests/test_present_copy_refused.py [--cxx clang++]
"""
import argparse
import subprocess
import sys
import tempfile
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent))   # (tests/srccut.py: python -I leaves this folder off the path)
from srccut import between, block   # noqa: E402
from test_present_image_free import platform_side   # noqa: E402

RUN_ALL_ARGS = ["--cxx", "{cxx}"]
ROOT = Path(__file__).resolve().parents[1]

FIXTURE_HEAD = r'''
#include <atomic>
#include <cstdint>
#include <cstdio>
#include <cstring>
#include <mutex>
#include <utility>
#include <vector>
using VkResult = int;
using VkFence = uint64_t; using VkSemaphore = uint64_t; using VkSwapchainKHR = uint64_t; using VkCommandBuffer = uint64_t;
using VkCommandPool = uint64_t; using VkImage = uint64_t; using VkImageView = uint64_t; using VkFormat = int;
struct PresentRect;   // (the helpers' declaration of vk_framegen.cpp's framegen_hudless_for_dlssg)
constexpr uint64_t VK_NULL_HANDLE = 0;
constexpr VkResult VK_SUCCESS = 0, VK_NOT_READY = 1, VK_TIMEOUT = 2, VK_ERROR_OUT_OF_DEVICE_MEMORY = -2,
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
struct FpsRtWait { explicit FpsRtWait(int) {} };
void fps_wait(int, int64_t) {}
int64_t now_ns = 0;
int64_t fps_clock() { return now_ns; }
int dropped_lines = 0;
template<class... T> void logf(const char* f, T...) { if (std::strstr(f, "dropped")) ++dropped_lines; }
int problems = 0;
void problem(const char* what) { if (++problems <= 12) std::printf("FAIL (%s): %s\n", PLATFORM, what); }
struct Lost {};
struct Frozen {};
[[noreturn]] void device_lost() { throw Lost{}; }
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
int next_image = 0, refuse_copies = 0, copies = 0, shown_frames = 0;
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
        problem("every image of the swapchain acquired and none presented: the images of dropped copies never given back");
        throw Frozen{};
    }
    *index = (uint32_t)((next_image + i) % kImages);
    next_image = (int)(*index + 1) % kImages;
    acquired[*index] = true;
    signaled.push_back(fence);
    if (sem) sem_signaled.push_back(sem);
    return VK_SUCCESS;
}
/// (vk_replay.cpp's, made by the GPU: the model's) the copy refused while refuse_copies says so, as a driver short of memory
/// refused it on every try
VkResult submit_or_retry(const VkSubmitInfo2& si, VkFence fence) {
    if (refuse_copies > 0) {
        refuse_copies--;
        return VK_ERROR_OUT_OF_DEVICE_MEMORY;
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
bool frozen = false;
void present() {
    if (frozen) return;
    now_ns += 16000000;
    try {
        present_image(frames, 1);
    } catch (const Frozen&) {
        frozen = true;
    }
}
/// n presents, each copied and shown
void expect_shown(int n, const char* what) {
    const int was = shown_frames;
    for (int i = 0; i < n; i++) present();
    if (!frozen && shown_frames != was + n) problem(what);
}

int main() {
    for (int i = 0; i < 3; i++) {
        frames[i].done = 101 + (uint64_t)i;
        signaled.push_back(frames[i].done);   // (made signaled: vk_replay.cpp's VK_FENCE_CREATE_SIGNALED_BIT)
    }
    expect_shown(6, "before any refusal: not one frame shown each present");
    // 1. one copy dropped: that frame not shown, the ones after it shown, and none waited for without end
    refuse_copies = 1;
    present();
    if (!dropped_lines) problem("a present's copy dropped without a log line saying so");
    expect_shown(9, "after one copy dropped: not one frame shown each present");
    // 2. three dropped in a row, on every slot
    refuse_copies = 3;
    for (int i = 0; i < 3; i++) present();
    expect_shown(9, "after three copies dropped in a row: not one frame shown each present");
    // 3. a copy dropped every third present: nothing lost (the images or the acquire's semaphore)
    for (int i = 0; i < 20; i++) {
        refuse_copies = 1;
        present();
        expect_shown(2, "a copy dropped every third present: the presents between them not shown");
    }
    // 4. frame generation's present ahead: a dropped copy not handed to present_commit
    {
        PendingPresent p;
        present_defer_into = &p;
        refuse_copies = 1;
        present();
        present_defer_into = nullptr;
        if (p.used) problem("a dropped copy handed to present_commit as made (frame generation's present ahead)");
        PendingPresent q;
        present_defer_into = &q;
        present();
        present_defer_into = nullptr;
        if (!frozen && !q.used) problem("a copy made not handed to present_commit (frame generation's present ahead)");
        if (q.used) {
            std::unique_lock qk(dev.present_mu);
            present_out(q.index, qk);
        }
        expect_shown(6, "after frame generation's dropped copy: not one frame shown each present");
    }
    // 5. the swapchain made again while the image of a dropped copy is held: its fence and semaphore not lost
    refuse_copies = 1;
    present();
    dev.swapchain_generation++, dev.swapchain++;
    for (bool& a : acquired) a = false;   // (a new swapchain's images: all free)
    next_image = 0;
    expect_shown(9, "after the swapchain was made again over a dropped copy's image: not one frame shown each present");
    if (!retired_acquires.empty())
        problem("the acquire semaphore of a dropped copy's image, its swapchain made again, never waited for");
    if (!fences_let_go.empty())
        problem("the acquire fence of a dropped copy's image let go as if the engine could still signal it");
    if (frozen) problem("the game frozen");
    if (problems) return 1;
    std::printf("PASS (%s): a dropped present copy is not presented nor waited for; the frames after it shown, one each "
                "present; nothing lost over 25 drops, frame generation's present ahead and a swapchain made again\n", PLATFORM);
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
    ("the slot's fence waited for after its copy was dropped (main before this check)",
     "f.copy_dropped ? VK_SUCCESS : ", ""),
    ("the slot's fence never waited for",
     "f.copy_dropped ? VK_SUCCESS : ", "true ? VK_SUCCESS : "),
    ("the dropped copy's image presented",
     "    if (f.copy_dropped) {", "    if (false) {"),
    ("the dropped copy's image held without its fence marked waited for",
     ".ahead = false, .free = true};", ".ahead = false, .free = false};"),
    ("the acquire's semaphore not given back at a dropped copy",
     "        std::swap(f.acquired, acquire_semaphore);   // (not waited for:", "        (void)0;   // ("),
    ("a held free image's fence let go with its swapchain",
     "    if (was_free || image_free(0)) return;", "    if (image_free(0)) return;"),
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
    """Whether the fixture compiled and passed (None: it did not compile)"""
    cpp, exe = Path(temp) / (name + ".cpp"), Path(temp) / (name + ".exe")
    cpp.write_text(fixture(replay, windows), encoding="utf-8")
    c = subprocess.run([cxx, "-std=c++20", "-O1", "-Wall", "-Wextra", "-Werror", "-Wno-unused-variable",
                        "-Wno-unused-parameter", "-Wno-unused-function", "-Wno-missing-field-initializers", str(cpp), "-o",
                        str(exe)], capture_output=quiet, text=True)
    if c.returncode:
        print("FAIL (%s): the fixture does not compile" % name)
        return None
    return subprocess.run([str(exe)], timeout=60, capture_output=quiet, text=True).returncode == 0


def main():
    p = argparse.ArgumentParser(description=__doc__)
    p.add_argument("--source", type=Path, default=ROOT)
    p.add_argument("--cxx", default="clang++")
    a = p.parse_args()
    replay = (a.source / "gpu/vk/vk_replay.cpp").read_text(encoding="utf-8")
    failed = False
    with tempfile.TemporaryDirectory(prefix="present-copy-refused-") as temp:
        for windows in (True, False):
            failed |= not build_and_run(a.cxx, replay, windows, temp, "Windows" if windows else "Linux")
        for what, old, new in BROKEN:
            if replay.count(old) != 1:
                print("FAIL: the broken variant '%s' finds its place %d times, not once (the source changed?)" % (what, replay.count(old)))
                failed = True
                continue
            ran = [build_and_run(a.cxx, replay.replace(old, new), windows, temp, "broken", quiet=True) for windows in (True, False)]
            if None in ran or all(ran):
                print("FAIL: the broken variant '%s' %s" % (what, "does not compile" if None in ran else
                                                            "passes: the check does not see it"))
                failed = True
            else:
                print("ok: the broken variant '%s' fails" % what)
    raise SystemExit(1 if failed else 0)


if __name__ == "__main__":
    main()
