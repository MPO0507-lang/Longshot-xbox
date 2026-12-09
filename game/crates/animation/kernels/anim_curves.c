#include "anim_curves.h"

#if defined(__SSE4_1__) && defined(__FMA__)
#include <immintrin.h>
#include <stddef.h>
#include <string.h>

/* The acceptance decision observes hardware exceptions from this call. */
#pragma clang fp exceptions(strict)

typedef unsigned char Byte;

typedef struct __attribute__((packed, may_alias)) {
    float lo, hi;
    int32_t index;
    float a[4];
    Byte valid, tail[3];
} Segment;

_Static_assert(sizeof(Segment) == 32, "segment layout");

typedef struct {
    float lo, hi;
    int32_t index;
    unsigned valid;
    __m128 a;
} Working;

#define READER(name, type)                                      \
    static inline type name(const void *address) {               \
        type value;                                              \
        memcpy(&value, address, sizeof(value));                  \
        return value;                                            \
    }
READER(u64, uint64_t)
READER(u32, uint32_t)
READER(u16, uint16_t)
READER(s16, int16_t)
READER(f32, float)

#undef READER

static inline uint32_t magnitude(float x) {
    return u32(&x) & 0x7fffffff;
}

/* Control operands must be finite. During evaluation DAZ is off and
 * MXCSR records fresh exceptions, including subnormal inputs. For products,
 * quotients and fused operations, also exclude an inexact tiny result
 * that rounded up to the smallest normal (tininess before rounding).
 * Sums of binary32 values are exact in the subnormal range. */
#define CHECK(expr) ({ float checked_ = (expr); if (magnitude(checked_) >= 0x7f800000u) return 0; checked_; })
#define BOUNDARY(expr) ({ float rounded_ = (expr); if (magnitude(rounded_) == 0x00800000u) return 0; rounded_; })

/* Keep products that round separately from their following addition
 * separate even under -ffp-contract=fast. */
static inline float rounded_product(float x, float y) {
    float z;
    __asm__("vmulss %2, %1, %0" : "=x"(z) : "x"(x), "xm"(y));
    return z;
}

#define PRODUCT(x,y) BOUNDARY(rounded_product((x), (y)))
#define QUOTIENT(x,y) ({ float nx_ = (x), dy_ = (y); if (!magnitude(dy_)) return 0; \
    BOUNDARY(nx_ / dy_); })

static inline int convertible(float x) {
    return magnitude(x) < 0x4f000000u;
}

typedef struct {
    AnimMem mem;
    uint64_t first_start, first_end, last_start, last_end;
    const AnimCurveLib *lib;
    uint64_t bases[4];
    Byte entries[4][8];
} Lookup;

static inline int overlaps(const Lookup *s, uint64_t addr, uint64_t size) {
    /* Before the earlier end, either write range can overlap the read.
     * After it, only the range with the later end can overlap. */
    if (addr >= s->last_end) return 0;
    uint64_t threshold = addr < s->first_end ? s->first_start : s->last_start;
    return threshold < addr + size;
}

static inline const Byte *read_range(const Lookup *s, uint64_t addr, uint64_t size) {
    if (overlaps(s, addr, size)) return NULL;
    return s->mem(addr, size);
}

/* Dispatch IDs are local to this call. The guest selects both the family
 * and the encoding via the function word in its table. */
enum { SEARCH, CUBIC, LINEAR, STEP };
enum { FLOAT_KEY, SHORT_KEY, BYTE_KEY };
enum { CUBIC_VALUE = 0, LINEAR_VALUE = 4, STEP_VALUE = 8 };

static __attribute__((noinline)) int redirected(const Byte *words, unsigned count, uint64_t fn) {
    for (unsigned i = 0; i < count; ++i) {
        if (u64(words + 8 * i) == fn) return (int)(i / 3 * 4 + i % 3);
    }
    return -1;
}

