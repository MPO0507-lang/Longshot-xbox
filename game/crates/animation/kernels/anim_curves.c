/* Evaluate all scalar curves into the caller\'s private write plan. */
#include "anim_curves.h"

#if defined(__SSE4_1__) && defined(__FMA__)

#include <immintrin.h>
#include <string.h>

#define INLINE static inline __attribute__((always_inline))

/* Guest arrays need not be naturally aligned. */
typedef struct __attribute__((packed, may_alias)) {
    uint64_t frames, keys;
    uint16_t flags, count;
    uint32_t offset;
    float start, end;
    uint32_t unused;
    float scale, bias, delta;
} Curve;

typedef struct {
    float first, limit;
    int32_t index;
    unsigned valid;
    __m128 coeff;
} Segment;

_Static_assert(sizeof(Curve) == 48, "guest curve layout");

typedef struct {
    AnimMem mem;
    const AnimCurveLib *lib;
    uint64_t result_lo, result_hi, cache_lo, cache_hi;
    uint64_t first_lo, last_hi, gap_lo, gap_hi;
    __m128i tiny_results;
    const unsigned char *table_words[4];
    unsigned char entries[23];  /* sixteen evaluator slots, then seven search slots */
} Call;

INLINE int intersects(uint64_t a, uint64_t end_a, uint64_t b, uint64_t end_b)
{
    return a < end_b && b < end_a;
}

INLINE int overlaps_output(const Call *c, uint64_t a, uint64_t size)
{
    uint64_t end = a + size;
    if (end <= c->first_lo || a >= c->last_hi) return 0;
    return a < c->gap_lo || end > c->gap_hi;
}

INLINE const unsigned char *read_range(const Call *c, uint64_t a, uint64_t size)
{
    return overlaps_output(c, a, size) ? NULL : c->mem(a, size);
}

INLINE uint64_t word(const void *p)
{
    uint64_t v;
    memcpy(&v, p, sizeof(v));
    return v;
}

INLINE uint16_t half(const unsigned char *p)
{
    uint16_t v;
    memcpy(&v, p, sizeof(v));
    return v;
}

INLINE float real(const unsigned char *p)
{
    float v;
    memcpy(&v, p, sizeof(v));
    return v;
}

INLINE unsigned magnitude(float v)
{
    uint32_t bits;
    memcpy(&bits, &v, sizeof(bits));
    return bits & 0x7fffffff;
}

/* Flipping the exponent maps every subnormal to a NaN and each signed
   zero to infinity. A signaling comparison of the original and flipped
   words marks both NaN and subnormal inputs in MXCSR, even with DAZ set.
   Finite normals in both operands remain normal. */
INLINE void observe(__m128 v)
{
    __m128 flipped = _mm_xor_ps(v, _mm_castsi128_ps(_mm_set1_epi32(0x7f800000)));
    __m128 ignored;
    __asm__ volatile("vcmpps $16, %2, %1, %0" : "=x"(ignored) : "x"(v), "x"(flipped));
}

INLINE __m128i at_normal_boundary(__m128 values)
{
    __m128i mag = _mm_and_si128(_mm_castps_si128(values), _mm_set1_epi32(0x7fffffff));
    return _mm_cmpeq_epi32(mag, _mm_set1_epi32(0x00800000));
}

/* MXCSR records exceptional arithmetic, including inexact underflow to
   zero. At the normal/subnormal boundary the two architectures may detect
   tininess at different points. Reject that rounded magnitude explicitly
   for operations whose exact answer can lie between subnormal floats.
   A sum or difference of floats is a multiple of the smallest subnormal. */
INLINE float quotient(Call *c, float a, float b)
{
    float v = a / b;
    c->tiny_results = _mm_or_si128(c->tiny_results, at_normal_boundary(_mm_set_ss(v)));
    return v;
}

INLINE float integer_product(float a, float n)
{
    /* An integer times a binary32 value is an exact multiple of 2^-149,
       so it cannot round from below the normal boundary up to it. */
    float v = a * n;
    __asm__("" : "+x"(v));
    return v;
}

INLINE int convertible(float v)
{
    return magnitude(v) < 0x4f000000;
}

/* Resolve cross-family entries by their function word. The ordinary
   same-family case is classified directly by resolve(). */
