/* Longshot's bitwise fmodf, based on musl's integer significand reduction.
   SPDX-License-Identifier: GPL-3.0-or-later */
#include <stdint.h>

/* Normalize both significands, reduce at the divisor's exponent,
   then rescale. This version works on the bits so it never changes MXCSR. */
static int normalize(uint32_t *magnitude) {
    const int exp = *magnitude >> 23;
    if (exp) {
        *magnitude = (*magnitude & 0x7fffffu) | 0x800000u;
        return exp;
    }
    const int shift = __builtin_clz(*magnitude) - 8;
    *magnitude <<= shift;
    return 1 - shift;
}

uint32_t libm_mu_fmodf_bits(uint32_t a, uint32_t b) {
    const uint32_t sign = a & 0x80000000u;
    uint32_t x = a & 0x7fffffffu, y = b & 0x7fffffffu;
    if (!y || x >= 0x7f800000u || y > 0x7f800000u) return 0x7fc00000u;
    if (x <= y) return x == y ? sign : a;

    const int ex = normalize(&x), ey = normalize(&y);
    int distance = ex - ey;
    /* A significand has 24 bits. Each reduction can consume up to 40
       exponent bits without overflowing the 64-bit dividend. */
    while (distance > 40) {
        x = ((uint64_t)x << 40) % y;
        distance -= 40;
    }
    x = ((uint64_t)x << distance) % y;
    if (!x) return sign;

    const int shift = __builtin_clz(x) - 8;
    const int exp = ey - shift;
    x <<= shift;
    if (exp <= 0) return sign | (x >> (1 - exp));
    return sign | ((uint32_t)exp << 23) | (x & 0x7fffffu);
}

float fmodf(float x, float y) {
    const union { float f; uint32_t u; } a = {x}, b = {y};
    const union { float f; uint32_t u; } result = {.u = libm_mu_fmodf_bits(a.u, b.u)};
    return result.f;
}
