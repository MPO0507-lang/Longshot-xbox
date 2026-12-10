/* Neighbour collision scoring. Rows carry the guest's four lanes; batches
   cover eight candidates on AVX2 and four on SSE2. The caller owns MXCSR. */
#include "crowd_kernels.h"
#include <immintrin.h>
#include <string.h>

typedef __m128 Row;
typedef unsigned char Byte;
#define INLINE static inline __attribute__((always_inline))
/* Internal calls pass vector arguments in registers. The public entry point
   and the guest resolvers retain the ABI declared in crowd_kernels.h. */
#define COLD static __attribute__((sysv_abi, noinline, cold))
#define LOCAL static __attribute__((sysv_abi, noinline))

INLINE Row read_row(const void *p) { return _mm_loadu_ps((const float *)p); }
INLINE Row read_pair(const void *p)
{
    __m128i xy = _mm_loadl_epi64((const __m128i *)p);
    return _mm_castsi128_ps(_mm_unpacklo_epi64(xy, xy));
}
INLINE uint64_t address(const void *p)
{
    uint64_t value;
    memcpy(&value, p, sizeof value);
    return value;
}
INLINE int32_t integer(const void *p)
{
    int32_t value;
    memcpy(&value, p, sizeof value);
    return value;
}
INLINE Row scalar(const void *p)
{
    float value;
    memcpy(&value, p, sizeof value);
    return _mm_set1_ps(value);
}

#define LANE(v, i) _mm_shuffle_ps((v), (v), _MM_SHUFFLE(i, i, i, i))
// FTZ differs only for a result at the smallest normal magnitude. The rare
// path resolves that tie region in binary64, where both tests are exact.
COLD Row fix_boundary(Row a, Row b, Row r, int quotient)
{
    uint32_t lane[4];
    memcpy(lane, &r, sizeof lane);
    for (int i = 0; i < 4; ++i) {
        uint32_t bits = lane[i];
        if ((bits & 0x7fffffff) != 0x00800000) continue;
        double x = __builtin_fabs((double)a[i]);
        double y = __builtin_fabs((double)b[i]);
        if (quotient ? x < 0x1p-126*y : x*y < 0x1p-126) {
            bits &= 0x80000000u;
            lane[i] = bits;
        }
    }
    memcpy(&r, lane, sizeof lane);
    return r;
}
INLINE Row boundary_row(Row a, Row b, Row r, int quotient)
{
    Row magnitude = _mm_andnot_ps(_mm_set1_ps(-0.0f), r);
    if (__builtin_expect(_mm_movemask_ps(_mm_cmpeq_ps(magnitude, _mm_set1_ps(0x1p-126f))) != 0, 0))
        return fix_boundary(a, b, r, quotient);
    return r;
}
INLINE Row product(Row a, Row b, int guarded)
{
    Row r = a*b;
    return guarded ? boundary_row(a, b, r, 0) : r;
}
INLINE Row quotient(Row a, Row b, int guarded)
{
    Row r = a/b;
    return guarded ? boundary_row(a, b, r, 1) : r;
}
#define MUL(a, b) product((a), (b), guarded)
#define DIV(a, b) quotient((a), (b), guarded)
INLINE Row dot(Row a, Row b, int guarded)
{
    Row p = MUL(a, b);
    return (LANE(p, 0) + LANE(p, 1)) + LANE(p, 2);
}
// The low lanes sum two independent three-component dot products.
INLINE Row dot_pair(Row p, Row q)
{
    Row xy = _mm_unpacklo_ps(p, q);
    return (xy + _mm_movehl_ps(xy, xy)) + _mm_unpackhi_ps(p, q);
}

