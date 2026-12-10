/* anim_pass.c: host kernel for the primary part of a model's skeletal animation pass (SPEC.md, INTERFACE.md).

   Structure:
   - guest memory is reached page by page: each 4 KiB page the pass touches is viewed once (image pages are read in
     place without a view); a page the pass writes gets a private shadow copy in the call's store and a byte bitmap of
     what the pass stored there. Reads go to the shadow once it exists, so the pass sees its own writes;
   - the blended pose records (cleared whole by the pass before use) live in one private contiguous block;
   - the answer's runs are the bitmap's runs of written bytes, plus the pose-record block;
   - the curve, rotation, blend and bone-matrix steps are computed here from the appendices.
   A decline is a sticky reason in the kernel state and a 0 return up the call chain (no longjmp). */
#include "anim_pass.h"
#include <string.h>
#include <immintrin.h>

#if defined(__FMA__) && defined(__SSE4_1__) && defined(__AVX2__)
#define FUSED 1
#else
#define FUSED 0
#endif

#define NOINLINE __attribute__((noinline))
#define LIKELY(x) __builtin_expect(!!(x), 1)
#define UNLIKELY(x) __builtin_expect(!!(x), 0)

#define NSLOT 256u
#define NOV 64u
#define MAXREG 128u
#define MAX_GROUPS 512u
#define MAX_BONES 256u
#define MAX_RET 4096u
#define ACC_BYTES (80u * MAX_BONES)                    /* 20480 */
#define RET_BYTES (MAX_RET * 2u + MAX_RET * 4u)        /* 24576 */
#define SHADOW_BYTES (4096u + 512u)
#define FLAGMASK 0x0f800000u
#define THRESH 1e-5f                                   /* bits 0x3727c5ac */

typedef struct Reg { uint64_t s, e; uint32_t kind; } Reg;
enum { RK_STATE = 1, RK_LAYER, RK_OBJ, RK_SKEL, RK_OUT, RK_ACC, RK_RES, RK_BIND, RK_HDR, RK_CACHE };

typedef struct K {
    const AnimPassCall *c;
    const AnimPassLibrary *lib;
    AnimPassView view;
    const uint8_t *image;
    uint64_t ibase, ibytes;
    uint8_t *store;
    uint64_t state;
    uint64_t acc_at;        /* guest address of the pose records, once cleared */
    uint8_t *acc;           /* their private block */
    uint32_t acc_n;         /* records written (the largest count cleared) */
    uint32_t used;          /* store bytes handed out */
    uint32_t nov, nsh, nreg;
    int why, fz;
    uint32_t twv;           /* which dispatch words are held (only words read in the image, which no write reaches) */
    uint8_t twc[32];        /* what each one is */
    /* The data pages the pass has touched, one a slot: slot (page number mod NSLOT), or one of NOV more when two
       pages share it. key: the page number (all ones: empty); ro: its guest bytes in place (the view); sh: its private
       shadow (4096 bytes and a 512-byte bitmap of the bytes the pass stored), NULL until the pass writes the page;
       cur: the page's current bytes: the shadow once it exists, else the view. */
    uint64_t key[NSLOT + NOV];
    const uint8_t *cur[NSLOT + NOV];
    const uint8_t *ro[NSLOT + NOV];
    uint8_t *sh[NSLOT + NOV];
    uint16_t shl[NSLOT + NOV];   /* the slots that have a shadow */
    Reg reg[MAXREG];
} K;

/* ------------------------------------------------------------------------------------------------ small helpers */

static inline uint16_t ld16(const void *p) { uint16_t v; __builtin_memcpy(&v, p, 2); return v; }
static inline uint32_t ld32(const void *p) { uint32_t v; __builtin_memcpy(&v, p, 4); return v; }
static inline uint64_t ld64(const void *p) { uint64_t v; __builtin_memcpy(&v, p, 8); return v; }
static inline float ldf(const void *p) { float v; __builtin_memcpy(&v, p, 4); return v; }
static inline void st32(void *p, uint32_t v) { __builtin_memcpy(p, &v, 4); }
static inline void stf(void *p, float v) { __builtin_memcpy(p, &v, 4); }
static inline uint32_t fb(float f) { uint32_t u; __builtin_memcpy(&u, &f, 4); return u; }
static inline float bf(uint32_t u) { float f; __builtin_memcpy(&f, &u, 4); return f; }
static inline float absf(float f) { return bf(fb(f) & 0x7fffffffu); }

static NOINLINE int fail(K *k, int r) { if (!k->why) k->why = r; return 0; }

/* ---------------------------------------------------------------------------------------------------- the pages */

/* the slot of a data page, viewing the page on its first use; -1: declined */
static NOINLINE int32_t slot_slow(K *k, uint64_t no)
{
    uint32_t i = (uint32_t)no & (NSLOT - 1), s;
    if (k->key[i] == no) return (int32_t)i;
    for (uint32_t j = 0; j < k->nov; j++) if (k->key[NSLOT + j] == no) return (int32_t)(NSLOT + j);
    if (k->why) return -1;
    if (k->key[i] == ~0ull) s = i;
    else {
        if (k->nov >= NOV) { fail(k, ANIM_PASS_ROOM); return -1; }
        s = NSLOT + k->nov;
    }
    const uint8_t *ro = (const uint8_t *)k->view(no << 12, 4096);
    if (!ro) { fail(k, ANIM_PASS_RANGE); return -1; }
    if (s >= NSLOT) k->nov++;
    k->key[s] = no; k->cur[s] = ro; k->ro[s] = ro; k->sh[s] = NULL;
    return (int32_t)s;
}

static NOINLINE int shadow(K *k, uint32_t s)
{
    if (k->used + SHADOW_BYTES > ANIM_PASS_STORE_BYTES) return fail(k, ANIM_PASS_ROOM);
    uint8_t *p = k->store + k->used;
    k->used += SHADOW_BYTES;
    memcpy(p, k->ro[s], 4096);
    memset(p + 4096, 0, 512);
    k->sh[s] = p; k->cur[s] = p;
    k->shl[k->nsh++] = (uint16_t)s;
    return 1;
}
static inline uint64_t *bm_of(K *k, uint32_t s) { return (uint64_t *)(void *)(k->sh[s] + 4096); }

/* the general read: a span that crosses pages (copied piece by piece into tmp), the image (in place, no view), or a
   page not in its own slot. inplace: the guest bytes themselves, never a shadow. */
static NOINLINE const uint8_t *rd_slow(K *k, uint64_t a, uint32_t n, uint8_t *tmp, int inplace)
{
    uint32_t off = (uint32_t)a & 4095u;
    if (off + n > 4096u) {
        if (a + n < a) { fail(k, ANIM_PASS_RANGE); return NULL; }
        uint32_t done = 0;
        while (done < n) {
            uint64_t x = a + done;
            uint32_t c = 4096u - ((uint32_t)x & 4095u);
            if (c > n - done) c = n - done;
            const uint8_t *p = rd_slow(k, x, c, NULL, inplace);
            if (!p) return NULL;
            memcpy(tmp + done, p, c);
            done += c;
        }
        return tmp;
    }
    uint64_t d = a - k->ibase;
    if (d < k->ibytes) {
        if (k->ibytes - d < n) { fail(k, ANIM_PASS_RANGE); return NULL; }
        return k->image + d;
    }
    int32_t s = slot_slow(k, a >> 12);
    if (s < 0) return NULL;
    return (inplace ? k->ro[s] : k->cur[s]) + off;
}

/* the current bytes of [a, a + n): a pointer into a page when the span lies in one, else a copy in tmp */
static inline __attribute__((always_inline)) const uint8_t *rd(K *k, uint64_t a, uint32_t n, uint8_t *tmp)
{
    uint32_t off = (uint32_t)a & 4095u, i = (uint32_t)(a >> 12) & (NSLOT - 1);
    if (LIKELY(k->key[i] == (a >> 12)) && LIKELY(off + n <= 4096u)) return k->cur[i] + off;
    return rd_slow(k, a, n, tmp, 0);
}

/* the guest bytes in place (never a private copy), for the fields the ready byte guards */
static inline const uint8_t *rd_ro(K *k, uint64_t a, uint32_t n, uint8_t *tmp) { return rd_slow(k, a, n, tmp, 1); }

static inline __attribute__((always_inline)) uint32_t g8(K *k, uint64_t a) { const uint8_t *p = rd(k, a, 1, NULL); return p ? p[0] : 0; }
static inline uint32_t g16(K *k, uint64_t a) { uint8_t t[2]; const uint8_t *p = rd(k, a, 2, t); return p ? ld16(p) : 0; }
static inline __attribute__((always_inline)) uint32_t g32(K *k, uint64_t a) { uint8_t t[4]; const uint8_t *p = rd(k, a, 4, t); return p ? ld32(p) : 0; }
static inline __attribute__((always_inline)) uint64_t g64(K *k, uint64_t a) { uint8_t t[8]; const uint8_t *p = rd(k, a, 8, t); return p ? ld64(p) : 0; }
static inline uint64_t g64_ro(K *k, uint64_t a) { uint8_t t[8]; const uint8_t *p = rd_ro(k, a, 8, t); return p ? ld64(p) : 0; }
/* the same as g64, for a word that is usually in the image (a library cell, a method table) */
static inline uint64_t g64i(K *k, uint64_t a)
{
    uint64_t d = a - k->ibase;
    if (LIKELY(d < k->ibytes) && LIKELY(k->ibytes - d >= 8)) return ld64(k->image + d);
    return g64(k, a);
}

/* a span inside one page, wholly in the image or wholly outside it: 1 and its bytes; 0: not such a span; -1: declined */
static inline __attribute__((always_inline)) int span(K *k, uint64_t a, uint32_t n, const uint8_t **pp)
{
    if (((uint32_t)a & 4095u) + n > 4096u) return 0;
    uint64_t d = a - k->ibase;
    if (d < k->ibytes) {
        if (k->ibytes - d < n) return 0;
        *pp = k->image + d;
        return 1;
    }
    if ((a + n - 1) - k->ibase < k->ibytes) return 0;
    const uint8_t *p = rd(k, a, n, NULL);
    if (!p) return -1;
    *pp = p;
    return 1;
}

static inline void mark(uint64_t *bm, uint32_t off, uint32_t n)
{
    uint32_t last = off + n - 1, w0 = off >> 6, w1 = last >> 6;
    uint64_t m0 = ~0ull << (off & 63), m1 = ~0ull >> (63 - (last & 63));
    if (w0 == w1) bm[w0] |= m0 & m1;
    else {
        bm[w0] |= m0;
        for (uint32_t w = w0 + 1; w < w1; w++) bm[w] = ~0ull;
        bm[w1] |= m1;
    }
}

/* the stored bytes of a record of up to 96 bytes that lies in one page: bit i of lo, bit i - 64 of hi */
static inline void mark_rec(uint64_t *bm, uint32_t off, uint64_t lo, uint64_t hi)
{
    uint32_t s = off & 63;
    uint64_t *b = bm + (off >> 6);
    if (s == 0) { b[0] |= lo; if (hi) b[1] |= hi; }
    else {
        b[0] |= lo << s;
        uint64_t m1 = (lo >> (64 - s)) | (hi << s);
        if (m1) b[1] |= m1;
        uint64_t m2 = hi >> (64 - s);
        if (m2) b[2] |= m2;
    }
}

static NOINLINE int32_t wslot_slow(K *k, uint64_t a)
{
    if (a - k->ibase < k->ibytes) { fail(k, ANIM_PASS_RANGE); return -1; }
    int32_t s = slot_slow(k, a >> 12);
    if (s < 0) return -1;
    if (!k->sh[s] && !shadow(k, (uint32_t)s)) return -1;
    return s;
}
/* the slot, with its shadow, of the page the pass is about to store into at a; -1: declined */
static inline __attribute__((always_inline)) int32_t wslot(K *k, uint64_t a)
{
    uint32_t i = (uint32_t)(a >> 12) & (NSLOT - 1);
    if (LIKELY(k->key[i] == (a >> 12)) && LIKELY(k->sh[i] != NULL)) return (int32_t)i;
    return wslot_slow(k, a);
}

typedef struct WritePage {
    uint64_t number;
    uint8_t *shadow;
} WritePage;

/* A shadow never moves, so a walk can reuse it until it changes pages. */
static inline __attribute__((always_inline)) uint8_t *write_page(K *k, WritePage *page, uint64_t at)
{
    uint64_t number = at >> 12;
    if (LIKELY(number == page->number)) return page->shadow;
    int32_t slot = wslot(k, at);
    if (slot < 0) return NULL;
    page->number = number;
    return page->shadow = k->sh[slot];
}

static NOINLINE int wr_cross(K *k, uint64_t a, const uint8_t *src, uint32_t n)
{
    if (a + n < a) return fail(k, ANIM_PASS_RANGE);
    uint32_t done = 0;
    while (done < n) {
        uint64_t x = a + done;
        uint32_t off = (uint32_t)x & 4095u, c = 4096u - off;
        if (c > n - done) c = n - done;
        int32_t s = wslot(k, x);
        if (s < 0) return 0;
        memcpy(k->sh[s] + off, src + done, c);
        mark(bm_of(k, (uint32_t)s), off, c);
        done += c;
    }
    return 1;
}

/* a store of the pass: n bytes at a (src is never guest memory or a shadow) */
static inline int wr(K *k, uint64_t a, const void *src, uint32_t n)
{
    uint32_t off = (uint32_t)a & 4095u;
    if (LIKELY(off + n <= 4096u)) {
        int32_t s = wslot(k, a);
        if (UNLIKELY(s < 0)) return 0;
        __builtin_memcpy(k->sh[s] + off, src, n);
        mark(bm_of(k, (uint32_t)s), off, n);
        return 1;
    }
    return wr_cross(k, a, (const uint8_t *)src, n);
}
static inline int w16(K *k, uint64_t a, uint16_t v) { return wr(k, a, &v, 2); }
static inline int w32(K *k, uint64_t a, uint32_t v) { return wr(k, a, &v, 4); }
static inline int w64(K *k, uint64_t a, uint64_t v) { return wr(k, a, &v, 8); }

/* ------------------------------------------------------------------------------ typed ranges: disjoint or shared */

static NOINLINE int reg(K *k, uint32_t kind, uint64_t s, uint64_t n)
{
    if (!n) return 1;
    uint64_t e = s + n;
    if (e < s) return fail(k, ANIM_PASS_RANGE);
    Reg *hit = NULL;
    for (uint32_t i = 0; i < k->nreg; i++) {
        Reg *r = &k->reg[i];
        if (s < r->e && r->s < e) {
            if (r->kind == kind && r->s == s) hit = r;
            else return fail(k, ANIM_PASS_ALIAS);
        }
    }
    if (hit) { if (e > hit->e) hit->e = e; return 1; }
    if (k->nreg >= MAXREG) return fail(k, ANIM_PASS_ROOM);
    Reg *r = &k->reg[k->nreg++];
    r->s = s; r->e = e; r->kind = kind;
    return 1;
}

/* do [a, a + an) and [b, b + bn) overlap (an, bn at least 1) */
static inline int ovl(uint64_t a, uint64_t an, uint64_t b, uint64_t bn) { return (a + an - 1 - b) < (bn + an - 1); }

/* ------------------------------------------------------------------------------------- float acceptance (A, B) */

static inline int okf(float f) { uint32_t u = fb(f) & 0x7fffffffu; return (u == 0) | ((u - 0x01000000u) < 0x7e800000u); }
#define CK(x) (bad |= !okf(x))

