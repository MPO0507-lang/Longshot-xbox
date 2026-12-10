/* anim_pose.c: host kernels for two pieces of the pose evaluator's bone-modifier routine (SPEC.md, INTERFACE.md):
   the driver-list sum with the fill of a bone's three angle inputs, and the descendant scan. */
#include <stdint.h>
#include <string.h>
#include <immintrin.h>
#include "anim_pose.h"
#ifdef __FMA__
#include "pose_libm.h"
#endif
#if defined(__clang__)
#pragma clang fp contract(off)
#endif

#define LIKELY(x) __builtin_expect(!!(x), 1)
#define UNLIKELY(x) __builtin_expect(!!(x), 0)
#define STACK_BELOW 4096u
#define STACK_LEN (4096u + 0x2C0u)

static const uint8_t zpage[4096 + 64];   /* what a failed request reads (the call is declined anyway) */

/* ------------------------------------------------------------------------------------------------------------ */
/* Guest reads. A page the loop reads a byte of is asked for whole, once a call, and kept in a small direct-mapped
   cache (the read rule: a range on the same page as a byte the loop reads). A page that meets the loop's stack region,
   or cannot be had whole, falls back to the field alone. */

#define PC_N 16

typedef struct {
    PoseRange range;
    uint64_t slo;          /* the loop's stack region [slo, slo + STACK_LEN) */
    PoseWrite *w;
    uint32_t nw, room;
    int why;
    uint64_t page[PC_N];
    uintptr_t bias[PC_N];  /* host address minus guest address */
} Base;

static inline void fail(Base *B, int r) { if (!B->why) B->why = r; }
static inline int meets(uint64_t a, uint64_t n, uint64_t lo, uint64_t len) { return a - lo < len || lo - a < n; }
static inline int decline(int *why, int r) { *why = r; return 0; }

static void base_init(Base *B, PoseRange range, uint64_t stack, PoseWrite *w, uint32_t room)
{
    B->range = range;
    B->slo = stack - STACK_BELOW;
    B->w = w;
    B->nw = 0;
    B->room = room;
    B->why = 0;
    memset(B->page, 0xFF, sizeof(B->page));   /* no page */
}

static const uint8_t *req(Base *B, uint64_t at, uint64_t n)
{
    const uint8_t *h = B->range(at, n);
    if (UNLIKELY(!h)) { fail(B, POSE_RANGE); return zpage; }
    if (UNLIKELY(meets(at, n, B->slo, STACK_LEN))) fail(B, POSE_ALIAS);
    return h;
}

static __attribute__((noinline)) const uint8_t *page_miss(Base *B, uint64_t at)
{
    uint64_t pg = at & ~(uint64_t)4095;
    if (!meets(pg, 4096, B->slo, STACK_LEN)) {
        const uint8_t *h = B->range(pg, 4096);
        if (h) {
            unsigned i = (at >> 12) & (PC_N - 1);
            B->page[i] = at >> 12;
            B->bias[i] = (uintptr_t)h - pg;
            return h + (at - pg);
        }
    }
    return NULL;
}

static inline const uint8_t *page_ptr(Base *B, uint64_t at)
{
    uint64_t pg = at >> 12;
    unsigned i = pg & (PC_N - 1);
    if (LIKELY(B->page[i] == pg)) return (const uint8_t *)(B->bias[i] + at);
    return page_miss(B, at);
}

static inline const uint8_t *wraw(Base *B, uint64_t at, uint32_t n)
{
    if (LIKELY((at & 4095u) + n <= 4096u)) {
        const uint8_t *p = page_ptr(B, at);
        if (LIKELY(p)) return p;
    }
    return req(B, at, n);
}

/* a structural read after one of the call's own writes over it is declined */
static void wchk(Base *B, uint64_t at, uint64_t n)
{
    for (uint32_t i = 0; i < B->nw; i++)
        if (meets(at, n, B->w[i].at, B->w[i].n)) { fail(B, POSE_ALIAS); return; }
}

static inline const uint8_t *wget(Base *B, uint64_t at, uint32_t n)
{
    const uint8_t *r = wraw(B, at, n);
    if (UNLIKELY(B->nw != 0)) wchk(B, at, n);
    return r;
}

/* a read that sees the call's own earlier writes (cache inputs and cache flag bytes) */
static __attribute__((unused)) void ovl(Base *B, uint64_t at, uint32_t n, void *dst)
{
    uint8_t *d = (uint8_t *)dst;
    memcpy(d, wraw(B, at, n), n);
    for (uint32_t i = 0; i < B->nw; i++) {
        const PoseWrite *w = &B->w[i];
        for (uint32_t k = 0; k < n; k++) {
            uint64_t q = at + k - w->at;
            if (q < w->n) d[k] = w->bytes[q];
        }
    }
}

static inline __attribute__((unused)) uint8_t cache_flag(Base *B, uint64_t at)
{
    for (uint32_t i = B->nw; i != 0;) {
        const PoseWrite *w = &B->w[--i];
        uint64_t off = at - w->at;
        if (off < w->n) return w->bytes[off];
    }
    return *wraw(B, at, 1);
}

static inline uint8_t g8(Base *B, uint64_t at) { return *wget(B, at, 1); }
static inline __attribute__((unused)) uint16_t g16(Base *B, uint64_t at) { uint16_t v; memcpy(&v, wget(B, at, 2), 2); return v; }
static inline uint32_t g32(Base *B, uint64_t at) { uint32_t v; memcpy(&v, wget(B, at, 4), 4); return v; }
static inline uint64_t g64(Base *B, uint64_t at) { uint64_t v; memcpy(&v, wget(B, at, 8), 8); return v; }
static inline __attribute__((unused)) float gfl(Base *B, uint64_t at) { float v; memcpy(&v, wget(B, at, 4), 4); return v; }
static inline __attribute__((unused)) float ldf(const uint8_t *p) { float v; memcpy(&v, p, 4); return v; }

static inline uint64_t pick(int64_t i, uint32_t n) { return (uint32_t)i < n ? (uint64_t)i : 0; }

/* A view: the host pointer of an object whose fields [obj + lo, obj + lo + n) lie on one page (asked for at once, by
   the rule's same-page clause) and are not under one of the call's own writes; NULL otherwise, and then each field is
   read on its own (g8 to g64). A view is made again after each write. */