INLINE Row plane(Row a, Row n, int guarded) { return a - MUL(n, dot(n, a, guarded)); }
INLINE Row rotate(Row a) { return _mm_shuffle_ps(a, a, _MM_SHUFFLE(1, 0, 2, 1)); }
INLINE Row cross(Row a, Row b, int guarded)
{
    Row c = MUL(a, rotate(b)) - MUL(rotate(a), b);
    c = rotate(c);
    return _mm_and_ps(c, _mm_castsi128_ps(_mm_set_epi32(0, -1, -1, -1)));
}
INLINE Row select_row(Row mask, Row a, Row b)
{
#ifdef __SSE4_1__
    return _mm_blendv_ps(b, a, mask);
#else
    return _mm_or_ps(_mm_and_ps(mask, a), _mm_andnot_ps(mask, b));
#endif
}
INLINE int exp_zero(Row x)
{
    return (_mm_cvtsi128_si32(_mm_castps_si128(x)) & 0x7f800000) == 0;
}
INLINE Row abs_row(Row x) { return _mm_andnot_ps(_mm_set1_ps(-0.0f), x); }
INLINE Row neg_row(Row x) { return _mm_xor_ps(_mm_set1_ps(-0.0f), x); }
// Folding the signless exponent/mantissa bits around 2.0 gives a larger
// integer for magnitudes nearer unity. Subtracting one maps both zeros to
// UINT_MAX. A minimum across all lanes then certifies the whole phase.
#ifdef __AVX2__
typedef __m256i Domain;
INLINE Domain magnitude_pair(Row a, Row b)
{
    __m256i v = _mm256_castps_si256(_mm256_insertf128_ps(_mm256_castps128_ps256(a), b, 1));
    return _mm256_sub_epi32(_mm256_abs_epi32(_mm256_add_epi32(v, v)), _mm256_set1_epi32(1));
}
#define minimum_code _mm256_min_epu32
INLINE int outside_band(Domain d, int e)
{
    __m256i limit = _mm256_set1_epi32((int)(((uint32_t)(129 - e) << 24) - 1u));
    __m256i sign = _mm256_set1_epi32((int)0x80000000u);
    return _mm256_movemask_ps(_mm256_castsi256_ps(_mm256_cmpgt_epi32(
        _mm256_xor_si256(limit, sign), _mm256_xor_si256(d, sign))));
}
#else
typedef __m128i Domain;
INLINE Domain minimum_code(Domain a, Domain b)
{
    __m128i sign = _mm_set1_epi32((int)0x80000000u);
    __m128i take_b = _mm_cmpgt_epi32(_mm_xor_si128(a, sign), _mm_xor_si128(b, sign));
    return _mm_or_si128(_mm_andnot_si128(take_b, a), _mm_and_si128(take_b, b));
}
INLINE Domain magnitude_row(Row v)
{
    __m128i raw = _mm_castps_si128(v);
    __m128i twice = _mm_add_epi32(raw, raw);
    __m128i sign = _mm_srai_epi32(twice, 31);
    return _mm_sub_epi32(_mm_sub_epi32(_mm_xor_si128(twice, sign), sign), _mm_set1_epi32(1));
}
INLINE Domain magnitude_pair(Row a, Row b) { return minimum_code(magnitude_row(a), magnitude_row(b)); }
INLINE int outside_band(Domain d, int e)
{
    __m128i limit = _mm_set1_epi32((int)(((uint32_t)(129 - e) << 24) - 1u));
    __m128i sign = _mm_set1_epi32((int)0x80000000u);
    return _mm_movemask_ps(_mm_castsi128_ps(_mm_cmpgt_epi32(_mm_xor_si128(limit, sign), _mm_xor_si128(d, sign))));
}
#endif
#define DOMAIN4(a, b, c, d) minimum_code(magnitude_pair((a), (b)), magnitude_pair((c), (d)))
INLINE int overlaps(uint64_t a, unsigned n, uint64_t b, unsigned m)
{
    return a - b + (n - 1) < (uint64_t)m + n - 1;
}

