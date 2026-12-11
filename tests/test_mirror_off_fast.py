"""RX_VK_MIRROR_OFF_FAST: avoid bind-stamp wipes, pool heat atomics, seq_cst in-place loads, and
768 MB capture arena / prewarm pin when VRAM mirrors are off (!mirror_on()).

Cuts real production code from gpu/vk/vk_memory.cpp, gpu/vk/vk_draw.cpp and gpu/vk/draw_key.h and
includes real gpu/vk/ubo_ssbo_fast.h, compiles against minimal stubs, and verifies:
  - !mirror_on() && RX_VK_MIRROR_OFF_FAST=1: mirror_upload toggles and mirror_epoch bumps keep
    calc_bind_stamp / g_bind_stamp_fast steady across submissions so ReadSpanTable, bind_memo and
    tl_pools stay hot; pools_gen bumps immediately invalidate all caches; every kBindStampValues
    (32) submission values, the valves' own unit and below both of their waits (60 under pressure,
    600), the stamp is new at the recording's start (memory_recording_value), a replay burst's
    coalesced values included, and pool_last_use() adds the window back so neither valve sees a
    pool bound through a cached read as idle sooner than main would;
  - span_memo holds mirrors only, as on main: an unmirrored pool's bindings store nothing there, so
    a read in the padding of a chunk-rounded import, outside every game pool, reaches the pool's
    lookup and is not served from the import's whole range;
  - a pool retired while a held submission's older value is recorded (retire_pool) waits for
    pool_last_use(), the cached reads' submissions, before its import is queued and freed
    (retired_imports_give_back's pass);
  - a recording's start takes pools_mu only where the stamp is new and writes the stamp's fast copy
    under it, and reads the stream copies' flag only with RX_VK_ASYNC_IMPORT;
  - RX_VK_ASYNC_IMPORT: a read served from a copy in the recording's stream gives the next
    recording a stamp of its own, so no cache keyed on the stamp carries the copy over; an imported
    pool's reference does survive the boundary;
  - a virtual address (from 1 TB) mapped elsewhere under one stamp binds its new range
    (gpu_buffer_bind translates before its memo); the draw's vertex set (vertex_set_same) and
    stream (vertex_bind_reuse) are kept while the host's vmap_generation is the same and looked up
    again once it changed (the draw's own block runs in tests/test_vertex_bind.py);
  - the draw's caches keyed on the stamp note the in-place read once in each recording
    (note_mirror_off_cached_read and draw_begin_recording's reset, two recordings under one stamp);
  - mirror_on() == true with the switch on: note_in_place_read and memory_in_place_part keep
    main's seq_cst orderings;
  - mirror_on() == true: mirror_upload and every mirror_epoch bump still invalidate the stamp
    identically to main;
  - RX_VK_MIRROR_OFF_FAST=0: preserves exact main behavior for stamps, heat, span_memo, and arena;
  - p->heat stays untouched when !mirror_on() && RX_VK_MIRROR_OFF_FAST=1 (gpu_buffer_bind and
    ReadSpanTable::lookup via heat_ptr == nullptr), and increments otherwise;
  - note_in_place_read monotonic maximum for outside=false/true under both switch states,
    including bind_memo and tl_pools hits and memory_note_in_place_read_fast();
  - cap_arena_bytes_for default gating when !mirror_on() vs mirror_on() vs explicit RX_VK_CAP_ARENA_MB;
  - mirror_on()'s own body, run in each of the four modes, logs the switch's value and whether it is in effect
    (mirrors on and off), and publishes g_mirror_off_fast_active;
  - source wiring across switches.def, ubo_ssbo_fast.h, vk_memory.cpp, and vk_draw.cpp;
  - broken-variant negative controls (MUST_FAIL) proving regressions are caught.

python -X utf8 -I -B tests/test_mirror_off_fast.py [--cxx clang++]
"""
import argparse
import os
from pathlib import Path
import re
import shutil
import subprocess
import sys
import tempfile

sys.path.insert(0, str(Path(__file__).resolve().parent))
from srccut import block, between  # noqa: E402

RUN_ALL_ARGS = ["--cxx", "{cxx}"]
ROOT = Path(__file__).resolve().parents[1]
ENV_ON_H = str(ROOT / "gpu" / "vk" / "compat" / "longshot_env.h")

VK_INTERNAL_STUB = r"""#pragma once
#include <cstdint>
using VkBuffer = uint64_t;
using VkDeviceMemory = uint64_t;
using VkDeviceAddress = uint64_t;
using VmaAllocation = void*;
struct VkMemoryRequirements { uint64_t size, alignment; uint32_t memoryTypeBits; };
constexpr uint64_t VK_NULL_HANDLE = 0;
struct BufferRef {
    VkBuffer buffer = VK_NULL_HANDLE;
    uint64_t offset = 0, size = 0;
    VkDeviceAddress address = 0;
    explicit operator bool() const { return buffer != VK_NULL_HANDLE; }
};
"""

SETTINGS_STUB = """#pragma once
namespace mkwvk {
struct LsSettings { int mirror_heat_cap_kb = 0; };
inline const LsSettings& settings_start() { static const LsSettings s; return s; }
}
"""