static inline const uint8_t *view(Base *B, uint64_t obj, uint64_t lo, uint32_t n)
{
    uint64_t at = obj + lo;
    if (UNLIKELY((at & 4095u) + n > 4096u)) return NULL;
    const uint8_t *p = page_ptr(B, at);
    if (UNLIKELY(!p)) return NULL;
    if (UNLIKELY(B->nw != 0))
        for (uint32_t i = 0; i < B->nw; i++)
            if (meets(at, n, B->w[i].at, B->w[i].n)) return NULL;
    return (const uint8_t *)((uintptr_t)p - (uintptr_t)lo);
}
static inline uint8_t v8(Base *B, const uint8_t *v, uint64_t obj, uint64_t off) { return LIKELY(v != NULL) ? v[off] : g8(B, obj + off); }
static inline uint32_t v32(Base *B, const uint8_t *v, uint64_t obj, uint64_t off)
{
    uint32_t x;
    if (LIKELY(v != NULL)) { memcpy(&x, v + off, 4); return x; }
    return g32(B, obj + off);
}
static inline uint64_t v64(Base *B, const uint8_t *v, uint64_t obj, uint64_t off)
{
    uint64_t x;
    if (LIKELY(v != NULL)) { memcpy(&x, v + off, 8); return x; }
    return g64(B, obj + off);
}

/* SPEC 1.4: handle at obj + 0x10 */
static int live(Base *B, uint64_t obj)
{
    if (!g64(B, obj + 0x10)) return 0;
    uint64_t e = g64(B, obj + 0x18);
    if (!e) return 0;
    uint32_t gen = g32(B, obj + 0x20);
    if (g32(B, e + 0xC) != gen) return 0;
    return g64(B, e) != 0;
}

/* the property's own field may be used: its flag's bit 0, or a parent handle that is not live (else a decline) */
static inline __attribute__((unused)) int prop_own(Base *B, const uint8_t *v, uint64_t obj, uint32_t flag)
{
    if (!(v8(B, v, obj, flag) & 1) && live(B, obj)) { fail(B, POSE_PARENT); return 0; }
    return 1;
}

/* ------------------------------------------------------------------------------------------------------------ */
/* Segmented lists (SPEC 1.5) */

#define CHAIN_MAX 64
typedef struct {
    int k;
    uint64_t seg[CHAIN_MAX + 1];
    uint32_t after[CHAIN_MAX + 1];
} Chain;

static void chain_build(Base *B, uint64_t s0, uint64_t nx, Chain *ch)
{
    uint32_t cnt[CHAIN_MAX + 1];
    int k = 0;
    ch->seg[0] = s0;
    while (nx && !B->why) {
        if (k == CHAIN_MAX) { fail(B, POSE_ROOM); break; }
        k++;
        ch->seg[k] = nx;
        const uint8_t *sv = view(B, nx, 8, 0x18);
        cnt[k] = v32(B, sv, nx, 8);
        nx = v64(B, sv, nx, 0x18);
    }
    ch->k = k;
    uint32_t s = 0;
    for (int t = k; t >= 1; t--) { s += cnt[t]; ch->after[t - 1] = s; }
}

static uint64_t chain_slot(Base *B, const uint8_t *v, uint64_t obj, const Chain *ch, int64_t idx)
{
    for (int t = 0;; t++) {
        int64_t a = 0;
        if (t == ch->k || (a = (int32_t)ch->after[t]) <= idx) {
            uint64_t arr = t ? g64(B, ch->seg[t] + 0x10) : v64(B, v, obj, ch->seg[0] - obj + 0x10);
            return t == ch->k ? arr + 8 * (uint64_t)idx : arr + 8 * (uint64_t)(uint32_t)(idx - a);
        }
    }
}

#ifdef __FMA__
static __attribute__((noinline)) uint64_t setup_slot(Base *B, const uint8_t *v,
                                                     uint64_t holder, uint64_t next, int32_t bone)
{
    Chain chain;
    chain_build(B, holder + 0x88, next, &chain);
    return B->why ? 0 : chain_slot(B, v, holder, &chain, bone);
}
#endif

/* ------------------------------------------------------------------------------------------------------------ */
/* The float class (SPEC 1.2): classify batches of operands and results. */

/* Bounds for one driver, including a fill and up to 85 three-float keys. */
#define DRIVER_OPERANDS 128
#define DRIVER_RESULTS 208
#define OBUF (DRIVER_OPERANDS + 64)
#define RBUF (2 * DRIVER_RESULTS)

#ifdef __AVX2__
/* the largest magnitude seen (bits), and the smallest nonzero magnitude less one, for results and for operands */
typedef struct { __m256i mx, mnr, mno; } Cls;
static inline void cls_init(Cls *c)
{
    c->mx = _mm256_setzero_si256();
    c->mnr = c->mno = _mm256_set1_epi32(-1);
}
static inline __m256i cls_fold(__m256i *mx, __m256i mn, float *b, float *e)
{
    _mm256_storeu_ps(e, _mm256_setzero_ps());
    const __m256i msk = _mm256_set1_epi32(0x7fffffff), one = _mm256_set1_epi32(1);
    __m256i m = *mx;
    for (; b < e; b += 8) {
        __m256i a = _mm256_and_si256(_mm256_castps_si256(_mm256_loadu_ps(b)), msk);
        m = _mm256_max_epu32(m, a);
        mn = _mm256_min_epu32(mn, _mm256_sub_epi32(a, one));
    }
    *mx = m;
    return mn;
}
static inline void cls_add(Cls *c, float *rb, float *re, float *ob, float *oe)
{
    c->mnr = cls_fold(&c->mx, c->mnr, rb, re);
    c->mno = cls_fold(&c->mx, c->mno, ob, oe);
}
static inline uint32_t hred(__m256i v, int max)
{
    __m128i x = max ? _mm_max_epu32(_mm256_castsi256_si128(v), _mm256_extracti128_si256(v, 1))
                    : _mm_min_epu32(_mm256_castsi256_si128(v), _mm256_extracti128_si256(v, 1));
    __m128i y = _mm_shuffle_epi32(x, 0x4E);
    x = max ? _mm_max_epu32(x, y) : _mm_min_epu32(x, y);
    y = _mm_shuffle_epi32(x, 0xB1);
    x = max ? _mm_max_epu32(x, y) : _mm_min_epu32(x, y);
    return (uint32_t)_mm_cvtsi128_si32(x);
}
/* SPEC 1.2 rules 1 and 2 over everything gathered */
static inline int cls_bad(Cls *c, int fz)
{
    if (hred(c->mx, 1) >= 0x7f800000u) return 1;
    return fz && (hred(c->mnr, 0) < 0x800000u || hred(c->mno, 0) < 0x7fffffu);
}
#else
typedef struct { __m128i acc; int32_t olim, rlim; } Cls;
static inline void cls_init(Cls *c) { c->acc = _mm_setzero_si128(); }
static inline void cls_fold(Cls *c, float *b, float *e, int32_t lim)
{
    _mm_storeu_ps(e, _mm_setzero_ps());
    const __m128i msk = _mm_set1_epi32(0x7fffffff), big = _mm_set1_epi32(0x7f7fffff), L = _mm_set1_epi32(lim);
    const __m128i z = _mm_setzero_si128();
    __m128i acc = c->acc;
    for (; b < e; b += 4) {
        __m128i a = _mm_and_si128(_mm_castps_si128(_mm_loadu_ps(b)), msk);
        acc = _mm_or_si128(acc, _mm_cmpgt_epi32(a, big));
        acc = _mm_or_si128(acc, _mm_and_si128(_mm_cmpgt_epi32(a, z), _mm_cmpgt_epi32(L, a)));
    }
    c->acc = acc;
}
static inline void cls_add(Cls *c, float *rb, float *re, float *ob, float *oe)
{
    cls_fold(c, rb, re, c->rlim);
    cls_fold(c, ob, oe, c->olim);
}
static inline int cls_bad(Cls *c, int fz) { (void)fz; return _mm_movemask_epi8(c->acc) != 0; }
#endif

