#include "visibility_kernels.h"

#include <limits.h>

#if defined(__SSE2__) && !defined(VIS_NO_SSE2)
#include <immintrin.h>
#endif

enum {
    FP_INVALID = 1u << 0,
    FP_OVERFLOW = 1u << 2,
    FP_UNDERFLOW = 1u << 3,
    FP_INPUT_DENORMAL = 1u << 7
};

#define SIGN_BIT UINT32_C(0x80000000)
#define ABS_BITS UINT32_C(0x7fffffff)
#define INFINITY_BITS UINT32_C(0x7f800000)
#define QUIET_BIT UINT32_C(0x00400000)
#define HIDDEN_BIT UINT32_C(0x00800000)
#define FRACTION_BITS UINT32_C(0x007fffff)

static uint32_t read_word(const uint8_t *p)
{
    return (uint32_t)p[0] | ((uint32_t)p[1] << 8) |
           ((uint32_t)p[2] << 16) | ((uint32_t)p[3] << 24);
}

static int decline(VisBoxResult *res, int why)
{
    res->why = why;
    return 0;
}

static int finish(VisBoxResult *res, uint32_t visible, uint32_t fpsr)
{
    *res = (VisBoxResult){visible, fpsr, VIS_BOX_DONE};
    return 1;
}

typedef struct {
    uint32_t flags;
    int fz;
    int boundary;
} FloatState;

static uint32_t flush_operand(FloatState *state, uint32_t word)
{
    uint32_t magnitude = word & ABS_BITS;
    if (state->fz && magnitude != 0 && magnitude < HIDDEN_BIT) {
        state->flags |= FP_INPUT_DENORMAL;
        return word & SIGN_BIT;
    }
    return word;
}

static int is_nan(uint32_t word)
{
    return (word & ABS_BITS) > INFINITY_BITS;
}

static uint32_t quiet_nan(FloatState *state, uint32_t a, uint32_t b)
{
    if ((is_nan(a) && !(a & QUIET_BIT)) || (is_nan(b) && !(b & QUIET_BIT)))
        state->flags |= FP_INVALID;
    return INFINITY_BITS | QUIET_BIT;
}

static uint32_t invalid(FloatState *state)
{
    state->flags |= FP_INVALID;
    return INFINITY_BITS | QUIET_BIT;
}

static int ordered_greater(FloatState *state, uint32_t a, uint32_t b)
{
    a = flush_operand(state, a);
    b = flush_operand(state, b);
    if (is_nan(a) || is_nan(b)) {
        state->flags |= FP_INVALID;
        return 0;
    }
    if (((a | b) & ABS_BITS) == 0)
        return 0;
    if ((a ^ b) & SIGN_BIT)
        return !(a & SIGN_BIT);
    return (a & SIGN_BIT) ? a < b : a > b;
}

static int nonnegative(FloatState *state, uint32_t word)
{
    word = flush_operand(state, word);
    if (is_nan(word)) {
        state->flags |= FP_INVALID;
        return 0;
    }
    return !(word & SIGN_BIT) || word == SIGN_BIT;
}

static int top_bit(uint64_t value)
{
    int bit = 0;
    if (value >> 32) {
        value >>= 32;
        bit += 32;
    }
    if (value >> 16) {
        value >>= 16;
        bit += 16;
    }
    if (value >> 8) {
        value >>= 8;
        bit += 8;
    }
    if (value >> 4) {
        value >>= 4;
        bit += 4;
    }
    if (value >> 2) {
        value >>= 2;
        bit += 2;
    }
    return bit + (int)(value >> 1);
}

