/* A model's bounding sphere from its bones' spheres: host kernel, written from SPEC.md / INTERFACE.md.
   Two paths over the same validated call:
   - a vector path (AVX2 + FMA builds) that computes the call with plain host arithmetic into private storage and
     accepts it only when every input and every result that could matter is zero or comfortably normal and finite
     (magnitude accumulators; no MXCSR access at all), and
   - a careful scalar path that applies SPEC.md section 4's class test to every operation; it answers exactly the
     class and is the only path on the other builds. */
#include "bounds_bsphere.h"
#include <string.h>
#if defined(__SSE2__)
#include <immintrin.h>
#endif

#define EPS_BITS UINT32_C(0x38d1b717)

typedef struct {
    uint32_t C[4], R;      /* the record's centre and radius at the end */
    uint32_t last[5];      /* the last sphere placed */
    int merged, replaced;
} Out;

static inline uint64_t rd64(const uint8_t *p) { uint64_t v; memcpy(&v, p, 8); return v; }
static inline uint32_t rd16(const uint8_t *p) { uint16_t v; memcpy(&v, p, 2); return v; }
static inline uint32_t fb(float f) { uint32_t u; memcpy(&u, &f, 4); return u; }
static inline float bf(uint32_t u) { float f; memcpy(&f, &u, 4); return f; }

/* ------------------------------------------------------------------ the careful scalar path */

typedef struct { int fz, bad; } Kc;

static inline int is_sub(float f) { uint32_t a = fb(f) & 0x7fffffffu; return a - 1u < 0x007fffffu; }
static inline int is_zero(float f) { return (fb(f) & 0x7fffffffu) == 0; }
static inline int is_fin(float f) { return (fb(f) & 0x7fffffffu) < 0x7f800000u; }
static inline int is_large(float f) { uint32_t a = fb(f) & 0x7fffffffu; return a - 0x00800001u <= 0x7f7fffffu - 0x00800001u; }
static inline int is_nan(float f) { return (fb(f) & 0x7fffffffu) > 0x7f800000u; }

static inline void k_check_sum(Kc *k, float a, float b, float t, uint32_t cancel_sign)
{
    if (!is_fin(t)) {
        k->bad = 1;
    } else if (k->fz) {
        if (is_sub(a) || is_sub(b)) {
            k->bad = 1;
        } else if (is_zero(t)) {
            /* Binary32 operands are multiples of 2^-149, so a nonzero sum or difference
               cannot round to zero with flushing off. Equal magnitudes cancel only with
               opposite signs for addition and matching signs for subtraction. */
            if ((fb(a) ^ fb(b)) != cancel_sign && !(is_zero(a) && is_zero(b))) k->bad = 1;
        } else if (!is_large(t)) {
            k->bad = 1;
        }
    }
}

static inline float k_add(Kc *k, float a, float b)
{
    float t = a + b;
    k_check_sum(k, a, b, t, 0x80000000u);
    return t;
}
static inline float k_sub(Kc *k, float a, float b)
{
    float t = a - b;
    k_check_sum(k, a, b, t, 0);
    return t;
}
static inline float k_mul(Kc *k, float a, float b)
{
    float t = a * b;
    if (!(is_large(t) || ((is_zero(a) || is_zero(b)) && is_fin(t))) || (k->fz && (is_sub(a) || is_sub(b)))) k->bad = 1;
    return t;
}
static inline float k_div(Kc *k, float a, float b)
{
    float t;
    if (is_zero(b)) { k->bad = 1; return 0.0f; }
    t = a / b;
    if (!(is_large(t) || (is_zero(a) && is_fin(t))) || (k->fz && (is_sub(a) || is_sub(b)))) k->bad = 1;
    return t;
}
static inline float k_sqrt(Kc *k, float a)
{
    float t;
    if (!is_fin(a) || ((fb(a) >> 31) && !is_zero(a)) || (k->fz && is_sub(a))) { k->bad = 1; return 0.0f; }
#if defined(__SSE2__)
    t = _mm_cvtss_f32(_mm_sqrt_ss(_mm_set_ss(a)));
#else
    t = __builtin_sqrtf(a);
#endif
    if (!(is_large(t) || is_zero(a))) k->bad = 1;
    return t;
}
static inline void k_cmp(Kc *k, float a, float b)
{
    if (is_nan(a) || is_nan(b) || (k->fz && (is_sub(a) || is_sub(b)))) k->bad = 1;
}

