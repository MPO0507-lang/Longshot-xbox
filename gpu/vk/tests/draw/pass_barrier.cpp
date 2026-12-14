// A draw pass's start barrier and the game's fragment-only barriers (vk_texture.cpp, cut, with vk_work.h's counts): full
// after other work or on another command buffer, else fragment-side; RX_VK_PASS_BARRIER=full, RX_VK_GAME_BARRIER_FRAG=0.
// And the sources: every vkCmd* is counted by vk_work.h or known to need no count, every library recording as other work.
#define VK_NO_PROTOTYPES
#include <vulkan/vulkan_core.h>
#include "self_run.h"
#include "src_rules.h"
#include "gpu/render/rx_nvn.h"
#include <cctype>
#include "std_all.h"
#include <regex>
namespace mkwvk {
bool env_on(const char*) { return false; }
void logf(const char*, ...) {}
struct GprofSpan { GprofSpan(VkCommandBuffer, const char*) {} };
struct Recorded { VkCommandBuffer cmd; bool full; VkPipelineStageFlags2 stages; };
std::vector<Recorded> recorded;   // (the main thread's barriers, in order)
std::thread::id main_thread;
int fails;
}
namespace vkx {   // (the driver: each barrier's kind recorded, its shape checked)
using namespace mkwvk;
constexpr VkPipelineStageFlags2 kGeometry = VK_PIPELINE_STAGE_2_DRAW_INDIRECT_BIT | VK_PIPELINE_STAGE_2_VERTEX_INPUT_BIT |
    VK_PIPELINE_STAGE_2_VERTEX_SHADER_BIT | VK_PIPELINE_STAGE_2_TASK_SHADER_BIT_EXT | VK_PIPELINE_STAGE_2_MESH_SHADER_BIT_EXT |
    VK_PIPELINE_STAGE_2_ALL_GRAPHICS_BIT | VK_PIPELINE_STAGE_2_ALL_COMMANDS_BIT | VK_PIPELINE_STAGE_2_TOP_OF_PIPE_BIT;
constexpr VkPipelineStageFlags2 kFragments = VK_PIPELINE_STAGE_2_FRAGMENT_SHADER_BIT | VK_PIPELINE_STAGE_2_EARLY_FRAGMENT_TESTS_BIT |
    VK_PIPELINE_STAGE_2_LATE_FRAGMENT_TESTS_BIT | VK_PIPELINE_STAGE_2_COLOR_ATTACHMENT_OUTPUT_BIT;
void vkCmdPipelineBarrier2(VkCommandBuffer cmd, const VkDependencyInfo* d) {
    if (d->memoryBarrierCount != 1 || d->bufferMemoryBarrierCount || d->imageMemoryBarrierCount) { fails++; return; }
    const VkMemoryBarrier2& b = d->pMemoryBarriers[0];
    const bool full = b.dstStageMask == VK_PIPELINE_STAGE_2_ALL_COMMANDS_BIT;
    const VkAccessFlags2 rw = VK_ACCESS_2_MEMORY_READ_BIT | VK_ACCESS_2_MEMORY_WRITE_BIT;
    if (b.srcStageMask != VK_PIPELINE_STAGE_2_ALL_COMMANDS_BIT || !(b.srcAccessMask & VK_ACCESS_2_MEMORY_WRITE_BIT) || (b.dstAccessMask & rw) != rw)
        std::printf("FAIL: a barrier does not wait for every stage's writes, or for reads and writes after it\n"), fails++;
    if (!full && ((b.dstStageMask & kFragments) != kFragments || (b.dstStageMask & kGeometry)))
        std::printf("FAIL: a fragment-side barrier holds back %#llx\n", (unsigned long long)b.dstStageMask), fails++;
    if (std::this_thread::get_id() == main_thread) recorded.push_back({cmd, full, b.dstStageMask});
}
}
namespace mkwvk::rec {   // (vk_recorder.h's packers, the recorder off: the driver's call)
void rx_vkCmdPipelineBarrier2(VkCommandBuffer c, const VkDependencyInfo* d) { vkx::vkCmdPipelineBarrier2(c, d); }
template <class... A> void any(A...) {}
#define LS_RX(name) template <class... A> void rx_##name(A... a) { any(a...); }
LS_RX(vkCmdBeginRendering) LS_RX(vkCmdEndRendering) LS_RX(vkCmdDraw) LS_RX(vkCmdClearAttachments) LS_RX(vkCmdBeginQuery)
LS_RX(vkCmdEndQuery) LS_RX(vkCmdDispatch) LS_RX(vkCmdCopyBuffer) LS_RX(vkCmdFillBuffer)
}
#if LS_MUTANT == 1   // (the counts shared between threads)
#define thread_local
#endif
#include "cut/pb_work.inc"
bool gprof_glue_on() { return false; }
GprofGlue::GprofGlue(VkCommandBuffer c, const char* l) : cmd(c), label(l) {}
GprofGlue::~GprofGlue() {}
}
#include "cut/pb_macros.inc"
namespace mkwvk {
#ifdef LS_NVN_PARITY
extern "C" nvn_game_barrier_fn hos_nvn_replay_game_barrier;
#endif
nvn_game_barrier_fn* policy = nullptr;
nvn_game_barrier_fn* transfer_game_barrier() { return policy; }
#include "cut/pb_flags.inc"
#include "cut/pb_barriers.inc"
#undef thread_local
const VkCommandBuffer A = reinterpret_cast<VkCommandBuffer>(0x10), B = reinterpret_cast<VkCommandBuffer>(0x20),
                      C = reinterpret_cast<VkCommandBuffer>(0x30);
void pass(VkCommandBuffer cmd, bool inside = false) {   // (inside: a query and an attachment clear, the pass's own work)
    pass_start_barrier(cmd);
    vkCmdBeginRendering(cmd, nullptr);
    if (inside) vkCmdBeginQuery(cmd, VK_NULL_HANDLE, 0, 0), vkCmdClearAttachments(cmd, 0, nullptr, 0, nullptr);
    vkCmdDraw(cmd, 3, 1, 0, 0);
    if (inside) vkCmdEndQuery(cmd, VK_NULL_HANDLE, 0);
    vkCmdEndRendering(cmd);
}
char last(size_t before) {   // ('F' full, 'f' fragment-side, '-' left out)
    if (recorded.size() == before) return '-';
    return recorded.size() != before + 1 ? '?' : recorded.back().full ? 'F' : 'f';
}
void expect(VkCommandBuffer cmd, bool inside, char want, const char* what) {
    const size_t before = recorded.size();
    pass(cmd, inside);
    if (last(before) != want) std::printf("FAIL: %s: '%c', expected '%c'\n", what, last(before), want), fails++;
}
}
static int run_case(std::string mode) {   // ("default", "full": RX_VK_PASS_BARRIER=full, "nofrag": RX_VK_GAME_BARRIER_FRAG=0)
    using namespace mkwvk;
#ifdef LS_NVN_PARITY
    if (mode.starts_with("rust-")) {
        policy = hos_nvn_replay_game_barrier;
        mode.erase(0, 5);
    }
#endif
    main_thread = std::this_thread::get_id();
    const bool always_full = mode == "full", no_frag = mode == "nofrag";
    const char F = 'F', f = always_full ? 'F' : 'f';
    expect(A, false, F, "the thread's first pass");
    expect(A, false, f, "a pass after a pass");
    expect(A, false, f, "and after that one");
    expect(A, true, f, "a pass whose query and attachment clear are its own");
    expect(A, false, f, "after it");
    vkCmdDispatch(A, 1, 1, 1);
    expect(A, false, F, "a dispatch between");
    expect(A, false, f, "passes after it again");
    vkCmdCopyBuffer(A, VK_NULL_HANDLE, VK_NULL_HANDLE, 0, nullptr);
    expect(A, false, F, "a copy between");
    vkCmdFillBuffer(A, VK_NULL_HANDLE, 0, 4, 0);
    expect(A, false, F, "a fill between");
    note_other_work();   // (an upscaler library's dispatches)
    expect(A, false, F, "a library's work between");
    expect(A, false, f, "a pass after that pass");
    expect(B, false, F, "another command buffer");
    expect(A, false, F, "back on the first");
    expect(A, false, f, "and passes after that");
    full_barrier(A, "test");
    expect(A, false, '-', "a full barrier right before the pass");
    expect(A, false, f, "the pass after that");
    last_barrier_cmd = VK_NULL_HANDLE;   // (texture_begin_recording)
    expect(A, false, F, "a new recording's first pass");
    expect(A, false, f, "its second");
    std::thread([] { vkCmdDispatch(C, 1, 1, 1), pass(C), vkCmdDispatch(C, 1, 1, 1); }).join();
    expect(A, false, f, "a worker's dispatch on its own thread");
    const auto game = [&](VkCommandBuffer cmd, int32_t bits, bool want_relaxed, char want_rec, const char* what) {
        const size_t before = recorded.size();
        const bool relaxed = game_fragment_barrier(cmd, bits);
        if (!relaxed) full_barrier(cmd, "barrier (the game's nvnCommandBufferBarrier)");
        const bool want = want_relaxed && !no_frag;
        const char rec = want_relaxed && no_frag && want_rec != '-' ? 'F' : want_rec;
        if (last(before) == 'f' && recorded.back().stages != (vkx::kFragments | VK_PIPELINE_STAGE_2_ALL_TRANSFER_BIT)) fails++;
        if (relaxed != want || last(before) != rec)
            std::printf("FAIL: the game's barrier %#x, %s: '%c', expected '%c'\n", (unsigned)bits, what, last(before), rec), fails++;
    };
    expect(A, false, f, "a pass before the game's barriers");
    game(A, 0x12, true, 'f', "ORDER_FRAGMENTS and INVALIDATE_TEXTURE after draw passes");
    expect(A, false, always_full && !no_frag ? F : '-', "the pass right after it");
    expect(A, false, f, "the pass after that");
    game(A, 0x12, true, 'f', "again after a pass");
    game(A, 0x12, true, '-', "repeated, nothing between");
    expect(A, false, always_full ? F : '-', "a pass after the repeated one");
    game(A, 0x92, true, 'f', "ORDER_FRAGMENTS with INVALIDATE_ZCULL");
    expect(A, false, always_full ? F : '-', "a pass after it");
    for (int32_t bits : {0x11, 0x13, 0x28, 0x22, 0x10}) {   // (ORDER_PRIMITIVES, with ORDER_FRAGMENTS, INDIRECT_DATA, SHADER, none)
        game(A, bits, false, 'F', "full");
        expect(A, false, '-', "a pass after the full one");
    }
    vkCmdDispatch(A, 1, 1, 1);
    game(A, 0x12, false, 'F', "after a dispatch");
    expect(A, false, '-', "a pass after the full one");
    expect(B, false, F, "a pass on another command buffer");
    game(A, 0x12, false, 'F', "back on the first");
    const auto full = std::count_if(recorded.begin(), recorded.end(), [](const Recorded& r) { return r.full; });
    if (recorded.size() != (always_full ? 35u : 32u) || full != (always_full ? 32 : no_frag ? 20 : 17) ||
        game_barriers_relaxed() != (no_frag ? 0 : 3)) ++fails;
    return fails ? 1 : 0;
}

