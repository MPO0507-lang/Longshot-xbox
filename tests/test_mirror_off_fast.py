"""RX_VK_MIRROR_OFF_FAST: avoid bind-stamp wipes, pool heat atomics, seq_cst in-place loads, and
768 MB capture arena / prewarm pin when VRAM mirrors are off (!mirror_on()).

Cuts real production code from gpu/vk/vk_memory.cpp and includes real gpu/vk/ubo_ssbo_fast.h,
compiles against minimal stubs, and verifies:
  - !mirror_on() && RX_VK_MIRROR_OFF_FAST=1: mirror_upload toggles and intra-window mirror_epoch
    bumps keep calc_bind_stamp / g_bind_stamp_fast steady across submissions so ReadSpanTable,
    bind_memo, and span_memo stay hot; pools_gen bumps immediately invalidate all caches; every
    256 epochs (well below kImportIdle = 600) the stamp refreshes once so active pools update
    p->last_value for imports_give_back();
  - mirror_on() == true: mirror_upload and every mirror_epoch bump still invalidate the stamp
    identically to main;
  - RX_VK_MIRROR_OFF_FAST=0: preserves exact main behavior for stamps, heat, span_memo, and arena;
  - p->heat stays untouched when !mirror_on() && RX_VK_MIRROR_OFF_FAST=1 (gpu_buffer_bind,
    span_memo_hit, and ReadSpanTable::lookup via heat_ptr == nullptr), and increments otherwise;
  - note_in_place_read monotonic maximum for outside=false/true under both switch states,
    including bind_memo/span_memo hits and memory_note_in_place_read_fast();
  - cap_arena_bytes_for default gating when !mirror_on() vs mirror_on() vs explicit RX_VK_CAP_ARENA_MB;
  - source wiring across switches.def, ubo_ssbo_fast.h, vk_memory.cpp, and vk_draw.cpp;
  - 7 broken-variant negative controls (MUST_FAIL) proving regressions are caught.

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
from srccut import block  # noqa: E402
from area_settings import SETTINGS_CXX  # noqa: E402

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
#include <cstring>
#include <map>
#include <mutex>
#include <unordered_map>
#include <utility>
#include <vector>

#include "vk_internal.h"
#include "ubo_ssbo_fast.h"
#include "page_marks.h"
#include "sparse_mirror.h"

namespace mkwvk {

static int g_fail = 0;
#define CHECK(cond) do { if (!(cond)) { std::printf("FAIL(%d): %s\n", __LINE__, #cond); g_fail++; } } while (0)

@MEM_CONSTS@
@POOL_TYPES@

static std::atomic<uint64_t> pools_gen{1};
static uint64_t mirror_epoch = 1, mem_rec_value = 10;
static bool g_mirrors = false;
static bool g_mirror_off_fast = true;
static bool g_desc_span_fast = true;
static bool mirror_upload = true;
static thread_local TlPool tl_pools[1024];
static Pool* last_pool = nullptr;
static std::mutex pools_mu;
static std::vector<Pool*> g_pools;
static std::vector<Pool*> mirror_wanted;
static std::vector<WriteBack> writebacks;
static std::unordered_map<uint64_t, std::pair<int64_t, int>> direct_by_pool;
static std::unordered_map<uint64_t, uint64_t> direct_bytes_by_pool;
[[maybe_unused]] static int64_t st_async_copies = 0;
static uint64_t g_pool_of_calls = 0;

static bool mirror_on() { return g_mirrors; }
static bool mirror_off_fast_on() { return g_mirror_off_fast; }
static bool desc_span_fast_on() { return g_desc_span_fast; }
static void texture_gpu_wrote(uint64_t, uint64_t) {}
static bool wb_leave_out(uint64_t, uint64_t, std::vector<std::pair<uint64_t, uint64_t>>&) { return false; }
static bool wb_skips_log() { return false; }
static void wb_skip_note(uint64_t, uint64_t) {}
static void early_in_place_write(uint64_t, uint64_t, uint64_t) {}
static Pool* pool_of(uint64_t guest, uint64_t size) {
    g_pool_of_calls++;
    if (!size || size > UINT64_MAX - guest) return nullptr;
    for (Pool* p : g_pools) {
        if (p && guest >= p->lo && guest + size <= p->hi) return p;
    }
    return nullptr;
}
static Pool* span_memo_live_pool(uint64_t lo, const Pool* p) {
    for (Pool* q : g_pools) {
        if (q && q == p && q->lo == lo) return q;
    }
    return nullptr;
}
static bool mirror_make(Pool&) { return false; }
static void mirror_sync(Pool& p) { p.synced_epoch = mirror_epoch; }
static void publish_cap_ranges() {}
static void logf(const char*, ...) {}
static bool import_in_background(uint64_t, uint64_t) { return false; }
static BufferRef stream_copy(const uint8_t*, uint64_t) { return {}; }
static const uint8_t* fake_gpu_ptr(uint64_t, uint64_t* avail) { *avail = 0; return nullptr; }
static uint64_t fake_gpu_guest(uint64_t gpu) { return gpu; }
struct Host {
    const uint8_t* (*gpu_ptr)(uint64_t, uint64_t*) = fake_gpu_ptr;
    uint64_t (*gpu_guest)(uint64_t) = fake_gpu_guest;
} g_host_inst;
static Host* host = &g_host_inst;

@MEM_ACTUAL@

static void reset_caches() {
    for (auto& m : bind_memo) m = BindMemo{};
    span_memo_tbl = SpanMemoTable{};
    for (auto& t : tl_pools) t = TlPool{};
    mem_rec_part.store(0);
    mem_in_place_part.store(0);
}

static void test_mirror_off_stamp_and_caches() {
    reset_caches();
    g_mirrors = false;
    g_mirror_off_fast = true;
    g_desc_span_fast = true;
    pools_gen.store(1);
    mirror_epoch = 1;
    mirror_upload = true;
    mem_rec_value = 10;
    update_bind_stamp_fast();

    Pool p0{};
    p0.lo = 0x10000000ull;
    p0.hi = 0x10400000ull;
    p0.buffer = 0xB001;
    p0.mirror = VK_NULL_HANDLE;
    p0.mstate = Pool::MIRROR_NONE;
    p0.heat = 0;
    g_pools = {&p0};

    const uint64_t stamp0 = gpu_bind_stamp();
    CHECK(g_bind_stamp_fast.load(std::memory_order_relaxed) == stamp0);

    // Populate ReadSpanTable via gpu_buffer_bind_with_span
    ReadSpanTable rst{};
    ReadSpan span{};
    BufferRef r0 = gpu_buffer_bind_with_span(p0.lo + 0x100, 256, &span);
    CHECK(r0.buffer == p0.buffer && r0.offset == 0x100 && r0.size == 256);
    CHECK(span.buf == p0.buffer && span.lo == p0.lo && span.hi == p0.hi);
    CHECK(span.heat_ptr == nullptr);
    CHECK(p0.heat == 0);
    rst.insert(p0.lo + 0x100, span);

    // Populate span_memo via normal gpu_buffer_bind
    const uint64_t calls_before = g_pool_of_calls;
    BufferRef r1 = gpu_buffer_bind(p0.lo + 0x1000, 128, false);
    CHECK(r1.buffer == p0.buffer && r1.offset == 0x1000);
    // Distinct offset within same pool hits span_memo without calling pool_of or adding heat
    BufferRef r2 = gpu_buffer_bind(p0.lo + 0x2000, 512, false);
    CHECK(r2.buffer == p0.buffer && r2.offset == 0x2000);
    CHECK(g_pool_of_calls == calls_before);
    CHECK(p0.heat == 0);

    // Toggle mirror_upload and advance mirror_epoch within the 256-epoch window [1..255]:
    // stamp must NOT change, and both ReadSpanTable and span_memo must keep hitting!
    for (uint64_t ep = 2; ep < 256; ep++) {
        mirror_upload = false;
        update_bind_stamp_fast();
        CHECK(gpu_bind_stamp() == stamp0);
        CHECK(g_bind_stamp_fast.load(std::memory_order_relaxed) == stamp0);

        mirror_epoch = ep;
        mirror_upload = true;
        update_bind_stamp_fast();
        CHECK(gpu_bind_stamp() == stamp0);
        CHECK(g_bind_stamp_fast.load(std::memory_order_relaxed) == stamp0);

        BufferRef out{};
        CHECK(rst.lookup(p0.lo + 0x100 + (ep & 0xFF) * 16, 64, g_bind_stamp_fast.load(std::memory_order_relaxed), out, true, true));
        CHECK(out.buffer == p0.buffer);
        BufferRef sm_out = gpu_buffer_bind(p0.lo + 0x3000 + ep * 16, 64, false);
        CHECK(sm_out.buffer == p0.buffer && sm_out.offset == 0x3000 + ep * 16);
    }
    CHECK(g_pool_of_calls == calls_before);
    CHECK(p0.heat == 0);

    // Crossing the 256-epoch boundary refreshes the stamp once so active pools refresh p->last_value (< kImportIdle = 600)
    mirror_epoch = 256;
    mem_rec_value = 266;
    update_bind_stamp_fast();
    const uint64_t stamp256 = gpu_bind_stamp();
    CHECK(stamp256 != stamp0);
    CHECK(g_bind_stamp_fast.load(std::memory_order_relaxed) == stamp256);
    BufferRef stale{};
    CHECK(!rst.lookup(p0.lo + 0x100, 64, stamp256, stale, true, true));
    // Re-binding updates p0.last_value to mem_rec_value (266), staying well within kImportIdle (600)
    p0.last_value = 10;
    BufferRef refreshed = gpu_buffer_bind(p0.lo + 0x100, 64, false);
    CHECK(refreshed.buffer == p0.buffer && p0.last_value == 266);
    CHECK(p0.heat == 0);
    // And stays steady again across [256..511]
    mirror_epoch = 300;
    mirror_upload = false;
    update_bind_stamp_fast();
    CHECK(gpu_bind_stamp() == stamp256);

    // pools_gen++ (pool retire/evict) MUST immediately invalidate stamp!
    pools_gen.fetch_add(1, std::memory_order_relaxed);
    update_bind_stamp_fast();
    const uint64_t stamp_evict = gpu_bind_stamp();
    CHECK(stamp_evict != stamp256);
    CHECK(g_bind_stamp_fast.load(std::memory_order_relaxed) == stamp_evict);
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

    // Verify bind_memo hit, span_memo hit, and memory_note_in_place_read_fast() all note in-place reads
    reset_caches();
    g_mirrors = false;
    g_mirror_off_fast = true;
    pools_gen.store(1);
    mirror_epoch = 1;
    mirror_upload = true;
    update_bind_stamp_fast();
    Pool p{};
    p.lo = 0x40000000ull;
    p.hi = 0x40100000ull;
    p.buffer = 0xF001;
    g_pools = {&p};

    mem_rec_part.store(100);
    CHECK(gpu_buffer_bind(p.lo + 0x100, 64, false).buffer == p.buffer);
    CHECK(memory_in_place_part() == 100);

    // Next recording part, same address -> hits bind_memo, must still raise mem_in_place_part to 101!
    mem_rec_part.store(101);
    CHECK(gpu_buffer_bind(p.lo + 0x100, 64, false).buffer == p.buffer);
    CHECK(memory_in_place_part() == 101);

    // Next recording part, different offset -> hits span_memo, must raise mem_in_place_part to 102!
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

} // namespace mkwvk

int main() {
    mkwvk::test_mirror_off_stamp_and_caches();
    mkwvk::test_mirror_on_and_switch_off_preserved();
    mkwvk::test_note_in_place_read_monotonic();
    mkwvk::test_cap_arena_gating();
    if (mkwvk::g_fail) {
        std::printf("FAILED: %d checks\n", mkwvk::g_fail);
        return 1;
    }
    std::printf("PASS: RX_VK_MIRROR_OFF_FAST stamp stability, last_value refresh, span_memo, heat skip, note_in_place_read, and cap_arena gating\n");
    return 0;
}
"""

