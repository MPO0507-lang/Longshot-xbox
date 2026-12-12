#include <array>
#include <cassert>
#include <cstdint>
#include <limits>
using uint = std::uint32_t;
#include "psychov35_fit_coverage.glsl"

int main() {
    constexpr uint width = 4, height = 4, lo = 5, hi = 2;
    std::array<float, width * height> markers;
    PsychoV35FitCoverage proof{lo, hi, width, height, 0};
    const auto prepare = [&] {
        proof.covered = 0;
        for (float marker : markers) proof.covered += psychov35_fit_texel_covered(marker);
        return psychov35_fit_complete(proof, lo, hi, width, height);
    };

    markers.fill(-1.0f);
    assert(!prepare() && proof.covered == 0);  // (wholly clipped)
    markers.fill(1.0f);
    markers[3] = -1.0f;
    markers[4] = std::numeric_limits<float>::quiet_NaN();
    assert(!prepare() && proof.covered == 14);  // (partially clipped or unwritten)
    markers.fill(1.0f);
    assert(prepare());
    assert(!psychov35_fit_complete(proof, lo + 1, hi, width, height));
    assert(!psychov35_fit_complete(proof, lo, hi + 1, width, height));
    assert(!psychov35_fit_complete(proof, lo, hi, 8, 2));  // (resize with an unchanged area)
    assert(!psychov35_fit_complete({0, 0, width, height, 16}, 0, 0, width, height));
    assert(!psychov35_fit_complete({lo, hi, 0, height, 0}, lo, hi, 0, height));
    assert(!psychov35_fit_complete({lo, hi, 65536, 65536, 0}, lo, hi, 65536, 65536));
}