static int read_dispatch(Lookup *s, unsigned table, unsigned slot) {
    const AnimCurveLib *lib = s->lib;
    uint64_t base = s->bases[table];
    if (!base) {
        const Byte *p = read_range(s, u64((const Byte *)lib + 8 * table), 8);
        if (!p) return -1;
        s->bases[table] = base = u64(p);
    }
    const Byte *entry = read_range(s, base + 16 * slot, 8);
    if (!entry) return -1;
    uint64_t fn = u64(entry);
    const Byte *words = (const Byte *)lib + (table == SEARCH ? offsetof(AnimCurveLib, search_f32)
                                                            : offsetof(AnimCurveLib, cubic_f32));
    unsigned family = table == SEARCH ? 0 : table - 1;
    unsigned format = table == SEARCH ? slot % 3 : slot;
    int id = (int)(4 * family + format);
    if (format >= 3 || fn != u64(words + 8 * (3 * family + format))) {
        id = redirected(words, table == SEARCH ? 3 : 9, fn);
        if (id < 0) return -1;
    }
    s->entries[table][slot] = (Byte)(id + 1);
    return id;
}

static inline int dispatch(Lookup *s, unsigned table, unsigned slot) {
    int saved = s->entries[table][slot];
    if (saved) return saved - 1;
    return read_dispatch(s, table, slot);
}

static int wrap_frame(const Byte *curve, unsigned flags, float frame, float start, float end,
                      int after, float *wrapped, float *acc) {
    float len = (end - start);
    float d = after ? (frame - start) : (start - frame);
    float q = QUOTIENT(d, len);
    if (!convertible(q)) return 0;
    int p = (int)q;
    float pf = (float)p;
    /* An integer factor preserves the binary32 subnormal quantum:
     * tiny exact results cannot round up to the smallest normal. */
    float rem = __builtin_fmaf(-len, pf, d);
    __asm__ volatile("" : : "x"(rem));
    unsigned mode = (flags >> (after ? 12 : 8)) & 3;
    if (!mode) {
        *wrapped = after ? end : start;
    } else if (mode == 2) {
        float forward = (start + rem);
        float backward = (end - rem);
        *wrapped = (p & 1) ? backward : forward;
    } else {
        *wrapped = after ? (start + rem) : (end - rem);
        if (mode == 3) {
            float delta = CHECK(f32(curve + 44));
            float k = after ? pf : (float)(-p - 1);
            *acc = rounded_product(delta, k) + 0.0f;
        }
    }
    return 1;
}

static inline void segment(Working *r, int index, float lo, float hi) {
    r->index = index;
    r->valid = 0;
    r->lo = lo;
    r->hi = hi;
}

static int float_search(const Byte *frames, int n, float fw, float end, Working *r) {
#define FRAME(i) CHECK(f32(frames + 4 * (i)))
    int last = n - 1;
    float upper = FRAME(last);
    if (fw >= upper) {
        segment(r, last, upper, (upper + 1.0f));
        return 1;
    }
    float first = FRAME(0);
    if (r->valid == 1) {
        int i = r->index;
        if ((unsigned)i > (unsigned)n) return 0;
        if (FRAME(i) >= fw) {
            if (i > 0) {
                float prev = FRAME(i - 1);
                if (fw >= prev) {
                    if (magnitude(r->lo) > 0x7f800000u) return 0;
                    segment(r, i - 1, prev, r->lo);
                    return 1;
                }
            }
        } else if (i < last) {
            float next = FRAME(i + 2);
            if (next > fw) {
                segment(r, i + 1, r->hi, next);
                return 1;
            }
        }
    }
    float distance = (fw - first);
    float scaled = rounded_product(distance, (float)n);
    float span = (upper - first);
    float estimate = QUOTIENT(scaled, span);
    if (!convertible(estimate)) return 0;
    int i = (int)estimate;
    if (i >= n) {
        segment(r, last, end, (end + 1.0f));
        return 1;
    }
    if (i < 0) return 0;
    if (fw >= FRAME(i)) {
        while (i < last && FRAME(i + 1) <= fw) ++i;
        if (i == last) return 0;
    } else {
        do {
            if (i == 0) return 0;
            --i;
        } while (fw < FRAME(i));
    }
    segment(r, i, f32(frames + 4 * i), f32(frames + 4 * (i + 1)));
    return 1;
#undef FRAME
}