TEST_CASE("pass start and game barriers") {
    for (const char* mode : {"", "full", "nofrag"}) {
        CAPTURE(mode);
        ScopedEnv full("RX_VK_PASS_BARRIER", !strcmp(mode, "full") ? "full" : nullptr);
        ScopedEnv frag("RX_VK_GAME_BARRIER_FRAG", !strcmp(mode, "nofrag") ? "0" : nullptr);
        const std::string name = *mode ? mode : "default";
        const SelfRun r = run_self(name);
        CHECK_MESSAGE(r.status == 0, r.out);
#ifdef LS_NVN_PARITY
        const SelfRun rust = run_self("rust-" + name);
        CHECK_MESSAGE(rust.status == 0, rust.out);
#endif
    }
}

TEST_CASE("barrier counters preserve signed flags across frame reports under replay_mu") {
    mkwvk::BarrierFlags flags;
    std::map<int32_t, int64_t> expected;
    for (int i = 0; i < 120; ++i)
        for (int bits = 0; bits < 256; ++bits) flags.note(bits), ++expected[bits];
    CHECK(flags.extra.empty());
    for (int32_t bits : {INT32_MIN, -1, 256, 258, INT32_MAX, -1}) flags.note(bits), ++expected[bits];
    CHECK(flags.take() == expected);
    CHECK(flags.take().empty());
    const auto src = read_repo_file("gpu/vk/vk_replay.cpp");
    src_in_order(src_block(src, "bool run_submit("), {"std::lock_guard lk(replay_mu);", "stop = replay_handle("});
    const auto present = src_block(src, "void do_present(");
    src_in_order(src_block(present, "{\n        std::lock_guard lk(replay_mu);"), {"bench_frame(presents);", "log_frame_stats();"});
}