#if !(defined(__FMA__) || defined(__aarch64__))
/* w + a * b rounded once, through binary64 (finite operands; the caller rejects everything else) */
static float soft_fma(float a, float b, float w)
{
    double p = (double)a * (double)b;       /* exact */
    double dw = (double)w;
    double s = p + dw;
    double bb = s - p;
    double err = (p - (s - bb)) + (dw - bb); /* exact residual of the sum */
    float f = (float)s;
    if (err != 0.0) {
        uint32_t u = fb(f), a31 = u & 0x7fffffffu;
        if (a31 == 0x7f800000u) {
            /* s was the halfway point above the largest float, and the exact value is below it */
            double tie = 0x1.ffffffp127;
            if (s == tie && err < 0.0) return bf(0x7f7fffffu);
            if (s == -tie && err > 0.0) return bf(0xff7fffffu);
        } else if (a31 < 0x7f800000u && a31 != 0) {
            double df = (double)f;
            if (df != s) {
                int up = s > df;             /* the other neighbour lies above f */
                uint32_t gu = ((u >> 31) != 0) == up ? u - 1u : u + 1u;
                if ((gu & 0x7fffffffu) < 0x7f800000u) {
                    double dg = (double)bf(gu);
                    if (dg - s == s - df && (err > 0.0) == up) return bf(gu);
                }
            }
        }
    }
    return f;
}
#endif

/* fused(w + a * b) */
static inline float k_fma(Kc *k, float w, float a, float b)
{
    float t;
    if (!is_fin(a) || !is_fin(b) || !is_fin(w) || (k->fz && (is_sub(a) || is_sub(b) || is_sub(w)))) {
        k->bad = 1;
        return 0.0f;
    }
#if defined(__FMA__) || defined(__aarch64__)
    t = __builtin_fmaf(a, b, w);
#else
    t = soft_fma(a, b, w);
#endif
    if (!is_large(t)) {
        if (!(is_zero(t) && (double)a * (double)b == -(double)w)) k->bad = 1;
    }
    return t;
}

static int careful(const uint8_t *mem, uint64_t sp, uint64_t pal, const uint8_t *ip, uint32_t n, int fz, Out *o)
{
    Kc k;
    float C[4] = {0, 0, 0, 0}, R = 0, c[4] = {0, 0, 0, 0}, r = 0;
    const float eps = bf(EPS_BITS);
    uint32_t i;
    int j, q;
    k.fz = fz; k.bad = 0;
    o->merged = 0; o->replaced = 0;
    for (i = 0; i < n; i++) {
        float m[16], s[4], L[3], scale;
        memcpy(m, mem + pal + 64u * (uint64_t)rd16(ip + 2u * (uint64_t)i), 64);
        memcpy(s, mem + sp + 16u * (uint64_t)i, 16);
        for (q = 0; q < 4; q++)
            c[q] = k_add(&k, k_fma(&k, k_fma(&k, k_mul(&k, m[q], s[0]), m[4 + q], s[1]), m[8 + q], s[2]), m[12 + q]);
        for (j = 0; j < 3; j++) {
            float P[4];
            for (q = 0; q < 4; q++) P[q] = k_mul(&k, m[4 * j + q], m[4 * j + q]);
            L[j] = k_sqrt(&k, k_add(&k, k_add(&k, P[2], P[0]), k_add(&k, P[3], P[1])));
        }
        scale = L[0];
        k_cmp(&k, scale, L[1]); if (scale < L[1]) scale = L[1];
        k_cmp(&k, scale, L[2]); if (scale < L[2]) scale = L[2];
        r = k_mul(&k, s[3], scale);
        if (k.bad) return 0;
        if (i == 0) {
            memcpy(C, c, 16); R = r;
        } else {
            float D[4], Q[4], dist2, g, e, limit;
            for (q = 0; q < 4; q++) { D[q] = k_sub(&k, c[q], C[q]); Q[q] = k_mul(&k, D[q], D[q]); }
            dist2 = k_add(&k, k_add(&k, Q[2], Q[0]), k_add(&k, Q[3], Q[1]));
            g = k_sub(&k, r, R);
            e = k_mul(&k, g, g);
            k_cmp(&k, e, eps);
            limit = e < eps ? eps : e;
            k_cmp(&k, dist2, limit);
            if (k.bad) return 0;
            if (dist2 < limit) {
                k_cmp(&k, R, r);
                if (!(R > r)) { memcpy(C, c, 16); R = r; o->replaced++; }
            } else {
                float d = k_sqrt(&k, dist2);
                float inv = k_div(&k, 1.0f, d);
                float dd = k_mul(&k, dist2, inv);
                float S = k_add(&k, r, R);
                float Rn = k_mul(&k, k_add(&k, dd, S), 0.5f);
                float t = k_div(&k, k_sub(&k, Rn, R), dd);
                for (q = 0; q < 4; q++) C[q] = k_add(&k, C[q], k_mul(&k, D[q], t));
                R = Rn;
                o->merged++;
            }
            if (k.bad) return 0;
        }
    }
    for (q = 0; q < 4; q++) { o->C[q] = fb(C[q]); o->last[q] = fb(c[q]); }
    o->R = fb(R); o->last[4] = fb(r);
    return 1;
}

