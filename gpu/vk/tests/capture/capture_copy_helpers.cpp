// The capture's copy helpers (vk_memory.cpp copy_pages, copy_pairs and the helpers' queue, cut): shared by take_capture's
// shadow (copy_pairs) and guest page captures (copy_pages) from two threads at once; each call returns with its own copies
// made, and runs its own parts when every helper is busy. The helpers wait for ever: a process of its own.
#define _CRT_SECURE_NO_WARNINGS
#include "gpu/vk/compat/longshot_env.h"
#include "self_run.h"
#include "std_all.h"
#include <condition_variable>
#define EXPECT(x) do { if (!(x)) { std::fprintf(stderr, "FAIL:%d %s\n", __LINE__, #x); std::fflush(stderr); std::_Exit(1); } } while (0)
typedef size_t SIZE_T;
constexpr uint64_t kPageShift = 12;
static std::vector<uint8_t> guest(4096 * 4096);   // (16 MB of "guest memory")
struct Host { void* guest_base() { return guest.data(); } uint64_t guest_size() { return guest.size(); } } host_obj, *host = &host_obj;
static std::atomic<bool> hold_guest{false};   // (copy_pages' guest copies wait while it is set: the helpers kept busy)
// (capture_threads as the game sets it from RX_VK_CAPTURE_THREADS: the count plus one; unset Auto)
static struct { int capture_threads = 0; } fixture_settings;
static const auto& settings_start() {
    const char* e = std::getenv("RX_VK_CAPTURE_THREADS");
    fixture_settings.capture_threads = e ? std::atoi(e) + 1 : 0;
    return fixture_settings;
}
static std::atomic<int> held{0};
static const uint8_t* unreadable = nullptr;   // (a guest address the stub's copies fail on, as a page the OS refuses)
static bool guarded_copy(void* dst, const void* src, size_t n) {
    if (hold_guest.load()) {
        held++;
        while (hold_guest.load()) std::this_thread::yield();
    }
    if (unreadable && (const uint8_t*)src <= unreadable && unreadable < (const uint8_t*)src + n) return false;
    std::memcpy(dst, src, n);
    return true;
}
static void copy_fence() {}   // (#1619's fence after a page-by-page retry: the stub's copies are plain memcpy)
static int GetCurrentThread() { return 0; }
static void SetThreadDescription(int, const wchar_t*) {}
#include "gpu/vk/msync_diff.h"
namespace msync_diff = mkwvk::msync_diff;
struct Capture { std::vector<uint64_t> bh; std::vector<uint8_t> bh_ok; bool buf_cached = false; };   // (copy_pages' hashes: a slow link's)
#include "gpu/vk/vk_new.h"
using mkwvk::NewNothrow;
// (the commit limit: an allocation of refuse_from bytes or more refused. The game's new_handler throws only in a NewNothrow
// scope; outside one it waits, then stops the game: a refusal there fails this check)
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
#include "cut/copy_pair.inc"
#include "cut/copy_part_struct.inc"
;
#include "cut/copy_part_fn.inc"
#include "cut/copy_helpers_struct.inc"
 copy_helpers;
