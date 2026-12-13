// (longshot) The frame statistics on Direct3D 12: the FPS counter is the game's fps-counter mod (longshot/stats), which reads
// MkwVkRenderer.frame_stats and frame_samples (game/settings_caps.h LsFrameStats, LsStatsColumn). The Vulkan back end answers
// them from gpu/vk/vk_fps.cpp's ring and vk_stats.cpp, built on its own internals; this file is the same answers for this back
// end, on the same ring and rules (gpu/vk/fps_stats.h: the frames, their summaries, the 1% low, the graph's slots, the target
// frame time):
//   - a frame ends at the game's present (fps_presented, d3d_api.cpp), its time present to present; the renderer's part the
//     entries that replay or wait on the game's thread (FpsRender, d3d_api.cpp), the game's the rest; the GPU's time from this
//     back end's timestamps (gpu_time_total), when they run;
//   - the frames shown beside the game's: XeSS-FG's made frames (options_note_made_frames, d3d_xefg.cpp);
//   - the numbers worked out when the mod asks (about four times a second), not each present.
// Not measured here: the Breakdown's waits (the GPU's, the pacing's), the render thread's parts, the shaders built and draws
// left out, the Dev lines but VRAM; the performance summary (perf_report.cpp) is not written.
#include "d3d_internal.h"
#include "d3d_options.h"
#include "d3d_xefg.h"

#include "../vk/fps_stats.h"
#include "../vk/vk_fps.h"
#include "../vk/perf_report.h"
#include "../vk/vk_progress.h"   // (version_text)
#include "../../game/game.h"   // (game/settings_caps.h)

#include <intrin.h>

#include <algorithm>
#include <atomic>
#include <chrono>
#include <cstdio>
#include <cstring>
#include <mutex>
#include <string>

namespace mkwvk {

std::atomic<int> fps_level_now{0};
std::atomic<bool> perf_measure{false};
const bool fps_traced = false;

int64_t fps_clock() {
    return std::chrono::duration_cast<std::chrono::nanoseconds>(std::chrono::steady_clock::now().time_since_epoch()).count();
}

namespace {
namespace fs = fps_stats;
std::mutex ring_mu;
fs::Ring<fs::kRing> ring;   // (ring_mu)
std::atomic<int64_t> render_ns{0};   // (the game's thread's time in the renderer's entries so far: FpsRender)
std::atomic<int> made_last{0};       // (XeSS-FG's made frames at the last present: shown beside the game's)
uint8_t made_of[fs::kRing];          // (ring_mu) those of each frame of the ring, at the frame's place in it

/// (ring_mu held) The frames made beside the newest `frames` of the ring: counted over the window the game's are, as a present
/// XeSS-FG makes none for (no depth and motion, a camera cut) shows the game's alone
int made_beside(int frames) {
    int n = 0;
    for (int i = 0; i < std::min(frames, ring.size()); i++) n += made_of[(ring.pushed - 1 - (uint64_t)i) & (fs::kRing - 1)];
    return n;
}
thread_local int render_depth = 0;
std::atomic<int64_t> waited_ns[fps_stats::kParts] = {};   // (FpsWait's waits so far by part: the present's, d3d_present.cpp)
}  // namespace

void fps_presented() {
    static int64_t last_at = 0, last_render = 0, last_gpu = 0, last_waited[fs::kParts] = {};
    const int64_t now = fps_clock(), r = render_ns.load(std::memory_order_relaxed), g = d3d::gpu_time_total();
    double waited[fs::kParts] = {};   // (ms since the frame before; inside the renderer's entries, so taken out of its time)
    double waits = 0;
    for (int p = 0; p < fs::kParts; p++) {
        const int64_t w = waited_ns[p].load(std::memory_order_relaxed);
        waited[p] = std::max<int64_t>(0, w - last_waited[p]) / 1e6, waits += waited[p], last_waited[p] = w;
    }
    if (last_at && now > last_at) {
        fs::Frame f;
        f.at_ns = now;
        fs::split(f, (now - last_at) / 1e6, std::max(0.0, (r - last_render) / 1e6 - waits), waited[fs::kGpuWait],
                  waited[fs::kPace], waited[fs::kWaitRender], waited[fs::kWaitGpu], 0, 0, waited[fs::kWaitMain]);
        f.gpu_ms = (float)std::max(0.0, (g - last_gpu) / 1e6);
        const int made = d3d::xefg_making() ? made_last.load(std::memory_order_relaxed) : 0;
        std::lock_guard<std::mutex> lk(ring_mu);
        made_of[ring.pushed & (fs::kRing - 1)] = (uint8_t)std::min(made, 255);
        ring.push(f);
    }
    last_at = now, last_render = r, last_gpu = g;
}
void fps_hold_gap() {}
fps_stats::Frame fps_last_frame() {
    std::lock_guard<std::mutex> lk(ring_mu);
    return ring.size() ? ring.back(0) : fs::Frame{};
}
void fps_wait(int part, int64_t ns) {
    if (part >= 0 && part < fs::kParts && ns > 0) waited_ns[part].fetch_add(ns, std::memory_order_relaxed);
}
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
FpsRender::FpsRender() : on(true) {
    if (render_depth++ == 0) t0 = fps_clock();
}
FpsRender::~FpsRender() {
    if (--render_depth == 0) render_ns.fetch_add(fps_clock() - t0, std::memory_order_relaxed);
}
bool perf_report_init() { return false; }
void perf_frame(const fps_stats::Frame&, double, int64_t) {}
void perf_event(int) {}
void perf_report_final(int) {}

}  // namespace mkwvk