typedef struct { float *r, *o; } Acc;

/* ------------------------------------------------------------------------------------------------------------ */
/* The sum */

typedef struct {
    Base B;
    uint64_t state, sk;
    const uint8_t *sv;     /* view of the state's fields +0x08 to +0x6F */
    Chain chl;
} Sum;

static inline const uint8_t *state_view(Sum *S) { return view(&S->B, S->state, 8, 0x68); }

#ifdef __FMA__

#define FMA(a, b, c) __builtin_fmaf((a), (b), (c))
static inline float fsqrt(float x) { return _mm_cvtss_f32(_mm_sqrt_ss(_mm_set_ss(x))); }
static inline __attribute__((always_inline)) float rec(float **p, float v) { **p = v; (*p)++; return v; }
#define R(e) rec(&r, (e))
#define O(e) rec(&o, (e))

/* In the accepted float class, section 5.4 reaches atan2 with x > 0. */
static inline float atan2_positive(float y, float x, uint32_t abs_y)
{
    uint32_t ix = pose_bits(x);
    if (!abs_y || ix == 0x3f800000u) return pose_atanf(y);
    if (ix + (26u << 23) < abs_y) return __builtin_copysignf(0x1.921fb6p+0f, y);
    return pose_atanf(y / x);
}

typedef struct { float x, y, z, w; } Q4;

static inline __m128 qvec(Q4 q)
{
    __m128 v;
    memcpy(&v, &q, sizeof(v));
    return v;
}

static inline Q4 qcomponents(__m128 v)
{
    Q4 q;
    memcpy(&q, &v, sizeof(q));
    return q;
}

static inline __m128 record4(float **pr, __m128 v)
{
    _mm_storeu_ps(*pr, v);
    *pr += 4;
    return v;
}

static inline __m128 record3(float **pr, __m128 v)
{
    _mm_storeu_ps(*pr, v);
    *pr += 3;
    return v;
}

static inline __attribute__((always_inline)) Q4 qmul(float **pr, Q4 P, Q4 Q)
{
    /* The lanes are x, y, z, w. Keep each component's product and three
       successive fused operations in the order specified in section 5.2. */
    const __m128 sign13 = _mm_castsi128_ps(_mm_set_epi32(INT32_MIN, 0, INT32_MIN, 0));
    const __m128 sign23 = _mm_castsi128_ps(_mm_set_epi32(INT32_MIN, INT32_MIN, 0, 0));
    const __m128 sign03 = _mm_castsi128_ps(_mm_set_epi32(INT32_MIN, 0, 0, INT32_MIN));
    __m128 q = qvec(Q);
    __m128 t = _mm_mul_ps(_mm_set1_ps(P.x), _mm_shuffle_ps(q, q, _MM_SHUFFLE(0, 1, 2, 3)));
    t = record4(pr, _mm_xor_ps(t, sign13));
    t = record4(pr, _mm_fmadd_ps(_mm_set1_ps(P.w), q, t));
    t = record4(pr, _mm_fmadd_ps(_mm_xor_ps(_mm_set1_ps(P.y), sign23),
                                _mm_shuffle_ps(q, q, _MM_SHUFFLE(1, 0, 3, 2)), t));
    t = record4(pr, _mm_fmadd_ps(_mm_xor_ps(_mm_set1_ps(P.z), sign03),
                                _mm_shuffle_ps(q, q, _MM_SHUFFLE(2, 3, 0, 1)), t));
    return qcomponents(t);
}

static inline __attribute__((always_inline)) Q4 qinv(float **pr, Q4 Q)
{
    float *r = *pr;
    Q4 out;
    float n = R(Q.x * Q.x);
    n = R(FMA(Q.w, Q.w, n)); n = R(FMA(Q.y, Q.y, n)); n = R(FMA(Q.z, Q.z, n));
    if (n <= 0x1p-23f) {
        out.x = -Q.x; out.y = -Q.y; out.z = -Q.z; out.w = Q.w;
    } else {
        float inv = R(1.0f / n);
        out = qcomponents(record4(&r, _mm_mul_ps(qvec(Q), _mm_set1_ps(inv))));
        out.x = -out.x; out.y = -out.y; out.z = -out.z;
    }
    *pr = r;
    return out;
}

/* scaled to unit length when the length is above the threshold (5.1, 5.4) */
static inline __attribute__((always_inline)) Q4 qnorm(float **pr, Q4 U)
{
    float *r = *pr;
    float l = R(U.x * U.x);
    l = R(FMA(U.w, U.w, l)); l = R(FMA(U.y, U.y, l)); l = R(FMA(U.z, U.z, l));
    l = R(fsqrt(l));
    if (l > 0x1.99999ap-44f) {
        float s = R(1.0f / l);
        U = qcomponents(record4(&r, _mm_mul_ps(qvec(U), _mm_set1_ps(s))));
    }
    *pr = r;
    return U;
}

/* model_rotation (local = 0) and local_rotation (local = 1), SPEC 2.2; skv is the skeleton's view */
static inline __attribute__((always_inline)) Q4 rot(Sum *S, const uint8_t *skv, float **po, int32_t bone, int local)
{
    Base *B = &S->B;
    const uint64_t sk = S->sk;
    Q4 q;
    uint32_t fc = v32(B, skv, sk, 0x60);
    uint64_t fa = v64(B, skv, sk, 0x68);
    if (g8(B, fa + pick(bone, fc)) & (local ? 1 : 2)) fail(B, POSE_SKELETON);
    uint32_t cnt = v32(B, skv, sk, local ? 0x20 : 0x10);
    uint64_t arr = v64(B, skv, sk, local ? 0x28 : 0x18);
    memcpy(&q, wget(B, arr + 0x1C * pick(bone, cnt), 16), 16);
    float *o = *po;
    O(q.x); O(q.y); O(q.z); O(q.w);
    *po = o;
    return q;
}

