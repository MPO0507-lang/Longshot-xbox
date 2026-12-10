#include "anim_curves.h"

#if defined(__SSE4_1__) && defined(__FMA__)
#include <immintrin.h>
#include <stddef.h>
#include <string.h>

/* The acceptance decision observes hardware exceptions from this call. */
#pragma clang fp exceptions(strict)

typedef unsigned char Byte;

/* A cache record while it is being renewed: its frames, its key, its
 * valid byte and its four values (record bytes 12 to 27). */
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

/* The declines are rare: the hints keep them off the straight path. */
#define likely(x) __builtin_expect(!!(x), 1)
#define unlikely(x) __builtin_expect(!!(x), 0)

static inline uint32_t magnitude(float x) {
    return u32(&x) & 0x7fffffff;
}

/* Control operands must be finite. During evaluation DAZ is off and
 * MXCSR records fresh exceptions, including subnormal inputs. For products,
 * quotients and fused operations, also exclude an inexact tiny result
 * that rounded up to the smallest normal (tininess before rounding).
 * Sums of binary32 values are exact in the subnormal range. */
#define CHECK(expr)                                                     \
    ({                                                                  \
        float checked_ = (expr);                                        \
        if (unlikely(magnitude(checked_) >= 0x7f800000u)) return 0;     \
        checked_;                                                       \
    })
#define BOUNDARY(expr)                                                  \
    ({                                                                  \
        float rounded_ = (expr);                                        \
        if (unlikely(magnitude(rounded_) == 0x00800000u)) return 0;     \
        rounded_;                                                       \
    })

/* Keep products that round separately from their following addition
 * separate even under -ffp-contract=fast. */
static inline float rounded_product(float x, float y) {
    float z;
    __asm__("vmulss %2, %1, %0" : "=x"(z) : "x"(x), "xm"(y));
    return z;
}

/* The same for a value already in a vector register, and for four lanes. */
static inline __m128 rounded_product_ss(__m128 x, __m128 y) {
    __m128 z;
    __asm__("vmulss %2, %1, %0" : "=x"(z) : "x"(x), "x"(y));
    return z;
}

static inline __m128 rounded_products(__m128 x, __m128 y) {
    __m128 z;
    __asm__("vmulps %2, %1, %0" : "=x"(z) : "x"(x), "x"(y));
    return z;
}

/* CVTTSS2SI returns INT32_MIN on an invalid conversion. That
 * value is also outside the accepted range for a binary32 operand. */
static inline int trunc32(float x) {
    return _mm_cvttss_si32(_mm_set_ss(x));
}

typedef struct {
    AnimMem mem;
    uint64_t first_start, first_end, last_start, last_end;
    const AnimCurveLib *lib;
    uint64_t search_base;
    Byte search[8];
    /* Evaluator IDs plus one by (ctype << 2) | ktype; zero is not read yet. */
    Byte values[16] __attribute__((aligned(16)));
} Lookup;

static inline int overlaps(const Lookup *s, uint64_t addr, uint64_t size) {
    /* Most reads lie above both write ranges. Before the earlier end,
     * either write range can overlap the read. After it, only the range
     * with the later end can overlap. */
    if (likely(addr >= s->last_end)) return 0;
    uint64_t threshold = addr < s->first_end ? s->first_start : s->last_start;
    return threshold < addr + size;
}

static inline const Byte *read_range(const Lookup *s, uint64_t addr, uint64_t size) {
    if (unlikely(overlaps(s, addr, size))) return NULL;
    return s->mem(addr, size);
}

/* A table word or a table entry: eight bytes, usually below everything
 * the call writes, which one compare then settles. */
static inline const Byte *read_word(const Lookup *s, uint64_t addr) {
    if (unlikely(addr + 8 > s->first_start) && overlaps(s, addr, 8)) return NULL;
    return s->mem(addr, 8);
}

