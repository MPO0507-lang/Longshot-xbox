"""Skip Upscaler Wait with no VRAM mirrors (RX_VK_SKIP_TAIL_UMA; no game/GPU required): on a device whose buffer pools have
no mirror (the Steam Deck, AMD's APUs) the GPU reads the game's memory itself, so the frame limiter may let the game on
before the frame before's tail is done only when that tail reads copies. The rule (gpu/vk/skip_tail_uma.h), the tail's
state and gpu_buffer_read (gpu/vk/vk_memory.cpp), fast_read_bind (gpu/vk/vk_draw.cpp) and skip_tail_on,
skip_tail_before_dispatch and skip_tail_wait (gpu/vk/vk_replay.cpp) are cut from the source and compiled together with
stand-ins for the pools, the recording's stream and the replay's state; one process a device case, as the renderer decides
once what the device can.

What is checked:
 - skip_tail_on: on with no mirrors where each part's uniform updates are written at its end and a part may end before a
   dispatch; off there with RX_VK_SKIP_TAIL_UMA=0 (off, false, no), as before the switch; with mirrors as before.
 - where it is off with no mirrors (the switch, or a device whose parts' uniform updates are not written at their end or
   whose parts end only before a plain draw) memory_tail_uma is false and the GPU's writes are not kept for a tail;
 - a virtual pool's address (from 1 TB) is a copy too, its pool found by the guest address the host maps it to; one
   mapped into no pool gives the frame up, one mapped for less than the range is not bound, as everywhere;
 - in a tail (from the part that begins at the upscale to the frame's present) a binding the GPU only reads is a copy in
   the recording's stream, holding the bytes as they were, is no read in place (memory_in_place_part stands), and the
   limiter's wait ends at the part before the upscale, once the frame's present is recorded;
 - whatever touches guest memory in place in a tail gives the frame up (the wait: -1, the old one): a program following
   pointers through the guest page table, one storing through it that the GPU has not run, a written binding, a read of a
   range a GPU write is pending for, a texture read from the pool, more than the budget, no room in the stream, a range no
   pool holds, a binding not known to be read only, a submission stopped at a wait; and what is bound after it is the pool;
 - the stream's own uniform updates do not give the frame up; the range they write is not copied by a later part;
 - after the present the bindings are the pool's again, with no copy, and the next frame's reads in place do not take the
   wait from the frame before;
 - the log line every 600th and 3000th tail names every reason;
 - the wiring, read from the source: where the tail begins and ends, what tells it of writes, programs and stops, and that
   nothing keyed on the bind stamp keeps a copy, nor gives a tail what a head bound where the stamp stands.
Each MUST_FAIL variant breaks one of these in the source text and must make its case fail.

python -I -B tests/test_skip_tail_uma.py [--cxx g++]
"""
import argparse
import os
from pathlib import Path
import shutil
import subprocess
import sys
import tempfile
sys.path.insert(0, str(Path(__file__).resolve().parent))   # (tests/srccut.py: python -I leaves this folder off the path)
from srccut import block, between   # noqa: E402

RUN_ALL_ARGS = ["--cxx", "{cxx}"]

ROOT = Path(__file__).resolve().parents[1]