#ifdef LS_NVN_PARITY
TEST_CASE("only NVN fragment ordering can use a fragment barrier") {
    using namespace mkwvk;
    const auto check = [](int32_t bits) {
        constexpr int order = NVN_BARRIER_ORDER_FRAGMENTS_BIT | NVN_BARRIER_ORDER_FRAGMENTS_TILED_BIT;
        constexpr int allowed = order | NVN_BARRIER_INVALIDATE_TEXTURE_BIT |
                                NVN_BARRIER_INVALIDATE_TEXTURE_DESCRIPTOR_BIT | NVN_BARRIER_INVALIDATE_ZCULL_BIT;
        for (int i = 0; i < 32; ++i) {
            const bool enabled = i & 1, same = i & 2, other = i & 4, unchanged = i & 8, repeated = i & 16;
            const bool eligible = enabled && same && !other && !unchanged && (bits & order) && !(bits & ~allowed);
            const int want = !eligible ? NVN_BARRIER_FULL : repeated ? NVN_BARRIER_REPEAT : NVN_BARRIER_FRAGMENTS;
            CHECK(hos_nvn_replay_game_barrier(bits, enabled, same, other, unchanged, repeated) == want);
        }
    };
    for (int bits = 0; bits < 256; ++bits) check(bits);
    for (int32_t bits : {INT32_MIN + 2, -1, 0x102, 0x10004, INT32_MAX}) check(bits);
}
#endif
static std::string code(const std::string& t, bool strings) {   // (comments blanked, newlines kept; strings kept or dropped)
    std::string o;
    for (size_t i = 0; i < t.size();) {
        if (t.compare(i, 2, "//") == 0 || t.compare(i, 2, "/*") == 0) {
            size_t e = t[i + 1] == '/' ? t.find('\n', i) : t.find("*/", i + 2);
            e = e == std::string::npos ? t.size() : t[i + 1] == '/' ? e : e + 2;
            for (; i < e; i++) o += t[i] == '\n' ? '\n' : ' ';
        } else if (t[i] == '"' || t[i] == '\'') {
            size_t j = i + 1;
            while (j < t.size() && t[j] != t[i] && t[j] != '\n') j += t[j] == '\\' ? 2 : 1;
            j = std::min(j + 1, t.size());
            if (strings) o.append(t, i, j - i);
            i = j;
        } else o += t[i++];
    }
    return o;
}
static const char* kNgx = R"(\bNGX_(?:VULKAN_\w+_EXT|VK_\w+_DLSSG)\s*\()";
static const std::string kLibrary = std::string(kNgx) + R"(|\bl\s*\.\s*(?:dispatch|execute)\s*\(|\bnr_(?:create|evaluate)_feature\s*\(|(?:^|[^\w.>:])(?:as_build|mm_build)\s*\()";
static const std::regex kNoteOther(R"((?:^|[^\w:])(?:::\s*mkwvk\s*::\s*)?note_other_work\s*\(\s*\)\s*;)"),
    kNoteWork(R"((?:^|[^\w:])(?:::\s*mkwvk\s*::\s*)?note_work\s*\(\s*\)\s*;)");
