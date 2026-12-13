// Five 32-bit words in std430. The recording initializes covered to zero before each reduction.
struct WideFitCoverage {
    uint generation_lo;
    uint generation_hi;
    uint width;
    uint height;
    uint covered;
};

bool wide_fit_texel_covered(float marker) {
    return marker == 1.0;
}

bool wide_fit_complete(WideFitCoverage fit, uint generation_lo, uint generation_hi, uint width, uint height) {
    return (generation_lo | generation_hi) != 0u && fit.generation_lo == generation_lo && fit.generation_hi == generation_hi &&
           fit.width == width && fit.height == height && width != 0u && height != 0u && width <= 0xffffffffu / height &&
           fit.covered == width * height;
}
