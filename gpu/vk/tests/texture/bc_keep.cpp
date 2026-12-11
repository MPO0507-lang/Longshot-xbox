// bc_keep (gpu/vk/bc_keep.h): the cap, a BC level's bytes, and the kept copies (found by blocks and shape, least recently
// used out first); vk_texture.cpp's keep_give_back, keep_frame and keep_value, cut out (cuts.toml) with stand-ins; and the
// wiring of the Texture RAM cache in vk_texture.cpp.
#include "check.h"
#include "gpu/vk/bc_keep.h"
#include "source_text.h"

#include <atomic>
#include <cstdio>
#include <mutex>
#include <vector>

#define expect(ok, what) CHECK_MESSAGE((ok), (what))

namespace give_back {   // (keep_give_back's, keep_frame's and keep_value's world: the kept copies, keep_cap counting its calls)
typedef void* VkBuffer;
typedef void* VmaAllocation;
typedef void* VmaPool;
#define VK_NULL_HANDLE nullptr
struct KeptBc {
    int id = 0;
    VkBuffer buffer = nullptr;
    VmaAllocation allocation = nullptr;
    uint64_t value = 0, stored = 0;
};
std::mutex keep_mu;
bc_keep::Kept<KeptBc> kept_bc;
std::vector<KeptBc> keep_dead;
std::atomic<bool> keep_gone{false};
std::atomic<int64_t> keep_gone_at{0}, st_kept_dropped_submit{0};
std::atomic<uint64_t> keep_completed{0}, keep_pool_bytes{0};
std::atomic<VmaPool> keep_pool{nullptr};
int cap_asked = 0, destroyed = 0, pools_destroyed = 0;
uint64_t rec_value = 0, retirement = 0, submits_dropped = 0;
uint64_t keep_cap() {
    cap_asked++;
    return keep_gone ? 0 : 256ull << 20;
}
uint64_t vk_retirement_value() { return retirement; }
uint64_t vk_submits_dropped() { return submits_dropped; }
int64_t steady_ns() { return 1; }
void destroy_buffer(VkBuffer, VmaAllocation) { destroyed++; }
void destroy_cached_pool(VmaPool) { pools_destroyed++; }
void logf(const char*, ...) {}
#include "cut/bc_keep_value.inc"
#include "cut/bc_keep_give_back.inc"
#include "cut/bc_keep_frame.inc"
} // namespace give_back