/* The exact magnitude is the integer significand times 2 to the power scale. */
static uint32_t round_float(FloatState *state, uint32_t sign,
                            uint64_t significand, int scale)
{
    int exponent = top_bit(significand) + scale;
    int tiny = exponent < -126;
    int shift = (tiny ? -149 : exponent - 23) - scale;
    uint64_t rounded;
    int inexact = 0;

    if (shift <= 0) {
        rounded = significand << -shift;
    } else if (shift >= 64) {
        rounded = 0;
        inexact = 1;
    } else {
        uint64_t half = UINT64_C(1) << (shift - 1);
        uint64_t remainder = significand & ((half << 1) - 1);
        rounded = significand >> shift;
        inexact = remainder != 0;
        rounded += remainder > half || (remainder == half && (rounded & 1));
    }

    if (tiny) {
        if (state->fz) {
            state->flags |= FP_UNDERFLOW;
            /* Only products can round up from tiny to the minimum normal. */
            state->boundary |= rounded == HIDDEN_BIT;
            return sign;
        }
        if (inexact)
            state->flags |= FP_UNDERFLOW;
        return sign | (uint32_t)rounded;
    }

    if (rounded == ((uint64_t)HIDDEN_BIT << 1)) {
        rounded >>= 1;
        ++exponent;
    }
    if (exponent > 127) {
        state->flags |= FP_OVERFLOW;
        return sign | INFINITY_BITS;
    }
    return sign | ((uint32_t)(exponent + 127) << 23) |
           ((uint32_t)rounded & FRACTION_BITS);
}

static uint32_t float_multiply(FloatState *state, uint32_t a, uint32_t b)
{
    a = flush_operand(state, a);
    b = flush_operand(state, b);
    uint32_t sign = (a ^ b) & SIGN_BIT;
    a &= ABS_BITS;
    b &= ABS_BITS;

    if (is_nan(a) || is_nan(b))
        return quiet_nan(state, a, b);
    if (a == INFINITY_BITS || b == INFINITY_BITS)
        return a && b ? sign | INFINITY_BITS : invalid(state);
    if (!a || !b)
        return sign;

    int ea = (int)(a >> 23);
    int eb = (int)(b >> 23);
    uint32_t ma = (a & FRACTION_BITS) | (ea ? HIDDEN_BIT : 0);
    uint32_t mb = (b & FRACTION_BITS) | (eb ? HIDDEN_BIT : 0);
    int scale = (ea ? ea : 1) + (eb ? eb : 1) - 300;
    return round_float(state, sign, (uint64_t)ma * mb, scale);
}

static uint32_t float_add(FloatState *state, uint32_t a, uint32_t b)
{
    a = flush_operand(state, a);
    b = flush_operand(state, b);
    uint32_t ma = a & ABS_BITS;
    uint32_t mb = b & ABS_BITS;

    if (is_nan(a) || is_nan(b))
        return quiet_nan(state, a, b);
    if (ma == INFINITY_BITS || mb == INFINITY_BITS) {
        if (ma == mb && a != b)
            return invalid(state);
        return ma == INFINITY_BITS ? a : b;
    }
    if (!ma || !mb)
        return ma ? a : mb ? b : a & b;

    /* Order by magnitude so subtracting opposite signs stays unsigned. */
    if (ma < mb) {
        uint32_t swap = a;
        a = b;
        b = swap;
        swap = ma;
        ma = mb;
        mb = swap;
    }
    int ea = (int)(ma >> 23);
    int eb = (int)(mb >> 23);
    int low_exp = eb ? eb : 1;
    int difference = (ea ? ea : 1) - low_exp;
    /* A smaller addend cannot reach half the spacing even below a power of two. */
    if (difference > 25)
        return a;

    uint32_t large_mantissa = (ma & FRACTION_BITS) | (ea ? HIDDEN_BIT : 0);
    uint32_t small = (mb & FRACTION_BITS) | (eb ? HIDDEN_BIT : 0);
    uint64_t large = (uint64_t)large_mantissa << difference;
    uint64_t sum = ((a ^ b) & SIGN_BIT) ? large - small : large + small;
    return sum ? round_float(state, a & SIGN_BIT, sum, low_exp - 150) : 0;
}