MUST_FAIL = (
    ("drop_pools_gen_in_mirror_off",
     "return pools_gen.load(std::memory_order_relaxed) ^ ((mirror_epoch >> 8) * 0x9E3779B97F4A7C15ull);",
     "return ((mirror_epoch >> 8) * 0x9E3779B97F4A7C15ull);"),
    ("drop_epoch_refresh_in_mirror_off",
     "return pools_gen.load(std::memory_order_relaxed) ^ ((mirror_epoch >> 8) * 0x9E3779B97F4A7C15ull);",
     "return pools_gen.load(std::memory_order_relaxed);"),
    ("drop_mirror_on_epoch",
     "return pools_gen.load(std::memory_order_relaxed) ^ (mirror_epoch * 0x9E3779B97F4A7C15ull) ^",
     "return pools_gen.load(std::memory_order_relaxed) ^"),
    ("drop_mirror_on_upload",
     "(mirror_upload ? 0xD6E8FEB86659FD93ull : 0ull);",
     "0ull;"),
    ("always_add_heat_mirror_off",
     "(!mirror_on() && mirror_off_fast_on()) ? nullptr : &p.heat,",
     "&p.heat,"),
    ("skip_cap_arena_gate",
     "if (!(env && *env) && !mirrors && mirror_off_fast) mb = 0;",
     "if (false) mb = 0;"),
    ("break_note_in_place_monotonic",
     "if (seen >= part) return;\n        while (seen < part && !mem_in_place_part.compare_exchange_weak(\n                                  seen, part, std::memory_order_release, std::memory_order_relaxed)) {}",
     "mem_in_place_part.store(part, std::memory_order_release); (void)seen;"),
)


