// parse_code (vk_shader.cpp): a word past a program's end that decodes as a branch outside it ends the capture there
// instead of refusing the program; a program that branches over such a word is still refused for it; programs over 1 MiB
// (compute 79116b290d46542f, 0x104680 bytes) translate, and branches more than 8 MiB of lowered code apart become JMP/JCAL.
#include "check.h"
#include "std_all.h"
#include "gpu/render/rx_nvn.h"
#include <span>
#include "shader_recompiler/frontend/ampere/lower_to_maxwell.h"
#include "shader_recompiler/frontend/ampere/program_address_map.h"
#include "shader_recompiler/frontend/ampere/program_capture.h"
#include "shader_recompiler/program_header.h"
#include "program_hooks.h"   // (a program's code words, which Code keeps for the mods' hooks)

static std::vector<std::string> logged;
void logf(const char* fmt, ...) {
    char line[1024];
    va_list ap;
    va_start(ap, fmt);
    std::vsnprintf(line, sizeof line, fmt, ap);
    va_end(ap);
    logged.push_back(line);
}
struct { bool native_mma = false; } dev;

static unsigned hashes;
static const uint8_t* parsed_area;
static struct { int (*gpu_read)(uint64_t, void*, uint64_t); } guest, *host = &guest;
#ifdef LS_NVN_PARITY
extern "C" nvn_stage_end_fn hos_nvn_replay_stage_end;
extern "C" nvn_code_key_fn hos_nvn_replay_code_key;
extern "C" nvn_stage_info_fn hos_nvn_replay_stage_info;
extern "C" nvn_mesh_registers_fn hos_nvn_mesh_registers;
static bool rust = true;
nvn_mesh_registers_fn* transfer_mesh_registers() { return rust ? hos_nvn_mesh_registers : nullptr; }
nvn_stage_end_fn* transfer_stage_end() { return rust ? hos_nvn_replay_stage_end : nullptr; }
nvn_code_key_fn* transfer_code_key() { return rust ? hos_nvn_replay_code_key : nullptr; }
nvn_stage_info_fn* transfer_stage_info() { return rust ? hos_nvn_replay_stage_info : nullptr; }
#else
nvn_stage_end_fn* transfer_stage_end() { return nullptr; }
nvn_code_key_fn* transfer_code_key() { return nullptr; }
nvn_stage_info_fn* transfer_stage_info() { return nullptr; }
nvn_mesh_registers_fn* transfer_mesh_registers() { return nullptr; }
#endif

#include "cut/shader_parse_code.inc"

using Shader::Ampere::Instruction;
static Instruction insn(uint32_t a, uint32_t b, uint32_t c, uint32_t d) {
    Instruction i{};
    i.words[0] = a, i.words[1] = b, i.words[2] = c, i.words[3] = d;
    return i;
}
static const Instruction exit_p0 = insn(0x0000094d, 0, 0x03800000, 0x000fea00);   // @P0 EXIT
static const Instruction exit_pt = insn(0x0000794d, 0, 0x03800000, 0x000fea00);   // EXIT
static const Instruction nop = insn(0x00007918, 0, 0, 0x000fc000);
// a branch-class word (BRA 0x947, CALL.REL 0x944: 50-bit offset at bit 32; BSSY 0x945: 32-bit) at instruction `at`
// whose offset in bytes from the next instruction is `rel`
static Instruction branch(uint32_t op, int64_t rel, uint32_t predicate = 7) {
    const uint64_t r = static_cast<uint64_t>(rel);
    return insn(op | (predicate << 12), static_cast<uint32_t>(r), 0x03800000 | static_cast<uint32_t>((r >> 32) & 0x3ffff),
                0x000fea00);
}
static Instruction bra(int64_t at, int64_t to, uint32_t predicate = 7) { return branch(0x947, to * 16 - (at * 16 + 16), predicate); }

