#pragma once
#include <algorithm>
#include <iterator>
#include <vector>
#include <array>
#include <bitset>
#include <cstdint>
#include <unordered_map>

// Replay may update just a word in a captured page. Keep those bytes apart from
// the immutable upload buffer so earlier commands still see their own snapshot.
// All operations are under pools_mu, on one physical page at a time.
class U8Replay {
    struct Page {
        std::array<uint8_t, 4096> bytes;
        std::bitset<4096> valid;
    };
    std::unordered_map<uint64_t, Page> pages;
public:

    void write(uint64_t guest, const uint8_t* src, uint64_t n) {
        Page& p = pages[guest >> 12];
        for (uint64_t i = 0; i < n; ++i) {
            const auto at = (guest & 4095) + i;
            p.bytes[at] = src[i];
            p.valid.set(at);
        }
    }
    void apply(uint64_t guest, void* dst, uint64_t n) const {
        const auto it = pages.find(guest >> 12);
        if (it == pages.end()) return;
        for (uint64_t i = 0; i < n; ++i) {
            const auto at = (guest & 4095) + i;
            if (it->second.valid[at]) static_cast<uint8_t*>(dst)[i] = it->second.bytes[at];
        }
    }
};

// Dirty pages omitted by a failed or oversized capture must not be widened
// from the live window during this submission. Both inputs are address sorted.
class U8Missing {
    std::vector<uint32_t> missing;
public:
    void update(const std::vector<uint32_t>& dirty, const std::vector<uint32_t>& copied) {
        missing.clear();
        if (dirty.size() != copied.size())
            std::set_difference(dirty.begin(), dirty.end(), copied.begin(), copied.end(), std::back_inserter(missing));
    }
    bool empty() const { return missing.empty(); }
    bool contains(uint64_t guest, uint64_t n) const {
        const auto it = std::lower_bound(missing.begin(), missing.end(), guest >> 12);
        return it != missing.end() && *it <= ((guest + n - 1) >> 12);
    }
};