/* ------------------------------------------------------------------ the vector path */
#if defined(__AVX2__) && defined(__FMA__) && !defined(BSPHERE_NO_FAST)
#define HAVE_FAST 1
/* The whole call is computed with plain host arithmetic into private storage and accepted only when the guards
   below held for every value; a failed guard sends the call to the careful path.

   Small values. Every input, every placed centre and radius and every merged centre must be zero or at least
   2^-36 in magnitude. Then each product of two inputs lies on the 2^-118 grid, and so do the rounded products,
   the fused steps and the translation: none of them can be tiny and nonzero, and a zero among them is an exact
   zero. A row's squares are zero or at least 2^-72, so its length is zero or at least 2^-36 and the radius is not
   tiny. Any nonzero difference of two centres or radii is at least 2^-60 by binary32 spacing, so its square is
   normal. On the merge path dist2 >= EPS, so dd > 2^-7; dd + S is a multiple of 2^-59, so it and its half are
   zero or normal, and the half (the merged radius) is zero or at least 2^-33 by the spacing near dd; a nonzero
   Rnew - R is at least 2^-60. A nonzero t must be at least 2^-60 (tested), so D * t is normal, and the sum
   C + D * t is zero or normal because C is zero or at least 2^-36.

   Large values. A value that is not finite cannot stay hidden: a centre that is not finite makes dist2 infinite
   or a NaN, which is never below the threshold, so the sphere takes the merge and leaves NaNs in the record for
   good; a radius that is not finite makes (r - R)^2 not finite, which is tested for every later sphere; an
   overflow inside the merge reaches Rnew or the merged centre, and from there the next sphere's test or the
   record at the end, which is tested. Taking the largest squared row length before the square root gives the
   same scale (the square root is monotonic); an input that is not finite reaches the placed centre or radius.

   The magnitude test: for a float's bits x, -2 * x (mod 2^32) drops the sign, is 0 for a zero and falls as the
   magnitude grows, so one unsigned maximum over all of them is at most -2 * bits(2^-36) exactly when each is zero
   or at least 2^-36: a multiplication and a maximum a vector.

   Speed. A sphere that merges costs the latency of SPEC 3.5's chain (square root, two divisions) from one
   merged centre to the next, and nothing can overlap it; the code keeps shuffles, widenings and the halving off
   that path. A sphere that is kept costs operations, not latency: pairs go through three steps one iteration
   apart (place, radii, fold), so that the steps of neighbouring pairs overlap. */
#define AI static inline __attribute__((always_inline))
#define LO_BOUND   UINT32_C(0xa5000000)   /* -2 * bits(2^-36) */
#define T_BOUND    UINT32_C(0xbc000000)   /* -2 * bits(2^-59): for q = 2 t, so t is zero or at least 2^-60 */
#define FIN_BOUND  UINT32_C(0x7f7fffff)   /* the largest finite float */

typedef struct {
    __m128i lo, t, fin;     /* guards of the folds done one at a time */
    int merged, replaced;
} Fold;

/* One later sphere against the record (C, and R in every lane), with its offset, squared distance and threshold
   already made (every lane of r, dist2 and limit holds the same value). */
