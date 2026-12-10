#include "anim_world.h"
#include <immintrin.h>
#include <string.h>

#ifdef __FAST_MATH__
#error anim_world requires round-to-nearest arithmetic without reassociation
#endif

static int decline(int *why, int reason)
{
    *why = reason;
    return 0;
}

typedef struct {
    uint64_t at, bytes, bones, local, world;
    const uint8_t *original;
} Layout;

static int overlaps(uint64_t a, uint64_t n, uint64_t at, uint64_t bytes)
{
    return a - (at - (n - 1)) < bytes + n - 1;
}

static uint32_t word(const void *ptr)
{
    uint32_t value;
    memcpy(&value, ptr, sizeof(value));
    return value;
}

static int read_address(AnimWorldRange resolve, uint64_t a, uint64_t *value)
{
    const void *ptr = resolve(a, sizeof(*value));
    if (!ptr)
        return 0;
    memcpy(value, ptr, sizeof(*value));
    return 1;
}

static __m128 load4(const void *ptr)
{
    return _mm_loadu_ps((const float *)ptr);
}

#define SPLAT(v, k) _mm_shuffle_ps(v, v, _MM_SHUFFLE(k,k,k,k))

/* A binary32 product fits exactly in binary64. FastTwoSum recovers the
   residual of adding c, including when the addend is much smaller. */
static inline double residual(double p, double c, double sum)
{
    return __builtin_fabs(p) >= __builtin_fabs(c) ? c - (sum - p) : p - (sum - c);
}

static int at_boundary(float x, float y, float c)
{
    double p = (double)x * (double)y;
    double hi = p + (double)c;
    double magnitude = __builtin_fabs(hi);
    const double normal = 0x1p-126, midpoint = 0x1p-126 - 0x1p-150;
    if (!(magnitude >= midpoint && magnitude <= normal))
        return 0;
    double lo = residual(p, c, hi);
    if (hi < 0)
        lo = -lo;
    return (magnitude > midpoint || lo >= 0) && (magnitude < normal || lo < 0);
}

#ifndef __FMA__
/* Rounding an inexact double sum to odd preserves which side of a
   binary32 midpoint contains the exact fused result. */
static float soft_fused(float x, float y, float c)
{
    double p = (double)x * (double)y;
    double sum = p + (double)c;
    uint64_t bits;
    memcpy(&bits, &sum, sizeof(bits));
    if (!(bits & 1) && __builtin_isfinite(sum)) {
        double lo = residual(p, c, sum);
        if (lo != 0) {
            if ((lo > 0) == (sum > 0))
                ++bits;
            else
                --bits;
            memcpy(&sum, &bits, sizeof(sum));
        }
    }
    return (float)sum;
}
#endif

static inline __m128 fused4(__m128 x, __m128 y, __m128 c)
{
#ifdef __FMA__
    return _mm_fmadd_ps(x, y, c);
#else
    __m128 result;
    for (unsigned i = 0; i < 4; ++i)
        result[i] = soft_fused(x[i], y[i], c[i]);
    return result;
#endif
}

typedef struct {
    int fz, narrow;
} Audit;

static void check_boundary(Audit *s, __m128 result, __m128 a, __m128 b, __m128 c)
{
    if (!s->fz)
        return;
    __m128 mag = _mm_castsi128_ps(_mm_set1_epi32(0x7fffffff));
    __m128 tiny = _mm_cmple_ps(_mm_and_ps(result, mag), _mm_set1_ps(0x1p-126f));
    __m128 aa = _mm_and_ps(a, mag), bb = _mm_and_ps(b, mag);
    __m128 small = _mm_min_ps(aa, bb);
    tiny = _mm_and_ps(tiny, _mm_cmplt_ps(small, _mm_set1_ps(0x1p-38f)));
    tiny = _mm_and_ps(tiny, _mm_cmpgt_ps(small, _mm_setzero_ps()));
    unsigned mask = (unsigned)_mm_movemask_ps(tiny);
    while (mask) {
        unsigned i = (unsigned)__builtin_ctz(mask);
        s->narrow |= at_boundary(a[i], b[i], c[i]);
        mask &= mask - 1;
    }
}

