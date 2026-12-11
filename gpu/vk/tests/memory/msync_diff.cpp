// A slow PCIe link's mirror syncs by 256-byte blocks (RX_VK_SLOW_LINK, gpu/vk/msync_diff.h; no game, no GPU), run on made-up
// pages: a block's hash changes with any of its bytes and only its own; a page not known is sent whole, a known one only its
// changed blocks, neighbours as one region, nothing when none changed; a mirror given those regions over many syncs holds the
// source's bytes; the state's key and its forgetting. plan_page changes nothing and publish_page makes the page known, so a
// caller whose copies are refused (the commit limit) publishes nothing. A pool is diffed only where no store can reach its mirror
// unseen: none once a shader that stores through the guest page table is recorded (msync_diff_pool, cut), and its state is let go.
// At the commit limit the state's memory is optional: refused in a NewNothrow scope, never the new_handler's wait and stop.
// A process of its own: the check replaces operator new.
#define _CRT_SECURE_NO_WARNINGS
#include "self_run.h"
#include "std_all.h"
#include <atomic>
#include <chrono>
#include <cstdlib>
#include <new>
#include "gpu/vk/msync_diff.h"
#include "gpu/vk/astc_reuse.h"
namespace msync_diff = mkwvk::msync_diff;
using mkwvk::NewNothrow;
#define EXPECT(...) do { if (!(__VA_ARGS__)) { std::fprintf(stderr, "FAIL:%d %s\n", __LINE__, #__VA_ARGS__); std::fflush(stderr); std::_Exit(1); } } while (0)
// (the commit limit: an allocation of refuse_from bytes or more refused. The game's new_handler throws only in a NewNothrow
// scope; outside one it waits, then stops the game: a refusal there fails the check)
static size_t refuse_from = SIZE_MAX;
void* operator new(std::size_t n) {
    if (n >= refuse_from) {
        if (!mkwvk::t_new_nothrow) {
            std::fprintf(stderr, "FAIL: %zu bytes refused outside a NewNothrow scope: the game would stop\n", n);
            std::fflush(stderr);
            std::_Exit(1);
        }
        throw std::bad_alloc();
    }
    if (void* p = std::malloc(n ? n : 1)) return p;   // (as the C++ library's own new: its delete frees it)
    throw std::bad_alloc();
}
void operator delete(void* p) noexcept { std::free(p); }
void operator delete(void* p, std::size_t) noexcept { std::free(p); }

// ---- msync_diff_pool, cut from vk_memory.cpp ----
static bool slow_link = true;
static bool msync_diff_on() { return slow_link; }
struct Pool {
    uint64_t lo = 0x10000000, hi = 0x10000000 + 8 * 4096, mirror = 0xabc;
    bool gpu_written = false, gpu_only = false, shadow = false;
    msync_diff::State msd;
};
#include "cut/msd_pool.inc"