struct Package { std::vector<uint8_t> ctl, area; };
// A stage's package as the game's memory holds it: the control section (magic, code length +0x38, c1 at +0x40..+0x44,
// stage +0x56, a compute stage's workgroup +0x58) and the code area: a graphics stage's 128-byte header, the
// instructions, then 64 bytes of c1 constants
static Package package(uint16_t stage, const std::vector<Instruction>& code) {
    Package p;
    const uint32_t hdr = stage == 5 ? 0 : kAmpereHeader;
    p.area.assign(hdr, 0);
    if (hdr) p.area[1] = 5 << 2;   // (common0.shader_type 5, a pixel program: bits 10..14)
    for (const Instruction& i : code) {
        const uint8_t* b = reinterpret_cast<const uint8_t*>(&i);
        p.area.insert(p.area.end(), b, b + sizeof i);
    }
    const uint32_t len = static_cast<uint32_t>(p.area.size());
    for (uint32_t k = 0; k < 64; k++) p.area.push_back(static_cast<uint8_t>(0x40 + k));
    const uint32_t end = static_cast<uint32_t>(p.area.size()), one = 1;
    p.ctl.assign(kControlSize, 0);
    std::memcpy(p.ctl.data(), &kControlMagic, 4);
    std::memcpy(p.ctl.data() + 0x38, &len, 4);
    std::memcpy(p.ctl.data() + 0x40, &len, 4);
    std::memcpy(p.ctl.data() + 0x44, &end, 4);
    std::memcpy(p.ctl.data() + 0x56, &stage, 2);
    if (stage == 5) for (int k = 0; k < 3; k++) std::memcpy(p.ctl.data() + 0x58 + 4 * k, &one, 4);
    return p;
}
static Code parse(const Package& p) {
    return parse_code(p.ctl.data(), p.area, code_key(p.ctl.data(), p.area.data(), uint32_t(p.area.size())));
}

TEST_CASE("creation hashes a complete stage once and discards a partial area") {
    static Package p;
    static bool partial;
    static unsigned reads;
    guest.gpu_read = [](uint64_t at, void* dst, uint64_t n) {
        ++reads;
        const auto& src = at == 1 ? p.ctl : p.area;
        if (n != src.size()) return 0;
        const bool short_read = partial && at == 2;
        std::memcpy(dst, src.data(), n - short_read);
        return int(!short_read);
    };
    for (uint16_t stage : {0, 1, 5, 6, 7}) {
        p = package(stage, {nop, nop, exit_pt});
        partial = false;
        hashes = reads = 0;
        const auto head = read_code_head({2, 1});
        REQUIRE(head.ok);
        CHECK(reads == 2);
        CHECK(hashes == 1);
        CHECK(head.stage == stage);
        CHECK(head.key == hash_bytes(p.area.data(), p.area.size(), hash_bytes(p.ctl.data(), kControlSize)));
        CHECK(head.has_words == (stage == 1));
        if (stage == 1) CHECK(head.words.has(0x43424140u));
        if (stage != 5) CHECK(std::memcmp(head.sph, p.area.data(), sizeof head.sph) == 0);
        partial = true;
        hashes = reads = 0;
        CHECK_FALSE(read_code_head({2, 1}).ok);
        CHECK(reads == 2);
        CHECK(hashes == 0);
        p.ctl[0] = 0;
        reads = 0;
        CHECK_FALSE(read_code_head({2, 1}).ok);
        CHECK(reads == 1);
    }
}

TEST_CASE("a seed reuses the bounded bytes and key, and the result outlives the seed") {
    for (uint16_t stage : {1, 5}) {
        const auto p = package(stage, {nop, nop, exit_pt});
        const auto expected = parse(p);
        REQUIRE(expected.ok);
        SeedStage st{};
        seed.blob.assign(3, 0);
        st.control = seed.blob.size();
        seed.blob.insert(seed.blob.end(), p.ctl.begin(), p.ctl.end());
        st.code = seed.blob.size();
        seed.blob.insert(seed.blob.end(), p.area.begin(), p.area.end());
        seed.blob.insert(seed.blob.end(), 7, 0xff);
        const auto* control = seed.blob.data() + st.control;
        const auto* area = seed.blob.data() + st.code;
        REQUIRE(control_end(control, &st.end));
        REQUIRE(st.end == p.area.size());
        hashes = 0;
        st.key = code_key(control, area, st.end);
        CHECK(st.key == hash_bytes(area, st.end, hash_bytes(control, kControlSize)));
        const auto c = stage_of_seed(st);
        CHECK(parsed_area == area);
        CHECK(hashes == 1);
        seed = Seed{};
        CHECK(c.ok);
        CHECK(c.key == expected.key);
        CHECK(c.code == expected.code);
        CHECK(c.c1 == expected.c1);
        if (stage == 1) CHECK(c.words.has(0x43424140u));
    }
}