static inline __m128 product(Audit *s, __m128 a, __m128 b)
{
    __m128 v = _mm_mul_ps(a, b);
    check_boundary(s, v, a, b, _mm_setzero_ps());
    return v;
}

static inline __m128 chain(Audit *s, __m128 x, __m128 y, __m128 z, __m128 row)
{
    __m128 a = product(s, x, SPLAT(row, 0));
    __m128 b = fused4(y, SPLAT(row, 1), a);
    check_boundary(s, b, y, SPLAT(row, 1), a);
    __m128 c = fused4(z, SPLAT(row, 2), b);
    check_boundary(s, c, z, SPLAT(row, 2), b);
    return c;
}

static int has_nan(__m128 v)
{
    return _mm_movemask_ps(_mm_cmpunord_ps(v, v));
}

static const uint8_t *field(const AnimWorldCall *call, const Layout *m,
                            uint64_t at, unsigned bytes, int *reason)
{
    const uint8_t *ptr = call->range(at, bytes);
    if (!ptr)
        *reason = ANIM_WORLD_RANGE;
    else if (overlaps(at, bytes, m->at, m->bytes))
        *reason = ANIM_WORLD_ALIAS;
    return ptr;
}

static int audited(const AnimWorldCall *call, const Layout *m, AnimWorldOut *o)
{
    uint64_t start = (uint32_t)call->first;
    uint64_t bone = m->bones + start * ANIM_BONE_BYTES + ANIM_BONE_PARENT;
    uint64_t local = m->local + start * ANIM_LOCAL_BYTES;
    unsigned count = (unsigned)(call->end - call->first);
    Audit s = {call->fz, 0};
    for (unsigned i = 0; i < count; ++i, bone += ANIM_BONE_BYTES, local += ANIM_LOCAL_BYTES) {
        int reason = ANIM_WORLD_DONE;
        const void *pi = field(call, m, bone, 2, &reason);
        const void *fi = field(call, m, local, 4, &reason);
        if (reason)
            return reason;
        uint16_t p;
        memcpy(&p, pi, 2);
        uint32_t flags = word(fi);
        unsigned slot = (unsigned)p - (unsigned)start;
        const uint8_t *parent;
        if (slot < i)
            parent = o->data + 64 * slot;
        else if (slot < count)
            parent = m->original + 64 * slot;
        else
            parent = call->range(m->world + 64ull * p, 64);
        if (!parent)
            return ANIM_WORLD_RANGE;
        int rotate = (flags & ANIM_FLAG_IDENTITY) != ANIM_FLAG_IDENTITY;
        int scaled = (flags & ANIM_FLAG_UNIT_SCALE) != ANIM_FLAG_UNIT_SCALE;
        const uint8_t *ps_ptr = NULL, *scale = NULL, *rows[4];
        if (flags & ANIM_FLAG_COMPENSATE) {
            uint64_t pl = m->local + (uint64_t)p * ANIM_LOCAL_BYTES;
            const void *pf = field(call, m, pl, 4, &reason);
            if (reason)
                return reason;
            if ((word(pf) & ANIM_FLAG_UNIT_SCALE) != ANIM_FLAG_UNIT_SCALE)
                ps_ptr = field(call, m, pl + ANIM_LOCAL_SCALE, 16, &reason);
        }
        if (scaled)
            scale = field(call, m, local + ANIM_LOCAL_SCALE, 16, &reason);
        if (rotate)
            for (unsigned k = 0; k < 4; ++k)
                rows[k] = field(call, m, local + ANIM_LOCAL_ROWS + k * 16, 16, &reason);
        if (reason)
            return reason;

        __m128 x = load4(parent), y = load4(parent + 16);
        __m128 z = load4(parent + 32), w = load4(parent + 48);
        __m128 t = rotate ? load4(rows[3]) : _mm_setzero_ps();
        if (ps_ptr) {
            __m128 ps = load4(ps_ptr);
            ps = _mm_shuffle_ps(ps, ps, _MM_SHUFFLE(0,2,1,0));
            __m128 q = _mm_div_ps(_mm_set1_ps(1), ps);
            x = product(&s, x, SPLAT(q, 0));
            y = product(&s, y, SPLAT(q, 1));
            z = product(&s, z, SPLAT(q, 2));
            if (rotate) {
                t = _mm_shuffle_ps(t, t, _MM_SHUFFLE(0,2,1,0));
                t = product(&s, t, ps);
            }
        }
        if (rotate) {
            __m128 a = chain(&s, x, y, z, load4(rows[0]));
            __m128 b = chain(&s, x, y, z, load4(rows[1]));
            __m128 c = chain(&s, x, y, z, load4(rows[2]));
            __m128 d = chain(&s, x, y, z, t);
            w = ps_ptr ? _mm_add_ps(w, d) : _mm_add_ps(d, w);
            x = a;
            y = b;
            z = c;
        }
        if (scaled) {
            __m128 sc = load4(scale);
            x = product(&s, x, SPLAT(sc, 0));
            y = product(&s, y, SPLAT(sc, 1));
            z = product(&s, z, SPLAT(sc, 2));
        }
        if (s.narrow)
            return ANIM_WORLD_NARROW;
        if ((rotate || scaled || ps_ptr) && (has_nan(x) || has_nan(y) || has_nan(z)))
            return ANIM_WORLD_NAN;
        if (rotate && has_nan(w))
            return ANIM_WORLD_NAN;
        uint8_t *dst = o->data + 64 * i;
        _mm_storeu_ps((float *)dst, x);
        _mm_storeu_ps((float *)(dst + 16), y);
        _mm_storeu_ps((float *)(dst + 32), z);
        _mm_storeu_ps((float *)(dst + 48), w);
    }
    return ANIM_WORLD_DONE;
}

