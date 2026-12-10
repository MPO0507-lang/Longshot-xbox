#include "crowd_kernels.h"
#include <immintrin.h>
#include <string.h>

#define INLINE static inline __attribute__((always_inline))
typedef float Quad __attribute__((vector_size(16)));
typedef int IQuad __attribute__((vector_size(16)));
#ifdef __AVX2__
typedef float Batch __attribute__((vector_size(32)));
typedef int IBatch __attribute__((vector_size(32)));
#else
typedef Quad Batch;
typedef IQuad IBatch;
#endif

INLINE Quad row(const void *p) { return _mm_loadu_ps((const float *)p); }

INLINE Quad pair(const void *p)
{
    __m128i v = _mm_loadl_epi64((const __m128i *)p);
    return _mm_castsi128_ps(_mm_unpacklo_epi64(v, v));
}

INLINE Quad splat(float x) { return _mm_set1_ps(x); }
INLINE uint64_t address(const void *p)
{
    uint64_t a;
    memcpy(&a, p, sizeof a);
    return a;
}

INLINE int overlaps(uint64_t a, uint64_t an, uint64_t b, uint64_t bn)
{
    return a - b + (an - 1) < bn + (an - 1);
}

INLINE uint32_t magnitude(float x)
{
    uint32_t n;
    memcpy(&n, &x, 4);
    return n & 0x7fffffffu;
}

INLINE int zero_or_exceptional(uint32_t mag)
{
    return mag - 0x00800000u > 0x7f000000u;
}

INLINE int ordered(float x)
{
    uint32_t mag = magnitude(x);
    return !zero_or_exceptional(mag) || !mag;
}

INLINE Quad select4(IQuad m, Quad a, Quad b)
{
    return (Quad)((m & (IQuad)a) | (~m & (IQuad)b));
}

/* FTZ can differ on products and quotients that round to the smallest
   normal. Squares are safe: the float immediately below 2^-63 squares
   to a value that rounds below 2^-126. Byte * step is also safe because
   each nonzero byte is at least one and DAZ supplies a normal or zero. */
INLINE Quad checked4(Quad x, int guard, IQuad *flags)
{
    if (guard)
        *flags |= (((IQuad)x & 0x7fffffff) == 0x00800000);
    return x;
}
#define MUL4(a, b) checked4((a)*(b), guard, &flags)
#define DIV4(a, b) checked4((a)/(b), guard, &flags)

INLINE Quad length_squared(Quad x)
{
    Quad p = x*x;
    return splat((p[0]+p[1])+p[2]);
}

/* Sum the two dot products down the first two lanes in parallel. */
INLINE Quad project(Quad u, Quad w, Quad v, int guard, IQuad *flags)
{
    Quad a = checked4(u*v, guard, flags), b = checked4(w*v, guard, flags);
    Quad xy = _mm_unpacklo_ps(a, b);
    return (xy + _mm_movehl_ps(xy, xy)) + _mm_unpackhi_ps(a, b);
}

INLINE Batch wide(Quad x)
{
#ifdef __AVX2__
    return _mm256_insertf128_ps(_mm256_castps128_ps256(x), x, 1);
#else
    return x;
#endif
}

INLINE Batch pick(IBatch m, Batch a, Batch b)
{
#ifdef __AVX2__
    return _mm256_blendv_ps(b, a, (Batch)m);
#else
    return select4(m, a, b);
#endif
}

INLINE Batch earlier(IBatch active, Batch t, Batch old, int fz)
{
    /* Inactive lanes compare unordered. Under DAZ the bitwise select
       preserves the old bits, including subnormals. Otherwise MIN forwards
       its second operand unchanged on unordered or equal, including a
       signaling NaN or the opposite signed zero. */
    Batch live = (Batch)((IBatch)t | ~active);
    if (fz) return pick(live < old, t, old);
#ifdef __AVX2__
    return _mm256_min_ps(live, old);
#else
    return _mm_min_ps(live, old);
#endif
}

INLINE Batch square_root(Batch x)
{
#ifdef __AVX2__
    return _mm256_sqrt_ps(x);
#else
    return _mm_sqrt_ps(x);
#endif
}

INLINE Batch checked(Batch x, int guard, IBatch *flags)
{
    if (guard)
        *flags |= (((IBatch)x & 0x7fffffff) == 0x00800000);
    return x;
}