static inline float cmul(float a, float b, int *badp)
{
    float p = a * b;
    *badp |= !okf(p) | ((p == 0.0f) & (a != 0.0f) & (b != 0.0f));
    return p;
}
static inline float cdiv(float a, float b, int *badp)
{
    float q = a / b;
    *badp |= (b == 0.0f) | !okf(q) | ((q == 0.0f) & (a != 0.0f));
    return q;
}
/* four lanes at once: all-ones in each lane that is acceptable */
#define M012 _mm_castsi128_ps(_mm_setr_epi32(-1, -1, -1, 0))
#define ALL4 _mm_castsi128_ps(_mm_set1_epi32(-1))
static inline __m128 vok(__m128 x)
{
    __m128i u = _mm_and_si128(_mm_castps_si128(x), _mm_set1_epi32(0x7fffffff));
    __m128i s = _mm_add_epi32(u, _mm_set1_epi32(0x7f000000));
    return _mm_castsi128_ps(_mm_or_si128(_mm_cmpgt_epi32(_mm_set1_epi32(-0x01800000), s), _mm_cmpeq_epi32(u, _mm_setzero_si128())));
}
/* a checked product: acceptable, and not a zero made of two nonzero factors */
static inline __m128 vmulck(__m128 a, __m128 b, __m128 *ok)
{
    __m128 p = _mm_mul_ps(a, b), z = _mm_setzero_ps();
    __m128 zr = _mm_or_ps(_mm_cmpneq_ps(p, z), _mm_or_ps(_mm_cmpeq_ps(a, z), _mm_cmpeq_ps(b, z)));
    *ok = _mm_and_ps(*ok, _mm_and_ps(vok(p), zr));
    return p;
}

/* the same acceptance, kept as three running words a lane and tested once at the end (vc_bad): mx, the largest
   magnitude (must stay finite); lo, the smallest (magnitude - 1) of the values that may be zero (a nonzero one below
   2^-125 wraps under the limit); pl, the smallest product word, where a product with a zero factor counts as all-ones
   and any other must reach 2^-125 */
#if FUSED
#define UMIN(a, b) _mm_min_epu32((a), (b))
#define SMAX(a, b) _mm_max_epi32((a), (b))
#else
static inline __m128i SMAX(__m128i a, __m128i b) { __m128i m = _mm_cmpgt_epi32(a, b); return _mm_or_si128(_mm_and_si128(m, a), _mm_andnot_si128(m, b)); }
static inline __m128i UMIN(__m128i a, __m128i b)
{
    const __m128i sg = _mm_set1_epi32((int)0x80000000u);
    __m128i m = _mm_cmpgt_epi32(_mm_xor_si128(a, sg), _mm_xor_si128(b, sg));
    return _mm_or_si128(_mm_and_si128(m, b), _mm_andnot_si128(m, a));
}
#endif
typedef struct Vc { __m128i mx, lo, pl; } Vc;
static inline void vc_init(Vc *c) { c->mx = _mm_setzero_si128(); c->lo = c->pl = _mm_set1_epi32(-1); }
static inline __m128i vabs(__m128 x) { return _mm_and_si128(_mm_castps_si128(x), _mm_set1_epi32(0x7fffffff)); }
static inline __m128i vdec(__m128i u) { return _mm_add_epi32(u, _mm_set1_epi32(-1)); }
static inline __m128i veq0(__m128i u) { return _mm_cmpeq_epi32(u, _mm_setzero_si128()); }
/* lanes whose unsigned word is under a small positive limit */
static inline __m128i vunder(__m128i x, int lim)
{
    return _mm_andnot_si128(_mm_cmplt_epi32(x, _mm_setzero_si128()), _mm_cmplt_epi32(x, _mm_set1_epi32(lim)));
}
static inline int vc_bad(const Vc *c)
{
    __m128i b = _mm_cmpgt_epi32(c->mx, _mm_set1_epi32(0x7f7fffff));
    b = _mm_or_si128(b, _mm_or_si128(vunder(c->lo, 0x00ffffff), vunder(c->pl, 0x01000000)));
    return _mm_movemask_epi8(b) != 0;
}

#if FUSED
static inline float cfma(float a, float b, float c, int *badp)
{
    float r = __builtin_fmaf(a, b, c);
    int z = 0;
    if (UNLIKELY(r == 0.0f)) z = ((double)a * (double)b + (double)c) != 0.0;
    *badp |= !okf(r) | z;
    return r;
}
/* a*b + c, lane by lane, under the fused acceptance rule (a zero result must be an exact zero) */
static inline __m128 vfmack(__m128 a, __m128 b, __m128 c, __m128 *ok)
{
    __m128 r = _mm_fmadd_ps(a, b, c);
    __m128 nz = _mm_cmpneq_ps(r, _mm_setzero_ps());
    if (_mm_movemask_ps(nz) != 15) {
        __m256d e = _mm256_add_pd(_mm256_mul_pd(_mm256_cvtps_pd(a), _mm256_cvtps_pd(b)), _mm256_cvtps_pd(c));
        __m256 ez = _mm256_castpd_ps(_mm256_cmp_pd(e, _mm256_setzero_pd(), _CMP_EQ_OQ));
        __m128 ez4 = _mm_shuffle_ps(_mm256_castps256_ps128(ez), _mm256_extractf128_ps(ez, 1), _MM_SHUFFLE(2, 0, 2, 0));
        *ok = _mm_and_ps(*ok, _mm_or_ps(ez4, nz));
    }
    *ok = _mm_and_ps(*ok, vok(r));
    return r;
}
/* the same for three lanes (lane 3 holds a zero by construction and never needs the exact test) */
static inline __m128 vfmack3(__m128 a, __m128 b, __m128 c, __m128 *ok)
{
    __m128 r = _mm_fmadd_ps(a, b, c);
    __m128 nz = _mm_cmpneq_ps(r, _mm_setzero_ps());
    if ((_mm_movemask_ps(nz) | 8) != 15) {
        __m256d e = _mm256_add_pd(_mm256_mul_pd(_mm256_cvtps_pd(a), _mm256_cvtps_pd(b)), _mm256_cvtps_pd(c));
        __m256 ez = _mm256_castpd_ps(_mm256_cmp_pd(e, _mm256_setzero_pd(), _CMP_EQ_OQ));
        __m128 ez4 = _mm_shuffle_ps(_mm256_castps256_ps128(ez), _mm256_extractf128_ps(ez, 1), _MM_SHUFFLE(2, 0, 2, 0));
        *ok = _mm_and_ps(*ok, _mm_or_ps(ez4, nz));
    }
    *ok = _mm_and_ps(*ok, vok(r));
    return r;
}
typedef struct Vc8 { __m256i mx, lo, pl; } Vc8;
static inline int vc8_bad(const Vc8 *c)
{
    const __m256i z = _mm256_setzero_si256();
    __m256i b = _mm256_cmpgt_epi32(c->mx, _mm256_set1_epi32(0x7f7fffff));
    b = _mm256_or_si256(b, _mm256_andnot_si256(_mm256_cmpgt_epi32(z, c->lo), _mm256_cmpgt_epi32(_mm256_set1_epi32(0x00ffffff), c->lo)));
    b = _mm256_or_si256(b, _mm256_andnot_si256(_mm256_cmpgt_epi32(z, c->pl), _mm256_cmpgt_epi32(_mm256_set1_epi32(0x01000000), c->pl)));
    return _mm256_movemask_epi8(b) != 0;
}
static inline float floor_f(float x) { __m128 v = _mm_set_ss(x); return _mm_cvtss_f32(_mm_round_ss(v, v, _MM_FROUND_TO_NEG_INF | _MM_FROUND_NO_EXC)); }
static inline float rint_f(float x) { __m128 v = _mm_set_ss(x); return _mm_cvtss_f32(_mm_round_ss(v, v, _MM_FROUND_TO_NEAREST_INT | _MM_FROUND_NO_EXC)); }
static inline float sqrt_f(float x) { return _mm_cvtss_f32(_mm_sqrt_ss(_mm_set_ss(x))); }
#endif

/* ----------------------------------------------------------------------------------- Appendix A: a bone's curves */
#if FUSED

static int search_int(K *k, uint64_t fa, uint32_t nk, float fw, uint8_t *r, float end, int is16, int *badp)
{
    int bad = 0;
    if (nk == 0) return fail(k, ANIM_PASS_VALUE);
    float x = is16 ? cmul(fw, 32.0f, &bad) : fw;
    if (!(absf(x) < 2147483648.0f)) return fail(k, ANIM_PASS_VALUE);
    int32_t w = (int32_t)floor_f(x);
    int32_t last = (int32_t)nk - 1;
#define E(i) (is16 ? (int32_t)(int16_t)g16(k, fa + 2ull * (uint32_t)(i)) : (int32_t)g8(k, fa + (uint32_t)(i)))
#define LE(a, b) (is16 ? (a) <= (b) : (uint32_t)(a) <= (uint32_t)(b))
#define FR(v) (is16 ? (float)(v) * 0.03125f : (float)(v))
    int32_t el = E(last);
    if (LE(el, w)) {
        float f0 = FR(el), f1 = f0 + 1.0f;
        CK(f1);
        st32(r + 8, (uint32_t)last); r[0x1c] = 0; stf(r, f0); stf(r + 4, f1);
        *badp |= bad;
        return 1;
    }
    if (r[0x1c] == 1) {
        int32_t i = (int32_t)ld32(r + 8);
        if (i < 0 || i > (int32_t)nk) return fail(k, ANIM_PASS_VALUE);
        int32_t ei = E(i);
        if (ei == w || !LE(ei, w)) {
            if (i - 1 >= 0) {
                int32_t ep = E(i - 1);
                if (LE(ep, w)) {
                    st32(r + 4, ld32(r)); st32(r + 8, (uint32_t)(i - 1)); r[0x1c] = 0; stf(r, FR(ep));
                    *badp |= bad;
                    return 1;
                }
            }
        } else if (i < last) {
            int32_t e2 = E(i + 2);
            if (!LE(e2, w)) {
                st32(r, ld32(r + 4)); st32(r + 8, (uint32_t)(i + 1)); r[0x1c] = 0; stf(r + 4, FR(e2));
                *badp |= bad;
                return 1;
            }
        }
    }
    r[0x1c] = 0;
    int32_t e0 = E(0);
    uint32_t num = ((uint32_t)w - (uint32_t)e0) * nk;
    int32_t den = (int32_t)((uint32_t)el - (uint32_t)e0);
    int32_t e = den == 0 ? 0 : den == -1 ? (int32_t)(0u - num) : (int32_t)num / den;
    if (e >= (int32_t)nk) {
        float e1 = end + 1.0f;
        CK(end); CK(e1);
        st32(r + 8, (uint32_t)last); stf(r, end); stf(r + 4, e1);
        *badp |= bad;
        return 1;
    }
    if (e < 0) return fail(k, ANIM_PASS_VALUE);
    int32_t i = e;
    if (LE(E(i), w)) { while (i + 1 <= last && LE(E(i + 1), w)) i++; }
    else { do { if (i == 0) return fail(k, ANIM_PASS_VALUE); i--; } while (!LE(E(i), w)); }
    st32(r + 8, (uint32_t)i); stf(r, FR(E(i))); stf(r + 4, FR(E(i + 1)));
    *badp |= bad;
    return 1;
#undef E
#undef LE
#undef FR
}

static int search_f32(K *k, uint64_t fa, uint32_t nk, float fw, uint8_t *r, float end, int *badp)
{
    int bad = 0;
    if (nk == 0) return fail(k, ANIM_PASS_VALUE);
    int32_t last = (int32_t)nk - 1;
#define F(i) bf(g32(k, fa + 4ull * (uint32_t)(i)))
    float fl = F(last);
    CK(fl);
    if (fw >= fl) {
        float f1 = fl + 1.0f;
        CK(f1);
        st32(r + 8, (uint32_t)last); r[0x1c] = 0; stf(r, fl); stf(r + 4, f1);
        *badp |= bad;
        return 1;
    }
    float f0v = F(0);
    CK(f0v);
    if (r[0x1c] == 1) {
        int32_t i = (int32_t)ld32(r + 8);
        if (i < 0 || i > (int32_t)nk) return fail(k, ANIM_PASS_VALUE);
        float fi = F(i);
        CK(fi);
        if (fi >= fw) {
            if (i - 1 >= 0) {
                float fp = F(i - 1);
                CK(fp);
                if (fw >= fp) {
                    st32(r + 4, ld32(r)); st32(r + 8, (uint32_t)(i - 1)); r[0x1c] = 0; stf(r, fp);
                    *badp |= bad;
                    return 1;
                }
            }
        } else if (i < last) {
            float f2 = F(i + 2);
            CK(f2);
            if (!(f2 <= fw)) {
                st32(r, ld32(r + 4)); st32(r + 8, (uint32_t)(i + 1)); r[0x1c] = 0; stf(r + 4, f2);
                *badp |= bad;
                return 1;
            }
        }
    }
    r[0x1c] = 0;
    float a = fw - f0v;
    CK(a);
    float b = cmul(a, (float)nk, &bad);
    float dn = fl - f0v;
    CK(dn);
    float q = cdiv(b, dn, &bad);
    if (!(absf(q) < 2147483648.0f)) return fail(k, ANIM_PASS_VALUE);
    int32_t e = (int32_t)q;
    if (e >= (int32_t)nk) {
        float e1 = end + 1.0f;
        CK(end); CK(e1);
        st32(r + 8, (uint32_t)last); stf(r, end); stf(r + 4, e1);
        *badp |= bad;
        return 1;
    }
    if (e < 0) return fail(k, ANIM_PASS_VALUE);
    int32_t i = e;
    float fi = F(i);
    CK(fi);
    if (fw >= fi) {
        for (;;) {
            if (i + 1 > last) return fail(k, ANIM_PASS_VALUE);
            float fn = F(i + 1);
            CK(fn);
            if (fn <= fw) i++; else break;
        }
    } else {
        do {
            if (i == 0) return fail(k, ANIM_PASS_VALUE);
            i--;
            fi = F(i);
            CK(fi);
        } while (fw < fi);
    }
    st32(r + 8, (uint32_t)i); st32(r, g32(k, fa + 4ull * (uint32_t)i)); st32(r + 4, g32(k, fa + 4ull * (uint32_t)(i + 1)));
    *badp |= bad;
    return 1;
#undef F
}

/* one value at a time through the running acceptance words (only lane 0 is tested: vc_bad0) */
static inline __m128i sabs(float x) { return vabs(_mm_set_ss(x)); }
static inline void sck(Vc *c, float x) { __m128i u = sabs(x); c->mx = SMAX(c->mx, u); c->lo = UMIN(c->lo, vdec(u)); }
static inline float smul(Vc *c, float a, float b)
{
    float p = a * b;
    __m128i up = sabs(p);
    c->mx = SMAX(c->mx, up);
    c->pl = UMIN(c->pl, _mm_or_si128(up, veq0(UMIN(sabs(a), sabs(b)))));
    return p;
}
/* a quotient by zero is not finite; a zero or small quotient of a nonzero numerator is not accepted */
static inline float sdiv(Vc *c, float a, float b)
{
    float q = a / b;
    __m128i uq = sabs(q);
    c->mx = SMAX(c->mx, uq);
    c->pl = UMIN(c->pl, _mm_or_si128(uq, veq0(sabs(a))));
    return q;
}
static inline float sfma(Vc *c, float a, float b, float d, int *badp)
{
    float r = __builtin_fmaf(a, b, d);
    if (UNLIKELY(r == 0.0f)) *badp |= ((double)a * (double)b + (double)d) != 0.0;
    sck(c, r);
    return r;
}
static inline int vc_bad0(const Vc *c)
{
    return ((uint32_t)_mm_cvtsi128_si32(c->mx) > 0x7f7fffffu) | ((uint32_t)_mm_cvtsi128_si32(c->lo) < 0x00ffffffu) |
           ((uint32_t)_mm_cvtsi128_si32(c->pl) < 0x01000000u);
}
static inline float keyv(K *k, uint64_t ka, int kind, uint32_t i, float vs, float vo, Vc *c, int *badp)
{
    if (kind == 0) { float f = bf(g32(k, ka + 4ull * i)); sck(c, f); return f; }
    float cf = kind == 1 ? (float)g16(k, ka + 2ull * i) : (float)g8(k, ka + i);
    return sfma(c, cf, vs, vo, badp);
}