static __attribute__((noinline)) int classify(const unsigned char *words, uint64_t fn, unsigned table)
{
    unsigned count = table ? 9 : 3;
    for (unsigned i = 0; i < count; ++i) {
        if (fn == word(words + 8 * i)) return table ? (int)(i + i / 3) : (int)i;
    }
    return -1;
}

INLINE int resolve(Call *c, unsigned table, unsigned slot, unsigned format, unsigned cache_slot)
{
    const unsigned char *library = (const unsigned char *)c->lib;
    const unsigned char *base = c->table_words[table];
    if (!base) {
        base = read_range(c, word(library + 8 * table), 8);
        if (!base) return -1;
        c->table_words[table] = base;
    }
    const unsigned char *p = read_range(c, word(base) + 16u * slot, 8);
    if (!p) return -1;
    uint64_t fn = word(p);
    const unsigned char *words = library + (table ? __builtin_offsetof(AnimCurveLib, cubic_f32)
                                                  : __builtin_offsetof(AnimCurveLib, search_f32));
    unsigned family = table ? table - 1 : 0;
    int id;
    if (format < 3 && fn == word(words + 8 * (3 * family + format)))
        id = (int)(4 * family + format);
    else
        id = classify(words, fn, table);
    if (id >= 0) c->entries[cache_slot] = (unsigned char)(id + 1);
    return id;
}

INLINE int dispatch(Call *c, unsigned table, unsigned slot, unsigned format, unsigned cache_slot)
{
    unsigned cached = c->entries[cache_slot];
    return cached ? (int)cached - 1 : resolve(c, table, slot, format, cache_slot);
}

INLINE int wrap(Call *c, const Curve *curve, int after, float *at, float *acc)
{
    float start = curve->start, end = curve->end;
    float span = end - start;
    float d = after ? *at - start : start - *at;
    float q = quotient(c, d, span);
    if (!convertible(q)) return 0;
    int p = (int)q;
    float rem = __builtin_fmaf(-span, (float)p, d);
    unsigned mode = (curve->flags >> (after ? 12 : 8)) & 3;
    switch (mode) {
    case 0:
        __asm__ volatile("" : : "x"(rem));
        *at = after ? end : start;
        break;
    case 2: {
        float forward = start + rem, backward = end - rem;
        /* The guest evaluates both even if it selects just one. */
        __asm__ volatile("" : : "x"(forward), "x"(backward));
        *at = (p & 1) ? backward : forward;
        break;
    }
    default:
        *at = after ? start + rem : end - rem;
        if (mode == 3) {
            observe(_mm_set_ss(curve->delta));
            float k = after ? (float)p : (float)(-p - 1);
            *acc = integer_product(curve->delta, k) + 0.0f;
        }
    }
    return 1;
}

INLINE void select_segment(Segment *s, int index, float first, float limit)
{
    s->index = index;
    s->first = first;
    s->limit = limit;
    s->valid = 0;
}

INLINE float frame_key(const unsigned char *frames, int i)
{
    float value = real(frames + 4 * i);
    observe(_mm_set_ss(value));
    return value;
}

INLINE int float_search(Call *c, const Curve *curve, const unsigned char *frames,
                        Segment *s, float at)
{
    int last = curve->count - 1;
    float stop = frame_key(frames, last);

    if (at >= stop) {
        select_segment(s, last, stop, stop + 1.0f);
        return 1;
    }
    float start = frame_key(frames, 0);

    if (s->valid == 1) {
        int i = s->index;
        if ((unsigned)i > curve->count) return 0;
        float key = frame_key(frames, i);

        if (key >= at) {
            if (i > 0) {
                float prev = frame_key(frames, i - 1);

                if (at >= prev) {
                    select_segment(s, i - 1, prev, s->first);
                    return 1;
                }
            }
        } else if (i < last) {
            float next = frame_key(frames, i + 2);

            if (!(next <= at)) {
                select_segment(s, i + 1, s->limit, next);
                return 1;
            }
        }
    }
    float estimate = quotient(c, integer_product(at - start, (float)curve->count), stop - start);
    if (!convertible(estimate)) return 0;
    int i = (int)estimate;
    if (i > last) {
        select_segment(s, last, curve->end, curve->end + 1.0f);
        return 1;
    }
    if (i < 0) return 0;
    float key = frame_key(frames, i);

    if (at >= key) {
        for (;;) {
            if (i >= last) return 0;
            float next = frame_key(frames, i + 1);

            if (!(next <= at)) {
                select_segment(s, i, key, next);
                return 1;
            }
            key = next;
            ++i;
        }
    }
    do {
        if (!i) return 0;
        --i;
        key = frame_key(frames, i);

    } while (at < key);
    select_segment(s, i, key, frame_key(frames, i + 1));
    return 1;
}