def check_source_wiring():
    sw = (ROOT / "gpu" / "vk" / "switches.def").read_text(encoding="utf-8")
    mem = (ROOT / "gpu" / "vk" / "vk_memory.cpp").read_text(encoding="utf-8")
    draw = (ROOT / "gpu" / "vk" / "vk_draw.cpp").read_text(encoding="utf-8")
    fast = (ROOT / "gpu" / "vk" / "ubo_ssbo_fast.h").read_text(encoding="utf-8")

    if "SW(RX_VK_MIRROR_OFF_FAST, kill, bool," not in sw:
        raise SystemExit("FAIL: RX_VK_MIRROR_OFF_FAST missing from gpu/vk/switches.def")
    if "g_mirror_off_fast_active" not in fast or "memory_note_in_place_read_fast();" not in fast:
        raise SystemExit("FAIL: ubo_ssbo_fast.h missing g_mirror_off_fast_active or memory_note_in_place_read_fast")

    if 'env_on_or("RX_VK_MIRROR_OFF_FAST", 1)' not in block(mem, "bool mirror_off_fast_on() {"):
        raise SystemExit("FAIL: mirror_off_fast_on() does not default ON via env_on_or")
    if "cap_arena_bytes_for(" not in block(mem, "uint64_t cap_arena_bytes_wanted() {"):
        raise SystemExit("FAIL: cap_arena_bytes_wanted() does not delegate to cap_arena_bytes_for()")
    if "if (!mirror_on() && mirror_off_fast_on()) return;" not in block(mem, "void cap_prewarm_class("):
        raise SystemExit("FAIL: cap_prewarm_class() does not skip speculative prewarm when !mirror_on()")
    if "g_mirror_off_fast_active.store(" not in block(mem, "bool mirror_on() {"):
        raise SystemExit("FAIL: mirror_on() does not publish g_mirror_off_fast_active")
    if "g_mirror_off_fast_active.store(" not in block(mem, "void memory_recording_part("):
        raise SystemExit("FAIL: memory_recording_part() does not initialize g_mirror_off_fast_active")

    if "tl_mirror_off_in_place_noted = !g_mirror_off_fast_active.load(" not in block(draw, "void draw_begin_recording("):
        raise SystemExit("FAIL: draw_begin_recording() does not reset tl_mirror_off_in_place_noted")
    if "note_mirror_off_cached_read();" not in block(draw, "[[gnu::always_inline]] inline BufferRef fast_read_bind("):
        raise SystemExit("FAIL: fast_read_bind() missing note_mirror_off_cached_read()")
    if "note_mirror_off_cached_read();" not in block(draw, "void build_descriptors("):
        raise SystemExit("FAIL: build_descriptors() missing note_mirror_off_cached_read()")
    if "note_mirror_off_cached_read();" not in block(draw, "void draw(VkCommandBuffer cmd, NvnState& s, const DrawArgs& d) {"):
        raise SystemExit("FAIL: draw() missing note_mirror_off_cached_read()")