INLINE int any(IBatch flags)
{
#ifdef __AVX2__
    return _mm256_movemask_ps((Batch)flags);
#else
    return _mm_movemask_ps((Quad)flags);
#endif
}
#define MUL(a, b) checked((a)*(b), guard, &flags)
#define DIV(a, b) checked((a)/(b), guard, &flags)

INLINE Batch inverse(Batch x, Batch ones, int guard, IBatch *flags)
{
    IBatch nonzero_exp = (((IBatch)x & 0x7f800000) != 0);
    return (Batch)((IBatch)checked(ones / x, guard, flags) & nonzero_exp);
}

enum Contact { SIDE, THIN, ROUND, FAR_END, NEAR_END };
typedef struct {
    Quad su, sw, ru, rw, eu, ew, time_factor, radius2, reach;
    Quad first_u, first_w, step, offset, ones;
} Geometry;

/* Encode each exponent as an offset from the permitted band. Zero
   (including DAZ input) is always admissible. The remaining high bits
   of several packed offsets can be tested together. */
INLINE IQuad exponent_offset(Quad x, unsigned first)
{
    typedef unsigned UQuad __attribute__((vector_size(16)));
    return (IQuad)((UQuad)x - (first << 23)) & ~(x == 0);
}

INLINE IQuad coefficient_bits(Quad a, Quad b)
{
    return exponent_offset(_mm_movelh_ps(a, b), 119);
}

INLINE int bounded(const Geometry *g, enum Contact mode)
{
    /* With these exponent bands each nonzero velocity has magnitude in
       [2^-26, 2^8]. Cancellation against a nonzero OFFSET requires a
       decoded product at least 1/8 in magnitude, on a 2^-26 grid.
       Treat loop coefficients as zero or in [2^-10, 2^10].

       Both cross products are then on a 2^-59 grid. A nonzero inverse
       cross has magnitude >= 2^-29, so the clamped projection is zero
       or >= 2^-88 in magnitude. Subtracting its scaled value from ru/rw
       leaves zero or magnitude >= 2^-98 (cancellation near a nonzero
       ru/rw is on a much coarser grid). Thus even u*qu is >= 2^-124
       when nonzero. Squares are safe at the flush boundary.

       A real root uses sqrt(d) >= 2^-63, so its difference from -b is
       zero or >= 2^-87 in magnitude. The end divisor is at most 2^37.
       The round path's nonzero inverse speed is >= 2^-27 and its final
       scale is >= 2^-10 when nonzero. Only speed*c on the round path
       still needs a boundary check. Outside these bands we check each
       potentially ambiguous operation in the loop. */
    IQuad coeff = {0};
    if (mode == SIDE || mode == ROUND || mode == THIN)
        coeff |= coefficient_bits(g->su, g->sw);
    if (mode != SIDE)
        coeff |= coefficient_bits(g->eu, g->ew);
    if (mode == ROUND || mode == THIN)
        coeff |= exponent_offset(g->ones, 119);
    if (mode == ROUND)
        coeff |= coefficient_bits(g->ru, g->rw);
    if (mode == ROUND || mode == NEAR_END)
        coeff |= coefficient_bits(g->time_factor, g->time_factor);
    if (mode == FAR_END || mode == THIN)
        coeff |= coefficient_bits(g->reach, g->time_factor);
    IQuad first = exponent_offset(g->first_u, 103) | exponent_offset(g->first_w, 103);
    IQuad bits = ((coeff | exponent_offset(g->step, 110)) & 0x78000000)
               | (exponent_offset(g->offset, 125) & 0x7e000000)
               | (first & 0x70000000);
    return !_mm_movemask_ps((Quad)(bits != 0));
}

INLINE void unpack_bytes(const uint8_t *p, Batch *u, Batch *w)
{
#ifdef __AVX2__
    __m256i raw = _mm256_broadcastsi128_si256(_mm_loadu_si128((const __m128i *)p));
    const __m256i us = _mm256_setr_epi32(
        0x80808000, 0x80808001, 0x80808002, 0x80808003,
        0x80808008, 0x80808009, 0x8080800a, 0x8080800b);
    const __m256i ws = _mm256_setr_epi32(
        0x80808004, 0x80808005, 0x80808006, 0x80808007,
        0x8080800c, 0x8080800d, 0x8080800e, 0x8080800f);
    *u = _mm256_cvtepi32_ps(_mm256_shuffle_epi8(raw, us));
    *w = _mm256_cvtepi32_ps(_mm256_shuffle_epi8(raw, ws));
#else
    __m128i raw = _mm_loadl_epi64((const __m128i *)p);
    __m128i words = _mm_unpacklo_epi8(raw, _mm_setzero_si128());
    *u = _mm_cvtepi32_ps(_mm_unpacklo_epi16(words, _mm_setzero_si128()));
    *w = _mm_cvtepi32_ps(_mm_unpackhi_epi16(words, _mm_setzero_si128()));
#endif
}