INLINE int int_key(const unsigned char *frames, int i, int wide)
{
    return wide ? (int16_t)half(frames + 2 * i) : frames[i];
}

INLINE float key_frame(int key, int wide)
{
    return wide ? (float)key * 0.03125f : (float)key;
}

INLINE int key_le(int key, int w, int wide)
{
    return wide ? key <= w : (unsigned)key <= (unsigned)w;
}

INLINE int int_search(const Curve *curve, const unsigned char *frames, int wide,
                      Segment *s, float at)
{
    int last = curve->count - 1;
    float x = wide ? at * 32.0f : at;
    if (!convertible(x)) return 0;
    int w = (int)__builtin_floorf(x);
    int stop = int_key(frames, last, wide);
    if (key_le(stop, w, wide)) {
        float first = key_frame(stop, wide);
        select_segment(s, last, first, first + 1.0f);
        return 1;
    }
    /* A negative u8 search frame always took the last-key branch. */
    if (s->valid == 1) {
        int i = s->index;
        if ((unsigned)i > curve->count) return 0;
        int key = int_key(frames, i, wide);
        if (key >= w) {
            if (i > 0) {
                int prev = int_key(frames, i - 1, wide);
                if (prev <= w) {
                    select_segment(s, i - 1, key_frame(prev, wide), s->first);
                    return 1;
                }
            }
        } else if (i < last) {
            int next = int_key(frames, i + 2, wide);
            if (next > w) {
                select_segment(s, i + 1, s->limit, key_frame(next, wide));
                return 1;
            }
        }
    }
    int start = int_key(frames, 0, wide);
    int numerator = (int)(((unsigned)w - (unsigned)start) * curve->count);
    int divisor = stop - start;
    int i;
    if ((unsigned)(divisor + 1) > 1) {
        i = numerator / divisor;
    } else {
        /* For divisors zero and -1, modular multiplication gives the
           specified quotient, including INT32_MIN divided by -1. */
        i = (int)((unsigned)numerator * (unsigned)divisor);
    }
    if (i > last) {
        select_segment(s, last, curve->end, curve->end + 1.0f);
        return 1;
    }
    if (i < 0) return 0;
    if (int_key(frames, i, wide) <= w) {
        while (i < last && int_key(frames, i + 1, wide) <= w) ++i;
    } else {
        do {
            if (!i) return 0;
            --i;
        } while (int_key(frames, i, wide) > w);
    }
    select_segment(s, i, key_frame(int_key(frames, i, wide), wide),
                         key_frame(int_key(frames, i + 1, wide), wide));
    return 1;
}

INLINE int search(Call *c, const Curve *curve, Segment *s, int type, float at)
{
    if (type == 2) {
        float t = at - curve->start;
        if (!convertible(t)) return 0;
        int j = (int)t;
        float first = curve->start + (float)j;
        select_segment(s, j, first, first + 1.0f);
        return 1;
    }
    unsigned slot = (curve->flags & 3) + 3 * ((curve->flags >> 10) & 1);
    int id = dispatch(c, 0, slot, curve->flags & 3, 16 + slot);
    if (id < 0) return 0;
    unsigned width = 4u >> id;
    const unsigned char *frames = read_range(c, curve->frames, width * (curve->count + 1u));
    if (!frames || !curve->count) return 0;
    if (width == 4) return float_search(c, curve, frames, s, at);
    if (width == 2) return int_search(curve, frames, 1, s, at);
    return int_search(curve, frames, 0, s, at);
}

enum { CUBIC, LINEAR, STEP };

INLINE __m128 float_pair(const void *p)
{
    return _mm_castsi128_ps(_mm_loadl_epi64((const __m128i_u *)p));
}

INLINE float decode(const unsigned char *p, unsigned width, float scale, float bias)
{
    if (width == 4) {
        float v = real(p);
        observe(_mm_set_ss(v));
        return v;
    }
    unsigned code = width == 2 ? half(p) : *p;
    return __builtin_fmaf((float)code, scale, bias);
}

