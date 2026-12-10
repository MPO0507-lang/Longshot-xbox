// Give the production adapter a fresh process for its fixed guest-address mappings.
#include "self_run.h"

extern "C" int physics_native_case(const char* mode);

TEST_CASE("the production EPA adapter checks address ranges and marks both sides of a page boundary") {
    const SelfRun result = run_self("epa");
    CHECK_MESSAGE(result.status == 0, result.out);
}

LS_SELF_MAIN(physics_native_case)