INLINE Batch round_parameter(const Geometry *g, Batch one, Batch u, Batch w,
                             int guard, int fz, IBatch *flags)
{
    Batch su = wide(g->su), sw = wide(g->sw);
    Batch cross = checked(su*w, guard, flags) - checked(sw*u, guard, flags);
    Batch cross2 = checked(wide(g->eu)*w, guard, flags) - checked(wide(g->ew)*u, guard, flags);
    IBatch parallel = fz ? cross == 0 : ((IBatch)cross & 0x7f800000) == 0;
    Batch inv = checked(one/cross, guard, flags);
    Batch pb = {0};
    if (any(parallel)) {
        inv = (Batch)((IBatch)inv & ~parallel);
        Batch along = checked(sw*w, guard, flags) + checked(su*u, guard, flags);
        pb = (Batch)((IBatch)one & (cross == 0) & (along < 0));
    }
    Batch s = checked(cross2*inv, guard, flags);
    /* MIN selects one on equality or unordered. A NaN in pb
       implies one (and thus cl) is NaN. MAX selects cl then.
       Opposite zero signs in the projection can only change
       zero signs in qu/qw and b. The test b < 0 excludes
       those signed-zero b values, and c uses squares. */
#ifdef __AVX2__
    Batch cl = _mm256_min_ps(s, one);
    Batch largest = _mm256_max_ps(pb, cl);
#else
    Batch cl = _mm_min_ps(s, one);
    Batch largest = _mm_max_ps(pb, cl);
#endif
    return largest;
}

/* Compile each ordinary contact path as its own loop. guard enables the
   full set of boundary tests for FZ inputs outside the exponent bounds. */
