// Handle tables as descriptor arrays (Lichii bd0171f7; Longshot #52): a texture handle a shader reads from a table at an
// index of its own (the clustered lights' shadow maps). HandleOp::Index, TrimTrailingTees and vk_shader.cpp stage_handles
// as they are; the light table's count, so leftovers behind it name nothing (RX_VK_HANDLE_TABLE_COUNT, read once: a process
// each way); and the translation's and the draw's wiring.
#include <algorithm>
#include <array>
#include <cstring>
#include <mutex>
#include "self_run.h"
#include "gpu/render/rx_nvn.h"
#include <iostream>
#include <optional>
#include <span>
#include <utility>
using u32 = uint32_t; using s32 = int32_t; using u64 = uint64_t;
namespace Shader {
struct StorageBufferDescriptor { u32 cbuf_index, cbuf_offset, count = 1; };
struct Info {
 static constexpr size_t MAX_SSBOS{64};
 std::vector<StorageBufferDescriptor> storage_buffers_descriptors;
 std::vector<std::vector<u32>> handle_programs;
};
}
constexpr int kNvnStages = 8;
struct NvnState { nvn_p_bind_buf ubo[kNvnStages][16]{}; };
struct Stage { Shader::Info info; int nvn_stage = 0; std::vector<uint8_t> c1; };
// Synthetic c3 lives in stage_cbuf_word below. handle_banks exercises the
// submitted reads with the actual inline and bound-user callbacks.
nvn_inline_range_fn* transfer_inline_range() { return nullptr; }
nvn_user_words_fn* transfer_user_words() { return nullptr; }
// a constant bank of 64 words (c3) and space for 64 records at 0x10000
static u32 bank[64]{}, memory[2048]{};
static int cbuf_reads = 0, reads = 0, probes = 0, evaluations = 0, range_reads = 0;
static std::vector<std::pair<u64, size_t>> accesses;
static bool word0_fails = false;   // (a read that covers the table's word 0 fails: ub_read's false, its bytes zeros)
uint32_t stage_cbuf_word(const NvnState&, const Stage&, uint32_t index, uint32_t offset) {
 ++cbuf_reads;
 if (index == 0 && offset >= 0x110 && offset < 0x120) return bank[4 + (offset - 0x110) / 4];
 return index == 3 && offset / 4 < 64 ? bank[offset / 4] : 0;
}
[[maybe_unused]] static bool env_on(const char*) { return false; }
static void logf(const char*, ...) {}
static bool ub_read(uint64_t addr, void* out, size_t n) {
 ++reads;
 accesses.emplace_back(addr, n);
 std::memset(out, 0, n);
 if ((word0_fails && addr <= 0x10000 && addr + n > 0x10000) || addr < 0x10000 || addr + n > 0x10000 + sizeof memory) return false;
 std::memcpy(out, reinterpret_cast<const char*>(memory) + (addr - 0x10000), n);
 return true;
}
struct Host { void gpu_read(uint64_t addr, void* out, size_t n) { ub_read(addr, out, n); } } host_object;
[[maybe_unused]] static Host* host = &host_object;
uint32_t stage_handle(const NvnState& s, const Stage& st, uint32_t program, uint32_t element = 0);
void stage_handles(const NvnState& s, const Stage& st, uint32_t program, uint32_t count, uint32_t* out, uint64_t key = 0);
namespace Shader {
#include "cut/handle_op.inc"
;
#include "cut/handle_shader_info.inc"
}
namespace Shader::Optimization {
#include "cut/handle_texture_pass.inc"
}
static unsigned decisions;
#ifdef LS_NVN_PARITY
extern "C" nvn_handle_table_fn hos_nvn_replay_handle_table;
nvn_handle_table_fn* transfer_handle_table() { ++decisions; return hos_nvn_replay_handle_table; }
#else
nvn_handle_table_fn* transfer_handle_table() { ++decisions; return nullptr; }
#endif
// The bank_range fixture checks the real provider against every c0 word.
static bool try_shader_bank_range(const NvnState&, int stage, u32 offset, nvn_bank_range& result) {
#ifdef LS_NVN_PARITY
 if (stage == 0 && offset == 0x110) {
  ++range_reads;
  result = {bank[4] | (u64(bank[5]) << 32), bank[6]};
  return true;
 }
#else
 (void)stage; (void)offset; (void)result;
#endif
 return false;
}
#include "cut/handle_stage.inc"
static int arrays() {
 int failures = 0;
 auto eq = [&](u64 actual, u64 expected, const char* label) {
  if (actual != expected) { std::cerr << label << ": " << actual << " != " << expected << '\n'; ++failures; }
 };
 using Op = Shader::HandleOp;
 auto run = [](std::vector<u32> code, u32 element) {
  return Shader::EvaluateHandleProgram(code, [](u32, u32 o) { return o; }, [](u32 b, u32 o) { return b << 24 | o; }, element);
 };
 // Index pushes the element; programs without it are as before
 eq(run({u32(Op::Index)}, 7).value_or(~0u), 7, "Index is the element");
 eq(run({u32(Op::Immediate), 5}, 9).value_or(~0u), 5, "a program without Index ignores the element");
 eq(Shader::EvaluateHandleProgram(std::vector<u32>{u32(Op::Index)}, [](u32, u32) { return 0u; }, [](u32, u32) { return 0u; }).value_or(~0u),
    0, "the element defaults to 0");
 // entry k of a 96-byte table in storage buffer 2, its handle the first word: offset 96k
 const std::vector<u32> entry{u32(Op::Index), u32(Op::Immediate), 96, u32(Op::Mul), u32(Op::Storage), 2};
 eq(run(entry, 0).value_or(~0u), 2u << 24 | 0, "table entry 0");
 eq(run(entry, 5).value_or(~0u), 2u << 24 | 480, "table entry 5");
 // trailing Tees go (they keep the result for nothing); inner ones and the operands stay
 std::vector<u32> tees{u32(Op::Index), u32(Op::Tee), 0, u32(Op::Load), 0, u32(Op::Add), u32(Op::Tee), 1, u32(Op::Tee), 2};
 Shader::Optimization::TrimTrailingTees(tees);
 eq(tees.size(), 6, "trailing Tees trimmed, inner Tee kept");
 eq(tees.back(), u32(Op::Add), "the program ends at its last value");
 std::vector<u32> imm_tee{u32(Op::Immediate), u32(Op::Tee)};   // (an immediate whose value is the Tee opcode: an operand, kept)
 Shader::Optimization::TrimTrailingTees(imm_tee);
 eq(imm_tee.size(), 2, "an operand equal to Tee's code is not a Tee");
 // stage_handles: storage buffer 0's address in c3[0x10..0x18], the table at 0x10000, entry k's handle at 96k + 4
 NvnState s; Stage st;
 st.info.storage_buffers_descriptors = {{3, 0x10}};
 bank[4] = 0x10000; bank[5] = 0;
 for (u32 k = 0; k < 8; k++) memory[(96 * k + 4) / 4] = 0x100 + k;
 st.info.handle_programs = {{u32(Op::Index), u32(Op::Immediate), 96, u32(Op::Mul), u32(Op::Immediate), 4, u32(Op::Add),
                             u32(Op::Storage), 0}};
 u32 out[8]{};
 cbuf_reads = reads = 0;
 stage_handles(s, st, 0, 8, out);
 for (u32 k = 0; k < 8; k++) eq(out[k], 0x100 + k, "stage_handles entry k");
 eq(cbuf_reads, 2, "the storage buffer's address read once for all elements");
 eq(reads, 8, "one memory read an element");
 eq(stage_handle(s, st, 0, 3), 0x103, "stage_handle of element 3");
 eq(stage_handle(s, st, 0), 0x100, "stage_handle defaults to element 0");
 u32 none[4]{1, 1, 1, 1};
 stage_handles(s, st, 9, 4, none);
 eq(none[0] | none[3], 0, "an unknown program gives no handles");
 return failures ? 1 : 0;
}
static void table(u32 records, u32 capacity, u32 size, u32 filled) {
 std::memset(memory, 0, sizeof memory);
 bank[4] = 0x10000, bank[5] = 0, bank[6] = size;
 memory[0] = records, memory[2] = capacity;
 for (u32 k = 0; k < filled; k++) memory[(16 + 96 * k + 0x50) / 4] = 0x200 + k;   // (the frame's records and the leftovers behind them)
}
static int count(bool on) {
 int failures = 0;
 auto eq = [&](u64 actual, u64 expected, const std::string& label) {
  if (actual != expected) { std::cerr << label << ": " << actual << " != " << expected << '\n'; ++failures; }
 };
 using Op = Shader::HandleOp;
 NvnState s; Stage st;
 st.info.storage_buffers_descriptors = {{3, 0x10}};
 st.info.handle_programs = {
  {u32(Op::Index), u32(Op::Immediate), 96, u32(Op::Mul), u32(Op::Immediate), 0x60, u32(Op::Add), u32(Op::Storage), 0},   // the light table's
  {u32(Op::Index), u32(Op::Immediate), 96, u32(Op::Mul), u32(Op::Immediate), 4, u32(Op::Add), u32(Op::Storage), 0},      // a table without that header
  // a masked index, (k & 3) * 96 + 16: elements 0-2 on the light table's line, 4 and up naming live records 0-3 again
  {u32(Op::Index), u32(Op::Immediate), 3, u32(Op::And), u32(Op::Immediate), 96, u32(Op::Mul), u32(Op::Immediate), 16, u32(Op::Add),
   u32(Op::Storage), 0},
  // a nested read: the record's number read from an index list at 0x800 of the same buffer first
  {u32(Op::Index), u32(Op::Immediate), 4, u32(Op::Mul), u32(Op::Immediate), 0x800, u32(Op::Add), u32(Op::Storage), 0,
   u32(Op::Immediate), 96, u32(Op::Mul), u32(Op::Immediate), 0x60, u32(Op::Add), u32(Op::Storage), 0},
 };
 u32 out[64];
 auto handles = [&](u32 program, u32 count) { std::fill(out, out + count, 0xdeadu); stage_handles(s, st, program, count, out); };
 table(3, 64, 16 + 64 * 96 + 48, 64);
 reads = probes = evaluations = cbuf_reads = 0;
 handles(0, 64);
 eq(decisions, on ? 1 : 0, "one count decision per accepted header");
 eq(probes, 0, "linear storage offsets are known");
 eq(evaluations, 0, "one direct load per linear table entry");
 eq(cbuf_reads, on ? 3 : 2, "one address pair and the size only for a candidate");
 eq(reads, on ? 4 : 64, "one header and three current handles");
 for (u32 k = 0; k < 64; ++k)
  eq(out[k], on && k >= 3 ? 0 : 0x200 + k, "the current frame excludes old shadow handles");
 word0_fails = true;
 reads = 0;
 handles(0, 64);
 word0_fails = false;
 eq(decisions, on ? 1 : 0, "no count decision after a failed header read");
 eq(reads, on ? 65 : 64, "an unread header keeps the entire table");
 eq(out[63], 0x23f, "a failed header read keeps the last element");
 // The same descriptor at the first vertex c0 slot. The base is reused even
 // when a header read fails and every element has to be bound.
 st.info.storage_buffers_descriptors[0] = {0, 0x110};
 for (bool fail : {false, true}) {
  word0_fails = fail;
  range_reads = cbuf_reads = reads = 0;
  handles(0, 64);
#ifdef LS_NVN_PARITY
  eq(range_reads, 1, "one aligned Rust c0 range with or without a count check");
  eq(cbuf_reads, 0, "no scalar reread of the captured base");
#else
  eq(range_reads, 0, "C++ retains its scalar oracle");
  eq(cbuf_reads, on ? 3 : 2, "the scalar oracle reads each needed word");
#endif
  eq(reads, on ? (fail ? 65 : 4) : 64, "same header and handle reads in c0");
  for (u32 k = 0; k < 64; ++k)
   eq(out[k], on && !fail && k >= 3 ? 0 : 0x200 + k, "same handles in c0");
 }
 word0_fails = false;
 range_reads = cbuf_reads = reads = 0;
 eq(stage_handle(s, st, 0, 2), 0x202, "a single handle reads its current c0 address");
 eq(reads, 1, "one guest read for the single handle");
 bank[5] = 9;
 eq(stage_storage_base(s, st, 0), (u64{9} << 32) | 0x10000, "a new address retains the high word");
 bank[5] = 0;
#ifdef LS_NVN_PARITY
 eq(range_reads, 2, "one range per address, never kept across requests");
 eq(cbuf_reads, 0, "no scalar calls for either c0 address");
#else
 eq(range_reads, 0, "a standalone draw has no range provider");
 eq(cbuf_reads, 4, "two scalar reads for each address");
#endif
 st.info.storage_buffers_descriptors[0] = {0, 0x11c};
 bank[7] = 0x87654321;
 range_reads = cbuf_reads = 0;
 eq(stage_storage_base(s, st, 0), 0x87654321, "the low half survives an unavailable high half");
 eq(range_reads, 0, "a base spanning two slots cannot use a range");
 eq(cbuf_reads, 2, "the two halves are checked independently");
 st.info.storage_buffers_descriptors[0] = {0, 0x114};
 cbuf_reads = range_reads = 0;
 bank[5] = 0x10000;
 bank[6] = 0;
 bank[7] = 16 + 64 * 96 + 48;
 handles(0, 64);
 eq(range_reads, 0, "an unaligned c0 slot must use its individual words");
 eq(cbuf_reads, on ? 3 : 2, "unaligned base and optional size");
 eq(out[63], on ? 0 : 0x23f, "same last handle with an unaligned slot");
 st.info.storage_buffers_descriptors[0] = {3, 0x10};
 // 3 records of a capacity of 8, five leftovers behind them: the leftovers name nothing
 table(3, 8, 16 + 8 * 96 + 48, 8);
 reads = 0;
 handles(0, 8);
 eq(reads, on ? 4 : 8, "only the game's records are read (the header in one read and 3 handles)");
 for (u32 k = 0; k < 3; k++) eq(out[k], 0x200 + k, "a record of the frame keeps its handle (element " + std::to_string(k) + ")");
 for (u32 k = 3; k < 8; k++)
  eq(out[k], on ? 0 : 0x200 + k, "a leftover behind the count names " + std::string(on ? "nothing" : "its old slot with the switch off") +
                                 " (element " + std::to_string(k) + ")");
 // the table holds more records than the array has elements: all of them, as before
 table(8, 8, 16 + 8 * 96, 8);
 handles(0, 4);
 for (u32 k = 0; k < 4; k++) eq(out[k], 0x200 + k, "a count over the array's size cuts nothing");
 // no records this frame: nothing is named
 table(0, 8, 16 + 8 * 96, 8);
 handles(0, 8);
 for (u32 k = 0; k < 8; k++) eq(out[k], on ? 0 : 0x200 + k, "an empty table names nothing");
 // not that table: the capacity is not what the buffer holds, the count is over the capacity, no size, another layout
 table(3, 9, 16 + 8 * 96, 8);
 handles(0, 8);
 for (u32 k = 0; k < 8; k++) eq(out[k], 0x200 + k, "a capacity the buffer's size does not hold: every element");
 table(9, 8, 16 + 8 * 96, 8);
 handles(0, 8);
 for (u32 k = 0; k < 8; k++) eq(out[k], 0x200 + k, "a count over the capacity: every element");
 table(3, 8, 0, 8);
 handles(0, 8);
 for (u32 k = 0; k < 8; k++) eq(out[k], 0x200 + k, "a buffer without a size: every element");
 table(3, 8, 16 + 8 * 96, 0);
 for (u32 k = 0; k < 8; k++) memory[(96 * k + 4) / 4] = 0x300 + k;   // (handles at 96k + 4: the word at byte 4 is in no record from 16)
 handles(1, 8);
 for (u32 k = 0; k < 8; k++) eq(out[k], 0x300 + k, "a table whose handles are not inside records from byte 16: every element");
 // the count's word can't be read while the capacity's can: not taken for an empty table, every element as before
 table(3, 8, 16 + 8 * 96 + 48, 8);
 word0_fails = true;
 handles(0, 8);
 word0_fails = false;
 for (u32 k = 0; k < 8; k++) eq(out[k], 0x200 + k, "an unread count names every element (element " + std::to_string(k) + ")");
 // a masked index under a header that would pass: every element, as the program gives it (a pixel's element 5 is record 1)
 table(3, 8, 16 + 8 * 96 + 48, 0);
 for (u32 k = 0; k < 8; k++) memory[(16 + 96 * k) / 4] = 0x500 + k;
 handles(2, 8);
 for (u32 k = 0; k < 8; k++) eq(out[k], 0x500 + (k & 3), "a masked index: every element (element " + std::to_string(k) + ")");
 // a nested read under a header that would pass: every element
 table(3, 8, 16 + 8 * 96 + 48, 8);
 for (u32 k = 0; k < 8; k++) memory[(0x800 + 4 * k) / 4] = k;
 handles(3, 8);
 for (u32 k = 0; k < 8; k++) eq(out[k], 0x200 + k, "a nested read: every element (element " + std::to_string(k) + ")");
 // a single handle (no array): untouched
 table(0, 8, 16 + 8 * 96, 8);
 handles(0, 1);
 eq(out[0], 0x200, "one element is not a table");
 // An extra Tee keeps the result but forces the full interpreter. Compare all
 // guest reads as well as the output, including wrapping arithmetic and a missing binding.
 table(3, 64, 16 + 64 * 96 + 48, 64);
 st.info.storage_buffers_descriptors[0] = {0, 0x110};
 accesses.clear();
 handles(0, 64);
 const auto direct_c0 = accesses;
 const auto values_c0 = std::to_array(out);
 auto& generic = st.info.handle_programs[0];
 generic.insert(generic.end(), {u32(Op::Tee), 0});
 range_reads = cbuf_reads = 0;
 accesses.clear();
 handles(0, 64);
 eq(accesses == direct_c0, true, "the c0 range preserves generic guest read order and sizes");
 eq(std::to_array(out) == values_c0, true, "the c0 range preserves interpreted handles");
#ifdef LS_NVN_PARITY
 eq(range_reads, 1, "an interpreted array captures one aligned c0 base");
 eq(cbuf_reads, on ? 1 : 0, "only the independent table size can require a scalar read");
#endif
 generic.resize(9);
 st.info.storage_buffers_descriptors[0] = {3, 0x10};
 for (u32 stride : {0u, 96u, UINT32_MAX - 3}) {
  for (u32 binding : {0u, 1u, 64u, UINT32_MAX}) {
   auto& code = st.info.handle_programs[0];
   code[2] = stride;
   code[8] = binding;
   accesses.clear();
   handles(0, 64);
   const auto direct = accesses;
   const auto values = std::to_array(out);
   code.insert(code.end(), {u32(Op::Tee), 0});
   probes = evaluations = 0;
   accesses.clear();
   handles(0, 64);
   eq(accesses == direct, true, "same guest addresses and sizes in order");
   eq(std::to_array(out) == values, true, "direct storage reads match the interpreter");
   if (binding == 0 && stride == 96) {
    eq(probes, on ? 4 : 0, "generic layout still probes offsets");
    eq(evaluations, on ? 3 : 64, "generic program still evaluated per element");
   }
   code.resize(9);
  }
 }
 return failures ? 1 : 0;
}
static int run_case(const char* c) {
    const std::string k = c;
    return k == "arrays" ? arrays() : count(k == "on");
}