constexpr size_t kNear = 600;
static std::vector<std::string> library_problems(const std::string& text, const char* call) {
    const std::string c = code(text, true);
    std::vector<std::string> bad;
    const std::regex library(kLibrary);
    if (call) {
        int sites = 0;
        const std::regex calls(call);
        for (std::sregex_iterator m(c.begin(), c.end(), calls), e; m != e; ++m, sites++)
            if (!std::regex_search(c.substr(m->position() + m->length(), kNear), kNoteOther))
                bad.push_back("a library's recording without note_other_work() after it");
        if (!sites) bad.push_back("no library recording found");
    }
    if (c.find("note_") == std::string::npos) return bad;
    for (std::sregex_iterator m(c.begin(), c.end(), kNoteOther), e; m != e; ++m) {
        const size_t at = (size_t)m->position();
        if (!std::regex_search(c.substr(at > kNear ? at - kNear : 0, at - (at > kNear ? at - kNear : 0)), library))
            bad.push_back("note_other_work() after a recording this check does not know");
    }
    if (std::regex_search(c, kNoteWork)) bad.push_back("note_work() written by hand");
    return bad;
}

TEST_CASE("every vkCmd* is counted, or known to need no count") {
    const std::set<std::string> draw_pass{"vkCmdPipelineBarrier2", "vkCmdBeginRendering", "vkCmdEndRendering", "vkCmdDraw",
        "vkCmdDrawIndexed", "vkCmdDrawIndirect", "vkCmdDrawIndexedIndirect", "vkCmdDrawIndirectCount", "vkCmdDrawIndexedIndirectCount",
        "vkCmdDrawMeshTasksEXT", "vkCmdDrawMeshTasksIndirectEXT", "vkCmdDrawMeshTasksIndirectCountEXT", "vkCmdClearAttachments",
        "vkCmdBeginQuery", "vkCmdEndQuery"};
    const std::set<std::string> other{"vkCmdDispatch", "vkCmdDispatchIndirect", "vkCmdCopyBuffer", "vkCmdCopyBufferToImage",
        "vkCmdCopyImageToBuffer", "vkCmdCopyImage", "vkCmdBlitImage", "vkCmdResolveImage", "vkCmdClearColorImage",
        "vkCmdClearDepthStencilImage", "vkCmdFillBuffer", "vkCmdUpdateBuffer", "vkCmdCopyQueryPoolResults"};
    const std::set<std::string> not_counted{"vkCmdWriteTimestamp2", "vkCmdResetQueryPool", "vkCmdWriteBufferMarkerAMD"};
    const std::set<std::string> unwrapped_ok{"vk_coopmat.cpp", "vk_headset.cpp", "vk_paint.cpp", "vk_pcie_link.cpp"};
    const std::regex state_only("vkCmd(Bind|Push|Set)\\w*"), define(R"(#define (vkCmd\w+)\(\.\.\.\) (.*))");
    const std::string work = read_repo_file("gpu/vk/vk_work.h");
    std::map<std::string, std::string> macros;
    for (std::sregex_iterator m(work.begin(), work.end(), define), e; m != e; ++m) macros[(*m)[1]] = (*m)[2];
    for (const auto& [f, body] : macros) {
        CAPTURE(f);
        const bool sorted = draw_pass.count(f) || other.count(f) || not_counted.count(f) || std::regex_match(f, state_only);
        CHECK_MESSAGE(sorted, "a new vkCmd* macro: say which count it is");
        const std::string count = draw_pass.count(f) ? "::mkwvk::note_work\\(\\), " : other.count(f) ? "::mkwvk::note_other_work\\(\\), " : "";
        const std::regex shape("\\(" + count + "(?:::mkwvk::call_count\\(::mkwvk::CK_\\w+\\), )?(?:MKWVK_GLUE\\(\"" + f +
                               "\", __VA_ARGS__\\), )?::mkwvk::rec::rx_" + f + "\\(__VA_ARGS__\\)\\)\\s*");
        CHECK_MESSAGE(std::regex_match(body, shape), body);
    }
    for (const auto* set : {&draw_pass, &other})
        for (const std::string& f : *set) CHECK_MESSAGE(macros.count(f), f);
    std::set<std::string> unwrapped;
    int routed = 0;
    for (const auto& entry : std::filesystem::directory_iterator(repo_path("gpu/vk"))) {
        const std::string name = entry.path().filename().string(), ext = entry.path().extension().string();
        if ((ext != ".cpp" && ext != ".h") || name == "vk_work.h" || name == "vk_loader.h") continue;
        CAPTURE(name);
        const std::string raw = read_file(entry.path().string()), text = code(raw, true);
        std::string calls = code(raw, false);
        if (name == "vk_recorder.h") calls = std::regex_replace(calls, std::regex(R"(::\s*vkx\s*::\s*vkCmd\w+\s*\()"), "(");
        std::set<std::string> used;
        for (size_t at = calls.find("vkCmd"); at != std::string::npos; at = calls.find("vkCmd", at + 5)) {
            if (at && (std::isalnum((unsigned char)calls[at - 1]) || calls[at - 1] == '_')) continue;
            size_t e = at;
            while (e < calls.size() && (std::isalnum((unsigned char)calls[e]) || calls[e] == '_')) e++;
            size_t p = e;
            while (p < calls.size() && std::isspace((unsigned char)calls[p])) p++;
            if (p < calls.size() && calls[p] == '(') used.insert(calls.substr(at, e - at));
        }
        if (ext == ".h") {
            CHECK_MESSAGE(used.empty(), "a header calls vkCmd*: move them into a .cpp that includes vk_work.h");
        } else if (src_has(text, "#include \"vk_work.h\"")) {
            routed++;
            for (const std::string& c : used)
                CHECK_MESSAGE((macros.count(c) || std::regex_match(c, state_only) || not_counted.count(c)), c, " is not counted");
            CHECK_MESSAGE(text.rfind("#include \"vk_work.h\"") == text.rfind("#include"), "vk_work.h is not its last include");
        } else if (!used.empty()) {
            unwrapped.insert(name);
        }
        if (ext == ".cpp") {
            const char* call = name == "vk_dlss.cpp" ? kNgx : name == "vk_fsr4.cpp" ? R"(\bl\s*\.\s*dispatch\s*\()"
                             : name == "vk_xess.cpp" ? R"(\bl\s*\.\s*execute\s*\()"
                             : name == "vk_rt_scene.cpp" ? R"((?:^|[^\w.>:])(?:as_build|mm_build)\s*\()" : nullptr;
            for (const std::string& b : library_problems(raw, call)) FAIL_CHECK(b);
        }
    }
    CHECK(unwrapped == unwrapped_ok);
    CHECK(routed > 10);
}
LS_SELF_MAIN(run_case)