INLINE int scores(const Geometry *g, enum Contact mode, int guard, int fz,
                  const uint8_t *bytes, const uint8_t *table, uint8_t *restrict out)
{
    const int lanes = sizeof(Batch) / sizeof(float);
    Batch step = wide(g->step), offset = wide(g->offset), one = wide(g->ones);
    IBatch flags = {0};
    Batch u = wide(g->first_u), w = wide(g->first_w);
#ifdef __AVX2__
    __m128i first_bytes = _mm_loadl_epi64((const __m128i *)bytes);
    Batch second = offset + step * _mm256_cvtepi32_ps(_mm256_cvtepu8_epi32(first_bytes));
    u = _mm256_permute2f128_ps(u, second, 0x20);
    w = _mm256_permute2f128_ps(w, second, 0x30);
#endif
    enum { batches = 128 / (sizeof(Batch) / sizeof(float)) };
    /* Stage the decoded velocities before scoring. The ordinary round path
       also stages the clamped projection and squared speed, leaving the
       quadratic loop fewer live vectors and no projection division. */
    Batch decoded_u[batches], decoded_w[batches];
    Batch decoded_speed[batches], decoded_projection[batches];
    int decode_first = !guard;
    if (decode_first) {
        decoded_u[0] = u;
        decoded_w[0] = w;
        if (mode == ROUND) {
            decoded_speed[0] = (w*w) + (u*u);
            decoded_projection[0] = round_parameter(g, one, u, w, 0, fz, &flags);
        }
        for (int k = 1; k < batches; ++k) {
            Batch qu, qw;
            unpack_bytes(bytes + 2*k*lanes-8, &qu, &qw);
            qu = offset + step*qu;
            qw = offset + step*qw;
            decoded_u[k] = qu;
            decoded_w[k] = qw;
            if (mode == ROUND) {
                decoded_speed[k] = (qw*qw) + (qu*qu);
                decoded_projection[k] = round_parameter(g, one, qu, qw, 0, fz, &flags);
            }
        }
    }
#pragma GCC unroll 2
    for (int i = 0; ; i += lanes) {
        if (decode_first) {
            u = decoded_u[i/lanes];
            w = decoded_w[i/lanes];
        }
        Batch old, result;
        if (mode != ROUND) memcpy(&old, table+4*i, sizeof old);
        if (mode == FAR_END || mode == NEAR_END) {
            /* A finite side implies finite segment projections, hence finite
               axis components 0..2. Their dot with zero is signed zero.
               Subtracting it can change only a zero sign, which cannot
               change b's comparisons or a squared speed. */
            u = MUL(u, wide(g->time_factor));
            w = MUL(w, wide(g->time_factor));
            Batch b = MUL(wide(g->eu), u) + MUL(wide(g->ew), w);
            if (mode == NEAR_END) {
                result = pick(b <= 0, step, old);
            } else {
                Batch a = (u*u) + (w*w);
                Batch d = (b*b) - MUL(wide(g->reach), a);
                IBatch real = d > 0;
                /* The real mask discards every root of a nonpositive or
                   unordered discriminant on both quadratic paths. */
                Batch t = DIV(-b - square_root(d), a);
                result = earlier((b < 0) & real, t, old, fz);
            }
        } else if (mode == SIDE || mode == THIN) {
            Batch su = wide(g->su), sw = wide(g->sw);
            Batch cross = MUL(su, w) - MUL(sw, u);
            if (mode == SIDE) {
                result = pick(cross <= 0, step, old);
            } else {
                Batch cross2 = MUL(wide(g->eu), w) - MUL(wide(g->ew), u);
                /* With DAZ a zero denominator gives infinity or NaN. Neither
                   can produce s in the open interval (0,one). */
                Batch inv = fz ? DIV(one, cross) : inverse(cross, one, guard, &flags);
                Batch s = MUL(cross2, inv);
                Batch t = MUL(wide(g->reach), inv);
                result = earlier((s < one) & (s > 0) & (t > 0), t, old, fz);
            }
        } else {
            Batch largest = decode_first ? decoded_projection[i/lanes] :
                round_parameter(g, one, u, w, guard, fz, &flags);
            Batch qu = wide(g->ru) - MUL(wide(g->su), largest);
            Batch qw = wide(g->rw) - MUL(wide(g->sw), largest);
            Batch speed = decode_first ? decoded_speed[i/lanes] : (w*w) + (u*u);
            Batch b = MUL(u, qu) + MUL(w, qw);
            Batch c = (qw*qw) + ((qu*qu) - wide(g->radius2));
            Batch d = (b*b) - checked(speed*c, fz, &flags);
            IBatch real = d > 0;
            Batch root = -b - square_root(d);
            /* In the bounded FZ loop a zero speed requires two zero
               coordinates. Its b < 0 test is then false. */
            Batch iv = checked(one/speed, guard, &flags);
            /* Squared speed is nonnegative. Apply the exp0 rule with a
               single integer comparison. A NaN speed already masks t. */
            if (!fz || guard)
                iv = (Batch)((IBatch)iv & ((IBatch)speed > 0x007fffff));
            Batch t = MUL(wide(g->time_factor), MUL(iv, root));
            memcpy(&old, table+4*i, sizeof old);
            result = earlier((b < 0) & real, t, old, fz);
        }
        /* A table NaN can only be copied from old or step. An unordered
           candidate score never replaces old. */
        memcpy(out + 4*i, &result, sizeof result);
        if (i == 128-lanes) break;
        if (!decode_first) {
            unpack_bytes(bytes + 2*(i+lanes)-8, &u, &w);
            u = offset + step*u;
            w = offset + step*w;
        }
    }
    /* The lift reads the following group even at the last iteration. */
    typedef uint64_t RawGroup __attribute__((aligned(1), may_alias));
    (void)*(const volatile RawGroup *)(bytes+248);
    if (fz && any(flags)) return CROWD_VALUE;
    return CROWD_DONE;
}

/* Keep the uncommon per-operation checks out of the ordinary loops. */
static __attribute__((noinline, cold)) int guarded_scores(const Geometry *g,
        enum Contact mode, const uint8_t *bytes, const uint8_t *table, uint8_t *out)
{
    return scores(g, mode, 1, 1, bytes, table, out);
}