FIXTURE = r"""
#include <algorithm>
#include <atomic>
#include <chrono>
#include <condition_variable>
#include <cstdarg>
#include <cstdint>
#include <cstdio>
#include <cstdlib>
#include <cstring>
#include <deque>
#include <functional>
#include <map>
#include <mutex>
#include <string>
#include <thread>
#include <utility>
#include <vector>
#include "longshot_env.h"   // (gpu/vk/compat: env_on_or, the switches' one rule)
typedef int VkCommandBuffer;
typedef uint64_t VkBuffer;
typedef uint64_t VkDeviceAddress;
#define VK_NULL_HANDLE 0ull
/* BUFFER_REF */
static bool env1(const char* n) { const char* e = getenv(n); return e && *e == '1'; }
static std::string last_log;
static void logf(const char* f, ...) {
    char b[2048];
    va_list a; va_start(a, f); vsnprintf(b, sizeof b, f, a); va_end(a);
    last_log = b;
    printf("log: %s\n", b);
}
// ---- the device: VRAM mirrors, each part's uniform updates at its end, a part's end before a plain draw only; the row ----
bool memory_mirrors_on() { return env1("MIRRORS"); }
static struct { struct { bool split_ub_flush, split_before_draw; } policy; } dev = {{env1("UB"), env1("DRAWS_ONLY")}};
std::atomic<int> skip_tail_want{1};
// ---- vk_memory.cpp's side: two game pools (one with bytes behind it), the recording's stream, the GPU's progress ----
namespace skip_tail_uma_h {}
/* RULE */
using namespace mkwvk;
static const VkBuffer POOL = 1, STREAM = 2, MIRROR = 3, BIG = 4;
static const uint64_t POOL_LO = 0x10000000ull, POOL_HI = POOL_LO + (1ull << 20);   // (guest_mem behind it)
static const uint64_t BIG_LO = 0x40000000ull, BIG_HI = BIG_LO + (64ull << 20);     // (zeros: the budget's)
static std::vector<uint8_t> guest_mem(1u << 20), stream_mem;
static bool stream_full = false;
static int stream_reads = 0;
uint64_t mem_rec_value = 0, mem_completed = 0;
// (a virtual pool's addresses, from 1 TB: VIRT is mapped into the small pool, VIRT_OUT to guest memory no pool holds)
static const uint64_t VIRT = (1ull << 40) + 0x5000, VIRT_AT = POOL_LO + 0x40000, VIRT_OUT = (1ull << 40) + 0x900000,
                      VIRT_OUT_AT = 0x20000000ull, VIRT_N = 0x1000;
static struct Host {
    const uint8_t* gpu_ptr(uint64_t gpu, uint64_t* avail) {   // (avail: how far the host maps it on in one piece)
        const uint64_t lo = gpu >= VIRT && gpu < VIRT + VIRT_N ? VIRT : gpu >= VIRT_OUT && gpu < VIRT_OUT + VIRT_N ? VIRT_OUT : 0;
        *avail = lo ? lo + VIRT_N - gpu : 0;
        return lo ? guest_mem.data() : nullptr;
    }
    uint64_t gpu_guest(uint64_t gpu) {
        return gpu < (1ull << 40) ? gpu : gpu >= VIRT && gpu < VIRT + VIRT_N ? VIRT_AT + (gpu - VIRT)
               : gpu >= VIRT_OUT && gpu < VIRT_OUT + VIRT_N ? VIRT_OUT_AT + (gpu - VIRT_OUT) : 0;
    }
} host_one, *host = &host_one;
static bool in_pool(uint64_t gpu, uint64_t n, VkBuffer* buf = nullptr, uint64_t* lo = nullptr) {
    const bool small = gpu >= POOL_LO && gpu + n <= POOL_HI, big = gpu >= BIG_LO && gpu + n <= BIG_HI;
    if (buf) *buf = small ? POOL : BIG;
    if (lo) *lo = small ? POOL_LO : BIG_LO;
    return small || big;
}
uint64_t gpu_pool_end(uint64_t gpu) { return gpu >= POOL_LO && gpu < POOL_HI ? POOL_HI : gpu >= BIG_LO && gpu < BIG_HI ? BIG_HI : 0; }
// (vk_draw.cpp stream_read: guest memory as submitted, copied into the recording's stream; memory_read_as_submitted takes a
// virtual pool's address as the host maps it)
BufferRef stream_read(uint64_t gpu, uint64_t n) {
    if (stream_full || !n) return {};
    gpu = host->gpu_guest(gpu);
    const uint64_t at = (stream_mem.size() + 255) & ~255ull;
    stream_mem.resize(at + n);
    if (gpu >= POOL_LO && gpu + n <= POOL_HI) std::memcpy(&stream_mem[at], &guest_mem[gpu - POOL_LO], n);
    stream_reads++;
    return {STREAM, at, n, 0};
}
extern std::atomic<bool> mem_tail_on;   // (vk_internal.h)
inline bool memory_tail_on() { return mem_tail_on.load(std::memory_order_relaxed); }
void memory_tail_write_note(uint64_t guest, uint64_t size);
BufferRef gpu_buffer_bind(uint64_t gpu, uint64_t size, bool written);
namespace {
/* NOTE_MEM */
/* TAIL */
/* BIND_SLOT */
// (gpu_buffer_bind and gpu_buffer as vk_memory.cpp has them for a pool with no mirror, their hooks as main() reads them
// from the source: a written binding tells the tail, every binding of the pool itself is noted as a read in place)
BufferRef gpu_buffer_bind(uint64_t gpu, uint64_t size, bool written) {
    if (gpu >= (1ull << 40)) {
        uint64_t avail = 0;
        if (!host->gpu_ptr(gpu, &avail) || avail < size) return {};
        gpu = host->gpu_guest(gpu);
    }
    if (written) tail_gpu_write(gpu, size);
    VkBuffer buf = 0;
    uint64_t lo = 0;
    if (!in_pool(gpu, size, &buf, &lo)) return {};
    if (memory_mirrors_on()) return {MIRROR, gpu - lo, size, 0};
    note_in_place_read();
    return {buf, gpu - lo, size, 0};
}
static BufferRef gpu_buffer(uint64_t gpu, uint64_t size) {
    tail_fall(skip_tail_uma::kTexUpload), memory_tail_write_note(gpu, size);
    note_in_place_read();
    return {POOL, gpu - POOL_LO, size, 0};
}
/* READ */
// ---- vk_draw.cpp's side: fast_read_bind over a read span of the pool that stands under the bind stamp ----
static int ubo_ssbo_fast_mode = 1;
static std::atomic<uint64_t> g_bind_stamp_fast{1};
static bool span_heat_plain = true, span_live = false;
struct ReadSpan { VkBuffer buf = VK_NULL_HANDLE; };
static struct {
    bool lookup(uint64_t addr, uint64_t size, uint64_t, BufferRef& out, bool, bool = true) {
        if (!span_live) return false;
        out = {POOL, addr - POOL_LO, size, 0};
        return true;
    }
    void insert(uint64_t, const ReadSpan&) {}
} tl_read_span_table;
static BufferRef gpu_buffer_bind_with_span(uint64_t gpu, uint64_t size, ReadSpan* span) {
    span->buf = POOL;
    return gpu_buffer_bind(gpu, size, false);
}
static uint64_t ubo_ssbo_fast_checks, ubo_ssbo_fast_hits, ubo_ssbo_fast_misses, ubo_ssbo_fast_mismatches;
static void ubo_ssbo_fast_log_summary_if_due() {}
/* FAST */
// ---- vk_replay.cpp's side: the recording's parts, the frames' values, the render thread's queue, the GPU ----
/* BEFORE_DRAW */
struct Prog { uint64_t serial = 0; struct { uint64_t data = 0; } sd[1]; };
struct NvnState { bool has_prog = false; Prog prog; };
struct Rec { uint64_t part = 0; };
static Rec rec_one, *rec_cur = &rec_one;
static int rec_parts = 0;
static const int kMaxParts = 256;
static uint64_t rec_cur_value = 0, part_no = 0;
static bool dump_on() { return false; }
static int splits = 0;
static void next_part() { rec_one.part = ++part_no, memory_recording_part(part_no), stream_mem.clear(); }   // (begin_recording)
void split_part(VkCommandBuffer&) { splits++, rec_parts++, next_part(); }
std::atomic<uint64_t> skip_tail_serial{0}, skip_tail_code{0}, skip_tail_presented{0};
std::mutex rec_map_mu;
std::condition_variable rec_map_cv;
static std::map<uint64_t, uint64_t> value_rec;
static std::atomic<int> blocked_n{0};
enum { FR_WAIT = 1 };
static bool async_on() { return false; }
static std::mutex q_mu;
static std::condition_variable q_idle, q_cv;
static std::deque<std::pair<uint64_t, uint64_t>> handed_values;
static uint64_t q_done = 0, gate_upto = 0;
static struct { int64_t fences = 0; } gate_st;
static bool gate_on() { return false; }
static void gate_need_value(uint64_t) {}
static void rt_ready_note() {}
template <class Cv, class P>
static bool rt_held_wait_until(std::unique_lock<std::mutex>& lk, Cv& cv, std::chrono::steady_clock::time_point end, P done) {
    return cv.wait_until(lk, end, done);
}
static uint64_t queue_flush_for(int, uint64_t) { return 0; }
static std::atomic<uint64_t> gpu_done{0};   // (the parts done on the GPU)
static int vk_part_or_next_wait(uint64_t part, uint64_t timeout_ns) {
    const auto end = std::chrono::steady_clock::now() + std::chrono::nanoseconds(timeout_ns);
    while (gpu_done.load() < part) {
        if (!timeout_ns || std::chrono::steady_clock::now() >= end) return 0;
        std::this_thread::sleep_for(std::chrono::microseconds(100));
    }
    return 1;
}
bool skip_tail_on();
/* NOTE */
/* ON */
/* WAIT */
static int fails = 0;
#define CHECK(c, what) do { if (!(c)) { printf("FAIL: %s (line %d)\n", what, __LINE__); fails++; } else printf("ok: %s\n", what); } while (0)
static const uint64_t kLong = 2000000000ull;
static const uint64_t X = POOL_LO + 0x1000, Y = POOL_LO + 0x3000, U = POOL_LO + 0x8000, W = POOL_LO + 0x20000;
static void fill(uint64_t gpu, uint64_t n, uint8_t v) { std::memset(&guest_mem[gpu - POOL_LO], v, n); }
static bool copy_is(const BufferRef& r, uint8_t v) {
    if (r.buffer != STREAM || r.offset + r.size > stream_mem.size()) return false;
    for (uint64_t i = 0; i < r.size; i++)
        if (stream_mem[r.offset + i] != v) return false;
    return true;
}
// (a frame: its submission's first part; the upscale's dispatch, which ends that part; the present)
static void frame(uint64_t value) { rec_cur_value = mem_rec_value = value, rec_parts = 0, next_part(); }
static uint64_t upscale() {   // (the part before the upscale: what the limiter waits for)
    NvnState s;
    s.has_prog = true, s.prog.serial = 7, s.prog.sd[0].data = 9;
    VkCommandBuffer cmd = 0;
    const uint64_t part = rec_one.part;
    skip_tail_before_dispatch(cmd, s);
    return part;
}
static void present() {   // (do_present: main() reads the order from the source)
    memory_tail_end();
    skip_tail_presented.store(rec_cur_value);
    { std::lock_guard mk(rec_map_mu); }
    rec_map_cv.notify_all();
}
static uint64_t next_value = 10;
/// A frame whose head is `head` and whose tail is `tail`, presented and done on the GPU: the limiter's answer for it
static int frame_wait(const std::function<void()>& tail, const std::function<void()>& head = [] {}) {
    frame(++next_value);
    head();
    upscale();
    tail();
    present();
    gpu_done = part_no;
    return skip_tail_wait(next_value, 0);
}
static int64_t why(int w) { return st_tail_why[w].load(); }

static int run_uma() {
    CHECK(skip_tail_on() && memory_tail_uma(), "no mirrors, uniform updates at each part's end, a part may end before a dispatch: on");
    // a frame's head: the pool itself, no copy
    frame(5);
    fill(X, 256, 0xAA);
    BufferRef r = gpu_buffer_read(X, 256);
    CHECK(r.buffer == POOL && r.offset == 0x1000 && !stream_reads, "before the upscale a read binding is the pool's, no copy");
    const uint64_t head_part = part_no;
    CHECK(memory_in_place_part() == head_part, "and is noted as a read in place");
    const uint64_t part = upscale();
    CHECK(splits == 1 && part == head_part && memory_tail_on(), "the upscale's dispatch ends the part and begins the tail");
    // the tail: copies
    r = gpu_buffer_read(X, 256);
    CHECK(copy_is(r, 0xAA) && r.size == 256, "in the tail a read binding is a copy in the recording's stream, the bytes as submitted");
    fill(X, 256, 0xBB);   // (the game goes on and writes its next frame's)
    CHECK(copy_is(r, 0xAA), "the game's later writes do not reach the copy");
    const BufferRef again = gpu_buffer_read(X, 256);
    CHECK(again.buffer == STREAM && again.offset == r.offset && stream_reads == 1, "the same range again in the recording: the same copy");
    span_live = true;   // (a read span of the pool stands under the bind stamp)
    fill(Y, 64, 0xCC);
    r = fast_read_bind(Y, 64);
    span_live = false;
    CHECK(copy_is(r, 0xCC), "fast_read_bind in the tail: a copy, not the read span's pool");
    VkCommandBuffer cmd = 0;
    split_part(cmd);   // (the tail's next part: a recording of its own, its own stream)
    r = gpu_buffer_read(X, 256);
    CHECK(copy_is(r, 0xBB), "the tail's next part copies the range again: a copy is its recording's own");
    CHECK(memory_tail_on() && memory_in_place_part() == head_part && memory_tail_in_place_part() <= part,
          "the tail's copies are no read in place");
    gpu_done = part;
    CHECK(skip_tail_wait(5, 0) == 0, "the part done but the frame's present not recorded: not yet (0), the tail may still be copied");
    present();
    CHECK(!memory_tail_on(), "the present ends the tail");
    CHECK(skip_tail_wait(5, 0) == 1 && skip_tail_wait(5, kLong) == 1, "the present recorded, the part done: the frame waited for up to its upscale (1)");
    // the next frame's head: in place again, and no business of the frame before's wait
    frame(6);
    const int reads = stream_reads;
    r = gpu_buffer_read(X, 256);
    span_live = true;
    const BufferRef fast = fast_read_bind(Y, 64);
    span_live = false;
    CHECK(r.buffer == POOL && fast.buffer == POOL && stream_reads == reads, "after the present the bindings are the pool's again, no copy");
    CHECK(memory_in_place_part() == part_no && part_no > part, "the next frame's head reads in place");
    CHECK(skip_tail_wait(5, 0) == 1, "which does not take the wait from the frame before");
    // that frame's tail: the stream's own uniform updates do not give it up
    upscale();
    memory_tail_stores(true);
    (void)gpu_buffer_bind(U, 64, true);
    memory_tail_stores(false);
    CHECK(memory_tail_on(), "the stream's uniform updates written in the tail: the tail goes on");
    present();
    gpu_done = part_no;
    CHECK(skip_tail_wait(6, 0) == 1, "and its frame is waited for up to its upscale (1)");
    mem_completed = 6;   // (the GPU has done it: the updates' bytes are in guest memory)
    CHECK(st_tail_clean.load() == 2, "two tails read copies alone");

    // each thing that touches guest memory in place in a tail: the whole frame
    mem_completed = next_value;
    CHECK(frame_wait([] {}) == 1, "a tail with nothing in it: the frame waited for up to its upscale (1)");
    mem_completed = next_value;
    BufferRef after;
    CHECK(frame_wait([&] { memory_tail_global(false), after = gpu_buffer_read(X, 256); }) == -1 && why(skip_tail_uma::kGlobalMem) == 1,
          "a program of the tail follows pointers through the page table: the whole frame (-1), global_mem");
    CHECK(after.buffer == POOL, "and what is bound after it is the pool");
    mem_completed = next_value;
    CHECK(frame_wait([] { (void)gpu_buffer_bind(W, 256, true); }) == -1 && why(skip_tail_uma::kSsboWrite) == 1,
          "a written binding in the tail: the whole frame (-1), ssbo_write");
    mem_completed = next_value;
    CHECK(frame_wait([] { (void)gpu_buffer_bind(Y, 64, false); }) == -1 && why(skip_tail_uma::kOther) == 1,
          "a binding not known to be read only: the whole frame (-1), other");
    mem_completed = next_value;
    CHECK(frame_wait([] { (void)gpu_buffer(Y, 4096); }) == -1 && why(skip_tail_uma::kTexUpload) == 1,
          "a texture read from the pool itself: the whole frame (-1), tex_upload");
    mem_completed = next_value;
    CHECK(frame_wait([&] { after = gpu_buffer_read(BIG_LO, 9ull << 20); }) == -1 && after.buffer == BIG && why(skip_tail_uma::kOverBudget) == 1,
          "one binding over the budget: bound in place, the whole frame (-1), budget_exceeded");
    mem_completed = next_value;
    BufferRef first;
    CHECK(frame_wait([&] { first = gpu_buffer_read(BIG_LO, 5ull << 20), after = gpu_buffer_read(BIG_LO + (8ull << 20), 5ull << 20); }) == -1 &&
              first.buffer == STREAM && after.buffer == BIG && why(skip_tail_uma::kOverBudget) == 2,
          "the tail's copies past the budget together: the whole frame (-1), budget_exceeded");
    mem_completed = next_value;
    stream_full = true;
    CHECK(frame_wait([&] { after = gpu_buffer_read(X, 256); }) == -1 && after.buffer == POOL && why(skip_tail_uma::kOther) == 2,
          "no room in the stream: bound in place, the whole frame (-1), other");
    stream_full = false;
    mem_completed = next_value;
    CHECK(frame_wait([&] { after = gpu_buffer_read(0x20000000ull, 64); }) == -1 && !after && why(skip_tail_uma::kOther) == 3,
          "a range no pool holds: not bound, as elsewhere, the whole frame (-1)");
    mem_completed = next_value;
    CHECK(frame_wait([] { memory_tail_unfinished(); }) == -1 && why(skip_tail_uma::kOther) == 4,
          "the submission stopped at a wait in its tail: the whole frame (-1)");
    // a range the GPU has yet to write: guest memory does not have those bytes
    mem_completed = next_value;
    CHECK(frame_wait([&] { after = gpu_buffer_read(W, 256); }, [] { (void)gpu_buffer_bind(W, 256, true); }) == -1 && after.buffer == POOL &&
              why(skip_tail_uma::kGpuWritten) == 1,
          "a read of a range the frame's own GPU work writes: bound in place, the whole frame (-1), gpu_written");
    CHECK(frame_wait([&] { after = gpu_buffer_read(W + 128, 16); }) == -1 && after.buffer == POOL && why(skip_tail_uma::kGpuWritten) == 2,
          "nor one the frame before's writes, not done on the GPU");
    mem_completed = next_value;
    CHECK(frame_wait([&] { after = gpu_buffer_read(W, 256); }) == 1 && after.buffer == STREAM,
          "the writers done on the GPU: the range is copied again, the frame waited for up to its upscale (1)");
    mem_completed = next_value;
    CHECK(frame_wait([&] {
              VkCommandBuffer c = 0;
              memory_tail_stores(true), (void)gpu_buffer_bind(U, 64, true), memory_tail_stores(false);   // (a part's end)
              split_part(c);
              after = gpu_buffer_read(U, 64);
          }) == -1 && after.buffer == POOL && why(skip_tail_uma::kGpuWritten) == 3,
          "a range the tail's own uniform updates write is not copied by its next part: in place, the whole frame (-1)");
    // a program that stores through the page table: no range to keep from a copy
    mem_completed = next_value;
    CHECK(frame_wait([&] { after = gpu_buffer_read(X, 256); }, [] { memory_tail_global(true); }) == -1 && after.buffer == POOL &&
              why(skip_tail_uma::kGlobalStore) == 1,
          "a program of the frame stores through the page table: nothing is copied, the whole frame (-1), global_store");
    CHECK(frame_wait([&] { after = gpu_buffer_read(X, 256); }) == -1 && after.buffer == POOL && why(skip_tail_uma::kGlobalStore) == 2,
          "nor while the frame before's is not done on the GPU");
    mem_completed = next_value;
    CHECK(frame_wait([&] { after = gpu_buffer_read(X, 256); }) == 1 && after.buffer == STREAM, "done on the GPU: copies again (1)");
    // a virtual pool's address: the pool is the one holding the guest address the host maps it to
    mem_completed = next_value;
    fill(VIRT_AT, 256, 0xDD);
    CHECK(frame_wait([&] { after = gpu_buffer_read(VIRT, 256); }) == 1 && copy_is(after, 0xDD) && after.size == 256,
          "a virtual pool's address (from 1 TB) in the tail: a copy of the bytes it is mapped to, the frame waited for up to its upscale (1)");
    mem_completed = next_value;
    CHECK(frame_wait([&] { after = gpu_buffer_read(VIRT_OUT, 64); }) == -1 && !after && why(skip_tail_uma::kOther) == 5,
          "a virtual address mapped into no pool: not bound, the whole frame (-1), other");
    mem_completed = next_value;
    CHECK(frame_wait([&] { after = gpu_buffer_read(VIRT + VIRT_N - 64, 256); }) == 1 && !after && why(skip_tail_uma::kOther) == 5,
          "one mapped for less than the range: not bound, as gpu_buffer_bind, and nothing read in place (1)");
    // the limiter's other rules, as with mirrors
    mem_completed = next_value;
    blocked_n = 1;
    CHECK(frame_wait([] {}) == -1, "a submission stopped at a wait somewhere: its rest is not recorded, the whole frame (-1)");
    blocked_n = 0;
    mem_completed = next_value;
    frame(++next_value);
    upscale();
    gpu_done = part_no;
    value_rec[next_value + 1] = part_no + 1;
    CHECK(skip_tail_wait(next_value, 0) == -1, "a later frame recorded and this one's present not: the whole frame (-1)");
    value_rec.clear();
    present();
    // the log line: every reason by its name
    mem_completed = next_value;
    last_log.clear();
    while (st_tails.load() < 600) frame(++next_value), upscale(), present(), mem_completed = next_value;
    bool named = last_log.find("RX_VK_SKIP_TAIL_UMA") != std::string::npos && last_log.find("600 tails") != std::string::npos;
    for (const char* name : skip_tail_uma::kWhyNames) named = named && last_log.find(std::string(name) + " ") != std::string::npos;
    CHECK(named, "the 600th tail's log line counts the tails and names every reason a frame was given up for");
    return fails;
}

static int run_off() {   // (no mirrors with the switch off, or a device that cannot)
    CHECK(!skip_tail_on(), "Skip Upscaler Wait is off here");
    CHECK(!memory_tail_uma(), "RX_VK_SKIP_TAIL_UMA off, or a device whose other rules keep Skip Upscaler Wait off: no copies");
    mem_rec_value = 5;
    memory_tail_write_note(W, 256), (void)gpu_buffer_bind(U, 64, true);
    CHECK(tail_writes.empty(), "and the GPU's writes are not kept for a tail that cannot begin");
    frame(5);
    const uint64_t part = upscale();
    CHECK(splits == 0 && part_no == part && !memory_tail_on(), "no part ended before the upscale, no tail begun");
    memory_tail_begin();
    CHECK(!memory_tail_on(), "and none can begin");
    fill(X, 256, 0xAA);
    const BufferRef r = gpu_buffer_read(X, 256);
    CHECK(r.buffer == POOL && !stream_reads, "a read binding is the pool's, no copy");
    present();
    gpu_done = 100;
    CHECK(skip_tail_wait(5, 0) == -1 && skip_tail_wait(5, 3000000ull) == -1, "the frame limiter waits as before (-1)");
    return fails;
}

static int run_mirrors() {   // (VRAM mirrors: as before the switch)
    CHECK(skip_tail_on() && !memory_tail_uma(), "with mirrors Skip Upscaler Wait is on, and nothing is copied");
    frame(5);
    const uint64_t part = upscale();
    CHECK(splits == 1 && !memory_tail_on(), "the part ends before the upscale; no tail of copies");
    const BufferRef r = gpu_buffer_read(X, 256);
    (void)gpu_buffer_bind(W, 256, true);
    memory_tail_global(true);
    CHECK(r.buffer == MIRROR && !stream_reads, "a read binding is the mirror's");
    gpu_done = part;
    CHECK(skip_tail_wait(5, 0) == 1, "the part done: the frame waited for, its present recorded or not (1)");
    note_in_place_read();
    CHECK(skip_tail_wait(5, 0) == -1, "guest memory read in place after the part: as before (-1)");
    return fails;
}

int main(int argc, char** argv) {
    const std::string mode = argc > 1 ? argv[1] : "";
    skip_tail_note_upscale(7, 9);   // (the gameplay upscale's program: serial 7, code 9)
    const int bad = mode == "uma" ? run_uma() : mode == "mirrors" ? run_mirrors() : run_off();
    printf("%s\n", bad ? "FAILED" : "all cases hold");
    return bad ? 1 : 0;
}
"""