TEST_CASE("handle programs, stage_handles, and the light table's count") {
    CHECK(run_self("arrays").status == 0);
    for (const char* v : {(const char*)nullptr, "1", "0"}) {
        CAPTURE(v ? v : "unset");
        ScopedEnv e("RX_VK_HANDLE_TABLE_COUNT", v);
        const SelfRun r = run_self(v && !std::strcmp(v, "0") ? "off" : "on");
        CHECK_MESSAGE(r.status == 0, r.out);
    }
}
#ifdef LS_NVN_PARITY
TEST_CASE("record padding and 64-bit bounds match the original division") {
 for (u32 first : {0u, 15u, 16u, 19u, 20u, 96u, 111u, 112u, UINT32_MAX})
  for (u32 stride : {0u, 1u, 3u, 4u, 8u, 96u, UINT32_MAX - 16u, UINT32_MAX})
   for (u32 cap : {0u, 1u, 3u, 64u, 1024u, UINT32_MAX})
    for (u32 n : {0u, 1u, cap, cap + 1u, UINT32_MAX}) {
     const u64 low = 16 + u64(stride) * cap;
     for (u64 size : {u64(0), u64(15), u64(16), low - 1, low, low + stride - 1, low + stride, UINT64_MAX}) {
      const auto expected = handle_table_live(64, first, first + stride, size, n, cap);
      CHECK(hos_nvn_replay_handle_table(64, first, first + stride, size, n, cap) == expected);
     }
    }
}
#endif
LS_SELF_MAIN(run_case)