int vis_box_80029240_scalar(const uint8_t *volume, uint64_t volume_n,
                            const uint8_t *box, int fz, VisBoxResult *res)
{
    /* The mandatory box word ends after every other fixed field. */
    if (volume_n < UINT64_C(0xe8))
        return decline(res, VIS_BOX_RANGE);

    FloatState state = {0, fz, 0};
    if (read_word(volume + UINT64_C(0xe4))) {
        int outside = 0;
        for (uint64_t lane = 0; lane < 16; lane += 4)
            outside |= ordered_greater(&state, read_word(volume + lane),
                                       read_word(box + 16 + lane));
        if (outside)
            return finish(res, 0, state.flags);
        for (uint64_t lane = 0; lane < 16; lane += 4)
            outside |= ordered_greater(&state, read_word(box + lane),
                                       read_word(volume + 16 + lane));
        if (outside)
            return finish(res, 0, state.flags);
    }

    uint32_t count = read_word(volume + UINT64_C(0xe0));
    if (count == 0 || count >= SIGN_BIT)
        return finish(res, 1, state.flags);

    for (uint64_t i = 0; i < count; ++i) {
        uint64_t offset = UINT64_C(0x20) + UINT64_C(32) * i;
        if (offset + UINT64_C(20) > volume_n)
            return decline(res, VIS_BOX_RANGE);
        const uint8_t *plane = volume + offset;
        uint32_t product[4];
        for (uint64_t lane = 0; lane < 4; ++lane) {
            uint64_t lane_offset = 4 * lane;
            uint32_t normal = read_word(plane + lane_offset);
            uint64_t corner = nonnegative(&state, normal) ? 0 : 16;
            uint32_t coordinate = read_word(box + corner + lane_offset);
            product[lane] = float_multiply(&state, normal, coordinate);
        }
        if (state.boundary)
            return decline(res, VIS_BOX_BOUNDARY);
        uint32_t even = float_add(&state, product[2], product[0]);
        uint32_t odd = float_add(&state, product[3], product[1]);
        uint32_t sum = float_add(&state, even, odd);
        uint32_t value = float_add(&state, sum, read_word(plane + 16));
        if (value != 0 && value <= INFINITY_BITS)
            return finish(res, 0, state.flags);
    }
    return finish(res, 1, state.flags);
}

#if defined(__SSE2__) && !defined(VIS_NO_SSE2)

/*
 * A nonzero operand must have magnitude in [2^-51, 2^53] on the fast path.
 * The smallest nonzero product has magnitude 2^-102, with binary32 spacing
 * 2^-125. The rounded products and the distance are all multiples of
 * 2^-125. Rounded addition preserves that grid, so cancellation cannot
 * produce a tiny result. The largest sum is below 2^109.
 *
 * Doubling the encoding drops the sign bit. Integer absolute value folds
 * large magnitudes over small ones. Adding INT_MAX places zeros at the
 * top of the signed range and unsafe inputs at the bottom. The threshold
 * is the resulting rank of 2^-51, whose binary32 encoding is 0x26000000.
 *
 * Selecting a corner by the normal's sign can select the other corner
 * for -0. Under the operand bound, this only changes the sign of a zero
 * product, which cannot affect the verdict or guest status.
 */
#define MIN_OPERAND_RANK (INT_MIN + ((0x26000000 << 1) - 1))

#if defined(__AVX2__)

#define VIS_INLINE static inline __attribute__((always_inline))

VIS_INLINE __m256 load_wide(const uint8_t *p)
{
    return _mm256_loadu_ps((const float *)p);
}

VIS_INLINE __m128 load_vector(const uint8_t *p)
{
    return _mm_loadu_ps((const float *)p);
}

/* Two planes share a vector: one normal in each half. */
VIS_INLINE __m256 two_normals(const uint8_t *low, const uint8_t *high)
{
    return _mm256_insertf128_ps(_mm256_castps128_ps256(load_vector(low)), load_vector(high), 1);
}

VIS_INLINE __m256 corner_products(__m256 normal, __m256 minimum, __m256 maximum)
{
    return _mm256_mul_ps(normal, _mm256_blendv_ps(minimum, maximum, normal));
}

/*
 * The operand bound as one signed number a lane. Doubling the encoding drops
 * the sign bit and integer absolute value folds large magnitudes over small
 * ones: the result is 0 for a zero, below 0x4c000000 for a nonzero magnitude
 * outside [2^-51, 2^53] (NaNs and infinities too) and from 0x4c000000 to
 * 0x80000000 inside. Adding HELD wraps the safe magnitudes to negative
 * numbers and leaves a zero at HELD itself, so a lane is unsafe exactly when
 * it is greater than HELD. Adding FREE instead keeps every lane at or below
 * zero: the lane's value is not an operand of this call.
 */
#define HELD UINT32_C(0x34000000)
#define FREE UINT32_C(0x80000000)
#define ONES UINT32_C(0xffffffff)