/* Dispatch IDs are local to this call. The guest selects both the family
 * and the encoding via the function word in its table. */
enum { FLOAT_KEY, SHORT_KEY, BYTE_KEY };
enum { CUBIC_VALUE = 0, LINEAR_VALUE = 4, STEP_VALUE = 8 };

static __attribute__((noinline)) int redirected(const Byte *words, unsigned count, uint64_t fn) {
    for (unsigned i = 0; i < count; ++i) {
        if (u64(words + 8 * i) == fn) return (int)(i / 3 * 4 + i % 3);
    }
    return -1;
}

/* One search entry, at its first use in a call: only a curve that
 * searches reads the search table. */
static inline __attribute__((always_inline)) int read_search(Lookup *s, unsigned slot) {
    const Byte *lib = (const Byte *)s->lib;
    uint64_t base = s->search_base;
    if (!base) {
        const Byte *p = read_word(s, u64(lib + offsetof(AnimCurveLib, search_table)));
        if (unlikely(!p)) return -1;
        s->search_base = base = u64(p);
    }
    const Byte *entry = read_word(s, base + 16 * slot);
    if (unlikely(!entry)) return -1;
    uint64_t fn = u64(entry);
    const Byte *words = lib + offsetof(AnimCurveLib, search_f32);
    int id = (int)(slot % 3);
    if (fn != u64(words + 8 * id)) {
        id = redirected(words, 3, fn);
        if (unlikely(id < 0)) return -1;
    }
    s->search[slot] = (Byte)(id + 1);
    return id;
}

static inline int search_dispatch(Lookup *s, unsigned slot) {
    int saved = s->search[slot];
    if (saved) return saved - 1;
    return read_search(s, slot);
}

/* The entries of one evaluator table that a bone needs: wanted has a bit
 * for each ktype. family: 0 cubic, 1 linear, 2 step. */
static inline __attribute__((always_inline)) int read_family(Lookup *s, unsigned family, unsigned wanted,
                                                            Byte *saved) {
    const Byte *lib = (const Byte *)s->lib;
    const Byte *p = read_word(s, u64(lib + offsetof(AnimCurveLib, cubic_table) + 8 * family));
    if (unlikely(!p)) return 0;
    uint64_t base = u64(p);
    const Byte *words = lib + offsetof(AnimCurveLib, cubic_f32);
    do {
        unsigned slot = (unsigned)__builtin_ctz(wanted);
        wanted &= wanted - 1;
        const Byte *entry = read_word(s, base + 16 * slot);
        if (unlikely(!entry)) return 0;
        uint64_t fn = u64(entry);
        int id = (int)(4 * family + slot);
        if (slot == 3 || fn != u64(words + 8 * (3 * family + slot))) {
            id = redirected(words, 9, fn);
            if (unlikely(id < 0)) return 0;
        }
        saved[slot] = (Byte)(id + 1);
    } while (wanted);
    return 1;
}

/* Every curve's evaluator is read, whatever its record holds, so all the
 * entries a bone needs are read together: need has a bit for each
 * (ctype << 2) | ktype present. One key a frame (ctype 2) is always the
 * float linear evaluator and reads nothing. */
static inline int read_values(Lookup *s, unsigned need) {
    if (unlikely((need & 0x000f) && !read_family(s, 0, need & 15, s->values))) return 0;
    if (unlikely((need & 0x00f0) && !read_family(s, 1, (need >> 4) & 15, s->values + 4))) return 0;
    if (unlikely((need & 0xf000) && !read_family(s, 2, (need >> 12) & 15, s->values + 12))) return 0;
    return 1;
}