#ifdef LS_NVN_PARITY
TEST_CASE("NVN2 controls preserve every bit of the code key and reject invalid bounds") {
    auto p = package(5, {exit_pt});
    for (unsigned bit = 0; bit < kControlSize * 8; ++bit) {
        p.ctl[bit / 8] ^= 1u << (bit % 8);
        uint32_t a = 0xababababu, b = a;
        rust = false;
        const bool ok = control_end(p.ctl.data(), &a);
        const auto key = code_key(p.ctl.data(), p.area.data(), uint32_t(p.area.size()));
        const auto want = stage_info(p.ctl.data(), p.area);
        rust = true;
        const auto got = stage_info(p.ctl.data(), p.area);
        CHECK(std::memcmp(&got, &want, sizeof got) == 0);
        CHECK(control_end(p.ctl.data(), &b) == ok);
        CHECK(a == b);
        CHECK(code_key(p.ctl.data(), p.area.data(), uint32_t(p.area.size())) == key);
        p.ctl[bit / 8] ^= 1u << (bit % 8);
    }
    for (uint32_t end : {0u, 15u, 16u, 16u << 20, (16u << 20) + 1, UINT32_MAX}) {
        std::memcpy(p.ctl.data() + 0x44, &end, 4);
        CHECK(hos_nvn_replay_stage_end(p.ctl.data()) == (end >= 16 && end <= (16u << 20) ? end : 0));
    }
}
#endif

TEST_CASE("NVN2 compute spills require matching thread and warp sizes within 64 KiB") {
    auto p = package(5, {exit_pt});
    for (uint32_t local : {0u, 0xd80u, 65536u, 65537u, 0x80000001u}) {
        for (uint32_t warp : {local * 32, local * 32 + 1}) {
            std::memcpy(p.ctl.data() + 0x68, &local, 4);
            std::memcpy(p.ctl.data() + 0x50, &warp, 4);
            p.ctl[0x5c] = 8;
            p.ctl[0x65] = 7;
            const auto code = parse(p);
            REQUIRE(code.ok);
            CHECK(code.shared_memory == 0x700);
            CHECK(code.local[1] == 8);
            CHECK(code.local_memory == (local <= 65536 && warp == local * 32 ? local : 0));
        }
    }
}

TEST_CASE("NVN2 mesh registers preserve points, triangles, both output limits and optional task payloads") {
    Code mesh{}, task{};
    mesh.topology = 1;
    mesh.max_vertices = 64;
    mesh.max_primitives = 126;
    mesh.mesh_threads = 65;
    const auto points = mesh_registers_of(nullptr, mesh);
    CHECK(points[0] == ((126u << 4) | (126u << 13)));
    CHECK(points[1] == (63u << 20));
    CHECK(points[2] == 0);
    mesh.topology = 3;
    mesh.max_vertices = 512;
    task.mesh_threads = 7;
    task.payload_bytes = 129;
    const auto triangles = mesh_registers_of(&task, mesh);
    CHECK(triangles[0] == (4u | (256u << 4) | (256u << 13)));
    CHECK(triangles[2] == (7u | (2u << 12) | (2u << 22)));
#ifdef LS_NVN_PARITY
    for (uint32_t topology = 0; topology < 256; ++topology) {
        mesh.topology = topology;
        mesh.max_vertices = topology * 2;
        mesh.max_primitives = 255 - topology;
        mesh.mesh_threads = topology;
        task.mesh_threads = 255 - topology;
        for (uint32_t bytes : {0u, 1u, 127u, 128u, 129u, 65408u, 65409u, 65535u, UINT32_MAX - 127, UINT32_MAX}) {
            task.payload_bytes = bytes;
            rust = false;
            const auto expected = mesh_registers_of(&task, mesh);
            rust = true;
            CHECK(mesh_registers_of(&task, mesh) == expected);
        }
    }
#endif
}

TEST_CASE("task and mesh share packed limits but only mesh accepts a complete geometry header") {
    for (uint16_t stage : {6, 7}) {
        auto p = package(stage, {nop, nop, exit_pt});
        const uint32_t at = 129, tag = 0x010c1081;
        const uint32_t available = uint32_t(p.area.size()) - at;
        std::memcpy(p.ctl.data() + 0x64, &at, 4);
        std::memcpy(p.area.data() + at, &tag, 4);
        p.ctl[0x58] = 8;
        p.ctl[0x5b] = 1;
        p.ctl[0x5f] = 3;
        p.ctl[0x60] = 7;
        p.ctl[0x63] = 2;
        for (uint32_t size : {79u, 80u, available, available + 1, UINT32_MAX}) {
            std::memcpy(p.ctl.data() + 0x68, &size, 4);
            const auto info = stage_info(p.ctl.data(), p.area);
            CHECK(info.prim_at == (stage == 7 && size >= 80 && size <= available ? at : UINT32_MAX));
            CHECK(info.mesh_threads == 8);
            CHECK(info.payload_bytes == 256);
            CHECK(info.max_primitives == 7);
            CHECK(info.max_vertices == 512);
            CHECK(info.topology == 3);
            CHECK_FALSE(info.early);
        }
        std::memcpy(p.ctl.data() + 0x68, &available, 4);
        p.area[at] ^= 1;
        CHECK(stage_info(p.ctl.data(), p.area).prim_at == UINT32_MAX);
    }
}