# (the device cases: the mode, then MIRRORS, UB, DRAWS_ONLY and RX_VK_SKIP_TAIL_UMA; None: unset)
RUNS = (("uma", "0", "1", "0", None), ("uma", "0", "1", "0", "1"),
        ("off", "0", "1", "0", "0"), ("off", "0", "1", "0", "off"), ("off", "0", "1", "0", "false"), ("off", "0", "1", "0", "no"),
        ("cannot", "0", "0", "0", None), ("cannot", "0", "1", "1", None),
        ("mirrors", "1", "1", "0", None), ("mirrors", "1", "1", "0", "0"))

# (a broken variant: the text it breaks, what it becomes, and the case that must then fail)
MUST_FAIL = (
    ("switch_ignored", 'env_on_or("RX_VK_SKIP_TAIL_UMA", 1)', "true", 2),
    ("writes_kept_with_late_uniform_updates", "dev.policy.split_ub_flush && !dev.policy.split_before_draw &&",
     "!dev.policy.split_before_draw &&", 6),
    ("writes_kept_with_parts_ending_at_draws", "dev.policy.split_ub_flush && !dev.policy.split_before_draw &&",
     "dev.policy.split_ub_flush &&", 7),
    ("virtual_pool_asked_by_gpu_address", "gpu_pool_end(guest) >= guest + size", "gpu_pool_end(gpu) >= gpu + size", 0),
    ("global_mem_unnoted", "    tail_fall(stores ? skip_tail_uma::kGlobalStore : skip_tail_uma::kGlobalMem);\n", "", 0),
    ("read_span_in_tail", "    if (memory_tail_on()) [[unlikely]] return gpu_buffer_read(addr, size);\n", "", 0),
    ("written_unnoted", "    tail_fall(skip_tail_uma::kSsboWrite);\n", "", 0),
    ("stream_stores_give_up", "    if (tail_stores) return;   // (the stream's own uniform updates", "    // (the stream's own uniform updates", 0),
    ("in_place_unnoted", "    tail_fall(skip_tail_uma::kOther);   // (whatever reads in place", "    // (whatever reads in place", 0),
    ("pending_write_copied", "    if (write_pending) return kGpuWritten;\n", "", 0),
    ("pointer_store_ignored", "    if (tail_store_value > mem_completed) tail_fall(skip_tail_uma::kGlobalStore);\n", "", 0),
    ("budget_ignored", "    if (n > kBudget || copied > kBudget - n) return kOverBudget;\n", "", 0),
    ("copy_kept_past_its_recording", "kept.size == size && kept.part == part", "kept.size == size", 0),
    ("present_not_awaited", "if (part && (!uma || presented)) break;", "if (part) break;", 0),
    ("head_reads_take_the_wait", "(uma ? memory_tail_in_place_part() : memory_in_place_part()) > part", "memory_in_place_part() > part", 0),
)