#if defined(__AVX2__) && defined(__FMA__) && defined(__SSE4_1__)
typedef struct {
    uintptr_t local, world;
    uint16_t parents[ANIM_WORLD_MAX + 16];
    uint8_t ops[ANIM_WORLD_MAX + 16];
    /* Each entry packs operation bits and the parent's byte offset.
       Bit 30 selects completed output. Bit 31 selects the rotation rows. */
    uint32_t entries[ANIM_WORLD_MAX + 8];
} Plan;

static inline int is_scaled(uint32_t flags)
{
    return (flags & ANIM_FLAG_UNIT_SCALE) != ANIM_FLAG_UNIT_SCALE;
}

enum { RETRY_FIELDS = -1 };

static int check_parent(AnimWorldRange range, const Layout *m, const Plan *plan,
                        unsigned p, int check_world, int check_local)
{
    if (check_world) {
        const char *matrix = range(m->world + 64ull * p, 64);
        if (!matrix || matrix != (const char *)(plan->world + 64ull * p))
            return RETRY_FIELDS;
        _mm_prefetch(matrix, _MM_HINT_T0);
        _mm_prefetch(matrix + 63, _MM_HINT_T0);
    }
    if (check_local) {
        uint64_t pl = m->local + (uint64_t)p * ANIM_LOCAL_BYTES;
        const uint8_t *l = (const uint8_t *)(plan->local + (uint64_t)p * ANIM_LOCAL_BYTES);
        if (!l || range(pl, 4) != l || overlaps(pl, 4, m->at, m->bytes))
            return RETRY_FIELDS;
        if (is_scaled(word(l))) {
            if (range(pl + ANIM_LOCAL_SCALE, 16) != l + ANIM_LOCAL_SCALE ||
                overlaps(pl + ANIM_LOCAL_SCALE, 16, m->at, m->bytes))
                return RETRY_FIELDS;
        }
    }
    return ANIM_WORLD_DONE;
}

static inline unsigned mask16(__m256i v)
{
    __m128i bytes = _mm_packs_epi16(_mm256_castsi256_si128(v), _mm256_extracti128_si256(v, 1));
    return (unsigned)_mm_movemask_epi8(bytes);
}

