// vk_replay.cpp's uniform reads (cut): ub_gap remembers the gap no update covers around a miss, and ub_read's word
// cache keeps aligned handles 512 bytes or a page apart in separate slots, never returning another address's word,
// and reads again on a new recording, a changed page stamp or an update.
#include "check.h"
#include "std_all.h"
#include "gpu/render/rx_nvn.h"
#include <array>
#include "cut/ub_update_struct.inc"
};
size_t visits = 0;
#include "cut/ub_gap_fn.inc"

uint64_t rec_value_now = 1, reads = 0;
uint32_t stamp = 1;
size_t ub_limit = SIZE_MAX;
bool fail_read = false;
struct Updates : std::deque<UbUpdate> {
  const UbUpdate& operator[](size_t i) const {
    ++visits;
    return std::deque<UbUpdate>::operator[](i);
  }
} ub_updates;
size_t page_checks, cache_checks;
bool change_page;
uint32_t memory_page_stamp(uint64_t) { ++page_checks; return stamp; }
std::atomic<uint64_t> ub_list_epoch{1};
size_t ub_first_of_recording = 0;
uint64_t st_ub_overlays = 0, view = 1;
const uint8_t* stream_base = nullptr;
bool env_on(const char*) { return true; }
bool use_eight = true;
bool env_on_or(const char*, bool) { return use_eight; }
#ifdef LS_NVN_PARITY
extern "C" nvn_ub_gap_fn hos_nvn_replay_ub_gap;
extern "C" nvn_ub_word_fn hos_nvn_replay_ub_word;
nvn_ub_word_fn* transfer_ub_word() { ++cache_checks; return hos_nvn_replay_ub_word; }
nvn_ub_gap_fn* transfer_ub_gap() { ++cache_checks; return hos_nvn_replay_ub_gap; }
#else
nvn_ub_word_fn* transfer_ub_word() { return nullptr; }
nvn_ub_gap_fn* transfer_ub_gap() { ++cache_checks; return nullptr; }
#endif
uint64_t memory_capture_view() { return view; }
bool stream_holds(const uint8_t* base, uint64_t at, uint64_t n) { return base == stream_base && at == 1 && n == 8; }
bool memory_read_as_submitted(uint64_t addr, void* dst, uint64_t n) {
  reads++;
  if (change_page) ++stamp;
  for (uint64_t i = 0; i < n; i++) static_cast<uint8_t*>(dst)[i] = (uint8_t)((addr + i) >> 9);
  return !fail_read;
}
#include "cut/ub_word_cache.inc"

TEST_CASE("a miss remembers the gap around it until the next update") {
  const std::deque<UbUpdate> updates = {{0, 100, std::vector<uint8_t>(10)}, {0, 200, std::vector<uint8_t>(10)}};
  const auto first = updates.cbegin(), last = updates.cend();
  const uint64_t M = ~uint64_t{0};
  uint64_t lo = 1, hi = 1;
  CHECK(ub_gap(first, last, 150, 4, &lo, &hi));
  CHECK((lo == 110 && hi == 200));
  CHECK(ub_gap(first, last, 110, 90, &lo, &hi));
  CHECK((lo == 110 && hi == 200));
  CHECK_FALSE(ub_gap(first, last, 108, 4, &lo, &hi));
  CHECK_FALSE(ub_gap(first, last, 190, 20, &lo, &hi));
  CHECK(ub_gap(first, first, 5, 5, &lo, &hi));
  CHECK((lo == 0 && hi == M));
  CHECK(ub_gap({}, {}, 5, 5, &lo, &hi));
  CHECK((lo == 0 && hi == M));
  CHECK_FALSE(ub_gap(first, last, M - 2, 8, &lo, &hi));
  CHECK(ub_gap(first + 1, last, 105, 4, &lo, &hi));
  CHECK((lo == 0 && hi == 200));
  CHECK(ub_gap(first, last - 1, 205, 4, &lo, &hi));
  CHECK((lo == 110 && hi == M));
  CHECK(ub_gap(first, last, 250, 4, &lo, &hi));
  CHECK((lo == 210 && hi == M));
  size_t skip = 0;
  CHECK_FALSE(ub_gap(first, last, 200, 1, &lo, &hi, &skip));
  CHECK(skip == 1);
}

