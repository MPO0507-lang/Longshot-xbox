#include "check.h"

#include <cstdint>
#include <iostream>

#ifdef GLUE_NEEDS_V2
#include <cpuid.h>

static bool supports_x86_64_v2() {
    unsigned a, b, c, d;
    constexpr unsigned need = (1u << 0) | (1u << 9) | (1u << 13) | (1u << 19) | (1u << 20) | (1u << 23);
    if (!__get_cpuid(1, &a, &b, &c, &d) || (c & need) != need) return false;
    return __get_cpuid(0x80000001u, &a, &b, &c, &d) && (c & 1);
}
#endif

extern "C" std::uint64_t glue_kernel_digest();

TEST_CASE("the glue leaves give the same answers at every build level") {
#ifdef GLUE_NEEDS_V2
    if (!supports_x86_64_v2()) {
        std::cout << "SKIP: this CPU does not run x86-64-v2\n";
        return;
    }
#endif

    const auto path = (std::filesystem::path(LS_BUILD) / "glue_kernels.digest").string();
    const auto digest = std::to_string(glue_kernel_digest());
#ifdef GLUE_DIGEST_REFERENCE
    std::ofstream reference(path, std::ios::binary);
    reference << digest;
    reference.close();
    REQUIRE_MESSAGE(reference.good(), "cannot write ", path);
#else
    CHECK(read_file(path) == digest);
#endif
}