VIS_INLINE __m256i operand_rank(__m256 x, const uint32_t *bias)
{
    __m256i bits = _mm256_castps_si256(x);
    return _mm256_add_epi32(_mm256_abs_epi32(_mm256_add_epi32(bits, bits)),
                            _mm256_load_si256((const __m256i *)bias));
}

/*
 * Lane constants. planes: one block of eight vectors for each count from 0
 * to 6. Vectors 0 to 2: the rank bias of the three pairs of normals (planes
 * 0 and 1, 2 and 3, 4 and 5): HELD for a plane below the count. Vector 3: the
 * same for the distances, which lie in the order of the sums (planes 0, 2, 4,
 * 4 and 1, 3, 5, 5). Vector 4: all ones over the sum lanes of the planes
 * below the count (0, 2, 4, none and 1, 3, 5, none). Vector 5: the sign bits,
 * the same for every count: they sit here to be read through the same index.
 * Vectors 6 and 7 fill the block to four cache lines.
 *
 * box: one block of four vectors for the volume's box, not tested (0) or
 * tested (1). Vector 0: all ones when the box is tested. Vectors 1 and 2: the
 * rank bias of [Vmin | Bmin] and of [Bmax | Vmax]; the model's corners are
 * always held. Vector 3 fills the block.
 */
#define BIAS(count, plane) ((count) > (plane) ? HELD : FREE)
#define ON(count, plane) ((count) > (plane) ? ONES : UINT32_C(0))
#define PAIR_BIAS(count, a, b) \
    {BIAS(count, a), BIAS(count, a), BIAS(count, a), BIAS(count, a), \
     BIAS(count, b), BIAS(count, b), BIAS(count, b), BIAS(count, b)}
#define SPLAT(value) {value, value, value, value, value, value, value, value}
#define COUNT_BLOCK(count) \
    {PAIR_BIAS(count, 0, 1), PAIR_BIAS(count, 2, 3), PAIR_BIAS(count, 4, 5), \
     {BIAS(count, 0), BIAS(count, 2), BIAS(count, 4), BIAS(count, 4), \
      BIAS(count, 1), BIAS(count, 3), BIAS(count, 5), BIAS(count, 5)}, \
     {ON(count, 0), ON(count, 2), ON(count, 4), 0, ON(count, 1), ON(count, 3), ON(count, 5), 0}, \
     SPLAT(UINT32_C(0x80000000)), SPLAT(UINT32_C(0)), SPLAT(UINT32_C(0))}
static const struct {
    uint32_t planes[7][8][8];
    uint32_t box[2][4][8];
} lane_constants __attribute__((aligned(64))) = {
    {COUNT_BLOCK(0), COUNT_BLOCK(1), COUNT_BLOCK(2), COUNT_BLOCK(3), COUNT_BLOCK(4), COUNT_BLOCK(5),
     COUNT_BLOCK(6)},
    {{SPLAT(UINT32_C(0)), {FREE, FREE, FREE, FREE, HELD, HELD, HELD, HELD},
      {HELD, HELD, HELD, HELD, FREE, FREE, FREE, FREE}, SPLAT(UINT32_C(0))},
     {SPLAT(ONES), SPLAT(HELD), SPLAT(HELD), SPLAT(UINT32_C(0))}}};

/*
 * One straight line for every count from 0 to 6, with or without the
 * volume's box: all six planes and the box comparison are always computed,
 * and the lane constants drop what the routine does not perform. After the
 * count's range check no branch depends on the call's data, except the one
 * that leaves for the plain C form: the time of a call is that of its longest
 * chain (products, pair sums, plane sums, the comparison), whatever the count,
 * the box word or the answer.
 *
 * Plane i's normal is at +0x20 + 32 i and its distance at +0x30 + 32 i. Each
 * plane's value is positive exactly when the sum of its products exceeds the
 * negated distance: under the operand bound the last addition cannot round a
 * nonzero sum to zero, overflow or meet a NaN. A plane at or above the count
 * computes with whatever its bytes hold; its operands are left out of the
 * bound and its sum out of the answer. The model's box is held to the bound
 * in every call.
 */