static int prepare(const AnimWorldCall *call, const Layout *m, Plan *plan, unsigned count)
{
    if (call->end > 65536)
        return RETRY_FIELDS;
    unsigned first = (unsigned)call->first;
    AnimWorldRange range = call->range;
    uint64_t local = m->local + (uint64_t)first * ANIM_LOCAL_BYTES;
    uint64_t bone = m->bones + (uint64_t)first * ANIM_BONE_BYTES + ANIM_BONE_PARENT;
    if (overlaps(local, count * ANIM_LOCAL_BYTES, m->at, m->bytes) ||
        overlaps(bone, (count - 1) * ANIM_BONE_BYTES + 2, m->at, m->bytes))
        return RETRY_FIELDS;
    const void *initial = range(local, 4);
    if (!initial)
        return ANIM_WORLD_RANGE;
    uintptr_t l = (uintptr_t)initial;
    plan->local = l - (uint64_t)first * ANIM_LOCAL_BYTES;
    plan->world = (uintptr_t)m->original - (uint64_t)first * 64;
#ifdef __clang__
#pragma clang loop unroll_count(4)
#endif
    for (unsigned i = 0; i < count; ++i, bone += ANIM_BONE_BYTES) {
        const void *field = range(bone, 2);
        if (!field)
            return ANIM_WORLD_RANGE;
        uint16_t p;
        memcpy(&p, field, 2);
        plan->parents[i] = p;
    }

    /* Indexed by COMPENSATE followed by the two pairs of local flag bits.
       Low byte gives the contiguous tail in bytes, high byte the operations. */
#define SHAPE(op) (((op) << 8) | (((op) & 4) ? 64 + 16 * ((op) & 1) : 0))
#define ROTATING SHAPE(5),SHAPE(7),SHAPE(5),SHAPE(7),SHAPE(5),SHAPE(7),SHAPE(4),SHAPE(6)
    static const uint16_t shapes[32] = {
        ROTATING, ROTATING, ROTATING,
        SHAPE(1),SHAPE(3),SHAPE(1),SHAPE(3),SHAPE(1),SHAPE(3),SHAPE(0),SHAPE(2)
    };
#undef ROTATING
#undef SHAPE
#ifdef __clang__
#pragma clang loop unroll_count(4)
#endif
    for (unsigned i = 0; i + 1 < count; ++i, local += ANIM_LOCAL_BYTES, l += ANIM_LOCAL_BYTES) {
        unsigned shape = shapes[(word((const void *)l) >> 23) & 31];
        unsigned tail = shape & 255, start = ANIM_LOCAL_BYTES - tail;
        plan->ops[i] = (uint8_t)(shape >> 8);
        const char *v = range(local + start, tail + 4);
        if (v != (const char *)(l + start))
            return RETRY_FIELDS;
        _mm_prefetch(v, _MM_HINT_T0);
    }
    unsigned shape = shapes[(word((const void *)l) >> 23) & 31];
    unsigned tail = shape & 255, start = ANIM_LOCAL_BYTES - tail;
    plan->ops[count - 1] = (uint8_t)(shape >> 8);
    if (tail && range(local + start, tail) != (const void *)(l + start))
        return RETRY_FIELDS;
    _mm256_storeu_si256((__m256i *)(plan->parents + count), _mm256_setzero_si256());
    _mm_storeu_si128((__m128i *)(plan->ops + count), _mm_setzero_si128());
    unsigned root_use = 0, last_world = UINT32_MAX, last_scale = UINT32_MAX;
    unsigned previous = (uint16_t)(first - 1);
    __m256i root = _mm256_set1_epi16((short)previous);
    for (unsigned base = 0; base < count; base += 64) {
        uint64_t extra = 0, mask = 0;
        unsigned length = count - base < 64 ? count - base : 64;
        for (unsigned shift = 0; shift < length; shift += 16) {
            unsigned i = base + shift;
            __m256i p = _mm256_loadu_si256((const __m256i *)(plan->parents + i));
            __m128i op = _mm_loadu_si128((const __m128i *)(plan->ops + i));
            unsigned valid = 65535u >> ((i + 16 > count) ? i + 16 - count : 0);
            unsigned roots = valid & mask16(_mm256_cmpeq_epi16(root, p));
            unsigned comp = (unsigned)_mm_movemask_epi8(_mm_slli_epi16(op, 6));
            root_use |= (roots != 0) | (2u * ((comp & roots) != 0));
            __m128i both = _mm_and_si128(op, _mm_set1_epi8(5));
            extra |= (uint64_t)(unsigned)_mm_movemask_epi8(_mm_cmpeq_epi8(both, _mm_set1_epi8(1))) << shift;
            __m256i delta = _mm256_sub_epi16(p, root);
            __m256i excess = _mm256_subs_epu16(delta, _mm256_set1_epi16((short)count));
            mask |= (uint64_t)(valid & ~mask16(_mm256_cmpeq_epi16(excess, _mm256_setzero_si256()))) << shift;
        }
        while (extra) {
            unsigned k = base + (unsigned)__builtin_ctzll(extra);
            uint64_t off = ((uint64_t)first + k) * ANIM_LOCAL_BYTES + ANIM_LOCAL_SCALE;
            if (range(m->local + off, 16) != (void *)(plan->local + off))
                return RETRY_FIELDS;
            extra &= extra - 1;
        }
        while (mask) {
            unsigned k = base + (unsigned)__builtin_ctzll(mask);
            unsigned index = plan->parents[k];
            int needed = (plan->ops[k] & 2) && index != last_scale;
            if (check_parent(range, m, plan, index, index != last_world, needed))
                return RETRY_FIELDS;
            last_world = index;
            if (needed)
                last_scale = index;
            mask &= mask - 1;
        }
    }
    if (root_use && check_parent(range, m, plan, previous, 1, root_use & 2))
        return RETRY_FIELDS;
    for (unsigned i = 0; i < count; i += 8) {
        __m256i p = _mm256_cvtepu16_epi32(_mm_loadu_si128((const __m128i *)(plan->parents + i)));
        __m256i op = _mm256_cvtepu8_epi32(_mm_loadl_epi64((const __m128i *)(plan->ops + i)));
        __m256i mask = _mm256_srai_epi32(_mm256_slli_epi32(op, 30), 31);
        __m256i offset = _mm256_mullo_epi32(p, _mm256_set1_epi32(ANIM_LOCAL_BYTES));
        __m256i unit = _mm256_set1_epi32(ANIM_FLAG_UNIT_SCALE);
        __m256i pf = _mm256_mask_i32gather_epi32(unit, (const int *)plan->local, offset, mask, 1);
        __m256i unscaled = _mm256_cmpeq_epi32(_mm256_and_si256(pf, unit), unit);
        op = _mm256_andnot_si256(_mm256_and_si256(unscaled, _mm256_set1_epi32(2)), op);
        __m256i slot = _mm256_sub_epi32(p, _mm256_set1_epi32(first));
        __m256i iota = _mm256_add_epi32(_mm256_set1_epi32(i), _mm256_setr_epi32(0, 1, 2, 3, 4, 5, 6, 7));
        __m256i earlier = _mm256_andnot_si256(_mm256_srai_epi32(slot, 31), _mm256_cmpgt_epi32(iota, slot));
        __m256i entry = _mm256_or_si256(_mm256_slli_epi32(p, 6), op);
        entry = _mm256_or_si256(entry, _mm256_and_si256(earlier, _mm256_set1_epi32(1 << 30)));
        entry = _mm256_or_si256(entry, _mm256_slli_epi32(_mm256_and_si256(op, _mm256_set1_epi32(4)), 29));
        _mm256_storeu_si256((__m256i *)(plan->entries + i), entry);
    }
    return ANIM_WORLD_DONE;
}

