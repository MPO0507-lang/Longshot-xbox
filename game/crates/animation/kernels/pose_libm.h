/* The two library functions the driver-list sum calls, as the game's SDK computes them: arc cosine and two-argument
   arc tangent in single precision. They are musl 1.2.5's acosf, atanf and atan2f (FreeBSD msun's, by way of musl) with
   the multiply-adds that the SDK's build fuses written as fused operations, and acosf's two edge results as FreeBSD
   returns them (pi/2 for a tiny argument, pi at -1, each rounded to nearest). Nothing here is taken from the game.

   For operands that are zero or of magnitude in [2^-63, 2^63) every operation below is an ordinary IEEE operation on
   normal numbers or zeros, so the results are the same with flush-to-zero on or off.

   The fused operations need a build with FMA3 (__FMA__): without it these functions must not be called.

   origin: FreeBSD /usr/src/lib/msun/src/e_acosf.c, s_atanf.c, e_atan2f.c
   Conversion to float by Ian Lance Taylor, Cygnus Support, ian@cygnus.com.
   ====================================================
   Copyright (C) 1993 by Sun Microsystems, Inc. All rights reserved.

   Developed at SunPro, a Sun Microsystems, Inc. business.
   Permission to use, copy, modify, and distribute this
   software is freely granted, provided that this notice
   is preserved.
   ====================================================
   musl as a whole is licensed under the standard MIT license (Copyright (c) 2005-2020 Rich Felker, et al.). */
#ifndef POSE_LIBM_H
#define POSE_LIBM_H
#include <stdint.h>
#include <string.h>
#if defined(__clang__)
#pragma clang fp contract(off)
#elif defined(__GNUC__)
#pragma GCC optimize("fp-contract=off")
#endif

static inline uint32_t pose_bits(float f) { uint32_t u; memcpy(&u, &f, 4); return u; }
static inline float pose_float(uint32_t u) { float f; memcpy(&f, &u, 4); return f; }

static inline float pose_acos_ratio(float z)
{
    const float p0 = 1.6666586697e-01f, p1 = -4.2743422091e-02f, p2 = -8.6563630030e-03f, q1 = -7.0662963390e-01f;
    const float p = z * __builtin_fmaf(z, __builtin_fmaf(z, p2, p1), p0);
    const float q = __builtin_fmaf(z, q1, 1.0f);
    return p / q;
}

/* arc cosine of x, |x| <= 1 */
static inline float pose_acosf(float x)
{
    const float pio2_hi = 1.5707962513e+00f, pio2_lo = 7.5497894159e-08f;
    const uint32_t hx = pose_bits(x), ix = hx & 0x7fffffffu;
    if (ix >= 0x3f800000u)
        return (hx >> 31) ? 0x1.921fb6p+1f : 0.0f;              /* -1: pi; 1: 0 */
    if (ix < 0x3f000000u) {
        if (ix <= 0x32800000u)
            return 0x1.921fb6p+0f;                               /* |x| < 2^-26: pi/2 */
        return pio2_hi - (x - __builtin_fmaf(-x, pose_acos_ratio(x * x), pio2_lo));
    }
    if (hx >> 31) {
        const float z = (1.0f + x) * 0.5f, s = __builtin_sqrtf(z);
        const float w = __builtin_fmaf(pose_acos_ratio(z), s, -pio2_lo);
        return 2.0f * (pio2_hi - (s + w));
    }
    const float z = (1.0f - x) * 0.5f, s = __builtin_sqrtf(z);
    const float df = pose_float(pose_bits(s) & 0xfffff000u);
    const float c = __builtin_fmaf(-df, df, z) / (s + df);
    const float w = __builtin_fmaf(pose_acos_ratio(z), s, c);
    return 2.0f * (df + w);
}

/* arc tangent of x, x not a NaN */
static inline float pose_atanf(float x)
{
    static const float hi[] = {4.6364760399e-01f, 7.8539812565e-01f, 9.8279368877e-01f, 1.5707962513e+00f};
    static const float lo[] = {5.0121582440e-09f, 3.7748947079e-08f, 3.4473217170e-08f, 7.5497894159e-08f};
    static const float t[] = {3.3333328366e-01f, -1.9999158382e-01f, 1.4253635705e-01f, -1.0648017377e-01f,
                              6.1687607318e-02f};
    uint32_t ix = pose_bits(x);
    const uint32_t sign = ix >> 31;
    int id;
    ix &= 0x7fffffffu;
    if (ix >= 0x4c800000u) {
        const float z = hi[3] + 0x1p-120f;
        return sign ? -z : z;
    }
    if (ix < 0x3ee00000u) {
        if (ix < 0x39800000u)
            return x;
        id = -1;
    } else {
        x = __builtin_fabsf(x);
        if (ix < 0x3f980000u) {
            if (ix < 0x3f300000u) {
                id = 0;
                x = __builtin_fmaf(2.0f, x, -1.0f) / (2.0f + x);
            } else {
                id = 1;
                x = (x - 1.0f) / (x + 1.0f);
            }
        } else if (ix < 0x401c0000u) {
            id = 2;
            x = (x - 1.5f) / __builtin_fmaf(1.5f, x, 1.0f);
        } else {
            id = 3;
            x = -1.0f / x;
        }
    }
    const float z = x * x, w = z * z;
    const float s1 = z * __builtin_fmaf(w, __builtin_fmaf(w, t[4], t[2]), t[0]);
    const float s2 = w * __builtin_fmaf(w, t[3], t[1]);
    if (id < 0)
        return __builtin_fmaf(-x, s1 + s2, x);
    const float r = hi[id] - (__builtin_fmaf(x, s1 + s2, -lo[id]) - x);
    return sign ? -r : r;
}

/* arc tangent of y / x in the quadrant of (x, y); neither a NaN nor an infinity */
static inline float pose_atan2f(float y, float x)
{
    const float pi = 3.1415927410e+00f, pi_lo = -8.7422776573e-08f;
    uint32_t ix = pose_bits(x), iy = pose_bits(y);
    if (ix == 0x3f800000u)
        return pose_atanf(y);
    const uint32_t m = ((iy >> 31) & 1u) | ((ix >> 30) & 2u);
    ix &= 0x7fffffffu;
    iy &= 0x7fffffffu;
    if (iy == 0)
        return m == 2 ? pi : m == 3 ? -pi : y;
    if (ix == 0)
        return (m & 1u) ? -pi / 2 : pi / 2;
    if (ix + (26u << 23) < iy)
        return (m & 1u) ? -pi / 2 : pi / 2;
    float z;
    if ((m & 2u) && iy + (26u << 23) < ix)
        z = 0.0f;
    else
        z = pose_atanf(__builtin_fabsf(y / x));
    switch (m) {
    case 0: return z;
    case 1: return -z;
    case 2: return pi - (z - pi_lo);
    default: return (z - pi_lo) - pi;
    }
}
#endif