AI void fold_made(Fold *f, __m128 *C, __m128 *R, __m128 c, __m128 r, __m128 D, __m128 dist2, __m128 limit, __m128i neg2)
{
    if (_mm_comilt_ss(dist2, limit)) {
        if (!_mm_comigt_ss(*R, r)) { *C = c; *R = r; f->replaced++; }
    } else {
        /* SPEC 3.5 with its halving taken off the path from one merged centre to the next. U = dd + S;
           Rnew = U / 2. Halving and doubling are exact here (nothing overflows or is tiny on an accepted call),
           so Rnew - R = (U - 2 R) / 2, t = ((U - 2 R) / dd) / 2 = q / 2, and D * t = (D / 2) * q: each of these
           is the same real number rounded once, so the same float. If 2 R or U - 2 R overflows where the
           routine's own values would not, the merged centre is not finite and the call is declined to the
           careful path. q is tested for t's bound (2 * 2^-60). */
        const __m128 half = _mm_set1_ps(0.5f);
        __m128 d = _mm_sqrt_ps(dist2);
        __m128 inv = _mm_div_ps(_mm_set1_ps(1.0f), d);
        __m128 dd = _mm_mul_ps(dist2, inv);
        __m128 S = _mm_add_ps(r, *R);
        __m128 R2 = _mm_add_ps(*R, *R);
        __m128 Dh = _mm_mul_ps(D, half);
        __m128 U = _mm_add_ps(dd, S);
        __m128 Rn = _mm_mul_ps(U, half);
        __m128 q = _mm_div_ps(_mm_sub_ps(U, R2), dd);
        __m128 N = _mm_add_ps(*C, _mm_mul_ps(Dh, q));
        f->t = _mm_max_epu32(f->t, _mm_mullo_epi32(_mm_castps_si128(q), neg2));
        f->lo = _mm_max_epu32(f->lo, _mm_mullo_epi32(_mm_castps_si128(N), neg2));
        *C = N; *R = Rn; f->merged++;
    }
}

AI void fold_one(Fold *f, __m128 *C, __m128 *R, __m128 c, __m128 r, __m128i neg2)
{
    const __m128 eps = _mm_castsi128_ps(_mm_set1_epi32((int)EPS_BITS));
    __m128 D = _mm_sub_ps(c, *C);
    __m128 Q = _mm_mul_ps(D, D);
    __m128 A = _mm_add_ps(Q, _mm_shuffle_ps(Q, Q, 0x4e));
    __m128 dist2 = _mm_add_ps(A, _mm_shuffle_ps(A, A, 0xb1));
    __m128 g = _mm_sub_ps(r, *R);
    __m128 e = _mm_mul_ps(g, g);
    f->fin = _mm_max_epu32(f->fin, _mm_castps_si128(e));
    fold_made(f, C, R, c, r, D, dist2, _mm_max_ps(eps, e), neg2);
}

typedef struct { __m256 c, nmax; } Placed;

AI __m256 two_rows(const uint8_t *a, const uint8_t *b)
{
    return _mm256_insertf128_ps(_mm256_castps128_ps256(_mm_loadu_ps((const float *)(const void *)a)),
                                _mm_loadu_ps((const float *)(const void *)b), 1);
}

#define GUARD(acc, v) acc = _mm256_max_epu32(acc, _mm256_mullo_epi32(_mm256_castps_si256(v), neg2))

/* Two spheres, one in each 128-bit half: the centres, and the largest squared row length in every lane. */
AI Placed place_pair(const uint8_t *s0, const uint8_t *s1, const uint8_t *m0, const uint8_t *m1, __m256i *lo, __m256i neg2)
{
    Placed p;
    __m256i acc = *lo;
    __m256 s = two_rows(s0, s1);
    __m256 row0 = two_rows(m0, m1);
    __m256 f = _mm256_mul_ps(row0, _mm256_permute_ps(s, 0x00));
    __m256 p0 = _mm256_mul_ps(row0, row0);
    __m256 row1, row2, row3, p1, p2, w, a2, n, m;
    GUARD(acc, s);
    GUARD(acc, row0);
    row1 = two_rows(m0 + 16, m1 + 16);
    f = _mm256_fmadd_ps(row1, _mm256_permute_ps(s, 0x55), f);
    p1 = _mm256_mul_ps(row1, row1);
    GUARD(acc, row1);
    /* w = rows 0 and 1: (P2 + P0), (P3 + P1) each */
    w = _mm256_add_ps(_mm256_shuffle_ps(p0, p1, 0xee), _mm256_shuffle_ps(p0, p1, 0x44));
    row2 = two_rows(m0 + 32, m1 + 32);
    f = _mm256_fmadd_ps(row2, _mm256_permute_ps(s, 0xaa), f);
    p2 = _mm256_mul_ps(row2, row2);
    GUARD(acc, row2);
    /* a2 = row 2's two sums, twice */
    a2 = _mm256_add_ps(_mm256_permute_ps(p2, 0x4e), p2);
    n = _mm256_add_ps(w, _mm256_permute_ps(w, 0xb1));          /* rows 0, 0, 1, 1 */
    a2 = _mm256_add_ps(a2, _mm256_permute_ps(a2, 0xb1));       /* row 2 in every lane */
    m = _mm256_max_ps(n, a2);
    p.nmax = _mm256_max_ps(m, _mm256_permute_ps(m, 0x4e));
    row3 = two_rows(m0 + 48, m1 + 48);
    p.c = _mm256_add_ps(f, row3);
    GUARD(acc, row3);
    GUARD(acc, p.c);
    *lo = acc;
    return p;
}