static inline int entry_usable(const uint8_t *p, int32_t *third)
{
    int16_t f0; uint16_t f1, f2;
    memcpy(&f0, p, 2); memcpy(&f1, p + 2, 2); memcpy(&f2, p + 4, 2);
    *third = (int16_t)f2;
    return !(f0 == -1 || f1 == 0xFFFF || f2 == 0xFFFF);
}

/* SPEC 5: the fill of bone b's three angle inputs */
static __attribute__((noinline)) void fill(Sum *S, Acc *A, int32_t b)
{
    Base *B = &S->B;
    const uint64_t st = S->state;
    const uint8_t *sv = S->sv;

    /* 5.1 the reference rotation G */
    uint64_t holder = g64(B, v64(B, sv, st, 0x10) + 0x150);
    const uint8_t *hv = view(B, holder, 0x98, 0x43);
    if (!prop_own(B, hv, holder, 0xDA)) return;
    uint64_t next = v64(B, hv, holder, 0xA0);
    uint64_t slot = next ? setup_slot(B, hv, holder, next, b)
                         : v64(B, hv, holder, 0x98) + 8 * (uint64_t)(int64_t)b;
    if (B->why) return;
    uint64_t setup = g64(B, slot);
    const uint8_t *uv = view(B, setup, 0x6C, 0x26);
    if (!prop_own(B, uv, setup, 0x8C)) return;
    int32_t ref_entry = (int32_t)v32(B, uv, setup, 0x7C);
    uint32_t ec = v32(B, sv, st, 0x20);
    if (B->why || (uint32_t)ref_entry >= ec) return;
    uint64_t ea = v64(B, sv, st, 0x28);
    int32_t bone;
    if (!entry_usable(wget(B, ea + 16 * (uint64_t)(int64_t)ref_entry, 6), &bone)) return;
    if (!prop_own(B, uv, setup, 0x91)) return;
    int32_t mode = (int32_t)v32(B, uv, setup, 0x6C);
    if (B->why) return;

    float *r = A->r, *o = A->o;
    Q4 G;
    const uint8_t *skv;
    if (mode == -1 || mode == -2) {
        S->sk = v64(B, sv, st, 8);
        skv = view(B, S->sk, 8, 0x68);
        G = rot(S, skv, &o, bone, mode == -2);
    } else {
        ec = v32(B, sv, st, 0x20);
        ea = v64(B, sv, st, 0x28);
        uint64_t fadr = ea + 16 * pick(mode, ec);
        int32_t fbone;
        if (!entry_usable(wget(B, fadr, 6), &fbone)) return;
        uint64_t word = g64(B, fadr);
        const uint64_t sk = S->sk = v64(B, sv, st, 8);
        skv = view(B, sk, 8, 0x68);
        int par = 0;
        if (bone >= 0) {
            uint64_t h = v64(B, skv, sk, 8);
            const uint8_t *hiv = view(B, h, 0x18, 0x10);
            int32_t bc = (int32_t)v32(B, hiv, h, 0x18);
            if (bc > bone) {
                uint64_t pa = v64(B, hiv, h, 0x20);
                int16_t up = (int16_t)g16(B, pa + 4 * (uint64_t)bone);
                if (up != -1) {
                    uint32_t idc = g32(B, h + 8);
                    uint64_t ida = g64(B, h + 0x10);
                    uint32_t id = g32(B, ida + 4 * pick(up, idc));
                    par = word == ((uint64_t)id | ((uint64_t)(uint16_t)up << 32));
                }
            }
        }
        if (B->why) return;
        if (par) {
            G = rot(S, skv, &o, bone, 1);
        } else {
            Q4 M2 = rot(S, skv, &o, fbone, 0);
            Q4 I = qinv(&r, M2);
            Q4 M1 = rot(S, skv, &o, bone, 0);
            G = qnorm(&r, qmul(&r, I, M1));
        }
    }
    if (B->why) return;

    /* 5.3 */
    uint32_t rc = v32(B, sv, st, 0x40);
    uint64_t ra = v64(B, sv, st, 0x48);
    uint32_t cc = v32(B, sv, st, 0x50);
    uint64_t ca = v64(B, sv, st, 0x58);
    uint64_t R0 = ra + 0x44 * pick(b, rc);
    uint64_t out = ca + 0x28 * pick(b, cc);
    if (meets(out, 12, R0 + 0x10, 0x34)) { fail(B, POSE_ALIAS); return; }
    Q4 P;
    float Ax, Ay, Az;
    {
        const uint8_t *p = wget(B, R0 + 0x10, 28);   /* P and A: certainly read, together */
        memcpy(&P, p, 16); memcpy(&Ax, p + 16, 4); memcpy(&Ay, p + 20, 4); memcpy(&Az, p + 24, 4);
    }
    if (B->why) return;
    O(P.x); O(P.y); O(P.z); O(P.w); O(Ax); O(Ay); O(Az);
    Q4 T = qmul(&r, P, G);
    __m128 t = qvec(T), doubled = record4(&r, _mm_add_ps(t, t));
    __m128 xyz = _mm_shuffle_ps(t, t, _MM_SHUFFLE(2, 2, 1, 0));
    Q4 px = qcomponents(record3(&r, _mm_mul_ps(xyz, _mm_shuffle_ps(doubled, doubled, 0x00))));
    Q4 pw = qcomponents(record3(&r, _mm_mul_ps(xyz, _mm_shuffle_ps(doubled, doubled, 0xFF))));
    Q4 py = qcomponents(record3(&r, _mm_mul_ps(_mm_shuffle_ps(t, t, _MM_SHUFFLE(2, 2, 2, 1)),
                                              _mm_shuffle_ps(doubled, doubled, _MM_SHUFFLE(2, 2, 1, 1)))));
    float xx = px.x, yx = px.y, zx = px.z;
    float xw = pw.x, yw = pw.y, zw = pw.z;
    float yy = py.x, zy = py.y, zz = py.z;
    float oxx = R(1.0f - xx);
    float m00 = R(R(1.0f - yy) - zz), m01 = R(yx - zw), m02 = R(zx + yw);
    float m10 = R(yx + zw), m11 = R(oxx - zz), m12 = R(zy - xw);
    float m20 = R(zx - yw), m21 = R(zy + xw), m22 = R(oxx - yy);
    __m128 axis = record3(&r, _mm_mul_ps(_mm_setr_ps(m01, m11, m21, m21), _mm_set1_ps(Ay)));
    axis = record3(&r, _mm_fmadd_ps(_mm_setr_ps(m00, m10, m20, m20), _mm_set1_ps(Ax), axis));
    axis = record3(&r, _mm_fmadd_ps(_mm_setr_ps(m02, m12, m22, m22), _mm_set1_ps(Az), axis));
    Q4 a = qcomponents(axis);
    float wx = a.x, wy = a.y, wz = a.z;
    float al = R(fsqrt(R(FMA(wz, wz, R(FMA(wx, wx, R(wy * wy)))))));
    float Vx = 0.0f, Vy = 0.0f, Vz = 0.0f;
    if (!(al <= 0x1.99999ap-44f)) {
        float sc = R(1.0f / al);
        Q4 v = qcomponents(record3(&r, _mm_mul_ps(axis, _mm_set1_ps(sc))));
        Vx = v.x; Vy = v.y; Vz = v.z;
    }
    Q4 Q;
    {
        float s01 = R(m00 + m11);
        float ww = R(R(R(m22 + s01) + 1.0f) * 0.25f);
        float sx = R(FMA(R(m11 + m22), -0.5f, ww));
        float sy = R(FMA(R(m00 + m22), -0.5f, ww));
        float sz = R(FMA(s01, -0.5f, ww));
        int br = 0;
        float c = ww;
        if (sx >= c) { c = sx; br = 1; }
        if (sy >= c) { c = sy; br = 2; }
        if (sz >= c) { c = sz; br = 3; }
        float root = R(fsqrt(c));
        float q = R(0.25f / root);
        switch (br) {
        case 0: Q.x = R(R(m21 - m12) * q); Q.y = R(R(m02 - m20) * q); Q.z = R(R(m10 - m01) * q); Q.w = root; break;
        case 1: Q.x = root; Q.y = R(R(m01 + m10) * q); Q.z = R(R(m02 + m20) * q); Q.w = R(R(m21 - m12) * q); break;
        case 2: Q.x = R(R(m10 + m01) * q); Q.y = root; Q.z = R(R(m12 + m21) * q); Q.w = R(R(m02 - m20) * q); break;
        default: Q.x = R(R(m20 + m02) * q); Q.y = R(R(m21 + m12) * q); Q.z = root; Q.w = R(R(m10 - m01) * q); break;
        }
    }

    /* 5.4 */
    float h = R(R(FMA(Az, Vz, R(FMA(Ax, Vx, R(Ay * Vy))))) + 1.0f);
    float angle_a = 0.0f, angle_b = 0.0f, twist = 0.0f;
    if (!(h <= 0x1.4p-20f)) {
        float Bx, By, Bz, Cx, Cy, Cz;
        {
            const uint8_t *pb = wget(B, R0 + 0x2C, 24);
            memcpy(&Bx, pb, 4); memcpy(&By, pb + 4, 4); memcpy(&Bz, pb + 8, 4);
            memcpy(&Cx, pb + 12, 4); memcpy(&Cy, pb + 16, 4); memcpy(&Cz, pb + 20, 4);
        }
        O(Bx); O(By); O(Bz); O(Cx); O(Cy); O(Cz);
        float kx = R(FMA(Ay, Vz, -R(Vy * Az)));
        float ky = R(FMA(Az, Vx, -R(Vz * Ax)));
        float kz = R(FMA(Ax, Vy, -R(Vx * Ay)));
        float sr = R(fsqrt(R(h + h)));
        float si = R(1.0f / sr);
        Q4 Sw;
        Sw.x = R(kx * si); Sw.y = R(ky * si); Sw.z = R(kz * si); Sw.w = R(sr * 0.5f);
        if (h <= 0x1.86ap-5f) Sw = qnorm(&r, Sw);
        float na = R(FMA(-Cz, Vz, -R(FMA(Cx, Vx, R(Vy * Cy)))));
        float nb = R(FMA(Bz, Vz, R(FMA(Bx, Vx, R(By * Vy)))));
        uint32_t ana = pose_bits(na) & 0x7fffffffu, anb = pose_bits(nb) & 0x7fffffffu;
        if ((ana && ana < 0x0D800000u) || (anb && anb < 0x0D800000u)) fail(B, POSE_VALUE);
        float ta = R(atan2_positive(na, h, ana));
        angle_a = R(ta + ta);
        float tb = R(atan2_positive(nb, h, anb));
        angle_b = R(tb + tb);
        Q4 W = qmul(&r, qinv(&r, Sw), Q);
        float c = W.w;
        if (W.w > 1.0f) c = 1.0f;
        if (W.w < -1.0f) c = -1.0f;
        float tc = R(pose_acosf(c));
        twist = R(tc + tc);
        float side = R(FMA(Az, W.z, R(FMA(Ax, W.x, R(W.y * Ay)))));
        if (side < 0.0f) twist = -twist;
        const float PI = 0x1.921fb6p+1f, TWO_PI = 0x1.921fb6p+2f;
        if (twist < -PI) {
            float wrapped = R(twist + TWO_PI);
            float back = R(wrapped + -TWO_PI);
            twist = wrapped > PI ? back : wrapped;
        } else if (twist > PI) {
            twist = R(twist + -TWO_PI);
        }
    }
    A->r = r;
    A->o = o;
    if (B->why) return;

    /* 5.5 */
    if (B->room - B->nw < 2) { fail(B, POSE_ROOM); return; }
    PoseWrite *w1 = &B->w[B->nw];
    w1->at = out;
    w1->n = 12;
    memcpy(w1->bytes, &angle_a, 4); memcpy(w1->bytes + 4, &angle_b, 4); memcpy(w1->bytes + 8, &twist, 4);
    B->nw++;
    /* The existing view covers these fields unless the new write overlaps. */
    const uint8_t *after = meets(out, 12, st + 0x60, 0x10) ? NULL : sv;
    uint32_t fc = v32(B, after, st, 0x60);
    uint64_t fa = v64(B, after, st, 0x68);
    uint64_t fb = fa + pick(b, fc);
    uint8_t v = cache_flag(B, fb);
    PoseWrite *w2 = &B->w[B->nw];
    w2->at = fb;
    w2->n = 1;
    w2->bytes[0] = (uint8_t)(v | 1u);
    B->nw++;
}