TEST_CASE("the kept BC images: the cap, the copies and the memory given back") {
    constexpr uint64_t MB = 1ull << 20, GB = 1ull << 30;
    // (the copies' cap, by the Texture RAM cache setting: 0 Auto, 1 Max, 2 Off; Auto by the RAM in whole GB, HumanBean's scale
    // in #3183, never over a quarter of the memory available, none on an integrated GPU. The scale is the memory taken: the
    // pool's spare block comes out of it, the review of #3183's L5)
    expect(bc_keep::cap_bytes(0, false, 8 * GB, 0) == 0, "Auto, 8 GB of RAM: none");
    expect(bc_keep::cap_bytes(0, false, 11 * GB, 0) == 0, "Auto, 11 GB of RAM: none");
    expect(bc_keep::cap_bytes(0, false, 12 * GB, 0) == 192 * MB, "Auto, 12 GB of RAM: 256 MB taken, 192 of copies");
    expect(bc_keep::cap_bytes(0, false, 16 * GB - 300 * MB, 0) == 448 * MB, "Auto, a 16 GB PC that reports a little under: 512 MB taken");
    expect(bc_keep::cap_bytes(0, false, 15832 * MB, 0) == 448 * MB, "Auto, a 16 GB laptop that reports 15832 MB: 512 MB taken");
    expect(bc_keep::cap_bytes(0, false, 12 * GB + MB, 0) == 256 * MB, "Auto, a little over 12 GB: counted as 13, 320 MB taken");
    expect(bc_keep::cap_bytes(0, false, 24 * GB, 0) == 960 * MB, "Auto, 24 GB of RAM: 1 GB taken");
    expect(bc_keep::cap_bytes(0, false, 64 * GB, 0) == 960 * MB, "Auto, 64 GB of RAM: 1 GB taken");
    expect(bc_keep::cap_bytes(0, false, 0, 0) == 0, "Auto, RAM unknown: none");
    expect(bc_keep::cap_bytes(0, true, 32 * GB, 0) == 0, "Auto on an integrated GPU: none");
    expect(bc_keep::cap_bytes(0, false, 32 * GB, 2 * GB) == 448 * MB, "Auto, 2 GB available: a quarter of it taken");
    expect(bc_keep::cap_bytes(0, false, 32 * GB, 600 * MB) == 86 * MB, "Auto, 600 MB available: 150 MB taken at most");
    expect(bc_keep::cap_bytes(0, false, 32 * GB, 500 * MB) == 0, "Auto, 500 MB available: 125 MB, under a block of copies once its spare is out");
    expect(bc_keep::cap_bytes(0, false, 32 * GB, 200 * MB) == 0, "Auto, 200 MB available: under one 64 MB block of copies, none");
    expect(bc_keep::cap_bytes(1, false, 8 * GB, 200 * MB) == 960 * MB, "Max: 1 GB taken whatever the PC");
    expect(bc_keep::cap_bytes(1, true, 32 * GB, 0) == 960 * MB, "Max even on an integrated GPU");
    expect(bc_keep::cap_bytes(2, false, 32 * GB, 0) == 0, "Off: none");
    // (what the pool asks for, the spare block in it, never over the limit the setting gives)
    expect(bc_keep::pool_blocks(bc_keep::cap_bytes(1, false, 32 * GB, 0), 64 * MB) * 64 * MB == 1024 * MB, "Max: 16 blocks, 1 GB");
    expect(bc_keep::pool_blocks(bc_keep::cap_bytes(0, false, 16 * GB, 0), 64 * MB) * 64 * MB == 512 * MB, "Auto at 16 GB: 512 MB");
    expect(bc_keep::pool_blocks(bc_keep::cap_bytes(0, false, 12 * GB, 0), 64 * MB) * 64 * MB == 256 * MB, "Auto at 12 GB: 256 MB");
    expect(bc_keep::pool_blocks(bc_keep::cap_bytes(0, false, 32 * GB, 2 * GB), 64 * MB) * 64 * MB <= 512 * MB,
           "Auto, 2 GB available: no more than a quarter of it taken");
    expect(bc_keep::pool_blocks(bc_keep::cap_bytes(0, false, 32 * GB, 600 * MB), 64 * MB) * 64 * MB <= 150 * MB,
           "Auto, 600 MB available: no more than a quarter of it taken");

    // (the copies' memory: the cap's blocks and one to spare; fewer made, the cap is what they hold less that one)
    expect(bc_keep::pool_blocks(1024 * MB, 64 * MB) == 17 && bc_keep::pool_blocks(320 * MB, 64 * MB) == 6,
           "the cap's blocks and one more");
    expect(bc_keep::pool_cap(1024 * MB, 17, 64 * MB) == 1024 * MB, "all 17 blocks made: the whole cap");
    expect(bc_keep::pool_cap(300 * MB, 5, 64 * MB) == 256 * MB, "all made for a cap that is no whole number of blocks: a whole block spare");
    expect(bc_keep::pool_cap(86 * MB, 2, 64 * MB) == 64 * MB, "Auto capped by 600 MB available: 86 MB, two blocks, one spare");
    expect(bc_keep::pool_cap(127 * MB, 2, 64 * MB) == 64 * MB, "just below a block boundary: the spare is still a whole block");
    expect(bc_keep::pool_cap(1024 * MB, 8, 64 * MB) == 448 * MB, "Max on a PC with room for 8 blocks: 7 of them, one to spare");
    expect(bc_keep::pool_cap(1024 * MB, 2, 64 * MB) == 64 * MB, "2 blocks made: one");
    expect(bc_keep::pool_cap(1024 * MB, 1, 64 * MB) == 0, "1 block made: none to spare, nothing kept");
    expect(bc_keep::pool_cap(1024 * MB, 0, 64 * MB) == 0, "none made: nothing kept");

    // (16-byte blocks of 4 x 4, partial blocks counted whole)
    expect(bc_keep::level_bytes(1024, 1024, 1) == 1024 * 1024, "1024 x 1024: a byte a texel");
    expect(bc_keep::level_bytes(1, 1, 1) == 16, "1 x 1: one block");
    expect(bc_keep::level_bytes(6, 5, 3) == 2 * 2 * 16 * 3, "6 x 5, 3 layers: 2 x 2 blocks a layer");

    {   // (the copies both ways: whole-block rows always, one region a layer on AMD's Windows driver where a level is not a
        // multiple of 4, as bc_encode_into (#2006); the review of #3183's L2. 20 x 20, 3 layers, 4 levels: 20, 10, 5, 2)
        for (bool per_layer : {false, true}) {
            uint64_t total = 0;
            const std::vector<bc_keep::Region> r = bc_keep::regions(20, 20, 4, 3, per_layer, total);
            uint64_t want_total = 0;
            for (uint32_t s : {20u, 10u, 5u, 2u}) want_total += bc_keep::level_bytes(s, s, 3);
            expect(total == want_total, "regions: every level's layers, their bytes");
            bool pitch = true;
            for (const bc_keep::Region& g : r) pitch &= g.row == (g.w + 3) / 4 * 4 && g.height == (g.h + 3) / 4 * 4;
            expect(pitch, "regions: rows and layers in whole blocks, never left to the driver");
            expect(r.size() == (per_layer ? 1u + 3 + 3 + 3 : 4u), per_layer ? "per layer: 20 whole, 10, 5 and 2 split"
                                                                             : "not per layer: one region a level");
            if (per_layer && r.size() == 10) {
                const uint64_t at = bc_keep::level_bytes(20, 20, 3), layer = bc_keep::level_bytes(10, 10, 1);
                expect(r[0].layers == 3 && r[1].layers == 1 && r[1].layer == 0 && r[2].layer == 1 && r[3].layer == 2,
                       "per layer: one layer a region, in order");
                expect(r[1].offset == at && r[2].offset == at + layer && r[3].offset == at + 2 * layer,
                       "per layer: each layer where the single region would have it");
                expect(r[6].w == 5 && r[6].row == 8 && r[6].height == 8, "5 x 5: rows of 8 texels, 8 rows");
            }
        }
    }

    astc_reuse::Shape a{137, 1024, 1024, 1, 11, 1, 0, 0x2a, 1, true, false};
    astc_reuse::Shape b = a;
    b.layers = 2;
    bc_keep::Kept<int> k;
    std::vector<int> dropped;
    expect(!k.wanted(1, a, 100), "no cap: nothing kept");
    k.set_cap(300);
    expect(k.wanted(1, a, 100), "under the cap: kept");
    expect(!k.wanted(1, a, 301), "one over the whole cap: not kept");
    k.set_quarter(true);
    expect(k.wanted(1, a, 75) && !k.wanted(1, a, 76), "RX_VK_BC_KEEP_QUARTER: none over a quarter of the cap");
    k.set_quarter(false);
    expect(!k.wanted(1, a, 0), "nothing to keep");
    {   // (one block of the copies' memory at most: a bigger copy has no buffer to go in, and would empty the cache first)
        bc_keep::Kept<int> big;
        big.set_cap(1024 * MB);
        big.set_largest(64 * MB);
        expect(big.wanted(1, a, 64 * MB), "a copy of one whole block: kept");
        expect(!big.wanted(1, a, 64 * MB + 16), "a copy over one block: not kept, however big the cap");
    }
    k.put(1, a, 100, 10, dropped);
    expect(!k.wanted(1, a, 100), "the same blocks and shape kept already");
    expect(k.wanted(1, b, 100), "the same blocks, another shape: another copy");
    k.put(1, b, 100, 11, dropped);
    k.put(2, a, 100, 20, dropped);
    expect(k.size() == 3 && k.bytes() == 300 && dropped.empty(), "three fit in 300 bytes");
    expect(k.find(3, a) == nullptr, "other blocks: none");
    expect(k.find(1, a) && *k.find(1, a) == 10, "found by blocks and shape");
    expect(k.find(1, b) && *k.find(1, b) == 11, "the other shape found too");
    // (the least recently used is now (2, a): found last before neither of the others)
    k.put(3, a, 150, 30, dropped);
    expect(dropped.size() == 2 && dropped[0] == 20 && dropped[1] == 10, "room made: least recently used first");
    expect(k.size() == 2 && k.bytes() == 250, "two left");
    expect(!k.find(2, a) && !k.find(1, a), "the dropped ones are gone");
    expect(k.find(1, b) && k.find(3, a), "the others stay");
    *k.find(3, a) = 31;   // (what find gives is the kept one: its submission value is updated there)
    expect(*k.find(3, a) == 31, "find gives the kept copy itself");
    dropped.clear();
    k.make_room(150, dropped);   // (250 held of 300: 150 more drop the least recent, (1, b); (3, a), found last, stays)
    expect(dropped.size() == 1 && dropped[0] == 11 && k.size() == 1 && k.bytes() == 150 && k.find(3, a),
           "make_room drops until it fits");
    dropped.clear();
    k.make_room(10, dropped);
    expect(dropped.empty(), "make_room drops nothing when it fits");
    k.clear(dropped);
    expect(k.size() == 0 && k.bytes() == 0 && dropped.size() == 1 && dropped[0] == 31, "clear gives every copy back");

    {   // (room for a copy, the review of #3183's L7: its buffer first, the kept ones staying while there is no gap, but for
        // those the GPU is done with, least recent first; never one in flight. A pool of two 100-byte blocks, first fit)
        struct Pool {
            uint64_t free_in[2] = {100, 100};
            std::vector<std::pair<int, std::pair<int, uint64_t>>> at;   // (copy, (block, bytes))
            bool alloc(int id, uint64_t bytes) {
                for (int b = 0; b < 2; b++)
                    if (free_in[b] >= bytes) return free_in[b] -= bytes, at.push_back({id, {b, bytes}}), true;
                return false;
            }
            void free(int id) {
                for (auto it = at.begin(); it != at.end(); ++it)
                    if (it->first == id) {
                        free_in[it->second.first] += it->second.second;
                        at.erase(it);
                        return;
                    }
            }
        };
        const auto put = [](bc_keep::Kept<int>& kept, Pool& pool, uint64_t hash, uint64_t bytes, int id) {
            std::vector<int> none;
            pool.alloc(id, bytes);
            kept.put(hash, astc_reuse::Shape{}, bytes, id, none);
        };
        {   // (60 free bytes in all, 40 and 20 apart: a copy of 50 finds no gap; the least recent done one goes, then it fits)
            bc_keep::Kept<int> kept;
            kept.set_cap(1000);
            Pool pool;
            put(kept, pool, 1, 60, 1);
            put(kept, pool, 2, 80, 2);
            std::vector<int> freed, later;
            const bool ok = kept.room(50, [&] { return pool.alloc(9, 50); }, [](int) { return true; },
                                      [&](int v) { freed.push_back(v), pool.free(v); }, later);
            expect(ok && freed.size() == 1 && freed[0] == 1 && kept.size() == 1 && later.empty(),
                   "no gap for it: the least recent done copy freed, and only it");
        }
        {   // (the same, the least recent still in flight: it stays, the next done one goes)
            bc_keep::Kept<int> kept;
            kept.set_cap(1000);
            Pool pool;
            put(kept, pool, 1, 60, 1);
            put(kept, pool, 2, 80, 2);
            std::vector<int> freed, later;
            const bool ok = kept.room(50, [&] { return pool.alloc(9, 50); }, [](int v) { return v != 1; },
                                      [&](int v) { freed.push_back(v), pool.free(v); }, later);
            expect(ok && freed.size() == 1 && freed[0] == 2 && kept.find(1, astc_reuse::Shape{}),
                   "a copy in flight is never freed for room: the next done one is");
        }
        {   // (all in flight: none dropped, the copy not kept)
            bc_keep::Kept<int> kept;
            kept.set_cap(1000);
            Pool pool;
            put(kept, pool, 1, 60, 1);
            put(kept, pool, 2, 80, 2);
            std::vector<int> freed, later;
            const bool ok = kept.room(50, [&] { return pool.alloc(9, 50); }, [](int) { return false; },
                                      [&](int v) { freed.push_back(v), pool.free(v); }, later);
            expect(!ok && freed.empty() && later.empty() && kept.size() == 2, "no gap and every copy in flight: all stay");
        }
        {   // (a gap at once, over the cap: the least recent go, done ones freed now, the others for later)
            bc_keep::Kept<int> kept;
            kept.set_cap(150);
            Pool pool;
            put(kept, pool, 1, 60, 1);
            put(kept, pool, 2, 60, 2);
            std::vector<int> freed, later;
            const bool ok = kept.room(40, [&] { return pool.alloc(9, 40); }, [](int v) { return v != 1; },
                                      [&](int v) { freed.push_back(v), pool.free(v); }, later);
            expect(ok && freed.empty() && later.size() == 1 && later[0] == 1 && kept.size() == 1,
                   "under the cap after it: the least recent dropped, in flight, freed later");
        }
        {   // (the cap lowered to the blocks made after wanted() took it, the review's L8: refused, nothing dropped)
            bc_keep::Kept<int> kept;
            kept.set_cap(1024 * MB);
            kept.set_quarter(true);
            Pool pool;
            put(kept, pool, 1, 10, 1);
            expect(kept.wanted(2, a, 48 * MB), "a quarter of 1 GB: 48 MB wanted");
            kept.set_cap(64 * MB);
            std::vector<int> freed, later;
            bool tried = false;
            const bool ok = kept.room(48 * MB, [&] { return tried = true; }, [](int) { return true; },
                                      [&](int v) { freed.push_back(v); }, later);
            expect(!ok && !tried && freed.empty() && kept.size() == 1, "over a quarter of the cap lowered: refused, none dropped");
        }
    }

    // (the bytes a present copies: none unless the switch is set; each present starts from nothing)
    {   // (only digits, up to 1 TB: the rest is said and counts as unset; the review of #3183's L9)
        bool bad = true;
        expect(bc_keep::present_bytes(nullptr, bad) == 0 && !bad && bc_keep::present_bytes("", bad) == 0 && !bad,
               "budget unset: no limit");
        expect(bc_keep::present_bytes("8", bad) == 8 * MB && !bad, "RX_VK_BC_KEEP_PRESENT_MB=8: 8 MB");
        expect(bc_keep::present_bytes("1048576", bad) == (1ull << 40) && !bad, "1 TB: the most");
        expect(bc_keep::present_bytes("1048577", bad) == 0 && bad, "past 1 TB: said, unset");
        expect(bc_keep::present_bytes("17592186044416", bad) == 0 && bad, "2^44 MB, shifted out to 0 before: said, unset");
        expect(bc_keep::present_bytes("99999999999999999999999", bad) == 0 && bad, "past 64 bits: said, unset");
        expect(bc_keep::present_bytes("-1", bad) == 0 && bad, "a negative: said, unset");
        expect(bc_keep::present_bytes("8MB", bad) == 0 && bad, "trailing text: said, unset");
        expect(bc_keep::present_bytes(" 8", bad) == 0 && bad, "a space: said, unset");
    }
    bc_keep::PresentBudget p;
    expect(p.fits(1, 100 * MB), "no budget: anything fits");
    p.set(8 * MB);
    expect(p.fits(2, 5 * MB), "present 2: 5 MB of 8 fits");
    p.spend(5 * MB);
    expect(p.fits(2, 3 * MB), "present 2: 3 MB more, exactly 8, fits");
    expect(!p.fits(2, 3 * MB + 1), "present 2: a byte more does not");
    p.spend(3 * MB);
    expect(!p.fits(2, 1), "present 2: full");
    expect(p.fits(3, 8 * MB), "present 3 starts from nothing");
    expect(!p.fits(3, 9 * MB), "one image over the whole budget is never kept");
    p.spend(MB);
    expect(p.presents_copying() == 2 && p.most_bytes() == 8 * MB, "two presents copied, 8 MB at most");

    {   // (memory pressure before the first eviction that could keep one: the cap not decided under it, and nothing kept this
        // run, since that pressure lowers the textures' budget and evicts in the same frame (the review of #3183); after it,
        // every kept copy dropped and nothing kept again)
        using namespace give_back;
        expect(!keep_give_back(), "pressure before the first eviction: nothing given back");
        expect(cap_asked == 0 && keep_gone, "pressure before the first eviction: keep_cap asked, or images kept after it");
        keep_gone = false;   // (a run with no pressure before its first eviction)
        kept_bc.set_cap(keep_cap());
        cap_asked = 0;
        std::vector<KeptBc> none;
        kept_bc.put(1, a, 100, KeptBc{7}, none);
        expect(keep_give_back(), "pressure after it: given back now, for texture_frame to free at once");
        expect(keep_gone && kept_bc.size() == 0 && keep_dead.size() == 1 && keep_dead[0].id == 7,
               "pressure after it: the kept copy dropped, nothing kept again");
        expect(!keep_give_back(), "given back already: nothing more");
        // (keep_frame frees the dropped copy the GPU is done with, then the pool once none is left)
        keep_dead[0].value = 5;
        keep_pool = (VmaPool)&cap_asked;
        keep_frame(4);
        expect(destroyed == 0 && pools_destroyed == 0 && keep_pool, "a dropped copy in flight: kept, and the pool");
        keep_frame(5);
        expect(destroyed == 1 && pools_destroyed == 1 && !keep_pool && keep_dead.empty(), "done: freed, then the pool");
    }
    {   // (the value a copy's buffer waits for, the review of #3183's L1: a held present resumes with a logical value the GPU is
        // already past; the next signal is taken, after every recording so far, and none known keeps it for good)
        using namespace give_back;
        rec_value = 9, retirement = 9;
        expect(keep_value() == 9, "a present as usual: its own value");
        rec_value = 5, retirement = 12;
        const uint64_t v = keep_value();
        expect(v == 12 && v > 7, "a held present at 5 with the GPU at 7: the next signal, 12, not taken as done at 7");
        rec_value = 5, retirement = 0;
        expect(keep_value() == UINT64_MAX, "no timeline value known: kept for good");
    }
    {   // (a submission dropped, the review of #3183's L3: its copies into kept buffers never ran, and the GPU's timeline went
        // past it with the next. Every kept copy is dropped at the next frame, none taken back unfilled)
        using namespace give_back;
        keep_gone = false;
        keep_dead.clear();
        kept_bc.clear(keep_dead);
        keep_dead.clear();
        kept_bc.set_cap(256ull << 20);
        std::vector<KeptBc> none;
        kept_bc.put(1, a, 100, KeptBc{1, nullptr, nullptr, 20, 20}, none);
        kept_bc.put(2, a, 100, KeptBc{2, nullptr, nullptr, 3, 3}, none);
        keep_frame(10);
        expect(kept_bc.size() == 2 && keep_completed == 10, "no submission dropped: kept");
        submits_dropped = 1;
        destroyed = 0;
        keep_frame(21);
        expect(kept_bc.size() == 0 && destroyed == 2 && keep_dead.empty(), "a submission dropped: every kept copy dropped");
        expect(keep_gone && keep_cap() == 0, "a submission dropped: nothing kept again this run (its textures' images may be wrong)");
        keep_frame(22);
        expect(destroyed == 2, "dropped once");
    }

}