TEST_CASE("uniform gaps track the visible subrange, capacity and epoch") {
  for (uint64_t i = 0; i < 16; ++i) ub_updates.push_back({1, 32 * i, {7}});
  uint8_t bytes[8]{};
  for (size_t capacity : {8, 1}) {
    use_eight = capacity == 8;
    ++ub_list_epoch;
    for (size_t i = 0; i < 16; ++i) REQUIRE(ub_read(i * 32 + 1, bytes, 8));
    CHECK(ub_gaps.count == capacity);
    CHECK(ub_gaps.next == 0);
    for (size_t i = 0; i < 16; ++i) {
      CHECK(ub_gap_holds(i * 32 + 1, 31, 0, 16) == (i >= 16 - capacity));
      CHECK_FALSE(ub_gap_holds(i * 32, 1, 0, 16));
    }
    CHECK_FALSE(ub_gap_holds(481, 8, 1, 16));
    CHECK_FALSE(ub_gap_holds(481, 8, 0, 15));
    CHECK_FALSE(ub_gap_holds(481, 0, 0, 16));
    CHECK_FALSE(ub_gap_holds(UINT64_MAX - 2, 8, 0, 16));
    ++ub_list_epoch;
    CHECK_FALSE(ub_gap_holds(481, 8, 0, 16));
  }
  use_eight = true;
  ub_updates.clear();
  ++ub_list_epoch;
}

TEST_CASE("a cached word under a new update checks the page and the gap once") {
  const uint64_t a = 0x200;
  ++rec_value_now;
  uint32_t v = 0;
  REQUIRE(ub_read(a, &v, 4));
  CHECK(v == 0x01010101);
  ub_updates.push_back({1, a + 1, {7}});
  ++ub_list_epoch;
  page_checks = cache_checks = 0;
  REQUIRE(ub_read(a, &v, 4));
  CHECK(v == 0x01010701);
  CHECK(page_checks == 1);
  CHECK(cache_checks == 1);
  ub_updates.clear();
  ++ub_list_epoch;
  ++stamp;
  reads = 0;
  change_page = true;
  REQUIRE(ub_read(a, &v, 4));
  change_page = false;
  REQUIRE(ub_read(a, &v, 4));
  REQUIRE(ub_read(a, &v, 4));
  CHECK(reads == 2);
  CHECK(v == 0x01010101);
}

// 1000 reads alternating between two addresses: each read from memory once
static void alternate(uint64_t a, uint64_t b, uint32_t va, uint32_t vb) {
  rec_value_now++, reads = 0;
  uint32_t v = 0;
  for (int i = 0; i < 1000; i++) {
    REQUIRE(ub_read(i % 2 ? b : a, &v, 4));
    REQUIRE(v == (i % 2 ? vb : va));
  }
  CHECK(reads == 2);
}