FIXTURE = r"""
#include <algorithm>
#include <atomic>
#include <cstdint>
#include <cstdio>
#include <cstdlib>
#include <cstdarg>
#include <cstring>
#include <deque>
#include <map>
#include <memory>
#include <mutex>
#include <string>
#include <unordered_map>
#include <utility>
#include <vector>

#include "vk_internal.h"
#include "ubo_ssbo_fast.h"
#include "page_marks.h"
#include "sparse_mirror.h"
#include "import_dead.h"
#include "retired_give_back.h"

namespace mkwvk {

static int g_fail = 0;
#define CHECK(cond) do { if (!(cond)) { std::printf("FAIL(%d): %s\n", __LINE__, #cond); g_fail++; } } while (0)

@MEM_CONSTS@
@POOL_TYPES@

static std::atomic<uint64_t> pools_gen{1};
static std::atomic<uint64_t> guest_pools_gen{1};
static uint64_t mirror_epoch = 1, mem_rec_value = 10, mem_rec_high = 0, mem_completed = 0;
static bool g_mirrors = false;
static bool g_mirror_off_fast = true;
static bool g_desc_span_fast = true;
static bool mirror_upload = true;
static thread_local TlPool tl_pools[1024];
static Pool* last_pool = nullptr;
// (pools_mu's stand-in: counts the times it is taken)
static int g_pools_locks = 0;
struct CountedMutex {
    std::mutex m;
    void lock() { g_pools_locks++, m.lock(); }
    void unlock() { m.unlock(); }
};
static CountedMutex pools_mu;
static std::vector<Pool*> g_pools;
static std::vector<Pool*> mirror_wanted;
static std::vector<WriteBack> writebacks;
static std::unordered_map<uint64_t, std::pair<int64_t, int>> direct_by_pool;
static std::unordered_map<uint64_t, uint64_t> direct_bytes_by_pool;
[[maybe_unused]] static int64_t st_async_copies = 0;
static uint64_t g_pool_of_calls = 0;

static int g_mirror_on_calls = 0;   // (test_startup_line: mirror_on() asked from inside its own static's initializer)
static bool mirror_on() { return g_mirror_on_calls++, g_mirrors; }
static bool mirror_off_fast_on() { return g_mirror_off_fast; }
static bool desc_span_fast_on() { return g_desc_span_fast; }
static bool g_async_import = true;   // (RX_VK_ASYNC_IMPORT)
static bool async_import_on() { return g_async_import; }
static void texture_gpu_wrote(uint64_t, uint64_t) {}
static bool wb_leave_out(uint64_t, uint64_t, std::vector<std::pair<uint64_t, uint64_t>>&) { return false; }
static bool wb_skips_log() { return false; }
static void wb_skip_note(uint64_t, uint64_t) {}
static void early_in_place_write(uint64_t, uint64_t, uint64_t) {}
static Pool* pool_of(uint64_t guest, uint64_t size);   // (below: it asks the game's pools, as pool_lookup does)
static Pool* span_memo_live_pool(uint64_t lo, const Pool* p) {
    for (Pool* q : g_pools) {
        if (q && q == p && q->lo == lo) return q;
    }
    return nullptr;
}
static bool mirror_make(Pool&) { return false; }
static void mirror_sync(Pool& p) { p.synced_epoch = mirror_epoch; }
static void publish_cap_ranges() {}
static std::string g_log;   // (logf's lines, for mirror_on()'s startup line)
static void logf(const char* f, ...) {
    char b[512];
    va_list a;
    va_start(a, f);
    std::vsnprintf(b, sizeof b, f, a);
    va_end(a);
    if (g_log.size() < (1u << 16)) g_log += b, g_log += '\n';
}
static struct { struct { int mirrors = 0; } policy; } dev;   // (mirror_on()'s device policy)
// (RX_VK_ASYNC_IMPORT: an import under way, and the recording's stream the copy goes into)
static bool g_async_pending = false;
static VkBuffer g_stream_buf = VK_NULL_HANDLE;
static bool import_in_background(uint64_t, uint64_t) { return g_async_pending; }
static BufferRef stream_copy(const uint8_t*, uint64_t n) { return {g_stream_buf, 0x40, n, 0}; }
// (a virtual pool's pages, from 1 TB: where the game has them mapped now, and how far the mapping runs)
static uint64_t g_virt_guest = 0, g_virt_avail = 0;
static uint8_t g_bytes[4096];
static const uint8_t* fake_gpu_ptr(uint64_t gpu, uint64_t* avail) {
    *avail = gpu >= (1ull << 40) ? g_virt_avail : sizeof g_bytes;
    return *avail ? g_bytes : nullptr;
}
static uint64_t fake_gpu_guest(uint64_t gpu) { return gpu >= (1ull << 40) ? g_virt_guest : gpu; }
static uint32_t g_vmap_gen = 1;   // (the host's count of virtual page mappings: nvn_vmap_generation)
static uint32_t fake_vmap_generation() { return g_vmap_gen; }
struct Host {
    const uint8_t* (*gpu_ptr)(uint64_t, uint64_t*) = fake_gpu_ptr;
    uint64_t (*gpu_guest)(uint64_t) = fake_gpu_guest;
    uint32_t (*vmap_generation)() = fake_vmap_generation;
} g_host_inst;
static Host* host = &g_host_inst;
// (a pool retired, and its import given back: retire_pool, and retired_imports_give_back's pass over the retired pools)
static std::map<uint64_t, Pool> imported;
static std::deque<std::map<uint64_t, Pool>::node_type> retired_pools;
static Pool* pool_cache[4096];
static void shadow_free(Pool&) {}
static void guest_pages_set(uint64_t, uint64_t, uint64_t) {}
static int64_t import_now_ms() { return 0; }
static std::map<uint64_t, Pool>::node_type imported_take(std::map<uint64_t, Pool>::iterator it) { return imported.extract(it); }
@DEAD_IMPORT@
static std::deque<DeadImport> dead_imports;
static uint64_t dead_import_bytes = 0;

// (mem_in_place_part's stand-in: counts its loads, and the loads and exchanges asked with an ordering weaker than seq_cst)
static int g_weak_orders = 0, g_part_loads = 0;
struct SpyAtomic {
    std::atomic<uint64_t> v{0};
    uint64_t load(std::memory_order o = std::memory_order_seq_cst) {
        g_part_loads++;
        if (o != std::memory_order_seq_cst) g_weak_orders++;
        return v.load(o);
    }
    void store(uint64_t x) { v.store(x); }
    bool compare_exchange_weak(uint64_t& e, uint64_t d) { return v.compare_exchange_weak(e, d); }
    bool compare_exchange_weak(uint64_t& e, uint64_t d, std::memory_order ok, std::memory_order fail) {
        g_weak_orders++;
        return v.compare_exchange_weak(e, d, ok, fail);
    }
};

@KEY_ACTUAL@

@MEM_ACTUAL@

namespace tex_desc_memo {
constexpr size_t kSsboSets = 256, kSsboWays = 2;
struct SsboEntry { uint64_t base = 0, n = 0, stamp = 0; BufferRef ref{}; };
struct State { SsboEntry ssbo_ways[kSsboSets][kSsboWays]{}; uint8_t ssbo_mru[kSsboSets]{}; };
@SSBO_ACTUAL@
} // namespace tex_desc_memo

// (production pool_of() fast path: checks last_pool first, then requires GuestPool::holding before scanning imports)
static Pool* pool_of(uint64_t guest, uint64_t size) {
    g_pool_of_calls++;
    if (!size || size > UINT64_MAX - guest) return nullptr;
    if (last_pool && guest >= last_pool->lo && guest + size <= last_pool->hi) return last_pool;
    if (!guest_pools.empty() && GuestPool::holding(guest_pools, guest, size) < 0) return nullptr;
    for (Pool* p : g_pools) {
        if (p && guest >= p->lo && guest + size <= p->hi) {
            last_pool = p;
            return p;
        }
    }
    return nullptr;
}

// (retired_imports_give_back's pass over the retired pools, where an import goes back as soon as the GPU is past it)
static void retired_pass() {
    using retired_give_back::Mode;
    const Mode mode = Mode::AT_ONCE;
    const int64_t now = 0;
    const uint64_t idle_ms = 0, floor_ms = 0;
    uint64_t want = 0, retired_bytes = 0;
    size_t retired_alive = 0, gone = 0;
@RETIRED_PASS@
    (void)retired_bytes, (void)retired_alive;
}

// (vk_draw.cpp: the note of a read its caches served, and draw_begin_recording's line for it)
@DRAW_NOTED@
@DRAW_NOTE@
static void cached_read_begin_recording() {
@DRAW_BEGIN@
}

static void reset_caches() {
    for (auto& m : bind_memo) m = BindMemo{};
    span_memo_tbl = SpanMemoTable{};
    for (auto& t : tl_pools) t = TlPool{};
    mem_rec_part.store(0);
    mem_in_place_part.store(0);
    g_async_pending = false, g_stream_buf = VK_NULL_HANDLE, g_virt_guest = 0, g_virt_avail = 0;
    g_async_import = true, g_vmap_gen = 1, mem_completed = 0;
    stream_copy_served.store(false);
    bind_stamp_window.store(0);
    guest_pools_gen.store(1);
    last_pool = nullptr;
    tl_last_bind_guest_covered = true;
    guest_pools.clear(), imported.clear(), retired_pools.clear(), dead_imports.clear();
}

static void test_mirror_off_stamp_and_caches() {
    reset_caches();
    g_mirrors = false;
    g_mirror_off_fast = true;
    g_desc_span_fast = true;
    pools_gen.store(1);
    mirror_epoch = 1;
    mirror_upload = true;
    memory_recording_value(64, 0);   // (the window of values 64..95)

    Pool p0{};
    p0.lo = 0x10000000ull;
    p0.hi = 0x10400000ull;
    p0.buffer = 0xB001;
    p0.mirror = VK_NULL_HANDLE;
    p0.mstate = Pool::MIRROR_NONE;
    p0.heat = 0;
    g_pools = {&p0};
    guest_pools = {GuestPool{p0.lo, p0.hi}};
    GuestPool::link(guest_pools);
    const auto slot = [](uint64_t guest) -> TlPool& { return tl_pools[(guest >> 16) & 1023]; };

    const uint64_t stamp0 = gpu_bind_stamp();
    CHECK(g_bind_stamp_fast.load(std::memory_order_relaxed) == stamp0);

    // Populate ReadSpanTable via gpu_buffer_bind_with_span (under the lock: tl_pools' first 64 KiB slot)
    ReadSpanTable rst{};
    ReadSpan span{};
    BufferRef r0 = gpu_buffer_bind_with_span(p0.lo + 0x100, 256, &span);
    CHECK(r0.buffer == p0.buffer && r0.offset == 0x100 && r0.size == 256);
    CHECK(span.buf == p0.buffer && span.lo == p0.lo && span.hi == p0.hi);
    CHECK(span.heat_ptr == nullptr);
    CHECK(p0.heat == 0);
    CHECK(slot(p0.lo).p == &p0);
    rst.insert(p0.lo + 0x100, span);

    // The memory's own caches: another range of that slot from tl_pools, without the lock, and the same range again
    // from bind_memo. span_memo holds mirrors only, as on main: neither path stores an unmirrored pool there
    uint64_t calls_before = g_pool_of_calls;
    BufferRef r1 = gpu_buffer_bind(p0.lo + 0x2000, 512, false);
    CHECK(r1.buffer == p0.buffer && r1.offset == 0x2000);
    r1 = gpu_buffer_bind(p0.lo + 0x2000, 512, false);
    CHECK(r1.buffer == p0.buffer && r1.offset == 0x2000);
    CHECK(g_pool_of_calls == calls_before && span_memo_tbl.count == 0);
    // (a 64 KiB slot tl_pools has not seen is looked up under the lock, once)
    CHECK(slot(p0.lo + 0x30000).p == nullptr);
    BufferRef r2 = gpu_buffer_bind(p0.lo + 0x30000, 64, false);
    CHECK(r2.buffer == p0.buffer && r2.offset == 0x30000);
    CHECK(g_pool_of_calls == ++calls_before && slot(p0.lo + 0x30000).p == &p0 && span_memo_tbl.count == 0);
    CHECK(p0.heat == 0);

    // mirror_upload toggles, mirror_epoch bumps and new recordings within the window of values [64..95]:
    // stamp must NOT change, and both ReadSpanTable and tl_pools must keep hitting!
    for (uint64_t ep = 2; ep < 300; ep++) {
        mirror_upload = false;
        update_bind_stamp_fast();
        CHECK(gpu_bind_stamp() == stamp0);
        CHECK(g_bind_stamp_fast.load(std::memory_order_relaxed) == stamp0);

        memory_recording_value(64 + ep % kBindStampValues, 0);
        mirror_epoch = ep;
        mirror_upload = true;
        update_bind_stamp_fast();
        CHECK(gpu_bind_stamp() == stamp0);
        CHECK(g_bind_stamp_fast.load(std::memory_order_relaxed) == stamp0);

        BufferRef out{};
        CHECK(rst.lookup(p0.lo + 0x100 + (ep & 0xFF) * 16, 64, g_bind_stamp_fast.load(std::memory_order_relaxed), out, true, true));
        CHECK(out.buffer == p0.buffer);
        BufferRef tl_out = gpu_buffer_bind(p0.lo + 0x30000 + ep * 16, 64, false);
        CHECK(tl_out.buffer == p0.buffer && tl_out.offset == 0x30000 + ep * 16);
    }
    CHECK(g_pool_of_calls == calls_before && span_memo_tbl.count == 0);
    CHECK(p0.heat == 0);

    // The window is in the valves' unit and below both of their waits
    CHECK(kBindStampValues < import_dead::kDeadSubmitsPressed && kBindStampValues < kImportIdle);
    // The next window's first recording has a new stamp from memory_recording_value alone (no mirror_epoch bump, no
    // submission boundary), so every pool bound in it refreshes p->last_value
    p0.last_value = 64;
    memory_recording_value(96, 0);
    const uint64_t stamp96 = gpu_bind_stamp();
    CHECK(stamp96 != stamp0);
    CHECK(g_bind_stamp_fast.load(std::memory_order_relaxed) == stamp96);
    BufferRef stale{};
    CHECK(!rst.lookup(p0.lo + 0x100, 64, stamp96, stale, true, true));
    BufferRef refreshed = gpu_buffer_bind(p0.lo + 0x100, 64, false);
    CHECK(refreshed.buffer == p0.buffer && p0.last_value == 96);
    // A replay burst coalesces queued submissions into one recording: its value 700 further on, the epoch the same
    memory_recording_value(96 + 700, 0);
    CHECK(gpu_bind_stamp() != stamp96);
    CHECK(g_bind_stamp_fast.load(std::memory_order_relaxed) == gpu_bind_stamp());
    refreshed = gpu_buffer_bind(p0.lo + 0x100, 64, false);
    CHECK(refreshed.buffer == p0.buffer && p0.last_value == 796);
    CHECK(p0.heat == 0);
    // And stays steady again across the window, whatever the epoch
    const uint64_t stamp796 = gpu_bind_stamp();
    mirror_epoch = 5000;
    mirror_upload = false;
    update_bind_stamp_fast();
    CHECK(gpu_bind_stamp() == stamp796);

    // pools_gen++ (pool retire/evict) MUST immediately invalidate stamp!
    pools_gen.fetch_add(1, std::memory_order_relaxed);
    update_bind_stamp_fast();
    const uint64_t stamp_evict = gpu_bind_stamp();
    CHECK(stamp_evict != stamp796);
    CHECK(g_bind_stamp_fast.load(std::memory_order_relaxed) == stamp_evict);
}

// A read served from a stamp-keyed cache leaves its pool's last_value where the window's first binding put it: the
// valves count from pool_last_use, never sooner than they would from the pool's newest binding
static void test_last_use_bounds_valves() {
    reset_caches();
    g_mirrors = false;
    g_mirror_off_fast = true;
    pools_gen.store(1);
    mirror_upload = true;
    Pool p{};
    p.lo = 0x48000000ull;
    p.hi = 0x48100000ull;
    p.buffer = 0xF101;
    g_pools = {&p};
    guest_pools = {GuestPool{p.lo, p.hi}};
    GuestPool::link(guest_pools);
    memory_recording_value(32, 0);
    CHECK(gpu_buffer_bind(p.lo + 0x100, 64, false).buffer == p.buffer && p.last_value == 32);
    const uint64_t calls = g_pool_of_calls;
    for (uint64_t v = 33; v < 64; v++) {   // (bound at every value to the window's end, from bind_memo)
        memory_recording_value(v, 0);
        CHECK(gpu_buffer_bind(p.lo + 0x100, 64, false).buffer == p.buffer);
    }
    CHECK(g_pool_of_calls == calls && p.last_value == 32);
    const uint64_t newest = 63, all = ~0ull;
    CHECK(pool_last_use(p) >= newest);
    // (import_dead's wait, under pressure and not: over only past the newest binding's value plus the wait)
    CHECK(!import_dead::due(1, 0, newest + import_dead::kDeadSubmitsPressed, all, pool_last_use(p), all, true));
    CHECK(import_dead::due(1, 0, newest + import_dead::kDeadSubmitsPressed + 1, all, pool_last_use(p), all, true));
    CHECK(!import_dead::due(1, 0, newest + import_dead::kDeadSubmits, all, pool_last_use(p), all, false));
    CHECK(!import_dead::due(1, 0, all, all, pool_last_use(p), newest - 1, true));   // (the GPU not past it)
    // (imports_give_back's rule: mem_rec_value > its last use + kImportIdle)
    CHECK(!(newest + kImportIdle > pool_last_use(p) + kImportIdle));
    // Mirrors on, or the switch off: last_value itself, as on main
    g_mirrors = true;
    CHECK(pool_last_use(p) == p.last_value);
    g_mirrors = false, g_mirror_off_fast = false;
    CHECK(pool_last_use(p) == p.last_value);
}

// A game pool of 256 KiB in a 16 MiB import (import_chunk rounds it outwards): a read in the import's padding, outside
// every game pool and in a 64 KiB page nothing has bound, is the pool lookup's to answer. A cache of the import's whole
// range [p->lo, p->hi), as span_memo was for an unmirrored pool, would serve it the import's buffer
static void test_padding_not_from_span_memo() {
    reset_caches();
    g_mirrors = false;
    g_mirror_off_fast = true;
    g_desc_span_fast = true;
    pools_gen.store(1);
    mirror_upload = true;
    memory_recording_value(960, 0);
    Pool p{}, q{};
    p.lo = 0x70000000ull;
    p.hi = p.lo + (16ull << 20);
    p.buffer = 0xB0C;
    q.lo = 0x72000000ull;
    q.hi = q.lo + (16ull << 20);
    q.buffer = 0xB0E;
    g_pools = {&p, &q};
    guest_pools = {GuestPool{p.lo + 0x100000, p.lo + 0x140000}, GuestPool{q.lo + 0x100000, q.lo + 0x140000}};
    GuestPool::link(guest_pools);
    // (bound inside the game pool by both paths: under the lock, then from tl_pools; then bind q so last_pool != &p,
    // matching production pool_of() where a probe of p's padding must reach pool_lookup()/GuestPool::holding)
    ReadSpanTable rst{};
    ReadSpan sp{};
    CHECK(gpu_buffer_bind_with_span(p.lo + 0x100100, 256, &sp).buffer == p.buffer);
    CHECK(sp.buf == p.buffer && sp.lo == p.lo + 0x100000 && sp.hi == p.lo + 0x140000 && sp.pool_base == p.lo);
    rst.insert(p.lo + 0x100100, sp);
    BufferRef pad_out{};
    // Padding in the SAME 1 MiB bucket and SAME recording must NEVER hit ReadSpanTable or enter SSBO memo!
    CHECK(!rst.lookup(p.lo + 0x150000, 256, g_bind_stamp_fast.load(std::memory_order_relaxed), pad_out, true, true));
    // A read crossing past the GuestPool's end in the same 64 KiB bucket must miss tl_pools, mark guest_covered=false,
    // and never be stored in bind_memo or ssbo_memo even while last_pool == &p!
    tex_desc_memo::State sm{};
    const uint64_t sm_stamp = g_bind_stamp_fast.load(std::memory_order_relaxed);
    const BufferRef pad_edge = gpu_buffer_bind(p.lo + 0x13FF00, 512, false);
    CHECK(pad_edge.buffer == p.buffer && !memory_last_bind_guest_covered());
    if (memory_last_bind_guest_covered()) tex_desc_memo::ssbo_store(sm, p.lo + 0x13FF00, 512, sm_stamp, pad_edge);
    BufferRef sm_out{};
    CHECK(!tex_desc_memo::ssbo_lookup(sm, p.lo + 0x13FF00, 512, sm_stamp, sm_out));
    CHECK(gpu_buffer_bind(p.lo + 0x100200, 256, false).buffer == p.buffer && memory_last_bind_guest_covered());
    tex_desc_memo::ssbo_store(sm, p.lo + 0x100200, 256, sm_stamp, BufferRef{p.buffer, 0x100200, 256, 0});
    CHECK(tex_desc_memo::ssbo_lookup(sm, p.lo + 0x100200, 256, sm_stamp, sm_out) && sm_out.buffer == p.buffer);
    CHECK(gpu_buffer_bind(q.lo + 0x100100, 256, false).buffer == q.buffer);
    CHECK(span_memo_tbl.count == 0);
    const uint64_t calls = g_pool_of_calls;
    CHECK(!gpu_buffer_bind(p.lo + 0x800000, 256, false));
    CHECK(!gpu_buffer_bind(p.lo + 0x13FF00, 512, false));   // (not cached in bind_memo either!)
    CHECK(g_pool_of_calls == calls + 2 && span_memo_tbl.count == 0);
    CHECK(gpu_buffer_bind(p.lo + 0x100300, 256, false).buffer == p.buffer);   // (the game pool still binds)
    // Removing a guest pool bumps guest_pools_gen + updates the bind stamp so cross-recording caches invalidate at once
    const uint64_t s_before_sync = gpu_bind_stamp();
    guest_pools_gen.fetch_add(1, std::memory_order_relaxed);
    update_bind_stamp_fast();
    CHECK(gpu_bind_stamp() != s_before_sync && g_bind_stamp_fast.load(std::memory_order_relaxed) == gpu_bind_stamp());
    CHECK(!rst.lookup(p.lo + 0x100100, 256, g_bind_stamp_fast.load(std::memory_order_relaxed), pad_out, true, true));
}

// A pool retired while a held submission's older value is recorded: a read served from a cache keyed on the stamp bound
// it in a submission newer than its last_value, and its import waits for that one (pool_last_use)
static void test_retired_pool_waits_for_cached_reads() {
    reset_caches();
    g_mirrors = false;
    g_mirror_off_fast = true;
    pools_gen.store(1);
    mirror_upload = true;
    const uint64_t lo = 0x78000000ull;
    Pool& p = imported[lo];
    p.lo = lo, p.hi = lo + 0x100000, p.buffer = 0xB0D, p.memory = 0xD0D;
    g_pools = {&p};
    guest_pools = {GuestPool{p.lo, p.hi}};
    GuestPool::link(guest_pools);
    memory_recording_value(40, 0);
    CHECK(gpu_buffer_bind(lo + 0x100, 64, false).buffer == p.buffer && p.last_value == 40);
    memory_recording_value(63, 0);   // (the window's last value: bound from bind_memo, last_value left where it was)
    CHECK(gpu_buffer_bind(lo + 0x100, 64, false).buffer == p.buffer && p.last_value == 40);
    memory_recording_value(35, 0);   // (a held submission resumed: an older value, the same window and stamp)
    const uint64_t s = gpu_bind_stamp();
    retire_pool(imported.find(lo));
    g_pools = {};
    CHECK(gpu_bind_stamp() != s && imported.empty() && retired_pools.size() == 1);
    Pool& r = retired_pools.back().mapped();
    CHECK(&r == &p && r.retired_value >= 63);
    // The GPU past the submission that retired it and past last_value, not past the cached read's: the import stays
    mem_completed = 62;
    retired_pass();
    CHECK(dead_imports.empty() && r.buffer == 0xB0D && r.memory == 0xD0D);
    r.retired_value = 35;   // (and by its last use alone, the rule's other half)
    retired_pass();
    CHECK(dead_imports.empty() && r.buffer == 0xB0D && r.memory == 0xD0D);
    // Past every value the window could have bound it at: queued, and freed no sooner than the cached read's submission
    mem_completed = 40 + kBindStampValues - 1;
    retired_pass();
    CHECK(dead_imports.size() == 1 && dead_imports.back().value >= 63 && r.buffer == VK_NULL_HANDLE);
    CHECK(dead_import_bytes == r.hi - r.lo);
    // The switch off: last_value itself, as on main
    g_mirror_off_fast = false;
    Pool& q = imported[lo];
    q.lo = lo, q.hi = lo + 0x100000, q.buffer = 0xB0E, q.memory = 0xD0E, q.last_value = 40;
    mem_rec_value = 35;
    retire_pool(imported.find(lo));
    CHECK(retired_pools.back().mapped().retired_value == 40);
    mem_completed = 40;
    retired_pass();
    CHECK(dead_imports.size() == 2 && dead_imports.back().value == 40);
}

// A recording's start (memory_recording_value) takes pools_mu only where the stamp is new, and writes the stamp's fast
// copy under it; the stream copies' flag is read only with RX_VK_ASYNC_IMPORT
static void test_new_recording_lock_and_copy_flag() {
    reset_caches();
    g_mirrors = false;
    g_mirror_off_fast = true;
    pools_gen.store(1);
    mirror_upload = true;
    const uint64_t first = 40 * kBindStampValues;   // (a window's first value)
    memory_recording_value(first, 0);
    const uint64_t s = gpu_bind_stamp();
    int locks = g_pools_locks;
    for (uint64_t v = first + 1; v < first + kBindStampValues; v++) memory_recording_value(v, 0);
    CHECK(g_pools_locks == locks && gpu_bind_stamp() == s);
    memory_recording_value(first + kBindStampValues, 0);   // (the next window)
    CHECK(g_pools_locks == locks + 1 && gpu_bind_stamp() != s);
    CHECK(g_bind_stamp_fast.load(std::memory_order_relaxed) == gpu_bind_stamp());
    // RX_VK_ASYNC_IMPORT off, the default: nothing sets the flag, and a recording's start does not read it
    g_async_import = false;
    stream_copy_served.store(true);
    locks = g_pools_locks;
    const uint64_t s2 = gpu_bind_stamp();
    memory_recording_value(first + kBindStampValues + 1, 0);
    CHECK(stream_copy_served.load() && g_pools_locks == locks && gpu_bind_stamp() == s2);
    // On: taken, and the recording's stamp new, under the lock
    g_async_import = true;
    memory_recording_value(first + kBindStampValues + 2, 0);
    CHECK(!stream_copy_served.load() && g_pools_locks == locks + 1 && gpu_bind_stamp() != s2);
    CHECK(g_bind_stamp_fast.load(std::memory_order_relaxed) == gpu_bind_stamp());
    // Mirrors on: nothing here (the stamp changes at the submission's start, under memory_begin_submission's lock)
    g_mirrors = true;
    stream_copy_served.store(true);
    locks = g_pools_locks;
    memory_recording_value(first + 4 * kBindStampValues, 0);
    CHECK(stream_copy_served.load() && g_pools_locks == locks);
}

// RX_VK_ASYNC_IMPORT: a copy in the recording's stream is that recording's alone
static void test_stream_copy_one_recording() {
    reset_caches();
    g_mirrors = false;
    g_mirror_off_fast = true;
    pools_gen.store(1);
    mirror_upload = true;
    g_pools = {};
    memory_recording_value(320, 0);
    const uint64_t a = 0x50000000ull;
    const uint64_t s1 = gpu_bind_stamp();
    g_async_pending = true, g_stream_buf = 0x5001;
    tl_last_bind_guest_covered = false;
    BufferRef c1 = gpu_buffer_bind(a, 256, false);
    CHECK(c1.buffer == 0x5001 && c1.offset == 0x40);
    CHECK(memory_last_bind_guest_covered());
    // (what the draw keeps, kept_vb and the storage buffer memo, is keyed on the stamp read after the bind)
    const uint64_t kept = g_bind_stamp_fast.load(std::memory_order_relaxed);
    CHECK(kept == s1 && gpu_bind_stamp() == s1);   // (within the recording: reused, as on main)
    CHECK(vertex_bind_reuse(a, 256, g_bind_stamp_fast.load(std::memory_order_relaxed), 0, a, 256, kept, 0, 1));
    g_stream_buf = 0x5002;   // (the memory's own memos do not remember a copy)
    CHECK(gpu_buffer_bind(a, 256, false).buffer == 0x5002);
    // The next recording, in the same window of values: a stamp of its own, the kept copy not reused
    memory_recording_value(321, 0);
    CHECK(gpu_bind_stamp() != s1);
    CHECK(g_bind_stamp_fast.load(std::memory_order_relaxed) == gpu_bind_stamp());
    CHECK(!vertex_bind_reuse(a, 256, g_bind_stamp_fast.load(std::memory_order_relaxed), 0, a, 256, kept, 0, 1));
    // A recording that served no copy leaves the stamp to the next
    const uint64_t s2 = gpu_bind_stamp();
    memory_recording_value(322, 0);
    CHECK(gpu_bind_stamp() == s2);
    // The import landed: the pool's reference survives the recording boundary
    g_async_pending = false;
    Pool p{};
    p.lo = a;
    p.hi = a + 0x100000;
    p.buffer = 0xB0A;
    g_pools = {&p};
    guest_pools = {GuestPool{p.lo, p.hi}};
    GuestPool::link(guest_pools);
    CHECK(gpu_buffer_bind(a, 256, false).buffer == p.buffer);
    const uint64_t calls = g_pool_of_calls;
    memory_recording_value(323, 0);
    CHECK(gpu_bind_stamp() == s2);
    CHECK(gpu_buffer_bind(a, 256, false).buffer == p.buffer && g_pool_of_calls == calls);
}

// A virtual pool's pages mapped elsewhere in an imported pool, the address, the size and the stamp all the same
static void test_virtual_remap() {
    reset_caches();
    g_mirrors = false;
    g_mirror_off_fast = true;
    pools_gen.store(1);
    mirror_upload = true;
    memory_recording_value(640, 0);
    Pool p{};
    p.lo = 0x60000000ull;
    p.hi = 0x60400000ull;
    p.buffer = 0xB0B;
    g_pools = {&p};
    guest_pools = {GuestPool{p.lo, p.hi}};
    GuestPool::link(guest_pools);
    const uint64_t v = (1ull << 40) + 0x1000;
    g_virt_guest = p.lo + 0x1000, g_virt_avail = 4096;
    const uint64_t s = gpu_bind_stamp();
    BufferRef r1 = gpu_buffer_bind(v, 256, false);
    CHECK(r1.buffer == p.buffer && r1.offset == 0x1000);
    r1 = gpu_buffer_bind(v, 256, false);   // (from bind_memo, keyed on the guest address the translation gave)
    CHECK(r1.buffer == p.buffer && r1.offset == 0x1000);
    memory_recording_value(641, 0);        // (between recordings)
    g_virt_guest = p.lo + 0x9000;
    CHECK(gpu_bind_stamp() == s);
    BufferRef r2 = gpu_buffer_bind(v, 256, false);
    CHECK(r2.buffer == p.buffer && r2.offset == 0x9000);
    g_virt_avail = 128;                    // (the mapping no longer holds the whole range)
    CHECK(!gpu_buffer_bind(v, 256, false));
    g_virt_avail = 4096;
    ReadSpan span{};                       // (no span for the draw's ReadSpanTable either)
    CHECK(gpu_buffer_bind_with_span(v, 256, &span).offset == 0x9000 && span.buf == VK_NULL_HANDLE);
    // The draw's vertex streams under that one stamp: the set bound (vertex_set_same) and the stream kept (kept_vb,
    // vertex_bind_reuse) stay while the host's mappings of virtual pages are the same ...
    uint64_t addr[16]{}, size[16]{};
    uint32_t stride[16]{};
    addr[0] = v, size[0] = 256, stride[0] = 16;
    addr[1] = p.lo, size[1] = 256, stride[1] = 16;
    const uint32_t g1 = host->vmap_generation();
    CHECK(vertex_set_same(s, g1, addr, size, stride, s, g1, addr, size, stride, 1));
    CHECK(vertex_bind_reuse(v, 256, s, g1, v, 256, s, g1, 1));
    // ... and both are looked up again once a page is mapped elsewhere: the host counts it, the stamp stays
    g_virt_guest = p.lo + 0xA000, g_vmap_gen++;
    const uint32_t g2 = host->vmap_generation();
    CHECK(gpu_bind_stamp() == s && g2 != g1);
    CHECK(!vertex_set_same(s, g2, addr, size, stride, s, g1, addr, size, stride, 1));
    CHECK(!vertex_bind_reuse(v, 256, s, g2, v, 256, s, g1, 1));
    CHECK(gpu_buffer_bind(v, 256, false).offset == 0xA000);   // (what the stream then binds)
    CHECK(vertex_bind_reuse(p.lo, 256, s, g2, p.lo, 256, s, g1, 1));   // (a stream below 1 TB: the mappings are not its)
}

// The draw's caches keyed on the stamp (ReadSpanTable, the storage buffer memo, kept_vb) serve a read with no call into
// the memory: the first one in each recording notes the part's in-place read, the stamp the same across the two
static void test_cached_read_noted_each_recording() {
    reset_caches();
    g_mirrors = false;
    g_mirror_off_fast = true;
    g_mirror_off_fast_active.store(true);   // (as mirror_on() and memory_recording_part publish it)
    pools_gen.store(1);
    mirror_upload = true;
    memory_recording_value(128, 0);
    const uint64_t s = gpu_bind_stamp();
    mem_rec_part.store(200);
    cached_read_begin_recording();
    CHECK(memory_in_place_part() == 0);
    note_mirror_off_cached_read();
    CHECK(memory_in_place_part() == 200);
    const int loads = g_part_loads;   // (the recording's later hits: the memory is not asked again)
    for (int i = 0; i < 100; i++) note_mirror_off_cached_read();
    CHECK(g_part_loads == loads);
    // The next recording, the stamp kept: its first hit notes its own part
    memory_recording_value(129, 0);
    CHECK(gpu_bind_stamp() == s);
    mem_rec_part.store(201);
    cached_read_begin_recording();
    CHECK(memory_in_place_part() == 200);
    note_mirror_off_cached_read();
    CHECK(memory_in_place_part() == 201);
    // Mirrors on, or the switch off: nothing noted here (a mirror's read is not in place; the stamp is new each submission)
    g_mirror_off_fast_active.store(false);
    mem_rec_part.store(202);
    cached_read_begin_recording();
    note_mirror_off_cached_read();
    CHECK(memory_in_place_part() == 201);
}

// Mirrors on with the switch on: the in-place part's loads and exchanges are main's (seq_cst)
static void test_mirror_on_orderings() {
    for (int mode = 0; mode < 3; mode++) {
        reset_caches();
        g_mirrors = mode == 0;
        g_mirror_off_fast = mode != 1;
        g_weak_orders = 0;
        mem_rec_part.store(7);
        note_in_place_read(false);
        note_in_place_read(true);
        CHECK(memory_in_place_part() == 8);
        if (mode == 2) CHECK(g_weak_orders > 0);   // (mirrors off, the switch on: relaxed, release and acquire)
        else CHECK(g_weak_orders == 0);
    }
}

static void test_mirror_on_and_switch_off_preserved() {
    // 1. mirror_on() == true: every mirror_upload toggle and mirror_epoch++ MUST change stamp, and heat increments!
    reset_caches();
    g_mirrors = true;
    g_mirror_off_fast = true;
    pools_gen.store(5);
    mirror_epoch = 10;
    mirror_upload = true;
    update_bind_stamp_fast();

    Pool pm{};
    pm.lo = 0x20000000ull;
    pm.hi = 0x20400000ull;
    pm.buffer = 0xC001;
    pm.mirror = 0xD001;
    pm.mstate = Pool::MIRROR_ON;
    pm.synced_epoch = 10;
    pm.heat = 0;
    g_pools = {&pm};

    const uint64_t s_on = gpu_bind_stamp();
    mirror_upload = false;
    update_bind_stamp_fast();
    CHECK(gpu_bind_stamp() != s_on);
    CHECK(g_bind_stamp_fast.load(std::memory_order_relaxed) == gpu_bind_stamp());

    mirror_upload = true;
    mirror_epoch = 11;
    pm.synced_epoch = 11;
    update_bind_stamp_fast();
    CHECK(gpu_bind_stamp() != s_on);

    ReadSpan span{};
    BufferRef r = gpu_buffer_bind_with_span(pm.lo + 0x40, 512, &span);
    CHECK(r.buffer == pm.mirror);
    CHECK(span.heat_ptr == &pm.heat);
    CHECK(pm.heat == 512);
    ReadSpanTable rst{};
    rst.insert(pm.lo + 0x40, span);
    BufferRef out{};
    CHECK(rst.lookup(pm.lo + 0x80, 1024, g_bind_stamp_fast.load(std::memory_order_relaxed), out, true, true));
    CHECK(pm.heat == 512 + 1024);

    // 2. RX_VK_MIRROR_OFF_FAST=0 when !mirror_on(): restores exact old behavior!
    reset_caches();
    g_mirrors = false;
    g_mirror_off_fast = false;
    pools_gen.store(7);
    mirror_epoch = 20;
    mirror_upload = true;
    update_bind_stamp_fast();

    Pool p0{};
    p0.lo = 0x30000000ull;
    p0.hi = 0x30400000ull;
    p0.buffer = 0xE001;
    p0.mstate = Pool::MIRROR_NONE;
    p0.heat = 0;
    g_pools = {&p0};

    const uint64_t s_off = gpu_bind_stamp();
    mirror_upload = false;
    update_bind_stamp_fast();
    CHECK(gpu_bind_stamp() != s_off);
    mirror_upload = true;
    mirror_epoch = 21;
    update_bind_stamp_fast();
    CHECK(gpu_bind_stamp() != s_off);

    span = {};
    r = gpu_buffer_bind_with_span(p0.lo + 0x40, 256, &span);
    CHECK(r.buffer == p0.buffer);
    CHECK(span.heat_ptr == &p0.heat);
    CHECK(p0.heat == 256);
    // span_memo must NOT store unmirrored pool when switch is off
    (void)gpu_buffer_bind(p0.lo + 0x80, 256, false);
    CHECK(span_memo_tbl.count == 0);
    CHECK(p0.heat == 512);
}

static void test_note_in_place_read_monotonic() {
    for (int fast = 0; fast < 2; fast++) {
        reset_caches();
        g_mirrors = false;
        g_mirror_off_fast = (fast == 1);
        mem_rec_part.store(10);
        CHECK(memory_in_place_part() == 0);
        note_in_place_read(false);
        CHECK(memory_in_place_part() == 10);
        note_in_place_read(true);
        CHECK(memory_in_place_part() == 11);
        // Smaller rec_part must NEVER regress mem_in_place_part
        mem_rec_part.store(5);
        note_in_place_read(false);
        CHECK(memory_in_place_part() == 11);
        note_in_place_read(true);
        CHECK(memory_in_place_part() == 11);
        // Advancing rec_part advances mem_in_place_part
        mem_rec_part.store(25);
        note_in_place_read(false);
        CHECK(memory_in_place_part() == 25);
    }

    // Verify bind_memo hit, tl_pools hit, and memory_note_in_place_read_fast() all note in-place reads
    reset_caches();
    g_mirrors = false;
    g_mirror_off_fast = true;
    pools_gen.store(1);
    mirror_epoch = 1;
    mirror_upload = true;
    memory_recording_value(10, 0);
    Pool p{};
    p.lo = 0x40000000ull;
    p.hi = 0x40100000ull;
    p.buffer = 0xF001;
    g_pools = {&p};
    guest_pools = {GuestPool{p.lo, p.hi}};
    GuestPool::link(guest_pools);

    mem_rec_part.store(100);
    CHECK(gpu_buffer_bind(p.lo + 0x100, 64, false).buffer == p.buffer);
    CHECK(memory_in_place_part() == 100);

    // Next recording part, same address -> hits bind_memo, must still raise mem_in_place_part to 101!
    mem_rec_part.store(101);
    CHECK(gpu_buffer_bind(p.lo + 0x100, 64, false).buffer == p.buffer);
    CHECK(memory_in_place_part() == 101);

    // Next recording part, different offset -> served from tl_pools, must raise mem_in_place_part to 102!
    mem_rec_part.store(102);
    CHECK(gpu_buffer_bind(p.lo + 0x200, 64, false).buffer == p.buffer);
    CHECK(memory_in_place_part() == 102);

    // Outside recording (mirror_upload = false) hitting bind_memo -> must raise to 103!
    mirror_upload = false;
    CHECK(gpu_buffer_bind(p.lo + 0x100, 64, false).buffer == p.buffer);
    CHECK(memory_in_place_part() == 103);

    // vk_draw.cpp cached-hit helper memory_note_in_place_read_fast()
    mirror_upload = true;
    mem_rec_part.store(110);
    memory_note_in_place_read_fast();
    CHECK(memory_in_place_part() == 110);
    mirror_upload = false;
    memory_note_in_place_read_fast();
    CHECK(memory_in_place_part() == 111);
}

static void test_cap_arena_gating() {
    constexpr uint64_t MB = 1ull << 20;
    constexpr uint64_t kUnlim = ~0ull;
    // !mirror_on() + RX_VK_MIRROR_OFF_FAST=1 + unset env -> 0 (skips 768 MB pin!)
    CHECK(cap_arena_bytes_for(nullptr, true, kUnlim, false, true) == 0);
    CHECK(cap_arena_bytes_for("", true, kUnlim, false, true) == 0);
    // mirror_on() + unset env + ready + sufficient spare cap -> 768 MB
    CHECK(cap_arena_bytes_for(nullptr, true, kUnlim, true, true) == 768 * MB);
    // !mirror_on() + RX_VK_MIRROR_OFF_FAST=0 + unset env -> 768 MB (old behavior)
    CHECK(cap_arena_bytes_for(nullptr, true, kUnlim, false, false) == 768 * MB);
    // Explicit RX_VK_CAP_ARENA_MB always overrides even when !mirror_on()
    CHECK(cap_arena_bytes_for("512", true, kUnlim, false, true) == 512 * MB);
    CHECK(cap_arena_bytes_for("0", true, kUnlim, true, true) == 0);
    CHECK(cap_arena_bytes_for("4096", true, kUnlim, false, true) == 2048 * MB);
    // Small spare cap or !ready -> 0 when unset
    CHECK(cap_arena_bytes_for(nullptr, true, 32 * MB, true, true) == 0);
    CHECK(cap_arena_bytes_for(nullptr, false, kUnlim, true, true) == 0);
}

static void test_startup_line() {
    // mirror_on()'s own body (mirror_on_once: its once-a-run static dropped) in each mode: one line with the switch's value
    // and whether it is in effect, mirrors on or off, and the fast copy of the switch in effect published
    const bool active_was = g_mirror_off_fast_active.load();
    for (int m = 0; m < 2; m++) {
        for (int f = 0; f < 2; f++) {
            dev.policy.mirrors = m, g_mirror_off_fast = f, g_log.clear();
            const int calls = g_mirror_on_calls;
            CHECK(mirror_on_once() == (m != 0));
            CHECK(g_mirror_on_calls == calls);   // (in the shipped build a call there re-enters mirror_on()'s static)
            char want[96];
            std::snprintf(want, sizeof want, "vk: RX_VK_MIRROR_OFF_FAST=%d: %s\n", f,
                          m ? "not in effect (VRAM mirrors on)" : f ? "active (no VRAM mirrors)" : "disabled (no VRAM mirrors)");
            size_t lines = 0;   // (the switch's lines: this one alone)
            for (size_t at = g_log.find("RX_VK_MIRROR_OFF_FAST"); at != std::string::npos; at = g_log.find("RX_VK_MIRROR_OFF_FAST", at + 1))
                lines++;
            const std::string line = std::string("\n") + want;   // (a whole line, from its start)
            CHECK(lines == 1 && ("\n" + g_log).find(line) != std::string::npos);
            CHECK(g_mirror_off_fast_active.load() == (!m && f));
        }
    }
    g_mirror_off_fast_active.store(active_was), g_mirror_off_fast = true, dev.policy.mirrors = 0, g_log.clear();
}

} // namespace mkwvk

int main() {
    mkwvk::test_mirror_off_stamp_and_caches();
    mkwvk::test_last_use_bounds_valves();
    mkwvk::test_padding_not_from_span_memo();
    mkwvk::test_retired_pool_waits_for_cached_reads();
    mkwvk::test_new_recording_lock_and_copy_flag();
    mkwvk::test_stream_copy_one_recording();
    mkwvk::test_virtual_remap();
    mkwvk::test_cached_read_noted_each_recording();
    mkwvk::test_mirror_on_orderings();
    mkwvk::test_mirror_on_and_switch_off_preserved();
    mkwvk::test_note_in_place_read_monotonic();
    mkwvk::test_cap_arena_gating();
    mkwvk::test_startup_line();
    if (mkwvk::g_fail) {
        std::printf("FAILED: %d checks\n", mkwvk::g_fail);
        return 1;
    }
    std::printf("PASS: RX_VK_MIRROR_OFF_FAST stamp stability, last_value refresh, valves and retired pools, no unmirrored span_memo, the recording's lock, stream copies, virtual remaps, cached reads noted, heat skip, note_in_place_read orderings, and cap_arena gating\n");
    return 0;
}
"""