INLINE __m128 cubic_keys(const Curve *curve, const unsigned char *keys,
                         const unsigned char *p, unsigned width)
{
    if (width == 4) {
        __m128 values = _mm_loadu_ps((const float *)p);
        observe(values);
        return values;
    }
    __m128 params = _mm_movelh_ps(float_pair(&curve->scale), float_pair(keys));
    observe(params);
    __m128i codes;
    if (width == 2) {
        codes = _mm_cvtepu16_epi32(_mm_loadl_epi64((const __m128i_u *)p));
    } else {
        uint32_t bytes;
        memcpy(&bytes, p, 4);
        codes = _mm_cvtepu8_epi32(_mm_cvtsi32_si128((int)bytes));
    }
    __m128 scales = _mm_shuffle_ps(params, params, _MM_SHUFFLE(2, 0, 2, 0));
    __m128 biases = _mm_shuffle_ps(params, params, _MM_SHUFFLE(3, 1, 3, 1));
    return _mm_fmadd_ps(_mm_cvtepi32_ps(codes), scales, biases);
}

INLINE void coefficients(Call *c, Segment *s, float len, __m128 keys)
{
    /* The length products occupy three lanes: left slope, twice-left
       plus right, and left plus right. Lane zero duplicates lane one. */
    __m128 left = _mm_shuffle_ps(keys, keys, _MM_SHUFFLE(1, 1, 1, 1));
    __m128 add = _mm_shuffle_ps(keys, keys, _MM_SHUFFLE(3, 3, 1, 1));
    __m128 slopes = _mm_fmadd_ps(left, _mm_setr_ps(0, 0, 2, 1), add);
    __m128 scaled = _mm_mul_ps(slopes, _mm_set1_ps(len));
    __asm__("" : "+x"(scaled));
    c->tiny_results = _mm_or_si128(c->tiny_results, at_normal_boundary(scaled));
    __m128 dv = _mm_set1_ps(keys[2] - keys[0]);
    __m128 signed_terms = _mm_xor_ps(scaled, _mm_setr_ps(0, 0, -0.0f, 0));
    __m128 high = _mm_fmadd_ps(dv, _mm_setr_ps(0, 0, 3, -2), signed_terms);
    s->coeff = _mm_blend_ps(_mm_blend_ps(keys, scaled, 2), high, 12);
}

enum { FILL_FAILED, FILL_READY, FILL_SINGLE };

/* Fill just the fields used by this evaluator. The last cubic/linear key
   returns its value directly and leaves the coefficient bytes alone. */
INLINE int fill(Call *c, const Curve *curve, Segment *s, int family, unsigned width, float len,
                float *single)
{
    int i = s->index;
    if ((unsigned)i >= curve->count) return FILL_FAILED;
    unsigned stride = family == CUBIC ? 2 * width : width;
    unsigned head = family == CUBIC && width != 4 ? 8 : 0;
    const unsigned char *keys = read_range(c, curve->keys, head + stride * curve->count);
    if (!keys) return FILL_FAILED;
    const unsigned char *p = keys + head + stride * i;
    if (family == CUBIC && i + 1 < curve->count) {
        __m128 values = cubic_keys(curve, keys, p, width);
        coefficients(c, s, len, values);
    } else if (family == LINEAR && i + 1 < curve->count) {
        __m128 values;
        if (width == 4) {
            values = float_pair(p);
            observe(values);
        } else {
            __m128i codes;
            if (width == 2) {
                uint32_t pair;
                memcpy(&pair, p, sizeof(pair));
                codes = _mm_cvtepu16_epi32(_mm_cvtsi32_si128((int)pair));
            } else {
                codes = _mm_cvtepu8_epi32(_mm_cvtsi32_si128(half(p)));
            }
            observe(float_pair(&curve->scale));
            values = _mm_fmadd_ps(_mm_cvtepi32_ps(codes), _mm_set1_ps(curve->scale),
                                  _mm_set1_ps(curve->bias));
        }
        s->coeff[0] = values[0];
        s->coeff[1] = values[1] - values[0];
    } else {
        if (width != 4) observe(float_pair(&curve->scale));
        float g = decode(p, width, curve->scale, curve->bias);
        if (family != STEP) {
            if (family == CUBIC) __asm__ volatile("" : : "x"(len));
            *single = g;
            return FILL_SINGLE;
        }
        s->coeff[0] = g;
    }
    s->valid = 1;
    return FILL_READY;
}