/* One curve's frame outside its span, by itself (a bone of one curve). */
static int wrap_frame(const Byte *curve, unsigned flags, float frame, float start, float end,
                      int after, float *wrapped, float *acc) {
    float len = (end - start);
    float d = after ? (frame - start) : (start - frame);
    float q = BOUNDARY(d / len);
    int p = trunc32(q);
    if (unlikely(p == INT32_MIN)) return 0;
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

static inline __attribute__((always_inline)) int float_search(const Byte *frames, int n, float fw, float end,
                                                             Working *r) {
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
        if (unlikely((unsigned)i > (unsigned)n)) return 0;
        if (FRAME(i) >= fw) {
            if (i > 0) {
                float prev = FRAME(i - 1);
                if (fw >= prev) {
                    if (unlikely(magnitude(r->lo) > 0x7f800000u)) return 0;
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
    float estimate = BOUNDARY(scaled / span);
    int i = trunc32(estimate);
    if (i >= n) {
        segment(r, last, end, (end + 1.0f));
        return 1;
    }
    if (unlikely(i < 0)) return 0;
    if (fw >= FRAME(i)) {
        while (i < last && FRAME(i + 1) <= fw) ++i;
        if (unlikely(i == last)) return 0;
    } else {
        do {
            if (unlikely(i == 0)) return 0;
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

/* narrow is a constant at each call: one copy for i16 frames, one for u8. */
static inline __attribute__((always_inline)) int integer_search(const Byte *frames, int n, const int narrow,
                                                               float fw, float end, Working *r) {
    int last = n - 1;
    float x = narrow ? fw : rounded_product(fw, 32.0f);
    int w = trunc32(__builtin_floorf(x));
    if (unlikely(w == INT32_MIN)) return 0;
    int upper = element(frames, last, narrow);
    if (key_le(upper, w, narrow)) {
        float lo = key_frame(upper, narrow);
        segment(r, last, lo, lo + 1.0f);
        return 1;
    }
    if (r->valid == 1) {
        int i = r->index;
        if (unlikely((unsigned)i > (unsigned)n)) return 0;
        int here = element(frames, i, narrow);
        if (here == w || !key_le(here, w, narrow)) {
            if (i > 0) {
                int prev = element(frames, i - 1, narrow);
                if (key_le(prev, w, narrow)) {
                    if (unlikely(magnitude(r->lo) > 0x7f800000u)) return 0;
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
    if (unlikely(i < 0)) return 0;
    if (key_le(element(frames, i, narrow), w, narrow)) {
        while (i < last && key_le(element(frames, i + 1, narrow), w, narrow)) ++i;
    } else {
        do {
            if (unlikely(!i)) return 0;
            --i;
        } while (!key_le(element(frames, i, narrow), w, narrow));
    }
    segment(r, i, key_frame(element(frames, i, narrow), narrow),
            key_frame(element(frames, i + 1, narrow), narrow));
    return 1;
}

static int find_segment(Lookup *s, const Byte *curve, unsigned flags, unsigned family, float fw,
                        Working *r) {
    if (family == 2) {
        float start = f32(curve + 24);
        float t = (fw - start);
        int j = trunc32(t);
        if (unlikely(j == INT32_MIN)) return 0;
        float lo = (start + (float)j);
        segment(r, j, lo, (lo + 1.0f));
        return 1;
    }
    int encoding = search_dispatch(s, (flags & 3) + 3 * ((flags >> 10) & 1));
    if (unlikely(encoding < 0)) return 0;
    int n = u16(curve + 18);
    const Byte *frames = read_range(s, u64(curve), (uint64_t)(n + 1) << (2 - encoding));
    if (unlikely(!frames || !n)) return 0;
    float end = f32(curve + 28);
    if (encoding == FLOAT_KEY) return float_search(frames, n, fw, end, r);
    if (encoding == BYTE_KEY) return integer_search(frames, n, 1, fw, end, r);
    return integer_search(frames, n, 0, fw, end, r);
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
static inline __attribute__((always_inline)) int cubic_pair(const Byte *keys, const Byte *base,
                                                           const Byte *curve, int i, int encoding, float len,
                                                           Working *r) {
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
    if (unlikely(!_mm_testz_si128(edges, edges))) return 0;
    r->a[0] = g;
    r->a[1] = products[0];
    r->a[2] = __builtin_fmaf(dv, 3.0f, -products[1]);
    r->a[3] = __builtin_fmaf(dv, -2.0f, products[2]);
    r->valid = 1;
    return 1;
}

enum { KEY_TERMINAL = 2 };

/* Fill just the cache fields owned by this evaluator. A terminal cubic
 * or linear key bypasses interpolation and leaves the values invalid.
 * evaluator is a constant at each call, which fixes the key layout. */
static inline __attribute__((always_inline)) int load_values(Lookup *s, const Byte *curve, const int evaluator,
                                                            float len, Working *r, float *terminal) {
    int encoding = evaluator & 3;
    int cubic = evaluator < LINEAR_VALUE;
    int n = u16(curve + 18);
    int i = r->index;
    if (unlikely((unsigned)i >= (unsigned)n)) return 0;
    int head = cubic && encoding != FLOAT_KEY ? 8 : 0;
    size_t bytes = ((size_t)n << (2 - encoding + cubic)) + head;
    const Byte *base = read_range(s, u64(curve + 8), bytes);
    if (unlikely(!base)) return 0;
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
        return KEY_TERMINAL;
    }
    r->a[0] = g;
    r->valid = 1;
    if (evaluator >= STEP_VALUE) return 1;
    float next = VALUE(pos + 1);
    r->a[1] = (next - g);
    return 1;
#undef VALUE
}

/* The record after the call, in two halves, and whether any byte changed. */
static inline int emit_segment(Byte *dst, const Byte *original, const Working *r) {
    __m128i head = _mm_castps_si128(_mm_setr_ps(r->lo, r->hi, 0, r->a[0]));
    head = _mm_insert_epi32(head, r->index, 2);
    __m128i values = _mm_castps_si128(_mm_shuffle_ps(r->a, r->a, _MM_SHUFFLE(0, 3, 2, 1)));
    __m128i tail = _mm_loadu_si128((const __m128i *)(original + 16));
    tail = _mm_blend_epi16(values, _mm_insert_epi8(tail, r->valid, 12), 0xc0);
    __m128i diff = _mm_or_si128(_mm_xor_si128(head, _mm_loadu_si128((const __m128i *)original)),
                                _mm_xor_si128(tail, _mm_loadu_si128((const __m128i *)(original + 16))));
    _mm_storeu_si128((__m128i *)dst, head);
    _mm_storeu_si128((__m128i *)(dst + 16), tail);
    return !_mm_testz_si128(diff, diff);
}

/* The value of a cubic or linear segment at the frame. */
static inline __attribute__((always_inline)) int segment_value(__m128 a, __m128 fw, __m128 lo, __m128 hi,
                                                              const int linear, __m128i *edges, __m128 *v) {
    __m128 distance = _mm_sub_ss(fw, lo);
    __m128 len = _mm_sub_ss(hi, lo);
    if (linear) {
        float numerator = BOUNDARY(_mm_cvtss_f32(rounded_product_ss(_mm_movehdup_ps(a), distance)));
        float advance = BOUNDARY(numerator / _mm_cvtss_f32(len));
        *v = _mm_add_ss(a, _mm_set_ss(advance));
    } else {
        __m128 t = _mm_div_ss(distance, len);
        __m128 cb = _mm_fmadd_ps(_mm_movehdup_ps(a), _mm_shuffle_ps(t, t, 0), _mm_moveldup_ps(a));
        __m128 tb = rounded_product_ss(t, _mm_movehl_ps(cb, cb));
        *v = _mm_fmadd_ss(tb, t, cb);
        /* t, t * B, C and B together, then the value. */
        __m128 steps = _mm_shuffle_ps(_mm_unpacklo_ps(t, tb), cb, _MM_SHUFFLE(2, 0, 1, 0));
        *edges = _mm_or_si128(*edges, _mm_or_si128(boundary_lanes(steps),
                                                   boundary_lanes(_mm_move_ss(steps, *v))));
    }
    return 1;
}

/* A record that is not both current and valid, after any search: its keys
 * loaded by this evaluator, the record written, and its value. */
static inline __attribute__((always_inline)) int renew_values(
        Lookup *s, const Byte *curve, const int evaluator, const Byte *original, Working *r, __m128 fw,
        Byte *rec, Byte *changed, __m128i *edges, __m128 *v) {
    float len = 0.0f;
    if (evaluator < LINEAR_VALUE) len = r->hi - r->lo;
    float terminal;
    int loaded = load_values(s, curve, evaluator, len, r, &terminal);
    if (unlikely(!loaded)) return 0;
    *changed = (Byte)emit_segment(rec, original, r);
    *v = r->a;
    if (loaded == KEY_TERMINAL) {
        *v = _mm_set_ss(terminal);
        return 1;
    }
    if (evaluator >= STEP_VALUE) return 1;
    return segment_value(r->a, fw, _mm_set_ss(r->lo), _mm_set_ss(r->hi), evaluator >= LINEAR_VALUE, edges, v);
}

typedef struct {
    __m128i edges;         /* a tiny result may have rounded up to the smallest normal */
    __m128i refused;       /* flag words, bit 14 inverted */
    __m128i least;         /* the smallest period count */
    __m128i lows, highs;   /* result offsets */
} WrapSums;

/* The wrapped frames and per-period values of four curves, without
 * branches. A mode's unused operations run on exact zeros and ones, so
 * they raise nothing. Returns the four result offsets. */
static inline __attribute__((always_inline)) __m128i wrap_group(
        const Byte *c0, const Byte *c1, const Byte *c2, const Byte *c3, __m128 FRAME, WrapSums *sums,
        float *wrapped, float *gained, uint32_t *words) {
    const __m128 ONE = _mm_set1_ps(1.0f);
    __m128 x0 = _mm_loadu_ps((const float *)(c0 + 16)), x1 = _mm_loadu_ps((const float *)(c1 + 16));
    __m128 x2 = _mm_loadu_ps((const float *)(c2 + 16)), x3 = _mm_loadu_ps((const float *)(c3 + 16));
    __m128 l01 = _mm_unpacklo_ps(x0, x1), h01 = _mm_unpackhi_ps(x0, x1);
    __m128 l23 = _mm_unpacklo_ps(x2, x3), h23 = _mm_unpackhi_ps(x2, x3);
    __m128i word = _mm_castps_si128(_mm_movelh_ps(l01, l23));
    __m128i off = _mm_castps_si128(_mm_movehl_ps(l23, l01));
    __m128 start = _mm_movelh_ps(h01, h23);
    __m128 end = _mm_movehl_ps(h23, h01);
    __m128 delta = _mm_movelh_ps(
        _mm_unpacklo_ps(_mm_load_ss((const float *)(c0 + 44)), _mm_load_ss((const float *)(c1 + 44))),
        _mm_unpacklo_ps(_mm_load_ss((const float *)(c2 + 44)), _mm_load_ss((const float *)(c3 + 44))));
    _mm_storeu_si128((__m128i *)words, word);
    sums->refused = _mm_or_si128(sums->refused, _mm_xor_si128(word, _mm_set1_epi32(0x4000)));
    sums->lows = _mm_min_epu32(sums->lows, off);
    sums->highs = _mm_max_epu32(sums->highs, off);
    /* Ordered comparisons signal invalid for NaNs. Infinite bounds
     * compare directly, with subsequent arithmetic checked as usual. */
    __m128 after = _mm_cmp_ps(end, FRAME, _CMP_LT_OS);
    __m128 outside = _mm_cmp_ps(FRAME, start, _CMP_LT_OS);
    __m128 before = _mm_andnot_ps(after, outside);
    outside = _mm_or_ps(outside, after);
    __m128i mode = _mm_castps_si128(_mm_blendv_ps(_mm_castsi128_ps(_mm_srli_epi32(word, 8)),
                                                  _mm_castsi128_ps(_mm_srli_epi32(word, 12)), after));
    mode = _mm_and_si128(mode, _mm_set1_epi32(3));
    __m128 mirror = _mm_castsi128_ps(_mm_cmpeq_epi32(mode, _mm_set1_epi32(2)));
    __m128 relative = _mm_castsi128_ps(_mm_cmpeq_epi32(mode, _mm_set1_epi32(3)));
    __m128 moves = _mm_andnot_ps(_mm_castsi128_ps(_mm_cmpeq_epi32(mode, _mm_setzero_si128())), outside);
    start = _mm_blendv_ps(FRAME, start, outside);
    end = _mm_blendv_ps(FRAME, end, outside);
    __m128 d = _mm_xor_ps(_mm_sub_ps(FRAME, start),
                          _mm_and_ps(before, _mm_castsi128_ps(_mm_set1_epi32(INT32_MIN))));
    __m128 len = _mm_or_ps(_mm_sub_ps(end, start), _mm_andnot_ps(outside, ONE));
    __m128 q = _mm_div_ps(d, len);
    sums->edges = _mm_or_si128(sums->edges, boundary_lanes(q));
    __m128i p = _mm_cvttps_epi32(q);
    sums->least = _mm_min_epi32(sums->least, p);
    /* The period count as a float: the truncation is the conversion's
     * value whenever the conversion is in range. An integer factor
     * preserves the binary32 subnormal quantum: tiny exact results
     * cannot round up to the smallest normal. */
    __m128 rem = _mm_fnmadd_ps(len, _mm_round_ps(q, _MM_FROUND_TO_ZERO | _MM_FROUND_NO_EXC), d);
    __m128 forward = _mm_add_ps(start, _mm_and_ps(rem, _mm_and_ps(moves, _mm_or_ps(mirror, after))));
    __m128 backward = _mm_sub_ps(end, _mm_and_ps(rem, _mm_and_ps(moves, _mm_or_ps(mirror, before))));
    __m128 odd = _mm_blendv_ps(before, _mm_castsi128_ps(_mm_slli_epi32(p, 31)), mirror);
    __m128 fw = _mm_blendv_ps(_mm_blendv_ps(start, end, after), _mm_blendv_ps(forward, backward, odd), moves);
    _mm_storeu_ps(wrapped, fw);
    __m128 k = _mm_cvtepi32_ps(_mm_xor_si128(p, _mm_castps_si128(before)));
    __m128 gain = rounded_products(_mm_and_ps(delta, _mm_and_ps(relative, outside)), k);
    _mm_storeu_ps(gained, _mm_add_ps(gain, _mm_setzero_ps()));
    return off;
}

/* A bone of n curves, n at least one, with MXCSR set for the call. */
static inline __attribute__((always_inline, flatten)) int evaluate_bone(
        AnimMem mem, const AnimCurveLib *lib, uint64_t anim, uint64_t result, uint64_t cache, float frame,
        AnimCurvesPlan *restrict plan, unsigned n) {
    const Byte *ptr = mem(anim + 8, 8);
    if (unlikely(!ptr)) return 0;
    uint64_t curves_addr = u64(ptr);
    const Byte *curves = mem(curves_addr, 48 * n);
    if (unlikely(!curves)) return 0;
    const Byte *records = mem(cache, 32 * n);
    if (unlikely(!records || (curves[16] & 128))) return 0;
    CHECK(frame);

    /* Every curve's wrapped frame and per-period value first: four curves
     * at a time, a last group of fewer than four repeating its last curve. */
    float wrapped[256], gained[256];
    uint32_t words[256];
    __m128i edges = _mm_setzero_si128();
    uint32_t low, high;
    if (n == 1) {
        /* One curve: its own wrap alone. */
        unsigned flags = u16(curves + 16);
        if (unlikely((flags ^ 0x4000) & 0x40c0)) return 0;
        words[0] = flags;
        low = high = u32(curves + 20);
        plan->off[0] = low;
        float start = f32(curves + 24), end = f32(curves + 28);
        float fw = frame, acc = 0;
        int after = frame > end;
        if ((after || frame < start) &&
            unlikely(!wrap_frame(curves, flags, frame, start, end, after, &fw, &acc))) return 0;
        wrapped[0] = fw;
        gained[0] = acc;
    } else {
        const __m128 FRAME = _mm_set1_ps(frame);
        WrapSums wraps = { _mm_setzero_si128(), _mm_setzero_si128(), _mm_setzero_si128(),
                           _mm_set1_epi32(-1), _mm_setzero_si128() };
        unsigned full = n & ~3u, spare = n & 3;
        for (unsigned i = 0; i < full; i += 4) {
            const Byte *c = curves + 48 * i;
            __m128i off = wrap_group(c, c + 48, c + 96, c + 144, FRAME, &wraps, wrapped + i, gained + i,
                                     words + i);
            _mm_storeu_si128((__m128i *)(plan->off + i), off);
        }
        if (spare) {
            const Byte *c = curves + 48 * full;
            const Byte *c1 = c + (spare > 1 ? 48 : 0), *c2 = c + (spare > 2 ? 96 : spare > 1 ? 48 : 0);
            __m128i off = wrap_group(c, c1, c2, c2, FRAME, &wraps, wrapped + full, gained + full,
                                     words + full);
            plan->off[full] = (uint32_t)_mm_cvtsi128_si32(off);
            if (spare > 1) plan->off[full + 1] = (uint32_t)_mm_extract_epi32(off, 1);
            if (spare > 2) plan->off[full + 2] = (uint32_t)_mm_extract_epi32(off, 2);
        }
        /* Bit 14 set and ctype at most 3 in every curve; no conversion at INT32_MIN. */
        __m128i refused = _mm_or_si128(_mm_and_si128(wraps.refused, _mm_set1_epi32(0x40c0)),
                                       _mm_cmpeq_epi32(wraps.least, _mm_set1_epi32(INT32_MIN)));
        if (unlikely(!_mm_testz_si128(refused, refused))) return 0;
        __m128i lows = _mm_min_epu32(wraps.lows, _mm_shuffle_epi32(wraps.lows, _MM_SHUFFLE(1, 0, 3, 2)));
        lows = _mm_min_epu32(lows, _mm_shuffle_epi32(lows, _MM_SHUFFLE(2, 3, 0, 1)));
        __m128i highs = _mm_max_epu32(wraps.highs, _mm_shuffle_epi32(wraps.highs, _MM_SHUFFLE(1, 0, 3, 2)));
        highs = _mm_max_epu32(highs, _mm_shuffle_epi32(highs, _MM_SHUFFLE(2, 3, 0, 1)));
        low = (uint32_t)_mm_cvtsi128_si32(lows);
        high = (uint32_t)_mm_cvtsi128_si32(highs);
        edges = wraps.edges;
    }

    Lookup s;
    s.mem = mem;
    uint64_t cache_end = cache + 32 * n;
    uint64_t result_start = result + low, result_end = result + high + 4;
    if (unlikely(result_start < cache_end && cache < result_end)) return 0;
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
    s.search_base = 0;
    memset(s.search, 0, sizeof(s.search));
    _mm_store_si128((__m128i *)s.values, _mm_setr_epi32(0, 0, 0x01010101 * (LINEAR_VALUE + 1), 0));
    if (unlikely(overlaps(&s, anim + 46, 1) || overlaps(&s, anim + 8, 8) ||
                 overlaps(&s, curves_addr, 48 * n))) return 0;
    /* A bit for each (ctype << 2) | ktype among the curves; a few scalar
     * steps a curve are all this needs. */
    unsigned need = 0;
#pragma clang loop vectorize(disable)
    for (unsigned i = 0; i < n; ++i) need |= 1u << ((words[i] >> 2) & 15);
    if (unlikely(!read_values(&s, need))) return 0;

    /* Each curve: a record that is current and valid gives its value at
     * once; any other is renewed first. */
    __m128i largest = _mm_setzero_si128();
    const Byte *curve = curves, *original = records;
    Byte *rec = plan->rec[0];
    for (unsigned i = 0; i < n; ++i, curve += 48, original += 32, rec += 32) {
        unsigned flags = u16(curve + 16);
        __m128 fw = _mm_load_ss(&wrapped[i]);
        __m128 lo = _mm_load_ss((const float *)original);
        __m128 hi = _mm_load_ss((const float *)(original + 4));
        __m128 a = _mm_loadu_ps((const float *)(original + 12));
        /* The lower bound is compared only under a passing upper bound. */
        int current = _mm_comigt_ss(hi, fw) && _mm_comige_ss(fw, lo);
        int evaluator = s.values[(flags >> 2) & 15] - 1;
        __m128 v;
        if (current && original[28]) {
            _mm_storeu_ps((float *)rec, _mm_loadu_ps((const float *)original));
            _mm_storeu_ps((float *)rec + 4, _mm_loadu_ps((const float *)original + 4));
            plan->changed[i] = 0;
            v = a;
            if (evaluator < STEP_VALUE &&
                unlikely(!segment_value(a, fw, lo, hi, evaluator >= LINEAR_VALUE, &edges, &v))) return 0;
        } else {
            Working updated = { _mm_cvtss_f32(lo), _mm_cvtss_f32(hi), (int32_t)u32(original + 8),
                                original[28], a };
            if (!current &&
                unlikely(!find_segment(&s, curve, flags, (flags >> 4) & 3, _mm_cvtss_f32(fw), &updated)))
                return 0;
            int renewed;
            /* One copy for each evaluator: its key layout and its formula are then fixed. */
            switch (evaluator) {
#define RENEW(id)                                                                                  \
    case id:                                                                                       \
        renewed = renew_values(&s, curve, id, original, &updated, fw, rec, &plan->changed[i],      \
                               &edges, &v);                                                        \
        break;
                RENEW(0) RENEW(1) RENEW(2) RENEW(4) RENEW(5) RENEW(6) RENEW(8) RENEW(9) RENEW(10)
#undef RENEW
                default: return 0;
            }
            if (unlikely(!renewed)) return 0;
        }
        __m128 output = _mm_add_ss(v, _mm_load_ss(&gained[i]));
        _mm_store_ss(&plan->val[i], output);
        largest = _mm_max_epu32(largest, _mm_and_si128(_mm_castps_si128(output),
                                                       _mm_setr_epi32(0x7fffffff, 0, 0, 0)));
    }
    if (unlikely(_mm_cvtsi128_si32(largest) >= 0x7f800000)) return 0;
    if (unlikely(!_mm_testz_si128(edges, edges))) return 0;
    if (unlikely(!mem(result_start, result_end - result_start))) return 0;
    plan->n = n;
    return 1;
}

__attribute__((flatten))
int anim_bone_curves(AnimMem mem, const AnimCurveLib *lib, uint64_t anim, uint64_t result,
                     uint64_t cache, float frame, AnimCurvesPlan *plan) {
    /* Nothing here uses the upper halves of the vector registers. A
     * caller can leave them set, which slows unprefixed SSE code such as
     * mem may be: clear them once. */
    _mm256_zeroupper();
    const Byte *count = mem(anim + 46, 1);
    if (unlikely(!count)) return 0;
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