static inline const uint8_t *after_fill(Base *B, const uint8_t *v, uint64_t at, uint32_t n)
{
    /* Earlier writes were checked when the view was built. The last two
       runs are the only changes since then. */
    const PoseWrite *angles = &B->w[B->nw - 2];
    const PoseWrite *flag = &B->w[B->nw - 1];
    return meets(at, n, angles->at, 12) || meets(at, n, flag->at, 1) ? NULL : v;
}

/* SPEC 4 */
static float curve(Sum *S, Acc *A, int32_t ck, uint32_t n, uint64_t keys, float x)
{
    Base *B = &S->B;
    const int64_t K = ck == 11 ? 16 : 12, so = ck == 11 ? 12 : 8;
    const int64_t m = ck == 11 ? n >> 2 : n / 3;
    const int64_t e = K * m;                               /* end - keys */
    const int64_t lo = m ? 0 : -K, hi = m ? e + 4 : 12;    /* every key float the evaluation may read */
    const uint8_t *kv = view(B, keys, (uint64_t)lo, (uint32_t)(hi - lo));
    float *r = A->r, *o = A->o, res;
#define KEY(off) (LIKELY(kv != NULL) ? ldf(kv + (off)) : gfl(B, keys + (uint64_t)(off)))
    float p0 = KEY(0);
    O(p0);
    if (x <= p0) {
        float v = KEY(4), s = KEY(8);
        O(v); O(s);
        res = R(FMA(-R(p0 - x), s, v));
        goto done;
    }
    float pl = KEY(e - K);
    O(pl);
    if (x >= pl) {
        float v = KEY(e - K + 4), s = KEY(e - K + so);
        O(v); O(s);
        res = R(FMA(-R(pl - x), s, v));
        goto done;
    }
    {
        float pa = p0, pj = 0.0f;
        int64_t j;
        for (j = 1; j <= m; j++) {
            pj = KEY(K * j);
            O(pj);
            if (x < pj) break;
            pa = pj;
        }
        if (j > m) { res = 0.0f; goto done; }
        int64_t ka = K * (j - 1), kb = K * j;
        float va = KEY(ka + 4), ga = KEY(ka + so), vb = KEY(kb + 4), gb = KEY(kb + 8);
        O(va); O(ga); O(vb); O(gb);
        float width = R(pj - pa);
        float u = R(R(x - pa) / width);
        float dbl = R(u * R(u + u));
        float c = R(u * R(u * 3.0f));
        float ee = R(u * R(u * -2.0f));
        float sq = R(u * u);
        float ha = R(R(FMA(dbl, u, -c)) + 1.0f);
        float hb = R(FMA(ee, u, c));
        float hc = R(u + R(FMA(sq, u, -dbl)));
        float hd = R(FMA(sq, u, -sq));
        float t = R(FMA(va, ha, R(vb * hb)));
        t = R(FMA(ga, R(width * hc), t));
        res = R(FMA(gb, R(width * hd), t));
    }
#undef KEY
done:
    A->r = r;
    A->o = o;
    return res;
}