/* The radii of a placed pair, in every lane of each half (s0, s1: the two local spheres again, for their rho:
   read again here, it need not be kept from the step that placed the pair). */
AI __m256 pair_radii(Placed p, const uint8_t *s0, const uint8_t *s1, __m256i *lo, __m256i neg2)
{
    __m256 r = _mm256_mul_ps(_mm256_permute_ps(two_rows(s0, s1), 0xff), _mm256_sqrt_ps(p.nmax));
    GUARD(*lo, r);
    return r;
}

AI const uint8_t *matrix_of(const uint8_t *palp, const uint8_t *ip, uint32_t i)
{
    return palp + 64u * (uint64_t)rd16(ip + 2u * (uint64_t)i);
}

typedef struct {
    __m256 Cy, Ry;          /* the record, in both halves; the radius in every lane */
    __m256i lo, fin;        /* guards of the pair steps */
    Fold f;
} State;

/* A placed pair against the record. Both spheres are tested against the same record at once; the second half
   stands only if the first leaves the record alone. */
AI void fold_pair(State *st, __m256 c, __m256 r, __m128i neg2x)
{
    const __m256 eps = _mm256_castsi256_ps(_mm256_set1_epi32((int)EPS_BITS));
    __m256 delta = _mm256_sub_ps(c, st->Cy);
    __m256 gap = _mm256_sub_ps(r, st->Ry);
    __m256 sq = _mm256_mul_ps(delta, delta);
    __m256 gap2 = _mm256_mul_ps(gap, gap);
    __m256 sides = _mm256_add_ps(sq, _mm256_permute_ps(sq, 0x4e));
    __m256 dist2 = _mm256_add_ps(sides, _mm256_permute_ps(sides, 0xb1));
    __m256 limit = _mm256_max_ps(eps, gap2);
    __m256 inside = _mm256_cmp_ps(dist2, limit, _CMP_LT_OQ);
    __m256 kept = _mm256_and_ps(inside, _mm256_cmp_ps(r, st->Ry, _CMP_LT_OQ));
    unsigned mask = (unsigned)_mm256_movemask_ps(kept);
    st->fin = _mm256_max_epu32(st->fin, _mm256_castps_si256(gap2));
    if (mask != 0xff) {
        /* The merge of each half with the record is worked out before it is known which half changes the
           record (and whether it merges): the long chain of the merge then never waits for those branches. */
        const __m256 half = _mm256_set1_ps(0.5f);
        __m256 d = _mm256_sqrt_ps(dist2);
        __m256 inv = _mm256_div_ps(_mm256_set1_ps(1.0f), d);
        __m256 dd = _mm256_mul_ps(dist2, inv);
        __m256 S = _mm256_add_ps(r, st->Ry);
        __m256 R2 = _mm256_add_ps(st->Ry, st->Ry);
        __m256 Dh = _mm256_mul_ps(delta, half);
        __m256 U = _mm256_add_ps(dd, S);
        __m256 Rn = _mm256_mul_ps(U, half);
        __m256 q = _mm256_div_ps(_mm256_sub_ps(U, R2), dd);
        __m256 N = _mm256_add_ps(st->Cy, _mm256_mul_ps(Dh, q));
        __m128 cb = _mm256_extractf128_ps(c, 1), rb = _mm256_extractf128_ps(r, 1);
        __m128 C = _mm256_castps256_ps128(st->Cy);
        __m128 R = _mm256_castps256_ps128(st->Ry);
        unsigned in = (unsigned)_mm256_movemask_ps(inside);
        if (!(mask & 1)) {
            if (in & 1) {      /* inside, and not smaller: the sphere replaces the record */
                C = _mm256_castps256_ps128(c); R = _mm256_castps256_ps128(r); st->f.replaced++;
            } else {
                C = _mm256_castps256_ps128(N); R = _mm256_castps256_ps128(Rn);
                st->f.t = _mm_max_epu32(st->f.t, _mm_mullo_epi32(_mm_castps_si128(_mm256_castps256_ps128(q)), neg2x));
                st->f.lo = _mm_max_epu32(st->f.lo, _mm_mullo_epi32(_mm_castps_si128(C), neg2x));
                st->f.merged++;
            }
            fold_one(&st->f, &C, &R, cb, rb, neg2x);
        } else if (in & 0x10) {
            C = cb; R = rb; st->f.replaced++;
        } else {
            C = _mm256_extractf128_ps(N, 1); R = _mm256_extractf128_ps(Rn, 1);
            st->f.t = _mm_max_epu32(st->f.t, _mm_mullo_epi32(_mm_castps_si128(_mm256_extractf128_ps(q, 1)), neg2x));
            st->f.lo = _mm_max_epu32(st->f.lo, _mm_mullo_epi32(_mm_castps_si128(C), neg2x));
            st->f.merged++;
        }
        st->Cy = _mm256_insertf128_ps(_mm256_castps128_ps256(C), C, 1);
        st->Ry = _mm256_insertf128_ps(_mm256_castps128_ps256(R), R, 1);
    }
}

