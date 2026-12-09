"""A draw with 8-bit indices on a card without 8-bit index buffers (RADV on GFX6 and GFX7, GCN 1 and 2: Hawaii's R9 290
and 390, for one) is drawn from its indices widened to 16 bits, not left out. Left out, the title and the game were black
with sound on an R9 290 and an R9 390 (issue 3406: every frame at the title "14 draws (14 skipped)", the skip at draw()'s
8-bit index check).

The end of draw() (gpu/vk/vk_draw.cpp), from its index type to the draw command, is cut from the source and run with
stand-ins for the device, the game's pools, the recording's stream, guest memory and the draw commands, with the widening's
helpers cut too where the source has them:
- a direct 8-bit draw on a card without them is drawn, bound 16-bit from the stream, each index the game's; with
  primitive restart on, 0xFF is a restart (0xFFFF) for a strip and stays vertex 255 for a list, as the dynamic state's
  restart is off for lists; with restart off it stays vertex 255. Bound at the buffer's start with its place as the first
  index, or at its place with RX_VK_INDEX_REBASE=0: both are run, the switch set for each (BeanBot's L6 on #3614);
- a card with 8-bit index buffers binds the game's own buffer as 8-bit, as before (nothing changes there);
- a direct draw of 16M indices is widened; one past it is left out before anything is read or allocated;
- an indirect draw is widened as far as the records it runs reach (first index + count, records of no instances aside;
  its count buffer, when one is bound and the CPU can read it, limits them), and the GPU runs copies of those very records
  from the stream: records the game or the GPU changes after the widening read them reach no further than what was
  widened (BeanBot's L3). 4097 records, only the last one drawing, included; records past 16 MB are left out unread.
  A draw left out puts nothing in the stream: no record drawing, indices outside the pools or written by the GPU;
- indices or records outside the game's pools are not read: the draw is left out, as binding them would leave it
  (BeanBot's L5: guest memory past a pool's end is unrelated bytes, or pages never touched). Pools that meet are read
  across;
- indices or records the GPU writes before the draw, in work guest memory does not have yet (memory_u8_written), are not
  widened from guest memory: the CPU would read stale ones. Such a draw is left out, as before, and said in the log. A count
  the GPU writes, or one the CPU cannot read, is not read: every record up to the draw's most is widened for, and the
  game's count is bound. The GPU's own
  addresses are asked a page at a time, as the guest pages they map to;
- quads and draws without indices are drawn as before.

Then the notes of those GPU writes (gpu/vk/vk_memory.cpp's memory_u8_writes_note and memory_u8_written) are cut and run:
noted on one recording thread, they are seen on another (BeanBot's L1: with Threaded rendering off each submitting thread
records its own submissions, so a copy recorded on one writes what a draw recorded on another reads), ranges that meet are
one, and each goes once the GPU has done its recording; a card with 8-bit index buffers notes nothing. And the replay's own
writes on the GPU timeline (gpu/vk/vk_replay.cpp's gpu_write: an event's signal) are noted, each piece the GPU writes as
the guest pages it is in, and none the CPU writes or a card with 8-bit index buffers makes (BeanBot's L4).
No game or GPU required.

python -I -B tests/test_u8_indices.py [--cxx "<compiler command>"]   (default: CXX, else g++, else clang++)
"""
import argparse
import os
import subprocess
import sys
import tempfile
from pathlib import Path

RUN_ALL_ARGS = ["--cxx", "{cxx_command}"]

ROOT = Path(__file__).resolve().parents[1]
sys.path.insert(0, str(Path(__file__).resolve().parent))   # (python -I leaves the check's own folder off the path)
from compiler_command import compiler_command, parse_compiler  # noqa: E402
from srccut import between, block  # noqa: E402

# (the widening's helpers, cut where the source has them, in its order: main has none of them, and some went or came with
# the review of #3614. A struct's cut gets its ";" back; a constant is cut as its line)
HELPERS = ["bool restart_in_use(", "bool u8_gpu_written(", "void u8_gpu_written_left_out(", "bool u8_in_pools(",
           "struct U8Widened {", "constexpr uint64_t kU8MaxIndices", "constexpr uint64_t kU8MaxRecordBytes",
           "TLS_OBJECT(u8_scratch, std::vector<uint8_t>)", "uint8_t* u8_scratch_for(",
           "uint64_t u8_records(", "uint64_t u8_indices_read(", "BufferRef u8_indices_widened(", "U8Widened u8_indices_widened("]