static inline int element(const Byte *p, int i, int narrow) {
    return narrow ? p[i] : s16(p + 2 * i);
}

static inline int key_le(int v, int w, int narrow) {
    return narrow ? (unsigned)v <= (unsigned)w : v <= w;
}

static inline float key_frame(int value, int narrow) {
    return narrow ? (float)value : (float)value * 0.03125f;
}

static int integer_search(const Byte *frames, int n, int narrow, float fw, float end, Working *r) {
    int last = n - 1;
    float x = narrow ? fw : rounded_product(fw, 32.0f);
    if (!convertible(x)) return 0;
    int w = (int)__builtin_floorf(x);
    int upper = element(frames, last, narrow);
    if (key_le(upper, w, narrow)) {
        float lo = key_frame(upper, narrow);
        segment(r, last, lo, lo + 1.0f);
        return 1;
    }
    if (r->valid == 1) {
        int i = r->index;
        if ((unsigned)i > (unsigned)n) return 0;
        int here = element(frames, i, narrow);
        if (here == w || !key_le(here, w, narrow)) {
            if (i > 0) {
                int prev = element(frames, i - 1, narrow);
                if (key_le(prev, w, narrow)) {
                    if (magnitude(r->lo) > 0x7f800000u) return 0;
                    segment(r, i - 1, key_frame(prev, narrow), r->lo);
                    return 1;
                }
            }
        } else if (i < last) {
            int next = element(frames, i + 2, narrow);
            if (!key_le(next, w, narrow)) {
                segment(r, i + 1, r->hi, key_frame(next, narrow));
                return 1;
            }
        }
    }
    int first = element(frames, 0, narrow);
    /* The estimate wraps before the signed division. */
    int32_t num = (int32_t)(((uint32_t)w - (uint32_t)first) * (uint32_t)n);
    int den = upper - first;
    int i = den == 0 ? 0 : (den == -1 && num == INT32_MIN ? INT32_MIN : num / den);
    if (i >= n) {
        segment(r, last, end, (end + 1.0f));
        return 1;
    }
    if (i < 0) return 0;
    if (key_le(element(frames, i, narrow), w, narrow)) {
        while (i < last && key_le(element(frames, i + 1, narrow), w, narrow)) ++i;
    } else {
        do {
            if (!i) return 0;
            --i;
        } while (!key_le(element(frames, i, narrow), w, narrow));
    }
    segment(r, i, key_frame(element(frames, i, narrow), narrow),
            key_frame(element(frames, i + 1, narrow), narrow));
    return 1;
}

static int find_segment(Lookup *s, const Byte *curve, unsigned flags, unsigned family, float fw,
                        float start, float end, Working *r) {
    if (family == 2) {
        float t = (fw - start);
        if (!convertible(t)) return 0;
        int j = (int)t;
        float lo = (start + (float)j);
        segment(r, j, lo, (lo + 1.0f));
        return 1;
    }
    int encoding = dispatch(s, SEARCH, (flags & 3) + 3 * ((flags >> 10) & 1));
    if (encoding < 0) return 0;
    int n = u16(curve + 18);
    const Byte *frames = read_range(s, u64(curve), (uint64_t)(n + 1) << (2 - encoding));
    if (!frames || !n) return 0;
    if (encoding == FLOAT_KEY) return float_search(frames, n, fw, end, r);
    return integer_search(frames, n, encoding == BYTE_KEY, fw, end, r);
}

static inline float code_at(const Byte *keys, int index, int encoding) {
    return encoding == BYTE_KEY ? (float)keys[index] : (float)u16(keys + 2 * index);
}

