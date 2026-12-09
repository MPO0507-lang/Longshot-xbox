"""The start's check of the driver's shader cache (notes_lost_by_driver, gpu/vk/vk_draw.cpp) asks the cache the load at create
calls is made from: ours (pcache), with the driver's own behind it. It asked an empty scratch cache, which tells what the
driver's own disk cache holds, and that is the whole answer only on NVIDIA, where our cache refers to the driver's. On AMD's
Windows driver and Intel's, our pipeline cache holds the built pipelines itself: an RX 580 (AMD 25.8.1 and 26.11.2) read
"0 of 60 ... it lost them" at every start, a run after a clean close included, and each start then ran the warm pass again
for 70-90 s, which found every noted pipeline in our cache and compiled none ("the pipeline cache not written: nothing new
since it was read"). The same on a Radeon 780M, an RX 7600 and an Arc B580 in the forge's issues.

notes_lost_by_driver is cut from the source and run with stand-ins for the notes and the driver, build_graphics's choice of
cache cut from the source too:
- our cache holds the pipelines, the driver's own cache not (AMD's Windows driver): not lost;
- neither holds them (NVIDIA with its cache emptied, our cache referring to it): lost, as before;
- the driver's own cache holds them: not lost, as before;
- every ask is one that compiles nothing (the cold flag given), and the thread's asking is put back after;
- the sample is asked on several threads (it stood on the way to the first frame, 50-181 ms a start asked one after
  another), as many as the CPUs, 8 at most, each one taking part (fork_join's stand-in counts them, and each thread's first
  borrow waits for the others to have claimed a program, so the spread is the check's and not the scheduler's), each
  program's asks on one of them under one borrow (AMD's gate answers a cold ask of a program another thread is building as
  a compile required: driver_faults.h), and every thread asks our cache;
- the sample is read from the notes' file on the calling thread alone, before any ask, and a note that is not the one its
  reference names (the file replaced since: another profile's builder sharing the cache) is left out;
- on Windows Intel with its compiler gate on (IntelDriverGate), on one thread: an ask only tries the gate, and one held by
  another of the check's threads making a program's modules answered "compile required", counted as lost.
Not modelled: the driver itself, other threads of the game building at the same time, pcache_built_since_save.
No game or GPU required.

python -I -B tests/test_cold_check_asks_our_cache.py [--cxx g++]   (default: $CXX, else g++, else clang++)
"""
import argparse
import os
import shutil
import subprocess
import sys
import tempfile
from pathlib import Path

RUN_ALL_ARGS = ["--cxx", "{cxx}"]

ROOT = Path(__file__).resolve().parents[1]
VK = ROOT / "gpu" / "vk"
sys.path.insert(0, str(Path(__file__).resolve().parent))   # (python -I leaves the check's own folder off the path)
from srccut import block, between  # noqa: E402