DRAW = r'''#include <algorithm>
#include <atomic>
#include <cstddef>
#include <cstdint>
#include <cstdio>
#include <cstdlib>
#include <cstring>
#include <vector>
static int fails;
#define CHECK(x) do { if (!(x)) { std::printf("FAIL line %d: %s\n", __LINE__, #x); fails++; } } while (0)

// (Vulkan's names, as far as the cut reads them)
typedef struct VkCommandBuffer_T* VkCommandBuffer;
typedef struct VkBuffer_T* VkBuffer;
typedef uint64_t VkDeviceSize;
enum VkIndexType { VK_INDEX_TYPE_UINT16 = 0, VK_INDEX_TYPE_UINT32 = 1, VK_INDEX_TYPE_UINT8_EXT = 1000265000 };
enum VkPrimitiveTopology { VK_PRIMITIVE_TOPOLOGY_POINT_LIST = 0, VK_PRIMITIVE_TOPOLOGY_LINE_LIST = 1,
                           VK_PRIMITIVE_TOPOLOGY_LINE_STRIP = 2, VK_PRIMITIVE_TOPOLOGY_TRIANGLE_LIST = 3,
                           VK_PRIMITIVE_TOPOLOGY_TRIANGLE_STRIP = 4, VK_PRIMITIVE_TOPOLOGY_TRIANGLE_FAN = 5,
                           VK_PRIMITIVE_TOPOLOGY_PATCH_LIST = 10 };
enum { NVN_DRAW_PRIMITIVE_TRIANGLES = 4, NVN_DRAW_PRIMITIVE_TRIANGLE_STRIP = 5, NVN_DRAW_PRIMITIVE_QUADS = 7 };

struct BufferRef {
    VkBuffer buffer = nullptr;
    uint64_t offset = 0, size = 0;
    explicit operator bool() const { return buffer != nullptr; }
};
struct DrawArgs {
    int prim = 0;
    bool indexed = false;
    int itype = 0;
    int count = 0, first = 0, base_vertex = 0, base_instance = 0, instances = 1;
    uint64_t ibuf = 0;
    uint64_t indirect = 0, count_addr = 0;
    int max = 0, stride = 0;
};
struct NvnState { bool restart = false; };
struct Program {};
struct Targets {};

namespace stub {
static struct { bool index_uint8 = false; } dev;

// (guest memory, as submitted: the game's indices, records and counts. Addresses from 2^40 are the GPU's own, mapped a
// page at a time: page k of them is guest page kMapped[k], pages apart, as the game's GPU mappings can be)
static std::vector<uint8_t> guest(18u << 20);
static constexpr uint64_t kGpuVa = 1ull << 40;
static constexpr uint64_t kMapped[4] = {0x200000, 0x204000, 0x202000, 0x206000};
static struct {
    uint64_t gpu_guest(uint64_t a) const {
        if (a < kGpuVa) return a;
        const uint64_t page = (a - kGpuVa) >> 12;
        return page < 4 ? kMapped[page] + (a & 4095) : 0;
    }
} host_, *host = &host_;
static int reads;
static bool memory_read_as_submitted(uint64_t gpu, void* dst, uint64_t n) {
    reads++;
    for (uint64_t at = 0; at < n;) {
        const uint64_t bytes = gpu < kGpuVa ? n : std::min<uint64_t>(n - at, 4096 - ((gpu + at) & 4095));
        const uint64_t g = host->gpu_guest(gpu + at);
        if ((gpu >= kGpuVa && !g) || g > guest.size() || bytes > guest.size() - g) return false;
        std::memcpy(static_cast<uint8_t*>(dst) + at, guest.data() + g, bytes);
        at += bytes;
    }
    return true;
}
// (the game's pools, in the GPU's addresses: [lo, hi) each, as gpu_pool_piece answers, a piece at a time)
struct Pool { uint64_t lo, hi; };
static std::vector<Pool> pools;
static void default_pools() { pools = {{0x100, 18u << 20}, {kGpuVa, kGpuVa + 0x4000}}; }
static uint64_t gpu_pool_piece(uint64_t gpu, uint64_t n, bool& in_pool) {
    for (const Pool& p : pools)
        if (gpu >= p.lo && gpu < p.hi) {
            in_pool = true;
            return std::min(n, p.hi - gpu);
        }
    in_pool = false;
    return n;
}
// (GPU writes that guest memory may not have yet, in guest addresses: 1 one in the submission being recorded, 2 one in an
// earlier submission the GPU has not done. Asked as vk_memory.cpp's memory_u8_written, or as the guard's memory_gpu_written
// the widening asked before the review of #3614)
struct GpuWrite { uint64_t lo, hi; int when; };
static std::vector<GpuWrite> gpu_writes;
static bool memory_gpu_writes_any() { return !gpu_writes.empty(); }
static int memory_gpu_written(uint64_t guest, uint64_t size) {
    for (const GpuWrite& w : gpu_writes)
        if (guest < w.hi && w.lo < guest + size) return w.when;
    return 0;
}
static bool memory_u8_writes_any() { return !gpu_writes.empty(); }
static bool memory_u8_written(uint64_t guest, uint64_t size) { return memory_gpu_written(guest, size) != 0; }

// (the recording's stream)
static VkBuffer const kStream = reinterpret_cast<VkBuffer>(0x5e);
static std::vector<uint8_t> stream_bytes(40u << 20);
struct Rec { VkBuffer stream; uint8_t* mapped; uint64_t used, size; };
static Rec rec{kStream, nullptr, 0, 0};
static Rec* cur = &rec;
static int stream_allocs;
static uint64_t stream_alloc(uint64_t n, uint64_t align) {
    stream_allocs++;
    const uint64_t at = (cur->used + align - 1) & ~(align - 1);
    if (at + n > cur->size) return UINT64_MAX;
    cur->used = at + n;
    return at;
}

// (the game's memory as bound: one VkBuffer at the address; bind_from_stream: served from a copy in the stream instead,
// as RX_VK_ASYNC_IMPORT=1 serves a read of a range no import covers yet. A range the GPU writes was imported when it was
// bound for that write, so it is bound in the game's memory, where the GPU's write lands, never copied: vk_memory.cpp's
// gpu_buffer_bind copies only for import_in_background)
static VkBuffer const kGame = reinterpret_cast<VkBuffer>(0x6a);
static bool bind_from_stream;
static BufferRef gpu_buffer_bind(uint64_t gpu, uint64_t size, bool) {
    if (!gpu) return {};
    BufferRef r;
    if (bind_from_stream && !memory_gpu_written(gpu, size)) {
        const uint64_t at = stream_alloc(size, 16);
        if (at == UINT64_MAX) return {};
        std::memcpy(cur->mapped + at, guest.data() + gpu, size);
        r.buffer = kStream, r.offset = at, r.size = size;
        return r;
    }
    r.buffer = kGame, r.offset = gpu, r.size = size;
    return r;
}
static int logged;
static void logf(const char*, ...) { logged++; }

// (what the cut recorded)
static struct { VkBuffer buffer; uint64_t offset; VkIndexType type; int binds; } ib;
static struct { int kind; uint32_t count, first; VkBuffer args; uint64_t args_offset; bool counted; VkBuffer cnt; uint64_t cnt_offset; uint32_t max; int stride; } dc;
enum { kNone, kIndexed, kIndexedIndirect, kIndirect, kPlain };
static void bind_index(VkCommandBuffer, VkBuffer b, VkDeviceSize o, VkIndexType t) { ib.buffer = b, ib.offset = o, ib.type = t, ib.binds++; }
static void vkCmdDrawIndexed(VkCommandBuffer, uint32_t count, uint32_t, uint32_t first, int32_t, uint32_t) {
    dc.kind = kIndexed, dc.count = count, dc.first = first;
}
static void vkCmdDrawIndexedIndirect(VkCommandBuffer, VkBuffer a, VkDeviceSize o, uint32_t max, uint32_t stride) {
    dc.kind = kIndexedIndirect, dc.args = a, dc.args_offset = o, dc.counted = false, dc.max = max, dc.stride = (int)stride;
}
static void vkCmdDrawIndexedIndirectCount(VkCommandBuffer, VkBuffer a, VkDeviceSize o, VkBuffer c, VkDeviceSize co, uint32_t max, uint32_t stride) {
    dc.kind = kIndexedIndirect, dc.args = a, dc.args_offset = o, dc.counted = true, dc.cnt = c, dc.cnt_offset = co, dc.max = max;
    dc.stride = (int)stride;
}
static void vkCmdDrawIndirect(VkCommandBuffer, VkBuffer, VkDeviceSize, uint32_t, uint32_t) { dc.kind = kIndirect; }
static void vkCmdDrawIndirectCount(VkCommandBuffer, VkBuffer, VkDeviceSize, VkBuffer, VkDeviceSize, uint32_t, uint32_t) { dc.kind = kIndirect; }
static void vkCmdDraw(VkCommandBuffer, uint32_t count, uint32_t, uint32_t first, uint32_t) { dc.kind = kPlain, dc.count = count, dc.first = first; }
struct Occ { void issue() {} void end() {} void drop(int) {} };
enum { kOccVertexInput = 1 };
enum { FT_VERTEX, FT_DRAWCALL, FC_IBIND };
#define FINE_SCOPE(x) (void)0
#define FINE_N(x, n) (void)0
namespace rt {
static bool on() { return false; }
static bool scene_xfb_wanted(const Program&) { return false; }
static void scene_xfb_drop() {}
}
static void rt_xfb_capture(VkCommandBuffer, const Program&, const NvnState&, const Targets&, VkPrimitiveTopology, const DrawArgs&, uint32_t) {}
static int st_draws, skipped_at;
static struct { int draws; } ps;
#define SKIP_HERE() do { skipped_at = __LINE__; return; } while (0)
// (vk_draw.cpp's per-thread object: name(), the calling thread's)
#define TLS_OBJECT(name, ...) inline __VA_ARGS__& name() { thread_local __VA_ARGS__ object; return object; }

/* HELPERS */

static void draw_tail(VkCommandBuffer cmd, NvnState& s, const DrawArgs& d, VkPrimitiveTopology topo) {
    const Program p;
    const Targets at;
    struct { void* cmd = nullptr; } stats_query;
    Occ occ;
    const bool vertex_complete = true;
/* TAIL */
    st_draws++, ps.draws++;
}
}  // namespace stub
using namespace stub;

static NvnState state;
static uint64_t stream_room;   // (the stream's size, when not 0: room for some of a draw's allocations only)
static void reset() {
    ib = {}, dc = {};
    skipped_at = 0, reads = 0, stream_allocs = 0;
    // (the stream partly used already: a draw widened into it sits at an offset, which its first index must count in 16-bit units)
    rec.mapped = stream_bytes.data(), rec.size = stream_room ? stream_room : stream_bytes.size(), rec.used = 0x1230;
}
static bool run(const DrawArgs& d, VkPrimitiveTopology topo, bool restart) {
    reset();
    state.restart = restart;
    draw_tail(nullptr, state, d, topo);
    return !skipped_at && dc.kind != kNone;
}
// (index i of the draw as the GPU reads it: from the bound buffer at its offset, from the draw's first index on)
static uint32_t index_at(uint32_t i) {
    const unsigned unit = ib.type == VK_INDEX_TYPE_UINT8_EXT ? 1 : ib.type == VK_INDEX_TYPE_UINT16 ? 2 : 4;
    const uint8_t* base = ib.buffer == kStream ? stream_bytes.data() : guest.data();
    const uint64_t at = ib.offset + (uint64_t)(dc.kind == kIndexed ? dc.first + i : i) * unit;
    uint32_t v = 0;
    std::memcpy(&v, base + at, unit);
    return v;
}
// (an indirect draw's indices widened into the stream: the last allocation, so up to the stream's end)
static uint64_t widened() { return (rec.used - ib.offset) / 2; }
// (how far the records the GPU runs reach, read where the draw command points it, by then: first index + count of each
// that draws, every record up to the command's most)
static uint64_t args_reach() {
    const uint8_t* base = dc.args == kStream ? stream_bytes.data() : guest.data();
    uint64_t end = 0;
    for (uint32_t r = 0; r < dc.max; r++) {
        uint32_t c[5];
        std::memcpy(c, base + dc.args_offset + (uint64_t)r * (uint64_t)dc.stride, sizeof c);
        if (c[0] && c[1]) end = std::max(end, (uint64_t)c[2] + c[0]);
    }
    return end;
}
static void record(uint64_t at, uint32_t count, uint32_t instances, uint32_t first) {
    const uint32_t w[5] = {count, instances, first, 0, 0};
    std::memcpy(guest.data() + at, w, sizeof w);
}

int main(int argc, char** argv) {
    // ("rebase": RX_VK_INDEX_REBASE unset, the index buffer bound at its buffer's start; "bind": =0, at the draw's own place)
    const bool rebase = argc > 1 && !std::strcmp(argv[1], "rebase");
    default_pools();
    for (int i = 0; i < 256; i++) guest[0x100 + i] = (uint8_t)i;
    DrawArgs d;
    d.indexed = true, d.itype = 0, d.ibuf = 0x100, d.count = 256, d.prim = NVN_DRAW_PRIMITIVE_TRIANGLE_STRIP;

    // (a card without 8-bit index buffers: on main the draw was left out at draw()'s check, and the picture was black)
    dev.index_uint8 = false;
    if (!run(d, VK_PRIMITIVE_TOPOLOGY_TRIANGLE_STRIP, true)) {
        std::printf("FAIL: a direct draw with 8-bit indices is left out on a card without 8-bit index buffers (line %d)\n", skipped_at);
        return 1;
    }
    CHECK(dc.kind == kIndexed && dc.count == 256);
    CHECK(ib.buffer == kStream && ib.type == VK_INDEX_TYPE_UINT16);   // (16-bit, from the stream)
    if (rebase) CHECK(ib.offset == 0 && dc.first == 0x1230 / 2);     // (its place in the stream, in 16-bit indices)
    else CHECK(ib.offset == 0x1230 && dc.first == 0);
    for (uint32_t i = 0; i < 255; i++) CHECK(index_at(i) == i);
    CHECK(index_at(255) == 0xFFFF);   // (a strip with restart on: 0xFF restarts, so 0xFFFF)
    CHECK(run(d, VK_PRIMITIVE_TOPOLOGY_TRIANGLE_STRIP, false) && index_at(255) == 255);   // (restart off: vertex 255)
    d.prim = NVN_DRAW_PRIMITIVE_TRIANGLES;   // (a list restarts nothing: the dynamic state's restart is off for lists)
    CHECK(run(d, VK_PRIMITIVE_TOPOLOGY_TRIANGLE_LIST, true) && index_at(255) == 255 && index_at(7) == 7);

    // (a card with them: the game's buffer as 8-bit, nothing widened, as before)
    dev.index_uint8 = true;
    CHECK(run(d, VK_PRIMITIVE_TOPOLOGY_TRIANGLE_LIST, true));
    CHECK(ib.buffer == kGame && ib.type == VK_INDEX_TYPE_UINT8_EXT && stream_allocs == 0);
    if (rebase) CHECK(ib.offset == 0 && dc.first == 0x100);
    else CHECK(ib.offset == 0x100 && dc.first == 0);
    for (uint32_t i = 0; i < 256; i++) CHECK(index_at(i) == i);
    dev.index_uint8 = false;

    // (16M indices at most: the game's count once sized host vectors of up to 16 GB, as the quads' limit says)
    d.ibuf = 0x10000, d.count = 1 << 24;
    guest[0x10000 + (1 << 24) - 1] = 0x7b;
    CHECK(run(d, VK_PRIMITIVE_TOPOLOGY_TRIANGLE_LIST, false) && dc.count == (1u << 24) && index_at((1 << 24) - 1) == 0x7b);
    d.count = (1 << 24) + 1;
    CHECK(!run(d, VK_PRIMITIVE_TOPOLOGY_TRIANGLE_LIST, false));
    CHECK(reads == 0 && stream_allocs == 0);   // (left out before anything is read or allocated)
    d.count = 4;   // (guest memory that cannot be read: left out, nothing drawn from it)
    guest.resize(0x100000);
    d.ibuf = 0x100000 - 2;
    CHECK(!run(d, VK_PRIMITIVE_TOPOLOGY_TRIANGLE_LIST, false));
    guest.resize(18u << 20);

    // (indirect: as far as the records it runs reach, first index + count; records of no instances drawn nothing)
    d.ibuf = 0x100, d.count = 0;
    for (int i = 0; i < 256; i++) guest[0x100 + i] = (uint8_t)i;
    d.indirect = 0x400, d.max = 3, d.stride = 20;
    record(0x400, 6, 1, 10);
    record(0x414, 4, 0, 200);
    record(0x428, 8, 2, 30);
    CHECK(run(d, VK_PRIMITIVE_TOPOLOGY_TRIANGLE_STRIP, true));
    CHECK(dc.kind == kIndexedIndirect && !dc.counted && dc.max == 3 && dc.stride == 20);
    CHECK(ib.buffer == kStream && ib.type == VK_INDEX_TYPE_UINT16 && widened() == 38);
    for (uint32_t i = 0; i < 38; i++) CHECK(index_at(i) == i);
    // (the records the GPU runs are the ones the widening was sized from: copies in the stream, so records the game or the
    // GPU changes after the widening read them, before the GPU reads them, reach no further than what was widened. Read
    // from their own memory, the second would draw now, and the first reach 0x1000 indices past the widened 38: BeanBot's
    // L3 on #3614)
    record(0x400, 6, 1, 0x1000);
    record(0x414, 4, 1, 200);
    CHECK(dc.args == kStream && args_reach() == 38 && args_reach() <= widened());
    record(0x400, 6, 1, 10);
    record(0x414, 4, 0, 200);
    d.count_addr = 0x600;   // (a count buffer the CPU reads: the records it counts, the draw run as many, the count not bound)
    uint32_t n = 1;
    std::memcpy(guest.data() + 0x600, &n, 4);
    CHECK(run(d, VK_PRIMITIVE_TOPOLOGY_TRIANGLE_STRIP, true) && !dc.counted && dc.max == 1 && widened() == 16);
    CHECK(dc.args == kStream && args_reach() == 16);
    n = 0;   // (none counted: nothing to draw)
    std::memcpy(guest.data() + 0x600, &n, 4);
    CHECK(!run(d, VK_PRIMITIVE_TOPOLOGY_TRIANGLE_STRIP, true));
    d.count_addr = 0, d.stride = 32;   // (records further apart than the command)
    record(0x400, 5, 1, 2);
    record(0x420, 3, 1, 50);
    d.max = 2;
    CHECK(run(d, VK_PRIMITIVE_TOPOLOGY_TRIANGLE_LIST, false) && widened() == 53 && dc.stride == 32 && args_reach() == 53);
    d.max = 0;   // (a max of 0 runs one record, as the draw command is given)
    CHECK(run(d, VK_PRIMITIVE_TOPOLOGY_TRIANGLE_LIST, false) && widened() == 7 && dc.max == 1);
    d.max = 1, d.stride = 20;
    record(0x400, 0x10, 1, 0xFFFFFF00u);   // (reaching past 16M indices: left out)
    CHECK(!run(d, VK_PRIMITIVE_TOPOLOGY_TRIANGLE_LIST, false) && ib.binds == 0 && stream_allocs == 0);
    d.max = 3;   // (no record draws: nothing to widen, nothing put in the stream)
    record(0x400, 6, 0, 0);
    record(0x414, 0, 1, 0);
    record(0x428, 0, 0, 9);
    CHECK(!run(d, VK_PRIMITIVE_TOPOLOGY_TRIANGLE_LIST, false) && stream_allocs == 0);
    d.max = 1;

    // (4097 records, only the last one drawing: every record the draw runs is read)
    d.max = 4097, d.ibuf = 0x100000;
    for (uint32_t i = 0; i < 4096; i++) record(0x400 + (uint64_t)i * 20, 0, 1, 0);
    record(0x400 + (uint64_t)4096 * 20, 4, 1, 30000);
    for (uint32_t i = 0; i < 30004; i++) guest[0x100000 + i] = (uint8_t)(i % 251);
    CHECK(run(d, VK_PRIMITIVE_TOPOLOGY_TRIANGLE_LIST, false) && widened() == 30004 && args_reach() == 30004);
    CHECK(index_at(30003) == 30003 % 251 && index_at(30000) == 30000 % 251);
    d.count_addr = 0x40000;   // (the count buffer counting the first 4096: none of them draws)
    n = 4096;
    std::memcpy(guest.data() + 0x40000, &n, 4);
    CHECK(!run(d, VK_PRIMITIVE_TOPOLOGY_TRIANGLE_LIST, false));
    n = 4097;
    std::memcpy(guest.data() + 0x40000, &n, 4);
    CHECK(run(d, VK_PRIMITIVE_TOPOLOGY_TRIANGLE_LIST, false) && !dc.counted && dc.max == 4097 && widened() == 30004);
    d.count_addr = 0, d.max = (16 << 20) / 20 + 2;   // (records past 16 MB: left out, none read)
    CHECK(!run(d, VK_PRIMITIVE_TOPOLOGY_TRIANGLE_LIST, false) && reads == 0 && stream_allocs == 0);
    d.indirect = 0, d.max = 0;

    // (bytes the GPU writes before the draw, in work guest memory does not have yet: the CPU would widen stale ones. Such a
    // draw is left out, as before, and said; a count the GPU writes is not read: every record up to the draw's most is
    // widened for, and the GPU's count bound)
    for (int i = 0; i < 256; i++) guest[0x100 + i] = (uint8_t)i;
    d.ibuf = 0x100, d.count = 64, d.prim = NVN_DRAW_PRIMITIVE_TRIANGLES;
    gpu_writes = {{0x1000, 0x2000, 1}};   // (elsewhere: drawn)
    CHECK(run(d, VK_PRIMITIVE_TOPOLOGY_TRIANGLE_LIST, false) && ib.buffer == kStream && index_at(63) == 63);
    int said = logged;
    for (int when : {1, 2}) {   // (in this submission, or in an earlier one not done)
        gpu_writes = {{0x13f, 0x140, when}};   // (its last index)
        CHECK(!run(d, VK_PRIMITIVE_TOPOLOGY_TRIANGLE_LIST, false) && stream_allocs == 0);
    }
    CHECK(logged > said);
    gpu_writes = {{0x140, 0x150, 1}};   // (just past its indices: drawn)
    CHECK(run(d, VK_PRIMITIVE_TOPOLOGY_TRIANGLE_LIST, false));
    d.indirect = 0x400, d.max = 2, d.stride = 20, d.count = 0;
    record(0x400, 6, 1, 0);
    record(0x414, 8, 1, 4);
    gpu_writes = {{0x420, 0x424, 1}};   // (the second record's first index)
    CHECK(!run(d, VK_PRIMITIVE_TOPOLOGY_TRIANGLE_LIST, false) && stream_allocs == 0);
    gpu_writes = {{0x10a, 0x10b, 2}};   // (an index the records reach: nothing put in the stream for the records either)
    CHECK(!run(d, VK_PRIMITIVE_TOPOLOGY_TRIANGLE_LIST, false) && ib.binds == 0 && stream_allocs == 0);
    d.count_addr = 0x600;   // (the count the GPU writes: it may run both records, whatever guest memory's count says)
    n = 1;
    std::memcpy(guest.data() + 0x600, &n, 4);
    gpu_writes = {};
    CHECK(run(d, VK_PRIMITIVE_TOPOLOGY_TRIANGLE_LIST, false) && !dc.counted && dc.max == 1 && widened() == 6);
    gpu_writes = {{0x600, 0x604, 1}};
    CHECK(run(d, VK_PRIMITIVE_TOPOLOGY_TRIANGLE_LIST, false) && dc.counted && dc.max == 2 && widened() == 12);
    CHECK(dc.args == kStream && args_reach() == 12 && dc.cnt == kGame && dc.cnt_offset == 0x600);   // (the game's count)
    gpu_writes = {};
    d.count_addr = (18u << 20) - 2;   // (a count the CPU cannot read: the GPU's, as one it writes)
    CHECK(run(d, VK_PRIMITIVE_TOPOLOGY_TRIANGLE_LIST, false) && dc.counted && dc.max == 2 && widened() == 12);
    CHECK(dc.cnt == kGame && dc.cnt_offset == (18u << 20) - 2);
    for (uint32_t i = 0; i < 12; i++) CHECK(index_at(i) == i);
    d.indirect = 0, d.count_addr = 0, d.max = 0;
    // (the GPU's own addresses: each page asked as the guest page it maps to)
    for (int i = 0; i < 0x2000; i++) guest[kMapped[i >> 12] + (i & 4095)] = (uint8_t)(i * 7);
    d.ibuf = kGpuVa + 0xff0, d.count = 0x40;   // (two pages: kMapped[0]'s end, kMapped[1]'s start)
    gpu_writes = {};
    CHECK(run(d, VK_PRIMITIVE_TOPOLOGY_TRIANGLE_LIST, false) && index_at(0) == (uint8_t)(0xff0 * 7) && index_at(0x20) == (uint8_t)(0x1010 * 7));
    gpu_writes = {{kMapped[1] + 0x20, kMapped[1] + 0x21, 1}};   // (on the second page only)
    CHECK(!run(d, VK_PRIMITIVE_TOPOLOGY_TRIANGLE_LIST, false));
    gpu_writes = {{kMapped[2], kMapped[2] + 0x1000, 1}};   // (a page it does not read)
    CHECK(run(d, VK_PRIMITIVE_TOPOLOGY_TRIANGLE_LIST, false));
    gpu_writes = {};

    // (indices or records outside the game's pools: guest memory there is unrelated bytes, or pages never touched, that no
    // bind of the draw could reach. Left out, nothing read: BeanBot's L5 on #3614)
    for (int i = 0; i < 256; i++) guest[0x100 + i] = (uint8_t)i;
    d.ibuf = 0x100, d.count = 64;
    pools = {{0x100, 0x13f}};   // (its last index past the pool's end)
    CHECK(!run(d, VK_PRIMITIVE_TOPOLOGY_TRIANGLE_LIST, false) && reads == 0 && stream_allocs == 0);
    pools = {{0x100, 0x120}, {0x121, 18u << 20}};   // (a hole of a byte in the middle)
    CHECK(!run(d, VK_PRIMITIVE_TOPOLOGY_TRIANGLE_LIST, false) && reads == 0);
    pools = {{0x100, 0x120}, {0x120, 18u << 20}};   // (two pools that meet: read across)
    CHECK(run(d, VK_PRIMITIVE_TOPOLOGY_TRIANGLE_LIST, false) && index_at(0x1f) == 0x1f && index_at(63) == 63);
    d.indirect = 0x400, d.max = 2, d.stride = 20, d.count = 0;
    record(0x400, 6, 1, 0);
    record(0x414, 8, 1, 4);
    pools = {{0x100, 0x427}};   // (the second record's last byte past it)
    CHECK(!run(d, VK_PRIMITIVE_TOPOLOGY_TRIANGLE_LIST, false) && reads == 0);
    pools = {{0x100, 0x10b}, {0x400, 0x428}};   // (the records in a pool, the indices they reach past its end: nothing in the stream)
    CHECK(!run(d, VK_PRIMITIVE_TOPOLOGY_TRIANGLE_LIST, false) && stream_allocs == 0);
    default_pools();
    CHECK(run(d, VK_PRIMITIVE_TOPOLOGY_TRIANGLE_LIST, false) && widened() == 12 && dc.args == kStream && args_reach() == 12);
    // (a stream with room for the records but not the indices: the draw is left out with none of the stream used, the
    // records' copy not kept for a draw that never runs: BeanBot's third review on #3614)
    stream_room = 0x1230 + 0x30;   // (the 40 bytes of records fit, aligned; the 12 indices' 24 bytes past them do not)
    CHECK(!run(d, VK_PRIMITIVE_TOPOLOGY_TRIANGLE_LIST, false) && ib.binds == 0 && rec.used == 0x1230);
    stream_room = 0;
    CHECK(run(d, VK_PRIMITIVE_TOPOLOGY_TRIANGLE_LIST, false) && widened() == 12 && args_reach() == 12);
    // (a count served from a copy in the stream, as RX_VK_ASYNC_IMPORT=1 binds a range not yet imported: bound only where
    // the widened draw binds it, a count the GPU writes, so a draw left out, or one whose count the CPU read, takes none of
    // the stream for it: BeanBot's fourth review on #3614)
    bind_from_stream = true, d.count_addr = 0x600;
    n = 2;
    std::memcpy(guest.data() + 0x600, &n, 4);
    pools = {{0x100, 0x10b}, {0x400, 0x428}, {0x600, 0x604}};   // (the indices the records reach past their pool: left out)
    CHECK(!run(d, VK_PRIMITIVE_TOPOLOGY_TRIANGLE_LIST, false) && ib.binds == 0 && stream_allocs == 0 && rec.used == 0x1230);
    default_pools();
    CHECK(run(d, VK_PRIMITIVE_TOPOLOGY_TRIANGLE_LIST, false) && !dc.counted && dc.max == 2 && stream_allocs == 1);
    // (the GPU's count: bound after the widening, in the game's memory where its write lands, the draw counting what the
    // GPU wrote there, not a copy of guest memory's)
    gpu_writes = {{0x600, 0x604, 1}};
    CHECK(run(d, VK_PRIMITIVE_TOPOLOGY_TRIANGLE_LIST, false) && dc.counted && dc.max == 2 && stream_allocs == 1);
    CHECK(dc.cnt == kGame && dc.cnt_offset == 0x600 && dc.args == kStream && args_reach() == 12 && ib.buffer == kStream);
    gpu_writes = {}, bind_from_stream = false, d.count_addr = 0;
    d.indirect = 0, d.max = 0, d.stride = 0;

    // (quads and draws without indices: as before)
    d.prim = NVN_DRAW_PRIMITIVE_QUADS, d.ibuf = 0x100, d.count = 8;
    CHECK(run(d, VK_PRIMITIVE_TOPOLOGY_TRIANGLE_LIST, false) && ib.type == VK_INDEX_TYPE_UINT32 && dc.count == 12);
    CHECK(index_at(0) == 0 && index_at(2) == 2 && index_at(5) == 3);
    d.prim = NVN_DRAW_PRIMITIVE_TRIANGLES, d.indexed = false, d.first = 3, d.count = 9;
    CHECK(run(d, VK_PRIMITIVE_TOPOLOGY_TRIANGLE_LIST, false) && dc.kind == kPlain && dc.count == 9 && dc.first == 3);
    return fails ? 1 : 0;
}
'''