static inline __m128i boundary_lanes(__m128 v) {
    __m128i m = _mm_and_si128(_mm_castps_si128(v), _mm_set1_epi32(0x7fffffff));
    return _mm_cmpeq_epi32(m, _mm_set1_epi32(0x00800000));
}

/* Two adjacent cubic keys contain four consecutive values. Decode the
 * two slopes and two heights together, preserving the fused rounding. */
static int cubic_pair(const Byte *keys, const Byte *base, const Byte *curve, int i,
                      int encoding, float len, Working *r) {
    __m128 pair;
    if (encoding == FLOAT_KEY) {
        pair = _mm_loadu_ps((const float *)(keys + 8 * i));
    } else {
        __m128i codes;
        if (encoding == BYTE_KEY) {
            codes = _mm_cvtepu8_epi32(_mm_cvtsi32_si128(u32(keys + 2 * i)));
        } else {
            codes = _mm_cvtepu16_epi32(_mm_loadl_epi64((const __m128i *)(keys + 4 * i)));
        }
        __m128 height = _mm_castsi128_ps(_mm_loadl_epi64((const __m128i *)(curve + 36)));
        __m128 slope = _mm_castsi128_ps(_mm_loadl_epi64((const __m128i *)base));
        __m128 params = _mm_unpacklo_ps(height, slope);
        pair = _mm_fmadd_ps(_mm_cvtepi32_ps(codes), _mm_movelh_ps(params, params),
                            _mm_movehl_ps(params, params));
    }
    float g = pair[0], sl0 = pair[1], next = pair[2], sl1 = pair[3];
    float dv = (next - g);
    float sum = (sl0 + sl1);
    float twice = __builtin_fmaf(sl0, 2.0f, sl1);
    __m128 products = _mm_mul_ps(_mm_setr_ps(sl0, twice, sum, sl0), _mm_set1_ps(len));
    __asm__("" : "+x"(products));
    __m128i edges = boundary_lanes(products);
    if (!_mm_testz_si128(edges, edges)) return 0;
    r->a[0] = g;
    r->a[1] = products[0];
    r->a[2] = __builtin_fmaf(dv, 3.0f, -products[1]);
    r->a[3] = __builtin_fmaf(dv, -2.0f, products[2]);
    r->valid = 1;
    return 1;
}

/* Fill just the cache fields owned by this evaluator. A terminal cubic
 * or linear key bypasses interpolation and leaves the values invalid. */
static int load_values(Lookup *s, const Byte *curve, int evaluator, float len, Working *r,
                       float *terminal) {
    int encoding = evaluator & 3;
    int cubic = evaluator < LINEAR_VALUE;
    int n = u16(curve + 18);
    int i = r->index;
    if ((unsigned)i >= (unsigned)n) return 0;
    int head = cubic && encoding != FLOAT_KEY ? 8 : 0;
    size_t bytes = ((size_t)n << (2 - encoding + cubic)) + head;
    const Byte *base = read_range(s, u64(curve + 8), bytes);
    if (!base) return 0;
    const Byte *keys = base + head;
    if (cubic && i + 1 < n) return cubic_pair(keys, base, curve, i, encoding, len, r);
    float scale = 0, offset = 0;
    if (encoding != FLOAT_KEY) {
        scale = f32(curve + 36);
        offset = f32(curve + 40);
    }
    int pos = i << cubic;
#define VALUE(k) (encoding == FLOAT_KEY ? f32(keys + 4 * (k)) : \
                      __builtin_fmaf(code_at(keys, k, encoding), scale, offset))
    float g = VALUE(pos);
    if (evaluator < STEP_VALUE && i == n - 1) {
        *terminal = g;
        return 1;
    }
    r->a[0] = g;
    r->valid = 1;
    if (evaluator >= STEP_VALUE) return 1;
    float next = VALUE(pos + 1);
    r->a[1] = (next - g);
    return 1;
#undef VALUE
}