INLINE int evaluate(Call *c, const Curve *curve, Segment *s, int family, unsigned format,
                    float at, int current, float *out)
{
    float len = 0;
    if (family == CUBIC) {
        if (!current) observe(float_pair(&s->first));
        len = s->limit - s->first;
    }
    if (!s->valid) {
        int status;
        if (format == 0) status = fill(c, curve, s, family, 4, len, out);
        else if (format == 1) status = fill(c, curve, s, family, 2, len, out);
        else status = fill(c, curve, s, family, 1, len, out);
        if (status != FILL_READY) return status == FILL_SINGLE;
    } else {
        if (family == STEP) observe(_mm_set_ss(s->coeff[0]));
        else if (family == LINEAR) observe(_mm_movelh_ps(s->coeff, _mm_setzero_ps()));
        else observe(s->coeff);
    }
    __m128 a = s->coeff;
    if (family == STEP) {
        *out = a[0];
    } else if (family == LINEAR) {
        if (!current) observe(float_pair(&s->first));
        len = s->limit - s->first;
        if (len == 0.0f) return 0;
        float rise = a[1] * (at - s->first);
        __asm__("" : "+x"(rise));
        float change = rise / len;
        *out = a[0] + change;
        __m128 intermediates = _mm_setr_ps(rise, change, rise, change);
        c->tiny_results = _mm_or_si128(c->tiny_results, at_normal_boundary(intermediates));
    } else {
        if (len == 0.0f) return 0;
        float t = (at - s->first) / len;
        __m128 coeff = a;
        __m128 multiples = _mm_movehdup_ps(coeff);  /* A1, A1, A3, A3 */
        __m128 offsets = _mm_moveldup_ps(coeff);    /* A0, A0, A2, A2 */
        __m128 pair = _mm_fmadd_ps(multiples, _mm_set1_ps(t), offsets);
        float term = t * pair[2];
        __asm__("" : "+x"(term));
        *out = __builtin_fmaf(term, t, pair[0]);
        __m128 intermediate = _mm_setr_ps(t, term, *out, *out);
        c->tiny_results = _mm_or_si128(c->tiny_results, _mm_or_si128(at_normal_boundary(intermediate),
                                                     at_normal_boundary(pair)));
    }
    return 1;
}

