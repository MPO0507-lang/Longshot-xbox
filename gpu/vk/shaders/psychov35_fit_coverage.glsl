// Five 32-bit words in std430. The recording initializes covered to zero before each reduction.
struct PsychoV35FitCoverage {
    uint generation_lo;
    uint generation_hi;
    uint width;
    uint height;
    uint covered;
};

bool psychov35_fit_texel_covered(float marker) {
    return marker == 1.0;
}

bool psychov35_fit_complete(PsychoV35FitCoverage fit, uint generation_lo, uint generation_hi, uint width, uint height) {
    return (generation_lo | generation_hi) != 0u && fit.generation_lo == generation_lo && fit.generation_hi == generation_hi &&
           fit.width == width && fit.height == height && width != 0u && height != 0u && width <= 0xffffffffu / height &&
           fit.covered == width * height;
}
