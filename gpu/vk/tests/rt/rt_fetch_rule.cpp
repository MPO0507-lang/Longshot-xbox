// Position fetch is off by default on AMD's Windows driver with the proprietary shader compiler (#3625), on elsewhere.
#include "check.h"
#include "rt_fetch_rule.h"

TEST_CASE("position fetch default: AMD Windows proprietary compiler is off, others on") {
  using namespace rt_fetch_rule;
  const char* pro = "26.11.2 (proprietary shader compiler)";
  CHECK_FALSE(default_on(true, 1, pro));
  CHECK(default_on(false, 1, pro));
  CHECK(default_on(true, 1, "26.11.2 (LLVM 19)"));
  CHECK(default_on(true, 1, nullptr));
  CHECK(default_on(true, 4, pro));   // not AMD's driver
  CHECK(default_on(true, 3, pro));
}

TEST_CASE("position fetch: RX_VK_RT_FETCH decides over the default") {
  using namespace rt_fetch_rule;
  const char* pro = "proprietary shader compiler";
  CHECK_FALSE(wanted(-1, true, 1, pro));
  CHECK(wanted(1, true, 1, pro));
  CHECK_FALSE(wanted(0, true, 4, pro));
  CHECK(wanted(-1, true, 4, pro));
}