TEST_CASE("vk_texture.cpp wires the Texture RAM cache") {
    const std::string src = read_repo_file("gpu/vk/vk_texture.cpp");
    for (const char* needle : {"#include \"bc_keep.h\"",
                               "if (!dirty && !tex.uploaded && keep_take(tex)) return up_route = UP_ASTC, true;",
                               "vkCmdCopyImageToBuffer(cmd, t.image, VK_IMAGE_LAYOUT_GENERAL, k.buffer",
                               "vkCmdCopyBufferToImage(cmd, k.buffer, tex.image, VK_IMAGE_LAYOUT_GENERAL",
                               "keep_frame(completed);", "copied += keep_store(*tex, keep_cmd, true);"})
        CHECK_MESSAGE(src_has(src, needle), "vk_texture.cpp no longer has: ", needle);
    // (a kept copy's buffer and its source image wait for keep_value, never the bare rec_value a held present resumes with)
    const std::string store = src_block(src, "uint64_t keep_store(Texture& t, VkCommandBuffer& cmd, bool ahead = false) {");
    const std::string take = src_block(src, "bool keep_take(Texture& tex) {");
    CHECK(src_has(store, "k.value = k.stored = keep_value();"));
    CHECK(src_has(store, "t.last_value = std::max(t.last_value, k.value);"));
    CHECK(src_has(take, "found->value = std::max(found->value, keep_value());"));
    CHECK_MESSAGE(!src_has(store + take, "rec_value"), "a kept copy waits for rec_value, not keep_value");
    // (both ways through bc_keep::regions, with AMD's Windows driver's one region a layer)
    CHECK(src_has(src_block(src, "std::vector<VkBufferImageCopy> keep_regions(const Texture& t, uint64_t& total) {"),
                  "bc_keep::regions(t.width, t.height, t.levels, t.layers, dev.policy.bc_copy_per_layer, total)"));
    CHECK((src_count(store, "keep_regions(") == 1 && src_count(take, "keep_regions(") == 1));
    CHECK_MESSAGE(src_has(take, "if (found->stored > keep_completed.load()) {"), "none taken back before its own copy ran");
    // (the buffer made through Kept::room, after the cap is lowered to the blocks made)
    const size_t lowered = src_at(store, "kept_bc.set_cap(std::min(kept_bc.cap_bytes(), keep_pool_cap.load(");
    CHECK(lowered < src_at(store, "if (!kept_bc.fits(total)) return 0;"));
    CHECK(src_at(store, "if (!kept_bc.fits(total)) return 0;") < src_at(store, "kept_bc.room("));
    CHECK(!src_has(store, "make_room"));
    CHECK(src_has(store, "kept_bc.set_largest(kKeepBlock);"));
    // (an image the GPU wrote, or one whose upload failed, is not one to keep)
    const std::string shape = src_block(src, "bool keep_shape(const Texture& t) {");
    for (const char* needle : {"t.blocks_hash", "!t.gpu_written", "t.bc", "!t.image_empty", "!t.sparse",
                               "t.format == VK_FORMAT_BC3_UNORM_BLOCK", "t.format == VK_FORMAT_BC7_UNORM_BLOCK"})
        CHECK_MESSAGE(src_has(shape, needle), "keep_shape no longer checks ", needle);
    // (F1: the GPU writing the image forgets the blocks' hash, so no later CPU write makes it stand for them)
    const std::string written = src_block(src, "void texture_written(Texture* tex, const char* why) {");
    CHECK_MESSAGE((src_has(written, "tex->blocks_hash = 0;") && src_has(written, "reuse_drop(*tex);")),
                  "texture_written leaves the blocks' hash: a GPU-changed image could be kept under it");
    const std::string cap = src_block(src, "uint64_t keep_cap() {");
    CHECK((src_has(cap, "settings_start().texture_ram_cache") && !src_has(cap, "getenv")));
    CHECK(src_has(cap, "keep_gone.load(std::memory_order_acquire) ? 0 : cap"));
    const std::string give = src_block(src, "bool keep_give_back() {");
    CHECK((src_has(give, "kept_bc.clear(dropped);") && src_has(give, "keep_dead.insert")));
    // (F5: keep_gone is set under keep_mu, with the publication of the pool the same step against it)
    CHECK(src_at(give, "std::lock_guard lk(keep_mu);   // (keep_gone is set under it") < src_at(give, "keep_gone.exchange(true)", src_at(give, "std::vector<KeptBc> dropped;")));
    const std::string frame = src_block(src, "void keep_frame(uint64_t completed) {");
    CHECK((src_has(frame, "none_left && keep_gone.load") && src_has(frame, "destroy_cached_pool(p);")));
    // (pressure, Windows' commit and Linux's MemAvailable, and a refused submit, give the cache's memory back)
    CHECK(src_has(src, "if (keep_give_back()) {"));
    CHECK(src_has(src, "if (over) keep_give_back();"));
    CHECK_MESSAGE(src_has(src, "if (keep_give_back()) keep_frame(completed);   // (the Texture RAM cache only saves decodes"),
                  "a submit refused for want of memory no longer gives the cache back");
    // (the copies: before the texture's end, and only for a budget's eviction, not a sweep under it: F2)
    const size_t kept_at = src_at(src, "if (!sweep) keep_store(*tex, keep_cmd);");
    CHECK(kept_at < src_at(src, "destroy_later(*tex, completed);", kept_at));
    CHECK((src_has(src, "!sweep && keep_pool.load(std::memory_order_acquire) ? keep_ahead_bytes() : 0")));
    const std::string memory = src_block(src, "VmaPool keep_memory(uint64_t cap) {");
    CHECK((src_has(memory, "::mkwvk::cxx_escape::spawn(") && !src_has(memory, "std::thread(")));
    for (const char* needle : {"bc_keep::pool_blocks(cap, kKeepBlock)", "bc_keep::pool_cap(cap, made, kKeepBlock)",
                               "keep_pool_cap.store(held"})
        CHECK_MESSAGE(src_has(memory, needle), "keep_memory no longer says what the blocks made hold: ", needle);
    // (F5: the last look at keep_gone and the publication are one step, under keep_mu)
    const size_t lock_at = src_at(memory, "std::lock_guard lk(keep_mu);");
    CHECK(lock_at < src_at(memory, "keep_pool.store(p, std::memory_order_release);"));
    CHECK(src_at(memory, "if (p && keep_gone.load(std::memory_order_acquire)) gone = true;", lock_at) <
          src_at(memory, "keep_pool.store(p, std::memory_order_release);"));
    // (F3: a discrete GPU's pool is in a system heap)
    const std::string vma = read_repo_file("gpu/vk/vk_vma.cpp");
    CHECK(src_has(src_block(vma, "VmaPool create_cached_pool("), "VK_MEMORY_HEAP_DEVICE_LOCAL_BIT"));
}
