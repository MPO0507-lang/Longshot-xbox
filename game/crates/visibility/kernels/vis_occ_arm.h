/* The Arm architecture's float rules the occlusion kernels need, as plain C helpers (header-only, gnu11). Each follows
   the named pseudo-code function of the Arm Architecture Reference Manual for single precision, rounding to nearest
   with ties to even. None of them reads or changes MXCSR; under flush-to-zero the caller runs with MXCSR's
   flush-to-zero and denormals-are-zero bits set (INTERFACE.md). */
#ifndef VIS_OCC_ARM_H
#define VIS_OCC_ARM_H
#include <stdint.h>
#include <string.h>

static inline uint32_t vis_bits(float f) { uint32_t u; memcpy(&u, &f, 4); return u; }
static inline float vis_float(uint32_t u) { float f; memcpy(&f, &u, 4); return f; }

/* FPRecipEstimate for a binary32 operand given as its bits (fz: FPCR.FZ). An estimate of 1/x to 8 bits, from the
   architecture's table (RecipEstimate). A NaN operand gives that NaN, quieted. */
static inline uint32_t vis_arm_recip_estimate(uint32_t x, int fz) {
    const uint32_t sign = x & 0x80000000u;
    uint32_t a = x & 0x7fffffffu;
    if (a > 0x7f800000u)
        return x | 0x00400000u;
    if (fz && a < 0x00800000u)
        a = 0; /* a subnormal operand counts as a zero of its sign */
    if (a == 0x7f800000u)
        return sign; /* an infinity: a zero */
    if (a < 0x00200000u)
        return sign | 0x7f800000u; /* a zero, or below 2^-128: the result overflows to an infinity */
    if (fz && a >= 0x7e800000u)
        return sign; /* 2^126 or more under flush-to-zero: the result is tiny, a zero */
    int exp = (int)(a >> 23);
    uint64_t frac = (uint64_t)(a & 0x7fffffu) << 29; /* the 52-bit fraction of the pseudo-code */
    const uint64_t mask = (UINT64_C(1) << 52) - 1;
    if (exp == 0) {
        if (!((frac >> 51) & 1)) {
            exp = -1;
            frac = (frac << 2) & mask;
        } else {
            frac = (frac << 1) & mask;
        }
    }
    const uint32_t scaled = 256u | (uint32_t)(frac >> 44); /* 256 .. 511 */
    const uint32_t b = (UINT32_C(1) << 19) / (scaled * 2u + 1u);
    const uint32_t est = (b + 1u) / 2u; /* 256 .. 511 */
    int rexp = 253 - exp;
    uint64_t rfrac = (uint64_t)(est & 0xffu) << 44;
    if (rexp == 0) {
        rfrac = (UINT64_C(1) << 51) | (rfrac >> 1);
    } else if (rexp == -1) {
        rfrac = (UINT64_C(1) << 50) | (rfrac >> 2);
        rexp = 0;
    }
    return sign | ((uint32_t)rexp << 23) | (uint32_t)(rfrac >> 29);
}

/* FPToFixed to a signed 32-bit integer, rounding toward zero: a NaN gives 0, a value out of range the nearest end of
   the range. */
static inline int32_t vis_arm_to_int32(float f) {
    if (f != f)
        return 0;
    if (f >= 2147483648.0f)
        return INT32_MAX;
    if (f <= -2147483648.0f)
        return INT32_MIN;
    return (int32_t)f;
}

/* FPMin and FPMax of two values (FPCR.DN clear): a NaN operand gives a NaN (the first signalling one quieted, else the
   first quiet one); of two zeros the minimum is -0 unless both are +0, the maximum +0 unless both are -0. */
static inline float vis_arm_nan2(float a, float b) {
    const uint32_t x = vis_bits(a), y = vis_bits(b);
    const int na = (x & 0x7fffffffu) > 0x7f800000u, nb = (y & 0x7fffffffu) > 0x7f800000u;
    if (na && !(x & 0x00400000u))
        return vis_float(x | 0x00400000u);
    if (nb && !(y & 0x00400000u))
        return vis_float(y | 0x00400000u);
    return na ? a : b;
}
static inline float vis_arm_min(float a, float b) {
    if (a != a || b != b)
        return vis_arm_nan2(a, b);
    if (a == b)
        return vis_float(vis_bits(a) | vis_bits(b));
    return a < b ? a : b;
}
static inline float vis_arm_max(float a, float b) {
    if (a != a || b != b)
        return vis_arm_nan2(a, b);
    if (a == b)
        return vis_float(vis_bits(a) & vis_bits(b));
    return a > b ? a : b;
}

/* FPMulAdd: c + a * b with one rounding. With the hardware's fused multiply-add where the build has it; else exactly
   through binary64: the product is exact there, the sum is rounded to odd, and the one rounding to binary32 that
   follows is then the correctly rounded result. Under MXCSR's denormals-are-zero and flush-to-zero both forms read a
   subnormal operand as a zero and flush a subnormal result after rounding. */
static inline float vis_fmaf(float a, float b, float c) {
#if defined(__FMA__)
    return __builtin_fmaf(a, b, c);
#else
    volatile double p = (double)a * (double)b;
    volatile double cc = (double)c;
    double s = p + cc;
    if (s - s == 0.0) { /* finite: the sum's rounding error, exactly (two-sum) */
        const double bv = s - p;
        const double err = (p - (s - bv)) + (cc - bv);
        uint64_t u;
        memcpy(&u, &s, 8);
        if (err != 0.0 && !(u & 1u)) {
            if ((err > 0.0) == (s > 0.0))
                u += 1u;
            else
                u -= 1u;
            memcpy(&s, &u, 8);
        }
    }
    return (float)s;
#endif
}

#endif
