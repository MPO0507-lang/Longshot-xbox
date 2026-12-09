"""A slow PCIe link's mirror syncs by 256-byte blocks (gpu/vk/msync_diff.h; no game, no GPU), compiled and run on made-up
pages, and the source that uses them in vk_memory.cpp.

The rules: a block's hash changes with any of its bytes and only its own; a page not known is sent whole, a known one only
its changed blocks, neighbouring ones as one region, nothing when none changed; a mirror given those regions over many
syncs holds the source's bytes; the state's key (the pool's range and mirror) and its forgetting (a page, a range, all).
The source: only pools the GPU never writes and with no shadow are diffed, the hashes are made in the capture's copy and
its late pages' taken out, a page without hashes or partly in the pool goes whole, and every other writer of a mirror
(a live sync, a page kept for the GPU, the readback refresh, a sparse fill, a mirror made or given back) forgets.
A page synced before and unchanged records no copy (vkCmdCopyBuffer with no region is invalid), with the compute pass off,
refusing or taking the runs. The block hash is XXH64's (astc_reuse.h's, seed 0). At the commit limit the state's memory is
optional: refused in a NewNothrow scope, the pool or the page syncs whole, never the new_handler's wait and stop.

    python -I -B tests/test_msync_diff.py [--cxx g++]
"""
import argparse
import subprocess
import sys
import tempfile
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent))   # (python -I leaves the check's own folder off the path)
from srccut import between, block   # noqa: E402

RUN_ALL_ARGS = ["--cxx", "{cxx}"]

ROOT = Path(__file__).resolve().parents[1]
VK = ROOT / "gpu" / "vk"

# (the commit limit: an allocation of refuse_from bytes or more refused. The game's new_handler throws only in a NewNothrow
# scope, vk_new.h; outside one it waits, then stops the game: a refusal there fails the check)
REFUSE = r"""
#include <cstdlib>
#include <new>
#include "vk_new.h"
static size_t refuse_from = SIZE_MAX;
void* operator new(std::size_t n) {
    if (n >= refuse_from) {
        if (!mkwvk::t_new_nothrow) {
            std::printf("FAIL: %zu bytes refused outside a NewNothrow scope: the game would stop\n", n);
            std::fflush(stdout);
            std::_Exit(1);
        }
        throw std::bad_alloc();
    }
    if (void* p = std::malloc(n ? n : 1)) return p;   // (as the C++ library's own new: its delete frees it)
    throw std::bad_alloc();
}
"""