#ifdef __AVX2__
typedef __m256 Batch;
#define BATCH_LANES 8
INLINE Batch repeat(Row x) { return _mm256_insertf128_ps(_mm256_castps128_ps256(x), x, 1); }
INLINE Batch load_batch(const void *p) { return _mm256_loadu_ps((const float *)p); }
INLINE void save_batch(void *p, Batch x) { _mm256_storeu_ps((float *)p, x); }
INLINE Batch choose(Batch m, Batch a, Batch b) { return _mm256_blendv_ps(b, a, m); }
INLINE Batch inverse_factor(Batch a, Batch divided, Batch never)
{
    // Squared speed is nonnegative. Subtracting the smallest normal encoding
    // puts exp0 in the blend sign bit. For unordered a, real is false.
    __m256i tag = _mm256_sub_epi32(_mm256_castps_si256(a), _mm256_set1_epi32(0x00800000));
    return _mm256_blendv_ps(divided, never, _mm256_castsi256_ps(tag));
}
INLINE Batch minus(Batch x) { return _mm256_xor_ps(x, _mm256_set1_ps(-0.0f)); }
INLINE Batch square_root(Batch x) { return _mm256_sqrt_ps(x); }
INLINE int mask_bits(Batch x) { return _mm256_movemask_ps(x); }
INLINE Batch unordered_pair(Batch x, Batch y) { return _mm256_cmp_ps(x, y, _CMP_UNORD_Q); }
INLINE Batch unordered(Batch x) { return _mm256_cmp_ps(x, x, _CMP_UNORD_Q); }
INLINE Batch mask_or(Batch a, Batch b) { return _mm256_or_ps(a, b); }
INLINE Batch mask_and(Batch a, Batch b) { return _mm256_and_ps(a, b); }
INLINE Batch boundary_batch(Batch a, Batch b, Batch r, int division)
{
    Batch ax = _mm256_andnot_ps(_mm256_set1_ps(-0.0f), r);
    if (__builtin_expect(mask_bits(_mm256_cmp_ps(ax, _mm256_set1_ps(0x1p-126f), _CMP_EQ_OQ)) != 0, 0)) {
        Row lo = fix_boundary(_mm256_castps256_ps128(a), _mm256_castps256_ps128(b),
                              _mm256_castps256_ps128(r), division);
        Row hi = fix_boundary(_mm256_extractf128_ps(a, 1), _mm256_extractf128_ps(b, 1),
                              _mm256_extractf128_ps(r, 1), division);
        return _mm256_insertf128_ps(_mm256_castps128_ps256(lo), hi, 1);
    }
    return r;
}
INLINE __m128i unpack_axis(__m128i v)
{
    return _mm_shuffle_epi8(v, _mm_setr_epi8(0, 1, 2, 3, 8, 9, 10, 11, 4, 5, 6, 7, 12, 13, 14, 15));
}
INLINE void candidates(const Byte *bytes, int lane, const Byte *block, Batch step, Batch offset, Batch *u, Batch *w)
{
    if (lane == 0) {
        __m128i v = _mm_loadl_epi64((const __m128i *)bytes);
        Row s = _mm256_castps256_ps128(step), o = _mm256_castps256_ps128(offset);
        Row next_u = o + s * _mm_cvtepi32_ps(_mm_cvtepu8_epi32(v));
        Row next_w = o + s * _mm_cvtepi32_ps(_mm_cvtepu8_epi32(_mm_srli_si128(v, 4)));
        *u = _mm256_insertf128_ps(_mm256_castps128_ps256(read_row(block + 0x30)), next_u, 1);
        *w = _mm256_insertf128_ps(_mm256_castps128_ps256(read_row(block + 0x40)), next_w, 1);
    } else {
        __m128i v = unpack_axis(_mm_loadu_si128((const __m128i *)(bytes+2*lane-8)));
        *u = offset + step * _mm256_cvtepi32_ps(_mm256_cvtepu8_epi32(v));
        *w = offset + step * _mm256_cvtepi32_ps(_mm256_cvtepu8_epi32(_mm_srli_si128(v, 8)));
    }
}
#else
typedef Row Batch;
#define BATCH_LANES 4
#define repeat(x) (x)
#define boundary_batch boundary_row
#define load_batch read_row
#define save_batch(p, x) _mm_storeu_ps((float *)(p), (x))
#define choose select_row
#define minus neg_row
#define square_root _mm_sqrt_ps
#define mask_bits _mm_movemask_ps
#define unordered_pair(x, y) _mm_cmpunord_ps((x), (y))
#define unordered(x) _mm_cmpunord_ps((x), (x))
#define mask_or _mm_or_ps
#define mask_and _mm_and_ps
INLINE Batch nonzero_exponent(Batch x)
{
    __m128i bits = _mm_and_si128(_mm_castps_si128(x), _mm_set1_epi32(0x7f800000));
    return _mm_castsi128_ps(_mm_cmpgt_epi32(bits, _mm_setzero_si128()));
}
#define inverse_factor(a, divided, never) choose(nonzero_exponent(a), (divided), (never))
INLINE Row bytes_to_row(__m128i bytes)
{
    __m128i words = _mm_unpacklo_epi8(bytes, _mm_setzero_si128());
    return _mm_cvtepi32_ps(_mm_unpacklo_epi16(words, _mm_setzero_si128()));
}
INLINE void candidates(const Byte *bytes, int lane, const Byte *block, Batch step, Batch offset, Batch *u, Batch *w)
{
    if (lane == 0) {
        *u = read_row(block + 0x30); *w = read_row(block + 0x40);
    } else {
        __m128i v = _mm_loadl_epi64((const __m128i *)(bytes+2*lane-8));
        *u = offset + step * bytes_to_row(v);
        *w = offset + step * bytes_to_row(_mm_srli_si128(v, 4));
    }
}
#endif

