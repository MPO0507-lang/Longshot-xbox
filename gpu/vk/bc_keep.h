// BC images kept in system memory (vk_texture.cpp): an ASTC texture kept as BC3 or BC7 that the budget evicts has its image
// copied into a buffer in system memory first, by its blocks' hash and shape (astc_reuse.h); made again with the same blocks,
// it takes that copy back by a GPU copy instead of a decode and a BC encode. Only cards that evict pay anything: nothing is
// kept before an eviction. The memory kept at most is the Texture RAM cache setting's (Auto, Max, Off: cap_bytes; Auto by
// default, as HumanBean asked in #3183), and it is all given back under memory pressure (vk_texture.cpp keep_give_back).
// RX_VK_BC_KEEP_PRESENT_MB caps the bytes one present copies (PresentBudget). The copies' memory is made all at once, by a
// thread of its own, at the first eviction (vk_texture.cpp keep_memory), not by the replay thread copy by copy.
// RX_VK_BC_KEEP_AHEAD_MB copies the long-unused ones a few MB a pass before they are evicted (keep_ahead_bytes).
// gpu/vk/tests/texture/bc_keep.cpp
#pragma once
#include "astc_reuse.h"

#include <algorithm>
#include <cstdint>
#include <cstdlib>
#include <list>
#include <unordered_map>
#include <vector>