/* SPEC 3 steps 6 and 7 for a driver whose input kind is 0 to 8 */
static float drive(Sum *S, Acc *A, uint64_t d, const uint8_t *dv, int32_t src, int32_t kind)
{
    static const uint8_t offs[9] = {0x08, 0x00, 0x04, 0x0C, 0x10, 0x14, 0x18, 0x1C, 0x20};
    Base *B = &S->B;
    const uint64_t st = S->state;
    const unsigned bit = (unsigned)kind / 3u;
    uint64_t fa = v64(B, S->sv, st, 0x68);
    uint8_t fl = cache_flag(B, fa + (uint64_t)(int64_t)src);
    if (B->why) return 0.0f;
    if (!((fl >> bit) & 1u)) {
        if (bit) { fail(B, POSE_KIND); return 0.0f; }
        uint32_t nw = B->nw;
        fill(S, A, src);
        if (B->why) return 0.0f;
        if (B->nw != nw) {
            S->sv = after_fill(B, S->sv, st + 8, 0x68);
            dv = after_fill(B, dv, d + 0x40, 0x23);
        }
    }
    uint32_t cc = v32(B, S->sv, st, 0x50);
    uint64_t ca = v64(B, S->sv, st, 0x58);
    uint64_t xa = ca + 0x28 * pick(src, cc) + offs[kind];
    float x;
    if (LIKELY(B->nw == 0)) {
        memcpy(&x, wraw(B, xa, 4), 4);
    } else {
        /* The latest fill's angle write can fully supply this input. */
        const PoseWrite *angles = &B->w[B->nw - 2];
        const PoseWrite *flag = &B->w[B->nw - 1];
        uint64_t off = xa - angles->at;
        if (off <= 8 && !meets(xa, 4, flag->at, 1)) memcpy(&x, angles->bytes + off, 4);
        else ovl(B, xa, 4, &x);
    }
    *A->o++ = x;
    if (!prop_own(B, dv, d, 0x62)) return 0.0f;
    int32_t ck = (int32_t)v32(B, dv, d, 0x40);
    uint32_t n = v8(B, dv, d, 0x48);
    uint64_t keys = v64(B, dv, d, 0x50);
    if (B->why) return 0.0f;
    if (ck != 10 && ck != 11) { fail(B, POSE_CURVE); return 0.0f; }
    return curve(S, A, ck, n, keys, x);
}
#endif /* __FMA__ */