int vis_box_80029240(const uint8_t *volume, uint64_t volume_n,
                     const uint8_t *box, int fz, VisBoxResult *res)
{
    if (volume_n < UINT64_C(0xe8))
        return decline(res, VIS_BOX_RANGE);
    const uint32_t count = read_word(volume + 0xe0);
    /* A negative count is above six here: it is rare and goes the slow way. */
    if (count > 6)
        return vis_box_80029240_scalar(volume, volume_n, box, fz, res);
    const uint32_t (*const planes)[8] = lane_constants.planes[count];
    const uint32_t (*const boxes)[8] = lane_constants.box[read_word(volume + 0xe4) != 0];

    const uint8_t *const plane = volume + 0x20;
    const uint8_t *const dist = volume + 0x30;
    __m256 minimum = _mm256_broadcast_ps((const __m128 *)box);
    __m256 maximum = _mm256_broadcast_ps((const __m128 *)(box + 16));

    /* The longest chain leads: products, pair sums, plane sums. */
    __m256 normal = two_normals(plane, plane + 32);
    __m256 first = corner_products(normal, minimum, maximum);
    __m256i rank = operand_rank(normal, planes[0]);
    normal = two_normals(plane + 64, plane + 96);
    __m256 second = corner_products(normal, minimum, maximum);
    rank = _mm256_max_epi32(rank, operand_rank(normal, planes[1]));
    __m256 pair = _mm256_add_ps(_mm256_unpackhi_ps(first, second), _mm256_unpacklo_ps(first, second));
    normal = two_normals(plane + 128, plane + 160);
    __m256 third = corner_products(normal, minimum, maximum);
    rank = _mm256_max_epi32(rank, operand_rank(normal, planes[2]));
    __m256 third_pair = _mm256_add_ps(third, _mm256_permute_ps(third, _MM_SHUFFLE(1, 0, 3, 2)));
    /* Sums of planes 0, 2, 4 in the low half and 1, 3, 5 in the high half (lanes 0 to 2 of each). */
    __m256 sum = _mm256_add_ps(_mm256_blend_ps(pair, third_pair, 0xcc),
                               _mm256_shuffle_ps(pair, third_pair, _MM_SHUFFLE(3, 3, 3, 2)));

    /* The volume's box: [Bmax | Vmax] against [Vmin | Bmin]. */
    const __m256 bounds = load_wide(volume);
    minimum = _mm256_blend_ps(bounds, minimum, 0xf0);
    maximum = _mm256_blend_ps(maximum, bounds, 0xf0);
    const __m256 apart = _mm256_cmp_ps(maximum, minimum, _CMP_LT_OQ);
    unsigned visible = (unsigned)_mm256_testz_ps(apart, _mm256_load_ps((const float *)boxes[0]));
    rank = _mm256_max_epi32(rank, operand_rank(minimum, boxes[1]));
    rank = _mm256_max_epi32(rank, operand_rank(maximum, boxes[2]));

    __m128 low_distance = _mm_shuffle_ps(_mm_unpacklo_ps(load_vector(dist), load_vector(dist + 64)),
                                         load_vector(dist + 128), _MM_SHUFFLE(0, 0, 1, 0));
    __m128 high_distance = _mm_shuffle_ps(_mm_unpacklo_ps(load_vector(dist + 32), load_vector(dist + 96)),
                                          load_vector(dist + 160), _MM_SHUFFLE(0, 0, 1, 0));
    __m256 distance = _mm256_insertf128_ps(_mm256_castps128_ps256(low_distance), high_distance, 1);
    rank = _mm256_max_epi32(rank, operand_rank(distance, planes[3]));
    __m256 negated = _mm256_xor_ps(distance, _mm256_load_ps((const float *)planes[5]));
    __m256 outside = _mm256_cmp_ps(negated, sum, _CMP_LT_OQ);
    __m256i unsafe = _mm256_cmpgt_epi32(rank, _mm256_set1_epi32((int)HELD));

    if (!_mm256_testz_ps(outside, _mm256_load_ps((const float *)planes[4])))
        visible = 0;
    /*
     * The answer is stored before the safety branch, so that nothing waits
     * behind it; the plain C form overwrites it. With six planes or fewer the
     * first 0xe8 bytes are all that form reads.
     */
    *res = (VisBoxResult){visible, 0, VIS_BOX_DONE};
    if (_mm256_movemask_ps(_mm256_castsi256_ps(unsafe)))
        return vis_box_80029240_scalar(volume, UINT64_C(0xe8), box, fz, res);
    return 1;
}