#define DRIVER(name, mode) \
static __attribute__((hot, noinline)) int name##_loop(const Geometry *g, \
        const uint8_t *bytes, const uint8_t *table, uint8_t *out) \
{ \
    return scores(g, mode, 0, 0, bytes, table, out); \
} \
static __attribute__((noinline)) int name##_fz(const Geometry *g, \
        const uint8_t *bytes, const uint8_t *table, uint8_t *out) \
{ \
    return scores(g, mode, 0, 1, bytes, table, out); \
} \
INLINE int name(const Geometry *g, int fz, const uint8_t *bytes, \
                const uint8_t *table, uint8_t *out) \
{ \
    if (fz) { \
        if (!bounded(g, mode)) return guarded_scores(g, mode, bytes, table, out); \
        if (mode == ROUND || mode == THIN || mode == FAR_END) return name##_fz(g, bytes, table, out); \
    } \
    return name##_loop(g, bytes, table, out); \
}

DRIVER(side_scores, SIDE)
DRIVER(thin_scores, THIN)
DRIVER(round_scores, ROUND)
DRIVER(far_scores, FAR_END)
DRIVER(near_scores, NEAR_END)

#define DECLINE(reason) do { *why = (reason); return 0; } while (0)
#define READ(name, addr, n) \
    uint64_t name##_at = (addr); \
    const uint8_t *name = resolve(name##_at, n); \
    if (__builtin_expect((name == NULL) | overlaps(name##_at, n, frame, 0x90), 0)) \
        DECLINE(name ? CROWD_ALIAS : CROWD_RANGE)
#define BOUNDARY() do { if (__builtin_expect(guard && _mm_movemask_ps((Quad)flags), 0)) DECLINE(CROWD_VALUE); } while (0)

typedef int (*ScoreKernel)(const Geometry *, int, const uint8_t *, const uint8_t *, uint8_t *);

INLINE int finish(const CrowdCapsuleCall *call, CrowdOut *o, int *why, Geometry g,
                  const uint8_t *block, const uint8_t *table_cell, const uint8_t *stack,
                  uint64_t constants, IQuad flags, int guard, int pushed, Quad normal, Quad depth,
                  ScoreKernel score)
{
    CrowdRange resolve = call->range;
    uint64_t frame = call->stack - 0x90;
    READ(table, address(table_cell), 512);
    READ(bytes, address(block)+8, 256);
    if (overlaps(table_at, 512, bytes_at, 256)) DECLINE(CROWD_ALIAS);
    READ(offset, constants+0x40, 16);
    READ(step, constants+0x1e0, 8);
    g.step = pair(step);
    g.offset = row(offset);
    g.first_u = row(block+0x30);
    g.first_w = row(block+0x40);

    Quad acc = {0};
    uint64_t acc_addr = 0;
    if (pushed) {
        READ(push, call->push, 8);
        acc_addr = address(stack);
        READ(acc_in, acc_addr, 16);
        if (overlaps(acc_addr, 16, bytes_at, 256) || overlaps(acc_addr, 16, table_at, 512))
            DECLINE(CROWD_ALIAS);
        Quad force = MUL4(depth, pair(push));
        acc = row(acc_in) + MUL4(normal, force);
    }
    BOUNDARY();
    int status = score(&g, guard, bytes, table, o->table);
    if (status) DECLINE(status);
    if (pushed) {
        if (_mm_movemask_ps(_mm_cmpunord_ps(acc, acc))) DECLINE(CROWD_OUT);
        if (!call->store(acc_addr, 16)) DECLINE(CROWD_STORE);
    }
    if (!call->store(table_at, 512)) DECLINE(CROWD_STORE);
    if (pushed) {
        memcpy(o->acc, &acc, 16);
        o->acc_at = acc_addr;
        o->acc_written = 1;
    }
    o->result = pushed;
    o->table_at = table_at;
    o->table_written = 1;
    return 1;
}

INLINE int capsule(const CrowdCapsuleCall *call, CrowdOut *o, int *why, int guard)
{
    CrowdRange resolve = call->range;
    uint64_t frame = call->stack - 0x90;
    Geometry g;
    IQuad flags = {0};
    *why = CROWD_DONE;
    o->acc_written = o->pen_written = o->table_written = 0;
    o->result = 0;
    READ(block, call->block, 0x60);
    Quad time = pair(block+0x50);
    uint32_t time_mag = magnitude(time[0]);
    if (__builtin_expect(zero_or_exceptional(time_mag), 0)) {
        if (!time_mag) return 1;
        DECLINE(CROWD_ORDER);
    }
    READ(start, call->end1, 16);
    READ(end, call->end2, 16);
    READ(rad, call->radius, 8);
    READ(stack, frame+0x90, 8);
    Quad u = row(block+0x10), w = row(block+0x20);
    Quad e1 = row(start), e2 = row(end), segment = e2-e1;
    Quad delta = project(u, w, segment, guard, &flags);
    Quad squared = delta*delta;
    Quad length2 = splat(squared[0]+squared[1]);
    Quad su = splat(delta[0]), sw = splat(delta[1]);
    BOUNDARY();
    uint32_t length_mag = magnitude(length2[0]);
    if (__builtin_expect(zero_or_exceptional(length_mag), 0))
        DECLINE(length_mag ? CROWD_ORDER : CROWD_POINT);
    Quad root_len = _mm_sqrt_ps(length2);
    READ(position, call->position, 16);
    Quad r = pair(rad), pos = row(position), relative = pos-e1;
    Quad local = project(u, w, relative, guard, &flags);
    Quad ru = splat(local[0]), rw = splat(local[1]);
    READ(cell, CROWD_CONSTANTS_CELL, 8);
    uint64_t constants = address(cell);
    READ(ones, constants+0x60, 16);
    g.ones = row(ones);
    Quad unit = _mm_movelh_ps(g.ones, g.ones);
    Quad inv_len = DIV4(unit, root_len);
    Quad du = MUL4(su, inv_len), dw = MUL4(sw, inv_len);
    Quad side = MUL4(rw, du) - MUL4(ru, dw);
    Quad r2 = r*r;
    Quad side_abs = (Quad)((IQuad)side & 0x7fffffff);
    READ(table_cell, call->table_cell, 8);
    BOUNDARY();
#define FINISH(score, pushed, normal, depth) \
    finish(call, o, why, g, block, table_cell, stack, constants, flags, guard, pushed, normal, depth, score)
    if (!(side_abs[0] < r[0])) {
        if (!ordered(side[0])) DECLINE(CROWD_ORDER);
        if (side[0] < 0) return 1;
        if (!ordered(r[0])) DECLINE(CROWD_ORDER);
        g.time_factor = DIV4(unit, time);
        g.su = su;
        g.sw = sw;
        g.ru = ru;
        g.rw = rw;
        if (r[0] >= 1e-4f) {
            g.eu = ru + MUL4(r, dw);
            g.ew = rw - MUL4(r, du);
            g.radius2 = r2;
            return FINISH(round_scores, 0, splat(0), splat(0));
        }
        g.eu = ru;
        g.ew = rw;
        g.reach = MUL4(MUL4(ru, sw) - MUL4(rw, su), g.time_factor);
        return FINISH(thin_scores, 0, splat(0), splat(0));
    }
    Quad len = DIV4(unit, inv_len);
    Quad along = MUL4(ru, du) + MUL4(rw, dw);
    IQuad before = along < 0;
    Quad excess = select4(len < along, len-along, (Quad)(before & (IQuad)along));
    Quad dsq = side*side + excess*excess;
    BOUNDARY();
    if (dsq[0] < r2[0]) {
        g.su = du;
        g.sw = dw;
        Quad normal = MUL4(w, du) - MUL4(u, dw);
        return FINISH(side_scores, 1, normal, r-side);
    }
    if (!ordered(side[0])) DECLINE(CROWD_ORDER);
    if (side[0] < 0) return 1;
    Quad end_point = select4(before, e1, e2);
    end_point[3] = r[0];
    Quad te = pos-end_point;
    Quad dist2 = length_squared(te);
    Quad c = dist2 - splat(r2[0]);
    if (!ordered(c[0])) DECLINE(CROWD_ORDER);
    Quad end_local = project(u, w, te, guard, &flags);
    g.eu = splat(end_local[0]);
    g.ew = splat(end_local[1]);
    g.time_factor = time;
    g.reach = c;
    if (c[0] >= 0) return FINISH(far_scores, 0, splat(0), splat(0));
    uint32_t bits;
    memcpy(&bits, &dist2, 4);
    Quad normal = (bits & 0x7f800000) ? DIV4(te, _mm_sqrt_ps(dist2)) : te*splat(0);
    return FINISH(near_scores, 1, normal, _mm_sqrt_ps(-c));
}

int crowd_capsule(const CrowdCapsuleCall *call, CrowdOut *o, int *why)
{
    if (call->fz) return capsule(call, o, why, 1);
    return capsule(call, o, why, 0);
}
