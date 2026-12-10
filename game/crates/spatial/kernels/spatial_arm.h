/* The Arm's single-precision arithmetic rules that the distance walk depends on, as plain C helpers on binary32 bit
   patterns. Written from the Arm Architecture Reference Manual's definitions (FPProcessNaNs, FPProcessNaNs3,
   FPMulAdd, FPSqrt, FPCompare, flush-to-zero); nothing here is taken from the game. A kernel may use these helpers,
   copy them, or compute the same results its own way.

   Conventions:
   - A value is its 32 bits (uint32_t). `fz` is 1 when flush-to-zero is on.
   - Under flush-to-zero every arithmetic operation and every comparison reads a subnormal operand as a zero of the
     same sign, and a result whose exact value is nonzero and below 2^-126 in magnitude becomes a zero of the same
     sign. Sign changes, absolute values and bit selections do not flush.
   - A NaN made by an operation from operands that are not NaNs is the default NaN, bits 0x7fc00000.
   - A NaN operand: the first signalling NaN among the operands in the stated order, made quiet (bit 22 set), else the
     first quiet NaN in that order, unchanged.
   - The boundary class (SPEC.md section 1.4): under flush-to-zero, an operation whose exact value v has
     2^-126 - 2^-150 <= |v| < 2^-126. The Arm gives a zero; main's lift gives +-2^-126. The helpers that can meet it
     set *boundary to 1 (they never clear it).

   The host must run these with the SSE control word at round to nearest, flush-to-zero and denormals-are-zero off
   (the caller's default). Built with -ffp-contract=off. */
#ifndef SPATIAL_ARM_H
#define SPATIAL_ARM_H
#include <math.h>
#include <stdint.h>
#include <string.h>

#if defined(__clang__)
#pragma clang fp contract(off)
#endif

#define SA_DEFAULT_NAN 0x7fc00000u
#define SA_MIN_NORMAL 0x00800000u

static inline float sa_f(uint32_t u) { float f; memcpy(&f, &u, 4); return f; }
static inline uint32_t sa_u(float f) { uint32_t u; memcpy(&u, &f, 4); return u; }
static inline double sa_dbl(uint64_t u) { double d; memcpy(&d, &u, 8); return d; }
static inline uint64_t sa_dbits(double d) { uint64_t u; memcpy(&u, &d, 8); return u; }

static inline int sa_nan(uint32_t a) { return (a & 0x7fffffffu) > 0x7f800000u; }
static inline int sa_snan(uint32_t a) { return sa_nan(a) && !(a & 0x00400000u); }
static inline int sa_inf(uint32_t a) { return (a & 0x7fffffffu) == 0x7f800000u; }
static inline int sa_zero(uint32_t a) { return (a & 0x7fffffffu) == 0; }

/* An operand as an operation reads it: a subnormal is a zero of its sign under flush-to-zero. */
static inline uint32_t sa_in(uint32_t a, int fz) {
    return (fz && !(a & 0x7f800000u)) ? (a & 0x80000000u) : a;
}
/* A rounded result as the Arm leaves it: a subnormal result is a zero of its sign under flush-to-zero. (For a sum or
   a difference, and for a product or fused result outside the boundary class, rounding then flushing equals the Arm's
   flushing of the exact value.) */
static inline uint32_t sa_out(uint32_t r, int fz) {
    return (fz && !(r & 0x7f800000u)) ? (r & 0x80000000u) : r;
}

/* NaN operands of a two-operand operation, first operand first. Returns 1 and the result when either is a NaN. */
static inline int sa_nans2(uint32_t a, uint32_t b, uint32_t *r) {
    if (sa_snan(a)) { *r = a | 0x00400000u; return 1; }
    if (sa_snan(b)) { *r = b | 0x00400000u; return 1; }
    if (sa_nan(a)) { *r = a; return 1; }
    if (sa_nan(b)) { *r = b; return 1; }
    return 0;
}

/* a + b, a - b (operand order as written: it decides which NaN is kept). */
static inline uint32_t sa_add(uint32_t a, uint32_t b, int fz) {
    uint32_t r;
    a = sa_in(a, fz), b = sa_in(b, fz);
    if (sa_nans2(a, b, &r)) return r;
    r = sa_u(sa_f(a) + sa_f(b));
    return sa_nan(r) ? SA_DEFAULT_NAN : sa_out(r, fz);
}
static inline uint32_t sa_sub(uint32_t a, uint32_t b, int fz) {
    uint32_t r;
    a = sa_in(a, fz), b = sa_in(b, fz);
    if (sa_nans2(a, b, &r)) return r;
    r = sa_u(sa_f(a) - sa_f(b));
    return sa_nan(r) ? SA_DEFAULT_NAN : sa_out(r, fz);
}
/* |a - b|: the difference, then its sign bit cleared (a NaN difference too). */
static inline uint32_t sa_absdiff(uint32_t a, uint32_t b, int fz) { return sa_sub(a, b, fz) & 0x7fffffffu; }