# (vk_memory.cpp's notes of the GPU writes the widening must not read past: from their struct to the function after them)
NOTES_START, NOTES_END = "struct U8Write {", "void memory_stamp_gpu("

NOTES = r'''#include <algorithm>
#include <atomic>
#include <cstddef>
#include <cstdint>
#include <cstdio>
#include <mutex>
#include <thread>
#include <vector>
static int fails;
#define CHECK(x) do { if (!(x)) { std::printf("FAIL line %d: %s\n", __LINE__, #x); fails++; } } while (0)

static struct { bool index_uint8 = false; } dev;
static uint64_t mem_rec_value = 0, mem_completed = 0;   // (the recording being made, and the GPU's progress)

/* NOTES */

// (the notes kept apart and in order, as the lookups need them)
static bool apart() {
    for (size_t i = 1; i < u8_writes.size(); i++)
        if (u8_writes[i - 1].hi >= u8_writes[i].lo) return false;
    return true;
}

int main() {
    // (a card with 8-bit index buffers widens nothing: nothing noted)
    dev.index_uint8 = true;
    memory_u8_writes_note(0x1000, 0x100);
    CHECK(!memory_u8_writes_any() && !memory_u8_written(0x1000, 0x100));
    dev.index_uint8 = false;

    // (noted while one thread records, seen while another does: with Threaded rendering off each submitting thread records
    // its own submissions, and a copy recorded on one writes what a draw recorded on another reads. BeanBot's L1 on #3614)
    mem_rec_value = 5;
    std::thread([] { memory_u8_writes_note(0x1000, 0x100); }).join();
    CHECK(memory_u8_writes_any());
    CHECK(memory_u8_written(0x10ff, 1) && memory_u8_written(0xf00, 0x101));
    CHECK(!memory_u8_written(0x1100, 0x10) && !memory_u8_written(0xf00, 0x100));
    bool seen = false;
    std::thread([&] { seen = memory_u8_written(0x1080, 4); }).join();
    CHECK(seen);

    // (ranges that meet are one, under the later recording; apart ones stay apart)
    mem_rec_value = 7;
    memory_u8_writes_note(0x1100, 0x100);
    memory_u8_writes_note(0x3000, 0x10);
    CHECK(u8_writes.size() == 2 && apart());
    CHECK(memory_u8_written(0x11f0, 4) && memory_u8_written(0x3008, 1) && !memory_u8_written(0x1200, 0x1e00));
    mem_completed = 5;   // (the first recording done: the range met by the later one's write stays)
    CHECK(memory_u8_written(0x1000, 4));
    mem_completed = 7;   // (both done: guest memory has the bytes)
    CHECK(!memory_u8_written(0x0, 0x4000));
    mem_rec_value = 8;
    memory_u8_writes_note(0x9000, 4);   // (a note lets the done ones go)
    CHECK(u8_writes.size() == 1 && memory_u8_written(0x9000, 4) && !memory_u8_written(0x1000, 0x3000));
    mem_rec_value = 9;
    memory_u8_writes_note(0x5000, 4);
    mem_rec_value = 10;
    memory_u8_writes_note(0x6000, 4);
    mem_completed = 9;   // (each goes with its own recording)
    CHECK(!memory_u8_written(0x5000, 4) && memory_u8_written(0x6000, 4) && !memory_u8_written(0x9000, 4));
    mem_rec_value = 11;   // (one that bridges two: all three one)
    memory_u8_writes_note(0x7000, 0x10);
    memory_u8_writes_note(0x7020, 0x10);
    memory_u8_writes_note(0x7010, 0x10);
    CHECK(apart() && memory_u8_written(0x7000, 0x30));
    size_t in_7000 = 0;
    for (const U8Write& w : u8_writes) in_7000 += w.lo < 0x7030 && 0x7000 < w.hi;
    CHECK(in_7000 == 1);
    const size_t before = u8_writes.size();
    memory_u8_writes_note(UINT64_MAX - 1, 4);   // (past the address space's end, or empty: nothing)
    memory_u8_writes_note(0x8000, 0);
    CHECK(u8_writes.size() == before);

    // (notes and lookups on two threads at once: every note seen once both are done, the notes still apart)
    mem_completed = 0, mem_rec_value = 20;
    std::atomic<bool> go{false};
    std::thread a([&] { while (!go) {} for (uint64_t i = 0; i < 2000; i++) memory_u8_writes_note(0x100000 + i * 0x40, 0x10); });
    std::thread b([&] { while (!go) {} for (uint64_t i = 0; i < 2000; i++) (void)memory_u8_written(0x100000 + i * 0x40, 0x10); });
    go = true;
    a.join(), b.join();
    bool all = true;
    for (uint64_t i = 0; i < 2000; i++) all = all && memory_u8_written(0x100000 + i * 0x40 + 0xf, 1);
    CHECK(all && apart() && !memory_u8_written(0x100010, 0x30));
    return fails ? 1 : 0;
}
'''

