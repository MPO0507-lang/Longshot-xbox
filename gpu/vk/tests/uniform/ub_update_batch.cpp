// flush_ub_updates (vk_replay.cpp, cut) over a recording stand-in that applies each command to memory: a recording's
// uniform updates land in stream order as one copy behind one barrier, split where bytes overlap, the buffer changes,
// the stream moves or is full; bytes no import holds go to the CPU.
#define VK_NO_PROTOTYPES
#include <vulkan/vulkan_core.h>
#include "check.h"
#include "std_all.h"
#include "gpu/render/rx_nvn.h"
#include <iterator>
namespace mkwvk {
#include "cut/dw_buffer_ref.inc"
;
const VkCommandBuffer cb = (VkCommandBuffer)(uintptr_t)7;
constexpr uint64_t kPool = 0x40000, kBase[2] = {0x100000, 0x200000}, kStream = 1 << 20;   // (two imports, a gap between)
std::vector<uint8_t> memory[2], want[2], stream_bytes[2];
VkBuffer pool_buffer(int i) { return (VkBuffer)(uintptr_t)(0x100 + i); }
VkBuffer stream_buffer(int i) { return (VkBuffer)(uintptr_t)(0x900 + i); }
int pool_of(VkBuffer b) { return b == pool_buffer(0) ? 0 : b == pool_buffer(1) ? 1 : -1; }
BufferRef gpu_buffer_bind(uint64_t gpu, uint64_t n, bool write) {
  REQUIRE(write);
  for (int i = 0; i < 2; i++)
    if (gpu >= kBase[i] && gpu - kBase[i] < kPool && n <= kPool - (gpu - kBase[i])) return {pool_buffer(i), gpu - kBase[i], n, 0};
  return {};
}
uint64_t gpu_pool_piece(uint64_t gpu, uint64_t n, bool& in_pool) {
  in_pool = false;
  for (int i = 0; i < 2; i++)
    if (gpu >= kBase[i] && gpu - kBase[i] < kPool) return in_pool = true, std::min<uint64_t>(n, kPool - (gpu - kBase[i]));
  return n;
}
int stream_now;   // (the stream moves to its second buffer at stream_move_at)
uint64_t stream_used, stream_move_at;
bool stream_full;
BufferRef stream_copy(const void* src, uint64_t n) {
  if (stream_full || !n) return {};
  uint64_t at = (stream_used + 255) & ~255ull;
  if (stream_move_at && !stream_now && at + n > stream_move_at) stream_now = 1, at = 0;
  if (at + n > kStream) return {};
  memcpy(stream_bytes[stream_now].data() + at, src, n);
  stream_used = at + n;
  return {stream_buffer(stream_now), at, n, 0};
}
unsigned cpu_writes, barriers, updates, hazards, region_overlaps;
void guest_cpu_write(uint64_t, const void*, uint64_t) { ++cpu_writes; }
struct Range { int pool; uint64_t lo, hi; };
std::vector<Range> pending;   // (written since the last full barrier)
std::vector<unsigned> copy_regions;
void wrote(int pool, uint64_t lo, uint64_t hi) {
  for (const Range& r : pending) hazards += r.pool == pool && lo < r.hi && r.lo < hi;
  pending.push_back({pool, lo, hi});
}
namespace rec {
void rx_vkCmdPipelineBarrier2(VkCommandBuffer cmd, const VkDependencyInfo* d) {
  REQUIRE((cmd == cb && d->memoryBarrierCount == 1));
  const auto& b = *d->pMemoryBarriers;
  if ((b.srcStageMask & b.dstStageMask & VK_PIPELINE_STAGE_2_ALL_COMMANDS_BIT) &&
      (b.srcAccessMask & b.dstAccessMask & VK_ACCESS_2_MEMORY_WRITE_BIT)) pending.clear();
  ++barriers;
}
void rx_vkCmdUpdateBuffer(VkCommandBuffer cmd, VkBuffer target, VkDeviceSize offset, VkDeviceSize n, const void* data) {
  const int pool = pool_of(target);
  REQUIRE((cmd == cb && pool >= 0 && n && n <= 65536 && !(offset & 3) && !(n & 3) && offset + n <= kPool));
  wrote(pool, offset, offset + n), ++updates;
  memcpy(memory[pool].data() + offset, data, n);
}
void rx_vkCmdCopyBuffer(VkCommandBuffer cmd, VkBuffer src, VkBuffer target, uint32_t count, const VkBufferCopy* r) {
  const int pool = pool_of(target), from = src == stream_buffer(0) ? 0 : src == stream_buffer(1) ? 1 : -1;
  REQUIRE((cmd == cb && pool >= 0 && from >= 0 && count));
  copy_regions.push_back(count);
  for (uint32_t i = 0; i < count; i++)
    for (uint32_t j = 0; j < i; j++)
      region_overlaps += r[i].dstOffset < r[j].dstOffset + r[j].size && r[j].dstOffset < r[i].dstOffset + r[i].size;
  for (uint32_t i = count; i-- > 0;) {   // (last region first: undefined order in Vulkan, so a lost update shows)
    REQUIRE((r[i].size && r[i].srcOffset + r[i].size <= kStream && r[i].dstOffset + r[i].size <= kPool));
    wrote(pool, r[i].dstOffset, r[i].dstOffset + r[i].size);
    memcpy(memory[pool].data() + r[i].dstOffset, stream_bytes[from].data() + r[i].srcOffset, r[i].size);
  }
}
}  // namespace rec
std::atomic<int64_t> st_barriers_left_out{0}, st_barriers_made{0};
VkCommandBuffer last_barrier_cmd{};
uint64_t last_barrier_epoch = 0;
bool env_on(const char*) { return false; }
struct GprofSpan { int items = 0; uint64_t bytes = 0; GprofSpan(VkCommandBuffer, const char*) {} };
constexpr uint32_t kRbWriterUb = 0x10000;
void memory_writer_note(uint32_t, uint64_t) {}
#include "cut/ub_update_struct.inc"
};
constexpr int kNvnStages = 8;
#include "cut/ub_lifecycle.inc"
std::deque<UbUpdate> ub_control;
#include "cut/ub_history.inc"
#ifdef LS_NVN_PARITY
extern "C" {
#include "cut/ub_owner_defs.inc"
}
#include "cut/ub_owner_table.inc"
#endif
size_t ub_first_of_recording = 0;
#include "cut/inline_work_note.inc"
thread_local uint64_t work_epoch = 0;
thread_local bool other_work_since_barrier = true;
bool gprof_glue_on() { return false; }
GprofGlue::GprofGlue(VkCommandBuffer c, const char* l) : cmd(c), label(l) {}
GprofGlue::~GprofGlue() {}
}  // namespace mkwvk
#include "cut/inline_work_wrappers.inc"
namespace mkwvk {
void full_barrier(VkCommandBuffer cmd, const char* why = "barrier (other)");
#include "cut/inline_full_barrier.inc"
void u8_writes_note_gpu(uint64_t, uint64_t, const uint8_t* = nullptr) {}
size_t searches;
#ifdef LS_NVN_PARITY
extern "C" nvn_ub_slot_fn hos_nvn_replay_ub_slot;
nvn_ub_slot_fn* transfer_ub_slot() { ++searches; return hos_nvn_replay_ub_slot; }
#else
nvn_ub_slot_fn* transfer_ub_slot() { ++searches; return nullptr; }
#endif
#include "cut/ub_batch.inc"

TEST_CASE("ordered uniform writes need no second index and a late insert keeps stream order") {
  UbBatch b;
  auto add = [&](uint64_t at, uint64_t n) {
    return ub_batch_add(b, stream_buffer(0), pool_buffer(0), 256 * b.regions.size(), at, n);
  };
  searches = 0;
  for (int i = 0; i < 80; ++i) REQUIRE(add(0x1000 + i * 0x140 + (i % 5 == 0), 0x100 + (i % 3)));
  CHECK(searches == 0);
  CHECK(b.held.capacity() == 0);
  CHECK_FALSE(add(b.regions.back().dstOffset, 1));
  CHECK(b.held.capacity() == 0);
  REQUIRE(add(0x1101, 0x3f));
  CHECK(searches == 1);
  CHECK_FALSE(add(0x1100, 1));
  CHECK_FALSE(add(0x10ff, 2));
  CHECK_FALSE(add(0x113f, 2));
  REQUIRE(add(0x1000, 1));
  REQUIRE(add(0x10000, 4));
  CHECK_FALSE(add(0x1101, 1));
  REQUIRE(b.regions.size() == 83);
  for (int i = 0; i < 80; ++i) CHECK(b.regions[i].dstOffset == uint64_t(0x1000 + i * 0x140 + (i % 5 == 0)));
  CHECK(b.regions[80].dstOffset == 0x1101);
  CHECK(b.regions[81].dstOffset == 0x1000);
  CHECK(b.regions[82].dstOffset == 0x10000);
}

TEST_CASE("a uniform insert must miss every earlier destination byte") {
  const std::vector<nvn_bank_range> held{{2, 5}, {7, 4}, {18, 8}, {31, 1}};
  for (uint64_t at = 0; at < 36; ++at) {
    for (uint64_t k = 1; k <= 32; ++k) {
      size_t want = 0;
      for (const auto& r : held) {
        if (at < r.addr + r.size && r.addr < at + k) {
          want = SIZE_MAX;
          break;
        }
        if (r.addr < at) ++want;
      }
      CHECK(ub_batch_slot(held, at, k) == want);
    }
  }
}

uint8_t seed;
void reset() {
  pending.clear(), copy_regions.clear();
  ub_updates.trim(NVN_UB_REWIND, 0);
  barriers = updates = hazards = region_overlaps = cpu_writes = 0;
  stream_now = 0, stream_used = stream_move_at = 0, stream_full = false;
  ub_first_of_recording = 0, last_barrier_cmd = VK_NULL_HANDLE, seed = 0;
  for (int i = 0; i < 2; i++) memory[i].assign(kPool, 0), want[i].assign(kPool, 0), stream_bytes[i].assign(kStream, 0);
}
// n bytes at off of pool 0/1 (2: the gap no import holds), bytes unlike every other update's
void update(int pool, uint64_t off, uint64_t n) {
  std::vector<uint8_t> b(n);
  ++seed;
  for (uint64_t i = 0; i < n; i++) b[i] = (uint8_t)(seed * 37 + i * 3 + 1);
  if (pool < 2) memcpy(want[pool].data() + off, b.data(), std::min(n, kPool - off));
  ub_updates.append(1, pool < 2 ? kBase[pool] + off : 0x180000 + off, b.data(), uint32_t(b.size()));
}
void flush(const char* name, std::vector<unsigned> regions, unsigned want_updates = 0, unsigned want_cpu = 0) {
  INFO(name);
  flush_ub_updates(cb);
  CHECK(region_overlaps == 0);
  CHECK(hazards == 0);   // (two writes of the same bytes with no barrier between)
  CHECK((memory[0] == want[0] && memory[1] == want[1]));
  CHECK(copy_regions == regions);
  CHECK(updates == want_updates);
  CHECK(cpu_writes == want_cpu);
  CHECK(barriers == regions.size() + want_updates + 1);
}
}  // namespace mkwvk