namespace d3d {

void options_note_made_frames(int n) { mkwvk::made_last.store(std::max(0, n), std::memory_order_relaxed); }

namespace {
namespace fs = mkwvk::fps_stats;

void put(char* out, size_t n, const std::string& t) {
    size_t k = std::min(t.size(), n - 1);
    while (k > 0 && k < t.size() && ((unsigned char)t[k] & 0xC0) == 0x80) k--;
    memcpy(out, t.data(), k);
    out[k] = 0;
}

/// The processor's name without its marks, clock and core count (vk_stats.cpp hardware_cpu_name's rules)
std::string cpu_text() {
    int v[4];
    unsigned r[12] = {};
    __cpuid(v, (int)0x80000000);
    if ((unsigned)v[0] < 0x80000004u) return "";
    for (unsigned k = 0; k < 3; k++) {
        __cpuid(v, (int)(0x80000002u + k));
        for (int j = 0; j < 4; j++) r[k * 4 + j] = (unsigned)v[j];
    }
    char name[49] = {};
    memcpy(name, r, 48);
    std::string t = name;
    for (const char* mark : {"(R)", "(TM)", "(tm)"})
        for (size_t at; (at = t.find(mark)) != std::string::npos;) t.erase(at, strlen(mark));
    if (const size_t at = t.find(" @ "); at != std::string::npos) t.erase(at);
    for (const char* end : {" Processor", " CPU"}) {
        while (!t.empty() && t.back() == ' ') t.pop_back();
        const size_t n = strlen(end);
        if (t.size() > n && t.compare(t.size() - n, n, end) == 0) t.erase(t.size() - n);
    }
    if (const size_t sp = t.rfind(' '); sp != std::string::npos && t.size() > 5 && t.compare(t.size() - 5, 5, "-Core") == 0)
        t.erase(sp);
    std::string out;
    for (char ch : t)
        if (ch != ' ' || (!out.empty() && out.back() != ' ')) out += ch;
    while (!out.empty() && out.back() == ' ') out.pop_back();
    return out;
}

/// The GPU's name without its marks (vk_stats.cpp hardware_gpu_name's)
std::string gpu_text() {
    std::string t = dev.name;
    for (const char* mark : {"(R)", "(TM)", "(tm)"})
        for (size_t at; (at = t.find(mark)) != std::string::npos;) t.erase(at, strlen(mark));
    while (!t.empty() && t.back() == ' ') t.pop_back();
    return t;
}

/// The driver as its maker numbers it (#2040's driver_label): NVIDIA's 581.57 out of 32.0.15.8157, Intel's 101.9175 out of
/// 32.0.101.9175, then Direct3D 12
std::string driver_text() {
    unsigned a = 0, b = 0, c = 0, d = 0;
    char end = 0;
    const char* who = dev.vendor == 0x10de ? "NVIDIA" : dev.vendor == 0x8086 ? "Intel" : dev.vendor == 0x1002 ? "AMD" : "";
    char out[96];
    if (sscanf(dev.driver.c_str(), "%u.%u.%u.%u%c", &a, &b, &c, &d, &end) != 4 || c > 99999 || d > 99999)
        snprintf(out, sizeof out, "%s%s%s", who, *who ? " " : "", dev.driver.empty() ? "?" : dev.driver.c_str());
    else if (dev.vendor == 0x10de) {
        const unsigned n = (c % 10) * 10000 + d;
        snprintf(out, sizeof out, "NVIDIA %u.%02u", n / 100, n % 100);
    } else {
        snprintf(out, sizeof out, "%s%s%u.%u", who, *who ? " " : "", c, d);
    }
    return std::string(out) + ", Direct3D 12";
}

/// The FPS counter's target frame time, ms: the Game frame rate cap's (HOS_FPS_MAX over it), or the display's refresh with
/// V-Sync On and no frame generation when that is slower (vk_stats.cpp fps_target_ms)
double target_ms() {
    static const int env_max = getenv("HOS_FPS_MAX") ? std::max(1, atoi(getenv("HOS_FPS_MAX"))) : 0;
    const LsSettings& s = settings_now();
    const int cap = fs::cap_rate(s.frame_rate_cap, env_max, s.frame_rate_cap_custom);
    const bool fifo = s.vsync == 1 && !xefg_making();
    return fs::target_ms_for(cap, fifo, fifo ? (display_mhz() + 500) / 1000 : 0);
}

}  // namespace

int stats_fill(LsFrameStats* out, int detail) {
    if (!out) return 0;
    *out = LsFrameStats{};
    out->size = sizeof *out;
    out->layout = LS_CAPS_LAYOUT;
    // (the level the answer is at: the most any reader asked within the last second, as gpu/vk/vk_stats.cpp: the graph's
    //  and the footer's reads ask with 0, "nothing more", and still want the counter's columns and names)
    static std::atomic<int> asked{0};
    static std::atomic<int> held{0};             // (what the second before asked)
    static std::atomic<int64_t> window_at{0};
    const int64_t now = mkwvk::fps_clock();
    if (int64_t at = window_at.load(std::memory_order_relaxed);
        (now - at >= fs::kSecond || now < at) && window_at.compare_exchange_strong(at, now, std::memory_order_relaxed))
        held.store(asked.exchange(0, std::memory_order_relaxed), std::memory_order_relaxed);
    if (detail > 0) {
        int was = asked.load(std::memory_order_relaxed), want;
        do want = std::max(was & 15, detail & 15) | ((was | detail) & LS_STATS_RENDER);
        while (want != was && !asked.compare_exchange_weak(was, want, std::memory_order_relaxed));
    }
    const int a = asked.load(std::memory_order_relaxed), h = held.load(std::memory_order_relaxed);
    const int level = fs::level_of(std::max(a & 15, h & 15));
    out->detail = (uint32_t)(level | ((a | h) & LS_STATS_RENDER));
    mkwvk::fps_level_now.store(level, std::memory_order_relaxed);
    std::lock_guard<std::mutex> lk(mkwvk::ring_mu);
    const fs::Summary half = fs::summarize(mkwvk::ring, now, fs::kSecond / 2, level >= fs::kFrameTime ? fs::kLowWindow : 0);
    const int made = mkwvk::made_beside(half.frames);
    out->framegen = made > 0;
    out->game_fps = half.frames / 0.5;
    out->fps = (half.frames + made) / 0.5;
    if (out->framegen) put(out->framegen_by, sizeof out->framegen_by, "XeSS FG");
    out->target_ms = target_ms();
    if (level >= fs::kFrameTime) {
        out->frames = (uint32_t)half.frames;
        out->frame_ms = half.frames ? half.avg_ms : 0;
        out->low_fps = half.low_fps;
    }
    if (level >= fs::kBreakdown) {
        for (int p = 0; p < fs::kParts; p++) out->part[p] = half.part[p];
        out->gpu_ms = half.gpu_ms;
    }
    if (level >= fs::kDev) {   // (VRAM alone: the other counters are not taken here yet)
        uint64_t used = 0, allowed = 0;
        Ref<IDXGIAdapter3> a3;
        DXGI_QUERY_VIDEO_MEMORY_INFO local{};
        const bool known = dev.adapter && SUCCEEDED(dev.adapter->QueryInterface(IID_PPV_ARGS(a3.put()))) &&
                           SUCCEEDED(a3->QueryVideoMemoryInfo(0, DXGI_MEMORY_SEGMENT_GROUP_LOCAL, &local));
        if (known) used = local.CurrentUsage, allowed = local.Budget;
        out->vram_over = known && allowed && used > allowed;
        fs::vram_line(out->dev[fs::kVram], sizeof out->dev[0], used, allowed, known);
        for (int i = 0; i < fs::kDevLines; i++)
            if (i != fs::kVram) snprintf(out->dev[i], sizeof out->dev[i], "-");
    }
    if (level >= fs::kGraph) {
        int col[LS_STATS_COLUMNS];
        bool mark[LS_STATS_COLUMNS];
        fs::columns(mkwvk::ring, now, fs::kGraphWindow, LS_STATS_COLUMNS, col, mark, &out->scroll);
        const int64_t host_now = host && host->now_ns ? host->now_ns() : 0;
        const int64_t span = fs::kGraphWindow / LS_STATS_COLUMNS, offset = host_now - now;
        out->slot_ns = host_now ? now / span * span + offset : 0;
        for (int i = 0; i < LS_STATS_COLUMNS; i++) {
            LsStatsColumn& c = out->columns[i];
            if (col[i] < 0) continue;
            const fs::Frame& f = mkwvk::ring.back(col[i]);
            c.at_ns = f.at_ns + offset, c.ms = f.ms, c.marked = mark[i];
            for (int p = 0; p < fs::kParts; p++) c.part[p] = f.part[p];
        }
    }
    static std::string version, cpu, gpu, driver;
    if (version.empty() && host && host->perf_info) {
        char map[8];
        int64_t movie[5];
        float pose[5];
        int has = 0;
        if (const char* v = host->perf_info(map, sizeof map, movie, pose, &has)) version = "Longshot " + mkwvk::version_text(v);
        cpu = cpu_text(), gpu = gpu_text(), driver = driver_text();
    }
    put(out->version, sizeof out->version, version);
    put(out->cpu, sizeof out->cpu, cpu);
    put(out->gpu, sizeof out->gpu, gpu);
    put(out->driver, sizeof out->driver, driver);
    // (the log: the first ask, and the first answer with a rate, so a counter that never shows says which side it is)
    static std::atomic<int> told{0};
    int was = told.load(std::memory_order_relaxed);
    if (was < 2 && (was == 0 || out->fps > 0) && told.compare_exchange_strong(was, was + 1))
        logf("d3d12: the frame statistics %s (level %d): %.1f fps, %d frames in the ring", was ? "give a rate" : "asked",
             level, out->fps, mkwvk::ring.size());
    return 1;
}

int samples_fill(LsStatsColumn* out, int cap, int64_t since_ns) {
    if (!out || cap <= 0 || !host || !host->now_ns) return 0;
    const int64_t now = mkwvk::fps_clock(), off = host->now_ns() - now, since = since_ns - off;
    std::lock_guard<std::mutex> lk(mkwvk::ring_mu);
    int n = 0;   // (the newest first, back from now, then turned oldest first)
    for (int i = 0; i < mkwvk::ring.size() && n < std::min(cap, LS_STATS_SAMPLES); i++) {
        const fs::Frame& f = mkwvk::ring.back(i);
        if (f.at_ns <= since || now - f.at_ns > 4 * fs::kSecond) break;
        LsStatsColumn& c = out[n++];
        c = LsStatsColumn{};
        c.at_ns = f.at_ns + off, c.ms = f.ms;
        for (int p = 0; p < fs::kParts; p++) c.part[p] = f.part[p];
    }
    std::reverse(out, out + n);
    return n;
}

}  // namespace d3d
