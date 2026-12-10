"""A vertex stream bound earlier is not looked up again until its buffer can change.

draw_key.h's vertex_bind_reuse, and the draw's own block for its vertex streams (vk_draw.cpp: the set bound,
vertex_set_same, then each stream, vertex_bind_reuse and kept_vb), compiled with stand-ins for the lookup and the bind:
a stream in a virtual pool (from 1 TB) and the set it is in stay bound with no lookup while the host's vmap_generation is
the same, and are looked up and bound again once the game maps its pages elsewhere, the bind stamp the same
(RX_VK_MIRROR_OFF_FAST keeps it across submissions); a set all below 1 TB never asks the host.

python -I -B tests/test_vertex_bind.py [--cxx g++] [--headers <Vulkan headers>]
"""
import argparse
import subprocess
import tempfile
from pathlib import Path
import sys
sys.path.insert(0, str(Path(__file__).resolve().parent))   # (tests/srccut.py: python -I leaves this folder off the path)
from srccut import block   # noqa: E402

RUN_ALL_ARGS = ["--headers", "{vulkan_headers}"]   # (draw_key.h includes Vulkan's, for its types)

ROOT = Path(__file__).resolve().parents[1]

FIXTURE = r'''#include <algorithm>
#include <atomic>
#include <cstdint>
#include <cstdio>
#include <cstdlib>
#include <cstring>
#define CHECK(x) do { if (!(x)) { std::fprintf(stderr, "FAIL:%d %s\n", __LINE__, #x); std::exit(1); } } while (0)
#include "draw_key.h"
using namespace mkwvk;

// ---- the draw's vertex streams (vk_draw.cpp), with stand-ins for what it reads, looks up and binds ----
#define FINE_N(...)
struct BufferRef {
    VkBuffer buffer = VK_NULL_HANDLE;
    VkDeviceSize offset = 0;
    explicit operator bool() const { return buffer != VK_NULL_HANDLE; }
};
/* LAST_VB */
/* VERTEX_SET */
/* KEPT_VERTEX */
struct Bound {   // (CmdBound's part for the vertex streams)
    LastVb vb{};
    bool vb_valid = false;
    VertexSet vertex_set;
} bound_state;
KeptVertex kept_vb[16]{};
struct Stream { uint64_t address = 0, size = 0; uint32_t stride = 0; };
struct NvnState { Stream vbuf[16], vstream[16]; } state;
VkBuffer zero_buffer = reinterpret_cast<VkBuffer>(uintptr_t{1});
const VkBuffer pool_buffer = reinterpret_cast<VkBuffer>(uintptr_t{0xB0});
const uint64_t kVirtual = 1ull << 40;   // (a virtual pool's addresses start at 1 TB)
uint64_t stamp = 3;                     // (the bind stamp: RX_VK_MIRROR_OFF_FAST keeps it across submissions)
uint32_t vmap = 1;                      // (the host's count of virtual page mappings)
uint64_t virtual_at = 0x100;            // (where the game has the virtual stream's pages mapped: its offset in the pool)
unsigned lookups = 0, binds = 0, asked = 0, noted = 0;
VkDeviceSize bound_offset[16];
struct Host { uint32_t (*vmap_generation)(); } the_host{[]() -> uint32_t { return asked++, vmap; }};
const Host* host = &the_host;
uint64_t lean_bind_stamp() { return stamp; }
std::atomic<bool> g_mirror_off_fast_active{false};
bool g_last_vb_covered = true;
bool memory_last_bind_guest_covered() { return g_last_vb_covered; }
void note_mirror_off_cached_read() { noted++; }
bool cmd_fast_on() { return true; }
BufferRef gpu_buffer_bind(uint64_t addr, uint64_t, bool) {
    lookups++;
    return {pool_buffer, addr >= kVirtual ? virtual_at : addr & 0xffff};
}
VKAPI_ATTR void VKAPI_CALL vkCmdBindVertexBuffers2(VkCommandBuffer, uint32_t first, uint32_t count, const VkBuffer*,
    const VkDeviceSize* offsets, const VkDeviceSize*, const VkDeviceSize*) {
    binds++;
    for (uint32_t i = 0; i < count; i++) bound_offset[first + i] = offsets[i];
}
void draw_streams() {
    VkCommandBuffer cmd = VK_NULL_HANDLE;
    Bound& cb = bound_state;
    const NvnState& s = state;
/* BIND_VERTICES */
    CHECK(vertex_complete);
}

int main() {
    CHECK(vertex_bind_reuse(0x1000, 64, 3, 0, 0x1000, 64, 3, 0, 1));
    CHECK(!vertex_bind_reuse(0x1000, 64, 4, 0, 0x1000, 64, 3, 0, 1));
    CHECK(!vertex_bind_reuse(0x1000, 32, 3, 0, 0x1000, 64, 3, 0, 1));
    CHECK(!vertex_bind_reuse(0x2000, 64, 3, 0, 0x1000, 64, 3, 0, 1));
    CHECK(!vertex_bind_reuse(0x1000, 64, 3, 0, 0x1000, 64, 3, 0, 0));
    CHECK(!vertex_bind_reuse(0, 64, 3, 0, 0, 64, 3, 0, 1));
    // (a virtual pool's address, from 1 TB: kept while the host's mappings are the ones it was bound under; below 1 TB
    // they say nothing)
    CHECK(vertex_bind_reuse(kVirtual, 64, 3, 7, kVirtual, 64, 3, 7, 1));
    CHECK(!vertex_bind_reuse(kVirtual, 64, 3, 8, kVirtual, 64, 3, 7, 1));
    CHECK(vertex_bind_reuse(kVirtual - 0x1000, 64, 3, 8, kVirtual - 0x1000, 64, 3, 7, 1));

    // The draw's own block. Stream 0 in a virtual pool, stream 1 below 1 TB: both looked up and bound once
    state.vbuf[0] = {kVirtual + 0x4000, 256}, state.vstream[0].stride = 16;
    state.vbuf[1] = {0x12340, 256}, state.vstream[1].stride = 16;
    draw_streams();
    CHECK(lookups == 2 && binds == 1 && bound_offset[0] == 0x100 && bound_offset[1] == 0x2340);
    // Nothing mapped since: the set is the one bound (vertex_set_same), no lookup and no bind, draw after draw
    for (int i = 0; i < 3; i++) draw_streams();
    CHECK(lookups == 2 && binds == 1 && noted == 0);
    // The set forgotten (another pipeline's commands): each stream kept (vertex_bind_reuse), the virtual one too
    bound_state.vertex_set.on = false;
    draw_streams();
    CHECK(lookups == 2 && binds == 1 && noted == 2);
    // The game maps the virtual stream's pages elsewhere, the stamp the same: the set is not the one bound, the virtual
    // stream is looked up and bound where its pages are now, the one below 1 TB is kept
    vmap++, virtual_at = 0x900;
    draw_streams();
    CHECK(lookups == 3 && binds == 2 && bound_offset[0] == 0x900 && bound_offset[1] == 0x2340 && noted == 3);
    draw_streams();   // (and stays bound again from there)
    CHECK(lookups == 3 && binds == 2);
    // Mapped elsewhere again with the set forgotten: the stream's own question misses too
    vmap++, virtual_at = 0xA00, bound_state.vertex_set.on = false;
    draw_streams();
    CHECK(lookups == 4 && binds == 3 && bound_offset[0] == 0xA00);
    // A new stamp: everything looked up again, as before
    stamp++;
    draw_streams();
    CHECK(lookups == 6);
    // A set all below 1 TB: the host is not asked, and its mappings change nothing
    state.vbuf[0].address = 0x45680;
    draw_streams();
    CHECK(lookups == 7 && bound_offset[0] == 0x5680);
    const unsigned asked_before = asked, binds_before = binds;
    vmap++;
    draw_streams();
    bound_state.vertex_set.on = false;
    draw_streams();
    CHECK(asked == asked_before && lookups == 7 && binds == binds_before);
    // Uncovered chunk-padding vertex bind under mirrors-off fast: used for this draw, NEVER kept in kept_vb or vertex_set
    g_mirror_off_fast_active.store(true);
    g_last_vb_covered = false;
    state.vbuf[1] = {0x22340, 256};
    const unsigned l0 = lookups;
    draw_streams();
    CHECK(lookups == l0 + 1 && !kept_vb[1].ok && !bound_state.vertex_set.on);
    draw_streams();   // must look up stream 1 again (never cached across draws/recordings)
    CHECK(lookups == l0 + 2);
    g_last_vb_covered = true;
    g_mirror_off_fast_active.store(false);
    std::printf("PASS: a vertex stream stays bound until the pool's buffer or a virtual page's mapping changes\n");
}
'''