def extract_mem_actual(mem_src):
    decls = "\n".join(re.findall(r"^constexpr uint64_t [^;\n]+;", mem_src, re.M))
    dims = []
    for name in ("kPageShift", "kChunkPages", "kPages"):
        m = re.search(r"\b" + name + r"\s*=\s*([^,;]+)[,;]", decls)
        assert m, "Missing dimension: " + name
        dims.append(f"constexpr uint64_t {name} = {m[1]};")
    mem_consts = "\n".join(dims)
    pool_types = "\n".join([
        block(mem_src, "struct Pool {") + ";",
        block(mem_src, "struct TlPool {") + ";",
        block(mem_src, "struct WriteBack {") + ";",
    ])
    pages = mem_src[mem_src.index("std::mutex wb_pages_mu;"):mem_src.index("void wb_pages_note(")]
    mem_actual = "\n\n".join([
        block(mem_src, "uint64_t cap_arena_bytes_for("),
        "std::atomic<uint64_t> mem_rec_part{0}, mem_in_place_part{0};",
        block(mem_src, "uint64_t rec_part() {"),
        block(mem_src, "void note_in_place_read("),
        block(mem_src, "uint64_t memory_in_place_part() {"),
        pages,
        block(mem_src, "void wb_pages_note("),
        block(mem_src, "inline uint64_t calc_bind_stamp("),
        block(mem_src, "inline void update_bind_stamp_fast("),
        block(mem_src, "uint64_t gpu_bind_stamp("),
        block(mem_src, "uint32_t bind_slot("),
        block(mem_src, "bool bind_memo_hit("),
        block(mem_src, "struct BindMemo {") + ";",
        "thread_local BindMemo bind_memo[256];",
        "thread_local ReadSpan* tl_span_out = nullptr;",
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
        block(mem_src, "struct GuestPool {") + ";",
        "std::vector<GuestPool> guest_pools;",
        block(mem_src, "bool sparse_none("),
        block(mem_src, "bool sparse_gaps_outside_pools("),
        block(mem_src, "void sparse_touch("),
        block(mem_src, "void sparse_want("),
        block(mem_src, "BufferRef gpu_buffer_bind("),
        block(mem_src, "BufferRef gpu_buffer_bind_with_span("),
        block(mem_src, "void memory_note_in_place_read_fast() {"),
    ])
    return mem_consts, pool_types, mem_actual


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