static inline int interpolate(const Working *r, int evaluator, float fw, float len, float *value) {
    float delta = (fw - r->lo);
    if (evaluator >= LINEAR_VALUE) {
        float numerator = PRODUCT(r->a[1], delta);
        float advance = BOUNDARY(numerator / len);
        *value = (r->a[0] + advance);
    } else {
        float t = delta / len;
        __m128 a = r->a;
        __m128 cb = _mm_fmadd_ps(_mm_movehdup_ps(a), _mm_set1_ps(t), _mm_moveldup_ps(a));
        float b = _mm_cvtss_f32(_mm_movehl_ps(cb, cb));
        float tb = rounded_product(t, b);
        float v = __builtin_fmaf(tb, t, _mm_cvtss_f32(cb));
        __m128i edges = _mm_or_si128(boundary_lanes(cb), boundary_lanes(_mm_setr_ps(t, tb, v, 0)));
        if (!_mm_testz_si128(edges, edges)) return 0;
        *value = v;
    }
    return 1;
}

static int rebuild(Lookup *s, const Byte *curve, int evaluator, float fw, Working *r, float *value) {
    float len = 0;
    if (evaluator < LINEAR_VALUE) len = (CHECK(r->hi) - CHECK(r->lo));
    if (!load_values(s, curve, evaluator, len, r, value)) return 0;
    if (!r->valid) return 1;
    if (evaluator >= STEP_VALUE) {
        *value = r->a[0];
        return 1;
    }
    if (evaluator >= LINEAR_VALUE) len = (CHECK(r->hi) - CHECK(r->lo));
    return interpolate(r, evaluator, fw, len, value);
}

static inline int emit_segment(Byte *dst, const Segment *original, const Working *r) {
    __m128i head = _mm_castps_si128(_mm_setr_ps(r->lo, r->hi, 0, r->a[0]));
    head = _mm_insert_epi32(head, r->index, 2);
    __m128i values = _mm_castps_si128(_mm_shuffle_ps(r->a, r->a, _MM_SHUFFLE(0, 3, 2, 1)));
    __m128i tail = _mm_loadu_si128((const __m128i *)((const Byte *)original + 16));
    tail = _mm_blend_epi16(values, _mm_insert_epi8(tail, r->valid, 12), 0xc0);
    __m256 record = _mm256_insertf128_ps(_mm256_castps128_ps256(_mm_castsi128_ps(head)),
                                         _mm_castsi128_ps(tail), 1);
    __m256i diff = _mm256_castps_si256(_mm256_xor_ps(record, _mm256_loadu_ps((const float *)original)));
    _mm256_storeu_ps((float *)dst, record);
    return !_mm256_testz_si256(diff, diff);
}