static inline int rec_store(K *k, uint64_t ca, const uint8_t *r, uint32_t m)
{
    uint32_t off = (uint32_t)ca & 4095u;
    if (LIKELY(off <= 4096u - 32u)) {
        int32_t sl = wslot(k, ca);
        if (UNLIKELY(sl < 0)) return 0;
        __builtin_memcpy(k->sh[sl] + off, r, 32);
        uint32_t s = off & 63;
        uint64_t *b = bm_of(k, (uint32_t)sl) + (off >> 6);
        b[0] |= (uint64_t)m << s;
        if (s > 32) b[1] |= (uint64_t)m >> (64 - s);
        return 1;
    }
    for (uint32_t i = 0; i < 32;) {
        if (!((m >> i) & 1)) { i++; continue; }
        uint32_t j = i;
        while (j < 32 && ((m >> j) & 1)) j++;
        if (!wr(k, ca + i, r + i, j - i)) return 0;
        i = j;
    }
    return 1;
}

/* what a dispatch word is: a search (0 f32, 1 s16, 2 u8), or an evaluator (3 * family + key kind; family 0 cubic,
   1 linear, 2 step; key kind 0 f32, 1 u16, 2 u8); 255: none of them */
static uint32_t decode_word(const AnimCurveLib *cl, uint64_t w, int search)
{
    if (search) return w == cl->search_f32 ? 0u : w == cl->search_s16 ? 1u : w == cl->search_u8 ? 2u : 255u;
    return w == cl->cubic_f32 ? 0u : w == cl->cubic_u16 ? 1u : w == cl->cubic_u8 ? 2u :
           w == cl->linear_f32 ? 3u : w == cl->linear_u16 ? 4u : w == cl->linear_u8 ? 5u :
           w == cl->step_f32 ? 6u : w == cl->step_u16 ? 7u : w == cl->step_u8 ? 8u : 255u;
}
/* Appendix A, 6: entry o of a dispatch table; a word read in the image is looked up once a pass */
static NOINLINE uint32_t tblcode_slow(K *k, uint32_t slot, uint64_t cell, uint32_t o, const uint64_t *wr_s, const uint64_t *wr_n, int *alias)
{
    uint64_t t = g64(k, cell), e = t + o;
    *alias |= ovl(cell, 8, wr_s[0], wr_n[0]) | ovl(cell, 8, wr_s[1], wr_n[1]) | ovl(e, 8, wr_s[0], wr_n[0]) | ovl(e, 8, wr_s[1], wr_n[1]);
    uint64_t w = g64(k, e);
    uint32_t code = decode_word(&k->lib->curves, w, slot < 8);
    uint64_t d1 = cell - k->ibase, d2 = e - k->ibase;
    if (!k->why && d1 < k->ibytes && k->ibytes - d1 >= 8 && d2 < k->ibytes && k->ibytes - d2 >= 8) {
        k->twc[slot] = (uint8_t)code;
        k->twv |= 1u << slot;
    }
    return code;
}
static inline uint32_t tblcode(K *k, uint32_t tid, uint64_t cell, uint32_t o, const uint64_t *wr_s, const uint64_t *wr_n, int *alias)
{
    uint32_t slot = tid * 8 + (o >> 4);
    if (LIKELY((k->twv >> slot) & 1)) return k->twc[slot];
    return tblcode_slow(k, slot, cell, o, wr_s, wr_n, alias);
}

/* For an in-span search with two keys, both starting estimates (0 and 1) land on key 0.
   The estimate still has to be computed: rounding can send it to the end-of-curve case.
   These magnitude bounds make all nonzero input values multiples of 2^-39. Differences
   are at least 2^-39, their products at least 2^-78, and their quotients at least 2^-95.
   The results are also far from overflow. Adding a key value can only cancel near the
   magnitude of that key, where a nonzero sum is again far from the flush boundary. */
static inline int linear_bounded(__m128 x)
{
    __m128i u = vabs(x);
    __m128i small = _mm_cmpgt_epi32(_mm_set1_epi32(0x37800000), u); /* 2^-16 */
    __m128i big = _mm_cmpgt_epi32(u, _mm_set1_epi32(0x47800000));   /* 2^16 */
    return !_mm_movemask_ps(_mm_castsi128_ps(_mm_or_si128(big, _mm_andnot_si128(veq0(u), small))));
}

static inline __attribute__((always_inline)) void linear_store(uint8_t *rs, uint64_t *rsbm, uint32_t coff, uint8_t *rv, uint64_t *rvbm,
                                uint32_t roff, uint32_t off, uint32_t b0, uint32_t b1, uint32_t i,
                                float g, float h, float val)
{
    st32(rs, b0); st32(rs + 4, b1); st32(rs + 8, i); stf(rs + 0x0c, g); stf(rs + 0x10, h); rs[0x1c] = 1;
    uint32_t sh = coff & 63;
    rsbm[0] |= 0x100fffffull << sh;
    if (sh > 32) rsbm[1] |= 0x100fffffull >> (64 - sh);
    stf(rv + off, val);
    uint32_t o = roff + off;
    sh = o & 63;
    rvbm[o >> 6] |= 0xfull << sh;
    if (sh > 60) rvbm[(o >> 6) + 1] |= 0xfull >> (64 - sh);
}

/* Appendix A for the commonest curve, start to end: the frame inside the curve's span, no cached segment, the search
   among binary32 frames from its estimate, then the linear evaluator on binary32 keys. 1: evaluated and stored;
   0: not this case, or one the general code must decide (nothing stored; the only pages viewed are ones the general
   code reads first too); -1: declined. cv: the curve; rs, rv: the record's and the result's shadows. */
static inline int linear_fast(K *k, const uint8_t *cv, uint8_t *rs, uint64_t *rsbm, uint32_t coff, uint8_t *rv, uint64_t *rvbm,
                              uint32_t roff, float frame, const uint64_t *ws, const uint64_t *wn)
{
    uint32_t flags = ld16(cv + 0x10), nk = ld16(cv + 0x12), off = ld32(cv + 0x14);
    if (((flags >> 4) & 15) != 1) return 0;
    uint32_t s1 = (flags & 3) + 3u * ((flags >> 10) & 1), s2 = 16u + ((flags >> 2) & 3);
    if (!((k->twv >> s1) & (k->twv >> s2) & 1) || k->twc[s1] != 0 || k->twc[s2] != 3) return 0;
    uint64_t fa = ld64(cv), ka = ld64(cv + 8);
    float start = ldf(cv + 0x18), end = ldf(cv + 0x1c), fw = frame, f1o = ldf(rs + 4);
    if (frame > end || frame < start || f1o > fw || rs[0x1c] == 1 || nk == 0) return 0;
    if (ovl(fa, 4ull * (nk + 1), ws[0], wn[0]) | ovl(fa, 4ull * (nk + 1), ws[1], wn[1]) |
        ovl(ka, 4ull * nk, ws[0], wn[0]) | ovl(ka, 4ull * nk, ws[1], wn[1])) return 0;
    const uint8_t *F, *KP;
    int sp = span(k, fa, 4u * nk, &F);
    if (sp <= 0) return sp;
    uint32_t last = nk - 1;
    float fl = ldf(F + 4u * last);
    if (fw >= fl) return 0;
    float f0v = ldf(F);
    float a = fw - f0v, b = a * (float)nk, dn = fl - f0v, q = b / dn;
    if (!(absf(q) < 2147483648.0f)) return 0;
    int32_t e = (int32_t)q;
    if (e >= (int32_t)nk || e < 0) return 0;
    uint32_t i = (uint32_t)e;
    float fi = ldf(F + 4u * i);
    Vc c;
    vc_init(&c);
    if (fw >= fi) {
        for (;;) {
            if (i + 1 > last) return 0;
            float fn = ldf(F + 4u * (i + 1));
            sck(&c, fn);
            if (fn <= fw) i++; else break;
        }
    } else {
        float fj = fi;
        do {
            if (i == 0) return 0;
            i--;
            fj = ldf(F + 4u * i);
            sck(&c, fj);
        } while (fw < fj);
    }
    sp = span(k, ka, 4u * nk, &KP);
    if (sp <= 0) return sp;
    uint32_t b0 = ld32(F + 4u * i), b1 = ld32(F + 4u * i + 4);
    float f0 = bf(b0), f1 = bf(b1);
    float g = ldf(KP + 4u * i), k1 = ldf(KP + 4u * i + 4);
    float h = k1 - g, d = fw - f0, hd = h * d, den = f1 - f0, q2 = hd / den, v = g + q2, val = v + 0.0f;
    /* every value the general code tests (the two frames kept were tested as the search passed them) */
    __m128 x1 = _mm_setr_ps(start, end, f1o, fl), x2 = _mm_setr_ps(f0v, a, dn, g), x3 = _mm_setr_ps(k1, h, d, den), x4 = _mm_setr_ps(v, val, fi, 0.0f);
    __m128i u1 = vabs(x1), u2 = vabs(x2), u3 = vabs(x3), u4 = vabs(x4);
    c.mx = SMAX(SMAX(c.mx, SMAX(u1, u2)), SMAX(u3, u4));
    c.lo = UMIN(UMIN(c.lo, UMIN(vdec(u1), vdec(u2))), UMIN(vdec(u3), vdec(u4)));
    /* the two products and the two quotients: finite, and not zero or small unless a factor (the numerator) is zero */
    __m128i up = vabs(_mm_setr_ps(b, q, hd, q2));
    __m128i un = UMIN(vabs(_mm_setr_ps(a, b, h, hd)), vabs(_mm_setr_ps(1.0f, 1.0f, d, 1.0f)));
    c.mx = SMAX(c.mx, up);
    c.pl = _mm_or_si128(up, veq0(un));
    if (vc_bad(&c)) return 0;
    linear_store(rs, rsbm, coff, rv, rvbm, roff, off, b0, b1, i, g, h, val);
    return 1;
}