def compile_and_run(cxx, mem_src, tmp, name, extra_flags=()):
    d = tmp / name
    (d / "settings").mkdir(parents=True, exist_ok=True)
    (d / "vk_internal.h").write_text(VK_INTERNAL_STUB, encoding="utf-8")
    (d / "settings" / "settings.h").write_text(SETTINGS_STUB, encoding="utf-8")
    shutil.copyfile(ROOT / "gpu" / "vk" / "ubo_ssbo_fast.h", d / "ubo_ssbo_fast.h")
    shutil.copyfile(ROOT / "gpu" / "vk" / "page_marks.h", d / "page_marks.h")
    shutil.copyfile(ROOT / "gpu" / "vk" / "sparse_mirror.h", d / "sparse_mirror.h")

    mem_consts, pool_types, mem_actual = extract_mem_actual(mem_src)
    src = (
        FIXTURE
        .replace("@MEM_CONSTS@", mem_consts)
        .replace("@POOL_TYPES@", pool_types)
        .replace("@MEM_ACTUAL@", mem_actual)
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
    mem_src = (ROOT / "gpu" / "vk" / "vk_memory.cpp").read_text(encoding="utf-8")

    with tempfile.TemporaryDirectory(prefix="mirror-off-fast-") as td:
        tmp = Path(td)
        rc, out = compile_and_run(cxx, mem_src, tmp, "pass")
        if rc != 0:
            raise SystemExit(f"FAIL: unit test failed:\n{out}")
        print(out)

        for name, old, new in MUST_FAIL:
            if mem_src.count(old) != 1:
                raise SystemExit(f"FAIL: broken variant '{name}' target not found uniquely in vk_memory.cpp")
            rc, out = compile_and_run(cxx, mem_src.replace(old, new), tmp, f"bad_{name}",
                                      ["-Wno-unused-parameter", "-Wno-unused-variable"])
            if rc == 0:
                raise SystemExit(f"FAIL: broken variant '{name}' unexpectedly passed!")
            print(f"MUST_FAIL {name}: caught ({out.splitlines()[0] if out else 'exit=' + str(rc)})")

    print(f"PASS: source wiring, all RX_VK_MIRROR_OFF_FAST checks, and all {len(MUST_FAIL)} MUST_FAIL controls")


if __name__ == "__main__":
    main()