static inline __m256 pair(__m128 lo, __m128 hi)
{
    return _mm256_insertf128_ps(_mm256_castps128_ps256(lo), hi, 1);
}

#define BOTH(v, k) _mm256_permute_ps(v, _MM_SHUFFLE(k,k,k,k))

static inline __m256 chain2(__m256 x, __m256 y, __m256 z, __m256 rows)
{
    __m256 a = _mm256_mul_ps(x, BOTH(rows, 0));
    a = _mm256_fmadd_ps(y, BOTH(rows, 1), a);
    return _mm256_fmadd_ps(z, BOTH(rows, 2), a);
}

/* Nonzero magnitudes below 2^-20 scale below the round-up midpoint at
   the smallest normal, so FTZ reports underflow. Denormal operand
   reporting also sends copied subnormals to the audited path. */
static const float probe_factor = 0x1.fffffep-107f;

static inline void probe(__m256 v)
{
    __m256 test = _mm256_mul_ps(v, _mm256_set1_ps(probe_factor));
    __asm__ volatile ("" : : "x"(test));
}

static const float unit4[4] = { 1, 1, 1, 1 };
static const float empty_rows[16] = { 0 };

static inline __attribute__((always_inline))
int transform(const Plan *restrict plan, unsigned first, unsigned count, uint8_t *restrict out, int fz)
{
    __m256 nan = _mm256_setzero_ps();
    uintptr_t written = (uintptr_t)out - 64ull * first;
    uintptr_t l = plan->local + (uint64_t)first * ANIM_LOCAL_BYTES;
#ifdef __clang__
#pragma clang loop unroll_count(2)
#endif
    for (unsigned i = 0; i < count; ++i, l += ANIM_LOCAL_BYTES) {
        unsigned op = plan->entries[i];
        unsigned offset = op & (65535u * 64);
        uintptr_t base = op & (1u << 30) ? written : plan->world;
        const uint8_t *parent = (const uint8_t *)(base + offset);
        __m256 pxy = _mm256_loadu_ps((const float *)parent);
        __m256 pzw = _mm256_loadu_ps((const float *)(parent + 32));
        int scaled = op & 1, rotate = (int32_t)op < 0;
        const uint8_t *sc_ptr = (const uint8_t *)(l + ANIM_LOCAL_SCALE);
        const float *rows = rotate ? (const float *)(l + ANIM_LOCAL_ROWS) : empty_rows;
        uintptr_t pl = plan->local + 3 * (offset >> 1);
        __m256 r01 = _mm256_loadu_ps(rows), r2t = _mm256_loadu_ps(rows + 8);
        __m128 sc = load4(scaled ? (const void *)sc_ptr : (const void *)unit4);
        /* Adding -0 leaves the Z column's signed zeros intact. */
        __m256 translation = _mm256_blend_ps(pzw, _mm256_set1_ps(-0.0f), 0x0f);
        if (fz) {
            probe(pxy);
            probe(pzw);
            probe(r01);
            probe(r2t);
            __m128 scale_probe = _mm_mul_ps(sc, _mm_set1_ps(probe_factor));
            __asm__ volatile ("" : : "x"(scale_probe));
        }
        if (op & 2) {
            __m128 ps = load4((const void *)(pl + ANIM_LOCAL_SCALE));
            ps = _mm_shuffle_ps(ps, ps, _MM_SHUFFLE(0,2,1,0));
            __m128 q = _mm_div_ps(_mm_set1_ps(1), ps);
            if (fz)
                probe(pair(ps, q));
            pxy = _mm256_mul_ps(pxy, pair(SPLAT(q, 0), SPLAT(q, 1)));
            __m128 z = _mm_mul_ps(_mm256_castps256_ps128(pzw), SPLAT(q, 2));
            pzw = _mm256_insertf128_ps(pzw, z, 0);
            __m128 t = _mm256_extractf128_ps(r2t, 1);
            t = _mm_shuffle_ps(t, t, _MM_SHUFFLE(0,2,1,0));
            r2t = _mm256_insertf128_ps(r2t, _mm_mul_ps(t, ps), 1);
        }

        __m256 x = _mm256_permute2f128_ps(pxy, pxy, 0);
        __m256 y = _mm256_permute2f128_ps(pxy, pxy, 0x11);
        __m256 z = _mm256_permute2f128_ps(pzw, pzw, 0);
        __m256 a = chain2(x, y, z, r01);
        __m256 b = chain2(x, y, z, r2t);
        __m256 use_rows = _mm256_castsi256_ps(_mm256_set1_epi32((int32_t)op));
        a = _mm256_blendv_ps(pxy, a, use_rows);
        b = _mm256_add_ps(b, translation);
        b = _mm256_blendv_ps(pzw, b, use_rows);
        __m256 sx = _mm256_mul_ps(a, pair(SPLAT(sc, 0), SPLAT(sc, 1)));
        a = sx;
        /* The audited path handles copied NaNs and subnormals in W. */
        b = _mm256_mul_ps(b, pair(SPLAT(sc, 2), _mm_set1_ps(1.0f)));
        if (fz) {
            __m256 ordered = _mm256_cmp_ps(a, b, _CMP_ORD_S);
            __asm__ volatile ("" : : "x"(ordered));
        } else {
            nan = _mm256_or_ps(nan, _mm256_cmp_ps(a, b, _CMP_UNORD_Q));
        }
        _mm256_storeu_ps((float *)(out + 64 * i), a);
        _mm256_storeu_ps((float *)(out + 64 * i + 32), b);
    }
    return _mm256_movemask_ps(nan);
}

