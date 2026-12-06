// Hook reads use the same guest pages and Windows first-touch handler as the lifted code.
#include "check.h"
#include "builder/rt/a64_config.h"
#include <array>
#include <cstdint>
#include <cstring>

#ifdef _WIN32
#define WIN32_LEAN_AND_MEAN
#include <windows.h>
extern "C" void* hook_read_install_handler();

static DWORD state(const void* p) {
    MEMORY_BASIC_INFORMATION info{};
    REQUIRE(VirtualQuery(p, &info, sizeof info) != 0);
    return info.State;
}
#else
#include <sys/mman.h>
#endif

extern "C" uint64_t hos_guest_end();
extern "C" int hos_hook_read(uint64_t a, void* dst, uint64_t n);
extern "C" int hos_mem_copy_out(uint64_t a, void* dst, uint64_t n);

TEST_CASE("hook reads check the window and observe first touch and decommit") {
    constexpr size_t chunk = 65536;
    const uint64_t end = hos_guest_end();
    const uint64_t start = end - 2 * chunk;
    auto* p = reinterpret_cast<uint8_t*>(A64_HOST_BASE + start);
    const std::array<uint8_t, 4> initial{1, 2, 3, 4}, zeros{};
    auto out = initial;
#ifdef _WIN32
    void* veh = hook_read_install_handler();
    REQUIRE(veh != nullptr);
    REQUIRE(VirtualAlloc(p, 2 * chunk, MEM_RESERVE, PAGE_READWRITE) == p);
#else
    REQUIRE(mmap(p, 2 * chunk, PROT_READ | PROT_WRITE, MAP_PRIVATE | MAP_ANONYMOUS, -1, 0) == p);
#endif
    CHECK_FALSE(hos_hook_read(0xfffff, out.data(), out.size()));
    CHECK_FALSE(hos_hook_read(end - 3, out.data(), out.size()));
    CHECK_FALSE(hos_hook_read(UINT64_MAX, out.data(), out.size()));
    CHECK_FALSE(hos_hook_read(start, out.data(), UINT64_MAX));
    CHECK_FALSE(hos_hook_read(end, out.data(), 0));
    CHECK_FALSE(hos_hook_read(0, out.data(), 0));
    CHECK(out == initial);
    CHECK(hos_hook_read(start, out.data(), 0));
#ifdef _WIN32
    CHECK_FALSE(hos_mem_copy_out(start + 13, out.data(), out.size()));
    REQUIRE(state(p) == MEM_RESERVE);
#endif
    REQUIRE(hos_hook_read(start + 13, out.data(), out.size()));
    CHECK(out == zeros);
#ifdef _WIN32
    CHECK(state(p) == MEM_COMMIT);
    REQUIRE(state(p + chunk - 1) == MEM_COMMIT);
    CHECK(state(p + chunk) == MEM_RESERVE);
#endif
    p[chunk - 1] = 7;
    REQUIRE(hos_hook_read(start + chunk - 1, out.data(), out.size()));
    const std::array<uint8_t, 4> crossing{7, 0, 0, 0};
    CHECK(out == crossing);
    std::memcpy(p + 4096, initial.data(), out.size());
#ifdef _WIN32
    DWORD old;
    REQUIRE(VirtualProtect(p + 4096, 4096, PAGE_READONLY, &old) != 0);
#endif
    REQUIRE(hos_hook_read(start + 4096, out.data(), out.size()));
    CHECK(out == initial);
#ifdef _WIN32
    REQUIRE(VirtualProtect(p + 4096, 4096, old, &old) != 0);
    CHECK(old == PAGE_READONLY);
    REQUIRE(VirtualFree(p + 4096, 4096, MEM_DECOMMIT) != 0);
    CHECK(state(p + 4096) == MEM_RESERVE);
#else
    REQUIRE(madvise(p + 4096, 4096, MADV_DONTNEED) == 0);
#endif
    REQUIRE(hos_hook_read(start + 4096, out.data(), out.size()));
    CHECK(out == zeros);
    CHECK(p[chunk - 1] == 7);
    std::memcpy(p + 2 * chunk - out.size(), initial.data(), out.size());
    REQUIRE(hos_hook_read(end - out.size(), out.data(), out.size()));
    CHECK(out == initial);
#ifdef _WIN32
    CHECK(state(p + 4096) == MEM_COMMIT);
    CHECK(VirtualFree(p, 0, MEM_RELEASE) != 0);
    CHECK(RemoveVectoredExceptionHandler(veh) != 0);
#else
    CHECK(munmap(p, 2 * chunk) == 0);
#endif
}