// Ordered signalling predicates, including for the baseline SSE2 build.
#ifdef __AVX2__
#define ORDERED_COMPARE(type, name, predicate) \
    INLINE type name(type a, type b) { \
        type mask; \
        __asm__("vcmpps $" #predicate ", %2, %1, %0" : "=x"(mask) : "x"(a),"x"(b)); \
        return mask; \
    }
#else
#define ORDERED_COMPARE(type, name, predicate) \
    INLINE type name(type a, type b) { \
        __asm__("cmpps $" #predicate ", %1, %0" : "+x"(a) : "x"(b)); \
        return a; \
    }
#endif
ORDERED_COMPARE(Row, row_lt, 1)
ORDERED_COMPARE(Row, row_le, 2)
ORDERED_COMPARE(Batch, batch_lt, 1)
ORDERED_COMPARE(Batch, batch_le, 2)
#undef ORDERED_COMPARE

// The final decoded row has no output lane. Consume it inside the already
// resolved byte range, just as the final iteration does.
INLINE void finish_decode(const Byte *bytes, Row step, Row offset)
{
    __m128i q = _mm_loadl_epi64((const __m128i *)(bytes+248));
#ifdef __AVX2__
    Batch last = repeat(offset) + repeat(step) * _mm256_cvtepi32_ps(_mm256_cvtepu8_epi32(q));
    __asm__ volatile ("" : : "x"(last));
#else
    Row u = offset + step*bytes_to_row(q);
    Row w = offset + step*bytes_to_row(_mm_srli_si128(q, 4));
    __asm__ volatile ("" : : "x"(u),"x"(w));
#endif
}

INLINE Batch batch_product(Batch a, Batch b, int guarded)
{
    Batch r = a*b;
    return guarded ? boundary_batch(a, b, r, 0) : r;
}
INLINE Batch batch_quotient(Batch a, Batch b, int guarded)
{
    Batch r = a/b;
    return guarded ? boundary_batch(a, b, r, 1) : r;
}
#define BMUL(a, b) batch_product((a), (b), guarded)
#define BDIV(a, b) batch_quotient((a), (b), guarded)

typedef struct {
    Row bu, bw, su, sw, reach2, lu, lw, gap, limit, pv, ones, never;
} Separated;

INLINE int score_rows(const Separated *s, const Byte *block, const Byte *bytes,
                      Row step, Row offset, const Byte *table, const Byte *pen, CrowdOut *restrict out,
                      CrowdRange store, uint64_t pen_at, uint64_t table_at, int guarded)
{
    Batch qu[128/BATCH_LANES], qw[128/BATCH_LANES], penalties[128/BATCH_LANES];
    Batch nan = repeat(_mm_setzero_ps());
    const Batch zero = nan;
    for (int i = 0; i < 128; i += BATCH_LANES) {
        Batch u, w;
        candidates(bytes, i, block, repeat(step), repeat(offset), &u, &w);
        qu[i/BATCH_LANES] = repeat(s->bu) + u;
        qw[i/BATCH_LANES] = repeat(s->bw) + w;
        Batch side = BMUL(repeat(s->su), u) + BMUL(repeat(s->sw), w);
        Batch penalty = choose(batch_lt(side, repeat(s->limit)), repeat(s->pv), repeat(_mm_set1_ps(-0.0f)))
                        + load_batch(pen + 4*i);
        penalties[i/BATCH_LANES] = penalty;
        nan = mask_or(nan, unordered_pair(penalty, load_batch(table + 4*i)));
    }
    // An unordered old score survives every comparison. A new time can
    // only be stored after an ordered comparison, so no later decline on
    // output values is possible once penalty and old score pass together.
    if (mask_bits(nan)) return CROWD_OUT;
    if (!store(pen_at, 512) || !store(table_at, 512)) return CROWD_STORE;
    for (int i = 0; i < 128; i += BATCH_LANES) {
        Batch u = qu[i/BATCH_LANES], w = qw[i/BATCH_LANES];
        Batch a = BMUL(repeat(s->reach2), BMUL(u, u)+BMUL(w, w));
        Batch b = BMUL(repeat(s->lu), u)+BMUL(repeat(s->lw), w);
        Batch disc = BMUL(b, b) - BMUL(repeat(s->gap), a);
        Batch real = batch_le(zero, disc);
        Batch root = minus(b) - square_root(mask_and(real, disc));
        Batch time = BMUL(root, inverse_factor(a, BDIV(repeat(s->ones), a), repeat(s->never)));
        Batch old = load_batch(table + 4*i);
        Batch sooner = mask_and(real, mask_and(batch_lt(zero, root), batch_lt(time, old)));
        Batch score = choose(sooner, time, old);
        save_batch(out->pen + 4*i, penalties[i/BATCH_LANES]);
        save_batch(out->table + 4*i, score);
    }
    return CROWD_DONE;
}

typedef struct { Row time, share, u, w, avoid, away; } Contact;
enum { FULL_AXES, FLAT_AXES, UNIT_XZ };

INLINE int contact_rows(const Contact *c, const Byte *block, const Byte *bytes, Row step,
                        Row offset, const Byte *table, CrowdOut *restrict out,
                        int guarded, int axes, int check_nan)
{
    Batch nan = repeat(_mm_setzero_ps());
    const Batch zero = nan;
    Batch us[128/BATCH_LANES], ws[128/BATCH_LANES];
    if (axes != UNIT_XZ) {
        for (int i = 0; i < 128; i += BATCH_LANES) {
            Batch u, w;
            candidates(bytes, i, block, repeat(step), repeat(offset), &u, &w);
            us[i/BATCH_LANES] = BMUL(u, repeat(c->time));
            ws[i/BATCH_LANES] = BMUL(w, repeat(c->time));
        }
    }
    for (int i = 0; i < 128; i += BATCH_LANES) {
        Batch tu, tw;
        if (axes == UNIT_XZ) {
            Batch u, w;
            candidates(bytes, i, block, repeat(step), repeat(offset), &u, &w);
            tu = BMUL(u, repeat(c->time));
            tw = BMUL(w, repeat(c->time));
        } else {
            tu = us[i/BATCH_LANES];
            tw = ws[i/BATCH_LANES];
        }
        #define WORLD(i) (BMUL(tu, repeat(LANE(c->u, i))) + BMUL(tw, repeat(LANE(c->w, i))))
        #define TERM(i, v) BMUL(repeat(LANE(c->avoid, i)) + BMUL(repeat(c->share), (v)), repeat(LANE(c->away, i)))
        Batch al = TERM(0, axes == UNIT_XZ ? tu : WORLD(0));
        if (axes == FULL_AXES) al += TERM(1, WORLD(1));
        al += TERM(2, axes == UNIT_XZ ? tw : WORLD(2));
        #undef TERM
        #undef WORLD
        Batch score = choose(batch_le(al, zero), repeat(step), load_batch(table + 4*i));
        save_batch(out->table + 4*i, score);
        if (check_nan) nan = mask_or(nan, unordered(score));
    }
    return mask_bits(nan);
}

// Each phase has a branch-free arithmetic version for its certified domain.
// Dispatch with a literal so the common version contains no operation guards.
#define EVALUATE(risk, fn,...) ((risk) ? fn##_rare(__VA_ARGS__) : fn(__VA_ARGS__, 0))

typedef struct { Row va, vb, off; } Motion;
INLINE Motion project(Row n, Row a, Row b, Row d, int guarded)
{
    Row dots = dot_pair(MUL(a, n), MUL(b, n));
    Motion m = {a-MUL(n, LANE(dots, 0)), b-MUL(n, LANE(dots, 1)), plane(d, n, guarded)};
    return m;
}
typedef struct { Row initial, other_speed; } Speeds;
INLINE Speeds weigh(Row va, Row vb, Row weight, int guarded)
{
    Row squared = dot_pair(MUL(va, va), MUL(vb, vb));
    int faster = _mm_movemask_ps(row_lt(LANE(squared, 1), squared)) & 1;
    Row magnitudes = faster ? _mm_sqrt_ps(squared) : _mm_set1_ps(1.0f);
    Speeds speeds = {MUL(LANE(magnitudes, 0), weight), LANE(magnitudes, 1)};
    return speeds;
}
typedef struct { Row share, inverse; } Shares;
INLINE Shares divide_share(Row ones, Row weight, Speeds s, int guarded)
{
    Row other = MUL(ones-weight, s.other_speed);
    Shares result;
    result.share = DIV(other+s.initial, s.initial);
    result.inverse = DIV(ones, result.share);
    return result;
}
typedef struct { Row dist2, rs2, odr, gap, avoid; } Relative;
INLINE Relative distances(Motion m, Row rv, Row radius, Row share, int guarded)
{
    Relative r;
    Row squared = dot_pair(MUL(m.off, m.off), MUL(rv, rv));
    r.dist2 = LANE(squared, 0);
    r.rs2 = LANE(squared, 1);
    r.odr = dot(m.off, rv, guarded);
    r.gap = r.dist2 - MUL(radius, radius);
    r.avoid = (m.va - MUL(m.va, share)) - m.vb;
    return r;
}
typedef struct { Row n, off, rv, radius, time, u, w, ones, g; } Basis;
INLINE int separated_setup(Separated *s, const Basis *p, Relative r, Shares sh,
                           Row threshold, int guarded)
{
    Row zero = _mm_setzero_ps();
    Row closing = exp_zero(r.odr) ? zero : DIV(MUL(r.rs2, p->g), r.odr);
    Row it = exp_zero(p->time) ? zero : DIV(_mm_movelh_ps(p->ones, p->ones), p->time);
    Row k = MUL(sh.inverse, it), reach = MUL(sh.share, p->time);
    Row rdir = exp_zero(r.rs2) ? p->rv*zero : DIV(p->rv, _mm_sqrt_ps(r.rs2));
    Row extent = abs_row(dot(p->off, cross(p->n, rdir, guarded), guarded));
    if (_mm_movemask_ps(_mm_cmpunord_ss(extent, p->radius)) & 1) return 0;
    // The magnitude has a clear sign bit, so a zero tie takes its +0.
    Row pv = MUL(DIV(closing, _mm_max_ps(p->radius, extent)), p->radius);
    Row sd = cross(p->off, p->n, guarded);
    Row heading = dot(sd, p->rv, guarded);
    sd = _mm_xor_ps(sd, _mm_and_ps(row_lt(heading, zero), _mm_set1_ps(-0.0f)));
    Row st = MUL(p->time, sd);
    Row path = dot_pair(MUL(p->u, r.avoid), MUL(p->w, r.avoid));
    Row side = dot_pair(MUL(p->u, st), MUL(p->w, st));
    Row position = dot_pair(MUL(p->off, p->u), MUL(p->off, p->w));
    s->bu = MUL(k, LANE(path, 0));
    s->bw = MUL(k, LANE(path, 1));
    s->su = LANE(side, 0);
    s->sw = LANE(side, 1);
    s->reach2 = MUL(reach, reach);
    s->lu = MUL(reach, LANE(position, 0));
    s->lw = MUL(reach, LANE(position, 1));
    s->gap = r.gap;
    s->limit = select_row(row_le(zero, pv), threshold, MUL(dot(r.avoid, sd, guarded), neg_row(sh.inverse)));
    s->pv = pv;
    s->ones = p->ones;
    return 1;
}
INLINE Row acceleration(Contact *c, Row off, Row dist2, Row gap, Row multiplier, Row old, int guarded)
{
    c->away = exp_zero(dist2) ? off*_mm_setzero_ps() : DIV(off, _mm_sqrt_ps(dist2));
    Row push = MUL(DIV(_mm_sqrt_ps(neg_row(gap)), c->share), multiplier);
    return old + MUL(c->away, push);
}

// With |nonzero input| in [2^-16,2^16], decoded values and shifted candidates
// lie on the 2^-39 lattice. Nonzero a >= 2^-94 and gap*a >= 2^-110.
// A borderline b*b therefore cannot make a real root. For a real positive
// root, |b| >= sqrt(gap*a)/2 and cancellation leaves at least 2^-25*|b|.
// Thus root*(ones/a) is also clear of the boundary (a <= 2^68).
INLINE int separated_loop_risk(const Separated *s, Row step, Row offset, const Byte *block)
{
    Domain input = DOMAIN4(step, offset, read_row(block + 0x30), read_row(block + 0x40));
    Domain offsets = DOMAIN4(s->bu, s->bw, s->su, s->sw);
    Domain scales = DOMAIN4(s->lu, s->lw, s->gap, s->reach2);
    Domain values = minimum_code(minimum_code(input, offsets), minimum_code(scales, magnitude_pair(s->ones, s->ones)));
    Row zero = _mm_setzero_ps();
    Row linear = _mm_or_ps((Row)(s->lu != zero), (Row)(s->lw != zero));
    return outside_band(values, 16) | _mm_movemask_ps(_mm_and_ps((Row)(s->reach2 == zero), linear));
}
// Here decoded nonzero magnitudes are >= 2^-38. The two products contributing
// to a world coordinate are >= 2^-68 or zero. Their sum is a multiple of
// 2^-91. Scaling by share then away stays >= 2^-121. Cancellation against a
// nonzero avoid component (>= 2^-15) can only approach its own ULP.
INLINE int contact_loop_risk(const Contact *c, Row step, Row offset, const Byte *block)
{
    Domain input = DOMAIN4(step, offset, read_row(block + 0x30), read_row(block + 0x40));
    Domain scale = DOMAIN4(c->time, c->share, c->u, c->w);
    return outside_band(minimum_code(minimum_code(input, scale), magnitude_pair(c->avoid, c->away)), 15);
}

COLD Motion project_rare(Row n, Row a, Row b, Row d)
{
    return project(n, a, b, d, 1);
}
COLD Speeds weigh_rare(Row va, Row vb, Row weight)
{
    return weigh(va, vb, weight, 1);
}
COLD Shares divide_share_rare(Row ones, Row weight, Speeds s)
{
    return divide_share(ones, weight, s, 1);
}
COLD Relative distances_rare(Motion m, Row rv, Row radius, Row share)
{
    return distances(m, rv, radius, share, 1);
}
COLD int separated_setup_rare(Separated *s, const Basis *p, Relative r, Shares sh,
                           Row threshold)
{
    return separated_setup(s, p, r, sh, threshold, 1);
}
COLD Row acceleration_rare(Contact *c, Row off, Row dist2, Row gap, Row multiplier, Row old)
{
    return acceleration(c, off, dist2, gap, multiplier, old, 1);
}
LOCAL int separated_result(const Separated *s, const Byte *block, const Byte *bytes,
    Row step, Row offset, const Byte *table, const Byte *pen, CrowdOut *restrict out,
    CrowdRange store, uint64_t pen_at, uint64_t table_at, int risk)
{
    #define ROWS(g) score_rows(s, block, bytes, step, offset, table, pen, out, store, pen_at, table_at, g)
    return risk ? ROWS(1) : ROWS(0);
    #undef ROWS
}

LOCAL int contact_result(const Contact *c, const Byte *block, const Byte *bytes,
    Row step, Row offset, const Byte *table, CrowdOut *restrict out, int risk, int axes, int check_nan)
{
    #define ROWS(g, a, n) contact_rows(c, block, bytes, step, offset, table, out, g, a, n)
    if (risk) return ROWS(1, FULL_AXES, check_nan);
    if (axes == UNIT_XZ) return check_nan ? ROWS(0, UNIT_XZ, 1) : ROWS(0, UNIT_XZ, 0);
    if (axes == FLAT_AXES) return check_nan ? ROWS(0, FLAT_AXES, 1) : ROWS(0, FLAT_AXES, 0);
    return check_nan ? ROWS(0, FULL_AXES, 1) : ROWS(0, FULL_AXES, 0);
    #undef ROWS
}

// For contact, both possible sources of a score are known before the loop.
INLINE int numeric_scores(const Byte *table)
{
    Batch nan = repeat(_mm_setzero_ps());
    for (int i = 0; i < 512; i += 4*BATCH_LANES) {
        Batch old = load_batch(table + i);
        nan = mask_or(nan, unordered(old));
    }
    return !mask_bits(nan);
}

#define DECLINE(reason) do { *why = (reason); return 0; } while (0)
#define READ(dest, addr, count) do { \
    uint64_t at_ = (addr); \
    (dest) = resolve(at_, (count)); \
    if (__builtin_expect(!(dest), 0)) DECLINE(CROWD_RANGE); \
    if (__builtin_expect(at_ + frame_bias + ((count) - 1) < (count) + 15, 0)) DECLINE(CROWD_ALIAS); \
} while (0)
#define READ_CONSTANTS() do { \
    READ(p, CROWD_CONSTANTS_CELL, 8); constants = address(p); \
    READ(p, constants + 0x60, 16); ones = read_row(p); \
} while (0)