STAMP_OFF = ("return pools_gen.load(std::memory_order_relaxed) ^\n"
             "               (guest_pools_gen.load(std::memory_order_relaxed) * 0xBF58476D1CE4E5B9ull) ^\n"
             "               (bind_stamp_window.load(std::memory_order_relaxed) * 0x9E3779B97F4A7C15ull) ^")

# (name, the source: "mem" vk_memory.cpp, "key" draw_key.h or "draw" vk_draw.cpp, its text, the broken text; and for some
# the check that must be among those that fail, where an earlier one fails too)
MUST_FAIL = (
    ("drop_pools_gen_in_mirror_off", "mem", STAMP_OFF,
     "return (guest_pools_gen.load(std::memory_order_relaxed) * 0xBF58476D1CE4E5B9ull) ^\n"
     "               (bind_stamp_window.load(std::memory_order_relaxed) * 0x9E3779B97F4A7C15ull) ^"),
    ("drop_guest_pools_gen_in_mirror_off", "mem", STAMP_OFF,
     "return pools_gen.load(std::memory_order_relaxed) ^\n"
     "               (bind_stamp_window.load(std::memory_order_relaxed) * 0x9E3779B97F4A7C15ull) ^"),
    ("drop_value_refresh_in_mirror_off", "mem", STAMP_OFF,
     "return pools_gen.load(std::memory_order_relaxed) ^\n"
     "               (guest_pools_gen.load(std::memory_order_relaxed) * 0xBF58476D1CE4E5B9ull) ^"),
    ("read_span_unclamped_padding", "mem",
     "if (mirror_off_fast_active() && tl_span_out->buf != VK_NULL_HANDLE) {",
     "if (false && mirror_off_fast_active() && tl_span_out->buf != VK_NULL_HANDLE) {"),
    # F3: the window counted in mirror epochs again, twice as long as the pressed wait, the valves reading a stale
    # last_value, and the stamp not following the recording's value
    ("f3_stamp_window_in_epochs", "mem", "(bind_stamp_window.load(std::memory_order_relaxed) * 0x9E3779B97F4A7C15ull)",
     "((mirror_epoch >> 8) * 0x9E3779B97F4A7C15ull)"),
    ("f3_window_past_dead_wait", "mem", "constexpr uint64_t kBindStampValues = 32;",
     "constexpr uint64_t kBindStampValues = 64;"),
    ("f3_valves_read_stale_last_value", "mem",
     "return p.last_value + (mirror_off_fast_active() ? kBindStampValues - 1 : 0);",
     "return p.last_value;"),
    ("f3_stamp_not_updated_at_recording", "mem", "    update_bind_stamp_fast();\n}\n/// The newest submission that may",
     "}\n/// The newest submission that may"),
    ("drop_mirror_on_epoch", "mem",
     "return pools_gen.load(std::memory_order_relaxed) ^ (mirror_epoch * 0x9E3779B97F4A7C15ull) ^",
     "return pools_gen.load(std::memory_order_relaxed) ^"),
    ("drop_mirror_on_upload", "mem",
     "(mirror_upload ? 0xD6E8FEB86659FD93ull : 0ull);",
     "0ull;"),
    ("always_add_heat_mirror_off", "mem",
     "mirror_off_fast_active() ? nullptr : &p.heat,",
     "&p.heat,"),
    # F11: with mirrors on, the startup line saying the switch is in effect
    ("f11_mirrors_on_line_says_active", "mem",
     'return mirrors ? "not in effect (VRAM mirrors on)" : on ?',
     "return on ?",
     "lines == 1"),
    ("f11_state_published_through_mirror_on", "mem",
     "g_mirror_off_fast_active.store(!v && mirror_off_fast_on(), std::memory_order_release);",
     "g_mirror_off_fast_active.store(!v && mirror_off_fast_active(), std::memory_order_release);",
     "g_mirror_on_calls == calls"),
    ("f11_second_line_with_mirrors_on", "mem",
     "mirror_off_fast_state(v, mirror_off_fast_on()));",
     'mirror_off_fast_state(v, mirror_off_fast_on()));\n        if (v) logf("vk: RX_VK_MIRROR_OFF_FAST=1: active (no VRAM mirrors)");',
     "lines == 1"),
    ("f11_line_malformed", "mem",
     'logf("vk: RX_VK_MIRROR_OFF_FAST=%d: %s",',
     'logf("vk: vk: RX_VK_MIRROR_OFF_FAST=%d: %s",',
     "lines == 1"),
    ("f11_line_logged_with_mirrors_off_only", "mem",
     '        logf("vk: RX_VK_MIRROR_OFF_FAST=%d: %s",',
     '        if (!v)\n        logf("vk: RX_VK_MIRROR_OFF_FAST=%d: %s",',
     "lines == 1"),
    ("skip_cap_arena_gate", "mem",
     "if (!(env && *env) && !mirrors && mirror_off_fast) mb = 0;",
     "if (false) mb = 0;"),
    ("break_note_in_place_monotonic", "mem",
     "while (seen < part && !mem_in_place_part.compare_exchange_weak(seen, part, std::memory_order_release,\n"
     "                                                                       std::memory_order_relaxed)) {}",
     "mem_in_place_part.store(part); (void)seen;"),
    # An unmirrored pool cached in span_memo again, by the import's whole range (the tl_pools path)
    ("unmirrored_pool_in_span_memo", "mem",
     "            maybe_populate_read_span(*p, gpu, off, size, p->buffer, false, tl.gp_lo, tl.gp_hi);\n            note_in_place_read(!mirror_upload);",
     "            maybe_populate_read_span(*p, gpu, off, size, p->buffer, false, tl.gp_lo, tl.gp_hi);\n"
     "            span_memo_tbl.stamp = gpu_bind_stamp(), span_memo_tbl.count = 1;\n"
     "            span_memo_tbl.entries[0] = SpanMemo{p->lo, p->hi, p->buffer, p, 0, 0};\n"
     "            note_in_place_read(!mirror_upload);",
     "!gpu_buffer_bind(p.lo + 0x800000, 256, false)"),
    # A retired pool's import counted from last_value, not from the cached reads' submissions: retired, queued, freed
    ("retired_value_from_stale_last_value", "mem",
     "old->retired_value = std::max(pool_last_use(*old), mem_rec_value);",
     "old->retired_value = std::max(old->last_value, mem_rec_value);"),
    ("retired_import_queued_by_stale_last_value", "mem",
     "pool_last_use(p) <= mem_completed && retired_give_back::due(",
     "p.last_value <= mem_completed && retired_give_back::due("),
    ("retired_import_freed_at_stale_last_value", "mem",
     "dead_imports.push_back({p.buffer, p.memory, std::max(mem_rec_value, pool_last_use(p)),",
     "dead_imports.push_back({p.buffer, p.memory, std::max(mem_rec_value, p.last_value),"),
    # A recording's start: the stamp's fast copy written without pools_mu, the lock taken at every recording, and the
    # stream copies' flag read with RX_VK_ASYNC_IMPORT off
    ("stamp_written_without_pools_mu", "mem",
     "    std::lock_guard lk(pools_mu);\n    bind_stamp_window.store(win, std::memory_order_relaxed);",
     "    bind_stamp_window.store(win, std::memory_order_relaxed);"),
    ("pools_mu_taken_at_every_recording", "mem",
     "    if (!copied && win == bind_stamp_window.load(std::memory_order_relaxed) &&\n"
     "        g_bind_stamp_fast.load(std::memory_order_relaxed) == calc_bind_stamp())\n"
     "        return;\n",
     ""),
    ("copy_flag_read_without_async_import", "mem",
     "const bool copied = async_import_on() && stream_copy_served.exchange(",
     "const bool copied = stream_copy_served.exchange("),
    # F1: a stream copy not noted, or the next recording keeping the stamp after one
    ("f1_stream_copy_not_noted", "mem",
     "stream_copy_served.store(true, std::memory_order_relaxed);   // (this recording's alone: calc_bind_stamp)",
     ""),
    ("f1_stream_copy_leaves_guest_covered_stale", "mem",
     "                    st_async_copies++;\n                    tl_last_bind_guest_covered = true;\n",
     "                    st_async_copies++;\n",
     "memory_last_bind_guest_covered()"),
    ("f1_stream_copy_keeps_stamp", "mem", "    if (copied) stream_copy_gen++;\n", ""),
    # F2: a virtual vertex stream, and a set with one, kept after its pages were mapped elsewhere
    ("f2_virtual_stream_kept_across_remap", "key",
     "stamp == cached_stamp &&\n           (addr < (1ull << 40) || vmap == cached_vmap);", "stamp == cached_stamp;"),
    ("f2_virtual_set_kept_across_remap", "key", "stamp != cached_stamp || vmap != cached_vmap", "stamp != cached_stamp"),
    # F4: the relaxed orderings with mirrors on, writer and reader
    ("f4_writer_ordering_with_mirrors_on", "mem",
     "if (mirror_off_fast_active()) {   // (mirrors on: the orderings below, as before the switch)",
     "if (mirror_off_fast_on()) {"),
    ("f4_reader_ordering_with_mirrors_on", "mem",
     "mirror_off_fast_active() ? std::memory_order_acquire",
     "mirror_off_fast_on() ? std::memory_order_acquire"),
    # A read the draw's caches served: not noted, noted at every hit, and noted again only where the stamp is new (the
    # next recording keeps the stamp)
    ("cached_read_not_noted", "draw",
     "        tl_mirror_off_in_place_noted = true;\n        memory_note_in_place_read_fast();",
     "        tl_mirror_off_in_place_noted = true;"),
    ("cached_read_noted_at_every_hit", "draw",
     "        tl_mirror_off_in_place_noted = true;\n        memory_note_in_place_read_fast();",
     "        memory_note_in_place_read_fast();"),
    ("cached_read_noted_once_a_stamp", "draw",
     "    tl_mirror_off_in_place_noted = !g_mirror_off_fast_active.load(std::memory_order_acquire);\n",
     "    tl_mirror_off_in_place_noted = !g_mirror_off_fast_active.load(std::memory_order_acquire) || ([] { static uint64_t "
     "seen; const uint64_t s = g_bind_stamp_fast.load(std::memory_order_relaxed); return s == seen ? true : (seen = s, false); })();\n",
     "memory_in_place_part() == 201"),
)