static void check(bool ok, const std::string& what, const std::string& got = "") {
    CHECK_MESSAGE(ok, what, got.empty() ? "" : ": got ", got);
}
static size_t lines_with(const std::string& text) {
    size_t n = 0;
    for (const std::string& l : logged) n += l.find(text) != std::string::npos;
    return n;
}
// the first Maxwell word native instruction `at` lowered to, and its address, through the program's native address map
static bool lowered_at(const Code& c, uint32_t at, uint32_t* address, uint64_t* word) {
    const auto a = Shader::Ampere::NativeProgramAddress(c.code, at * 16);
    if (!a || *a / 8 >= c.code.size()) return false;
    *address = *a, *word = c.code[*a / 8];
    return true;
}
// native instruction `at` lowered to opcode `op` (BRA 0xe24) with predicate `pred`, whose 24-bit offset (bits 20-43)
// lands on what native instruction `to` lowered to
static bool near(const Code& c, uint32_t at, uint32_t to, uint64_t op, uint32_t pred) {
    uint32_t from = 0, target = 0;
    uint64_t word = 0, unused = 0;
    if (!lowered_at(c, at, &from, &word) || !lowered_at(c, to, &target, &unused)) return false;
    const int64_t relative = static_cast<int64_t>(word << 20) >> 40;
    return (word >> 52) == op && ((word >> 16) & 15) == pred && relative == int64_t{target} - from - 8;
}
// the same with an absolute form (JMP 0xe21, JCAL 0xe22): the target's address in bits 20-51, the flow test kept, and
// the target out of a 24-bit offset's reach
static bool far(const Code& c, uint32_t at, uint32_t to, uint64_t op, uint32_t pred) {
    uint32_t from = 0, target = 0;
    uint64_t word = 0, unused = 0;
    if (!lowered_at(c, at, &from, &word) || !lowered_at(c, to, &target, &unused)) return false;
    const int64_t distance = int64_t{target} - from - 8;
    return (word >> 52) == op && ((word >> 16) & 15) == pred && ((word >> 20) & 0xffffffffu) == target &&
           (word & 0x1f) == 0xf && (distance > 0x7fffff || distance < -0x800000);
}