#define PLACE(i_) place_pair(sph + 16u * (uint64_t)(i_), sph + 16u * (uint64_t)(i_) + 16, matrix_of(palp, ip, (i_)), matrix_of(palp, ip, (i_) + 1), &st.lo, neg2)
#define RADII(p_, i_) pair_radii(p_, sph + 16u * (uint64_t)(i_), sph + 16u * (uint64_t)(i_) + 16, &st.lo, neg2)

AI int fast(const uint8_t *mem, uint64_t sp, uint64_t pal, const uint8_t *ip, uint32_t n, Out *o)
{
    const uint8_t *sph = mem + sp;
    const uint8_t *palp = mem + pal;
    __m256i neg2 = _mm256_set1_epi32(-2);
    __m128i neg2x;
    __m128 C, R, lastc, lastr;
    State st;
    Placed p;
    __m256 radii;
    uint32_t i;

    /* keep the multiplication a multiplication (one operation, where a shift and a negation would be two) */
    __asm__("" : "+x"(neg2));
    neg2x = _mm256_castsi256_si128(neg2);
    st.lo = _mm256_setzero_si256(); st.fin = st.lo;
    st.f.lo = _mm_setzero_si128(); st.f.t = st.f.lo; st.f.fin = st.f.lo;
    st.f.merged = 0; st.f.replaced = 0;
    /* Sphere 0 sets the record. An odd count places it alone (twice over), so that every later step is a pair. */
    if (n & 1) {
        p = place_pair(sph, sph, matrix_of(palp, ip, 0), matrix_of(palp, ip, 0), &st.lo, neg2);
        radii = pair_radii(p, sph, sph, &st.lo, neg2);
        i = 1;
    } else {
        p = PLACE(0);
        radii = RADII(p, 0);
        i = 2;
    }
    C = _mm256_castps256_ps128(p.c);
    R = _mm256_castps256_ps128(radii);
    if (!(n & 1)) fold_one(&st.f, &C, &R, _mm256_extractf128_ps(p.c, 1), _mm256_extractf128_ps(radii, 1), neg2x);
    lastc = _mm256_extractf128_ps(p.c, 1);
    lastr = _mm256_extractf128_ps(radii, 1);
    if (i < n) {
        /* Three steps a pair, each one iteration behind the last: the pair is placed, then its radii are made
           (the square root), then it is folded. The loads and products of one pair, the square root of the one
           before and the fold of the one before that overlap, and a fold that goes the unexpected way throws
           away little work. */
        __m256 c0, r0;
        Placed p1;
        st.Cy = _mm256_insertf128_ps(_mm256_castps128_ps256(C), C, 1);
        st.Ry = _mm256_insertf128_ps(_mm256_castps128_ps256(R), R, 1);
        p1 = PLACE(i);
        i += 2;
        if (i < n) {
            Placed p2 = PLACE(i);
            r0 = RADII(p1, i - 2);
            c0 = p1.c;
            p1 = p2;
            i += 2;
            while (i < n) {
                __m256 r1;
                p2 = PLACE(i);
                r1 = RADII(p1, i - 2);
                fold_pair(&st, c0, r0, neg2x);
                c0 = p1.c; r0 = r1; p1 = p2;
                i += 2;
            }
            radii = RADII(p1, i - 2);
            fold_pair(&st, c0, r0, neg2x);
            c0 = p1.c; r0 = radii;
        } else {
            r0 = RADII(p1, i - 2);
            c0 = p1.c;
        }
        fold_pair(&st, c0, r0, neg2x);
        C = _mm256_castps256_ps128(st.Cy);
        R = _mm256_castps256_ps128(st.Ry);
        lastc = _mm256_extractf128_ps(c0, 1);
        lastr = _mm256_extractf128_ps(r0, 1);
    }
    {
        const __m128i absm = _mm_set1_epi32(0x7fffffff);
        __m128i l = _mm_max_epu32(_mm_max_epu32(_mm256_castsi256_si128(st.lo), _mm256_extracti128_si256(st.lo, 1)), st.f.lo);
        __m128i fi = _mm_max_epu32(_mm_max_epu32(_mm256_castsi256_si128(st.fin), _mm256_extracti128_si256(st.fin, 1)), st.f.fin);
        __m128i bl = _mm_set1_epi32((int)LO_BOUND), bt = _mm_set1_epi32((int)T_BOUND), bf_ = _mm_set1_epi32((int)FIN_BOUND);
        __m128i ok;
        fi = _mm_max_epu32(fi, _mm_and_si128(_mm_castps_si128(C), absm));
        fi = _mm_max_epu32(fi, _mm_and_si128(_mm_castps_si128(R), absm));
        ok = _mm_and_si128(_mm_cmpeq_epi32(_mm_max_epu32(l, bl), bl), _mm_cmpeq_epi32(_mm_max_epu32(st.f.t, bt), bt));
        ok = _mm_and_si128(ok, _mm_cmpeq_epi32(_mm_max_epu32(fi, bf_), bf_));
        if (_mm_movemask_epi8(ok) != 0xffff) return 0;
    }
    _mm_storeu_si128((__m128i *)(void *)o->C, _mm_castps_si128(C));
    o->R = (uint32_t)_mm_cvtsi128_si32(_mm_castps_si128(R));
    _mm_storeu_si128((__m128i *)(void *)o->last, _mm_castps_si128(lastc));
    o->last[4] = (uint32_t)_mm_cvtsi128_si32(_mm_castps_si128(lastr));
    o->merged = st.f.merged; o->replaced = st.f.replaced;
    return 1;
}
#undef PLACE
#undef RADII
#undef GUARD
#undef AI
#endif