/* Without probe underflow, nonzero source magnitudes are at least 2^-20.
   U and T' then have magnitudes at least 2^-40 or are zero. The finest
   exact fused translation terms lie on the 2^-126 grid. Rotation terms
   lie on the 2^-106 grid and their final scale cannot enter the boundary. */
static int run_prepared(const AnimWorldCall *call, const Layout *m, AnimWorldOut *o,
                        unsigned count, int *retry)
{
    Plan plan;
    int reason = prepare(call, m, &plan, count);
    if (reason) {
        *retry = reason == RETRY_FIELDS;
        return reason;
    }
    if (call->fz) {
        unsigned saved = _mm_getcsr();
        _mm_setcsr(saved & ~(0x40u | _MM_EXCEPT_INVALID | _MM_EXCEPT_DENORM | _MM_EXCEPT_UNDERFLOW));
        *retry = transform(&plan, (unsigned)call->first, count, o->data, 1);
        *retry |= _mm_getcsr() & (_MM_EXCEPT_INVALID | _MM_EXCEPT_DENORM | _MM_EXCEPT_UNDERFLOW);
        _mm_setcsr(saved);
    } else {
        *retry = transform(&plan, (unsigned)call->first, count, o->data, 0);
    }
    return ANIM_WORLD_DONE;
}
#endif