# (vk_replay.cpp's write of bytes on the GPU timeline: an event's signal)
GPU_WRITE_MARKERS = ["void u8_writes_note_gpu(uint64_t gpu, uint64_t k) {",
                     "void gpu_write(VkCommandBuffer cmd, uint64_t gpu, const void* data, uint64_t n) {"]

GPU_WRITE = r'''#include <algorithm>
#include <cstdint>
#include <cstdio>
#include <vector>
static int fails;
#define CHECK(x) do { if (!(x)) { std::printf("FAIL line %d: %s\n", __LINE__, #x); fails++; } } while (0)

typedef struct VkCommandBuffer_T* VkCommandBuffer;
typedef struct VkBuffer_T* VkBuffer;
struct BufferRef {
    VkBuffer buffer = nullptr;
    uint64_t offset = 0, size = 0;
    explicit operator bool() const { return buffer != nullptr; }
};
// (addresses from 2^40 are the GPU's own, page k of them guest page kMapped[k], pages apart)
static constexpr uint64_t kGpuVa = 1ull << 40;
static constexpr uint64_t kMapped[4] = {0x200000, 0x204000, 0x202000, 0x206000};
static struct {
    uint64_t gpu_guest(uint64_t a) const {
        if (a < kGpuVa) return a;
        const uint64_t page = (a - kGpuVa) >> 12;
        return page < 4 ? kMapped[page] + (a & 4095) : 0;
    }
} host_, *host = &host_;
// (an import holds piece bytes at most; put_ok: the GPU's update recorded, else no room and the CPU writes them)
static uint64_t piece = UINT64_MAX;
static bool put_ok = true;
static BufferRef gpu_piece_bind(uint64_t gpu, uint64_t& n) {
    n = std::min(n, piece);
    BufferRef b;
    b.buffer = reinterpret_cast<VkBuffer>(0x6a), b.offset = gpu, b.size = n;
    return b;
}
static bool gpu_put(VkCommandBuffer, const BufferRef&, const uint8_t*, uint64_t) { return put_ok; }
static int cpu_writes;
static int guest_cpu_write(uint64_t, const void*, uint64_t) { return ++cpu_writes, 1; }
struct Note { uint64_t guest, size; };
static std::vector<Note> notes;
static void memory_u8_writes_note(uint64_t guest, uint64_t size) { notes.push_back({guest, size}); }
static struct { bool index_uint8 = false; } dev;

/* GPU_WRITE */

// (the notes, in order, cover [guest, guest + size) whole)
static bool covered(uint64_t guest, uint64_t size) {
    uint64_t at = guest;
    for (const Note& n : notes) {
        if (n.guest != at) return false;
        at += n.size;
    }
    return at == guest + size;
}

int main() {
    const uint32_t v = 1;
    std::vector<uint8_t> big(0x18000, 0x5a);
    // (an event's signal written on the GPU: noted for the widening of 8-bit indices, as guest memory has it once done.
    // BeanBot's L4 on #3614)
    gpu_write(nullptr, 0x5000, &v, 4);
    CHECK(notes.size() == 1 && covered(0x5000, 4) && cpu_writes == 0);
    notes.clear(), put_ok = false;   // (written on the CPU instead: guest memory has it now, nothing noted)
    gpu_write(nullptr, 0x5000, &v, 4);
    CHECK(notes.empty() && cpu_writes == 1);
    put_ok = true;
    notes.clear();   // (the GPU's own address: as the guest address it maps to)
    gpu_write(nullptr, kGpuVa + 0x10, &v, 4);
    CHECK(covered(kMapped[0] + 0x10, 4));
    notes.clear();   // (across a page of them: each page as the guest page it maps to, pages apart)
    gpu_write(nullptr, kGpuVa + 0xff0, big.data(), 0x20);
    CHECK(notes.size() == 2 && notes[0].guest == kMapped[0] + 0xff0 && notes[0].size == 0x10 && notes[1].guest == kMapped[1] &&
          notes[1].size == 0x10);
    notes.clear();   // (more than an update holds, and an import's pieces: every byte the GPU writes, each once)
    gpu_write(nullptr, 0x100000, big.data(), big.size());
    CHECK(covered(0x100000, big.size()));
    notes.clear(), piece = 0x1000;
    gpu_write(nullptr, 0x100000, big.data(), 0x3000);
    CHECK(notes.size() == 3 && covered(0x100000, 0x3000));
    notes.clear(), piece = UINT64_MAX, dev.index_uint8 = true;   // (a card with 8-bit index buffers widens nothing: none noted)
    gpu_write(nullptr, kGpuVa + 0x10, &v, 4);
    CHECK(notes.empty() && cpu_writes == 1);
    return fails ? 1 : 0;
}
'''