def check_source_wiring():
    sw = (ROOT / "gpu" / "vk" / "switches.def").read_text(encoding="utf-8")
    mem = (ROOT / "gpu" / "vk" / "vk_memory.cpp").read_text(encoding="utf-8")
    draw = (ROOT / "gpu" / "vk" / "vk_draw.cpp").read_text(encoding="utf-8")
    fast = (ROOT / "gpu" / "vk" / "ubo_ssbo_fast.h").read_text(encoding="utf-8")
    fast_memo = (ROOT / "gpu" / "vk" / "tex_desc_memo.h").read_text(encoding="utf-8")

    if "SW(RX_VK_MIRROR_OFF_FAST, kill, bool," not in sw:
        raise SystemExit("FAIL: RX_VK_MIRROR_OFF_FAST missing from gpu/vk/switches.def")
    if "g_mirror_off_fast_active" not in fast or "memory_note_in_place_read_fast();" not in fast:
        raise SystemExit("FAIL: ubo_ssbo_fast.h missing g_mirror_off_fast_active or memory_note_in_place_read_fast")

    if 'env_on_or("RX_VK_MIRROR_OFF_FAST", 1)' not in block(mem, "bool mirror_off_fast_on() {"):
        raise SystemExit("FAIL: mirror_off_fast_on() does not default ON via env_on_or")
    if "cap_arena_bytes_for(" not in block(mem, "uint64_t cap_arena_bytes_wanted() {"):
        raise SystemExit("FAIL: cap_arena_bytes_wanted() does not delegate to cap_arena_bytes_for()")
    if "if (mirror_off_fast_active()) return;" not in block(mem, "void cap_prewarm_class("):
        raise SystemExit("FAIL: cap_prewarm_class() does not skip speculative prewarm when !mirror_on()")
    # (mirror_on()'s line, mirrors on or off: test_startup_line runs its body; and one line where the arena's default went)
    if "its default of %llu MB skipped with no VRAM mirrors (RX_VK_MIRROR_OFF_FAST)" not in block(
            mem, "uint64_t cap_arena_bytes_wanted() {"):
        raise SystemExit("FAIL: cap_arena_bytes_wanted() does not log the capture arena's default skipped")
    # (span_memo: mirrors only, stored by gpu_buffer_bind's two mirror paths, as on main)
    if "p->mstate != Pool::MIRROR_ON || p->mirror == VK_NULL_HANDLE" not in block(mem, "void span_memo_store("):
        raise SystemExit("FAIL: span_memo_store() takes a pool with no mirror")
    bind = block(mem, "BufferRef gpu_buffer_bind(")
    if bind.count("span_memo_store(") != 2 or bind.count("!p->sparse) span_memo_store(") != 2:
        raise SystemExit("FAIL: gpu_buffer_bind() stores a pool in span_memo outside its two mirror paths")
    retired = block(mem, "void retired_imports_give_back() {")
    if ("pool_last_use(*old)" not in block(mem, "void retire_pool(std::map<uint64_t, Pool>::iterator it) {")
            or "pool_last_use(p) <= mem_completed" not in retired
            or "std::max(mem_rec_value, pool_last_use(p))" not in retired):
        raise SystemExit("FAIL: a retired pool's import does not wait for pool_last_use()")
    if "g_mirror_off_fast_active.store(" not in block(mem, "bool mirror_on() {"):
        raise SystemExit("FAIL: mirror_on() does not publish g_mirror_off_fast_active")
    if "g_mirror_off_fast_active.store(" not in block(mem, "void memory_recording_part("):
        raise SystemExit("FAIL: memory_recording_part() does not initialize g_mirror_off_fast_active")

    for valve in ("void imports_dead_give_back() {", "void imports_give_back() {"):   # (F3: both valves, the stale last_value)
        cut = block(mem, valve)
        if "pool_last_use(p)" not in cut or "p.last_value + kImportIdle" in cut or "p.last_value, mem_completed" in cut:
            raise SystemExit("FAIL: " + valve + " does not count idleness from pool_last_use()")
    if "bind_stamp_new_recording();" not in block(mem, "void memory_recording_value("):
        raise SystemExit("FAIL: memory_recording_value() does not give the recording its bind stamp")
    if "stream_copy_served.store(true" not in block(mem, "BufferRef gpu_buffer_bind("):
        raise SystemExit("FAIL: gpu_buffer_bind() does not note a read served from a stream copy")
    if "vertex_bind_reuse(" not in block(draw, "for (uint32_t b = 0; b < 16; b++)"):   # (F2: kept_vb asks draw_key.h)
        raise SystemExit("FAIL: kept_vb is not reused through vertex_bind_reuse()")
    if "if (base >= (1ull << 40)) return false;" not in block(fast_memo, "inline bool ssbo_lookup("):
        raise SystemExit("FAIL: the storage buffer memo serves a virtual address")
    for row, said in (("SW(RX_VK_MIRROR_OFF_FAST,", "RX_VK_CAP_ARENA_MB does not bring it back"),
                      ("SW(RX_VK_CAP_ARENA_MB,", "RX_VK_MIRROR_OFF_FAST=0")):   # (F5)
        line = sw[sw.index(row):sw.index("\n", sw.index(row))]
        if said not in line:
            raise SystemExit("FAIL: switches.def's " + row + " row does not say: " + said)

    if "update_bind_stamp_fast();" not in block(mem, "void memory_sync("):
        raise SystemExit("FAIL: memory_sync() does not call update_bind_stamp_fast() after guest_pools_gen++")
    if "(!g_mirror_off_fast_active.load(std::memory_order_relaxed) || ssbo_covered)" not in block(draw, "void build_descriptors("):
        raise SystemExit("FAIL: build_descriptors() does not gate ssbo_store on ssbo_covered")
    if "tl_mirror_off_in_place_noted = !g_mirror_off_fast_active.load(" not in block(draw, "void draw_begin_recording("):
        raise SystemExit("FAIL: draw_begin_recording() does not reset tl_mirror_off_in_place_noted")
    if "note_mirror_off_cached_read();" not in block(draw, "[[gnu::always_inline]] inline BufferRef fast_read_bind("):
        raise SystemExit("FAIL: fast_read_bind() missing note_mirror_off_cached_read()")
    if "note_mirror_off_cached_read();" not in block(draw, "void build_descriptors("):
        raise SystemExit("FAIL: build_descriptors() missing note_mirror_off_cached_read()")
    if "note_mirror_off_cached_read();" not in block(draw, "void draw(VkCommandBuffer cmd, NvnState& s, const DrawArgs& d) {"):
        raise SystemExit("FAIL: draw() missing note_mirror_off_cached_read()")