static int compute(const AnimWorldCall *call, AnimWorldOut *o)
{
    Layout m;
    uint64_t skeleton;
    if (!read_address(call->range, call->pose + ANIM_POSE_SKELETON, &skeleton) ||
        !read_address(call->range, skeleton + ANIM_SKEL_BONES, &m.bones))
        return ANIM_WORLD_RANGE;
    const uint8_t *arrays = call->range(call->pose + ANIM_POSE_LOCAL, 16);
    if (arrays) {
        memcpy(&m.local, arrays, 8);
        memcpy(&m.world, arrays + 8, 8);
    } else if (!read_address(call->range, call->pose + ANIM_POSE_LOCAL, &m.local) ||
               !read_address(call->range, call->pose + ANIM_POSE_WORLD, &m.world)) {
        return ANIM_WORLD_RANGE;
    }
    unsigned count = (unsigned)(call->end - call->first);
    m.at = m.world + 64ull * (unsigned)call->first;
    m.bytes = count * 64;
    if (overlaps(call->pose + ANIM_POSE_SKELETON, 8, m.at, m.bytes) ||
        overlaps(skeleton + ANIM_SKEL_BONES, 8, m.at, m.bytes) ||
        overlaps(call->pose + ANIM_POSE_LOCAL, 16, m.at, m.bytes))
        return ANIM_WORLD_ALIAS;
    m.original = call->range(m.at, m.bytes);
    if (!m.original)
        return ANIM_WORLD_RANGE;
    if (!call->store(m.at, m.bytes))
        return ANIM_WORLD_STORE;

    int reason;
#if defined(__AVX2__) && defined(__FMA__) && defined(__SSE4_1__)
    int retry = 0;
    reason = run_prepared(call, &m, o, count, &retry);
    if (retry)
        reason = audited(call, &m, o);
#else
    reason = audited(call, &m, o);
#endif
    if (reason == ANIM_WORLD_DONE) {
        o->at = m.at;
        o->bytes = (uint32_t)m.bytes;
        o->written = 1;
    }
    return reason;
}

int anim_world(const AnimWorldCall *call, AnimWorldOut *o, int *why)
{
    if (call->first >= call->end) {
        o->written = 0;
        *why = ANIM_WORLD_DONE;
        return 1;
    }
    if ((int64_t)call->end - call->first > ANIM_WORLD_MAX)
        return decline(why, ANIM_WORLD_SIZE);
    if (call->first < 0)
        return decline(why, ANIM_WORLD_RANGE);
    *why = compute(call, o);
    return *why == ANIM_WORLD_DONE;
}