DRIVER = r'''#include <algorithm>
#include <atomic>
#include <chrono>
#include <condition_variable>
#include <cstdarg>
#include <cstdint>
#include <cstdio>
#include <cstring>
#include <map>
#include <memory>
#include <mutex>
#include <set>
#include <string>
#include <thread>
#include <unordered_map>
#include <vector>
static int fails;
#define CHECK(x) do { if (!(x)) { std::printf("FAIL line %d: %s\n", __LINE__, #x); fails++; } } while (0)

// (Vulkan's names, as far as the check reads them)
typedef struct VkDevice_T* VkDevice;
typedef struct VkPipelineCache_T* VkPipelineCache;
typedef struct VkPipeline_T* VkPipeline;
#define VK_NULL_HANDLE nullptr
enum VkResult { VK_SUCCESS = 0 };
enum VkStructureType { VK_STRUCTURE_TYPE_PIPELINE_CACHE_CREATE_INFO = 16 };
enum VkPrimitiveTopology { VK_PRIMITIVE_TOPOLOGY_TRIANGLE_LIST = 3 };
struct VkPipelineCacheCreateInfo { VkStructureType sType; const void* pNext = nullptr; unsigned flags = 0; size_t initialDataSize = 0; const void* pInitialData = nullptr; };

namespace stub {
// (the PC: whether the driver's own disk cache holds the noted pipelines, and whether ours (pcache, read from its file)
// answers them itself, as AMD's and Intel's do; on NVIDIA ours refers to the driver's, so it answers nothing alone)
static bool driver_has, ours_answers;
static VkPipelineCache const ours = reinterpret_cast<VkPipelineCache>(0x9c);
static VkPipelineCache pcache = ours;
static int scratch_made, scratch_let_go, made, let_go, asked_compiling;
static std::vector<VkPipelineCache> asked_with;
static std::string logged;
// (the threads the sample was asked on, and each program's: the stand-ins below are called from every one of them)
static std::mutex mu;
static std::map<uint64_t, std::set<std::thread::id>> prog_threads;
static std::set<std::thread::id> ask_threads;
// (fork_join's participants (the stand-in below), and the threads that read a note from the file: this one alone)
static unsigned participants, fork_joins;
static std::set<std::thread::id> arrived, note_threads;
static std::condition_variable arrive_cv;
static int64_t stale_at = -1;   // (a note whose file changed since its reference was taken: another key at that place)
static int64_t stale_prog_at = -1;   // (the same, the key kept and another program named)
static unsigned cpus = 4;
static unsigned usable_cpus() { return cpus; }
static void ub_thread_off() {}
// (Windows Intel: one thread in the compiler at a time, IntelDriverGate. A module's compile (the borrow) waits for it; an
// ask without a compile only tries it, and answers "compile required" while another thread holds it: intel_gate_busy)
static bool intel = false;
static std::mutex intel_gate;
static int intel_busy, unflagged;   // (unflagged: an ask made without driver_cache_only, which counts it as built into ours)
static bool intel_gate_on() { return intel; }

struct { struct { bool pipelineCreationCacheControl = true; } vk13; VkDevice device = nullptr; } dev;
thread_local bool driver_cache_only = false;
thread_local VkPipelineCache driver_ask_cache = VK_NULL_HANDLE;

static VkResult vkCreatePipelineCache(VkDevice, const VkPipelineCacheCreateInfo*, const void*, VkPipelineCache* c) {
    scratch_made++;
    *c = reinterpret_cast<VkPipelineCache>(0x5c + scratch_made);
    return VK_SUCCESS;
}
static void vkDestroyPipelineCache(VkDevice, VkPipelineCache c, const void*) { scratch_let_go += c != VK_NULL_HANDLE; }
static void vkDestroyPipeline(VkDevice, VkPipeline, const void*) { std::lock_guard lk(mu); let_go++; }
static void logf(const char* fmt, ...) {
    std::lock_guard lk(mu);
    char buf[512];
    va_list a;
    va_start(a, fmt);
    std::vsnprintf(buf, sizeof buf, fmt, a);
    va_end(a);
    logged = buf;
}

// (300 notes of 24 programs, in runs of the same program as the notes' file has them: a note's place says its program)
constexpr uint64_t kProgs = 24;
struct NoteRef { uint64_t key = 0, prog = 0, variant = 0; int64_t at = 0; };
struct NvnState {};
struct Targets {};
struct PipeNote { uint64_t key = 0, prog = 0; uint32_t variant = 0; NvnState s; uint32_t topo = 3; };
struct Program { uint64_t key = 0; uint32_t variant = 7; };
struct BorrowTplGuard { explicit BorrowTplGuard(Program&) {} ~BorrowTplGuard() {} };
static std::vector<NoteRef> start_note_refs(bool) {
    std::vector<NoteRef> refs(300);
    for (size_t i = 0; i < refs.size(); i++)
        refs[i].key = 1000 + i, refs[i].at = (int64_t)i, refs[i].prog = i * kProgs / refs.size(), refs[i].variant = 7;
    return refs;
}
static std::string pipe_notes_path() { return __FILE__; }   // (a file that is there: the notes' file is opened and closed)
static bool pipe_note_at(FILE* f, int64_t at, PipeNote* n) {
    if (!f) return false;
    {
        std::lock_guard lk(mu);
        note_threads.insert(std::this_thread::get_id());
    }
    n->key = at == stale_at ? 5 : 1000 + (uint64_t)at, n->prog = at == stale_prog_at ? 99 : (uint64_t)at * kProgs / 300;
    n->variant = 7;
    return true;
}
template <class F> static void program_cache_borrow(uint64_t key, F fn) {
    {
        // (each thread's first borrow waits for every participant to have claimed a program: the sample's spread over the
        // threads is then the check's, not the scheduler's. 5 s at most: a participant that never comes fails the counts below)
        std::unique_lock lk(mu);
        prog_threads[key].insert(std::this_thread::get_id());
        if (arrived.insert(std::this_thread::get_id()).second) arrive_cv.notify_all();
        arrive_cv.wait_for(lk, std::chrono::seconds(5), [] { return arrived.size() >= participants; });
    }
    if (intel) {   // (its modules made, in Intel's compiler)
        std::lock_guard g(intel_gate);
        std::this_thread::sleep_for(std::chrono::milliseconds(2));
    }
    Program p;
    p.key = key;
    fn(p);
}
static void ensure_layout(Program&) {}
static Targets note_targets(const PipeNote&) { return {}; }
static VkPrimitiveTopology pipeline_topology(Program&, VkPrimitiveTopology t) { return t; }

// (build_graphics: its choice of cache, cut from the source, for a whole pipeline (part -1) built in no other way; asked with
// the cold flag (FAIL_ON_PIPELINE_COMPILE_REQUIRED) the driver answers from its own disk cache, or from the cache it is
// handed when that one holds the pipeline itself)
static VkPipeline build_graphics(Program&, const NvnState&, Targets, VkPrimitiveTopology, int part, bool* cold) {
    const bool quick_build = false, lib_cached = false;
    /* CACHE */;
    std::unique_lock<std::mutex> gate;
    if (intel) {
        gate = std::unique_lock<std::mutex>(intel_gate, std::try_to_lock);
        if (!gate.owns_lock()) {
            std::lock_guard lk(mu);
            intel_busy++;
            if (cold) *cold = true;
            return VK_NULL_HANDLE;
        }
    }
    std::this_thread::sleep_for(std::chrono::milliseconds(2));   // (an ask's time in the driver: the other threads take the rest)
    std::lock_guard lk(mu);
    ask_threads.insert(std::this_thread::get_id());
    unflagged += !driver_cache_only;
    asked_with.push_back(cache);
    if (!cold) asked_compiling++;
    if (driver_has || (cache && cache == pcache && ours_answers)) return made++, reinterpret_cast<VkPipeline>(0x1000 + made);
    if (cold) *cold = true;
    return VK_NULL_HANDLE;
}

}  // namespace stub
namespace mkwvk::cxx_escape {
// (fork_join's stand-in: part(0) on this thread, part(1) .. part(n - 1) on threads of their own, all joined before it returns;
// its n counted as the participants)
template <class F> void fork_join(const char*, unsigned n, F&& part, void (*start)() = nullptr) {
    {
        std::lock_guard lk(stub::mu);
        stub::participants = n, stub::fork_joins++, stub::arrived.clear();
    }
    std::vector<std::thread> pool;
    for (unsigned t = 1; t < n; t++)
        pool.emplace_back([&part, start, t] {
            if (start) start();
            part(t);
        });
    part(0u);
    for (std::thread& t : pool) t.join();
}
}  // namespace mkwvk::cxx_escape
namespace stub {
/* CHECK */
}  // namespace stub
using namespace stub;

static bool ask(bool driver, bool ours_holds) {
    driver_has = driver, ours_answers = ours_holds;
    asked_with.clear(), logged.clear(), prog_threads.clear(), ask_threads.clear();
    scratch_made = scratch_let_go = made = let_go = asked_compiling = 0;
    note_threads.clear(), fork_joins = 0;
    const bool lost = notes_lost_by_driver();
    CHECK(asked_with.size() == (stale_at < 0 && stale_prog_at < 0 ? 48u : 47u));   // (the whole sample asked, whatever thread asked it; a stale note not)
    // (on as many threads as the CPUs allow, 8 at most (the 24 programs are more), each one asking; each program's notes on
    // one, under one borrow: AMD's gate, driver_faults.h)
    const unsigned want = std::min(cpus, 8u);
    CHECK(fork_joins == 1 && participants == want);
    CHECK(ask_threads.size() == want);
    for (const auto& [prog, threads] : prog_threads) CHECK(threads.size() == 1);
    // (the notes read from the file on this thread alone, before any ask: a helper never opens it again)
    CHECK(note_threads.size() == 1 && *note_threads.begin() == std::this_thread::get_id());
    CHECK(asked_compiling == 0);                                       // (the cold flag on every ask: nothing compiled)
    CHECK(unflagged == 0);                                             // (each thread asks as the check, not as a build)
    CHECK(!driver_cache_only && driver_ask_cache == VK_NULL_HANDLE);   // (the thread's asking put back)
    CHECK(scratch_made == scratch_let_go);                             // (any cache it made, let go)
    CHECK(made == let_go);                                             // (every pipeline it got, let go)
    CHECK(logged.find("noted pipelines asked") != std::string::npos);
    return lost;
}

int main() {
    // (AMD's Windows driver: its own cache answers none of them, ours holds every one: nothing lost, nothing built again.
    // On main the sample was asked of an empty scratch cache: "0 of 48 ... it lost them", and the warm pass at every start)
    CHECK(!ask(false, true));
    CHECK(logged.find("lost them") == std::string::npos);
    size_t asked_ours = 0;
    for (VkPipelineCache c : asked_with) asked_ours += c == ours;
    CHECK(asked_ours == asked_with.size());   // (each ask handed our cache)
    // (NVIDIA with its cache emptied (a driver update, or evicted): ours refers to it and answers nothing: lost, as before)
    CHECK(ask(false, false));
    CHECK(logged.find("lost them") != std::string::npos);
    // (the driver's own cache warm: not lost, as before)
    CHECK(!ask(true, false));
    CHECK(!ask(true, true));
    // (no pipeline cache of ours made at this start: the driver alone answers)
    pcache = VK_NULL_HANDLE;
    CHECK(ask(false, true));
    CHECK(!ask(true, true));
    pcache = ours;
    // (16 CPUs: 8 threads, no more)
    cpus = 16;
    CHECK(!ask(false, true));
    cpus = 4;
    // (the notes' file changed since the references were taken (another profile's builder sharing the cache): a note that is
    // not the one its reference names is left out, not asked as another program's)
    stale_at = 0;
    CHECK(!ask(false, true));
    stale_at = -1;
    stale_prog_at = 0;
    CHECK(!ask(false, true));
    CHECK(prog_threads.count(99) == 0);   // (not asked as the program it now names)
    stale_prog_at = -1;
    // (Windows Intel with its compiler gate on: on one thread, as before. Asked on several, an ask met the gate held by
    // another thread's module compile, counted cold: "it lost them" and the 70-90 s warm pass again at a start that lost none)
    intel = true, intel_busy = 0;
    asked_with.clear(), ask_threads.clear(), logged.clear();
    driver_has = false, ours_answers = true;
    CHECK(!notes_lost_by_driver());
    CHECK(intel_busy == 0 && asked_with.size() == 48 && ask_threads.size() == 1);
    intel = false;
    // (one CPU: one thread, the same answers)
    cpus = 1;
    asked_with.clear(), ask_threads.clear();
    driver_has = false, ours_answers = true;
    CHECK(!notes_lost_by_driver() && asked_with.size() == 48 && ask_threads.size() == 1);
    return fails ? 1 : 0;
}
'''