#undef CK
#define CK(x) sck(&vc, (x))
static NOINLINE int eval_bone_general(K *k, uint64_t hdr, uint32_t n, uint64_t cache, uint64_t result, float frame)
{
    const AnimCurveLib *cl = &k->lib->curves;
    uint64_t curves = g64(k, hdr + 8);
    const uint64_t ws[2] = { cache, result }, wn[2] = { 32ull * n, 48 };
#define OVL(a, an) (ovl((a), (an), ws[0], wn[0]) | ovl((a), (an), ws[1], wn[1]))
    int alias = OVL(hdr + 0x2e, 1) | OVL(hdr + 8, 8) | OVL(curves, 48ull * n) | ovl(ws[0], wn[0], ws[1], wn[1]);
    int bad = !okf(frame);
    Vc vc;
    vc_init(&vc);
    if (k->why) return 0;
    /* the bone's result and its records, when each lies in one data page: their shadows, stored into directly */
    uint32_t roff = (uint32_t)result & 4095u;
    uint8_t *rv = NULL;
    uint64_t *rvbm = NULL;
    if (LIKELY(roff <= 4096u - 48u) && LIKELY(result - k->ibase >= k->ibytes)) {
        int32_t sl = wslot(k, result);
        if (sl < 0) return 0;
        rv = k->sh[sl] + roff; rvbm = bm_of(k, (uint32_t)sl);
    }
    for (uint32_t i = 0; i < n; i++) {
        uint8_t ctmp[48], rtmp[32], r[32];
        const uint8_t *cv = rd(k, curves + 48ull * i, 48, ctmp);
        if (!cv) return 0;
        uint32_t flags = ld16(cv + 0x10), nk = ld16(cv + 0x12), off = ld32(cv + 0x14);
        uint64_t fa = ld64(cv), ka = ld64(cv + 8);
        float start = ldf(cv + 0x18), end = ldf(cv + 0x1c);
        float vscale = ldf(cv + 0x24), voffset = ldf(cv + 0x28), delta = ldf(cv + 0x2c);
        if (i == 0 && (flags & 0x80)) return fail(k, ANIM_PASS_VALUE);
        if (!(flags & 0x4000)) return fail(k, ANIM_PASS_VALUE);
        uint32_t ctype = (flags >> 4) & 15;
        if (ctype > 3) return fail(k, ANIM_PASS_VALUE);
        if (off > 44) return fail(k, ANIM_PASS_ALIAS);
        uint64_t ca = cache + 32ull * i;
        uint32_t coff = (uint32_t)ca & 4095u;
        uint8_t *rs = NULL;
        uint64_t *rsbm = NULL;
        if (LIKELY(coff <= 4096u - 32u) && LIKELY(ca - k->ibase >= k->ibytes)) {
            int32_t sl = wslot(k, ca);
            if (sl < 0) return 0;
            rs = k->sh[sl] + coff; rsbm = bm_of(k, (uint32_t)sl) + (coff >> 6);
            __builtin_memcpy(r, rs, 32);
        } else {
            const uint8_t *rp = rd(k, ca, 32, rtmp);
            if (!rp) return 0;
            __builtin_memcpy(r, rp, 32);
        }
        if (LIKELY(rs != NULL) && LIKELY(rv != NULL) && !(bad | alias)) {
            int fr = linear_fast(k, cv, rs, rsbm, coff, rv, rvbm, roff, frame, ws, wn);
            if (fr > 0) continue;
            if (fr < 0) return 0;
        }

        CK(start); CK(end);
        float fw, acc = 0.0f;
        int after = frame > end, before = !after && frame < start;
        if (after | before) {
            float len = end - start;
            float d = after ? frame - start : start - frame;
            CK(len); CK(d);
            float q = sdiv(&vc, d, len);
            if (!(absf(q) < 2147483648.0f)) return fail(k, ANIM_PASS_VALUE);
            int32_t p = (int32_t)q;
            float pf = (float)p;
            float rem = sfma(&vc, -len, pf, d, &bad);
            uint32_t m = after ? (flags >> 12) & 3 : (flags >> 8) & 3;
            if (m == 0) fw = after ? end : start;
            else if (m == 2) {
                float a1 = start + rem, a2 = end - rem;
                CK(a1); CK(a2);
                fw = (p & 1) ? a2 : a1;
            } else {
                fw = after ? start + rem : end - rem;
                CK(fw);
                if (m == 3) {
                    CK(delta);
                    float kf = after ? pf : (float)(int32_t)(0u - (uint32_t)p - 1u);
                    acc = smul(&vc, delta, kf) + 0.0f;
                    CK(acc);
                }
            }
        } else fw = frame;

        float f1 = ldf(r + 4);
        CK(f1);
        int current = 0;
        if (f1 > fw) { float f0 = ldf(r); CK(f0); current = fw >= f0; }
        uint32_t wm = 0;
        if (!current) {
            wm = 0x10000fffu;
            if (ctype == 2) {
                float t = fw - start;
                CK(t);
                if (!(absf(t) < 2147483648.0f)) return fail(k, ANIM_PASS_VALUE);
                int32_t j = (int32_t)t;
                float s = start + (float)j, s1 = s + 1.0f;
                CK(s); CK(s1);
                st32(r + 8, (uint32_t)j); r[0x1c] = 0; stf(r, s); stf(r + 4, s1);
            } else {
                uint32_t W = tblcode(k, 0, cl->search_table, 16u * (flags & 3) + 0x30u * ((flags >> 10) & 1), ws, wn, &alias);
                if (k->why) return 0;
                if (W == 0) {
                    alias |= OVL(fa, 4ull * (nk + 1));
                    if (!search_f32(k, fa, nk, fw, r, end, &bad)) return 0;
                } else if (W == 1) {
                    alias |= OVL(fa, 2ull * (nk + 1));
                    if (!search_int(k, fa, nk, fw, r, end, 1, &bad)) return 0;
                } else if (W == 2) {
                    alias |= OVL(fa, 1ull * (nk + 1));
                    if (!search_int(k, fa, nk, fw, r, end, 0, &bad)) return 0;
                } else return fail(k, ANIM_PASS_CALLBACK);
                if (k->why) return 0;
            }
        }

        /* the value */
        uint32_t EV = 3;
        if (ctype != 2) {
            EV = tblcode(k, ctype == 0 ? 1u : ctype == 1 ? 2u : 3u, ctype == 0 ? cl->cubic_table : ctype == 1 ? cl->linear_table : cl->step_table, 16u * ((flags >> 2) & 3), ws, wn, &alias);
            if (k->why) return 0;
            if (EV > 8) return fail(k, ANIM_PASS_CALLBACK);
        }
        int fam = (int)(EV / 3u), kind = (int)(EV % 3u);
        int valid = r[0x1c] != 0;
        int32_t idx = (int32_t)ld32(r + 8), last = (int32_t)nk - 1;
        float v;
        if (!valid) {
            if (idx < 0 || idx > last) return fail(k, ANIM_PASS_VALUE);
            if (kind) { CK(vscale); CK(voffset); }
        }
        if (fam == 0) {
            float f0 = ldf(r), f1c = ldf(r + 4);
            CK(f0); CK(f1c);
            float len = f1c - f0;
            CK(len);
            float A0, A1, A2, A3;
            int at_last = 0;
            if (valid) {
                A0 = ldf(r + 0x0c); A1 = ldf(r + 0x10); A2 = ldf(r + 0x14); A3 = ldf(r + 0x18);
                CK(A0); CK(A1); CK(A2); CK(A3);
            } else {
                float val0, sl0 = 0, val1 = 0, sl1 = 0;
                uint8_t kt[16];
                at_last = idx == last;
                if (kind == 0) {
                    alias |= OVL(ka, 8ull * nk);
                    const uint8_t *kp = rd(k, ka + 8ull * (uint32_t)idx, at_last ? 4 : 16, kt);
                    if (!kp) return 0;
                    val0 = ldf(kp);
                    CK(val0);
                    if (!at_last) { sl0 = ldf(kp + 4); val1 = ldf(kp + 8); sl1 = ldf(kp + 12); CK(sl0); CK(val1); CK(sl1); }
                } else {
                    uint32_t sz = kind == 1 ? 2 : 1;
                    alias |= OVL(ka, 8ull + 2ull * sz * nk);
                    const uint8_t *kp = rd(k, ka + 8 + 2ull * sz * (uint32_t)idx, at_last ? sz : 4 * sz, kt);
                    if (!kp) return 0;
                    uint32_t c0, c1 = 0, c2 = 0, c3 = 0;
                    if (kind == 1) { c0 = ld16(kp); if (!at_last) { c1 = ld16(kp + 2); c2 = ld16(kp + 4); c3 = ld16(kp + 6); } }
                    else { c0 = kp[0]; if (!at_last) { c1 = kp[1]; c2 = kp[2]; c3 = kp[3]; } }
                    val0 = sfma(&vc, (float)c0, vscale, voffset, &bad);
                    if (!at_last) {
                        uint8_t ht[8];
                        const uint8_t *hp = rd(k, ka, 8, ht);
                        if (!hp) return 0;
                        float ss = ldf(hp), so = ldf(hp + 4);
                        CK(ss); CK(so);
                        sl0 = sfma(&vc, (float)c1, ss, so, &bad);
                        val1 = sfma(&vc, (float)c2, vscale, voffset, &bad);
                        sl1 = sfma(&vc, (float)c3, ss, so, &bad);
                    }
                }
                if (at_last) { v = val0; A0 = A1 = A2 = A3 = 0; }
                else {
                    r[0x1c] = 1;
                    float dv = val1 - val0;
                    CK(dv);
                    float s = sl0 + sl1;
                    CK(s);
                    float ls = smul(&vc, len, s);
                    A3 = sfma(&vc, dv, -2.0f, ls, &bad);
                    float f = sfma(&vc, sl0, 2.0f, sl1, &bad);
                    float lf = smul(&vc, len, f);
                    A2 = sfma(&vc, dv, 3.0f, -lf, &bad);
                    A1 = smul(&vc, len, sl0);
                    A0 = val0;
                    stf(r + 0x0c, A0); stf(r + 0x10, A1); stf(r + 0x14, A2); stf(r + 0x18, A3);
                    wm |= 0x1ffff000u;
                }
            }
            if (!at_last) {
                float d = fw - f0;
                CK(d);
                float t = sdiv(&vc, d, len);
                float B = sfma(&vc, A3, t, A2, &bad);
                float C = sfma(&vc, A1, t, A0, &bad);
                float tb = smul(&vc, t, B);
                v = sfma(&vc, tb, t, C, &bad);
            }
        } else if (fam == 1) {
            float g, h = 0;
            int at_last = 0;
            if (valid) { g = ldf(r + 0x0c); h = ldf(r + 0x10); CK(g); CK(h); }
            else {
                uint32_t sz = kind == 0 ? 4 : kind == 1 ? 2 : 1;
                alias |= OVL(ka, (uint64_t)sz * nk);
                g = keyv(k, ka, kind, (uint32_t)idx, vscale, voffset, &vc, &bad);
                at_last = idx == last;
                if (!at_last) {
                    stf(r + 0x0c, g);
                    h = keyv(k, ka, kind, (uint32_t)idx + 1, vscale, voffset, &vc, &bad) - g;
                    CK(h);
                    r[0x1c] = 1;
                    stf(r + 0x10, h);
                    wm |= 0x100ff000u;
                }
                if (k->why) return 0;
            }
            if (at_last) v = g;
            else {
                float f0 = ldf(r), f1c = ldf(r + 4);
                CK(f0); CK(f1c);
                float d = fw - f0;
                CK(d);
                float hd = smul(&vc, h, d);
                float den = f1c - f0;
                CK(den);
                float q = sdiv(&vc, hd, den);
                v = g + q;
                CK(v);
            }
        } else {
            if (valid) { v = ldf(r + 0x0c); CK(v); }
            else {
                uint32_t sz = kind == 0 ? 4 : kind == 1 ? 2 : 1;
                alias |= OVL(ka, (uint64_t)sz * nk);
                v = keyv(k, ka, kind, (uint32_t)idx, vscale, voffset, &vc, &bad);
                if (k->why) return 0;
                r[0x1c] = 1;
                stf(r + 0x0c, v);
                wm |= 0x1000f000u;
            }
        }
        float val = v + acc;
        CK(val);
        if (bad | vc_bad0(&vc)) return fail(k, ANIM_PASS_VALUE);
        if (alias) return fail(k, ANIM_PASS_ALIAS);
        if (wm) {
            if (LIKELY(rs != NULL)) {
                __builtin_memcpy(rs, r, 32);
                uint32_t sh = coff & 63;
                rsbm[0] |= (uint64_t)wm << sh;
                if (sh > 32) rsbm[1] |= (uint64_t)wm >> (64 - sh);
            } else if (!rec_store(k, ca, r, wm)) return 0;
        }
        if (LIKELY(rv != NULL)) {
            stf(rv + off, val);
            uint32_t o = roff + off, sh = o & 63;
            rvbm[o >> 6] |= 0xfull << sh;
            if (sh > 60) rvbm[(o >> 6) + 1] |= 0xfull >> (64 - sh);
        } else if (!wr(k, result + off, &val, 4)) return 0;
    }
    return 1;
#undef OVL
}
/* The common one-curve bone can run from sample's loop without entering the
   general evaluator. A failed specialization leaves all proposed bytes alone. */
static inline __attribute__((always_inline)) int sample_linear_bone(
    K *k, WritePage *cache_page, WritePage *result_page,
    uint64_t hdr, uint64_t cache, uint64_t result, float frame)
{
    uint32_t coff = (uint32_t)cache & 4095u, roff = (uint32_t)result & 4095u;
    if (coff > 4096u - 32u || roff > 4096u - 48u ||
        cache - k->ibase < k->ibytes || result - k->ibase < k->ibytes || !okf(frame)) return 0;
    uint64_t curves = g64(k, hdr + 8);
    if (k->why) return -1;
    const uint8_t *cv, *F, *KP;
    int sp = span(k, curves, 48, &cv);
    if (sp <= 0) return sp;
    uint32_t fk = ld32(cv + 0x10), flags = fk & 0xffffu, off = ld32(cv + 0x14);
    if ((flags & 0x40f0u) != 0x4010u || fk >> 16 != 2 || off > 44) return 0;
    uint32_t s1 = (flags & 3) + 3u * ((flags >> 10) & 1), s2 = 16u + ((flags >> 2) & 3);
    if (!((k->twv >> s1) & (k->twv >> s2) & 1) || k->twc[s1] != 0 || k->twc[s2] != 3) return 0;
    uint64_t fa = ld64(cv), ka = ld64(cv + 8);
    if (ovl(hdr + 46, 1, cache, 32) | ovl(hdr + 46, 1, result, 48) |
        ovl(hdr + 8, 8, cache, 32) | ovl(hdr + 8, 8, result, 48) |
        ovl(curves, 48, cache, 32) | ovl(curves, 48, result, 48) | ovl(cache, 32, result, 48) |
        ovl(fa, 12, cache, 32) | ovl(fa, 12, result, 48) |
        ovl(ka, 8, cache, 32) | ovl(ka, 8, result, 48)) return 0;
    uint8_t *cache_shadow = write_page(k, cache_page, cache);
    if (!cache_shadow) return -1;
    uint8_t *rs = cache_shadow + coff;
    float start = ldf(cv + 0x18), end = ldf(cv + 0x1c), f1o = ldf(rs + 4);
    if (frame > end || frame < start || f1o > frame || rs[0x1c] == 1 ||
        !linear_bounded(_mm_setr_ps(start, end, f1o, frame))) return 0;
    sp = span(k, fa, 8, &F);
    if (sp <= 0) return sp;
    uint32_t b0 = ld32(F), b1 = ld32(F + 4);
    float f0 = bf(b0), f1 = bf(b1);
    if (!(f0 <= frame && frame < f1) ||
        !linear_bounded(_mm_castsi128_ps(_mm_loadl_epi64((const __m128i *)(const void *)F)))) return 0;
    float d = frame - f0, estimate_numerator = d * 2.0f, den = f1 - f0;
    if (!(estimate_numerator / den < 2.0f)) return 0;
    sp = span(k, ka, 8, &KP);
    if (sp <= 0) return sp;
    if (!linear_bounded(_mm_castsi128_ps(_mm_loadl_epi64((const __m128i *)(const void *)KP)))) return 0;
    float g = ldf(KP), h = ldf(KP + 4) - g;
    float hd = h * d, q = hd / den, v = g + q, val = v + 0.0f;
    uint8_t *result_shadow = write_page(k, result_page, result);
    if (!result_shadow) return -1;
    uint64_t *cbm = (uint64_t *)(void *)(cache_shadow + 4096) + (coff >> 6);
    uint64_t *rbm = (uint64_t *)(void *)(result_shadow + 4096);
    linear_store(rs, cbm, coff, result_shadow + roff, rbm, roff,
                 off, b0, b1, 0, g, h, val);
    return 1;
}

/* 4 adjacent one-curve bones with the same admitted operation. The whole batch's
   proposed cache/result ranges are excluded from every lane's inputs before
   following those inputs. Otherwise evaluate each bone normally in order. */
#define LINEAR_BATCH 4
/* Use an already served guest page. A miss leaves the normal bone walk
   to request the span when it needs it. */
static inline __attribute__((always_inline)) const uint8_t *resident_span(K *k, uint64_t a, uint32_t n)
{
    uint32_t off = (uint32_t)a & 4095u;
    if (off + n > 4096u) return NULL;
    uint32_t i = (uint32_t)(a >> 12) & (NSLOT - 1);
    if (k->key[i] != a >> 12) return NULL;
    uint64_t d = a - k->ibase;
    if (d < k->ibytes || (a + n - 1) - k->ibase < k->ibytes) return NULL;
    return k->cur[i] + off;
}