def mirror_on_once(mem_src):
    """mirror_on()'s body as mirror_on_once(), its once-a-run static dropped, so the fixture runs it in each mode"""
    src, anchor = block(mem_src, "bool mirror_on() {"), "static const int on = [] {"
    if src.count(anchor) != 1:
        raise SystemExit(f"FAIL: mirror_on() no longer has the anchor {anchor!r} test_startup_line runs it by")
    return src.replace("bool mirror_on() {", "bool mirror_on_once() {", 1).replace(anchor, "const int on = [] {")


def extract_mem_actual(mem_src):
    decls = "\n".join(re.findall(r"^constexpr uint64_t [^;\n]+;", mem_src, re.M))
    dims = []
    for name in ("kPageShift", "kChunkPages", "kPages"):
        m = re.search(r"\b" + name + r"\s*=\s*([^,;]+)[,;]", decls)
        assert m, "Missing dimension: " + name
        dims.append(f"constexpr uint64_t {name} = {m[1]};")
    for name in ("kImportIdle", "kBindStampValues"):
        dims.append(re.search(r"^constexpr uint64_t " + name + r" = \d+;", mem_src, re.M)[0])
    mem_consts = "\n".join(dims)
    pool_types = "\n".join([
        block(mem_src, "struct Pool {") + ";",
        block(mem_src, "struct TlPool {") + ";",
        block(mem_src, "struct WriteBack {") + ";",
    ])
    pages = mem_src[mem_src.index("std::mutex wb_pages_mu;"):mem_src.index("void wb_pages_note(")]
    mem_actual = "\n\n".join([
        block(mem_src, "inline bool mirror_off_fast_active() {"),
        block(mem_src, "uint64_t cap_arena_bytes_for("),
        block(mem_src, "const char* mirror_off_fast_state("),
        "std::atomic<uint64_t> mem_rec_part{0};\nSpyAtomic mem_in_place_part;",
        block(mem_src, "uint64_t rec_part() {"),
        block(mem_src, "void note_in_place_read("),
        block(mem_src, "uint64_t memory_in_place_part() {"),
        pages,
        block(mem_src, "void wb_pages_note("),
        block(mem_src, "struct GuestPool {") + ";",
        "std::vector<GuestPool> guest_pools;",
        "std::atomic<bool> stream_copy_served{false};\nstd::atomic<uint64_t> bind_stamp_window{0};\nuint64_t stream_copy_gen = 0;",
        block(mem_src, "inline uint64_t calc_bind_stamp("),
        block(mem_src, "void update_bind_stamp_fast() {"),
        block(mem_src, "void bind_stamp_new_recording() {"),
        block(mem_src, "uint64_t pool_last_use(const Pool& p) {"),
        block(mem_src, "void memory_recording_value("),
        block(mem_src, "uint64_t gpu_bind_stamp("),
        block(mem_src, "uint32_t bind_slot("),
        block(mem_src, "bool bind_memo_hit("),
        block(mem_src, "struct BindMemo {") + ";",
        "thread_local BindMemo bind_memo[256];",
        "thread_local ReadSpan* tl_span_out = nullptr;",
        "thread_local bool tl_last_bind_guest_covered = true;",
        block(mem_src, "uint64_t sparse_block("),
        block(mem_src, "inline void maybe_populate_read_span(Pool& p,"),
        block(mem_src, "struct SpanMemo {") + ";",
        block(mem_src, "struct SpanMemoTable {") + ";",
        "thread_local SpanMemoTable span_memo_tbl;",
        block(mem_src, "void span_memo_flush("),
        block(mem_src, "bool span_memo_hit("),
        block(mem_src, "void span_memo_store("),
        block(mem_src, "void note_direct_write("),
        block(mem_src, "void shadow_forget(Pool& p, uint64_t at, uint64_t len) {"),
        block(mem_src, "bool block_has("),
        block(mem_src, "bool sparse_has("),
        "std::vector<Pool*> sparse_wanted;\nint64_t st_sparse_in_place = 0, st_sparse_mixed = 0, st_sparse_past = 0;",
        block(mem_src, "bool sparse_none("),
        block(mem_src, "bool sparse_gaps_outside_pools("),
        block(mem_src, "void sparse_touch("),
        block(mem_src, "void sparse_want("),
        block(mem_src, "void retire_pool(std::map<uint64_t, Pool>::iterator it) {"),
        block(mem_src, "BufferRef gpu_buffer_bind("),
        block(mem_src, "BufferRef gpu_buffer_bind_with_span("),
        block(mem_src, "void memory_note_in_place_read_fast() {"),
        block(mem_src, "bool memory_last_bind_guest_covered() {"),
        mirror_on_once(mem_src),
    ])
    retired_pass = between(mem_src, "    for (size_t i = gone; i < retired_pools.size(); i++) {",
                           "    // (the budget line's copy, every 64th part")
    return mem_consts, pool_types, mem_actual, block(mem_src, "struct DeadImport {") + ";", retired_pass