namespace bc_keep {

constexpr uint64_t kMaxDefault = 1024ull << 20;   // (Max, and Auto at 24 GB of RAM and more: the memory taken, its spare block in it)
constexpr uint64_t kBlock = 64ull << 20;          // (the copies' memory: blocks of 64 MB, one more than the copies need)
constexpr uint64_t kMinUseful = kBlock;           // (Auto keeps none below one block of copies)

/// The copies' bytes at most when `limit` is the memory the setting may take: the pool asks for the copies' blocks and one
/// more to spare (pool_blocks), so that spare comes out of the limit (the review of #3183: Max took 1088 MB, Auto a quarter of
/// the memory available plus 64 MB)
inline uint64_t copies_in(uint64_t limit) { return limit > kBlock ? limit - kBlock : 0; }

/// Auto's memory taken at most (HumanBean's scale, #3183): none on an integrated GPU (its VRAM is the system memory: the copy
/// would hold the same bytes twice) or under 12 GB of RAM; 256 MB at 12 GB up to 1 GB at 24 GB and more, in a straight line
/// (16 GB: 512 MB). The RAM is counted in whole GB, rounded up, as a "16 GB" PC reports under it (a 16 GB laptop: 15832 MB).
/// Never over a quarter of `avail`, the memory available as the first eviction makes the copies' memory (0: not known, not
/// counted). What the copies hold is that less the spare block (copies_in); none under kMinUseful
inline uint64_t auto_bytes(bool integrated, uint64_t ram, uint64_t avail) {
    constexpr uint64_t GB = 1ull << 30;
    const uint64_t gb = (ram + GB - 1) / GB;
    if (integrated || gb < 12) return 0;
    uint64_t c = gb >= 24 ? kMaxDefault : (256ull << 20) + (gb - 12) * (768ull << 20) / 12;
    if (avail) c = std::min(c, avail / 4);
    c = copies_in(c);
    return c < kMinUseful ? 0 : c;
}

/// What the copies hold at most, by the Texture RAM cache setting (system/graphics:texture_ram_cache; RX_VK_BC_KEEP_MB sets it
/// for a run): 0 Auto (auto_bytes), 1 Max (kMaxDefault taken in all, whatever the PC), 2 Off (none)
inline uint64_t cap_bytes(int32_t setting, bool integrated, uint64_t ram, uint64_t avail) {
    if (setting == 1) return copies_in(kMaxDefault);
    if (setting == 2) return 0;
    return auto_bytes(integrated, ram, avail);
}

/// The blocks of `block` bytes the copies' memory asks for: the cap's, and one more to spare (copies of different sizes leave gaps)
inline size_t pool_blocks(uint64_t cap, uint64_t block) { return (size_t)(cap / block) + 1; }

/// The memory kept at most once `made` blocks of the copies' memory are there: the cap, but never more than the blocks made
/// hold less one block to spare, even when all pool_blocks are made (a cap just below a block boundary would leave the spare
/// almost empty, and a large copy would drop others before it found room); fewer made (create_cached_pool halves the count
/// where the PC has no room for them all), the less; none under two. Without it the copies fill the blocks made, then every eviction fails to find room (no copy is dropped below the cap)
inline uint64_t pool_cap(uint64_t cap, size_t made, uint64_t block) {
    return made < 2 ? 0 : std::min(cap, (uint64_t)(made - 1) * block);
}

/// The bytes of one level of a BC3 or BC7 image (16-byte blocks of 4 x 4), all its layers
inline uint64_t level_bytes(uint32_t w, uint32_t h, uint32_t layers) {
    return (uint64_t)((w + 3) / 4) * ((h + 3) / 4) * 16 * layers;
}

/// One copy between a kept image and its buffer: its bytes from `offset`, rows of `row` texels and `height` rows a layer
/// (whole blocks), level `level`, layers [layer, layer + layers), `w` x `h` texels
struct Region {
    uint64_t offset;
    uint32_t row, height, level, layer, layers, w, h;
};
/// The copies of a whole image, each level's layers one after the other in the buffer, both ways (kept, taken back) alike;
/// `total`: their bytes. The rows and layers in whole blocks, as the encoder's copy gives them (#2015); `per_layer`
/// (dev.policy.bc_copy_per_layer, AMD's Windows driver) one region a layer where a level is not a multiple of 4, as
/// bc_encode_into: one region of several layers there leaves the right and bottom edge blocks black (#2006)
inline std::vector<Region> regions(uint32_t width, uint32_t height, uint32_t levels, uint32_t layers, bool per_layer,
                                   uint64_t& total) {
    std::vector<Region> r;
    total = 0;
    for (uint32_t l = 0; l < levels; l++) {
        const uint32_t w = std::max(1u, width >> l), h = std::max(1u, height >> l);
        const uint32_t bx = (w + 3) / 4, by = (h + 3) / 4;
        const uint64_t layer_bytes = level_bytes(w, h, 1);
        if (per_layer && layers > 1 && ((w & 3) || (h & 3)))
            for (uint32_t j = 0; j < layers; j++) r.push_back({total + j * layer_bytes, bx * 4, by * 4, l, j, 1, w, h});
        else
            r.push_back({total, bx * 4, by * 4, l, 0, layers, w, h});
        total += layer_bytes * layers;
    }
    return r;
}

constexpr uint64_t kMaxSwitchMb = 1ull << 20;   // (1 TB: past any PC's memory, its bytes far from overflowing)

/// The bytes of a switch given in MB (RX_VK_BC_KEEP_PRESENT_MB: one present's copies at most; RX_VK_BC_KEEP_AHEAD_MB): unset or 0,
/// none (no limit, nothing ahead). Only digits, up to kMaxSwitchMb: anything else (a sign, other text, more) sets `bad` and
/// counts as unset, for the caller to say in the log, instead of a wrapped or shifted-out value that silently drops the limit
inline uint64_t present_bytes(const char* env, bool& bad) {
    bad = false;
    if (!env || !*env) return 0;
    uint64_t mb = 0;
    for (const char* p = env; *p; p++)
        if (*p < '0' || *p > '9' || (mb = mb * 10 + (uint64_t)(*p - '0')) > kMaxSwitchMb) return bad = true, 0;
    return mb << 20;
}

/// One present's copies: one fits while that present's copies stay within the budget (0: no limit), a new present starting
/// from nothing; an evicted image that does not fit is not kept. Also what was copied: the presents that copied anything,
/// the most one present copied
class PresentBudget {
public:
    void set(uint64_t bytes) { budget = bytes; }
    /// Whether `bytes` more fit in present `present`'s budget
    bool fits(uint64_t present, uint64_t bytes) {
        if (present != at) at = present, spent = 0;
        return !budget || spent + bytes <= budget;
    }
    /// `bytes` copied in the present fits() saw last
    void spend(uint64_t bytes) {
        if (!spent && bytes) presents++;
        spent += bytes;
        most = std::max(most, spent);
    }
    uint64_t presents_copying() const { return presents; }
    uint64_t most_bytes() const { return most; }

private:
    uint64_t budget = 0, at = 0, spent = 0, presents = 0, most = 0;
};

/// The kept copies, least recently used first out. T: what a copy is (its buffer); a copy dropped to make room, or by clear,
/// goes to the caller, who destroys it once the GPU is done with it
template <class T>
class Kept {
public:
    void set_cap(uint64_t bytes) { cap = bytes; }
    uint64_t cap_bytes() const { return cap; }
    uint64_t bytes() const { return held; }
    size_t size() const { return lru.size(); }