static NOINLINE int sample_linear_batch(K *k, WritePage *cache_page, WritePage *result_page,
    uint64_t hdr, uint64_t cache, uint64_t result, float frame)
{
    const uint32_t cn = 32u * LINEAR_BATCH, rn = 48u * LINEAR_BATCH;
    const uint32_t need = (1u << 0) | (1u << 16);
    if ((k->twv & need) != need || k->twc[0] != 0 || k->twc[16] != 3) return 0;
    uint32_t coff = (uint32_t)cache & 4095u, roff = (uint32_t)result & 4095u;
    if (coff > 4096u - cn || roff > 4096u - rn ||
        cache - k->ibase < k->ibytes || (cache + cn - 1) - k->ibase < k->ibytes ||
        result - k->ibase < k->ibytes || (result + rn - 1) - k->ibase < k->ibytes ||
        !okf(frame) || ovl(cache, cn, result, rn)) return 0;
    uint32_t hn = 56u * (LINEAR_BATCH - 1) + 39u;
    if (ovl(hdr + 8, hn, cache, cn) || ovl(hdr + 8, hn, result, rn)) return 0;
    const uint8_t *headers = resident_span(k, hdr + 8, hn);
    if (!headers) return 0;
    for (uint32_t j = 0; j < LINEAR_BATCH; j++) if (headers[56u * j + 38] != 1) return 0;
    uint8_t *cs = write_page(k, cache_page, cache);
    if (!cs) return -1;

    uint32_t offsets[LINEAR_BATCH];
    __m128 lane[4];
    for (uint32_t j = 0; j < LINEAR_BATCH; j++) {
        uint64_t curves = ld64(headers + 56u * j);
        if (ovl(curves, 48, cache, cn) | ovl(curves, 48, result, rn)) return 0;
        const uint8_t *cv = resident_span(k, curves, 48);
        if (!cv) return 0;
        uint32_t fk = ld32(cv + 0x10), off = ld32(cv + 0x14);
        /* f32 frames, f32 linear values, and the first search table half. */
        if ((fk & 0xffff44ffu) != 0x00024010u || off > 44) return 0;
        const uint8_t *rs = cs + coff + 32u * j;
        float start = ldf(cv + 0x18), end = ldf(cv + 0x1c), f1o = ldf(rs + 4);
        if (frame > end || frame < start || f1o > frame || rs[0x1c] == 1 ||
            !linear_bounded(_mm_setr_ps(start, end, f1o, frame))) return 0;
        uint64_t fa = ld64(cv), ka = ld64(cv + 8);
        if (ovl(fa, 12, cache, cn) | ovl(fa, 12, result, rn) |
            ovl(ka, 8, cache, cn) | ovl(ka, 8, result, rn)) return 0;
        const uint8_t *F = resident_span(k, fa, 8);
        if (!F) return 0;
        float f0 = ldf(F), f1 = ldf(F + 4);
        if (!(f0 <= frame && frame < f1) ||
            !linear_bounded(_mm_castsi128_ps(_mm_loadl_epi64((const __m128i *)(const void *)F)))) return 0;
        /* In these bounds the estimate is in [0,2]. Even an estimate rounded
           to 2 uses the last key, on the same page as the pair read here. */
        const uint8_t *KP = resident_span(k, ka, 8);
        if (!KP) return 0;
        __m128 keys = _mm_castsi128_ps(_mm_loadl_epi64((const __m128i *)(const void *)KP));
        if (!linear_bounded(keys)) return 0;
        lane[j] = _mm_movelh_ps(_mm_castsi128_ps(_mm_loadl_epi64((const __m128i *)(const void *)F)), keys);
        offsets[j] = off;
    }
#if LINEAR_BATCH == 2
    lane[2] = lane[3] = _mm_setr_ps(0.0f, 1.0f, 0.0f, 0.0f);
#endif
    _MM_TRANSPOSE4_PS(lane[0], lane[1], lane[2], lane[3]);
    __m128 f0 = lane[0], f1 = lane[1], g = lane[2], k1 = lane[3];
    __m128 d = _mm_sub_ps(_mm_set1_ps(frame), f0), den = _mm_sub_ps(f1, f0);
    __m128 q = _mm_div_ps(_mm_add_ps(d, d), den);
    if ((_mm_movemask_ps(_mm_cmplt_ps(q, _mm_set1_ps(2.0f))) & ((1 << LINEAR_BATCH) - 1)) != (1 << LINEAR_BATCH) - 1)
        return 0;
    __m128 h = _mm_sub_ps(k1, g), hd = _mm_mul_ps(h, d), q2 = _mm_div_ps(hd, den);
    __m128 vals = _mm_add_ps(_mm_add_ps(g, q2), _mm_setzero_ps());
    uint8_t *out = write_page(k, result_page, result);
    if (!out) return -1;
    uint64_t *cbm = (uint64_t *)(void *)(cs + 4096), *rbm = (uint64_t *)(void *)(out + 4096);
    _MM_TRANSPOSE4_PS(f0, f1, g, h);
    __m128 records[4] = { f0, f1, g, h };
    float value[4];
    _mm_storeu_ps(value, vals);
    for (uint32_t j = 0; j < LINEAR_BATCH; j++) {
        uint32_t c = coff + j * 32u, r = roff + j * 48u;
        __m128 x = records[j];  /* f0, f1, g, h */
        uint32_t b0 = (uint32_t)_mm_cvtsi128_si32(_mm_castps_si128(x));
        uint32_t b1 = (uint32_t)_mm_extract_epi32(_mm_castps_si128(x), 1);
        linear_store(cs + c, cbm + (c >> 6), c, out + r, rbm, r, offsets[j], b0, b1, 0,
                     _mm_cvtss_f32(_mm_shuffle_ps(x, x, 2)), _mm_cvtss_f32(_mm_shuffle_ps(x, x, 3)), value[j]);
    }
    return 1;
}

#undef CK
#define CK(x) (bad |= !okf(x))
#endif /* FUSED */

/* --------------------------------------------------------------------- sampling a clip (if its clock has changed) */

static int sample(K *k, uint64_t C)
{
    uint8_t ct[128];
    const uint8_t *cp = rd(k, C, 128, ct);
    if (!cp) return 0;
    uint64_t clk = ld64(cp + 8), cache = ld64(cp + 48), results = ld64(cp + 72), bind = ld64(cp + 88), hdrs = ld64(cp + 112);
    int32_t cap = (int32_t)ld32(cp + 56), usedc = (int32_t)ld32(cp + 60);
    uint32_t lb = ld32(cp + 64), n = ld16(cp + 100), sel = ld32(cp + 124);
    uint32_t cb = g32(k, clk);
    if (k->why) return 0;
    uint32_t ca = cb & 0x7fffffffu, la = lb & 0x7fffffffu;
    if (ca > 0x7f800000u || la > 0x7f800000u) return fail(k, ANIM_PASS_VALUE);
    if (k->fz && ((ca && ca < 0x00800000u) || (la && la < 0x00800000u))) return fail(k, ANIM_PASS_VALUE);
    if (cb == lb || (ca | la) == 0) return 1;

    const AnimPassLibrary *lib = k->lib;
    uint64_t tb = g64i(k, lib->sample_table_cell);
    uint64_t fn = g64i(k, tb + 16u * (sel & 3));
    if (k->why) return 0;
    if (fn != lib->sample_cached) return fail(k, ANIM_PASS_CALLBACK);
    if (n > MAX_BONES) return fail(k, ANIM_PASS_ROOM);
    /* Every binding word is read. A view in one page can serve the entire walk. */
    const uint8_t *words = NULL;
    if (n && span(k, bind, 4u * n, &words) < 0) return 0;
    if (usedc >= 1 && usedc <= cap) {
        uint64_t coff = 0;
#if FUSED
        WritePage cache_page = { .number = UINT64_MAX }, result_page = { .number = UINT64_MAX };
#endif
        for (uint32_t i = 0; i < n; i++) {
#if FUSED
            if (words && i + LINEAR_BATCH <= n && k->twv) {
                uint32_t inhibited = 0;
                for (uint32_t j = 0; j < LINEAR_BATCH; j++) inhibited |= ld32(words + 4u * (i + j));
                if (!(inhibited & 0x40000000u)) {
                    int batch = sample_linear_batch(k, &cache_page, &result_page, hdrs + 56ull * i,
                        cache + 32ull * coff, results + 48ull * i, bf(cb));
                    if (batch < 0) return 0;
                    if (batch > 0) { coff += LINEAR_BATCH; i += LINEAR_BATCH - 1; continue; }
                }
            }
#endif
            uint32_t b = words ? ld32(words + 4u * i) : g32(k, bind + 4ull * i);
            uint64_t hdr = hdrs + 56ull * i;
            uint32_t ncv = g8(k, hdr + 46);
            if (k->why) return 0;
            if (!(b & 0x40000000u) && ncv) {
#if FUSED
                uint64_t ca = cache + 32ull * coff, ra = results + 48ull * i;
                int hot = ncv == 1 ? sample_linear_bone(k, &cache_page, &result_page, hdr, ca, ra, bf(cb)) : 0;
                if (hot < 0 || (hot == 0 && !eval_bone_general(k, hdr, ncv, ca, ra, bf(cb)))) return 0;
#else
                return fail(k, ANIM_PASS_BUILD);
#endif
            }
            coff += ncv;
        }
        if (!reg(k, RK_HDR, hdrs, 56ull * n) || !reg(k, RK_CACHE, cache, 32ull * coff) ||
            !reg(k, RK_RES, results, 48ull * n) || !reg(k, RK_BIND, bind, 4ull * n)) return 0;
    } else {
        for (uint32_t i = 0; i < n; i++) {
            uint32_t b = words ? ld32(words + 4u * i) : g32(k, bind + 4ull * i);
            if (k->why) return 0;
            if (!(b & 0x40000000u)) return fail(k, ANIM_PASS_CALLBACK);
        }
    }
    uint32_t nb = g32(k, g64(k, C + 8));
    if (k->why) return 0;
    return w32(k, C + 64, nb);
}

/* -------------------------------------------------------------------- Appendix B: rows and additive contributions */

/* the result's bytes the rotation and blend steps read: +0..+27, +32..+43, and +44..+47 for a quaternion */
static NOINLINE const uint8_t *res_cross(K *k, uint64_t ra, uint8_t *tmp, int angles_only)
{
    memset(tmp, 0, 48);
    uint8_t t[32];
    const uint8_t *p = rd(k, ra, 28, t);
    if (!p) return NULL;
    memcpy(tmp, p, 28);
    if (!(p = rd(k, ra + 32, 12, t))) return NULL;
    memcpy(tmp + 32, p, 12);
    if (!angles_only && (tmp[2] & 0x30)) {
        if (!(p = rd(k, ra + 44, 4, t))) return NULL;
        memcpy(tmp + 44, p, 4);
    }
    return tmp;
}
static inline __attribute__((always_inline)) const uint8_t *res_get(K *k, uint64_t ra, uint8_t *tmp, int angles_only)
{
    uint32_t off = (uint32_t)ra & 4095u;
    if (LIKELY(off <= 4096u - 48u)) return rd(k, ra, 48, tmp);
    return res_cross(k, ra, tmp, angles_only);
}

/* Appendix B, 4.1: the three rows from a quaternion (lane 3 of each row is +0) */
static inline __attribute__((always_inline)) void rows_quat_v(const uint8_t *res, __m128 *rw, Vc *c)
{
    __m128 v = _mm_loadu_ps((const float *)(const void *)(res + 0x20));
    __m128 xyz = _mm_and_ps(v, M012);
    __m128 yzx = _mm_shuffle_ps(xyz, xyz, _MM_SHUFFLE(3, 0, 2, 1));
    __m128 zxy = _mm_shuffle_ps(xyz, xyz, _MM_SHUFFLE(3, 1, 0, 2));
    __m128 qqq = _mm_shuffle_ps(v, v, _MM_SHUFFLE(3, 3, 3, 3));
    __m128i uv = vabs(v), ux = _mm_castps_si128(_mm_and_ps(_mm_castsi128_ps(uv), M012));
    __m128 sq = _mm_mul_ps(xyz, xyz), m1 = _mm_mul_ps(yzx, xyz), m2 = _mm_mul_ps(zxy, qqq);
    __m128i lo = UMIN(c->lo, vdec(uv)), pl = c->pl;
    pl = UMIN(pl, _mm_or_si128(vabs(sq), veq0(ux)));
    pl = UMIN(pl, _mm_or_si128(vabs(m1), veq0(UMIN(_mm_shuffle_epi32(ux, _MM_SHUFFLE(3, 0, 2, 1)), ux))));
    pl = UMIN(pl, _mm_or_si128(vabs(m2), veq0(UMIN(_mm_shuffle_epi32(ux, _MM_SHUFFLE(3, 1, 0, 2)), _mm_shuffle_epi32(uv, _MM_SHUFFLE(3, 3, 3, 3))))));
    __m128 SQ = _mm_add_ps(sq, sq), M1 = _mm_add_ps(m1, m1), M2 = _mm_add_ps(m2, m2);
    __m128 S = _mm_add_ps(_mm_shuffle_ps(SQ, SQ, _MM_SHUFFLE(3, 1, 2, 2)), _mm_shuffle_ps(SQ, SQ, _MM_SHUFFLE(3, 0, 0, 1)));
    __m128 D = _mm_sub_ps(_mm_set1_ps(1.0f), S), P = _mm_add_ps(M1, M2), M = _mm_sub_ps(M1, M2);
    /* the doubles, the sum of squares and 1 - S are never nonzero below 2^-125 once the products pass; a value that
       is not finite reaches D, P or M */
    __m128i uP = vabs(P), uM = vabs(M);
    c->mx = SMAX(c->mx, SMAX(vabs(D), SMAX(uP, uM)));
    c->lo = UMIN(lo, UMIN(vdec(uP), vdec(uM)));
    c->pl = pl;
    rw[0] = _mm_shuffle_ps(_mm_unpacklo_ps(D, P), M, _MM_SHUFFLE(3, 2, 1, 0));
    rw[1] = _mm_shuffle_ps(_mm_shuffle_ps(M, D, _MM_SHUFFLE(1, 1, 0, 0)), P, _MM_SHUFFLE(3, 1, 2, 0));
    rw[2] = _mm_shuffle_ps(_mm_shuffle_ps(P, M, _MM_SHUFFLE(1, 1, 2, 2)), _mm_shuffle_ps(D, P, _MM_SHUFFLE(3, 3, 2, 2)), _MM_SHUFFLE(2, 0, 2, 0));
}

#if FUSED
/* Appendix B, 4.2 and 4.3: the three rows from three angles, one angle a lane (lane 3 an angle of zero). The ten
   coefficients are checked by the caller when it loads them. */
static inline __attribute__((always_inline)) void rows_angles_v(const uint8_t *res, const float *SC, const float *CC, __m128 *rw, __m128 *okp)
{
    __m128 ok = *okp;
    const __m128 sgn = _mm_set1_ps(-0.0f), one = _mm_set1_ps(1.0f);
    __m128 a = _mm_and_ps(_mm_loadu_ps((const float *)(const void *)(res + 0x20)), M012);
    ok = _mm_and_ps(ok, vok(a));
    __m128 t = vmulck(a, _mm_set1_ps(bf(0x3e22f983u)), &ok);
    __m128 m = _mm_round_ps(t, _MM_FROUND_TO_NEAREST_INT | _MM_FROUND_NO_EXC);
    ok = _mm_and_ps(ok, vok(m));
    __m128 r = vfmack3(_mm_set1_ps(-bf(0x40c90fdbu)), m, a, &ok);
    const __m128 PI = _mm_set1_ps(bf(0x40490fdbu)), HALFPI = _mm_set1_ps(bf(0x3fc90fdbu));
    __m128 fo1 = _mm_cmpgt_ps(r, HALFPI);
    r = _mm_blendv_ps(r, _mm_sub_ps(PI, r), fo1);
    __m128 fo2 = _mm_cmplt_ps(r, _mm_xor_ps(HALFPI, sgn));
    r = _mm_blendv_ps(r, _mm_sub_ps(_mm_xor_ps(PI, sgn), r), fo2);
    __m128 fold = _mm_or_ps(fo1, fo2);
    __m128 q = vmulck(r, r, &ok), nq = _mm_xor_ps(q, sgn);
    __m128 u = vfmack3(nq, _mm_set1_ps(SC[0]), _mm_set1_ps(SC[1]), &ok);
    u = vfmack3(q, u, _mm_set1_ps(-SC[2]), &ok);
    u = vfmack3(q, u, _mm_set1_ps(SC[3]), &ok);
    u = vfmack3(q, u, _mm_set1_ps(-SC[4]), &ok);
    u = vfmack3(q, u, one, &ok);
    __m128 s = vmulck(r, u, &ok);
    __m128 c = vfmack3(nq, _mm_set1_ps(CC[0]), _mm_set1_ps(CC[1]), &ok);
    c = vfmack3(q, c, _mm_set1_ps(-CC[2]), &ok);
    c = vfmack3(q, c, _mm_set1_ps(CC[3]), &ok);
    c = vfmack3(q, c, _mm_set1_ps(-CC[4]), &ok);
    c = vfmack3(q, c, one, &ok);
    c = _mm_xor_ps(c, _mm_and_ps(fold, sgn));
    /* g = (c1c2, c1s2, s1c2, s1s2) */
    __m128 hi = _mm_unpackhi_ps(c, s);                                              /* c2, s2, -, - */
    __m128 g = vmulck(_mm_shuffle_ps(c, s, _MM_SHUFFLE(1, 1, 1, 1)), _mm_movelh_ps(hi, hi), &ok);
    __m128 s0 = _mm_shuffle_ps(s, s, 0), c0 = _mm_shuffle_ps(c, c, 0);
    __m128 x = _mm_and_ps(_mm_shuffle_ps(g, c, _MM_SHUFFLE(1, 1, 3, 2)), M012);     /* s1c2, s1s2, c1, +0 */
    __m128 hs = _mm_unpackhi_ps(s, c);                                              /* s2, c2, -, - */
    __m128 y = _mm_movelh_ps(hs, _mm_setzero_ps());                                 /* s2, c2, +0, +0 */
    __m128 a1 = vmulck(x, s0, &ok), a2 = vmulck(x, c0, &ok), b1 = vmulck(y, c0, &ok), b2 = vmulck(y, s0, &ok);
    b1 = _mm_xor_ps(b1, _mm_castsi128_ps(_mm_setr_epi32((int)0x80000000u, 0, 0, 0)));
    b2 = _mm_xor_ps(b2, _mm_castsi128_ps(_mm_setr_epi32(0, (int)0x80000000u, 0, 0)));
    __m128 ns = _mm_and_ps(_mm_xor_ps(s, sgn), M012);
    rw[0] = _mm_shuffle_ps(g, ns, _MM_SHUFFLE(3, 1, 1, 0));
    rw[1] = _mm_add_ps(a1, b1);
    rw[2] = _mm_add_ps(a2, b2);
    *okp = _mm_and_ps(ok, _mm_and_ps(vok(rw[1]), vok(rw[2])));
}