def squash(text):
    return " ".join(text.split())


def wiring(replay, memory, draw):
    """What the fixture stands in for, read from the source"""
    def need(ok, what):
        if not ok:
            raise SystemExit("FAIL: " + what)
    note = between(replay, "std::mutex skip_tail_mu;", "void split_part(VkCommandBuffer& cmd) {")
    need(note.index("split_part(cmd);") < note.index("memory_tail_begin();") < note.index("skip_tail_parts.emplace_back(value, part);"),
         "the tail does not begin with the part after the upscale's split, before the limiter hears of the part")
    present = block(replay, "void do_present(const nvn_tex* t, const int crop[4], uint64_t native_generation = 0) {")
    need(present.index("memory_tail_end();") < present.index("skip_tail_presented.store(rec_cur_value"),
         "do_present does not end the tail before the limiter hears of the present")
    submit = block(replay, "bool run_submit(const uint64_t* handles, int n, uint64_t value, uint64_t queue, bool memory_work,")
    stop = submit[submit.index("if (stop) {"):]
    need(stop.index("memory_tail_unfinished();") < stop.index("q.waiting = true;"), "a submission stopped at a wait does not give its tail up")
    flush = block(replay, "void flush_ub_updates(VkCommandBuffer cmd) {")
    need("TailStores() { memory_tail_stores(true); }" in flush and "~TailStores() { memory_tail_stores(false); }" in flush and
         flush.index("} tail_stores;") < flush.index("gpu_piece_bind("), "the uniform updates' writes are not said to be the stream's own")
    need(replay.count("memory_tail_stores(") == 2, "something other than the uniform updates' writes is let through a tail")
    bind = block(memory, "BufferRef gpu_buffer_bind(uint64_t gpu, uint64_t size, bool written) {")
    need(bind.index("if (written) tail_gpu_write(guest, size);") < bind.index("bind_memo_hit("),
         "gpu_buffer_bind does not tell the tail of a written binding before anything is bound")
    need("stream_read(" not in bind and "gpu_buffer_read(" not in bind,
         "gpu_buffer_bind copies: a binding not marked written may still be written through (a bare storage entry)")
    whole = block(memory, "BufferRef gpu_buffer(uint64_t gpu, uint64_t size) {")
    need(whole.index("tail_fall(skip_tail_uma::kTexUpload), memory_tail_write_note(guest, size);") < whole.index("note_in_place_read();"),
         "gpu_buffer does not give a tail up, or its range is not kept from a later copy")
    writes = block(memory, "void memory_gpu_writes_note(uint64_t guest, uint64_t size) {")
    need(writes.index("memory_tail_write_note(guest, size);") < writes.index("static const bool on = uniform_snapshot_on();"),
         "the GPU's writes are noted for the tail's copies only with the uniform snapshot on")
    stream = block(draw, "BufferRef stream_read(uint64_t gpu, uint64_t n) {")
    need("memory_read_as_submitted(gpu, cur->mapped + at, n)" in stream and stream.index("stream_reserve(n, align)") < stream.index("stream_alloc(n, align)"),
         "stream_read does not copy guest memory as submitted into room it reserved first")
    use = squash(between(draw, "constexpr VkBufferUsageFlags kStreamUse =", ";"))
    need("VK_BUFFER_USAGE_INDIRECT_BUFFER_BIT" not in use, "the stream is an indirect buffer now: look at the draws' indirect arguments again")
    drawn = block(draw, "void draw(VkCommandBuffer cmd, NvnState& s, const DrawArgs& d) {")
    need("gpu_buffer_read(d.indirect" not in drawn and "gpu_buffer_read(d.count_addr" not in drawn,
         "a draw's indirect arguments are copied into the stream, which is no indirect buffer")
    need("const bool tail = memory_tail_on() && s.vbuf[b].size;" in drawn and "r && !tail ? 1 : 0};" in drawn,
         "a tail's copy of a vertex stream is kept past its draw, or a stream with no size is copied")
    need(drawn.index("tail_copies_check();") < drawn.index("PROF_HOT"), "draw() does not look whether a tail was given up before it binds")
    dispatch = block(draw, "void dispatch(VkCommandBuffer cmd, NvnState& s, uint32_t x, uint32_t y, uint32_t z, uint64_t indirect,")
    need("tail_copies_check();" in dispatch, "dispatch() does not look whether a tail was given up before it binds")
    check = block(draw, "inline void tail_copies_check() {")
    need("if (was && !on) [[unlikely]] bound().reset(), descriptors_disturbed();" in check,
         "what a given-up tail bound (copies) is still taken as bound")
    built = block(draw, "void build_descriptors(const NvnState& s, const Program& p) {")
    store = built.index("tex_desc_memo::ssbo_store(*sm_st, base, n, sm_stamp, b);")
    need("!memory_tail_on()" in built[store - 300:store], "the storage descriptors' memo keeps a tail's copy")
    flat = squash(built)
    need("!watch_prog() && !stats_frame_now() && !memory_tail_on()) ? tex_desc_memo_mode : 0;" in flat and
         flat.index("const int sm_mode =") < flat.index("tex_desc_memo::ssbo_lookup("),
         "the storage descriptors' memo is looked up in a tail: a head's entry, the pool's, where the bind stamp stands")
    need("bd_ub_gen, memory_tail_on() ? ~lean_bind_stamp() : lean_bind_stamp(), bd_cap_view," in flat,
         "a uniform descriptor built in a tail is kept under the bind stamp: its copy, or a head's where the stamp stands")
    need("if (!memory_tail_on() && vertex_bind_reuse(vb_addr, vb_size, vb_stamp," in squash(drawn),
         "a tail's draw reuses a vertex stream a head bound, the pool's, where the bind stamp stands")
    need("e.bind_stamp = memory_tail_on() ? ~cur_bind_stamp : cur_bind_stamp;" in
         block(draw, "void update_ubo_descriptors(const NvnState& s, const Program& p, std::vector<uint32_t>& dirty_writes) {"),
         "the uniform descriptors' skip keeps a tail's copy")
    push = block(draw, "void push_constants(VkCommandBuffer cmd, const Program& p, const Targets* at, uint32_t fallback_first = 0) {")
    need(push.index("if (p.global_mem) memory_tail_global((p.global_mem & 2) != 0);") < push.index("if (!p.uses_push) return;"),
         "a draw or dispatch of a program following pointers through the page table is not told to the tail")
    layout = block(draw, "void ensure_layout(Program& p) {")
    need("p.global_mem |= (st.info.uses_global_memory || st.info.stores_global_memory ? 1 : 0) | (st.info.stores_global_memory ? 2 : 0);"
         in layout, "a program's stages that load or store through the page table are not what global_mem says")