TEST_CASE("aligned uniform words stay cached; collisions, recordings, stamps and updates stay correct") {
  const uint64_t a = 0x100000040ull;
  alternate(a, a + 512, 0, 0x01010101u);
  alternate(a, a + 4096, 0, 0x08080808u);
  alternate(0x7ffc, 0x8000, 0x3f3f3f3fu, 0x40404040u);   // (collided under an XOR mix)
  // the index's whole period (word bits 0..20) and its wrap: no slot repeats within 64 words; the closest repeat is 126
  std::array<int64_t, 128> last;
  last.fill(-1);
  uint64_t closest = UINT64_MAX;
  for (uint64_t word = 0; word < (1ull << 21) + 128; word++) {
    const uint32_t slot = ub_word_index(word * 4);
#ifdef LS_NVN_PARITY
    REQUIRE(ub_word_probe(word * 4, 0, stamp, ub_list_epoch).slot == slot);
#endif
    REQUIRE(slot < last.size());
    if (last[slot] >= 0) closest = std::min(closest, word - (uint64_t)last[slot]);
    last[slot] = (int64_t)word;
  }
  CHECK(closest == 126);
  rec_value_now++, reads = 0;
  uint32_t v = 0;
  for (int pass = 0; pass < 2; pass++)
    for (uint64_t addr = 0x7f80; addr < 0x7f80 + 256; addr += 4) {
      REQUIRE(ub_read(addr, &v, 4));
      CHECK(v == (uint32_t)((addr >> 9) & 255) * 0x01010101u);
    }
  CHECK(reads == 64);
  uint64_t collision = a + 4;
  while (ub_word_index(collision) != ub_word_index(a)) collision += 4;
  CHECK(ub_read(collision, &v, 4));
  CHECK(ub_read(a, &v, 4));
  CHECK(v == 0);
  auto before = reads;
  rec_value_now++;
  CHECK(ub_read(a, &v, 4));
  CHECK(reads == before + 1);
  before = reads, stamp++;
  CHECK(ub_read(a, &v, 4));
  CHECK(reads == before + 1);
  ub_updates.push_back({0, a, {0x12, 0x34, 0x56, 0x78}});
  ++ub_list_epoch;
  CHECK(ub_read(a, &v, 4));
  CHECK(v == 0x78563412u);
  fail_read = true;
  CHECK_FALSE(ub_read(a, &v, 4));
  fail_read = false;
  ub_updates.clear();
  ++ub_list_epoch;
}

TEST_CASE("uniform overlays skip a proven prefix and apply intersecting bytes in stream order") {
  constexpr uint64_t a = 0x200;
  ub_updates.assign(64, {1, a - 1, {7}});
  ub_updates.push_back({1, a - 1, {8, 2, 3, 4}});
  ub_updates.push_back({1, a + 2, {5, 6}});
  ub_updates.push_back({1, a + 7, {9, 8}});
  ++ub_list_epoch;
  uint8_t buf[10] = {0xAA}, word[8]{};
  buf[9] = 0xBB;
  stream_base = buf;
  auto alloc = [](uint64_t, uint64_t) { return uint64_t{1}; };
  auto full = [](uint64_t, uint64_t) { return UINT64_MAX; };
  const uint8_t expected[] = {2, 3, 5, 6, 1, 1, 1, 9};
  visits = reads = 0;
  REQUIRE(ub_overlay(a, 8, buf, alloc, 1) == 1);
  CHECK(std::memcmp(buf + 1, expected, 8) == 0);
  CHECK((buf[0] == 0xAA && buf[9] == 0xBB));
  CHECK(visits <= ub_updates.size() + 2);
  visits = 0;
  CHECK(ub_overlay(a, 8, buf, full, 1) == 1);
  CHECK((visits == 0 && reads == 1));
  REQUIRE(ub_read(a, word, 8));
  CHECK(std::memcmp(word, expected, 8) == 0);
  CHECK(visits <= ub_updates.size() + 1);
  stream_base = nullptr;
  CHECK(ub_overlay(a, 8, buf, full, 1) == UINT64_MAX);
  stream_base = buf;
  ++view;
  CHECK(ub_overlay(a, 8, buf, full, 1) == UINT64_MAX);
  REQUIRE(ub_overlay(a, 8, buf, alloc, 1) == 1);
  ++rec_value_now;
  CHECK(ub_overlay(a, 8, buf, full, 1) == UINT64_MAX);
  REQUIRE(ub_overlay(a, 8, buf, alloc, 1) == 1);
  ++ub_list_epoch;
  CHECK(ub_overlay(a, 8, buf, full, 1) == UINT64_MAX);
  CHECK(reads == 4);
  ub_first_of_recording = 63;
  ub_limit = 66;
  fail_read = true;
  REQUIRE(ub_overlay(a, 8, buf, alloc, 1) == 1);
  const uint8_t clipped[] = {2, 3, 5, 6, 0, 0, 0, 0};
  CHECK(std::memcmp(buf + 1, clipped, 8) == 0);
  CHECK_FALSE(ub_read(a, word, 8));
  fail_read = false;
  ub_limit = SIZE_MAX;
  ub_first_of_recording = 0;
  stream_base = nullptr;
  ub_updates.clear();
  ++ub_list_epoch;
}