int anim_bone_curves(AnimMem mem, const AnimCurveLib *restrict lib, uint64_t anim, uint64_t result,
                     uint64_t cache, float frame, AnimCurvesPlan *restrict plan)
{
    const uint8_t *count = mem(anim + 0x2e, 1);
    if (!count) return 0;
    unsigned n = *count;
    plan->n = n;
    if (!n) return 1;
    const void *ptr = mem(anim + 8, 8);
    if (!ptr) return 0;
    uint64_t base = word(ptr);
    const Curve *curves = mem(base, 48u * n);
    if (!curves) return 0;
    const unsigned char *records = mem(cache, 32u * n);
    if (!records || (curves->flags & 0x80)) return 0;
    observe(_mm_set_ss(frame));

    unsigned low = UINT32_MAX, high = 0;
#pragma clang loop vectorize(disable) interleave(disable)
    for (unsigned i = 0; i < n; ++i) {
        unsigned off = curves[i].offset;
        plan->off[i] = off;
        if (off < low) low = off;
        if (off > high) high = off;
    }
    Call c = {.mem = mem, .lib = lib, .result_lo = result + low, .result_hi = result + high + 4,
              .cache_lo = cache, .cache_hi = cache + 32u * n,
              .entries = {[8] = 5, [9] = 5, [10] = 5, [11] = 5}}; /* one key/frame always uses linear_f32 */
    /* In start-address order, reads can end before both outputs, start
       after both, or fit between them. A reversed ordering of the ends
       removes the middle possibility (including unsigned address wrap). */
    int cache_first = c.cache_lo <= c.result_lo;
    c.first_lo = cache_first ? c.cache_lo : c.result_lo;
    c.gap_hi = cache_first ? c.result_lo : c.cache_lo;
    c.gap_lo = cache_first ? c.cache_hi : c.result_hi;
    c.last_hi = cache_first ? c.result_hi : c.cache_hi;
    if (c.last_hi < c.gap_lo) {
        c.last_hi = c.gap_lo;
        c.gap_lo = UINT64_MAX;
    }
    if (intersects(c.result_lo, c.result_hi, c.cache_lo, c.cache_hi) ||
        overlaps_output(&c, anim + 0x2e, 1) || overlaps_output(&c, anim + 8, 8) ||
        overlaps_output(&c, base, 48u * n)) return 0;

    for (unsigned i = 0; i < n; ++i) {
        const Curve *curve = curves + i;
        int type = (curve->flags >> 4) & 15;
        if ((curve->flags & 0x40c0) != 0x4000) return 0;
        float at = frame, acc = 0.0f;
        int after = at > curve->end;
        if ((after || at < curve->start) && !wrap(&c, curve, after, &at, &acc)) return 0;

        Segment segment;
        Segment *s = &segment;
        const unsigned char *original = records + 32 * i;
        __m128 interval = float_pair(original);
        s->first = interval[0];
        s->limit = interval[1];
        memcpy(&s->index, original + 8, 4);
        s->valid = original[28];
        s->coeff = _mm_loadu_ps((const float *)(original + 12));
        int current = 0;
        if (s->limit > at) {
            current = at >= s->first;
        } else {
            interval = _mm_blend_ps(interval, _mm_setzero_ps(), 1);
        }
        observe(_mm_movelh_ps(float_pair(&curve->start), interval));
        if (!current && !search(&c, curve, s, type, at)) return 0;
        unsigned format = (curve->flags >> 2) & 3;
        unsigned cache_slot = (curve->flags >> 2) & 15;
        int id = dispatch(&c, type == 3 ? 3 : type + 1, format, format, cache_slot);
        if (id < 0) return 0;
        int reused = current && s->valid;
        float v;
        int ok;
        unsigned key_format = (unsigned)id & 3;
        if (id < 4) ok = evaluate(&c, curve, s, CUBIC, key_format, at, current, &v);
        else if (id < 8) ok = evaluate(&c, curve, s, LINEAR, key_format, at, current, &v);
        else ok = evaluate(&c, curve, s, STEP, key_format, at, current, &v);
        if (!ok) return 0;
        plan->val[i] = v + acc;
        if (reused) {
            memcpy(plan->rec[i], original, 32);
            plan->changed[i] = 0;
        } else {
            __m128i lo = _mm_castps_si128(_mm_setr_ps(s->first, s->limit, 0, s->coeff[0]));
            lo = _mm_insert_epi32(lo, s->index, 2);
            uint32_t tail;
            memcpy(&tail, original + 28, 4);
            __m128i flag = _mm_cvtsi32_si128((int)((tail & 0xffffff00u) | s->valid));
            __m128i hi = _mm_alignr_epi8(flag, _mm_castps_si128(s->coeff), 4);
            _mm_storeu_si128((__m128i_u *)plan->rec[i], lo);
            _mm_storeu_si128((__m128i_u *)(plan->rec[i] + 16), hi);
            __m128i diff = _mm_or_si128(_mm_xor_si128(lo, _mm_loadu_si128((const __m128i_u *)original)),
                                       _mm_xor_si128(hi, _mm_loadu_si128((const __m128i_u *)(original + 16))));
            plan->changed[i] = !_mm_testz_si128(diff, diff);
        }
    }
    /* Order all planned stores before sampling MXCSR. The caller guarantees
       guest inexact, so only the other five exception flags veto the plan. */
    unsigned status;
    __asm__ volatile("stmxcsr %0" : "=m"(status) : "m"(*plan) : "memory");
    if (!_mm_testz_si128(c.tiny_results, c.tiny_results) || (status & 0x1f)) return 0;
    return mem(c.result_lo, (uint64_t)high - low + 4) != NULL;
}

#else

int anim_bone_curves(AnimMem mem, const AnimCurveLib *restrict lib, uint64_t anim, uint64_t result,
                     uint64_t cache, float frame, AnimCurvesPlan *restrict plan)
{
    (void)mem; (void)lib; (void)anim; (void)result; (void)cache; (void)frame; (void)plan;
    return 0;
}

#endif