def extract_draw_actual(draw_src):
    """vk_draw.cpp's flag, the note of a read its caches served, and draw_begin_recording's line that resets the flag"""
    noted = re.search(r"^thread_local bool tl_mirror_off_in_place_noted = \w+;", draw_src, re.M)
    begin = re.search(r"^ *tl_mirror_off_in_place_noted = .*;$", block(draw_src, "void draw_begin_recording("), re.M)
    assert noted and begin, "tl_mirror_off_in_place_noted: its definition or draw_begin_recording's reset is gone"
    return noted[0], block(draw_src, "[[gnu::always_inline]] inline void note_mirror_off_cached_read() {"), begin[0]


def find_cxx(requested):
    if requested:
        found = shutil.which(requested)
        if found:
            return found
        if Path(requested).is_file():
            return str(Path(requested).resolve())
        raise SystemExit(f"FAIL: C++ compiler not found: {requested}")
    for cand in (os.environ.get("CXX", ""), "clang++", "g++", "c++"):
        if cand and shutil.which(cand):
            return shutil.which(cand)
    raise SystemExit("FAIL: no C++ compiler found")


def compile_and_run(cxx, srcs, tmp, name, extra_flags=()):
    mem_src, key_src = srcs["mem"], srcs["key"]
    d = tmp / name
    (d / "settings").mkdir(parents=True, exist_ok=True)
    (d / "vk_internal.h").write_text(VK_INTERNAL_STUB, encoding="utf-8")
    (d / "settings" / "settings.h").write_text(SETTINGS_STUB, encoding="utf-8")
    shutil.copyfile(ROOT / "gpu" / "vk" / "ubo_ssbo_fast.h", d / "ubo_ssbo_fast.h")
    shutil.copyfile(ROOT / "gpu" / "vk" / "page_marks.h", d / "page_marks.h")
    shutil.copyfile(ROOT / "gpu" / "vk" / "sparse_mirror.h", d / "sparse_mirror.h")
    shutil.copyfile(ROOT / "gpu" / "vk" / "import_dead.h", d / "import_dead.h")
    shutil.copyfile(ROOT / "gpu" / "vk" / "retired_give_back.h", d / "retired_give_back.h")

    mem_consts, pool_types, mem_actual, dead_import, retired_pass = extract_mem_actual(mem_src)
    draw_noted, draw_note, draw_begin = extract_draw_actual(srcs["draw"])
    ssbo_src = (ROOT / "gpu" / "vk" / "tex_desc_memo.h").read_text(encoding="utf-8")
    ssbo_actual = "\n".join([
        block(ssbo_src, "[[gnu::always_inline]] inline uint32_t ssbo_hash("),
        block(ssbo_src, "[[gnu::always_inline]] inline bool ssbo_lookup("),
        block(ssbo_src, "[[gnu::noinline]] inline void ssbo_store("),
    ])
    src = (
        FIXTURE
        .replace("@MEM_CONSTS@", mem_consts)
        .replace("@POOL_TYPES@", pool_types)
        .replace("@DEAD_IMPORT@", dead_import)
        .replace("@KEY_ACTUAL@", block(key_src, "inline bool vertex_bind_reuse(") + "\n"
                 + block(key_src, "inline bool vertex_set_same("))
        .replace("@MEM_ACTUAL@", mem_actual)
        .replace("@SSBO_ACTUAL@", ssbo_actual)
        .replace("@RETIRED_PASS@", retired_pass)
        .replace("@DRAW_NOTED@", draw_noted)
        .replace("@DRAW_NOTE@", draw_note)
        .replace("@DRAW_BEGIN@", draw_begin)
    )
    cpp = d / "test_mirror_off_fast.cpp"
    exe = d / ("test_mirror_off_fast.exe" if sys.platform == "win32" else "test_mirror_off_fast")
    cpp.write_text(src, encoding="utf-8")
    cmd = [
        cxx, "-std=c++20", "-O2", "-Wall", "-Wextra", "-Werror",
        "-Wno-missing-field-initializers", "-Wno-unused-function",
        "-include", ENV_ON_H, *extra_flags, "-I", str(d), str(cpp), "-o", str(exe),
    ]
    r = subprocess.run(cmd, capture_output=True, text=True)
    if r.returncode:
        raise RuntimeError(f"compile failed ({name}):\n{r.stdout}{r.stderr}")
    run_env = os.environ.copy()
    if sys.platform == "win32":
        run_env["PATH"] = str(Path(cxx).resolve().parent) + os.pathsep + run_env.get("PATH", "")
    r = subprocess.run([str(exe)], capture_output=True, text=True, timeout=60, env=run_env)
    return r.returncode, (r.stdout + r.stderr).strip()