WARNINGS = ["-Wall", "-Wextra", "-Werror", "-Wno-unused-function", "-Wno-unused-variable", "-Wno-unused-parameter",
            "-Wno-unused-but-set-variable"]


def helper(source, marker):
    """A helper of the widening cut from the source: a constant or a thread's object as its line, a struct with its ';'"""
    if marker.startswith(("constexpr ", "TLS_OBJECT(")):
        at = source.index(marker)
        return source[at:source.index("\n", at)]
    return block(source, marker) + (";" if marker.startswith("struct ") else "")


def draw_fixture():
    """The draw fixture's source, with draw()'s tail and the helpers it calls cut from gpu/vk/vk_draw.cpp"""
    source = (ROOT / "gpu" / "vk" / "vk_draw.cpp").read_text(encoding="utf-8")
    draw = block(source, "void draw(VkCommandBuffer cmd, NvnState& s, const DrawArgs& d) {")
    tail = between(draw, "    if (!vertex_complete) occ.drop(kOccVertexInput);", "\n    st_draws++, ps.draws++;\n}")
    helpers = "\n".join(helper(source, marker) for marker in HELPERS if marker in source)
    return DRAW.replace("/* HELPERS */", helpers).replace("/* TAIL */", tail)


def notes_fixture():
    """The notes' fixture, with them cut from gpu/vk/vk_memory.cpp; None where the source keeps none"""
    source = (ROOT / "gpu" / "vk" / "vk_memory.cpp").read_text(encoding="utf-8")
    if NOTES_START not in source:
        return None
    return NOTES.replace("/* NOTES */", between(source, NOTES_START, NOTES_END))