# (what, the draw's text, the broken text): the set, then the stream, asked with the mappings they were bound under taken
# for the ones now
MUST_FAIL = (
    ("keeps a set with a virtual stream across a mapping", "cb.vertex_set.stamp, cb.vertex_set.vmap, ", "cb.vertex_set.stamp, vmap, "),
    ("keeps a virtual stream across a mapping", "kept_vb[b].vmap, kept_vb[b].ok", "vmap, kept_vb[b].ok"),
)


def main():
    p = argparse.ArgumentParser(description=__doc__)
    p.add_argument("--cxx", default="g++")
    p.add_argument("--headers", type=Path, help="the Vulkan headers, where the compiler does not find them itself")
    a = p.parse_args()
    draw = (ROOT / "gpu" / "vk" / "vk_draw.cpp").read_text(encoding="utf-8")
    mem = (ROOT / "gpu" / "vk" / "vk_memory.cpp").read_text(encoding="utf-8")
    # (the functions run below are draw_key.h's, which vk_draw.cpp includes: they were cut out of vk_draw.cpp by their text)
    key = (ROOT / "gpu" / "vk" / "draw_key.h").read_text(encoding="utf-8")
    if '#include "draw_key.h"' not in draw:
        raise SystemExit("vk_draw.cpp does not include draw_key.h: what runs below is not what a draw runs")
    for fn in ("bool vertex_bind_reuse(",):
        if fn in draw or fn not in key:
            raise SystemExit("draw_key.h is not the one place that defines " + fn)
    streams = block(draw, "for (uint32_t b = 0; b < 16; b++)")
    ask = streams.index("vertex_bind_reuse(")
    look = streams.index("gpu_buffer_bind(")
    if ask > look:
        raise SystemExit("vertex streams look the pool up before checking the stream already bound")
    made = block(mem, "bool mirror_make(Pool& pool) {")
    on = made.index("p->mstate = Pool::MIRROR_ON;")
    if "pools_gen.fetch_add" not in made[on:on + 240]:
        raise SystemExit("a new mirror leaves a remembered vertex buffer pointing at guest memory")
    whole = block(draw, "void draw(VkCommandBuffer cmd, NvnState& s, const DrawArgs& d) {")
    start = whole.index("    uint64_t vaddr[16]{};")
    fixture = (FIXTURE.replace("/* LAST_VB */", block(draw, "struct LastVb {") + ";")
               .replace("/* VERTEX_SET */", block(draw, "struct VertexSet {") + ";")
               .replace("/* KEPT_VERTEX */", block(draw, "struct KeptVertex {") + ";")
               .replace("/* BIND_VERTICES */", whole[start:whole.index("    if (g_fine) fine_ns[FT_VERTEX]", start)]))
    with tempfile.TemporaryDirectory(prefix="vertex-bind-") as tmp:
        cpp = Path(tmp) / "fixture.cpp"
        exe = Path(tmp) / "fixture"
        build = [a.cxx, "-std=c++20", "-Wall", "-Wextra", "-Werror", "-I", str(ROOT / "gpu" / "vk"),
                 *(["-I", str(a.headers)] if a.headers else []), str(cpp), "-o", str(exe)]
        cpp.write_text(fixture, encoding="utf-8")
        subprocess.run(build, check=True)
        subprocess.run([str(exe)], check=True)
        # (the draw with one of its two questions answered without the host's mappings: the fixture must then fail)
        for name, old, new in MUST_FAIL:
            if fixture.count(old) != 1:
                raise SystemExit("the draw's vertex streams no longer have: " + old)
            cpp.write_text(fixture.replace(old, new), encoding="utf-8")
            subprocess.run(build, check=True)
            r = subprocess.run([str(exe)], capture_output=True, text=True)
            if r.returncode == 0:
                raise SystemExit("a draw that " + name + " passed")
            print("MUST_FAIL " + name + ": caught (" + (r.stderr.strip().splitlines() or ["exit %d" % r.returncode])[0] + ")")


if __name__ == "__main__":
    main()
