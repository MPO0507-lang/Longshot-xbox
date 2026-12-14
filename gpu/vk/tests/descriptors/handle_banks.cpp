// The texture/image handle readers (vk_shader.cpp stage_cbuf_word, descriptor_handle; vk_draw.cpp handle_of: cut) over
// synthetic constant banks: inline c1, bound user banks as the stream's place sees them (ub_read, never the game's
// memory now), the driver's c0/c2, bounds, shifts, secondary words, and the VM's handle programs.
#include "check.h"
#include "std_all.h"
#include "gpu/render/rx_nvn.h"
constexpr int kNvnStages = 8;
struct NvnState {
  nvn_p_bind_buf ubo[kNvnStages][16]{};
  uint64_t tex[kNvnStages][128]{}, img[kNvnStages][32]{}, samp[kNvnStages][128]{};
};
struct Stage { int nvn_stage = 2; std::vector<uint8_t> c1; };
namespace Shader {
struct TextureDescriptor {
  uint32_t handle_program = ~0U, cbuf_index = 1, cbuf_offset = 0, size_shift = 3;
  bool has_secondary = false, shift_single_word = false;
  uint32_t shift_left = 0, secondary_cbuf_index = 3, secondary_cbuf_offset = 0, secondary_shift_left = 8;
};
struct ImageDescriptor { uint32_t handle_program = ~0U, cbuf_index = 1, cbuf_offset = 0, size_shift = 3; };
}  // namespace Shader
static unsigned scalar, pairs, word_lookups, ranges;
static std::vector<uint32_t> scalar_offsets;
uint32_t shader_bank_word(const NvnState& s, int bank, int stage, uint32_t offset) {
  ++scalar;
  if (bank == 0) scalar_offsets.push_back(offset);
  if (stage < 0 || stage >= kNvnStages || offset >= 0xA00 || (offset & 3)) return 0;
  if (bank == 2 && offset == 0x168) return uint32_t(s.tex[stage][0]);
  if (bank == 2 && offset == 0x170) return uint32_t(s.tex[stage][1]);
  if (bank == 2 && offset == 0x568) return uint32_t(s.samp[stage][0]);
  if (bank == 2 && offset == 0x570) return uint32_t(s.samp[stage][1]);
  return bank == 0 || bank == 2 ? 0x1000U + uint32_t(bank * 256 + stage * 16) + offset : 0;
}
uint8_t recorded[32]{}, live_bytes[32]{};
int recorded_reads = 0, live_reads = 0, vm_reads = 0;
static std::vector<uint64_t> read_order;
static bool invalid_read;
void ub_read(uint64_t addr, void* out, size_t n) {
  ++recorded_reads;
  read_order.push_back(addr);
  if (n != 4 || addr < 4096 || addr > 4096 + sizeof recorded - n) {
    invalid_read = true;
    return;
  }
  memcpy(out, recorded + addr - 4096, n);
}
struct Host { void gpu_read(uint64_t addr, void* out, size_t n) { ++live_reads, memcpy(out, live_bytes + addr - 4096, n); } } host_object;
Host* host = &host_object;
uint32_t stage_handle(const NvnState&, const Stage&, uint32_t program, uint32_t element = 0) { return ++vm_reads, 0xABC000U + program + (element << 12); }
#ifdef LS_NVN_PARITY
extern "C" nvn_handle_pair_fn hos_nvn_replay_handle_pair;
extern "C" nvn_inline_range_fn hos_nvn_replay_inline_range;
extern "C" nvn_user_words_fn hos_nvn_replay_user_words;
nvn_inline_range_fn* transfer_inline_range() { return hos_nvn_replay_inline_range; }
nvn_user_words_fn* transfer_user_words() { return hos_nvn_replay_user_words; }
nvn_handle_pair_fn* transfer_handle_pair() { ++pairs; return hos_nvn_replay_handle_pair; }
#else
nvn_handle_pair_fn* transfer_handle_pair() { return nullptr; }
nvn_inline_range_fn* transfer_inline_range() { return nullptr; }
nvn_user_words_fn* transfer_user_words() { return nullptr; }
#endif
// The provider itself is checked by descriptors_bank_range_rust against all c0 words.
bool try_shader_bank_range(const NvnState&, int stage, uint32_t off, nvn_bank_range& slot) {
#ifdef LS_NVN_PARITY
  if (stage >= 0 && stage < kNvnStages && off < 0xA00 && !(off & 15)) {
    ++ranges;
    const uint32_t low = 0x1000u + uint32_t(stage * 16) + off;
    slot = {low | (uint64_t{low + 4} << 32), low + 8};
    return true;
  }
#else
  (void)stage; (void)off; (void)slot;
#endif
  return false;
}
nvn_bank_range shader_bank_range(const NvnState&, int stage, uint32_t off) { return {uint64_t(stage), off}; }
#include "cut/hb_readers.inc"
#include "cut/stage_storage_range.inc"
#include "cut/hb_handle_of.inc"
#include "cut/hb_descriptor_handles.inc"