static __attribute__((noinline, flatten)) int evaluate_bone(AnimMem mem, const AnimCurveLib *lib,
        uint64_t anim, uint64_t result, uint64_t cache, float frame, AnimCurvesPlan *restrict plan, unsigned n) {
    const Byte *ptr = mem(anim + 8, 8);
    if (!ptr) return 0;
    uint64_t curves_addr = u64(ptr);
    const Byte *curves = mem(curves_addr, 48 * n);
    if (!curves) return 0;
    const Byte *records = mem(cache, 32 * n);
    if (!records || (curves[16] & 128)) return 0;
    CHECK(frame);

    uint32_t low = UINT32_MAX, high = 0;
    for (unsigned i = 0; i < n; ++i) {
        uint32_t off = u32(curves + 48 * i + 20);
        plan->off[i] = off;
        if (off < low) low = off;
        if (off > high) high = off;
    }
    Lookup s;
    s.mem = mem;
    uint64_t cache_end = cache + 32 * n;
    uint64_t result_start = result + low, result_end = result + high + 4;
    if (result_start < cache_end && cache < result_end) return 0;
    s.first_start = cache < result_start ? cache : result_start;
    if (cache_end < result_end) {
        s.first_end = cache_end;
        s.last_start = result_start;
        s.last_end = result_end;
    } else {
        s.first_end = result_end;
        s.last_start = cache;
        s.last_end = cache_end;
    }
    s.lib = lib;
    memset(s.bases, 0, sizeof(s.bases));
    memset(s.entries, 0, sizeof(s.entries));
    if (overlaps(&s, anim + 46, 1) || overlaps(&s, anim + 8, 8) ||
        overlaps(&s, curves_addr, 48 * n)) return 0;

    __m128i largest = _mm_setzero_si128();
    for (unsigned i = 0; i < n; ++i) {
        const Byte *curve = curves + 48 * i;
        unsigned flags = u16(curve + 16);
        unsigned family = (flags >> 4) & 15;
        if (!(flags & 0x4000) || family > 3) return 0;
        float start = CHECK(f32(curve + 24));
        float end = CHECK(f32(curve + 28));
        float fw = frame, acc = 0;
        int after = frame > end;
        if ((after || frame < start) &&
            !wrap_frame(curve, flags, frame, start, end, after, &fw, &acc)) return 0;
        const Segment *original = (const Segment *)(records + 32 * i);
        Working updated = { original->lo, original->hi, original->index, original->valid,
                            _mm_loadu_ps((const float *)((const Byte *)original + 12)) };
        int current = CHECK(original->hi) > fw && fw >= CHECK(original->lo);
        if (!current && !find_segment(&s, curve, flags, family, fw, start, end, &updated)) return 0;
        int evaluator = LINEAR_VALUE;
        if (family != 2) {
            unsigned table = family == 0 ? CUBIC : family == 1 ? LINEAR : STEP;
            evaluator = dispatch(&s, table, (flags >> 2) & 3);
            if (evaluator < 0) return 0;
        }
        float v;
        if (current && original->valid) {
            memcpy(plan->rec[i], original, 32);
            plan->changed[i] = 0;
            if (evaluator >= STEP_VALUE) {
                v = original->a[0];
            } else {
                float len = (original->hi - original->lo);
                if (!interpolate(&updated, evaluator, fw, len, &v)) return 0;
            }
        } else {
            if (!rebuild(&s, curve, evaluator, fw, &updated, &v)) return 0;
            plan->changed[i] = (Byte)emit_segment(plan->rec[i], original, &updated);
        }
        float output = (v + acc);
        plan->val[i] = output;
        __m128i bits = _mm_castps_si128(_mm_set_ss(output));
        largest = _mm_max_epu32(largest, _mm_and_si128(bits, _mm_set1_epi32(0x7fffffff)));
    }
    if (_mm_cvtsi128_si32(largest) >= 0x7f800000) return 0;
    if (!mem(result_start, result_end - result_start)) return 0;
    plan->n = n;
    return 1;
}

int anim_bone_curves(AnimMem mem, const AnimCurveLib *lib, uint64_t anim, uint64_t result,
                     uint64_t cache, float frame, AnimCurvesPlan *plan) {
    const Byte *count = mem(anim + 46, 1);
    if (!count) return 0;
    unsigned n = *count;
    if (!n) {
        plan->n = 0;
        return 1;
    }
    unsigned before = _mm_getcsr();
    /* DAZ off exposes subnormal arithmetic inputs via DE, even if the
     * guest would flush them. FTZ on detects tiny outputs even when exact.
     * Rejecting either event makes both guest flush modes equivalent. */
    _mm_setcsr(0x9f80);
    int ok = evaluate_bone(mem, lib, anim, result, cache, frame, plan, n);
    unsigned after = _mm_getcsr();
    _mm_setcsr(before);
    return ok && !(after & (_MM_EXCEPT_MASK & ~_MM_EXCEPT_INEXACT));
}

#else
int anim_bone_curves(AnimMem mem, const AnimCurveLib *lib, uint64_t anim, uint64_t result,
                     uint64_t cache, float frame, AnimCurvesPlan *plan) {
    (void)mem;
    (void)lib;
    (void)anim;
    (void)result;
    (void)cache;
    (void)frame;
    (void)plan;
    return 0;
}
#endif