/* ------------------------------------------------------------------ the entry: ranges, overlaps, the store */

int bounds_bsphere_800a8400(BoundsBsphere *s)
{
    const uint64_t W = BSPHERE_WINDOW;
    uint8_t *mem = s->mem;
    uint64_t bounds = s->bounds, owner = s->owner, stack = s->stack;
    uint64_t rec, desc, sp, pal, idx = 0, wlo;
    uint32_t n, maxp, i;
    uint16_t single;
    const uint8_t *ip;
    int several;
    Out o;

    if (bounds > W - 64) { s->why = BSPHERE_RANGE; return 0; }
    rec = rd64(mem + bounds + 56);
    if (rec == 0) {
        s->why = BSPHERE_OK; s->spheres = 0; s->merged = 0; s->replaced = 0; s->left = 0;
        return 1;
    }
    if (owner > W - 40 || rec > W - 32 || stack - 144 > W - 144) { s->why = BSPHERE_RANGE; return 0; }
    desc = rd64(mem + bounds);
    if (desc > W - 91) { s->why = BSPHERE_RANGE; return 0; }
    several = mem[desc + 90] != 0;
    sp = rd64(mem + desc + 64);
    pal = rd64(mem + owner + 32);
    if (several) {
        uint32_t cnt = rd16(mem + desc + 88);
        n = cnt >= 2 ? cnt : 1;
        idx = rd64(mem + desc + 32);
        if (idx > W - 2u * (uint64_t)n) { s->why = BSPHERE_RANGE; return 0; }
        ip = mem + idx;
        if (sp > W - 16u * (uint64_t)n) { s->why = BSPHERE_RANGE; return 0; }
#ifdef HAVE_FAST
        {
            /* The largest index, without a branch on the count up to 16 spheres: a masked load takes the first
               16 indices (whole pairs of them: an element that is masked out is not read), the last index is
               read on its own, and longer arrays go on in blocks of 16 (the last one overlapping). */
            const __m256i iota = _mm256_setr_epi32(0, 1, 2, 3, 4, 5, 6, 7);
            uint32_t pairs = n < 16 ? n >> 1 : 8;
            __m256i msk = _mm256_cmpgt_epi32(_mm256_set1_epi32((int)pairs), iota);
            __m256i high = _mm256_maskload_epi32((const int *)(const void *)ip, msk);
            __m128i max16;
            high = _mm256_max_epu16(high, _mm256_castsi128_si256(_mm_cvtsi32_si128((int)rd16(ip + 2u * (uint64_t)(n - 1)))));
            if (n > 16) {
                uint32_t last_block = n - 16;
                high = _mm256_max_epu16(high, _mm256_loadu_si256((const __m256i *)(const void *)(ip + 2u * last_block)));
                for (i = 16; i < last_block; i += 16)
                    high = _mm256_max_epu16(high, _mm256_loadu_si256((const __m256i *)(const void *)(ip + 2u * i)));
            }
            max16 = _mm_max_epu16(_mm256_castsi256_si128(high), _mm256_extracti128_si256(high, 1));
            maxp = UINT16_MAX - (uint32_t)_mm_extract_epi16(_mm_minpos_epu16(_mm_xor_si128(max16, _mm_set1_epi16(-1))), 0);
        }
#else
        maxp = rd16(ip);
        for (i = 1; i < n; i++) {
            uint32_t p = rd16(ip + 2u * (uint64_t)i);
            if (p > maxp) maxp = p;
        }
#endif
    } else {
        n = 1;
        single = (uint16_t)rd16(mem + desc + 84);
        ip = (const uint8_t *)&single;
        if (sp > W - 16) { s->why = BSPHERE_RANGE; return 0; }
        maxp = single;
    }
    if (pal > W || pal + 64u * (uint64_t)maxp + 64 > W) { s->why = BSPHERE_RANGE; return 0; }

    wlo = stack - 144;
    /* Measure from each writable span to the last byte of this input.
       A distance wraps when the input ends before the writable span.
       The length sum minus one excludes inputs starting just after it. */
#define HIT(a, len) (((a) + (len) - 1 - rec < (len) + 31) || \
                     ((a) + (len) - 1 - wlo < (len) + 143))
    if (rec + 31 - wlo < 175) goto alias;
    if (HIT(bounds, 64)) {
        if (HIT(bounds + 56, 8) || HIT(bounds, 8)) goto alias;
    }
    if (HIT(owner + 32, 8)) goto alias;
    if (HIT(desc + 32, 59)) {
        if (HIT(desc + 64, 8) || HIT(desc + 90, 1)) goto alias;
        if (several) { if (HIT(desc + 32, 8) || HIT(desc + 88, 2)) goto alias; }
        else if (HIT(desc + 84, 2)) goto alias;
    }
    if (several && HIT(idx, 2u * (uint64_t)n)) goto alias;
    if (HIT(sp, 16u * (uint64_t)n)) goto alias;
    {
        /* With several indices, test the palette prefix through the highest
           selected matrix, then check individual matrices on a hit. */
        uint64_t plo = n == 1 ? pal + 64u * (uint64_t)maxp : pal;
        uint64_t plen = pal + 64u * (uint64_t)(maxp + 1) - plo;
        if (HIT(plo, plen)) {
            if (n == 1) goto alias;
            for (i = 0; i < n; i++) {
                uint64_t a = pal + 64u * (uint64_t)rd16(ip + 2u * (uint64_t)i);
                if (HIT(a, 64)) goto alias;
            }
        }
    }
#undef HIT

#ifdef HAVE_FAST
    if (!fast(mem, sp, pal, ip, n, &o))
#endif
    {
        if (!careful(mem, sp, pal, ip, n, s->fz, &o)) { s->why = BSPHERE_CLASS; return 0; }
    }

    {
        uint8_t *rp = mem + rec;
        if (o.replaced) {
            uint8_t left[12];
            memcpy(left, mem + stack - 28, 12);
            memcpy(rp + 20, left, 12);
        }
        memcpy(rp, o.C, 16);
        memcpy(rp + 16, &o.R, 4);
    }
    s->why = BSPHERE_OK;
    s->spheres = (int)n;
    s->merged = o.merged;
    s->replaced = o.replaced;
    s->left = BSPHERE_LEFT_SAVED | (n >= 2 ? BSPHERE_LEFT_LAST : 0);
    memcpy(s->last, o.last, 20);
    return 1;
alias:
    s->why = BSPHERE_ALIAS;
    return 0;
}