PROGRAM = r"""
#include <cstdio>
#include "msync_diff.h"
#include "astc_reuse.h"
#include <utility>
#include <vector>
@REFUSE@
using namespace mkwvk::msync_diff;
static int failures = 0;
#define CHECK(...) do { if (!(__VA_ARGS__)) { std::printf("FAIL: %s (line %d)\n", #__VA_ARGS__, __LINE__); failures++; } } while (0)
using Regions = std::vector<std::pair<uint32_t, uint32_t>>;
static uint32_t sync(State& s, uint64_t page, const uint8_t* bytes, Regions& out) {
    uint64_t h[kBlocks];
    page_hashes(bytes, h);
    out.clear();
    return sync_page(s, page, h, [&](uint32_t at, uint32_t len) { out.push_back({at, len}); });
}
static uint64_t rnd = 88172645463325252ull;
static uint64_t next() { rnd ^= rnd << 13, rnd ^= rnd >> 7, rnd ^= rnd << 17; return rnd; }
int main() {
    static uint8_t page[kPage], other[kPage];
    for (uint32_t i = 0; i < kPage; i++) page[i] = (uint8_t)next();
    uint64_t base[kBlocks], h[kBlocks];
    page_hashes(page, base);
    page_hashes(page, h);
    for (uint32_t b = 0; b < kBlocks; b++) CHECK(base[b] == h[b] && base[b] == block_hash(page + b * kBlock));
    for (uint32_t b = 0; b + 1 < kBlocks; b++) CHECK(base[b] != base[b + 1]);
    {   // (each bit of block 5 flipped: block 5's hash changes, no other block's)
        int bad = 0;
        for (uint32_t bit = 0; bit < kBlock * 8; bit++) {
            page[5 * kBlock + bit / 8] ^= (uint8_t)(1u << (bit % 8));
            page_hashes(page, h);
            for (uint32_t b = 0; b < kBlocks; b++) bad += b == 5 ? h[b] == base[b] : h[b] != base[b];
            page[5 * kBlock + bit / 8] ^= (uint8_t)(1u << (bit % 8));
        }
        CHECK(bad == 0);
        static uint8_t zero[kBlock], one[kBlock];
        one[kBlock - 1] = 1;
        CHECK(block_hash(zero) != block_hash(one));
        // (the published XXH64 of a 256-byte block, seed 0: astc_reuse.h's, whose known answers test_astc_reuse checks)
        CHECK(block_hash(zero) == astc_reuse::xxh64(zero, kBlock, 0) && block_hash(one) == astc_reuse::xxh64(one, kBlock, 0));
        for (uint32_t b = 0; b < kBlocks; b++) CHECK(block_hash(page + b * kBlock) == astc_reuse::xxh64(page + b * kBlock, kBlock, 0));
    }
    const uint64_t lo = 0x10000000, hi = lo + 4 * kPage, first = lo / kPage, mirror = 0xabc;
    State s;
    CHECK(!s.made_for(lo, hi, mirror));
    s.reset(lo, hi, mirror);
    CHECK(s.made_for(lo, hi, mirror) && !s.made_for(lo, hi, 0xabd) && !s.made_for(lo, hi + kPage, mirror) && !s.made_for(lo, hi, 0));
    CHECK(s.pages() == 4 && !s.is_known(first));
    Regions r;
    CHECK(sync(s, first, page, r) == kPage && r == Regions{{0, kPage}});   // (the first sync: whole)
    CHECK(s.is_known(first) && !s.is_known(first + 1));
    CHECK(sync(s, first, page, r) == 0 && r.empty());                     // (nothing changed: nothing sent)
    std::memcpy(other, page, kPage);
    other[3 * kBlock + 17] ^= 0x40;
    CHECK(sync(s, first, other, r) == kBlock && r == Regions{{3 * kBlock, kBlock}});   // (one block)
    other[4 * kBlock] ^= 1, other[5 * kBlock + 255] ^= 1, other[9 * kBlock + 9] ^= 1;
    CHECK(sync(s, first, other, r) == 3 * kBlock && (r == Regions{{4 * kBlock, 2 * kBlock}, {9 * kBlock, kBlock}}));   // (merged, and apart)
    other[0] ^= 1, other[kPage - 1] ^= 1;
    CHECK(sync(s, first, other, r) == 2 * kBlock && (r == Regions{{0, kBlock}, {15 * kBlock, kBlock}}));   // (the page's ends)
    for (uint32_t b = 0; b < kBlocks; b++) other[b * kBlock + 1] ^= 0x80;
    CHECK(sync(s, first, other, r) == kPage && r == Regions{{0, kPage}});   // (all of them: one region)
    s.forget_page(first);
    CHECK(!s.is_known(first) && sync(s, first, other, r) == kPage && r == Regions{{0, kPage}});   // (forgotten: whole)
    for (uint64_t p = first; p < first + 4; p++) sync(s, p, page, r);
    s.forget(kPage - 1, 2);   // (the last byte of page 0 and the first of page 1)
    CHECK(!s.is_known(first) && !s.is_known(first + 1) && s.is_known(first + 2) && s.is_known(first + 3));
    s.forget(2 * kPage, 1);
    CHECK(!s.is_known(first + 2) && s.is_known(first + 3));
    s.forget(3 * kPage, 0);
    CHECK(s.is_known(first + 3));
    CHECK(sync(s, first + 4, page, r) == kPage && r == Regions{{0, kPage}} && !s.is_known(first + 4));   // (out of range: whole)
    CHECK(sync(s, first - 1, page, r) == kPage && !s.is_known(first - 1));
    s.reset(lo, hi, 0xdef);   // (another mirror: nothing known)
    CHECK(!s.is_known(first + 3) && sync(s, first + 3, page, r) == kPage);
    s.drop();
    CHECK(!s.made_for(lo, hi, 0xdef) && !s.is_known(first + 3) && s.pages() == 0);
    {   // (a pool that starts within a page: its first page counts)
        State t;
        t.reset(lo + 100, lo + kPage + 1, mirror);
        CHECK(t.pages() == 2 && t.first == first);
    }
    {   // (many syncs of random edits: the mirror given only the regions sent holds the page's bytes each time)
        State m;
        m.reset(lo, lo + kPage, mirror);
        static uint8_t src[kPage], dst[kPage];
        for (uint32_t i = 0; i < kPage; i++) src[i] = (uint8_t)next(), dst[i] = (uint8_t)~src[i];
        int wrong = 0;
        uint64_t sent = 0;
        for (int round = 0; round < 2000; round++) {
            const int edits = (int)(next() % 5);
            for (int k = 0; k < edits; k++) src[next() % kPage] = (uint8_t)next();
            if (next() % 97 == 0) m.forget_page(first);
            uint64_t hh[kBlocks];
            page_hashes(src, hh);
            sent += sync_page(m, first, hh, [&](uint32_t at, uint32_t len) { std::memcpy(dst + at, src + at, len); });
            wrong += std::memcmp(src, dst, kPage) != 0;
        }
        CHECK(wrong == 0);
        CHECK(sent < 2000ull * kPage / 4);   // (most of each page left alone)
    }
    {   // (the hashes are kept by chunks, made at a page's first sync: a pool is not its whole size in zeros at the first one)
        State big;
        big.reset(lo, lo + 4096ull * kPage, mirror);   // (16 MB: eight chunks)
        size_t made = 0;
        for (const auto& c : big.chunk) made += c.size();
        CHECK(big.chunk.size() == 8 && made == 0);
        Regions rr;
        CHECK(sync(big, first + 3 * kChunkPages + 5, page, rr) == kPage);
        made = 0;
        for (const auto& c : big.chunk) made += c.size();
        CHECK(made == (size_t)kChunkPages * kBlocks && big.is_known(first + 3 * kChunkPages + 5));   // (one chunk)
        CHECK(sync(big, first + 3 * kChunkPages + 5, page, rr) == 0);   // (known in its chunk)
        CHECK(sync(big, first + 7 * kChunkPages + 511, page, rr) == kPage);   // (the last page of the last chunk)
    }
    {   // (a capture's late slots lose their hashes; one past the end is no write past it)
        std::vector<uint8_t> ok = {1, 1, 1, 1, 1};
        drop_late(ok, {1, 4, 9});
        CHECK((ok == std::vector<uint8_t>{1, 0, 1, 1, 0}));
        std::vector<uint8_t> none;
        drop_late(none, {0, 2});
        CHECK(none.empty());
    }
    {   // (the commit limit: the state's memory is optional. A refused state is no state, a refused chunk sends its page whole)
        State t;
        refuse_from = 1;
        t.reset(lo, hi, mirror);
        refuse_from = SIZE_MAX;
        CHECK(!t.made_for(lo, hi, mirror) && t.pages() == 0);
        t.reset(lo, hi, mirror);
        CHECK(t.made_for(lo, hi, mirror));
        Regions rr;
        refuse_from = (size_t)kChunkPages * kBlocks * sizeof(uint64_t);
        CHECK(sync(t, first, page, rr) == kPage && rr == Regions{{0, kPage}} && !t.is_known(first));
        refuse_from = SIZE_MAX;
        CHECK(sync(t, first, page, rr) == kPage && t.is_known(first) && sync(t, first, page, rr) == 0);
    }
    if (failures) return 1;
    std::printf("ok\n");
    return 0;
}
"""