    /// The copy with these blocks and this shape, made the most recent; null when there is none. The pointer holds until the
    /// next put or clear
    T* find(uint64_t hash, const astc_reuse::Shape& shape) {
        auto it = at(hash, shape);
        if (it == lru.end()) return nullptr;
        lru.splice(lru.begin(), lru, it);
        return &it->value;
    }
    bool has(uint64_t hash, const astc_reuse::Shape& shape) const {
        auto [a, b] = by_hash.equal_range(hash);
        for (auto i = a; i != b; ++i)
            if (i->second->shape == shape) return true;
        return false;
    }
    /// RX_VK_BC_KEEP_QUARTER=1: no copy over a quarter of the cap (as #2273), so one big image does not push most of the
    /// others out. Off: measured at 128 MB it took back a third less on an RTX 3060 Laptop, no fewer slow frames; kept for
    /// testers with very little memory to spare
    void set_quarter(bool on) { quarter = on; }
    /// No copy over `bytes`: one block of the copies' memory, as no buffer spans two (one over it would drop others to make
    /// room, then find none)
    void set_largest(uint64_t bytes) { largest = bytes; }
    /// Whether a copy of `bytes` would be kept: not one already kept, nor one over the whole cap (a quarter of it: set_quarter)
    /// or over set_largest
    bool wanted(uint64_t hash, const astc_reuse::Shape& shape, uint64_t bytes) const {
        return fits(bytes) && !has(hash, shape);
    }
    /// Whether a copy of `bytes` is one to keep by its size, under the cap as it is now
    bool fits(uint64_t bytes) const { return bytes && bytes <= (quarter ? cap / 4 : cap) && bytes <= largest; }
    /// Room for a copy of `bytes`, its buffer made by alloc() (the review of #3183, L7 and L8). None (false, nothing dropped)
    /// when it is over the cap as it is now: the cap lowered to the blocks made (pool_cap) may refuse what wanted() took under
    /// the old one. While alloc() finds no gap the kept copies stay, but for the least recently used one the GPU is done with
    /// (done()), freed at once (free()) before alloc() is tried again; never one still in flight, whose memory is not free yet
    /// (dropping those by bytes left no room and lost them: 53 to 178 copies a run at 128 MB). False when none such is left.
    /// Made, the least recent go until it fits under the cap: freed at once when done, otherwise into `dropped`, for the
    /// caller to free once the GPU is past them
    template <class Alloc, class Done, class Free>
    bool room(uint64_t bytes, Alloc&& alloc, Done&& done, Free&& free, std::vector<T>& dropped) {
        if (!fits(bytes)) return false;
        while (!alloc()) {
            auto r = lru.rbegin();
            while (r != lru.rend() && !done(r->value)) ++r;
            if (r == lru.rend()) return false;
            const T v = r->value;
            erase(std::prev(r.base()));
            free(v);
        }
        while (!lru.empty() && held + bytes > cap) {
            const T v = lru.back().value;
            erase(std::prev(lru.end()));
            if (done(v)) free(v);
            else dropped.push_back(v);
        }
        return true;
    }
    /// Keeps a copy (wanted() said so): the least recently used ones go into `dropped` until it fits
    void put(uint64_t hash, const astc_reuse::Shape& shape, uint64_t bytes, T value, std::vector<T>& dropped) {
        make_room(bytes, dropped);
        lru.push_front(Entry{hash, shape, bytes, value});
        by_hash.emplace(hash, lru.begin());
        held += bytes;
    }
    /// The least recently used ones into `dropped` until `bytes` more fit (before their memory is taken: put then drops none)
    void make_room(uint64_t bytes, std::vector<T>& dropped) {
        while (!lru.empty() && held + bytes > cap) drop_last(dropped);
    }
    void clear(std::vector<T>& dropped) {
        while (!lru.empty()) drop_last(dropped);
    }

private:
    struct Entry {
        uint64_t hash;
        astc_reuse::Shape shape;
        uint64_t bytes;
        T value;
    };
    using It = typename std::list<Entry>::iterator;
    It at(uint64_t hash, const astc_reuse::Shape& shape) {
        auto [a, b] = by_hash.equal_range(hash);
        for (auto i = a; i != b; ++i)
            if (i->second->shape == shape) return i->second;
        return lru.end();
    }
    void erase(It e) {
        auto [a, b] = by_hash.equal_range(e->hash);
        for (auto i = a; i != b; ++i)
            if (i->second == e) {
                by_hash.erase(i);
                break;
            }
        held -= e->bytes;
        lru.erase(e);
    }
    void drop_last(std::vector<T>& dropped) {
        dropped.push_back(lru.back().value);
        erase(std::prev(lru.end()));
    }
    std::list<Entry> lru;   // (front: the most recent)
    std::unordered_multimap<uint64_t, It> by_hash;
    uint64_t cap = 0, held = 0, largest = ~0ull;
    bool quarter = false;
};

} // namespace bc_keep