static __attribute__((noinline)) int driver_sum(const PoseSumCall *call, uint32_t *sum, uint32_t *write_count, int *why)
{
    *sum = 0;
    *write_count = 0;
    if (call->count == 0) { *why = POSE_DONE; return 1; }
    Sum S;
    Base *B = &S.B;
    base_init(B, call->range, call->stack, call->writes, call->room);
    S.sk = 0;
    const uint64_t st = S.state = call->state, L = call->list;
    float ob[OBUF + 8], rb[RBUF + 8];
    Acc A = {rb, ob};
    Cls cls;
    cls_init(&cls);
#ifndef __AVX2__
    cls.olim = call->fz ? 0x800000 : 0;
    cls.rlim = call->fz ? 0x800001 : 0;
#endif
    float total = 0.0f;
    uint32_t prep_nw = UINT32_MAX;
    const uint8_t *lv = NULL;
    const uint8_t *slots = NULL;
    uint64_t arr = 0, next = 0;
    uint32_t fc = 0;
    for (uint32_t i = 0; i < call->count; i++) {
        if (B->nw != prep_nw) {
            /* step 1 and the list's chain: the same every driver, read again only after a write */
            prep_nw = B->nw;
            lv = view(B, L, 0x48, 0x27);
            if (!(v8(B, lv, L, 0x6E) & 1) && live(B, L)) fail(B, POSE_LINK);
            if (B->why) break;
            next = v64(B, lv, L, 0x50);
            if (next) {
                chain_build(B, L + 0x38, next, &S.chl);
            } else {
                arr = v64(B, lv, L, 0x48);
                if (call->count <= 512) slots = view(B, arr, 0, 8 * call->count);
            }
            S.sv = state_view(&S);
            fc = v32(B, S.sv, st, 0x60);
            if (B->why) break;
        }
        uint64_t d = next ? g64(B, chain_slot(B, lv, L, &S.chl, (int64_t)i))
                          : v64(B, slots, arr, 8 * (uint64_t)i);
        const uint8_t *dv = view(B, d, 0x40, 0x23);
        uint8_t src_flag = v8(B, dv, d, 0x60);
        uint8_t kind_flag = v8(B, dv, d, 0x61);
        if (!(src_flag & kind_flag & 1) && live(B, d)) {
            fail(B, POSE_PARENT);
            break;
        }
        int32_t src = (int32_t)v32(B, dv, d, 0x5C);
        if (B->why) break;
        float value = 0.0f;
        if ((uint32_t)src < fc) {
            int32_t kind = (int32_t)v32(B, dv, d, 0x58);
            if ((uint32_t)kind <= 8u) {
#ifdef __FMA__
                value = drive(&S, &A, d, dv, src, kind);
                if (B->why) break;
#else
                fail(B, POSE_BUILD);
                break;
#endif
            }
        }
        total = total + value;
        *A.r++ = total;
        if (UNLIKELY(A.r > rb + RBUF - DRIVER_RESULTS || A.o > ob + OBUF - DRIVER_OPERANDS)) {
            cls_add(&cls, rb, A.r, ob, A.o);
            A = (Acc){rb, ob};
        }
    }
    if (B->why) return decline(why, B->why);
    cls_add(&cls, rb, A.r, ob, A.o);
    if (cls_bad(&cls, call->fz)) return decline(why, POSE_VALUE);
    for (uint32_t k = 0; k < B->nw; k++) {
        const PoseWrite *w = &B->w[k];
        if (meets(w->at, w->n, B->slo, STACK_LEN)) return decline(why, POSE_ALIAS);
        if (!call->store(w->at, w->n)) return decline(why, POSE_STORE);
    }
    uint32_t bits;
    memcpy(&bits, &total, 4);
    *sum = bits;
    *write_count = B->nw;
    *why = POSE_DONE;
    return 1;
}

int anim_pose_driver_sum(const PoseSumCall *call, uint32_t *sum, uint32_t *write_count, int *why)
{
#ifdef __FMA__
    if (call->fz && call->count) {
        /* Gradual underflow lets classification see the rounded magnitude even
           when flushing would have produced zero. Restore the caller's flags. */
        unsigned csr = _mm_getcsr();
        _mm_setcsr(csr & ~(_MM_FLUSH_ZERO_MASK | _MM_DENORMALS_ZERO_MASK));
        int done = driver_sum(call, sum, write_count, why);
        _mm_setcsr(csr);
        return done;
    }
#endif
    return driver_sum(call, sum, write_count, why);
}

/* ------------------------------------------------------------------------------------------------------------ */
/* SPEC 6: the descendant scan */

static inline uint32_t flag_bits32(const uint8_t *p, int shift)
{
#ifdef __AVX2__
    __m256i v = _mm256_loadu_si256((const __m256i *)p);
    return (uint32_t)_mm256_movemask_epi8(_mm256_slli_epi16(v, shift));
#else
    __m128i a = _mm_loadu_si128((const __m128i *)p);
    __m128i b = _mm_loadu_si128((const __m128i *)(p + 16));
    return (uint32_t)_mm_movemask_epi8(_mm_slli_epi16(a, shift)) |
           ((uint32_t)_mm_movemask_epi8(_mm_slli_epi16(b, shift)) << 16);
#endif
}

static inline void scan_run(PoseWrite *w, uint64_t at, unsigned n)
{
    w->at = at;
    w->n = n;
    memset(w->bytes, 2, sizeof(w->bytes));
}

static int scan_runs(const uint8_t *buf, uint64_t at, unsigned len,
                     PoseWrite *w, unsigned *nr, unsigned room)
{
    while (len) {
        unsigned block = len < 64 ? len : 64;
        uint64_t mask = flag_bits32(buf, 5);
        if (block > 32) mask |= (uint64_t)flag_bits32(buf + 32, 5) << 32;
        if (block < 64) mask &= (UINT64_C(1) << block) - 1;
        unsigned pos = 0;
        while (mask) {
            unsigned skip = __builtin_ctzll(mask);
            pos += skip;
            if (len > 64 && pos > 52) { block = pos; break; }
            mask >>= skip;
            unsigned n = __builtin_ctzll(~mask | (UINT64_C(1) << 12));
            if (*nr >= room) return 0;
            scan_run(&w[(*nr)++], at + pos, n);
            mask >>= n;
            pos += n;
        }
        buf += block;
        at += block;
        len -= block;
    }
    return 1;
}

static inline int scan_flags_overlap(uint64_t fl, uint64_t span, uint64_t sk,
                                     int64_t last, uint64_t h, uint64_t pe, uint64_t pelen)
{
    return meets(fl, span, sk + 8, 8) || meets(fl, span, sk + 0x60, 0x11) ||
           (last >= 0 && meets(fl, span, h + 0x18, 0x10)) ||
           (pelen && meets(fl, span, pe, pelen));
}