// Unsigned interval test for a normal magnitude or infinity. Zero has its
// own return path; subnormals and NaNs may decline an order comparison.
INLINE int special_order(uint32_t mag)
{
    return mag - 0x00800000u > 0x7f000000u;
}

INLINE int empty(CrowdOut *out, int *why)
{
    out->result = out->acc_written = out->pen_written = out->table_written = 0;
    *why = CROWD_DONE;
    return 1;
}

int crowd_agent(const CrowdAgentCall *call, CrowdOut *out, int *why)
{
    // Translate the first byte of the 16-byte frame to zero. A read of n
    // bytes overlaps it exactly when its translated end lies in [0, n+15).
    const uint64_t frame_bias = 16 - call->stack;
    CrowdRange resolve = call->range;
    const Byte *p, *self, *other, *block, *table, *bytes;
    const Row zero = _mm_setzero_ps();
    READ(p, call->other + 0xd8, 4);
    Row weight = scalar(p);
    uint32_t weight_bits = (uint32_t)_mm_cvtsi128_si32(_mm_castps_si128(weight)) & 0x7fffffff;
    if (special_order(weight_bits)) {
        if (weight_bits) DECLINE(CROWD_ORDER);
        return empty(out, why);
    }
    READ(self, call->self + 0x30, 0xb0);
    READ(other, call->other + 0x30, 0xb0);
    READ(p, call->normal, 16);
    Row n = read_row(p);
    Row av = read_row(self + 0x10);
    Row bv = read_row(other + 0x10) - (read_row(self + 0x20)-read_row(other + 0x20));
    Row displacement = read_row(self)-read_row(other);
    int fz = call->fz;
    // Products in the projection dot are >= 2^-64, so its sums are
    // multiples of 2^-87. Multiplying that sum by N stays >= 2^-119.
    int risk = fz && outside_band(DOMAIN4(n, av, bv, displacement), 32);
    Motion m = EVALUATE(risk, project, n, av, bv, displacement);
    Shares sh;
    Row ones;
    uint64_t constants;
    if (integer(self + 0xac) < integer(other + 0xac)) {
        READ_CONSTANTS();
        sh.inverse = zero;
        sh.share = _mm_movelh_ps(ones, ones);
    } else {
        risk = fz && outside_band(DOMAIN4(m.va, m.vb, weight, weight), 24);
        Speeds speeds = EVALUATE(risk, weigh, m.va, m.vb, weight);
        Row initial = speeds.initial;
        uint32_t share_bits = (uint32_t)_mm_cvtsi128_si32(_mm_castps_si128(initial)) & 0x7fffffff;
        if (special_order(share_bits)) {
            if (share_bits) DECLINE(CROWD_ORDER);
            return empty(out, why);
        }
        READ_CONSTANTS();
        Row pair_ones = _mm_movelh_ps(ones, ones);
        // The difference has lattice 2^-47, its weighted product is >=
        // 2^-71 or zero, and the numerator lies on the 2^-94 lattice.
        risk = fz && outside_band(DOMAIN4(pair_ones, weight, initial, speeds.other_speed), 24);
        sh = EVALUATE(risk, divide_share, pair_ones, weight, speeds);
    }
    READ(block, call->block, 0x58);
    READ(p, call->table_cell, 8);
    uint64_t table_at = address(p), bytes_at = address(block)+8;
    Row time = read_pair(block + 0x50);
    Row radius = scalar(self + 0x70) + scalar(other + 0x70);
    Row rv = m.va - m.vb;
    risk = fz && outside_band(minimum_code(DOMAIN4(m.off, rv, radius, m.va), magnitude_pair(sh.share, sh.share)), 60);
    Relative r = EVALUATE(risk, distances, m, rv, radius, sh.share);
    Row g = zero;
    if (!exp_zero(r.odr)) {
        READ(p, call->pair, 8);
        g = read_pair(p);
    }
    Row gap = r.gap;
    int32_t gap_bits = _mm_cvtsi128_si32(_mm_castps_si128(gap));
    uint32_t magnitude = (uint32_t)gap_bits & 0x7fffffff;
    if (magnitude && special_order(magnitude)) DECLINE(CROWD_ORDER);
    READ(table, table_at, 512);
    READ(bytes, bytes_at, 256);
    if (overlaps(table_at, 512, bytes_at, 256)) DECLINE(CROWD_ALIAS);
    Row u = read_row(block + 0x10), w = read_row(block + 0x20);
    Row offset, step;
    if (gap_bits > 0) {
        READ(p, constants + 0x40, 16);
        offset = read_row(p);
        READ(p, constants + 0x1e0, 8);
        step = read_pair(p);
        READ(p, constants + 0x250, 16);
        Row never = read_row(p);
        READ(p, constants + 0x2a0, 8);
        Row threshold = read_pair(p);
        READ(p, call->pen_cell, 8);
        uint64_t pen_at = address(p);
        const Byte *pen;
        READ(pen, pen_at, 512);
        if (overlaps(pen_at, 512, table_at, 512) || overlaps(pen_at, 512, bytes_at, 256)) DECLINE(CROWD_ALIAS);
        Basis basis = {n, m.off, rv, radius, time, u, w, ones, g};
        risk = 0;
        if (fz) {
            // For this band, closing >= 2^-45 or zero, rdir <= 2^23,
            // extent <= 2^57, so even the scaled ratio is >= 2^-117.
            // A cross product has lattice 2^-53, giving the subsequent
            // projections headroom for two more factors and cancellation.
            Domain geom = DOMAIN4(n, m.off, rv, radius);
            Domain block_values = DOMAIN4(time, ones, u, w);
            Domain linear = DOMAIN4(g, r.rs2, r.odr, r.avoid);
            risk = outside_band(minimum_code(minimum_code(geom, block_values), minimum_code(linear, magnitude_pair(sh.share, sh.inverse))), 15);
        }
        Separated s;
        s.never = never;
        if (!EVALUATE(risk, separated_setup, &s, &basis, r, sh, threshold)) DECLINE(CROWD_VALUE);
        risk = fz && separated_loop_risk(&s, step, offset, block);
        int reason = separated_result(&s, block, bytes, step, offset, table, pen, out, call->store, pen_at, table_at, risk);
        if (reason != CROWD_DONE) DECLINE(reason);
        out->pen_at = pen_at;
        out->pen_written = 1;
        out->acc_written = 0;
        out->result = 0;
    } else {
        READ(p, call->push, 8);
        Row multiplier = read_pair(p);
        READ(p, call->stack, 8);
        uint64_t acc_at = address(p);
        READ(p, CROWD_CONST_OFFSET_ROW, 16);
        offset = read_row(p);
        READ(p, CROWD_CONST_STEP_ROW, 8);
        step = read_pair(p);
        READ(p, acc_at, 16);
        if (overlaps(acc_at, 16, table_at, 512) || overlaps(acc_at, 16, bytes_at, 256)) DECLINE(CROWD_ALIAS);
        Contact c = {time, sh.share, u, w, r.avoid, zero};
        risk = fz && outside_band(minimum_code(DOMAIN4(m.off, r.dist2, gap, sh.share), magnitude_pair(multiplier, multiplier)), 24);
        Row acc = EVALUATE(risk, acceleration, &c, m.off, r.dist2, gap, multiplier, read_row(p));
        if (_mm_movemask_ps(_mm_cmpunord_ps(acc, acc))) DECLINE(CROWD_OUT);
        int flat = (_mm_movemask_ps((Row)(c.away == zero)) & 2) != 0;
        risk = (fz || flat) && contact_loop_risk(&c, step, offset, block);
        int direct = !_mm_movemask_ps(_mm_cmpunord_ps(step, step)) && numeric_scores(table);
        if (direct && (!call->store(acc_at, 16) || !call->store(table_at, 512))) DECLINE(CROWD_STORE);
        CrowdOut staged;
        CrowdOut *target = direct ? out : &staged;
        int axes = FULL_AXES;
        if (flat && !risk) {
            // A finite term weighted by zero can only change the sign of an
            // exact zero. Both signs pass the final <= comparison.
            int unit_axes = (_mm_movemask_ps((Row)(u == _mm_setr_ps(1, 0, 0, 0))) & 5) == 5
                         && (_mm_movemask_ps((Row)(w == _mm_setr_ps(0, 0, 1, 0))) & 5) == 5;
            axes = unit_axes ? UNIT_XZ : FLAT_AXES;
        }
        if (contact_result(&c, block, bytes, step, offset, table, target, fz && risk, axes, !direct)) DECLINE(CROWD_OUT);
        if (!direct) {
            if (!call->store(acc_at, 16) || !call->store(table_at, 512)) DECLINE(CROWD_STORE);
            memcpy(out->table, staged.table, 512);
        }
        _mm_storeu_ps((float *)out->acc, acc);
        out->acc_at = acc_at;
        out->acc_written = 1;
        out->pen_written = 0;
        out->result = 1;
    }
    finish_decode(bytes, step, offset);
    out->table_at = table_at;
    out->table_written = 1;
    *why = CROWD_DONE;
    return 1;
}