POOL_PROGRAM = r"""
#include <atomic>
#include <chrono>
#include <cstdio>
#include "msync_diff.h"
@REFUSE@
namespace msync_diff = mkwvk::msync_diff;
using mkwvk::NewNothrow;
static int failures = 0;
#define CHECK(...) do { if (!(__VA_ARGS__)) { std::printf("FAIL: %s (line %d)\n", #__VA_ARGS__, __LINE__); failures++; } } while (0)
static bool slow_link = true;
static bool msync_diff_on() { return slow_link; }
struct Pool {
    uint64_t lo = 0x10000000, hi = 0x10000000 + 8 * 4096, mirror = 0xabc;
    bool gpu_written = false, gpu_only = false, shadow = false;
    msync_diff::State msd;
};
@CUT@
static bool known_page(Pool& p) {   // (a page synced into the pool's state, then asked about)
    uint64_t h[msync_diff::kBlocks] = {1};
    msync_diff::sync_page(p.msd, p.lo / 4096, h, [](uint32_t, uint32_t) {});
    return p.msd.is_known(p.lo / 4096);
}
int main() {
    CHECK(!msd_hash_wanted(true));   // (no pool has synced by blocks yet: nothing to hash for)
    Pool w;
    w.gpu_written = true;
    CHECK(!msync_diff_pool(w) && !msd_hash_wanted(true));   // (a pool that does not sync by blocks starts no hashing)
    {   // (the commit limit: a pool whose state is refused syncs whole, knows nothing, and starts no hashing)
        Pool r;
        refuse_from = 1;
        const bool by_blocks = msync_diff_pool(r);
        refuse_from = SIZE_MAX;
        CHECK(!by_blocks && !r.msd.made_for(r.lo, r.hi, r.mirror) && r.msd.known.empty() && !msd_hash_wanted(true));
    }
    Pool p;
    CHECK(msync_diff_pool(p) && p.msd.made_for(p.lo, p.hi, p.mirror));
    CHECK(msd_hash_wanted(true) && !msd_hash_wanted(false));   // (a hash only where it costs nothing: the capture's cached or staged pages)
    slow_link = false;
    CHECK(!msd_hash_wanted(true));
    slow_link = true;
    CHECK(known_page(p) && msync_diff_pool(p) && p.msd.is_known(p.lo / 4096));   // (the same range and mirror keep what is known)
    p.hi += 4096;
    CHECK(msync_diff_pool(p) && !p.msd.is_known(p.lo / 4096));   // (another range: nothing known)
    CHECK(known_page(p));
    p.mirror = 0xabd;
    CHECK(msync_diff_pool(p) && !p.msd.is_known(p.lo / 4096));   // (another mirror)
    CHECK(known_page(p));
    p.lo += 4096;
    CHECK(msync_diff_pool(p) && !p.msd.is_known(p.lo / 4096) && p.msd.first == p.lo / 4096);   // (another start)
    for (int why = 0; why < 4; why++) {   // (a pool the GPU writes by a binding or a guessed range, with a shadow, or without a mirror: never)
        Pool q;
        CHECK(msync_diff_pool(q) && known_page(q));
        if (why == 0) q.gpu_written = true;
        if (why == 1) q.gpu_only = true;
        if (why == 2) q.shadow = true;
        if (why == 3) q.mirror = 0;
        CHECK(!msync_diff_pool(q) && q.msd.known.empty() && !q.msd.made_for(q.lo, q.hi, 0xabc));   // (and what it knew let go)
    }
    if (failures) return 1;
    std::printf("ok\n");
    return 0;
}
"""


