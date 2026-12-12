// Run the renderer's band planner and the shader's early exit on rounded workgroups.
#include "check.h"
#include "std_all.h"

using Ranges = std::vector<std::pair<uint64_t, uint64_t>>;
#include "cut/gpu_upload_rows.inc"

TEST_CASE("two short upload bands leave intervening and trailing texels alone") {
    LevelGeo g{};
    g.tw = 16;
    g.th = 58;
    g.td = 1;
    const auto geom = row_geom(g, 4);
    REQUIRE(geom.row_bytes == 512);
    constexpr uint64_t base = 4096;
    Ranges dirty{{base + 512, base + 520}};
    join_ranges(dirty, {{base + 520, base + 540}, {base + 2048, base + 2049}});
    REQUIRE(dirty.size() == 2);
    CHECK(dirty.front().second == base + 540);
    uint64_t bytes = 0;
    auto runs = dirty_runs(g, geom, base, 4096, 4, &dirty, false, &bytes);
    std::array<unsigned, 80> writes{};
    for (auto [row, count] : runs) {
        const auto [first, band_rows] = unswizzle_band(g, geom, row, count);
        for (uint32_t y = 0; y < (band_rows + 31) / 32 * 32; ++y) {
            auto invoke = [&] {
                struct { uint32_t y; } gl_GlobalInvocationID{y};
#include "cut/gpu_upload_limit.inc"
                ++writes.at(first + y);
            };
            invoke();
        }
    }
    for (size_t i = 0; i < writes.size(); ++i)
        CHECK(writes[i] == unsigned((8 <= i && i < 16) || (32 <= i && i < 40)));
    CHECK(bytes == 16 * 16 * 4);
    dirty = {{base + 3584, base + 4096}};
    runs = dirty_runs(g, geom, base, 4096, 4, &dirty, false, &bytes);
    REQUIRE(runs.size() == 1);
    CHECK(bytes == 2 * 16 * 4);
    dirty_runs(g, geom, base, 4096, 4, nullptr, true, &bytes);
    CHECK(bytes == 58 * 16 * 4);
}