TEST_CASE("a word past a program's end that reads as a branch outside it ends the capture; programs over 1 MiB translate") {
    // the program: a loop that leaves only by @P0 EXIT, its jump back and NVIDIA's closing branch to itself
    const std::vector<Instruction> loop{exit_p0, bra(1, 0), bra(2, 2)};
    struct Word { const char* name; uint32_t at; Instruction word; };
    const Word words[] = {
        {"a BRA between two instructions", 16404, branch(0x947, 8)},
        {"a BRA 16 MiB or more on", 7, branch(0x947, 16 << 20)},
        {"a BRA to before the start", 7, branch(0x947, -0x100)},
        {"a BSSY to before the start", 9, branch(0x945, -0x200)},
        {"a CALL between two instructions", 5, branch(0x944, 4)},
    };
    for (const uint16_t stage : {uint16_t{5}, uint16_t{1}}) {
        const Code clean = parse(package(stage, loop));
        check(clean.ok, stage == 5 ? "compute: the loop alone translates" : "graphics: the loop alone translates", clean.why);
        for (const Word& w : words) {
            if (stage != 5 && w.at > 64) continue;
            std::vector<Instruction> code = loop;
            while (code.size() < w.at) code.push_back(nop);
            code.push_back(w.word);
            for (int k = 0; k < 3; k++) code.push_back(nop);
            const Package p = package(stage, code);
            const size_t before = logged.size();
            const Code c = parse(p);
            const std::string what = std::string(stage == 5 ? "compute" : "graphics") + ", " + w.name + " at instruction " +
                                     std::to_string(w.at) + " after the end";
            check(c.ok && c.why.empty(), what + ": translates", c.why);
            check(c.code == clean.code && c.c1 == clean.c1 && c.texture_bound == clean.texture_bound,
                  what + ": the same code as the program alone");
            char line[160];
            std::snprintf(line, sizeof line, "vk: NVN2 program %016llx (stage %u) ends at +0x30, before the word at +%#x "
                          "that would branch outside it", (unsigned long long)c.key, stage, w.at * 16);
            parse(p);
            check(logged.size() == before + 1 && lines_with(line) == 1, what + ": one log line, read twice",
                  logged.size() > before ? logged.back() : std::string("no line"));
        }
    }
    {   // the code goes on after the word: a branch over it to an EXIT after it. Still refused, naming the word
        const Code c = parse(package(5, {exit_p0, bra(1, 4), branch(0x947, 8), nop, exit_pt}));
        const std::string want = "the branch at instruction 2 (+0x20) goes outside the program";
        check(!c.ok && c.why.compare(0, want.size(), want) == 0, "a program that goes on past the word: refused for it", c.why);
    }
    {   // programs that parse as before: ended by the capture before the word, or reaching the code's end
        const size_t before = logged.size();
        const Code ended = parse(package(5, {exit_pt, nop, branch(0x947, 8), nop}));
        const Code alone = parse(package(5, {exit_pt}));
        check(ended.ok && ended.code == alone.code, "an EXIT the capture ends at: the word after it is never read", ended.why);
        const Code reach = parse(package(5, {exit_p0, bra(1, 0), bra(2, 2), nop, nop}));
        check(reach.ok && reach.code == parse(package(5, loop)).code, "a loop padded to the code's end: as before", reach.why);
        check(logged.size() == before, "no log line for them", logged.size() > before ? logged.back() : std::string());
    }
    {   // a program over 1 MiB: 79116b29's size, a @P0 BRA at instruction 16404 to the EXIT at its end, a @P1 BRA back
        const uint32_t n = 0x104680 / 16;
        std::vector<Instruction> code(n, nop);
        code[16404] = bra(16404, n - 2, 0);
        code[n - 3] = bra(n - 3, 1, 1);
        code[n - 2] = exit_pt;
        const Code c = parse(package(5, code));
        check(c.ok, "0x104680 bytes, a branch at instruction 16404 to past 1 MiB: translates", c.why);
        check(near(c, 16404, n - 2, 0xe24, 0) && near(c, n - 3, 1, 0xe24, 1),
              "0x104680 bytes: each BRA lands on its target, the address map finds both ends");
    }
    {   // more than 8 MiB of lowered code between a branch and its target: JMP (and back)
        const uint32_t n = 800000;
        std::vector<Instruction> code(n, nop);
        code[0] = bra(0, n - 2, 0);
        code[n - 3] = bra(n - 3, 1, 1);
        code[n - 2] = exit_pt;
        const Code c = parse(package(5, code));
        check(c.ok, "12.8 MB, branches more than 8 MiB of lowered code apart: translates", c.why);
        check(far(c, 0, n - 2, 0xe21, 0) && far(c, n - 3, 1, 0xe21, 1), "12.8 MB: each branch is a JMP to its target");
    }
    {   // and a call: MOV R10, its return address; CALL.REL.NOINC to a function at the end; EXIT; the function's RET R10
        const uint32_t n = 800000, f = n - 2;
        std::vector<Instruction> code(n, nop);
        code[0] = insn(0x00007802 | (10u << 16), 2 * 16, 0xf00, 0x000fe200);
        const uint64_t to_f = static_cast<uint64_t>(int64_t{f} * 16 - 2 * 16), back = static_cast<uint64_t>(-(int64_t{f} + 1) * 16);
        code[1] = insn(0x00007944, static_cast<uint32_t>(to_f), 0x03c00000 | static_cast<uint32_t>((to_f >> 32) & 0x3ffff), 0x000fea00);
        code[2] = exit_pt;
        code[f] = insn(0x0a007950, static_cast<uint32_t>(back), 0x03c00000 | static_cast<uint32_t>((back >> 32) & 0x3ffff), 0x000fea00);
        const Code c = parse(package(5, code));
        check(c.ok, "12.8 MB, a call more than 8 MiB of lowered code away: translates", c.why);
        check(far(c, 1, f, 0xe22, 7), "12.8 MB: the call is a JCAL to the function");
    }
}