TEST_CASE("handles read from every kind of bank") {
  NvnState s;
  Stage st;
  st.c1.resize(16);
  for (uint32_t off = 0; off < 16; off += 4) {
    uint32_t v = 1 + off;
    memcpy(st.c1.data() + off, &v, 4), v = 2 + off, memcpy(recorded + off, &v, 4), v = 3 + off, memcpy(live_bytes + off, &v, 4);
  }
  s.ubo[2][0] = {2, 0, 4096, 16};
  Shader::TextureDescriptor t;
  Shader::ImageDescriptor i;
  auto all = [&](uint32_t bank, uint32_t offset, uint32_t want, const char* label) {
    INFO(label);
    t = {}, i = {}, t.cbuf_index = i.cbuf_index = bank, t.cbuf_offset = i.cbuf_offset = offset;
    CHECK(handle_of(s, st, t, 0) == want);
    CHECK(handle_of(s, st, i, 0) == want);
    CHECK(descriptor_handle(s, st, t) == want);
    CHECK(descriptor_handle(s, st, i) == want);
  };
  all(1, 4, 5, "inline c1");
  all(3, 4, 6, "bound user bank");
  all(0, 4, shader_bank_word(s, 0, 2, 4), "driver c0");
  all(2, 4, shader_bank_word(s, 2, 2, 4), "driver c2");
  all(1, 13, 0, "short inline");
  all(3, 13, 0, "bounded user");
  all(4, 0, 0, "unbound user");
  CHECK(stage_storage_range(s, st, 0, 0x410).size == 0x410);
  CHECK(stage_storage_range(s, st, 1, 0).addr == (1ull | (5ull << 32)));
  const auto start = recorded_reads;
  const auto user = stage_storage_range(s, st, 3, 0);
  CHECK(user.addr == (2ull | (6ull << 32)));
  CHECK(user.size == 10);
  CHECK(recorded_reads == start + 3);
  CHECK(stage_storage_range(s, st, 3, 8).size == 0);
  CHECK(recorded_reads == start + 5);
  all(19, 0, 0, "unsupported bank");
  s.ubo[2][0].size = 0, all(3, 12, 14, "unsized binding"), s.ubo[2][0].size = 16;
  t = {}, t.shift_single_word = true, t.shift_left = 2;
  CHECK(descriptor_handle(s, st, t) == 1U << 2);
  CHECK(handle_of(s, st, t, 1) == 9U << 2);
  t = {}, t.has_secondary = true;
  CHECK(descriptor_handle(s, st, t) == (1U | (2U << 8)));
  CHECK(handle_of(s, st, t, 1) == (9U | (10U << 8)));
  t.cbuf_index = 0, t.secondary_cbuf_index = 1;
  CHECK(descriptor_handle(s, st, t) == (shader_bank_word(s, 0, 2, 0) | (1U << 8)));
  t.secondary_cbuf_index = 2;
  CHECK(descriptor_handle(s, st, t) == (shader_bank_word(s, 0, 2, 0) | (shader_bank_word(s, 2, 2, 0) << 8)));
  st.nvn_stage = -1, all(3, 0, 0, "invalid user stage"), st.nvn_stage = 2;
  t = {}, i = {}, t.handle_program = i.handle_program = 3;
  const int before = recorded_reads + live_reads;
  CHECK(handle_of(s, st, t, 9) == 0xABC003U + (9U << 12));
  CHECK(descriptor_handle(s, st, t) == 0xABC003);
  CHECK(descriptor_handle(s, st, i) == 0xABC003);
  CHECK(vm_reads == 3);
  CHECK(recorded_reads + live_reads == before);
  CHECK(live_reads == 0);
  CHECK_FALSE(invalid_read);
}

TEST_CASE("two c2 words form one handle for variant lookup and array binding") {
  NvnState s;
  Stage st;
  s.tex[2][0] = 0x10000000b, s.tex[2][1] = 13;
  s.samp[2][0] = 17, s.samp[2][1] = 0x200000013;
  Shader::TextureDescriptor d{};
  d.cbuf_index = d.secondary_cbuf_index = 2;
  d.has_secondary = true;
  d.cbuf_offset = 0x168, d.secondary_cbuf_offset = 0x568;
  d.shift_left = 1, d.secondary_shift_left = 20;
  scalar = pairs = 0;
  CHECK(descriptor_handle(s, st, d) == (22u | (17u << 20)));
  CHECK(handle_of(s, st, d, 1) == (26u | (19u << 20)));
#ifdef LS_NVN_PARITY
  CHECK(pairs == 2);
  CHECK(scalar == 0);
#else
  CHECK(scalar == 4);
  CHECK(pairs == 0);
#endif
  d.secondary_shift_left = 32;
  CHECK(descriptor_handle(s, st, d) == 0);
  d.secondary_shift_left = 20;
  st.nvn_stage = -1;
  CHECK(handle_of(s, st, d, 0) == 0);
}