def main():
    p = argparse.ArgumentParser(description=__doc__.split("\n")[0])
    # (run by hand: CXX when it is set, else g++, else clang++ where only it is there; the runner passes its own)
    p.add_argument("--cxx", default=os.environ.get("CXX") or ("clang++" if shutil.which("clang++") and not shutil.which("g++")
                                                             else "g++"))
    a = p.parse_args()
    draw = (VK / "vk_draw.cpp").read_text(encoding="utf-8")
    check = block(draw, "bool notes_lost_by_driver() {")
    build = block(draw, "int part, bool* cold) {")
    cache = between(build, "const VkPipelineCache cache = quick_build ? VK_NULL_HANDLE", ";")
    code = DRIVER.replace("/* CACHE */", cache).replace("/* CHECK */", check)
    with tempfile.TemporaryDirectory(prefix="cold-check-") as tmp:
        cpp, exe = Path(tmp) / "cold.cpp", Path(tmp) / ("cold.exe" if sys.platform == "win32" else "cold")
        cpp.write_text(code, encoding="utf-8")
        r = subprocess.run([a.cxx, "-std=c++20", "-pthread", "-Wall", "-Wextra", "-Werror", "-Wno-unused-function",
                            "-Wno-unused-variable", "-Wno-unused-parameter", str(cpp), "-o", str(exe)],
                           capture_output=True, text=True)
        if r.returncode:
            raise SystemExit("FAIL: the cold check's fixture does not build:\n" + r.stdout + r.stderr)
        try:   # (a check that hangs (a thread never joined, a lock never let go) fails instead of running for ever)
            r = subprocess.run([str(exe)], capture_output=True, text=True, timeout=120)
        except subprocess.TimeoutExpired:
            raise SystemExit("FAIL: the start's check of the driver's shader cache did not return in 120 s")
        if r.returncode:
            raise SystemExit("FAIL: the start's check of the driver's shader cache:\n" + r.stdout + r.stderr)
    print("PASS: the cold check asks the cache the load at create is made from: ours, with the driver's own behind it")


if __name__ == "__main__":
    main()
