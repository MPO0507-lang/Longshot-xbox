// Exercise the actual matrix and store. Later guest passes need a separate in-game check.
#include "glsl_vec3.h"
#include <cstdio>

static float dot(vec3 a, vec3 b) { return a.r * b.r + a.g * b.g + a.b * b.b; }
struct vec4 { vec3 rgb; float alpha; };

static vec3 store(vec3 c) {
    vec3 stored;
    const int dst = 0, g = 0;
    auto imageStore = [&](int, int, vec4 pixel) { stored = pixel.rgb; };
#include "cut/psycho_signed_output.inc"
    return stored;
}

int main() {
    const vec3 red = store(vec3(1, 0, 0)), white = store(vec3(1));
    if (!(red.r > 1.65f && red.g < -0.12f && red.b < -0.018f &&
          abs(white.r - 1) < 1e-5f && abs(white.g - 1) < 1e-5f && abs(white.b - 1) < 1e-5f)) {
        std::fprintf(stderr, "lost signed colour at the upscale store\n");
        return 1;
    }
}