TEST_CASE("draw and shader addresses use one aligned c0 slot or two independent words") {
  NvnState s;
  Stage st;
  for (int stage = -1; stage <= kNvnStages; ++stage) {
    st.nvn_stage = stage;
    for (uint32_t off : {0x40u, 0x60u, 0x70u, 0x110u, 0x114u, 0x881u, 0x9f0u, 0x9fcu, 0xa00u, UINT32_MAX - 3u}) {
      const auto lo = shader_bank_word(s, 0, stage, off);
      const auto hi = shader_bank_word(s, 0, stage, off + 4u);
      scalar_offsets.clear();
      ranges = word_lookups = 0;
      CHECK(turf_list_address(s, st, off) == (lo | uint64_t{hi} << 32));
#ifdef LS_NVN_PARITY
      const bool aligned = stage >= 0 && stage < kNvnStages && off < 0xa00 && !(off & 15);
#else
      const bool aligned = false;
#endif
      CHECK(ranges == unsigned(aligned));
      CHECK(word_lookups == (aligned ? 0u : 2u));
      if (aligned) CHECK(scalar_offsets.empty());
      else CHECK((scalar_offsets == std::vector<uint32_t>{off, off + 4u}));
    }
  }
}

TEST_CASE("storage descriptors preserve word bounds and submitted read order") {
  NvnState s;
  Stage st;
  for (uint32_t i = 0; i < sizeof recorded; ++i) recorded[i] = uint8_t(17 + 3 * i);
  for (uint32_t index : {1u, 3u, 18u}) {
    for (uint32_t size = 0; size <= 20; ++size) {
      if (index == 1) st.c1.assign(recorded, recorded + size);
      else s.ubo[2][index - 3] = {2, int(index - 3), 4096, size};
      for (uint32_t off : {0u, 1u, 4u, 8u, 17u, UINT32_MAX - 7u, UINT32_MAX - 3u}) {
        if (index != 1 && !size && off > 17) continue;
        read_order.clear();
        const auto lo = stage_cbuf_word(s, st, index, off);
        const auto hi = stage_cbuf_word(s, st, index, off + 4);
        const auto address_reads = read_order;
        const auto length = stage_cbuf_word(s, st, index, off + 8);
        const auto expected = read_order;
        read_order.clear();
        word_lookups = 0;
        CHECK(stage_storage_address(s, st, index, off) == (lo | uint64_t{hi} << 32));
        CHECK(read_order == address_reads);
#ifdef LS_NVN_PARITY
        CHECK(word_lookups == 0);
#else
        CHECK(word_lookups == 2);
#endif
        word_lookups = 0;
        read_order.clear();
        const auto got = stage_storage_range(s, st, index, off);
        CHECK(got.addr == (lo | uint64_t{hi} << 32));
        CHECK(got.size == length);
        CHECK(read_order == expected);
        CHECK_FALSE(invalid_read);
#ifdef LS_NVN_PARITY
        CHECK(word_lookups == 0);
#else
        CHECK(word_lookups == 3);
#endif
      }
    }
  }
}

TEST_CASE("address-only reads do not touch the length, stale bindings or invalid stages") {
  NvnState s;
  Stage st;
  invalid_read = false;
  for (uint32_t i = 0; i < sizeof recorded; ++i) recorded[i] = uint8_t(i);
  s.ubo[2][0] = {2, 0, 4096, 12};
  read_order.clear();
  CHECK(stage_storage_address(s, st, 3, 0) == 0x0706050403020100ull);
  CHECK((read_order == std::vector<uint64_t>{4096, 4100}));
  s.ubo[2][0] = {2, 0, 4112, 4};
  read_order.clear();
  CHECK(stage_storage_address(s, st, 3, 0) == 0x13121110ull);
  CHECK((read_order == std::vector<uint64_t>{4112}));
  read_order.clear();
  for (int stage : {-1, 2, kNvnStages}) {
    st.nvn_stage = stage;
    for (uint32_t index : {3u, 18u, 19u, UINT32_MAX}) {
      if (stage == 2 && index == 3) continue;
      CHECK(stage_storage_address(s, st, index, 0) == 0);
    }
  }
  CHECK(read_order.empty());
  CHECK_FALSE(invalid_read);
}