/* The boundary class for an exact value given as an unevaluated sum hi + lo of two doubles (|lo| at most half an ulp
   of hi, or lo = 0): 2^-126 - 2^-150 <= |hi + lo| < 2^-126. */
static inline int sa_class2(double hi, double lo) {
    const double n = 0x1p-126, l = 0x1p-126 - 0x1p-150;
    if (hi < 0) hi = -hi, lo = -lo;
    if (hi > l && hi < n) return 1;
    if (hi == n) return lo < 0;
    if (hi == l) return lo >= 0;
    return 0;
}

/* a * b. */
static inline uint32_t sa_mul(uint32_t a, uint32_t b, int fz, int *boundary) {
    uint32_t r;
    a = sa_in(a, fz), b = sa_in(b, fz);
    if (sa_nans2(a, b, &r)) return r;
    if ((sa_inf(a) && sa_zero(b)) || (sa_zero(a) && sa_inf(b))) return SA_DEFAULT_NAN;
    const double p = (double)sa_f(a) * (double)sa_f(b); /* exact */
    if (fz && sa_class2(p, 0.0)) *boundary = 1;
    return sa_out(sa_u((float)p), fz);
}

/* The exactly rounded binary32 value of the exact sum p + c (p exact in double, c a float), with the exact sum's
   two-double form for the class test. Round to odd at 53 bits, then to 24: one rounding. */
static inline float sa_round_sum(double p, double c, double *hi, double *lo) {
    const double s = p + c;
    const double bb = s - p;
    const double e = (p - (s - bb)) + (c - bb);
    *hi = s, *lo = e;
    double t = s;
    if (e != 0.0 && !(sa_dbits(s) & 1)) {
        uint64_t u = sa_dbits(s);
        /* step one ulp toward the exact value (s is nonzero here: e != 0 needs a rounded sum) */
        if ((e > 0) == (s > 0)) u += 1; else u -= 1;
        t = sa_dbl(u);
    }
    return (float)t;
}

/* addend + a * b with one rounding (a fused multiply-add). NaN operands in the order addend, a, b; a quiet NaN
   addend with an infinite and a zero factor gives the default NaN. */
static inline uint32_t sa_fma(uint32_t addend, uint32_t a, uint32_t b, int fz, int *boundary) {
    uint32_t c = sa_in(addend, fz);
    a = sa_in(a, fz), b = sa_in(b, fz);
    const int inf_zero = (sa_inf(a) && sa_zero(b)) || (sa_zero(a) && sa_inf(b));
    if (sa_snan(c)) return c | 0x00400000u;
    if (sa_snan(a)) return a | 0x00400000u;
    if (sa_snan(b)) return b | 0x00400000u;
    if (sa_nan(c)) return inf_zero ? SA_DEFAULT_NAN : c;
    if (sa_nan(a)) return a;
    if (sa_nan(b)) return b;
    if (inf_zero) return SA_DEFAULT_NAN;
    const double p = (double)sa_f(a) * (double)sa_f(b); /* exact */
    const double cd = (double)sa_f(c);
    if (isinf(p) || isinf(cd)) {
        if (isinf(p) && isinf(cd) && (p > 0) != (cd > 0)) return SA_DEFAULT_NAN;
        return sa_u((float)(isinf(cd) ? cd : p));
    }
    if (p == 0.0 && cd == 0.0) {
        /* two zeros: the addend's sign when the signs agree, else +0 */
        return (signbit(p) && signbit(cd)) ? 0x80000000u : 0u;
    }
    double hi, lo;
    const float r = sa_round_sum(p, cd, &hi, &lo);
    if (fz && sa_class2(hi, lo)) *boundary = 1;
    return sa_out(sa_u(r), fz);
}

/* The square root. A NaN operand: itself, made quiet. A negative nonzero operand: the default NaN. */
static inline uint32_t sa_sqrt(uint32_t a, int fz) {
    a = sa_in(a, fz);
    if (sa_nan(a)) return a | 0x00400000u;
    if (sa_zero(a)) return a;
    if (a & 0x80000000u) return SA_DEFAULT_NAN;
    return sa_u(sqrtf(sa_f(a)));
}

/* Comparisons of the values as an operation reads them (subnormals as zeros under flush-to-zero). Each is false when
   either operand is a NaN (unordered). +0 equals -0. */
static inline int sa_lt(uint32_t a, uint32_t b, int fz) { return sa_f(sa_in(a, fz)) < sa_f(sa_in(b, fz)); }
static inline int sa_le(uint32_t a, uint32_t b, int fz) { return sa_f(sa_in(a, fz)) <= sa_f(sa_in(b, fz)); }
static inline int sa_gt(uint32_t a, uint32_t b, int fz) { return sa_f(sa_in(a, fz)) > sa_f(sa_in(b, fz)); }
static inline int sa_ge(uint32_t a, uint32_t b, int fz) { return sa_f(sa_in(a, fz)) >= sa_f(sa_in(b, fz)); }

#endif
