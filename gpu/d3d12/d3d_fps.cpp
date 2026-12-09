// (longshot) The FPS counter's timing hooks (gpu/vk/vk_fps.h) on Direct3D 12. The Vulkan back end's gpu/vk/vk_fps.cpp is
// built on its own internals; in 4.x the counter is the game's fps-counter mod, which reads MkwVkRenderer.frame_stats.
// PORTING: frame_stats is not answered here yet, so these keep the clock and measure nothing, and the performance summary
// (perf_report.cpp) is not written.
#include "../vk/vk_fps.h"
#include "../vk/perf_report.h"

#include <chrono>

namespace mkwvk {

std::atomic<int> fps_level_now{0};
std::atomic<bool> perf_measure{false};
const bool fps_traced = false;

int64_t fps_clock() {
    return std::chrono::duration_cast<std::chrono::nanoseconds>(std::chrono::steady_clock::now().time_since_epoch()).count();
}
void fps_presented() {}
void fps_hold_gap() {}
fps_stats::Frame fps_last_frame() { return {}; }
void fps_wait(int, int64_t) {}
int fps_gpu_wait_kind() { return 0; }
void fps_render_thread() {}
bool fps_render_thread_on() { return false; }
void fps_rt_wait_sum() {}
int64_t fps_rt_waited() { return 0; }
int64_t fps_rt_waited(int) { return 0; }
FpsRtWait::FpsRtWait(int k) : kind(k), t0(0), lane(false) {}
FpsRtWait::~FpsRtWait() {}
FpsFenceWait::FpsFenceWait(bool) : saved(0) {}
FpsFenceWait::~FpsFenceWait() {}
FpsRender::FpsRender() : on(false) {}
FpsRender::~FpsRender() {}
bool perf_report_init() { return false; }
void perf_frame(const fps_stats::Frame&, double, int64_t) {}
void perf_event(int) {}
void perf_report_final(int) {}

}  // namespace mkwvk