def gpu_write_fixture():
    source = (ROOT / "gpu" / "vk" / "vk_replay.cpp").read_text(encoding="utf-8")
    return GPU_WRITE.replace("/* GPU_WRITE */", "\n".join(block(source, m) for m in GPU_WRITE_MARKERS if m in source))


def build(cxx, tmp, name, text, extra=()):
    cpp, exe = Path(tmp) / f"{name}.cpp", Path(tmp) / (f"{name}.exe" if sys.platform == "win32" else name)
    cpp.write_text(text, encoding="utf-8")
    r = subprocess.run(cxx + ["-std=c++20", "-O1", *WARNINGS, *extra, str(cpp), "-o", str(exe)], capture_output=True, text=True)
    if r.returncode:
        raise SystemExit(f"FAIL: the {name} fixture does not build:\n" + r.stdout + r.stderr)
    return exe


def run(exe, args, env, what):
    r = subprocess.run([str(exe), *args], capture_output=True, text=True, timeout=120, env=env)
    if r.returncode:
        raise SystemExit(f"FAIL: {what}:\n" + r.stdout + r.stderr)


def main():
    p = argparse.ArgumentParser(description=__doc__.split("\n")[0])
    p.add_argument("--cxx", help="the C++ compiler command (default: CXX, else g++ or clang++)")
    a = p.parse_args()
    cxx = parse_compiler(a.cxx) if a.cxx else compiler_command("CXX", "g++", "clang++")
    if not cxx or not cxx[0]:
        raise SystemExit("FAIL: no C++ compiler (--cxx, CXX, g++ or clang++)")
    with tempfile.TemporaryDirectory(prefix="u8-indices-") as tmp:
        draw = build(cxx, tmp, "u8_draw", draw_fixture())
        # (the switch read once in the cut, so a run each: unset, the bind at the buffer's start; =0, at the draw's place)
        env = {k: v for k, v in os.environ.items() if k != "RX_VK_INDEX_REBASE"}
        what = "draws with 8-bit indices on a card without 8-bit index buffers"
        run(draw, ["rebase"], env, what + " (RX_VK_INDEX_REBASE unset)")
        run(draw, ["bind"], {**env, "RX_VK_INDEX_REBASE": "0"}, what + " (RX_VK_INDEX_REBASE=0)")
        notes = notes_fixture()
        if notes is None:
            raise SystemExit("FAIL: vk_memory.cpp keeps no notes of the GPU's writes for the widening of 8-bit indices that "
                             "every recording thread sees (BeanBot's L1 on #3614: ub_snapshot's guard keeps a thread's own)")
        run(build(cxx, tmp, "u8_notes", notes, [] if sys.platform == "win32" else ["-pthread"]), [], env,
            "the notes of the GPU's writes the widening must not read")
        run(build(cxx, tmp, "u8_gpu_write", gpu_write_fixture()), [], env,
            "the replay's own writes on the GPU timeline, for the widening of 8-bit indices")
    print("PASS: 8-bit indices are widened to 16 bits where the card has no 8-bit index buffers, restarts kept, as far as "
          "the records the GPU runs reach, from the game's pools, never from bytes the GPU writes before the draw on any "
          "recording thread; elsewhere bound as before")


if __name__ == "__main__":
    main()