static __attribute__((noinline)) int scan_general(Base *B, const PoseScanCall *call,
                                                  int64_t last, uint32_t fc, uint64_t fa,
                                                  uint64_t h, uint64_t pe, uint64_t pelen,
                                                  const uint8_t *par, int64_t jE)
{
    const int64_t first = call->first;
    const int64_t j0 = first > 0 ? first : 0;
    const uint64_t sk = call->skeleton;
    uint32_t nr = 0;
    PoseWrite *w = call->writes;
    /* the flag bytes used */
    int64_t lo = INT64_MAX, hi = -1;
    if (first < 0 || last >= (int64_t)fc) lo = hi = 0;
    {
        int64_t b = last < (int64_t)fc - 1 ? last : (int64_t)fc - 1;
        if (j0 <= b) { if (j0 < lo) lo = j0; if (b > hi) hi = b; }
    }
    if (par) {
        for (int64_t j = j0; j <= jE; j++) {
            int16_t up;
            memcpy(&up, par + 4 * (j - j0), 2);
            if (up == -1) continue;
            int64_t pi = (int64_t)pick(up, fc);
            if (pi < lo) lo = pi;
            if (pi > hi) hi = pi;
        }
    }
    const uint64_t span = (uint64_t)(hi - lo) + 1;
    if (span > 4096u) return -POSE_ROOM;
    const uint64_t fl = fa + (uint64_t)lo;
    if (scan_flags_overlap(fl, span, sk, last, h, pe, pelen)) return -POSE_ALIAS;
    const uint8_t *src = wraw(B, fl, (uint32_t)span);
    if (B->why) return -B->why;
    uint8_t buf[4096 + 31];
    memcpy(buf, src, span);
    memset(buf + span, 0, 31);

    /* pass 1 */
    if (par) {
        for (int64_t j = j0; j <= jE; j++) {
            int16_t up;
            memcpy(&up, par + 4 * (j - j0), 2);
            if (up == -1) continue;
            if (buf[(int64_t)pick(up, fc) - lo] & 4) {
                uint8_t *pj = &buf[(int64_t)pick(j, fc) - lo];
                if (*pj & 1) return -POSE_SKELETON;
                *pj |= 4;
            }
        }
    }
    /* pass 2 */
    int64_t begin = j0;
    const int64_t end = last < (int64_t)fc - 1 ? last : (int64_t)fc - 1;
    if ((first < 0 || last >= (int64_t)fc) && (begin > 0 || end < 0)) {
        if (begin == 1 && begin <= end) {
            begin = 0;
        } else if (buf[0] & 4) {      /* Out-of-range visits all use flag zero. */
            if (!call->room) return -POSE_ROOM;
            scan_run(&w[nr++], fa, 1);
        }
    }
    if (begin <= end && !scan_runs(buf + (begin - lo), fa + (uint64_t)begin,
                                   (unsigned)(end - begin + 1), w, &nr, call->room))
        return -POSE_ROOM;
    return (int)nr;
}

int anim_pose_descendant_scan(const PoseScanCall *call, uint32_t *write_count, int *why)
{
    Base B;
    base_init(&B, call->range, call->stack, call->writes, call->room);
    *write_count = 0;
    const int64_t first = call->first;
    if (first < INT32_MIN || first > INT32_MAX) return decline(why, POSE_ROOM);
    const uint32_t nv = call->count - (uint32_t)first;
    if (nv == 0 || nv > 4096u) return decline(why, POSE_ROOM);
    const int64_t last = first + (int64_t)nv - 1;
    const uint64_t sk = call->skeleton;
    const uint8_t *fields = wraw(&B, sk + 0x60, 16);
    uint32_t fc;
    uint64_t fa;
    memcpy(&fc, fields, 4);
    memcpy(&fa, fields + 8, 8);
    if (B.why) return decline(why, B.why);
    if (fc >= 0x80000000u) return decline(why, POSE_ROOM);

    const int64_t j0 = first > 0 ? first : 0;
    int64_t jE = -1;
    uint64_t h = 0, pe = 0, pelen = 0;
    const uint8_t *par = NULL;
    if (last >= 0) {
        h = g64(&B, sk + 8);
        const int32_t bc = (int32_t)g32(&B, h + 0x18);
        jE = last < (int64_t)bc - 1 ? last : (int64_t)bc - 1;
        if (jE >= j0) {
            uint64_t pa = g64(&B, h + 0x20);
            if (B.why) return decline(why, B.why);
            pe = pa + 4 * (uint64_t)j0;
            pelen = 4 * (uint64_t)(jE - j0) + 2;
            par = wraw(&B, pe, (uint32_t)pelen);
        }
        if (B.why) return decline(why, B.why);
    }

    if ((last >= 0 && (sk + 0x70) - (h + 0x18) < 0x10) ||
        (pelen && (sk + 0x70) - pe < pelen))
        return decline(why, POSE_ALIAS);
    uint32_t nr = 0;
    PoseWrite *w = call->writes;

    /* A small, page-local flag array fits in a word. Use it only when the
       entire array is disjoint from the structure and stack. */
    if (first >= 0 && last < (int64_t)fc && fc <= 64) {
        unsigned width = fc <= 32 ? 32 : 64;
        if ((fa & 4095u) + width <= 4096u &&
            !meets(fa, width, B.slo, STACK_LEN) &&
            !scan_flags_overlap(fa, fc, sk, last, h, pe, pelen)) {
            uint64_t pg = fa >> 12;
            unsigned i = pg & (PC_N - 1);
            const uint8_t *flags = B.page[i] == pg
                ? (const uint8_t *)(B.bias[i] + fa) : B.range(fa, width);
            if (flags) {
                uint64_t marks = flag_bits32(flags, 5);
                uint64_t stale = flag_bits32(flags, 7), propagated = 0;
                if (width == 64) {
                    marks |= (uint64_t)flag_bits32(flags + 32, 5) << 32;
                    stale |= (uint64_t)flag_bits32(flags + 32, 7) << 32;
                }
                for (int32_t j = (int32_t)first; j <= (int32_t)jE; j++) {
                    int16_t up;
                    memcpy(&up, par + 4 * (j - (int32_t)first), 2);
                    uint64_t mark = ((marks >> pick(up, fc)) & (up != -1)) << j;
                    marks |= mark;
                    propagated |= mark;
                }
                if (propagated & stale) return decline(why, POSE_SKELETON);
                marks >>= first;
                if (nv < 64) marks &= (UINT64_C(1) << nv) - 1;
                uint64_t at = fa + (uint64_t)first;
                while (marks) {
                    unsigned skip = __builtin_ctzll(marks);
                    at += skip;
                    marks >>= skip;
                    unsigned n = __builtin_ctzll(~marks | (UINT64_C(1) << 12));
                    if (nr >= call->room) return decline(why, POSE_ROOM);
                    scan_run(&w[nr++], at, n);
                    at += n;
                    marks >>= n;
                }
                goto finish;
            }
        }
    }

    {
        int result = scan_general(&B, call, last, fc, fa, h, pe, pelen, par, jE);
        if (result < 0) return decline(why, -result);
        nr = (uint32_t)result;
    }
finish:
    if (!nr) { *why = POSE_DONE; return 1; }
    if (meets(sk + 0x70, 1, B.slo, STACK_LEN)) return decline(why, POSE_ALIAS);
    if (nr >= call->room) return decline(why, POSE_ROOM);
    w[nr].at = sk + 0x70;
    w[nr].n = 1;
    w[nr].bytes[0] = 0;
    nr++;
    for (uint32_t k = 0; k < nr; k++)
        if (!call->store(w[k].at, w[k].n)) return decline(why, POSE_STORE);
    *write_count = nr;
    *why = POSE_DONE;
    return 1;
}