TEST_CASE("uniform updates: one copy behind one barrier, split in stream order") {
  using namespace mkwvk;
#ifdef LS_NVN_PARITY
  static const nvn_replay_ops host{};
  REQUIRE(replay_lifecycle.install(&lifecycle, sizeof lifecycle, &host));
#endif
  reset();
  for (int i = 0; i < 80; i++) update(0, 0x1000 + i * 0x140 + (i % 5 == 0), 0x100 + (i % 3));
  flush("80 updates of different bytes", {80});
  reset();
  update(0, 0x40, 16), update(0, 0x80, 16);
  ub_first_of_recording = 1;
  std::fill(want[0].begin() + 0x40, want[0].begin() + 0x50, 0);
  flush("the recording's window", {1});
  reset();
  update(0, 0x40, 16), update(0, 0x80, 16), update(0, 0x50, 16), update(0, 0x48, 64), update(0, 0x200, 8), update(0, 0x40, 16);
  flush("overlapping updates", {3, 2, 1});
  reset();
  for (int i = 0; i < 4; i++) update(0, 0x100, 64);
  flush("one range written four times", {1, 1, 1, 1});
  reset();
  update(0, 0x100, 64), update(0, 0xfd, 4), update(0, 0x13f, 5), update(0, 0x90, 0x200);
  flush("partial overlaps", {1, 2, 1});
  reset();
  update(0, 0x40, 16), update(0, 0x80, 16), update(1, 0x40, 16), update(1, 0x80, 16), update(0, 0x100, 16);
  flush("two buffers", {2, 2, 1});
  reset();
  update(0, 0x1000, 0x10000 + 0x30);
  flush("more than 64 KB", {2});
  reset();
  update(0, kPool - 8, 16), update(2, 0x100, 16);
  flush("no import", {1}, 0, 2);
  reset();
  stream_move_at = 0x300;
  for (int i = 0; i < 6; i++) update(0, 0x1000 + i * 0x100, 0x80);
  flush("the stream moves", {3, 3});
  reset();
  update(0, 0x40, 16), update(0, 0x80, 16);
  flush_ub_updates(cb);
  ub_first_of_recording = 2, stream_full = true;
  update(0, 0x48, 16), update(0, 0x40, 16);
  flush("a full stream", {2}, 2);
}