#include "cut/copy_bh.inc"
#include "cut/copy_helpers_rest.inc"
static void fill(uint8_t* p, uint32_t seed) { for (int i = 0; i < 4096; i += 4) { uint32_t v = seed * 2654435761u + i; std::memcpy(p + i, &v, 4); } }
static int run_case(const char*) {
    for (uint32_t pg = 0; pg < 4096; pg++) fill(guest.data() + (uint64_t)pg * 4096, pg + 1);
    std::atomic<bool> stop{false};
    // (another thread keeps the helpers busy with captures of guest pages, as the replay thread's would)
    std::thread other([&] {
        std::vector<uint32_t> pages(3000);
        std::vector<uint8_t> out(pages.size() * 4096), ok(pages.size());
        for (int round = 0; !stop.load(); round++) {
            for (size_t i = 0; i < pages.size(); i++) pages[i] = (uint32_t)((i * 7 + round) % 4096);
            copy_pages(pages.data(), (int64_t)pages.size(), out.data(), ok.data());
            for (size_t i = 0; i < pages.size(); i++) {
                EXPECT(ok[i]);
                EXPECT(std::memcmp(out.data() + i * 4096, guest.data() + (uint64_t)pages[i] * 4096, 4096) == 0);
            }
        }
    });
    // (this thread: the shadow's pairs, of every size around the helpers' threshold, each checked as soon as its call returns)
    std::vector<uint8_t> src(2500 * 4096), dst(2500 * 4096);
    for (int round = 0; round < 200; round++) {
        static const int sizes[] = {1, 127, 128, 129, 500, 2500};
        const int n = sizes[round % 6];
        for (int i = 0; i < n; i++) fill(src.data() + (uint64_t)i * 4096, (uint32_t)(round * 10007 + i));
        std::memset(dst.data(), 0, (size_t)n * 4096);
        std::vector<CopyPair> pairs;
        for (int i = 0; i < n; i++) pairs.push_back({dst.data() + (uint64_t)(n - 1 - i) * 4096, src.data() + (uint64_t)i * 4096});
        copy_pairs(pairs.data(), (int64_t)pairs.size());
        for (int i = 0; i < n; i++) EXPECT(std::memcmp(dst.data() + (uint64_t)(n - 1 - i) * 4096, src.data() + (uint64_t)i * 4096, 4096) == 0);
    }
    stop = true;
    other.join();
    {   // (every helper (RX_VK_CAPTURE_THREADS=2) and the other caller held in copy_pages' guest copies: copy_pairs runs its
        // own parts and returns)
        hold_guest = true;
        std::vector<uint32_t> pages(3000);
        for (size_t i = 0; i < pages.size(); i++) pages[i] = (uint32_t)i;
        std::vector<uint8_t> out(pages.size() * 4096), ok(pages.size());
        std::thread held_caller([&] { copy_pages(pages.data(), (int64_t)pages.size(), out.data(), ok.data()); });
        while (held.load() < 3) std::this_thread::yield();
        const int n = 2500;
        for (int i = 0; i < n; i++) fill(src.data() + (uint64_t)i * 4096, (uint32_t)(77 + i));
        std::vector<CopyPair> pairs;
        for (int i = 0; i < n; i++) pairs.push_back({dst.data() + (uint64_t)i * 4096, src.data() + (uint64_t)i * 4096});
        copy_pairs(pairs.data(), n);
        EXPECT(std::memcmp(dst.data(), src.data(), (size_t)n * 4096) == 0);
        hold_guest = false;
        held_caller.join();
        for (size_t i = 0; i < pages.size(); i++) EXPECT(ok[i] && std::memcmp(out.data() + i * 4096, guest.data() + i * 4096, 4096) == 0);
    }
    {   // (a slow link's hashes, copy_pages(..., &cap): what is hashed is what the slot got; none for a copy that failed, for a
        // page with no staging in a write-combined buffer, or past the slots; a kept vector longer than needed is not resized)
        const int64_t n = 40;
        std::vector<uint32_t> pages(n);
        for (int64_t i = 0; i < n; i++) pages[i] = (uint32_t)(100 + i);
        pages[7] = 4096 + 3;   // (outside the guest memory: not copied, ok 0)
        unreadable = guest.data() + (uint64_t)pages[11] * 4096 + 5;   // (a page whose copy fails: ok 0 and no hash, in a run of good ones)
        auto hashes_of = [&](const uint8_t* page) { uint64_t h[msync_diff::kBlocks]; msync_diff::page_hashes(page, h);
                                                    return std::vector<uint64_t>(h, h + msync_diff::kBlocks); };
        auto hashed_at = [&](Capture& cap, int64_t i) { const uint64_t* b = cap.bh.data() + (uint64_t)i * msync_diff::kBlocks;
                                                        return std::vector<uint64_t>(b, b + msync_diff::kBlocks); };
        for (int mode = 0; mode < 3; mode++) {   // (0: cached buffer, 1: write-combined with staging for the odd pages, 2: write-combined, no staging)
            Capture cap;
            cap.buf_cached = mode == 0;
            cap.bh.assign((size_t)(n + 10) * msync_diff::kBlocks, 0xdeadbeef);   // (a kept vector, longer: its content is not read)
            std::vector<uint8_t> out(n * 4096), ok(n), stage(n * 4096);
            std::vector<int32_t> sidx(n, -1);
            int32_t tn = 0;
            for (int64_t i = 0; i < n; i++) if (i % 2) sidx[i] = tn++;
            if (mode == 1) copy_pages(pages.data(), n, out.data(), ok.data(), stage.data(), sidx.data(), &cap);
            else copy_pages(pages.data(), n, out.data(), ok.data(), nullptr, nullptr, &cap);
            EXPECT(cap.bh_ok.size() == (size_t)n && cap.bh.size() == (size_t)(n + 10) * msync_diff::kBlocks);
            EXPECT(!ok[7] && !cap.bh_ok[7] && !ok[11] && !cap.bh_ok[11]);
            for (int64_t i = 0; i < n; i++) {
                if (i == 7 || i == 11) continue;
                EXPECT(ok[i]);
                const bool want = mode == 0 || (mode == 1 && sidx[i] >= 0);
                EXPECT((cap.bh_ok[i] != 0) == want);
                if (want) EXPECT(hashed_at(cap, i) == hashes_of(out.data() + i * 4096) && hashed_at(cap, i) == hashes_of(guest.data() + (uint64_t)pages[i] * 4096));
            }
        }
        unreadable = nullptr;
        std::vector<uint8_t> out(n * 4096), ok(n);
        Capture empty;   // (a vector too short grows)
        copy_pages(pages.data(), n, out.data(), ok.data(), nullptr, nullptr, &empty);
        EXPECT(empty.bh.size() == (size_t)n * msync_diff::kBlocks);
    }
    {   // (a capture's hashes into its kept buffer, bh_keep: a recycled vector far longer than the capture needs (a load's) is not
        // kept with it, the kept buffer gets the part used and the long one is free for the next captures; one about the right
        // size is moved, not copied)
        const size_t n = 40, need = n * msync_diff::kBlocks;
        std::vector<uint64_t> big(need * 50), kept;
        for (size_t i = 0; i < big.size(); i++) big[i] = i * 3 + 1;
        const uint64_t* big_data = big.data();
        EXPECT(bh_keep(kept, big, n));
        EXPECT(kept.size() == need && big.empty());
        for (size_t i = 0; i < need; i++) EXPECT(kept[i] == i * 3 + 1);
        std::vector<uint64_t> back;
        bh_get(back);
        EXPECT(back.data() == big_data && back.size() == need * 50);
        std::vector<uint64_t> fit(need + need / 2), kept2;
        const uint64_t* fit_data = fit.data();
        EXPECT(bh_keep(kept2, fit, n));
        EXPECT(kept2.data() == fit_data && kept2.size() == need + need / 2 && fit.empty());
        std::vector<uint64_t> none;
        bh_get(none);
        EXPECT(none.empty());   // (nothing was given back)
        // (a vector whose size is within the cutoff but whose capacity is not, as libstdc++'s growth leaves one: the kept
        // buffer gets a copy of the part used, not the long allocation)
        std::vector<uint64_t> roomy, kept3;
        roomy.reserve(need * 50);
        roomy.resize(need + need / 2, 7);
        const uint64_t* roomy_data = roomy.data();
        EXPECT(bh_keep(kept3, roomy, n));
        EXPECT(kept3.size() >= need && kept3.capacity() <= 2 * need && kept3.data() != roomy_data);
        for (size_t i = 0; i < need; i++) EXPECT(kept3[i] == 7);
        std::vector<uint64_t> back3;
        bh_get(back3);
        EXPECT(back3.data() == roomy_data);   // (the long one free for the next captures)
    }
    {   // (the commit limit: the hashes are optional, the capture is not. A refused hash vector leaves the pages copied and
        // none hashed, so they sync whole; a refused copy into the kept buffer leaves it with no hashes)
        const int64_t n = 40;
        std::vector<uint32_t> pages(n);
        for (int64_t i = 0; i < n; i++) pages[i] = (uint32_t)(200 + i);
        std::vector<uint8_t> out(n * 4096), ok(n);
        Capture cap;
        cap.buf_cached = true;
        refuse_from = (size_t)n * msync_diff::kBlocks * sizeof(uint64_t);
        copy_pages(pages.data(), n, out.data(), ok.data(), nullptr, nullptr, &cap);
        refuse_from = SIZE_MAX;
        EXPECT(cap.bh_ok.empty());
        for (int64_t i = 0; i < n; i++) EXPECT(ok[i] && std::memcmp(out.data() + i * 4096, guest.data() + (uint64_t)pages[i] * 4096, 4096) == 0);
        const size_t need = (size_t)n * msync_diff::kBlocks;
        std::vector<uint64_t> big(need * 50, 5), kept;
        refuse_from = need * sizeof(uint64_t);
        const bool kept_ok = bh_keep(kept, big, (size_t)n);
        refuse_from = SIZE_MAX;
        EXPECT(!kept_ok && kept.empty());   // (false: take_capture keeps no validity for hashes it has not)
        std::vector<uint64_t> drain;
        while (bh_get(drain), !drain.empty()) drain.clear();
    }
    std::printf("PASS: copy_pairs and copy_pages share the helpers; each call returns with its own copies made, "
                "its own parts run by itself when the helpers are busy\n");
    std::fflush(stdout);
    // (the helpers are detached and wait on copy_helpers' condition variable for good: running its destructor at exit would
    // wait for them, as the game never does)
    std::_Exit(0);
}

TEST_CASE("copy_pairs and copy_pages share the helpers; each call returns with its own copies made") {
    ScopedEnv threads("RX_VK_CAPTURE_THREADS", "2");
    ScopedEnv low_spec("RX_VK_LOW_SPEC", "");
    const SelfRun r = run_self("helpers");
    CAPTURE(r.out);
    CHECK(r.status == 0);
    CHECK(r.out.find("PASS") != std::string::npos);
}
LS_SELF_MAIN(run_case)