#else

static inline __m128 load_vector(const uint8_t *p)
{
    return _mm_castsi128_ps(_mm_loadu_si128((const __m128i_u *)p));
}

/* Same zero-or-bounded-normal test as the AVX2 path. */
static inline __m128i unsafe_value(__m128 x)
{
    __m128i doubled = _mm_slli_epi32(_mm_castps_si128(x), 1);
#if defined(__SSSE3__)
    __m128i folded = _mm_abs_epi32(doubled);
#else
    __m128i sign = _mm_srai_epi32(doubled, 31);
    __m128i folded = _mm_sub_epi32(_mm_xor_si128(doubled, sign), sign);
#endif
    __m128i rank = _mm_add_epi32(folded, _mm_set1_epi32(INT_MAX));
    return _mm_cmpgt_epi32(_mm_set1_epi32(MIN_OPERAND_RANK), rank);
}

int vis_box_80029240(const uint8_t *volume, uint64_t volume_n,
                     const uint8_t *box, int fz, VisBoxResult *res)
{
    if (volume_n < UINT64_C(0xe8))
        return decline(res, VIS_BOX_RANGE);

    uint32_t count = read_word(volume + UINT64_C(0xe0));
    uint32_t boxed = read_word(volume + UINT64_C(0xe4));
    if (count >= SIGN_BIT)
        count = 0;
    if (!count && !boxed)
        return finish(res, 1, 0);
    if (count > 6)
        return vis_box_80029240_scalar(volume, volume_n, box, fz, res);

    const __m128 zero = _mm_setzero_ps();
    __m128 minimum = load_vector(box);
    __m128 maximum = load_vector(box + 16);
    __m128i bad = _mm_or_si128(unsafe_value(minimum), unsafe_value(maximum));
    if (boxed) {
        __m128 low = load_vector(volume);
        __m128 high = load_vector(volume + 16);
        bad = _mm_or_si128(bad, _mm_or_si128(unsafe_value(low), unsafe_value(high)));
        __m128 outside = _mm_or_ps(_mm_cmplt_ps(maximum, low), _mm_cmplt_ps(high, minimum));
        if (_mm_movemask_ps(outside) || !count) {
            if (_mm_movemask_epi8(bad))
                return vis_box_80029240_scalar(volume, volume_n, box, fz, res);
            return finish(res, !_mm_movemask_ps(outside), 0);
        }
    }

    __m128 largest = zero;
    for (uint32_t i = 0; i < count; ++i) {
        const uint8_t *plane = volume + 0x20 + 32 * i;
        __m128 normal = load_vector(plane);
        __m128 distance = _mm_castsi128_ps(_mm_set1_epi32((int)read_word(plane + 16)));
#if defined(__SSE4_1__)
        __m128 corner = _mm_blendv_ps(minimum, maximum, normal);
#else
        __m128 use_max = _mm_castsi128_ps(_mm_srai_epi32(_mm_castps_si128(normal), 31));
        __m128 corner = _mm_or_ps(_mm_and_ps(use_max, maximum), _mm_andnot_ps(use_max, minimum));
#endif
        __m128 product = _mm_mul_ps(normal, corner);
        __m128 pair = _mm_add_ps(product, _mm_movehl_ps(product, product));
        __m128 sum = _mm_add_ss(pair, _mm_shuffle_ps(pair, pair, _MM_SHUFFLE(1, 1, 1, 1)));
        __m128 value = _mm_add_ss(sum, distance);
        largest = _mm_max_ss(largest, value);
        bad = _mm_or_si128(bad, _mm_or_si128(unsafe_value(normal), unsafe_value(distance)));
    }

    if (_mm_movemask_epi8(bad))
        return vis_box_80029240_scalar(volume, volume_n, box, fz, res);
    return finish(res, !_mm_comigt_ss(largest, zero), 0);
}

#endif

#else

int vis_box_80029240(const uint8_t *volume, uint64_t volume_n,
                     const uint8_t *box, int fz, VisBoxResult *res)
{
    return vis_box_80029240_scalar(volume, volume_n, box, fz, res);
}

#endif