/* the two blend rows from three angles through the sine table (Appendix B, 2.2 and 2.3); tp: the table in place when
   all of it is, else each entry is read where it lies */
static inline __attribute__((always_inline)) int blend_rows_euler_v(K *k, const uint8_t *res, uint64_t table, const uint8_t *tp, __m128 *Up, __m128 *Vp, __m128 *okp)
{
    __m128 ok = *okp;
    __m128 a = _mm_and_ps(_mm_loadu_ps((const float *)(const void *)(res + 0x20)), M012);
    ok = _mm_and_ps(ok, vok(a));
    __m128 t = vmulck(a, _mm_set1_ps(bf(0x4e22f983u)), &ok);
    __m128 ta = _mm_and_ps(t, _mm_castsi128_ps(_mm_set1_epi32(0x7fffffff)));
    if (UNLIKELY(_mm_movemask_ps(_mm_cmplt_ps(ta, _mm_set1_ps(9223372036854775808.0f))) != 15)) return fail(k, ANIM_PASS_VALUE);
    float tf[4];
    _mm_storeu_ps(tf, t);
    int64_t n0 = (int64_t)tf[0], n1 = (int64_t)tf[1], n2 = (int64_t)tf[2];
    uint32_t e0 = (uint32_t)(n0 >> 24) & 255u, e1 = (uint32_t)(n1 >> 24) & 255u, e2 = (uint32_t)(n2 >> 24) & 255u;
    __m128 f = _mm_mul_ps(_mm_cvtepi32_ps(_mm_setr_epi32((int)(n0 & 0xffffff), (int)(n1 & 0xffffff), (int)(n2 & 0xffffff), 0)),
                          _mm_set1_ps(1.0f / 16777216.0f));
    const uint8_t *p0, *p1, *p2;
    uint8_t tt[48];
    if (LIKELY(tp != NULL)) { p0 = tp + 16u * e0; p1 = tp + 16u * e1; p2 = tp + 16u * e2; }
    else {
        p0 = rd(k, table + 16ull * e0, 16, tt); p1 = rd(k, table + 16ull * e1, 16, tt + 16); p2 = rd(k, table + 16ull * e2, 16, tt + 32);
        if (!p0 || !p1 || !p2) return 0;
    }
    __m128 E0 = _mm_loadu_ps((const float *)(const void *)p0), E1 = _mm_loadu_ps((const float *)(const void *)p1);
    __m128 E2 = _mm_loadu_ps((const float *)(const void *)p2), E3 = _mm_setzero_ps();
    ok = _mm_and_ps(ok, _mm_and_ps(vok(E0), _mm_and_ps(vok(E1), vok(E2))));
    _MM_TRANSPOSE4_PS(E0, E1, E2, E3);                       /* E0: C, E1: S, E2: dC, E3: dS, one angle a lane */
    __m128 c = vfmack3(E2, f, E0, &ok), sn = vfmack3(E3, f, E1, &ok);
    /* x1 = (pA, pF, pB, pC), x2 = (pD, pE, pG, 0) */
    __m128 x1 = vmulck(_mm_shuffle_ps(sn, c, _MM_SHUFFLE(0, 1, 0, 0)), _mm_shuffle_ps(sn, c, _MM_SHUFFLE(2, 2, 2, 1)), &ok);
    __m128 x2 = vmulck(c, _mm_shuffle_ps(sn, sn, _MM_SHUFFLE(3, 0, 2, 2)), &ok);
    /* (U1, U2, V1, V2) = fma((pA, pC, pA, pD), (cos2, sin1, sin2, sin1), (-pD, pF, pC, -pG)) */
    __m128 av = _mm_insert_ps(_mm_shuffle_ps(x1, x1, _MM_SHUFFLE(0, 0, 3, 0)), x2, (0 << 6) | (3 << 4));
    __m128 bv = _mm_insert_ps(_mm_shuffle_ps(sn, sn, _MM_SHUFFLE(1, 2, 1, 1)), c, (2 << 6) | (0 << 4));
    __m128 cv = _mm_shuffle_ps(x2, x1, _MM_SHUFFLE(3, 1, 2, 0));          /* pD, pG, pF, pC */
    cv = _mm_shuffle_ps(cv, cv, _MM_SHUFFLE(1, 3, 2, 0));                 /* pD, pF, pC, pG */
    cv = _mm_xor_ps(cv, _mm_castsi128_ps(_mm_setr_epi32((int)0x80000000u, 0, 0, (int)0x80000000u)));
    __m128 F = vfmack(av, bv, cv, &ok);
    __m128 u = _mm_shuffle_ps(x1, F, _MM_SHUFFLE(1, 0, 2, 2));            /* pB, pB, U1, U2 */
    __m128 v = _mm_shuffle_ps(x2, F, _MM_SHUFFLE(3, 2, 1, 1));            /* pE, pE, V1, V2 */
    *Up = _mm_and_ps(_mm_shuffle_ps(u, u, _MM_SHUFFLE(3, 3, 2, 0)), M012);
    *Vp = _mm_and_ps(_mm_shuffle_ps(v, v, _MM_SHUFFLE(3, 3, 2, 0)), M012);
    *okp = ok;
    return 1;
}

/* Appendix B, 2.4, for a weight that is acceptable and not zero: the weighted result added into the private record */
static inline __attribute__((always_inline)) void blend_tail_v(uint8_t *rec, const uint8_t *res, __m128 U, __m128 V, __m256 wv, float w, Vc8 *c, int *badp)
{
    const __m256i z = _mm256_setzero_si256(), am = _mm256_set1_epi32(0x7fffffff), m1 = _mm256_set1_epi32(-1);
    const __m256 m = _mm256_castsi256_ps(_mm256_setr_epi32(-1, -1, -1, 0, -1, -1, -1, 0));
    __m256 ST = _mm256_and_ps(_mm256_insertf128_ps(_mm256_castps128_ps256(_mm_loadu_ps((const float *)(const void *)(res + 4))),
                                                   _mm_loadu_ps((const float *)(const void *)(res + 16)), 1), m);
    __m256 UV = _mm256_insertf128_ps(_mm256_castps128_ps256(U), V, 1);
    __m256 R01 = _mm256_loadu_ps((const float *)(const void *)rec), R23 = _mm256_loadu_ps((const float *)(const void *)(rec + 32));
    __m256 P1 = _mm256_mul_ps(ST, wv), P2 = _mm256_mul_ps(UV, wv);
    __m256 N01 = _mm256_add_ps(R01, P1), N23 = _mm256_add_ps(R23, P2);
    /* the record holds zeros and sums this pass already accepted; a factor that is not finite makes the sum not
       finite (the weight is finite and not zero, or the clip is declined anyway) */
    __m256i uS = _mm256_and_si256(_mm256_castps_si256(ST), am), uP = _mm256_and_si256(_mm256_castps_si256(P1), am);
    __m256i uU = _mm256_and_si256(_mm256_castps_si256(UV), am), uQ = _mm256_and_si256(_mm256_castps_si256(P2), am);
    __m256i uN = _mm256_and_si256(_mm256_castps_si256(N01), am), uM = _mm256_and_si256(_mm256_castps_si256(N23), am);
    __m256i pl = _mm256_min_epu32(_mm256_or_si256(_mm256_min_epu32(uS, uP), _mm256_cmpeq_epi32(uS, z)),
                                  _mm256_or_si256(_mm256_min_epu32(uU, uQ), _mm256_cmpeq_epi32(uU, z)));
    c->pl = _mm256_min_epu32(c->pl, pl);
    c->lo = _mm256_min_epu32(c->lo, _mm256_min_epu32(_mm256_add_epi32(uN, m1), _mm256_add_epi32(uM, m1)));
    c->mx = _mm256_max_epi32(c->mx, _mm256_max_epi32(uN, uM));
    _mm256_storeu_ps((float *)(void *)rec, N01);
    _mm256_storeu_ps((float *)(void *)(rec + 32), N23);
    st32(rec + 0x40, ld32(rec + 0x40) | ~ld32(res));
    float nw = w + ldf(rec + 0x44);
    *badp |= !okf(nw);
    stf(rec + 0x44, nw);
}
#else
/* Appendix B, 2.4: the weighted result added into the record's first 0x48 bytes (the record is private) */
static void blend_tail(uint8_t *rec, const uint8_t *res, const float *U, const float *V, float w, int *badp)
{
    int bad = 0;
    float z = 0.0f * w;
    CK(w);
    for (int j = 0; j < 3; j++) {
        float sc = ldf(res + 4 + 4 * j), tr = ldf(res + 16 + 4 * j);
        float r0 = ldf(rec + 4 * j), r1 = ldf(rec + 16 + 4 * j), r2 = ldf(rec + 32 + 4 * j), r3 = ldf(rec + 48 + 4 * j);
        CK(sc); CK(tr); CK(r0); CK(r1); CK(r2); CK(r3);
        float n0 = r0 + cmul(sc, w, &bad), n1 = r1 + cmul(tr, w, &bad), n2 = r2 + cmul(U[j], w, &bad), n3 = r3 + cmul(V[j], w, &bad);
        CK(n0); CK(n1); CK(n2); CK(n3);
        stf(rec + 4 * j, n0); stf(rec + 16 + 4 * j, n1); stf(rec + 32 + 4 * j, n2); stf(rec + 48 + 4 * j, n3);
    }
    for (int j = 0; j < 4; j++) {
        float r = ldf(rec + 12 + 16 * j);
        CK(r);
        float nv = r + z;
        CK(nv);
        stf(rec + 12 + 16 * j, nv);
    }
    st32(rec + 0x40, ld32(rec + 0x40) | ~ld32(res));
    float ow = ldf(rec + 0x44);
    CK(ow);
    float nw = w + ow;
    CK(nw);
    stf(rec + 0x44, nw);
    *badp |= bad;
}
#endif

/* Appendix B, 3: the two blend rows from a quaternion (lane 3 of each is +0) */
static inline __attribute__((always_inline)) void blend_rows_quat_v(const uint8_t *res, __m128 *Up, __m128 *Vp, Vc *c)
{
    __m128 v = _mm_loadu_ps((const float *)(const void *)(res + 0x20)), dv = _mm_add_ps(v, v);
    __m128i uv = vabs(v), ux = _mm_castps_si128(_mm_and_ps(_mm_castsi128_ps(uv), M012));
    __m128 xyz = _mm_and_ps(v, M012), dxyz = _mm_and_ps(dv, M012);
    __m128 dq = _mm_shuffle_ps(dv, dv, _MM_SHUFFLE(3, 3, 3, 3));
    __m128 sq = _mm_mul_ps(xyz, dxyz);                                                                        /* xx, yy, zz */
    __m128 m1 = _mm_mul_ps(_mm_shuffle_ps(xyz, xyz, _MM_SHUFFLE(3, 2, 2, 1)), _mm_shuffle_ps(dxyz, dxyz, _MM_SHUFFLE(3, 0, 1, 0))); /* yx, zy, zx */
    __m128 m2 = _mm_mul_ps(_mm_shuffle_ps(xyz, xyz, _MM_SHUFFLE(3, 0, 2, 1)), dq);                            /* yq, zq, xq */
    /* a doubled value is zero exactly when the value is, and is never nonzero below 2^-125 once the value passes */
    __m128i lo = UMIN(c->lo, vdec(uv)), pl = c->pl;
    pl = UMIN(pl, _mm_or_si128(vabs(sq), veq0(ux)));
    pl = UMIN(pl, _mm_or_si128(vabs(m1), veq0(UMIN(_mm_shuffle_epi32(ux, _MM_SHUFFLE(3, 2, 2, 1)), _mm_shuffle_epi32(ux, _MM_SHUFFLE(3, 0, 1, 0))))));
    pl = UMIN(pl, _mm_or_si128(vabs(m2), veq0(UMIN(_mm_shuffle_epi32(ux, _MM_SHUFFLE(3, 0, 2, 1)), _mm_shuffle_epi32(uv, _MM_SHUFFLE(3, 3, 3, 3))))));
    __m128 T = _mm_sub_ps(_mm_set1_ps(1.0f), sq);                                                             /* t1, t0, - */
    __m128 t, ua, ub, va, vb;
    t = _mm_shuffle_ps(T, m1, _MM_SHUFFLE(2, 0, 1, 1));   ua = _mm_shuffle_ps(t, t, _MM_SHUFFLE(3, 3, 2, 0));    /* t0, yx, zx */
    t = _mm_shuffle_ps(sq, m2, _MM_SHUFFLE(0, 1, 2, 2));  ub = _mm_shuffle_ps(t, t, _MM_SHUFFLE(3, 3, 2, 0));    /* zz, zq, yq */
    t = _mm_shuffle_ps(m1, T, _MM_SHUFFLE(0, 0, 1, 0));   va = _mm_shuffle_ps(t, t, _MM_SHUFFLE(1, 1, 2, 0));    /* yx, t1, zy */
    t = _mm_shuffle_ps(m2, sq, _MM_SHUFFLE(2, 2, 2, 1));  vb = _mm_shuffle_ps(t, t, _MM_SHUFFLE(1, 1, 2, 0));    /* zq, zz, xq */
    ub = _mm_xor_ps(ub, _mm_castsi128_ps(_mm_setr_epi32((int)0x80000000u, (int)0x80000000u, 0, 0)));
    vb = _mm_xor_ps(vb, _mm_castsi128_ps(_mm_setr_epi32(0, (int)0x80000000u, (int)0x80000000u, 0)));
    __m128 U = _mm_and_ps(_mm_add_ps(ua, ub), M012), V = _mm_and_ps(_mm_add_ps(va, vb), M012);
    /* 1 - a product is never nonzero below 2^-125; a value that is not finite reaches U or V */
    __m128i uU = vabs(U), uV = vabs(V);
    c->mx = SMAX(c->mx, SMAX(uU, uV));
    c->lo = UMIN(lo, UMIN(vdec(uU), vdec(uV)));
    c->pl = pl;
    *Up = U; *Vp = V;
}

/* ------------------------------------------------------------------------------------------------ direct output */