using namespace msync_diff;
using Regions = std::vector<std::pair<uint32_t, uint32_t>>;
static uint32_t sync(State& s, uint64_t page, const uint8_t* bytes, Regions& out) {
    uint64_t h[kBlocks];
    page_hashes(bytes, h);
    out.clear();
    return sync_page(s, page, h, [&](uint32_t at, uint32_t len) { out.push_back({at, len}); });
}
static uint64_t rnd = 88172645463325252ull;
static uint64_t next() { rnd ^= rnd << 13, rnd ^= rnd >> 7, rnd ^= rnd << 17; return rnd; }
static bool known_page(Pool& p) {   // (a page synced into the pool's state, then asked about)
    uint64_t h[msync_diff::kBlocks] = {1};
    msync_diff::sync_page(p.msd, p.lo / 4096, h, [](uint32_t, uint32_t) {});
    return p.msd.is_known(p.lo / 4096);
}
static void pool_rules() {
    EXPECT(!msd_hash_wanted(true));   // (no pool has synced by blocks yet: nothing to hash for)
    Pool w;
    w.gpu_written = true;
    EXPECT(!msync_diff_pool(w) && !msd_hash_wanted(true));   // (a pool that does not sync by blocks starts no hashing)
    {   // (the commit limit: a pool whose state is refused syncs whole, knows nothing, and starts no hashing)
        Pool r;
        refuse_from = 1;
        const bool by_blocks = msync_diff_pool(r);
        refuse_from = SIZE_MAX;
        EXPECT(!by_blocks && !r.msd.made_for(r.lo, r.hi, r.mirror) && r.msd.known.empty() && !msd_hash_wanted(true));
    }
    Pool p;
    EXPECT(msync_diff_pool(p) && p.msd.made_for(p.lo, p.hi, p.mirror));
    EXPECT(msd_hash_wanted(true) && !msd_hash_wanted(false));   // (a hash only where it costs nothing: the capture's cached or staged pages)
    slow_link = false;
    EXPECT(!msd_hash_wanted(true));
    slow_link = true;
    EXPECT(known_page(p) && msync_diff_pool(p) && p.msd.is_known(p.lo / 4096));   // (the same range and mirror keep what is known)
    p.hi += 4096;
    EXPECT(msync_diff_pool(p) && !p.msd.is_known(p.lo / 4096));   // (another range: nothing known)
    EXPECT(known_page(p));
    p.mirror = 0xabd;
    EXPECT(msync_diff_pool(p) && !p.msd.is_known(p.lo / 4096));   // (another mirror)
    EXPECT(known_page(p));
    p.lo += 4096;
    EXPECT(msync_diff_pool(p) && !p.msd.is_known(p.lo / 4096) && p.msd.first == p.lo / 4096);   // (another start)
    for (int why = 0; why < 4; why++) {   // (a pool the GPU writes by a binding or a guessed range, with a shadow, or without a mirror: never)
        Pool q;
        EXPECT(msync_diff_pool(q) && known_page(q));
        if (why == 0) q.gpu_written = true;
        if (why == 1) q.gpu_only = true;
        if (why == 2) q.shadow = true;
        if (why == 3) q.mirror = 0;
        EXPECT(!msync_diff_pool(q) && q.msd.known.empty() && !q.msd.made_for(q.lo, q.hi, 0xabc));   // (and what it knew let go)
    }
}
// (a shader that stores through the guest page table writes a mirror bound nowhere: no pool flag says so. The CPU then writes the
// block back to the bytes the last sync gave it; its hash matches, a sync by blocks skips it, and the mirror keeps the GPU's word)
static void untracked_store() {
    static uint8_t cpu[kPage], mirror[kPage];
    for (uint32_t i = 0; i < kPage; i++) cpu[i] = (uint8_t)next();
    for (int stores = 0; stores < 2; stores++) {   // (0: no such shader recorded, the hazard a diffed pool has; 1: one recorded)
        Pool p;
        p.lo = 0x10000000, p.hi = p.lo + kPage;
        if (stores) memory_note_global_stores();
        const uint64_t page = p.lo / kPage;
        uint64_t h[kBlocks];
        auto sync_now = [&] {   // (mirror_sync's page: by blocks where the pool is diffed, else whole)
            page_hashes(cpu, h);
            if (msync_diff_pool(p)) {
                sync_page(p.msd, page, h, [&](uint32_t at, uint32_t len) { std::memcpy(mirror + at, cpu + at, len); });
            } else {
                std::memcpy(mirror, cpu, kPage);
            }
        };
        sync_now();
        EXPECT(std::memcmp(mirror, cpu, kPage) == 0);
        mirror[3 * kBlock + 5] ^= 0x5a;   // (the GPU's store, through the table)
        sync_now();                        // (the CPU wrote block 3, then wrote its old bytes back: the page is dirty, nothing changed)
        const bool mirror_has_cpu_bytes = std::memcmp(mirror, cpu, kPage) == 0;
        EXPECT(mirror_has_cpu_bytes == (stores == 1));   // (diffed: the hazard; with the store noted: whole, as the CPU's)
        EXPECT(stores == 0 || (p.msd.known.empty() && !p.msd.made_for(p.lo, p.hi, p.mirror)));   // (its state let go)
    }
}
// (plan_page, publish_page: the copies recorded first, the hashes published after; a page whose copies could not be recorded
// stays as it was, and the next sync sends it whole)
static void plan_then_publish() {
    static uint8_t page[kPage], other[kPage];
    for (uint32_t i = 0; i < kPage; i++) page[i] = (uint8_t)next();
    const uint64_t lo = 0x10000000, first = lo / kPage;
    State s;
    s.reset(lo, lo + 4 * kPage, 0xabc);
    uint64_t h[kBlocks];
    page_hashes(page, h);
    Regions r;
    auto plan = [&](const uint64_t* now) {
        r.clear();
        return plan_page(s, first, now, [&](uint32_t at, uint32_t len) { r.push_back({at, len}); });
    };
    EXPECT(plan(h) == kPage && r == Regions{{0, kPage}} && !s.is_known(first));   // (planned, not published: unknown still)
    EXPECT(plan(h) == kPage && !s.is_known(first));
    publish_page(s, first, h);
    EXPECT(s.is_known(first) && plan(h) == 0 && r.empty());
    std::memcpy(other, page, kPage);
    for (uint32_t b = 0; b < kBlocks; b += 2) other[b * kBlock] ^= 1;   // (alternating blocks: eight regions, as the whole page is one)
    uint64_t h2[kBlocks];
    page_hashes(other, h2);
    EXPECT(plan(h2) == 8 * kBlock && r.size() == 8);
    EXPECT(plan(h2) == 8 * kBlock && r.size() == 8);   // (planned again: the same, the hashes not taken)
    s.forget_page(first);   // (a caller that could not record them)
    EXPECT(plan(h2) == kPage && r == Regions{{0, kPage}});
    publish_page(s, first + 99, h);   // (out of the range: nothing)
    EXPECT(!s.is_known(first + 99));
    State t;
    t.reset(lo, lo + 4 * kPage, 0xabc);
    refuse_from = (size_t)kChunkPages * kBlocks * sizeof(uint64_t);
    publish_page(t, first, h);   // (its chunk refused: unknown, no write)
    EXPECT(!t.is_known(first) && plan_page(t, first, h, [](uint32_t, uint32_t) {}) == kPage);
    refuse_from = SIZE_MAX;
}
static int run_case(const char* name) {
    const std::string c = name;
    if (c == "pool") pool_rules();
    else if (c == "untracked") untracked_store();
    else if (c == "plan") plan_then_publish();
    else {
        // ---- the header's rules (msync_diff.h) ----

        static uint8_t page[kPage], other[kPage];
        for (uint32_t i = 0; i < kPage; i++) page[i] = (uint8_t)next();
        uint64_t base[kBlocks], h[kBlocks];
        page_hashes(page, base);
        page_hashes(page, h);
        for (uint32_t b = 0; b < kBlocks; b++) EXPECT(base[b] == h[b] && base[b] == block_hash(page + b * kBlock));
        for (uint32_t b = 0; b + 1 < kBlocks; b++) EXPECT(base[b] != base[b + 1]);
        {   // (each bit of block 5 flipped: block 5's hash changes, no other block's)
            int bad = 0;
            for (uint32_t bit = 0; bit < kBlock * 8; bit++) {
                page[5 * kBlock + bit / 8] ^= (uint8_t)(1u << (bit % 8));
                page_hashes(page, h);
                for (uint32_t b = 0; b < kBlocks; b++) bad += b == 5 ? h[b] == base[b] : h[b] != base[b];
                page[5 * kBlock + bit / 8] ^= (uint8_t)(1u << (bit % 8));
            }
            EXPECT(bad == 0);
            static uint8_t zero[kBlock], one[kBlock];
            one[kBlock - 1] = 1;
            EXPECT(block_hash(zero) != block_hash(one));
            // (the published XXH64 of a 256-byte block, seed 0: astc_reuse.h's, whose known answers test_astc_reuse checks)
            EXPECT(block_hash(zero) == astc_reuse::xxh64(zero, kBlock, 0) && block_hash(one) == astc_reuse::xxh64(one, kBlock, 0));
            for (uint32_t b = 0; b < kBlocks; b++) EXPECT(block_hash(page + b * kBlock) == astc_reuse::xxh64(page + b * kBlock, kBlock, 0));
        }
        const uint64_t lo = 0x10000000, hi = lo + 4 * kPage, first = lo / kPage, mirror = 0xabc;
        State s;
        EXPECT(!s.made_for(lo, hi, mirror));
        s.reset(lo, hi, mirror);
        EXPECT(s.made_for(lo, hi, mirror) && !s.made_for(lo, hi, 0xabd) && !s.made_for(lo, hi + kPage, mirror) && !s.made_for(lo, hi, 0));
        EXPECT(s.pages() == 4 && !s.is_known(first));
        Regions r;
        EXPECT(sync(s, first, page, r) == kPage && r == Regions{{0, kPage}});   // (the first sync: whole)
        EXPECT(s.is_known(first) && !s.is_known(first + 1));
        EXPECT(sync(s, first, page, r) == 0 && r.empty());                     // (nothing changed: nothing sent)
        std::memcpy(other, page, kPage);
        other[3 * kBlock + 17] ^= 0x40;
        EXPECT(sync(s, first, other, r) == kBlock && r == Regions{{3 * kBlock, kBlock}});   // (one block)
        other[4 * kBlock] ^= 1, other[5 * kBlock + 255] ^= 1, other[9 * kBlock + 9] ^= 1;
        EXPECT(sync(s, first, other, r) == 3 * kBlock && (r == Regions{{4 * kBlock, 2 * kBlock}, {9 * kBlock, kBlock}}));   // (merged, and apart)
        other[0] ^= 1, other[kPage - 1] ^= 1;
        EXPECT(sync(s, first, other, r) == 2 * kBlock && (r == Regions{{0, kBlock}, {15 * kBlock, kBlock}}));   // (the page's ends)
        for (uint32_t b = 0; b < kBlocks; b++) other[b * kBlock + 1] ^= 0x80;
        EXPECT(sync(s, first, other, r) == kPage && r == Regions{{0, kPage}});   // (all of them: one region)
        s.forget_page(first);
        EXPECT(!s.is_known(first) && sync(s, first, other, r) == kPage && r == Regions{{0, kPage}});   // (forgotten: whole)
        for (uint64_t p = first; p < first + 4; p++) sync(s, p, page, r);
        s.forget(kPage - 1, 2);   // (the last byte of page 0 and the first of page 1)
        EXPECT(!s.is_known(first) && !s.is_known(first + 1) && s.is_known(first + 2) && s.is_known(first + 3));
        s.forget(2 * kPage, 1);
        EXPECT(!s.is_known(first + 2) && s.is_known(first + 3));
        s.forget(3 * kPage, 0);
        EXPECT(s.is_known(first + 3));
        EXPECT(sync(s, first + 4, page, r) == kPage && r == Regions{{0, kPage}} && !s.is_known(first + 4));   // (out of range: whole)
        EXPECT(sync(s, first - 1, page, r) == kPage && !s.is_known(first - 1));
        s.reset(lo, hi, 0xdef);   // (another mirror: nothing known)
        EXPECT(!s.is_known(first + 3) && sync(s, first + 3, page, r) == kPage);
        s.drop();
        EXPECT(!s.made_for(lo, hi, 0xdef) && !s.is_known(first + 3) && s.pages() == 0);
        {   // (a pool that starts within a page: its first page counts)
            State t;
            t.reset(lo + 100, lo + kPage + 1, mirror);
            EXPECT(t.pages() == 2 && t.first == first);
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
            EXPECT(wrong == 0);
            EXPECT(sent < 2000ull * kPage / 4);   // (most of each page left alone)
        }
        {   // (the hashes are kept by chunks, made at a page's first sync: a pool is not its whole size in zeros at the first one)
            State big;
            big.reset(lo, lo + 4096ull * kPage, mirror);   // (16 MB: eight chunks)
            size_t made = 0;
            for (const auto& c : big.chunk) made += c.size();
            EXPECT(big.chunk.size() == 8 && made == 0);
            Regions rr;
            EXPECT(sync(big, first + 3 * kChunkPages + 5, page, rr) == kPage);
            made = 0;
            for (const auto& c : big.chunk) made += c.size();
            EXPECT(made == (size_t)kChunkPages * kBlocks && big.is_known(first + 3 * kChunkPages + 5));   // (one chunk)
            EXPECT(sync(big, first + 3 * kChunkPages + 5, page, rr) == 0);   // (known in its chunk)
            EXPECT(sync(big, first + 7 * kChunkPages + 511, page, rr) == kPage);   // (the last page of the last chunk)
        }
        {   // (a capture's late slots lose their hashes; one past the end is no write past it)
            std::vector<uint8_t> ok = {1, 1, 1, 1, 1};
            drop_late(ok, {1, 4, 9});
            EXPECT((ok == std::vector<uint8_t>{1, 0, 1, 1, 0}));
            std::vector<uint8_t> none;
            drop_late(none, {0, 2});
            EXPECT(none.empty());
        }
        {   // (the commit limit: the state's memory is optional. A refused state is no state, a refused chunk sends its page whole)
            State t;
            refuse_from = 1;
            t.reset(lo, hi, mirror);
            refuse_from = SIZE_MAX;
            EXPECT(!t.made_for(lo, hi, mirror) && t.pages() == 0);
            t.reset(lo, hi, mirror);
            EXPECT(t.made_for(lo, hi, mirror));
            Regions rr;
            refuse_from = (size_t)kChunkPages * kBlocks * sizeof(uint64_t);
            EXPECT(sync(t, first, page, rr) == kPage && rr == Regions{{0, kPage}} && !t.is_known(first));
            refuse_from = SIZE_MAX;
            EXPECT(sync(t, first, page, rr) == kPage && t.is_known(first) && sync(t, first, page, rr) == 0);
        }
    }
    std::printf("PASS\n");
    return 0;
}

TEST_CASE("msync_diff.h's blocks, merges and fall-backs") {
    const SelfRun r = run_self("header");
    CAPTURE(r.out);
    CHECK(r.status == 0);
    CHECK(r.out.find("PASS") != std::string::npos);
}
TEST_CASE("msync_diff_pool: a pool is diffed only where nothing else writes its mirror") {
    const SelfRun r = run_self("pool");
    CAPTURE(r.out);
    CHECK(r.status == 0);
    CHECK(r.out.find("PASS") != std::string::npos);
}
TEST_CASE("a shader storing through the guest page table ends the syncs by blocks") {
    const SelfRun r = run_self("untracked");
    CAPTURE(r.out);
    CHECK(r.status == 0);
    CHECK(r.out.find("PASS") != std::string::npos);
}
TEST_CASE("a page is published only after its regions are recorded") {
    const SelfRun r = run_self("plan");
    CAPTURE(r.out);
    CHECK(r.status == 0);
    CHECK(r.out.find("PASS") != std::string::npos);
}
LS_SELF_MAIN(run_case)