def main():
    p = argparse.ArgumentParser(description=__doc__.split("\n")[0])
    p.add_argument("--cxx", default=None)
    args = p.parse_args()
    cxx = find_cxx(args.cxx)

    check_source_wiring()
    real = {"mem": (ROOT / "gpu" / "vk" / "vk_memory.cpp").read_text(encoding="utf-8"),
            "key": (ROOT / "gpu" / "vk" / "draw_key.h").read_text(encoding="utf-8"),
            "draw": (ROOT / "gpu" / "vk" / "vk_draw.cpp").read_text(encoding="utf-8")}

    with tempfile.TemporaryDirectory(prefix="mirror-off-fast-") as td:
        tmp = Path(td)
        rc, out = compile_and_run(cxx, real, tmp, "pass")
        if rc != 0:
            raise SystemExit(f"FAIL: unit test failed:\n{out}")
        print(out)

        for name, where, old, new, *must_say in MUST_FAIL:
            srcs = dict(real)
            if srcs[where].count(old) != 1:
                raise SystemExit(f"FAIL: broken variant '{name}' target not found uniquely in its source ({where})")
            srcs[where] = srcs[where].replace(old, new)
            rc, out = compile_and_run(cxx, srcs, tmp, f"bad_{name}", ["-Wno-unused-parameter", "-Wno-unused-variable"])
            if rc == 0:
                raise SystemExit(f"FAIL: broken variant '{name}' unexpectedly passed!")
            if must_say and must_say[0] not in out:
                raise SystemExit(f"FAIL: broken variant '{name}' did not fail the check it is for ({must_say[0]}):\n{out}")
            print(f"MUST_FAIL {name}: caught ({out.splitlines()[0] if out else 'exit=' + str(rc)})")

    print(f"PASS: source wiring, all RX_VK_MIRROR_OFF_FAST checks, and all {len(MUST_FAIL)} MUST_FAIL controls")


if __name__ == "__main__":
    main()