# (mirror_sync's captured page synced by its blocks, and its loop that records the capture buffers' copies, cut from
# vk_memory.cpp: an unchanged page records no copy at all, whether the compute pass takes the runs, refuses them or is off.
# vkCmdCopyBuffer with no region is invalid Vulkan)
EMIT_PROGRAM = r"""
#include <cstdio>
#include <map>
#include <utility>
#include <vector>
#include "msync_diff.h"
namespace msync_diff = mkwvk::msync_diff;
static int failures = 0;
#define CHECK(...) do { if (!(__VA_ARGS__)) { std::printf("FAIL: %s (line %d)\n", #__VA_ARGS__, __LINE__); failures++; } } while (0)
typedef struct VkBuffer_T* VkBuffer;
typedef struct VkCommandBuffer_T* VkCommandBuffer;
struct VkBufferCopy { uint64_t srcOffset, dstOffset, size; };
struct Pool {
    uint64_t lo = 0x10000000, hi = 0x10000000 + 4 * 4096;
    VkBuffer mirror = (VkBuffer)0x30;
    bool shadow = false;
    msync_diff::State msd;
};
struct MsdCheck { uint64_t page; const uint8_t* src; };
struct CapBufStub { VkBuffer buffer; void* map; };
struct CapEntryStub { uint32_t slot; };
static int calls = 0, empty_calls = 0, adds = 0;
static uint64_t copied = 0;
static bool pass_on = false, pass_takes = false;
static bool msync_pass_on() { return pass_on; }
// (msync_pass_add's first test, as vk_memory.cpp has it: an empty list is refused, and the caller records the copies)
static bool msync_pass_add(Pool&, VkBuffer, const std::vector<VkBufferCopy>& rs) {
    if (rs.empty() || !pass_takes) return false;
    adds++;
    return true;
}
static VkCommandBuffer upload_command_buffer() { return nullptr; }
struct GprofSpan { GprofSpan(VkCommandBuffer, const char*) {} int items = 0; uint64_t bytes = 0; };
static void shadow_sync_copy(VkCommandBuffer, VkBuffer, Pool&, const std::vector<VkBufferCopy>&) {}
static void vkCmdCopyBuffer(VkCommandBuffer, VkBuffer, VkBuffer, uint32_t n, const VkBufferCopy* r) {
    calls++, empty_calls += n == 0;
    for (uint32_t i = 0; i < n; i++) copied += r[i].size;
}
static bool mem_check_on() { return false; }
static int64_t st_sync_bytes = 0, st_sync_copies = 0;
@CUT@
using Runs = std::map<VkBuffer, std::vector<VkBufferCopy>>;
static void sync_page_by_blocks(Pool& p, uint64_t page, const uint64_t* now, Runs& cap_runs) {
    std::vector<MsdCheck> checks;
    std::pair<const uint64_t, CapBufStub> entry{1, {(VkBuffer)0x20, nullptr}};
    auto* b = &entry;
    const CapEntryStub e{3};
    const uint64_t ga = page << 12;
    @NOW@
}
static void record(Pool& p, const Runs& cap_runs) {
    @LOOP@
}
int main() {
    static uint8_t bytes[4096];
    for (uint32_t i = 0; i < 4096; i++) bytes[i] = (uint8_t)(i * 7 + 1);
    uint64_t h[msync_diff::kBlocks];
    for (int mode = 0; mode < 3; mode++) {   // (0: the pass off, 1: on but refusing the runs, 2: on and taking them)
        pass_on = mode > 0, pass_takes = mode == 2;
        Pool p;
        p.msd.reset(p.lo, p.hi, 0x30);
        const uint64_t page = p.lo >> 12;
        msync_diff::page_hashes(bytes, h);
        calls = empty_calls = adds = 0, copied = 0;
        {
            Runs runs;
            sync_page_by_blocks(p, page, h, runs);
            record(p, runs);
        }
        CHECK(empty_calls == 0 && (mode == 2 ? adds == 1 && calls == 0 : calls == 1 && copied == 4096));   // (the first: whole)
        calls = empty_calls = adds = 0, copied = 0;
        {
            Runs runs;
            sync_page_by_blocks(p, page, h, runs);   // (synced before, unchanged)
            record(p, runs);
        }
        CHECK(calls == 0 && empty_calls == 0 && adds == 0);
        bytes[5 * 256 + 3] ^= 1;
        msync_diff::page_hashes(bytes, h);
        calls = empty_calls = adds = 0, copied = 0;
        {
            Runs runs;
            sync_page_by_blocks(p, page, h, runs);
            record(p, runs);
        }
        CHECK(empty_calls == 0 && (mode == 2 ? adds == 1 && calls == 0 : calls == 1 && copied == 256));   // (one block)
    }
    CHECK(st_sync_copies == 6 && st_sync_bytes == 3 * (4096 + 256));   // (the loop's counters: two copies in each mode)
    if (failures) return 1;
    std::printf("ok\n");
    return 0;
}
"""


