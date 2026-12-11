"""The performance summary's first frame adds no interval: its counters hold everything since the game started.

gpu/vk/perf_report.cpp perf_frame reads the renderer's cumulative counters (the profiler's phases, the waits, the game thread's
CPU time, the texture uploads and destroys...) and adds their difference since the frame before to the current map. The
first frame has no frame before: its differences are the whole start-up, and `primed` is there to leave them out. It was set
before the block that adds the phases and per-cause detail tested it, so only the waits were left out: the first map of
every session ("Preparing shaders" or "Title and intro") got the start-up's phases, game thread time and uploads.
Totals the first frame must skip, each one a counter perf_frame reads: the profiler's phases, the five waits, the game
thread's times, the late wait, the texture time, upload bytes and count, and textures destroyed. The
first frame's own timing still counts: its 16 ms is in the map's frame time, only the start-up's cumulative counters are
left out. The check asserts the map holds none of the totals after the first frame and that frame's timing, and that the
waits, phases and uploads count again from the second.

perf_frame is cut out of perf_report.cpp and compiled with perf_report.h over stand-ins for the counters, which hold a large
start-up total at the first frame and grow by a known amount each frame after. After the first frame the map must hold
nothing; after the second, exactly one frame's intervals.

    python -I -B tests/test_perf_first_frame.py [--cxx g++]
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
#include <cstring>
#include <mutex>
#include <utility>
#include "gpu/vk/perf_report.h"
namespace mkwvk {
namespace pr = perf_report;
namespace fs = fps_stats;
enum ProfPhase { PROF_UPLOAD = 1, PROF_PIPE, PROF_PROGRAM, PROF_MEMSYNC };
constexpr int PROF_COUNT = pr::kPhases;
int64_t prof_ns[PROF_COUNT];
/* (the counters, cumulative: the start-up's total at the first frame, then a frame's worth more each frame) */
static int64_t start = 0;
double shader_translate_wait_ms() { return (double)start / 1e6; }
int64_t texture_readback_wait_ns() { return start; }
int64_t memory_late_wait_ns() { return start; }
int64_t texture_frame_ns() { return start; }
uint64_t texture_destroy_generation() { return (uint64_t)start; }
void texture_stats(int64_t* uploads, int64_t* astc, int64_t* bytes) { *uploads = start, *astc = 0, *bytes = start; }
struct Host { int (*main_thread_times)(int64_t out[4]); };
static int times(int64_t out[4]) { for (int i = 0; i < 4; i++) out[i] = start; return 1; }
static const Host host_ = {times};
static const Host* host = &host_;
std::mutex mu;
static pr::MapTotals totals;
static pr::MapTotals* current = nullptr;
constexpr double kMapEvery = 1;
double since_map = 0, since_summary = 0, avg_ms = 0, last_ms = 0, period = 1e9;
pr::PositionSample collecting;
bool collecting_pose_valid = false;
void finish_sample() {}
bool where_now() { return false; }
void summarize(bool) {}
void begin_sample() { current = &totals; }
double target_frame_ms() { return 0; }
@PERF_FRAME@
}
int main() {
    using namespace mkwvk;
    fs::Frame f;
    f.ms = 16;
    const int64_t startup = 60000000000ll, frame = 1000000;   /* (a minute of start-up; a millisecond a frame) */
    start = startup;
    for (int p = 0; p < PROF_COUNT; p++) prof_ns[p] = startup;
    perf_frame(f, 0, 0);
    int fail = 0;
    double phases = 0;
    for (int p = 0; p < pr::kPhases; p++) phases += totals.phase[p];
    double waits = 0;
    for (int k = 0; k < pr::kWaits; k++) waits += totals.wait[k];
    if (waits) {
        std::fprintf(stderr, "FAIL: the first frame added %.0f ms of waits\n", waits);
        fail = 1;
    }
    if (phases || totals.main_cpu_ms || totals.upload_mb || totals.uploads || totals.textures_gone || totals.late_wait_ms) {
        std::fprintf(stderr, "FAIL: the first frame added the start-up: phases %.0f ms, game thread %.0f ms, %.0f MB in %lld "
                     "uploads, %lld textures gone\n", phases, totals.main_cpu_ms, totals.upload_mb, (long long)totals.uploads,
                     (long long)totals.textures_gone);
        fail = 1;
    }
    if (totals.frame_sum != 16) {
        std::fprintf(stderr, "FAIL: the first frame's own timing was left out: %.1f ms of frame time; want 16\n", totals.frame_sum);
        fail = 1;
    }
    start += frame;
    for (int p = 0; p < PROF_COUNT; p++) prof_ns[p] += frame;
    perf_frame(f, 0, 0);
    if (totals.phase[0] != 1.0 || totals.main_cpu_ms != 1.0 || totals.uploads != frame) {
        std::fprintf(stderr, "FAIL: after the second frame: phase %.3f ms, game thread %.3f ms, %lld uploads; want one frame's: "
                     "1 ms, 1 ms, %lld\n", totals.phase[0], totals.main_cpu_ms, (long long)totals.uploads, (long long)frame);
        fail = 1;
    }
    if (totals.wait[pr::kWaitTranslate] != 1.0 || totals.late_wait_ms != 1.0) {
        std::fprintf(stderr, "FAIL: waits did not resume after the first frame: translate %.3f ms, late %.3f ms; want 1, 1\n",
                     totals.wait[pr::kWaitTranslate], totals.late_wait_ms);
        fail = 1;
    }
    return fail;
}
"""


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--cxx", default="g++")
    args = parser.parse_args()
    cpp_text = (ROOT / "gpu/vk/perf_report.cpp").read_text(encoding="utf-8")
    source = FIXTURE.replace("@PERF_FRAME@", block(cpp_text, "void perf_frame("))
    with tempfile.TemporaryDirectory(prefix="perf-first-frame-") as tmp:
        cpp = Path(tmp) / "fixture.cpp"
        exe = Path(tmp) / ("fixture.exe" if os.name == "nt" else "fixture")
        cpp.write_text(source, encoding="utf-8")
        subprocess.run([args.cxx, "-std=c++20", "-Wall", "-Wextra", "-Werror", "-Wno-unused-function", "-I", str(ROOT),
                        str(cpp), "-o", str(exe)], check=True)
        if subprocess.run([str(exe)]).returncode:
            raise SystemExit("FAIL: the performance summary's first frame adds the counters' start-up totals to its map")
    print("PASS: the summary's first frame takes the counters and adds nothing; the second adds one frame's intervals")


if __name__ == "__main__":
    main()