static int scatter(K *k, uint64_t C, uint64_t obj)
{
    const AnimPassLibrary *lib = k->lib;
    uint8_t ct[128];
    const uint8_t *cp = rd(k, C, 128, ct);
    if (!cp) return 0;
    uint32_t sel = (ld32(cp + 124) >> 2) & 3, n = ld16(cp + 100);
    uint64_t results = ld64(cp + 72), bind = ld64(cp + 88);
    if (sel == 3) return fail(k, ANIM_PASS_MODE);
    uint64_t ident = g64i(k, lib->rotation_cells[sel]);
    uint64_t skel = g64(k, obj + 248);
    uint64_t out = g64(k, skel + 24);
    if (k->why) return 0;
    if (n > MAX_BONES) return fail(k, ANIM_PASS_ROOM);
    /* Every binding word is read. A view in one page can serve the entire walk. */
    const uint8_t *words = NULL;
    if (n && span(k, bind, 4u * n, &words) < 0) return 0;
    int have_coef = 0, bad = 0;
    float SC[5], CC[5];
    uint32_t top = 0;
    __m128 ok = ALL4;
    Vc vc;
    vc_init(&vc);
    for (uint32_t i = 0; i < n; i++) {
        uint32_t b;
        if (LIKELY(words != NULL)) b = ld32(words + 4u * i);
        else {
            b = g32(k, bind + 4ull * i);
            if (k->why) return 0;
        }
        uint32_t idx = b & 0x7fffu;
        if ((b >> 31) || idx == 0x7fffu) continue;
        if (ident != lib->rotation_rows) return fail(k, ANIM_PASS_CALLBACK);
        if (idx >= MAX_BONES) return fail(k, ANIM_PASS_ROOM);
        uint8_t rt[48];
        const uint8_t *res = res_get(k, results + 48ull * i, rt, 0);
        if (!res) return 0;
        __m128 rw[3];
        if (res[2] & 0x30) rows_quat_v(res, rw, &vc);
        else {
#if FUSED
            if (!have_coef) {
                uint8_t t1[20], t2[20];
                const uint8_t *sp = rd(k, g64(k, lib->sine_polynomial_cell), 20, t1);
                if (!sp) return 0;
                __builtin_memcpy(SC, sp, 20);
                const uint8_t *cq = rd(k, g64(k, lib->cosine_polynomial_cell), 20, t2);
                if (!cq) return 0;
                __builtin_memcpy(CC, cq, 20);
                for (int j = 0; j < 5; j++) { CK(SC[j]); CK(CC[j]); }
                have_coef = 1;
            }
            rows_angles_v(res, SC, CC, rw, &ok);
#else
            return fail(k, ANIM_PASS_BUILD);
#endif
        }
        uint32_t w0r = ld32(res);
        __m128 scv = _mm_and_ps(_mm_loadu_ps((const float *)(const void *)(res + 4)), M012);
        __m128 trv = _mm_and_ps(_mm_loadu_ps((const float *)(const void *)(res + 16)), M012);
        uint64_t bone = out + 96ull * idx;
        uint32_t off = (uint32_t)bone & 4095u;
        if (LIKELY(off <= 4096u - 96u)) {
            int32_t sl = wslot(k, bone);
            if (UNLIKELY(sl < 0)) return 0;
            uint8_t *d = k->sh[sl] + off;
            uint64_t *bm = bm_of(k, (uint32_t)sl);
            st32(d, (ld32(d) & ~FLAGMASK) | (w0r & FLAGMASK));
            _mm_storeu_ps((float *)(void *)(d + 16), scv);
            _mm_storeu_ps((float *)(void *)(d + 32), rw[0]);
            _mm_storeu_ps((float *)(void *)(d + 48), rw[1]);
            _mm_storeu_ps((float *)(void *)(d + 64), rw[2]);
            _mm_storeu_ps((float *)(void *)(d + 80), trv);
            mark_rec(bm, off, 0xffffffffffff000full, 0xffffffffull);
        } else {
            uint8_t buf[80];
            _mm_storeu_ps((float *)(void *)buf, scv);
            _mm_storeu_ps((float *)(void *)(buf + 16), rw[0]);
            _mm_storeu_ps((float *)(void *)(buf + 32), rw[1]);
            _mm_storeu_ps((float *)(void *)(buf + 48), rw[2]);
            _mm_storeu_ps((float *)(void *)(buf + 64), trv);
            uint32_t w0 = g32(k, bone);
            if (k->why) return 0;
            w0 = (w0 & ~FLAGMASK) | (w0r & FLAGMASK);
            if (!w32(k, bone, w0) || !wr(k, bone + 16, buf, 80)) return 0;
        }
        if (idx + 1 > top) top = idx + 1;
    }
    if (bad || _mm_movemask_ps(ok) != 15 || vc_bad(&vc)) return fail(k, ANIM_PASS_VALUE);
    if (!reg(k, RK_RES, results, 48ull * n) || !reg(k, RK_BIND, bind, 4ull * n) || !reg(k, RK_SKEL, skel + 24, 50) ||
        !reg(k, RK_OUT, out, 96ull * top)) return 0;
    return 1;
}

/* ---------------------------------------------------------------------------------------- the several-layer path */

static int acc_clear(K *k, uint64_t rec, uint32_t bc)
{
    if (!bc) return 1;
    if (k->acc_n && k->acc_at != rec) return fail(k, ANIM_PASS_ALIAS);
    uint64_t n = 80ull * bc, end = rec + n;
    if (end < rec) return fail(k, ANIM_PASS_RANGE);
    for (uint64_t no = rec >> 12; no <= (end - 1) >> 12; no++) {
        if ((no << 12) - k->ibase < k->ibytes || ((no << 12) + 4095) - k->ibase < k->ibytes) return fail(k, ANIM_PASS_RANGE);
        if (slot_slow(k, no) < 0) return 0;
    }
    if (!reg(k, RK_ACC, rec, n)) return 0;
    k->acc_at = rec;
    memset(k->acc, 0, n);
    if (bc > k->acc_n) k->acc_n = bc;
    return 1;
}

static int add_clip(K *k, uint64_t L, uint32_t bc)
{
    const AnimPassLibrary *lib = k->lib;
    uint64_t st = k->state, C = L + 24;
    float w = bf(g32(k, L + 16));
    if (k->why) return 0;
    if (w != w) return fail(k, ANIM_PASS_VALUE);
    if (absf(w) < THRESH) return 1;
    uint32_t pf = g32(k, st + 36) & ~8u;
    if (k->why || !w32(k, st + 36, pf)) return 0;
    uint64_t mt = g64(k, C);
    uint64_t m = g64i(k, mt + 24);
    if (k->why) return 0;
    if (m != lib->sample_if_changed) return fail(k, ANIM_PASS_CALLBACK);
    if (!sample(k, C)) return 0;
    uint8_t ct[128];
    const uint8_t *cp = rd(k, C, 128, ct);
    if (!cp) return 0;
    uint32_t sel = (ld32(cp + 124) >> 2) & 3, n = ld16(cp + 100);
    uint64_t results = ld64(cp + 72), bind = ld64(cp + 88);
    uint64_t base = g64i(k, lib->blend_table_cell);
    uint64_t aux = g64(k, st + 48);
    uint64_t fn = g64i(k, base + (aux ? 96u : 0u) + 48u * ((pf >> 2) & 1) + 16u * sel);
    if (k->why) return 0;
    int quat;
    if (fn == lib->blend_angles) quat = 0;
    else if (fn == lib->blend_quaternions) quat = 1;
    else return fail(k, ANIM_PASS_MODE);
    if (n > MAX_BONES) return fail(k, ANIM_PASS_ROOM);
    /* Every binding word is read. A view in one page can serve the entire walk. */
    const uint8_t *words = NULL;
    if (n && span(k, bind, 4u * n, &words) < 0) return 0;
    if (!reg(k, RK_RES, results, 48ull * n) || !reg(k, RK_BIND, bind, 4ull * n)) return 0;
    int bad = !okf(w);
    __m128 ok = ALL4;
    Vc vc;
    vc_init(&vc);
#if FUSED
    uint64_t table = 0;
    const uint8_t *tp = NULL;
    int have_table = 0;
    __m256 wv = _mm256_set1_ps(w);
    Vc8 vc8;
    vc8.mx = _mm256_setzero_si256(); vc8.lo = vc8.pl = _mm256_set1_epi32(-1);
#endif
    for (uint32_t i = 0; i < n; i++) {
        uint32_t b;
        if (LIKELY(words != NULL)) b = ld32(words + 4u * i);
        else {
            b = g32(k, bind + 4ull * i);
            if (k->why) return 0;
        }
        uint32_t idx = b & 0x7fffu;
        if ((b >> 31) || idx == 0x7fffu) continue;
        if (idx >= bc) return fail(k, ANIM_PASS_ALIAS);
        uint8_t rt[48];
        const uint8_t *res = res_get(k, results + 48ull * i, rt, !quat);
        if (!res) return 0;
        __m128 U, V;
        if (quat && (res[2] & 0x30)) blend_rows_quat_v(res, &U, &V, &vc);
        else {
#if FUSED
            if (!have_table) {
                table = g64i(k, lib->sine_table_cell);
                if (k->why) return 0;
                uint64_t d = table - k->ibase;
                if (d < k->ibytes && k->ibytes - d >= ANIM_SINCOS_BYTES) tp = k->image + d;
                have_table = 1;
            }
            if (!blend_rows_euler_v(k, res, table, tp, &U, &V, &ok)) return 0;
#else
            return fail(k, ANIM_PASS_BUILD);
#endif
        }
#if FUSED
        blend_tail_v(k->acc + 80u * idx, res, U, V, wv, w, &vc8, &bad);
#else
        float Uf[4], Vf[4];
        _mm_storeu_ps(Uf, U); _mm_storeu_ps(Vf, V);
        blend_tail(k->acc + 80u * idx, res, Uf, Vf, w, &bad);
#endif
    }
#if FUSED
    if (vc8_bad(&vc8)) bad = 1;
#endif
    if (bad || _mm_movemask_ps(ok) != 15 || vc_bad(&vc)) return fail(k, ANIM_PASS_VALUE);
    return 1;
}

static int normalize(K *k, uint32_t bc)
{
    int bad = 0;
#if FUSED
    const __m256i am = _mm256_set1_epi32(0x7fffffff);
    __m256i mx = _mm256_setzero_si256(), pl = _mm256_set1_epi32(-1);
#endif
    for (uint32_t i = 0; i < bc; i++) {
        uint8_t *r = k->acc + 80u * i;
        float w = ldf(r + 68);
        if (absf(w) < THRESH) continue;
        float d = w - 1.0f;
        if (absf(d) >= THRESH) {
            float rc = 1.0f / w;
            CK(rc);
#if FUSED
            /* the eight values are zeros and sums this pass accepted; the reciprocal is not zero */
            __m256 x = _mm256_loadu_ps((const float *)(const void *)r), p = _mm256_mul_ps(x, _mm256_set1_ps(rc));
            __m256i ux = _mm256_and_si256(_mm256_castps_si256(x), am), up = _mm256_and_si256(_mm256_castps_si256(p), am);
            pl = _mm256_min_epu32(pl, _mm256_or_si256(up, _mm256_cmpeq_epi32(ux, _mm256_setzero_si256())));
            mx = _mm256_max_epi32(mx, up);
            _mm256_storeu_ps((float *)(void *)r, p);
#else
            for (int j = 0; j < 8; j++) {
                float x = ldf(r + 4 * j), p = x * rc;
                bad |= !okf(x) | !okf(p) | ((p == 0.0f) & (x != 0.0f) & (rc != 0.0f));
                stf(r + 4 * j, p);
            }
#endif
        }
        stf(r + 68, 1.0f);
    }
#if FUSED
    {
        Vc8 c;
        c.mx = mx; c.pl = pl; c.lo = _mm256_set1_epi32(-1);
        bad |= vc8_bad(&c);
    }
#endif
    if (bad) return fail(k, ANIM_PASS_VALUE);
    uint32_t pf = (g32(k, k->state + 36) & ~0x18u) | 8u;
    if (k->why) return 0;
    return w32(k, k->state + 36, pf);
}

/* Appendix C: a kernel does not answer a NaN, nor under flush-to-zero a nonzero value below 2^-125. A NaN reaches the
   last values of its step, which are the ones tested; the small values are tested one by one (TINY: the running
   smallest magnitude - 1) */
#define TINY(lo, x) ((lo) = UMIN((lo), vdec(vabs(x))))
#define YZX(x) _mm_shuffle_ps((x), (x), _MM_SHUFFLE(3, 0, 2, 1))
#define ZXY(x) _mm_shuffle_ps((x), (x), _MM_SHUFFLE(3, 1, 0, 2))

