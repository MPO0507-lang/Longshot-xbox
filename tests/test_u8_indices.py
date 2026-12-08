"""A draw with 8-bit indices on a card without 8-bit index buffers (RADV before GCN 3: HD 7000, R9 270-390, R7 260-360)
is drawn from its indices widened to 16 bits, not left out. Left out, the title and the game were black with sound on an
R9 290 and an R9 390 (issue 3406: every frame at the title "14 draws (14 skipped)", the skip at draw()'s 8-bit index check).

The end of draw() (gpu/vk/vk_draw.cpp), from its index type to the draw command, is cut from the source and run with
stand-ins for the device, the recording's stream, guest memory and the draw commands, with the widening's helpers cut
too where the source has them:
- a direct 8-bit draw on a card without them is drawn, bound 16-bit from the stream, each index the game's; with
  primitive restart on, 0xFF is a restart (0xFFFF) for a strip and stays vertex 255 for a list, as the dynamic state's
  restart is off for lists; with restart off it stays vertex 255;
- a card with 8-bit index buffers binds the game's own buffer as 8-bit, as before (nothing changes there);
- a direct draw of 16M indices is widened; one past it is left out before anything is read or allocated;
- an indirect draw is widened as far as the records it runs reach (first index + count, records of no instances aside;
  its count buffer, when one is bound, limits them), every record read, in pieces of at most 64 KB: 4097 records, only the
  last one drawing, included;
- indices or records the GPU writes before the draw, in work guest memory does not have yet (memory_gpu_written: one
  in the submission being recorded, or in an earlier one not done), are not widened from guest memory: the CPU would
  read stale ones, and an indirect draw could run records reaching past what was widened. Such a draw is left out, as
  before, nothing allocated, and said in the log. A count the GPU writes is not read: every record up to the draw's
  most is widened for. The GPU's own addresses are asked a page at a time, as the guest pages they map to;
- quads and draws without indices are drawn as before.
No game or GPU required.

python -I -B tests/test_u8_indices.py [--cxx g++]   (default: $CXX, else g++, else clang++)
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
sys.path.insert(0, str(Path(__file__).resolve().parent))   # (python -I leaves the check's own folder off the path)
from srccut import between, block  # noqa: E402

# (the widening's helpers, cut where the source has them: main has none of them)
HELPERS = ["bool restart_in_use(", "bool u8_gpu_written(", "void u8_gpu_written_left_out(", "uint64_t u8_indices_read(",
           "BufferRef u8_indices_widened("]

FIXTURE = r'''#include <algorithm>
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
static uint64_t max_read;
static bool memory_read_as_submitted(uint64_t gpu, void* dst, uint64_t n) {
    reads++, max_read = std::max(max_read, n);
    for (uint64_t at = 0; at < n;) {
        const uint64_t bytes = gpu < kGpuVa ? n : std::min<uint64_t>(n - at, 4096 - ((gpu + at) & 4095));
        const uint64_t g = host->gpu_guest(gpu + at);
        if ((gpu >= kGpuVa && !g) || g > guest.size() || bytes > guest.size() - g) return false;
        std::memcpy(static_cast<uint8_t*>(dst) + at, guest.data() + g, bytes);
        at += bytes;
    }
    return true;
}
// (GPU writes that guest memory may not have yet, in guest addresses: 1 one in the submission being recorded, 2 one in an
// earlier submission the GPU has not done, as vk_memory.cpp's memory_gpu_written says)
struct GpuWrite { uint64_t lo, hi; int when; };
static std::vector<GpuWrite> gpu_writes;
static bool memory_gpu_writes_any() { return !gpu_writes.empty(); }
static int memory_gpu_written(uint64_t guest, uint64_t size) {
    for (const GpuWrite& w : gpu_writes)
        if (guest < w.hi && w.lo < guest + size) return w.when;
    return 0;
}

// (the game's memory as bound: one VkBuffer at the address)
static VkBuffer const kGame = reinterpret_cast<VkBuffer>(0x6a);
static BufferRef gpu_buffer_bind(uint64_t gpu, uint64_t size, bool) {
    if (!gpu) return {};
    BufferRef r;
    r.buffer = kGame, r.offset = gpu, r.size = size;
    return r;
}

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
static int logged;
static void logf(const char*, ...) { logged++; }

// (what the cut recorded)
static struct { VkBuffer buffer; uint64_t offset; VkIndexType type; int binds; } ib;
static struct { int kind; uint32_t count, first; VkBuffer args; uint64_t args_offset; bool counted; uint32_t max; int stride; } dc;
enum { kNone, kIndexed, kIndexedIndirect, kIndirect, kPlain };
static void bind_index(VkCommandBuffer, VkBuffer b, VkDeviceSize o, VkIndexType t) { ib.buffer = b, ib.offset = o, ib.type = t, ib.binds++; }
static void vkCmdDrawIndexed(VkCommandBuffer, uint32_t count, uint32_t, uint32_t first, int32_t, uint32_t) {
    dc.kind = kIndexed, dc.count = count, dc.first = first;
}
static void vkCmdDrawIndexedIndirect(VkCommandBuffer, VkBuffer a, VkDeviceSize o, uint32_t max, uint32_t stride) {
    dc.kind = kIndexedIndirect, dc.args = a, dc.args_offset = o, dc.counted = false, dc.max = max, dc.stride = (int)stride;
}
static void vkCmdDrawIndexedIndirectCount(VkCommandBuffer, VkBuffer a, VkDeviceSize o, VkBuffer, VkDeviceSize, uint32_t max, uint32_t stride) {
    dc.kind = kIndexedIndirect, dc.args = a, dc.args_offset = o, dc.counted = true, dc.max = max, dc.stride = (int)stride;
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
static void reset() {
    ib = {}, dc = {};
    skipped_at = 0, reads = 0, max_read = 0, stream_allocs = 0;
    // (the stream partly used already: a draw widened into it sits at an offset, which its first index must count in 16-bit units)
    rec.mapped = stream_bytes.data(), rec.size = stream_bytes.size(), rec.used = 0x1230;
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
static void record(uint64_t at, uint32_t count, uint32_t instances, uint32_t first) {
    const uint32_t w[5] = {count, instances, first, 0, 0};
    std::memcpy(guest.data() + at, w, sizeof w);
}

int main() {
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
    for (uint32_t i = 0; i < 255; i++) CHECK(index_at(i) == i);
    CHECK(index_at(255) == 0xFFFF);   // (a strip with restart on: 0xFF restarts, so 0xFFFF)
    CHECK(run(d, VK_PRIMITIVE_TOPOLOGY_TRIANGLE_STRIP, false) && index_at(255) == 255);   // (restart off: vertex 255)
    d.prim = NVN_DRAW_PRIMITIVE_TRIANGLES;   // (a list restarts nothing: the dynamic state's restart is off for lists)
    CHECK(run(d, VK_PRIMITIVE_TOPOLOGY_TRIANGLE_LIST, true) && index_at(255) == 255 && index_at(7) == 7);

    // (a card with them: the game's buffer as 8-bit, nothing widened, as before)
    dev.index_uint8 = true;
    CHECK(run(d, VK_PRIMITIVE_TOPOLOGY_TRIANGLE_LIST, true));
    CHECK(ib.buffer == kGame && ib.type == VK_INDEX_TYPE_UINT8_EXT && stream_allocs == 0);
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
    CHECK(dc.kind == kIndexedIndirect && !dc.counted && dc.max == 3 && dc.stride == 20 && dc.args == kGame && dc.args_offset == 0x400);
    CHECK(ib.buffer == kStream && ib.type == VK_INDEX_TYPE_UINT16 && rec.used - ib.offset == 38 * 2);
    for (uint32_t i = 0; i < 38; i++) CHECK(index_at(i) == i);
    d.count_addr = 0x600;   // (a count buffer: the records it counts)
    uint32_t n = 1;
    std::memcpy(guest.data() + 0x600, &n, 4);
    CHECK(run(d, VK_PRIMITIVE_TOPOLOGY_TRIANGLE_STRIP, true) && dc.counted && rec.used - ib.offset == 16 * 2);
    n = 0;   // (none counted: nothing to draw)
    std::memcpy(guest.data() + 0x600, &n, 4);
    CHECK(!run(d, VK_PRIMITIVE_TOPOLOGY_TRIANGLE_STRIP, true));
    d.count_addr = 0, d.stride = 32;   // (records further apart than the command)
    record(0x400, 5, 1, 2);
    record(0x420, 3, 1, 50);
    d.max = 2;
    CHECK(run(d, VK_PRIMITIVE_TOPOLOGY_TRIANGLE_LIST, false) && rec.used - ib.offset == 53 * 2 && dc.stride == 32);
    d.max = 0;   // (a max of 0 runs one record, as the draw command is given)
    CHECK(run(d, VK_PRIMITIVE_TOPOLOGY_TRIANGLE_LIST, false) && rec.used - ib.offset == 7 * 2 && dc.max == 1);
    d.max = 1, d.stride = 20;
    record(0x400, 0x10, 1, 0xFFFFFF00u);   // (reaching past 16M indices: left out)
    CHECK(!run(d, VK_PRIMITIVE_TOPOLOGY_TRIANGLE_LIST, false) && stream_allocs == 0);

    // (4097 records, only the last one drawing: every record the draw runs is read, in pieces of at most 64 KB)
    d.max = 4097, d.ibuf = 0x100000;
    for (uint32_t i = 0; i < 4096; i++) record(0x400 + (uint64_t)i * 20, 0, 1, 0);
    record(0x400 + (uint64_t)4096 * 20, 4, 1, 30000);
    for (uint32_t i = 0; i < 30004; i++) guest[0x100000 + i] = (uint8_t)(i % 251);
    CHECK(run(d, VK_PRIMITIVE_TOPOLOGY_TRIANGLE_LIST, false) && rec.used - ib.offset == 30004 * 2);
    CHECK(max_read <= 64 * 1024);
    CHECK(index_at(30003) == 30003 % 251 && index_at(30000) == 30000 % 251);
    d.count_addr = 0x40000;   // (the count buffer counting the first 4096: none of them draws)
    n = 4096;
    std::memcpy(guest.data() + 0x40000, &n, 4);
    CHECK(!run(d, VK_PRIMITIVE_TOPOLOGY_TRIANGLE_LIST, false));
    n = 4097;
    std::memcpy(guest.data() + 0x40000, &n, 4);
    CHECK(run(d, VK_PRIMITIVE_TOPOLOGY_TRIANGLE_LIST, false) && dc.counted && rec.used - ib.offset == 30004 * 2);
    d.indirect = 0, d.count_addr = 0, d.max = 0;

    // (bytes the GPU writes before the draw, in work guest memory does not have yet: the CPU would widen stale ones, and an
    // indirect draw would run records past what was widened into the stream after it. Such a draw is left out, as before,
    // nothing allocated, and said; a count the GPU writes is not read: every record up to the draw's most is widened for)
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
    gpu_writes = {{0x10a, 0x10b, 2}};   // (an index the records reach)
    CHECK(!run(d, VK_PRIMITIVE_TOPOLOGY_TRIANGLE_LIST, false) && stream_allocs == 0);
    d.count_addr = 0x600;   // (the count the GPU writes: it may run both records, whatever guest memory's count says)
    n = 1;
    std::memcpy(guest.data() + 0x600, &n, 4);
    gpu_writes = {};
    CHECK(run(d, VK_PRIMITIVE_TOPOLOGY_TRIANGLE_LIST, false) && dc.counted && rec.used - ib.offset == 6 * 2);
    gpu_writes = {{0x600, 0x604, 1}};
    CHECK(run(d, VK_PRIMITIVE_TOPOLOGY_TRIANGLE_LIST, false) && dc.counted && rec.used - ib.offset == 12 * 2);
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

    // (quads and draws without indices: as before)
    d.prim = NVN_DRAW_PRIMITIVE_QUADS, d.ibuf = 0x100, d.count = 8;
    CHECK(run(d, VK_PRIMITIVE_TOPOLOGY_TRIANGLE_LIST, false) && ib.type == VK_INDEX_TYPE_UINT32 && dc.count == 12);
    CHECK(index_at(0) == 0 && index_at(2) == 2 && index_at(5) == 3);
    d.prim = NVN_DRAW_PRIMITIVE_TRIANGLES, d.indexed = false, d.first = 3, d.count = 9;
    CHECK(run(d, VK_PRIMITIVE_TOPOLOGY_TRIANGLE_LIST, false) && dc.kind == kPlain && dc.count == 9 && dc.first == 3);
    return fails ? 1 : 0;
}
'''


def fixture():
    """The fixture's source, with draw()'s tail and the helpers it calls cut from gpu/vk/vk_draw.cpp"""
    source = (ROOT / "gpu" / "vk" / "vk_draw.cpp").read_text(encoding="utf-8")
    draw = block(source, "void draw(VkCommandBuffer cmd, NvnState& s, const DrawArgs& d) {")
    tail = between(draw, "    if (!vertex_complete) occ.drop(kOccVertexInput);", "\n    st_draws++, ps.draws++;\n}")
    helpers = "\n".join(block(source, marker) for marker in HELPERS if marker in source)
    return FIXTURE.replace("/* HELPERS */", helpers).replace("/* TAIL */", tail)


def main():
    p = argparse.ArgumentParser(description=__doc__.split("\n")[0])
    # (run by hand: CXX when it is set, else g++, else clang++ where only it is there; the runner passes its own)
    p.add_argument("--cxx", default=os.environ.get("CXX") or ("clang++" if shutil.which("clang++") and not shutil.which("g++")
                                                             else "g++"))
    a = p.parse_args()
    with tempfile.TemporaryDirectory(prefix="u8-indices-") as tmp:
        cpp, exe = Path(tmp) / "u8.cpp", Path(tmp) / ("u8.exe" if sys.platform == "win32" else "u8")
        cpp.write_text(fixture(), encoding="utf-8")
        r = subprocess.run([a.cxx, "-std=c++20", "-O1", "-Wall", "-Wextra", "-Werror", "-Wno-unused-function",
                            "-Wno-unused-variable", "-Wno-unused-parameter", "-Wno-unused-but-set-variable", str(cpp),
                            "-o", str(exe)], capture_output=True, text=True)
        if r.returncode:
            raise SystemExit("FAIL: the 8-bit index fixture does not build:\n" + r.stdout + r.stderr)
        r = subprocess.run([str(exe)], capture_output=True, text=True, timeout=120)
        if r.returncode:
            raise SystemExit("FAIL: draws with 8-bit indices on a card without 8-bit index buffers:\n" + r.stdout + r.stderr)
    print("PASS: 8-bit indices are widened to 16 bits where the card has no 8-bit index buffers, restarts kept, as far as "
          "the draw reads; elsewhere bound as before")


if __name__ == "__main__":
    main()