def need(where, text, needles):
    for needle in needles:
        if needle not in text:
            raise SystemExit("FAIL: %s no longer has: %s" % (where, needle))


def check_source():
    mem = (VK / "vk_memory.cpp").read_text(encoding="utf-8")
    need("vk_memory.cpp", mem, ['#include "msync_diff.h"'])
    need("msync_diff_on", block(mem, "bool msync_diff_on() {"), ['env_on("RX_VK_SLOW_LINK")'])
    need("msync_diff_pool", block(mem, "bool msync_diff_pool(Pool& p) {"), [
        "!p.gpu_written", "!p.gpu_only", "!p.shadow", "p.msd.made_for(p.lo, p.hi, (uint64_t)p.mirror)",
        "p.msd.reset(p.lo, p.hi, (uint64_t)p.mirror)", "p.msd.drop()"])
    need("copy_part", block(mem, "void copy_part(const CopyPart& w) {"), [
        "msync_diff::page_hashes(src, w.bh + (uint64_t)q * msync_diff::kBlocks);", "w.bh_ok[q] = 1;"])
    make = block(mem, "std::unique_ptr<Capture> capture_make() {")
    need("capture_make", make, ["c->bh_ok.clear();", "bh_put(std::exchange(c->bh, {}));",
                                "Capture* const hashed = msd_hash_wanted(c->buf_cached || !c->sidx.empty()) ? c.get() : nullptr;",
                                "if (hashed) bh_get(c->bh);"])
    if make.count("bh_get(") != 1:
        raise SystemExit("FAIL: capture_make: a capture that hashes nothing takes a recycled hash vector")
    take = block(mem, "bool take_capture(std::unique_ptr<Capture> c, uint64_t value, uint64_t completed) {")
    need("take_capture", take, ["if (bh_keep(b.bh, c->bh, c->bh_ok.size())) b.bh_ok = std::move(c->bh_ok),",
                                "msync_diff::drop_late(b.bh_ok, c->late);", "cap_bufs.emplace(g, std::move(b));"])
    if not take.index("cap_bytes += b.size;") < take.index("cap_bufs.emplace(g, std::move(b));"):
        raise SystemExit("FAIL: take_capture: the kept buffer's size is read after it is moved into cap_bufs")
    sync = block(mem, "void mirror_sync(Pool& p) {")
    need("mirror_sync", sync, [
        "const bool by_blocks = msync_diff_pool(p);",
        "by_blocks && gb - ga == 4096 ? b->second.hashes(e.slot) : nullptr",
        "msync_diff::sync_page(p.msd, page, now,",
        "append_capture_copy(cap_runs[b->second.buffer], {(uint64_t)e.slot * 4096 + at, ga - p.lo + at, len});",
        "msd_check_after(p, checks);"])
    if sync.count("if (by_blocks) p.msd.forget_page(page)") != 3:
        raise SystemExit("FAIL: mirror_sync: a page kept for the GPU, one without hashes and a live one must each be forgotten")
    if not sync.index("msync_pass_flush();") < sync.index("msd_check_after(p, checks);"):
        raise SystemExit("FAIL: mirror_sync: the check reads the mirror back before the sync's own pass is recorded")
    # (the readback refresh's forgets, one a copy into a mirror, are run by test_rb_refresh_plan.py)
    need("memory_rb_refresh", block(mem, "bool memory_rb_refresh(VkCommandBuffer up) {"), ["pp->msd.forget(r.dstOffset, r.size);"])
    need("sparse_grow_all", block(mem, "void sparse_grow_all(const std::vector<Pool*>& pools) {"),
         ["for (const VkBufferCopy& c : fill) shadow_forget(p, c.dstOffset, c.size), p.msd.forget(c.dstOffset, c.size);"])
    give = block(mem, "void mirror_free(Pool& p) {")
    if not give.index("p.msd.drop();") < give.index("p.mirror = VK_NULL_HANDLE"):
        raise SystemExit("FAIL: mirror_free: the state is not let go with the mirror")
    if mem.count("p->msd.drop();   // (a new mirror") != 1:
        raise SystemExit("FAIL: mirror_make: a new mirror does not start with nothing known")
    resolve = block(mem, "void mem_check_probes_resolve() {")
    need("mem_check_probes_resolve", resolve, ["if (pr.after)", "st_msd.stale++", "st_msd.same++"])
    replay = (VK / "vk_replay.cpp").read_text(encoding="utf-8")
    need("vk_replay.cpp", replay, ["msync_diff_report(120.0);"])


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--cxx", default="g++")
    args = parser.parse_args()
    check_source()
    mem = (VK / "vk_memory.cpp").read_text(encoding="utf-8")
    cut = "\n".join([between(mem, "std::atomic<int64_t> msd_diffable_ms", ";") + ";", block(mem, "int64_t msd_now_ms() {"),
                     block(mem, "bool msd_hash_wanted(bool hash_source) {"), block(mem, "bool msync_diff_pool(Pool& p) {")])
    sync = block(mem, "void mirror_sync(Pool& p) {")
    emit = (EMIT_PROGRAM
            .replace("@CUT@", "\n".join([block(mem, "void append_capture_copy("),
                                         between(mem, "struct MsdStats {", "} st_msd;") + "} st_msd;"]))
            .replace("@NOW@", between(sync, "if (now) {", "} else {") + "}")
            .replace("@LOOP@", block(sync, "for (const auto& [buf, rs] : cap_runs) {")))
    with tempfile.TemporaryDirectory() as tmp:
        for name, text, what in (("msync_diff_emit_test", emit, "mirror_sync's copies of a page synced by its blocks"),
                                 ("msync_diff_pool_test", POOL_PROGRAM.replace("@CUT@", cut).replace("@REFUSE@", REFUSE),
                                  "msync_diff_pool's rules")):
            src = Path(tmp) / (name + ".cpp")
            exe = Path(tmp) / (name + ".exe")
            src.write_text(text, encoding="utf-8")
            subprocess.run([args.cxx, "-std=c++20", "-Wall", "-Wextra", "-Werror", "-I", str(VK), str(src), "-o", str(exe)], check=True)
            out = subprocess.run([str(exe)], capture_output=True, text=True)
            print(out.stdout, end="")
            if out.returncode:
                raise SystemExit("FAIL: " + what)
        src = Path(tmp) / "msync_diff_test.cpp"
        exe = Path(tmp) / "msync_diff_test.exe"
        src.write_text(PROGRAM.replace("@REFUSE@", REFUSE), encoding="utf-8")
        subprocess.run([args.cxx, "-std=c++20", "-Wall", "-Wextra", "-Werror", "-I", str(VK), str(src), "-o", str(exe)], check=True)
        out = subprocess.run([str(exe)], capture_output=True, text=True)
        print(out.stdout, end="")
        if out.returncode:
            raise SystemExit("FAIL: msync_diff.h's rules")
    print("ok: msync_diff.h's blocks, merges and fall-backs, and the syncs that use them only where nothing else writes the mirror")


if __name__ == "__main__":
    main()