static int matrices(K *k, uint32_t bc, uint64_t out)
{
    uint32_t mode = g32(k, k->state + 36) & 6u;
    if (k->why) return 0;
    int any = 0;
    const int fz = k->fz;
    __m128 bad = _mm_setzero_ps();
    __m128i lo = _mm_set1_epi32(-1), lo3 = lo;
    for (uint32_t i = 0; i < bc; i++) {
        const uint8_t *in = k->acc + 80u * i;
        if (absf(ldf(in + 0x44)) < THRESH) continue;
        any = 1;
        uint32_t fw = ~ld32(in + 0x40) & FLAGMASK;
        __m128 scale = _mm_loadu_ps((const float *)(const void *)in), trans = _mm_loadu_ps((const float *)(const void *)(in + 16));
        __m128 r0, r1, r2;
        int stop = 0;
        if (mode) {
            __m128 v = _mm_loadu_ps((const float *)(const void *)(in + 0x20));
            __m128 xyz = _mm_and_ps(v, M012);
            __m128 sq = _mm_mul_ps(xyz, xyz), m1 = _mm_mul_ps(YZX(xyz), xyz);
            __m128 m2 = _mm_mul_ps(ZXY(xyz), _mm_shuffle_ps(v, v, _MM_SHUFFLE(3, 3, 3, 3)));
            __m128 SQ = _mm_add_ps(sq, sq), M1 = _mm_add_ps(m1, m1), M2 = _mm_add_ps(m2, m2);
            __m128 S = _mm_add_ps(_mm_shuffle_ps(SQ, SQ, _MM_SHUFFLE(3, 1, 2, 2)), _mm_shuffle_ps(SQ, SQ, _MM_SHUFFLE(3, 0, 0, 1)));
            __m128 D = _mm_sub_ps(_mm_set1_ps(1.0f), S), P = _mm_add_ps(M1, M2), M = _mm_sub_ps(M1, M2);
            /* lane 3 of the products is a zero or a NaN, never small; the doubles, the sum of squares and 1 - S are
               never small once the products pass */
            bad = _mm_or_ps(bad, _mm_and_ps(_mm_or_ps(_mm_cmpunord_ps(D, P), _mm_cmpunord_ps(M, M)), M012));
            if (fz) { TINY(lo, v); TINY(lo, sq); TINY(lo, m1); TINY(lo, m2); TINY(lo, P); TINY(lo, M); }
            r0 = _mm_and_ps(_mm_shuffle_ps(_mm_unpacklo_ps(D, P), M, _MM_SHUFFLE(3, 2, 1, 0)), M012);
            r1 = _mm_and_ps(_mm_shuffle_ps(_mm_shuffle_ps(M, D, _MM_SHUFFLE(1, 1, 0, 0)), P, _MM_SHUFFLE(3, 1, 2, 0)), M012);
            r2 = _mm_and_ps(_mm_shuffle_ps(_mm_shuffle_ps(P, M, _MM_SHUFFLE(1, 1, 2, 2)), _mm_shuffle_ps(D, P, _MM_SHUFFLE(3, 3, 2, 2)), _MM_SHUFFLE(2, 0, 2, 0)), M012);
        } else {
#if FUSED
            __m128 a = _mm_loadu_ps((const float *)(const void *)(in + 0x30)), u = _mm_loadu_ps((const float *)(const void *)(in + 0x20));
            bad = _mm_or_ps(bad, _mm_cmpunord_ps(a, a));
            __m128 pa = _mm_mul_ps(a, a);
            if (fz) {
                TINY(lo, a);
                /* under flush-to-zero a square below the smallest normal is a zero (its exact value is below 2^-126) */
                pa = _mm_and_ps(pa, _mm_cmpge_ps(pa, _mm_set1_ps(bf(0x00800000u))));
            }
            __m128 t = _mm_add_ps(pa, _mm_shuffle_ps(pa, pa, _MM_SHUFFLE(1, 0, 3, 2)));      /* lanes 2, 3: pa2 + pa0, pa3 + pa1 */
            __m128 hi = _mm_movehl_ps(t, t);
            float sa = _mm_cvtss_f32(_mm_add_ss(hi, _mm_shuffle_ps(hi, hi, 1)));
            r0 = r1 = r2 = _mm_setzero_ps();
            if (sa == 0.0f) stop = 1;                    /* (a NaN sum has a NaN term, already counted) */
            else {
                __m128 g = _mm_mul_ps(YZX(u), ZXY(a));
                __m128 c = _mm_fnmadd_ps(YZX(a), ZXY(u), g);
                __m128 pc = _mm_mul_ps(c, c);
                __m128 t2 = _mm_add_ps(pc, _mm_shuffle_ps(pc, pc, _MM_SHUFFLE(1, 0, 3, 2)));
                __m128 hi2 = _mm_movehl_ps(t2, t2);
                float sc = _mm_cvtss_f32(_mm_add_ss(hi2, _mm_shuffle_ps(hi2, hi2, 1)));
                bad = _mm_or_ps(bad, _mm_cmpunord_ps(u, c));
                if (fz) {
                    TINY(lo, u); TINY(lo, t); TINY(lo, g); TINY(lo, c); TINY(lo, pc); TINY(lo, t2);
                    TINY(lo, _mm_setr_ps(sa, sc, 0.0f, 0.0f));
                }
                if (sc == 0.0f) stop = 1;
                else {
                    __m128 l = _mm_sqrt_ps(_mm_setr_ps(sa, sc, 1.0f, 1.0f));
                    __m128 il = _mm_div_ps(_mm_set1_ps(1.0f), l);
                    if (fz) { TINY(lo, l); TINY(lo, il); }
                    __m128 nn = _mm_mul_ps(a, _mm_shuffle_ps(il, il, _MM_SHUFFLE(0, 0, 0, 0)));
                    __m128 mm = _mm_mul_ps(c, _mm_shuffle_ps(il, il, _MM_SHUFFLE(1, 1, 1, 1)));
                    __m128 h = _mm_mul_ps(YZX(nn), ZXY(mm));
                    __m128 e = _mm_fnmadd_ps(YZX(mm), ZXY(nn), h);
                    bad = _mm_or_ps(bad, _mm_and_ps(_mm_cmpunord_ps(e, e), M012));
                    if (fz) { TINY(lo3, nn); TINY(lo3, mm); TINY(lo3, h); TINY(lo3, e); }
                    __m128 z = _mm_setzero_ps();
                    r0 = e; r1 = nn; r2 = mm;
                    _MM_TRANSPOSE4_PS(r0, r1, r2, z);            /* row j = (e[j], n[j], m[j], +0) */
                    trans = _mm_and_ps(trans, M012);
                }
            }
#else
            return fail(k, ANIM_PASS_BUILD);
#endif
        }
        uint64_t bone = out + 96ull * i;
        uint32_t off = (uint32_t)bone & 4095u;
        if (LIKELY(off <= 4096u - 96u)) {
            int32_t sl = wslot(k, bone);
            if (UNLIKELY(sl < 0)) return 0;
            uint8_t *d = k->sh[sl] + off;
            uint64_t *bm = bm_of(k, (uint32_t)sl);
            st32(d, (ld32(d) & ~FLAGMASK) | fw);
            _mm_storeu_ps((float *)(void *)(d + 16), scale);
            _mm_storeu_ps((float *)(void *)(d + 80), trans);
            if (stop) mark_rec(bm, off, 0x00000000ffff000full, 0xffff0000ull);
            else {
                _mm_storeu_ps((float *)(void *)(d + 32), r0);
                _mm_storeu_ps((float *)(void *)(d + 48), r1);
                _mm_storeu_ps((float *)(void *)(d + 64), r2);
                mark_rec(bm, off, 0xffffffffffff000full, 0xffffffffull);
            }
        } else {
            uint8_t buf[80];
            _mm_storeu_ps((float *)(void *)buf, scale);
            _mm_storeu_ps((float *)(void *)(buf + 16), r0);
            _mm_storeu_ps((float *)(void *)(buf + 32), r1);
            _mm_storeu_ps((float *)(void *)(buf + 48), r2);
            _mm_storeu_ps((float *)(void *)(buf + 64), trans);
            uint32_t w0 = g32(k, bone);
            if (k->why) return 0;
            w0 = (w0 & ~FLAGMASK) | fw;
            if (!w32(k, bone, w0)) return 0;
            if (stop) { if (!wr(k, bone + 0x10, buf, 16) || !wr(k, bone + 0x50, buf + 64, 16)) return 0; }
            else if (!wr(k, bone + 0x10, buf, 80)) return 0;
        }
    }
    lo3 = _mm_or_si128(lo3, _mm_setr_epi32(0, 0, 0, -1));
    if (_mm_movemask_ps(bad) | _mm_movemask_epi8(vunder(UMIN(lo, lo3), 0x00ffffff))) return fail(k, ANIM_PASS_VALUE);
    if (any && !reg(k, RK_OUT, out, 96ull * bc)) return 0;
    return 1;
}

/* ------------------------------------------------------------------------------------------- layers and groups */

static inline uint64_t layer_at(K *k, uint32_t id)
{
    uint32_t lc = g32(k, k->state + 56);
    return g64(k, k->state + 64) + 176ull * (id < lc ? id : 0u);
}

/* 0: declined; 1: not eligible; 2: eligible. *flags: the layer's flags after the update */
static int eligibility(K *k, uint64_t L, uint32_t *flags)
{
    uint64_t st = k->state;
    uint32_t fl = g16(k, L + 172) & ~0x07c0u;
    if (k->why || !w16(k, L + 172, (uint16_t)fl)) return 0;
    if ((fl & 2) || (((fl >> 2) ^ (fl >> 5)) & 1)) return fail(k, ANIM_PASS_BINDING);
    uint64_t rb = g64(k, L + 8);
    if (k->why) return 0;
    if (rb) {
        uint32_t rev = g32(k, rb + 24), saved = g32(k, L + 168);
        if (k->why) return 0;
        if (rev != saved) return fail(k, ANIM_PASS_BINDING);
    }
    int32_t di = (int16_t)g16(k, L + 2);
    uint32_t pc = g32(k, st + 144);
    uint32_t d = (uint32_t)di < pc ? (uint32_t)di : 0u;
    uint32_t df = g8(k, g64(k, st + 152) + 40ull * d + 32);
    if (k->why) return 0;
    if (!reg(k, RK_LAYER, L, 176)) return 0;
    *flags = fl;
    return (df & 4) ? 2 : 1;
}

static int observer(K *k, int entry)
{
    uint64_t ob = g64(k, k->state + 208);
    if (k->why) return 0;
    if (!ob) return 1;
    uint64_t mt = g64(k, ob);
    uint64_t e = g64i(k, mt + 8u * (uint32_t)entry);
    uint64_t def = g64i(k, k->lib->pose_observer_cells[entry]);
    if (k->why) return 0;
    if (e != def) return fail(k, ANIM_PASS_CALLBACK);
    return 1;
}

static int single(K *k, uint64_t G, uint64_t obj)
{
    uint32_t id = g16(k, g64(k, G + 8)), fl;
    uint64_t L = layer_at(k, id);
    if (k->why) return 0;
    int e = eligibility(k, L, &fl);
    if (e != 2) return e;
    if (!sample(k, L + 24) || !observer(k, 0)) return 0;
    return scatter(k, L + 24, obj);
}

static int multi(K *k, uint64_t G, uint64_t obj, uint32_t act)
{
    uint64_t st = k->state;
    uint64_t skel = g64(k, obj + 248);
    uint32_t bc = g16(k, skel + 72);
    if (k->why || !w16(k, st + 34, (uint16_t)bc)) return 0;
    uint32_t pf = g32(k, st + 36) | 8u;
    if (k->why || !w32(k, st + 36, pf)) return 0;
    if (bc > MAX_BONES) return fail(k, ANIM_PASS_ROOM);
    uint64_t rec = g64(k, st + 24);
    if (k->why || !reg(k, RK_SKEL, skel + 24, 50) || !acc_clear(k, rec, bc)) return 0;
    uint32_t n = g32(k, G);
    if (n > act) n = act;
    uint64_t ids = g64(k, G + 8);
    if (k->why) return 0;
    if (n > MAX_RET) return fail(k, ANIM_PASS_ROOM);
    uint16_t *ret = (uint16_t *)(void *)(k->store + ACC_BYTES);
    uint32_t *dir = (uint32_t *)(void *)(k->store + ACC_BYTES + MAX_RET * 2u);
    uint32_t nret = 0, ndir = 0;
    for (uint32_t i = 0; i < n; i++) {
        uint32_t id = g16(k, ids + 2ull * i), fl;
        if (k->why || !w16(k, st + 252, (uint16_t)id)) return 0;
        uint64_t L = layer_at(k, id);
        if (k->why) return 0;
        int e = eligibility(k, L, &fl);
        if (!e) return 0;
        if (e == 2) {
            if (fl & 8) return fail(k, ANIM_PASS_MODE);
            ret[nret++] = (uint16_t)id;
            if (fl & 1) dir[ndir++] = i;
        }
    }
    if (nret) {
        pf = g32(k, st + 36);
        uint32_t want = (pf & 6u) == 4u ? 2u : 2u * (g8(k, st + 254) & 1u);
        if (k->why) return 0;
        if (want != ((pf >> 1) & 3u)) return fail(k, ANIM_PASS_MODE);
        if (!w32(k, st + 36, 16u + 2u * want)) return 0;
        for (uint32_t j = 0; j < nret; j++) {
            if (!w16(k, st + 252, ret[j])) return 0;
            uint64_t L = layer_at(k, ret[j]);
            if (k->why || !add_clip(k, L, bc)) return 0;
        }
        if (!normalize(k, bc)) return 0;
    }
    if (!observer(k, 1)) return 0;
    uint64_t out = g64(k, skel + 24);
    if (k->why || !matrices(k, bc, out)) return 0;
    for (uint32_t j = 0; j < ndir; j++) {
        uint64_t L = layer_at(k, dir[j]);
        if (k->why || !sample(k, L + 24) || !scatter(k, L + 24, obj)) return 0;
    }
    return 1;
}

static int pass(K *k)
{
    const AnimPassCall *c = k->c;
    const AnimPassLibrary *lib = k->lib;
    uint64_t st = g64(k, c->model + 64);
    if (k->why) return 0;
    if (!st) return fail(k, ANIM_PASS_RANGE);
    k->state = st;
    if ((int32_t)g32(k, st + 144) <= 0) return !k->why;
    uint32_t gc = g32(k, st + 8);
    if (k->why) return 0;
    if (gc == 0) return 1;
    if (gc > MAX_GROUPS) return fail(k, ANIM_PASS_ROOM);
    if (!reg(k, RK_STATE, st, 256)) return 0;
    for (uint32_t g = 0; g < gc; g++) {
        uint64_t G = g64(k, st + 16) + 24ull * g;
        uint32_t act = g16(k, G + 16);
        if (k->why) return 0;
        if (!act) continue;
        uint64_t cell = g64(k, g64(k, c->bindings + 40) + 8ull * g);
        uint64_t obj = g64(k, cell);
        uint8_t t1[1];
        const uint8_t *rp = rd_ro(k, g64i(k, lib->ready_cell), 1, t1);
        if (k->why || !rp) return 0;
        uint8_t ready = __atomic_load_n(rp, __ATOMIC_ACQUIRE);
        if (!(ready & 1)) return fail(k, ANIM_PASS_INITIALIZATION);
        if (!obj) continue;
        uint64_t first = g64_ro(k, g64_ro(k, obj));
        uint64_t cls = g64_ro(k, lib->primary_class_cell);
        if (k->why) return 0;
        if (first != cls) return fail(k, ANIM_PASS_CALLBACK);
        uint32_t status = g16(k, obj + 18) | 0x100u;
        if (k->why || !w16(k, obj + 18, (uint16_t)status) || !w64(k, st + 232, obj) || !w16(k, st + 244, (uint16_t)g)) return 0;
        if (!reg(k, RK_OBJ, obj, 256)) return 0;
        if (!(act == 1 ? single(k, G, obj) : multi(k, G, obj, act))) return 0;
    }
    return !k->why;
}

/* ----------------------------------------------------------------------------------------------- the run list */

static int emit(K *k, uint32_t *count)
{
    AnimPassRun *runs = k->c->runs;
    uint32_t nr = 0;
    if (k->acc_n) {
        runs[nr].at = k->acc_at; runs[nr].bytes = k->acc; runs[nr].n = 80u * k->acc_n;
        nr++;
    }
    for (uint32_t i = 0; i < k->nsh; i++) {
        uint32_t sl = k->shl[i];
        const uint8_t *sh = k->sh[sl];
        const uint64_t *bm = bm_of(k, sl);
        uint64_t pa = k->key[sl] << 12;
        int32_t open = -1;
        for (uint32_t wi = 0; wi < 64; wi++) {
            uint64_t w = bm[wi];
            uint32_t base = wi * 64;
            if (open >= 0) {
                if (w == ~0ull) continue;
                uint32_t e = (uint32_t)__builtin_ctzll(~w);
                if (nr >= ANIM_PASS_MAX_RUNS) return fail(k, ANIM_PASS_ROOM);
                runs[nr].at = pa + (uint32_t)open; runs[nr].bytes = sh + open; runs[nr].n = base + e - (uint32_t)open;
                nr++;
                open = -1;
                w &= ~0ull << e;
            }
            while (w) {
                uint32_t s = (uint32_t)__builtin_ctzll(w);
                uint64_t t = w + (w & (0ull - w));
                if (t == 0) { open = (int32_t)(base + s); break; }
                uint32_t e = (uint32_t)__builtin_ctzll(t);
                if (nr >= ANIM_PASS_MAX_RUNS) return fail(k, ANIM_PASS_ROOM);
                runs[nr].at = pa + base + s; runs[nr].bytes = sh + base + s; runs[nr].n = e - s;
                nr++;
                w &= t;
            }
        }
        if (open >= 0) {
            if (nr >= ANIM_PASS_MAX_RUNS) return fail(k, ANIM_PASS_ROOM);
            runs[nr].at = pa + (uint32_t)open; runs[nr].bytes = sh + open; runs[nr].n = 4096u - (uint32_t)open;
            nr++;
        }
    }
    *count = nr;
    return 1;
}

int anim_model_pass(const AnimPassCall *call, uint32_t *run_count, int *reason)
{
    *run_count = 0;
    if (!(call->passes & 1u)) { *reason = ANIM_PASS_DONE; return 1; }
    K k;
    k.c = call; k.lib = call->library; k.view = call->view;
    k.image = call->image; k.ibase = call->image_base; k.ibytes = call->image_bytes;
    k.store = call->store; k.state = 0;
    k.acc_at = 0; k.acc = call->store; k.acc_n = 0;
    k.used = ACC_BYTES + RET_BYTES;
    k.nov = 0; k.nsh = 0; k.nreg = 0; k.why = 0; k.fz = call->fz != 0; k.twv = 0;
    memset(k.key, 0xff, sizeof(uint64_t) * NSLOT);
    if (pass(&k) && !k.why && emit(&k, run_count)) { *reason = ANIM_PASS_DONE; return 1; }
    *run_count = 0;
    *reason = k.why ? k.why : ANIM_PASS_RANGE;
    return 0;
}