def main():
    p = argparse.ArgumentParser(description=__doc__)
    p.add_argument("--cxx", default="g++")
    a = p.parse_args()
    vk = ROOT / "gpu" / "vk"
    replay = (vk / "vk_replay.cpp").read_text(encoding="utf-8")
    memory = (vk / "vk_memory.cpp").read_text(encoding="utf-8")
    draw = (vk / "vk_draw.cpp").read_text(encoding="utf-8")
    internal = (vk / "vk_internal.h").read_text(encoding="utf-8")
    rule = (vk / "skip_tail_uma.h").read_text(encoding="utf-8").replace("#pragma once", "")
    wiring(replay, memory, draw)
    src = (FIXTURE.replace("/* BUFFER_REF */", block(internal, "struct BufferRef {") + ";")
           .replace("/* RULE */", rule)
           .replace("/* NOTE_MEM */", between(memory, "std::atomic<uint64_t> mem_rec_part{0}, mem_in_place_part{0};",
                                              "// ---- (longshot) RX_VK_SKIP_TAIL_UMA: Skip Upscaler Wait with no VRAM mirrors"))
           .replace("/* TAIL */", between(memory, "bool memory_tail_uma() {", "// ---- (longshot) Who wrote a page the CPU reads back"))
           .replace("/* BIND_SLOT */", block(memory, "uint32_t bind_slot(uint64_t guest, uint64_t size) {"))
           .replace("/* READ */", block(memory, "BufferRef gpu_buffer_read(uint64_t gpu, uint64_t size) {"))
           .replace("/* FAST */", block(draw, "[[gnu::always_inline]] inline BufferRef fast_read_bind(uint64_t addr, uint64_t size) {"))
           .replace("/* BEFORE_DRAW */", block(replay, "bool part_ends_before_draw() {"))
           .replace("/* NOTE */", between(replay, "std::mutex skip_tail_mu;", "void split_part(VkCommandBuffer& cmd) {"))
           .replace("/* ON */", block(replay, "bool skip_tail_on() {") + "\n" + block(replay, "void skip_tail_note_upscale(uint64_t serial, uint64_t code) {"))
           .replace("/* WAIT */", block(replay, "int skip_tail_wait(uint64_t f, uint64_t timeout_ns) {")))
    base = {k: v for k, v in os.environ.items() if k not in ("MIRRORS", "UB", "DRAWS_ONLY", "RX_VK_SKIP_TAIL_UMA")}
    cxx_dir = os.path.dirname(shutil.which(a.cxx) or "")
    if cxx_dir:   # (Windows: the compiler's own runtime DLLs)
        base["PATH"] = cxx_dir + os.pathsep + base.get("PATH", "")

    def build(text, exe):
        c = exe.with_suffix(".cpp")
        c.write_text(text, encoding="utf-8")
        subprocess.run([a.cxx, "-std=c++20", "-O1", "-Wall", "-Wextra", "-Werror", "-Wno-unused-function", "-Wno-unused-variable",
                        "-Wno-unused-parameter", "-Wno-unused-but-set-variable", "-pthread", "-I", str(vk / "compat"), str(c),
                        "-o", str(exe)], check=True)

    def run(exe, case):
        mode, mirrors, ub, draws_only, switch = case
        env = dict(base, MIRRORS=mirrors, UB=ub, DRAWS_ONLY=draws_only)
        if switch is not None:
            env["RX_VK_SKIP_TAIL_UMA"] = switch
        return subprocess.run([str(exe), mode], capture_output=True, text=True, timeout=120, env=env)

    with tempfile.TemporaryDirectory(prefix="skip-tail-uma-") as tmp:
        tmp = Path(tmp)
        suffix = ".exe" if os.name == "nt" else ""
        exe = tmp / ("tail" + suffix)
        build(src, exe)
        for case in RUNS:
            print("--", *("%s=%s" % kv for kv in zip(("mode", "MIRRORS", "UB", "DRAWS_ONLY", "RX_VK_SKIP_TAIL_UMA"), case)))
            r = run(exe, case)
            print(r.stdout, end="")
            if r.returncode:
                raise SystemExit("FAIL: %s\n%s" % (case[0], r.stderr))
        for name, old, new, case in MUST_FAIL:
            if src.count(old) != 1:
                raise SystemExit("FAIL: the broken variant %s: its text is in the source %d times, not once" % (name, src.count(old)))
            bad = tmp / ("bad_" + name + suffix)
            build(src.replace(old, new), bad)
            r = run(bad, RUNS[case])
            failed = [line for line in r.stdout.splitlines() if line.startswith("FAIL")]
            if not r.returncode or not failed:
                raise SystemExit("FAIL: the broken variant %s passed (exit %d)\n%s" % (name, r.returncode, r.stdout[-2000:] + r.stderr))
            print("MUST_FAIL %s: caught (%s)" % (name, failed[0]))
    print("PASS: with no VRAM mirrors a frame's tail reads copies and the limiter waits up to its upscale; whatever touches "
          "guest memory in place there waits for the whole frame; RX_VK_SKIP_TAIL_UMA=0 as before; %d broken variants caught"
          % len(MUST_FAIL))


if __name__ == "__main__":
    main()
