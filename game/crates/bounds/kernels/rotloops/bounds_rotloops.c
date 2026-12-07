/* bounds_rotloops.c: the object's bounding sphere, one pass (SPEC.md), answered or declined whole. */
#if defined(__clang__)
#pragma STDC FP_CONTRACT OFF
#pragma clang fp contract(off)
#endif
#include "bounds_rotloops.h"
#include <stdint.h>
#include <string.h>
#include <emmintrin.h>
#if defined(__FMA__) || defined(__AVX2__)
#include <immintrin.h>
#endif

#define NB 0x00800000u              /* bits of N = 2^-126 */
#define MB 0x3fb33333u              /* bits of M */
#define COLD __attribute__((noinline, cold))

static inline uint32_t f2u(float f) { uint32_t u; memcpy(&u, &f, 4); return u; }
static inline float u2f(uint32_t u) { float f; memcpy(&f, &u, 4); return f; }
static inline uint64_t d2u(double d) { uint64_t u; memcpy(&u, &d, 8); return u; }
static inline double u2d(uint64_t u) { double d; memcpy(&d, &u, 8); return d; }
static inline uint32_t ld32(const unsigned char *p) { uint32_t v; memcpy(&v, p, 4); return v; }
static inline uint64_t ld64(const unsigned char *p) { uint64_t v; memcpy(&v, p, 8); return v; }
static inline float ldf(const unsigned char *p) { float v; memcpy(&v, p, 4); return v; }

/* [a, a+n) and [b, b+m) share a byte */
static inline int ov(uint64_t a, uint64_t n, uint64_t b, uint64_t m) { return ((a - b) < m) | ((b - a) < n); }

/* ---- exact binary32 arithmetic with the flush-to-zero rules (SPEC.md 1.1, 1.3) ---- */

/* exact a*b + c rounded once; *ps + *pe is the exact value */
static inline float fma_soft(float a, float b, float c, double *ps, double *pe)
{
    double p = (double)a * (double)b, dc = (double)c;      /* the product is exact in binary64 */
    double s = p + dc, bv = s - p;
    double e = (p - (s - bv)) + (dc - bv);                  /* two-sum: s + e is exact */
    *ps = s; *pe = e;
    if (e != 0.0) {                                         /* round to odd, then to binary32 */
        uint64_t u = d2u(s);
        if (!(u & 1)) { u += ((e > 0.0) == (s > 0.0)) ? 1 : (uint64_t)-1; s = u2d(u); }
    }
    return (float)s;
}

static inline float fl(float x, int fz)
{
    uint32_t u = f2u(x);
    return (fz && (u & 0x7fffffffu) < NB) ? u2f(u & 0x80000000u) : x;
}

static float x_mul(float a, float b, int fz, int *cls)
{
    a = fl(a, fz); b = fl(b, fz);
    double p = (double)a * (double)b;                       /* exact */
    if (fz) {
        double ap = __builtin_fabs(p);
        if (ap < 0x1p-126) {
            if (ap >= 0x1p-126 - 0x1p-150) *cls = 1;
            return u2f((uint32_t)(d2u(p) >> 32) & 0x80000000u);
        }
    }
    return (float)p;
}

static float x_add(float a, float b, int fz)
{
    float r = fl(a, fz) + fl(b, fz);
    return fl(r, fz);                                       /* a host result below N: exact value below N */
}

static float x_sub(float a, float b, int fz)
{
    float r = fl(a, fz) - fl(b, fz);
    return fl(r, fz);
}

static float x_fma(float a, float b, float c, int fz, int *cls)
{
    double s, e;
    a = fl(a, fz); b = fl(b, fz); c = fl(c, fz);
    float r = fma_soft(a, b, c, &s, &e);
    if (fz && s == s) {
        int neg = s < 0.0 || (s == 0.0 && (d2u(s) >> 63));
        double as = neg ? -s : s, ae = neg ? -e : e;        /* |exact| = as + ae */
        if (as < 0x1p-126 || (as == 0x1p-126 && ae < 0.0)) {
            const double X = 0x1p-126 - 0x1p-150;
            if (as > X || (as == X && ae >= 0.0)) *cls = 1;
            return u2f(neg ? 0x80000000u : 0u);
        }
    }
    return r;
}

static float x_sqrt(float a, int fz)
{
    return _mm_cvtss_f32(_mm_sqrt_ss(_mm_set_ss(fl(a, fz))));
}

typedef struct { float c[3], radius, hr, gr, far, half; } Sphere;

/* the whole sphere, operation by operation (SPEC.md 3.2 to 4); returns 1 on the boundary class */
static COLD int sphere_exact(const float pos[3], const float sc[3], const float lo[3], const float hi[3], float f,
                             int fz, Sphere *o)
{
    int cls = 0;
    const float M = u2f(MB);
    float hsx = x_mul(0.5f, sc[0], fz, &cls), hsy = x_mul(0.5f, sc[1], fz, &cls), hsz = x_mul(0.5f, sc[2], fz, &cls);
    float sx = x_add(lo[0], hi[0], fz), sy = x_add(lo[1], hi[1], fz), sz = x_add(lo[2], hi[2], fz);
    o->c[0] = x_add(x_mul(hsx, sx, fz, &cls), pos[0], fz);
    o->c[1] = x_add(x_mul(hsy, sy, fz, &cls), pos[1], fz);
    o->c[2] = x_add(x_mul(hsz, sz, fz, &cls), pos[2], fz);
    float hx = x_mul(x_sub(hi[0], lo[0], fz), hsx, fz, &cls);
    float hz = x_mul(x_sub(hi[2], lo[2], fz), hsz, fz, &cls);
    float ground = x_fma(hz, hz, x_mul(hx, hx, fz, &cls), fz, &cls);
    float height = x_mul(sc[1], x_sub(hi[1], lo[1], fz), fz, &cls);
    float hy = x_mul(height, 0.5f, fz, &cls);
    float full = x_fma(hy, hy, ground, fz, &cls);
    o->radius = x_mul(x_sqrt(full, fz), f, fz, &cls);
    o->hr = x_add(height, M, fz);
    o->gr = x_add(M, x_mul(f, x_sqrt(ground, fz), fz, &cls), fz);
    float t = x_add(o->radius, 10.0f, fz);
    o->far = x_mul(t, t, fz, &cls);
    o->half = x_mul(o->hr, 0.5f, fz, &cls);
    return cls;
}

/* ---- condition 7, field by field (only when a quick span test says the stored bytes are near) ---- */

typedef struct {
    uint64_t O, Y, L, T, E, W, S;
    int wrote, kind, hiy, hiz, empty;
} Reads;

static COLD int stored_read(const Reads *r)
{
    uint64_t fa[24], fn[24];
    int n = 0, n_marks;
#define F(a, len) (fa[n] = (a), fn[n] = (len), n++)
    /* read after both stores */
    F(r->Y + 0x8e0, 8);
    F(r->E + 0x31c, 12); F(r->E + 0x34c, 12); F(r->E + 0x3b8, 16);
    if (r->hiy) F(r->E + 0x3c8, 4);
    if (r->hiz) F(r->E + 0x3cc, 4);
    if (r->kind) F(r->E + 0x2c, 4);
    if (r->W) F(r->W + 0x150, 8);
    if (r->S) {
        F(r->S + 0x78, 4); F(r->S + 0xaf, 1);
        if (!r->empty) { F(r->S + 0x38, 4); F(r->S + 0xa5, 1); F(r->S + 0xb6, 2); }
    }
    n_marks = n;
    /* read after the state store only */
    F(r->Y + 0x950, 8);
    if (r->L) { F(r->L, 8); F(r->T + 0x30, 8); }
#undef F
    for (int i = 0; i < n; i++) {
        if (ov(fa[i], fn[i], r->O + 0xb8, 8)) return 1;
        if (r->wrote && i < n_marks && ov(fa[i], fn[i], r->O + 0x6c, 4)) return 1;
    }
    return 0;
}

/* ---- the pass ----
   pass() is instantiated twice. The hot copy (checked = 0) tests each record's reads, as a window that holds every
   span it may read, against the stored bytes [O + 0x6c, O + 0xc0) as soon as the record's address is known, and on
   a hit hands the call to the checked copy, which records the reads and decides condition 7 field by field. */

#define ALWAYS __attribute__((always_inline)) inline
static int pass_checked(const BoundsRotloopsCall *call, BoundsRotloopsResult *out, int *reason);

/* the window [b + lo, b + lo + n) touches [O + 0x6c, O + 0xc0) */
#define NEAR(b, lo, n) (((b) - O + (uint64_t)((lo) + (n) - 1 - 0x6c)) < (uint64_t)((n) + 0x53))
#define CHECK(b, lo, n) do { if (!checked && NEAR(b, lo, n)) return pass_checked(call, out, reason); } while (0)

static ALWAYS int pass(const BoundsRotloopsCall *call, BoundsRotloopsResult *out, int *reason, const int checked)
{
    const BoundsRotloopsView view = call->view;
    const uint64_t O = call->object, Y = call->system;
    const int fz = call->fz;
    Reads rd = {0};

    const unsigned char *po = view(O + 0x10, 0xb0);
    if (!po) goto range;
    const uint64_t E = ld64(po + 0x00), W = ld64(po + 0x08);
    const uint32_t marks = ld32(po + 0x5c);
    const int leave_full = !W | !ld64(po + 0x90) | ((call->state & 0x20) != 0);   /* conditions 9, 11, 14 */
    out->bias = ld32(po + 0x58);
    out->marks = marks & ~0x1000u;

    const unsigned char *py = view(Y + 0x8e0, 0x78);
    if (!py) goto range;
    const uint64_t L = ld64(py + 0x70);
    out->first_viewer = ld64(py);
    if (ld64(py) == call->viewers_end) goto path;
    CHECK(Y, 0x8e0, 0x78);

    /* the listener's views come last (they only decide whether the pass goes on); what they gate is known now */
    const int wrote = L != 0, kind = wrote & !(marks & 8);
    if (wrote & ((marks & 0x800) != 0)) goto path;
    out->marks_written = (uint32_t)wrote;

    /* the entity: one span from kind or pos to hi.x, and on to hi.z when that adds no page */
    CHECK(E, 0x2c, 0x3a4);
    const uint64_t eo = kind ? 0x2c : 0x31c;
    const uint64_t pg = (E + 0x3c7) >> 12;
    uint64_t eend = ((E + 0x3cf) >> 12) == pg ? 0x3d0 : ((E + 0x3cb) >> 12) == pg ? 0x3cc : 0x3c8;
    const unsigned char *pe = view(E + eo, eend - eo);
    if (!pe) goto range;
    pe -= eo;   /* pe + k: E + k, used only with k in [eo, eend) */
    if (kind && ld32(pe + 0x2c) != 4) goto path;

    const __m128 m3 = _mm_castsi128_ps(_mm_setr_epi32(-1, -1, -1, 0));
    __m128 Lo = _mm_and_ps(_mm_loadu_ps((const float *)(pe + 0x3b8)), m3), Hi;
    int empty, hiy = 0, hiz = 0;
    if (eend == 0x3d0) {
        Hi = _mm_castsi128_ps(_mm_srli_si128(_mm_castps_si128(_mm_loadu_ps((const float *)(pe + 0x3c0))), 4));
        __m128 a = Lo, b = Hi;
        if (fz) {   /* comparisons on flushed operands (NaN kept) */
            const __m128 am = _mm_castsi128_ps(_mm_set1_epi32(0x7fffffff)), n = _mm_castsi128_ps(_mm_set1_epi32(NB));
            a = _mm_and_ps(a, _mm_cmpnlt_ps(_mm_and_ps(a, am), n));
            b = _mm_and_ps(b, _mm_cmpnlt_ps(_mm_and_ps(b, am), n));
        }
        int gt = _mm_movemask_ps(_mm_cmpgt_ps(a, b));
        empty = gt != 0;
        hiy = !(gt & 1);
        hiz = !(gt & 3);
    } else {
        float lo[3], hi[3] = {0.0f, 0.0f, 0.0f};
        memcpy(lo, pe + 0x3b8, 12);
        hi[0] = ldf(pe + 0x3c4);
        empty = fl(lo[0], fz) > fl(hi[0], fz);
        if (!empty) {
            hiy = 1;
            if (eend >= 0x3cc) hi[1] = ldf(pe + 0x3c8);
            else {
                uint64_t n = ((E + 0x3cf) >> 12) == ((E + 0x3c8) >> 12) ? 8 : 4;   /* hi.z too when on hi.y's page */
                const unsigned char *p = view(E + 0x3c8, n);
                if (!p) goto range;
                hi[1] = ldf(p);
                if (n == 8) { hi[2] = ldf(p + 4); eend = 0x3d0; }
            }
            empty = fl(lo[1], fz) > fl(hi[1], fz);
        }
        if (!empty) {
            hiz = 1;
            if (eend < 0x3d0) {
                const unsigned char *p = view(E + 0x3cc, 4);
                if (!p) goto range;
                hi[2] = ldf(p);
            }
            empty = fl(lo[2], fz) > fl(hi[2], fz);
        }
        Hi = _mm_setr_ps(hi[0], hi[1], hi[2], 0.0f);
    }

    if ((!empty) & leave_full) goto path;

    /* A full box: the part of the sphere that does not need f, started before the owner's views so that it runs
       beside them. With fz, every nonzero input at or above 2^-15 (f too, tested later) keeps every value of the
       pass out of (0, N]: flushing changes nothing and no product meets the class, so the IEEE evaluation is
       exact; otherwise sphere_exact() evaluates it operation by operation. */
    const __m128 h = _mm_set1_ps(0.5f), M = _mm_set1_ps(u2f(MB));
    __m128 q = h;
    int tiny = 0, bad = 0;
    if (!empty) {
        const __m128 P = _mm_and_ps(_mm_loadu_ps((const float *)(pe + 0x31c)), m3);
        const __m128 Sc = _mm_and_ps(_mm_loadu_ps((const float *)(pe + 0x34c)), m3);
        if (fz) {
#if defined(__SSE4_1__)
            /* 2|x| - 2 as unsigned is below 0x6ffffffe exactly when 0 < |x| < 2^-15 */
            const __m128i two = _mm_set1_epi32(2);
            __m128i u0 = _mm_sub_epi32(_mm_slli_epi32(_mm_castps_si128(P), 1), two);
            __m128i u1 = _mm_sub_epi32(_mm_slli_epi32(_mm_castps_si128(Sc), 1), two);
            __m128i u2 = _mm_sub_epi32(_mm_slli_epi32(_mm_castps_si128(Lo), 1), two);
            __m128i u3 = _mm_sub_epi32(_mm_slli_epi32(_mm_castps_si128(Hi), 1), two);
            __m128i mn = _mm_min_epu32(_mm_min_epu32(u0, u1), _mm_min_epu32(u2, u3));
            tiny = _mm_movemask_epi8(_mm_cmpeq_epi32(_mm_min_epu32(mn, _mm_set1_epi32(0x6ffffffd)), mn));
#else
            const __m128 am = _mm_castsi128_ps(_mm_set1_epi32(0x7fffffff)), th = _mm_set1_ps(0x1p-15f);
            const __m128 z = _mm_setzero_ps();
            __m128 t0 = _mm_andnot_ps(_mm_cmpeq_ps(P, z), _mm_cmplt_ps(_mm_and_ps(P, am), th));
            __m128 t1 = _mm_andnot_ps(_mm_cmpeq_ps(Sc, z), _mm_cmplt_ps(_mm_and_ps(Sc, am), th));
            __m128 t2 = _mm_andnot_ps(_mm_cmpeq_ps(Lo, z), _mm_cmplt_ps(_mm_and_ps(Lo, am), th));
            __m128 t3 = _mm_andnot_ps(_mm_cmpeq_ps(Hi, z), _mm_cmplt_ps(_mm_and_ps(Hi, am), th));
            tiny = _mm_movemask_ps(_mm_or_ps(_mm_or_ps(t0, t1), _mm_or_ps(t2, t3)));
#endif
        }
        __m128 hs = _mm_mul_ps(Sc, h);
        __m128 s2 = _mm_mul_ps(Sc, _mm_setr_ps(0.5f, 1.0f, 0.5f, 0.0f));
        __m128 C = _mm_add_ps(_mm_mul_ps(hs, _mm_add_ps(Lo, Hi)), P);
        __m128 m = _mm_mul_ps(_mm_sub_ps(Hi, Lo), s2);                  /* hx, height, hz */
        __m128 height = _mm_shuffle_ps(m, m, _MM_SHUFFLE(3, 3, 3, 1));
        __m128 hz = _mm_shuffle_ps(m, m, _MM_SHUFFLE(3, 3, 3, 2));
        __m128 hy = _mm_mul_ss(height, h);
        __m128 hx2 = _mm_mul_ss(m, m);
#if defined(__FMA__)
        __m128 ground = _mm_fmadd_ss(hz, hz, hx2);
        __m128 full = _mm_fmadd_ss(hy, hy, ground);
#else
        double ds, de;
        float g = fma_soft(_mm_cvtss_f32(hz), _mm_cvtss_f32(hz), _mm_cvtss_f32(hx2), &ds, &de);
        float fu = fma_soft(_mm_cvtss_f32(hy), _mm_cvtss_f32(hy), g, &ds, &de);
        __m128 ground = _mm_set_ss(g), full = _mm_set_ss(fu);
#endif
        q = _mm_sqrt_ps(_mm_unpacklo_ps(full, ground));                  /* sqrt(full), sqrt(ground) */
        __m128 hr = _mm_add_ss(height, M);
        const __m128i am = _mm_set1_epi32(0x7fffffff), big = _mm_set1_epi32(0x7f7fffff);
        bad = _mm_movemask_epi8(_mm_cmpgt_epi32(_mm_and_si128(_mm_castps_si128(C), am), big));
        _mm_storeu_ps((float *)(void *)out->center, C);   /* the radius slot is written again below */
        /* height + M and its half are finite when height is (then the radius check covers height) */
        _mm_store_ss((float *)(void *)&out->height_reach, hr);
        _mm_store_ss((float *)(void *)&out->half_height, _mm_mul_ss(hr, h));
    }

    uint64_t S = 0;
    uint32_t margin = 0;
    float f = 1.0f;
    if (W) {
        CHECK(W, 0x150, 8);
        const unsigned char *pw = view(W + 0x150, 8);
        if (!pw) goto range;
        S = ld64(pw);
    }
    if (S) {
        CHECK(S, 0x38, 0x80);
        /* S + 0x38 .. S + 0xb8 on one page: that page is read either way (margin), so the span need not wait for
           the box; else the box decides it */
        const unsigned char *ps;
        if (__builtin_expect(((S + 0x38) >> 12) == ((S + 0xb7) >> 12), 1)) {
            ps = view(S + 0x38, 0x80);
            if (!ps) goto range;
            ps -= 0x38;
        } else {
            const uint64_t so = empty ? 0x78 : 0x38, sn = empty ? 0x38 : 0x80;
            ps = view(S + so, sn);
            if (!ps) goto range;
            ps -= so;
        }
        if (!(ps[0xaf] & 1)) goto path;
        margin = ld32(ps + 0x78);
        if (!empty) {
            if (!(ps[0xb7] & 1) || !(ps[0xb6] & 1) || (ps[0xa5] & 1)) goto path;
            f = ldf(ps + 0x38);
        }
    }
    if (L) {
        const unsigned char *pl = view(L, 8);
        if (!pl) goto range;
        const uint64_t T = ld64(pl);
        CHECK(L, 0, 8);
        const unsigned char *pt = view(T + 0x30, 8);
        if (!pt) goto range;
        CHECK(T, 0x30, 8);
        if (ld64(pt) != call->listener_method) goto path;
        if (checked) { rd.L = L; rd.T = T; }
    }
    out->margin = margin;
    if (checked) {
        rd.O = O; rd.Y = Y; rd.E = E; rd.W = W; rd.S = S;
        rd.wrote = wrote; rd.kind = kind; rd.hiy = hiy; rd.hiz = hiz; rd.empty = empty;
        if (stored_read(&rd)) goto range;
    }

    if (empty) {
        uint32_t p[3];
        memcpy(p, pe + 0x31c, 12);
        if ((p[0] & 0x7fffffffu) > 0x7f800000u || (p[1] & 0x7fffffffu) > 0x7f800000u ||
            (p[2] & 0x7fffffffu) > 0x7f800000u) goto path;
        memcpy(out->center, p, 12);
        out->radius = 0; out->height_reach = 0; out->ground_reach = 0;
        out->far_reach_sq = 0x42c80000u; out->half_height = 0;
    } else if (fz && (tiny | ((f2u(f) << 1) - 2u < 0x6ffffffeu))) {
        float pv[3], sv[3], lv[3], hv[4];
        Sphere sp;
        memcpy(pv, pe + 0x31c, 12); memcpy(sv, pe + 0x34c, 12); memcpy(lv, pe + 0x3b8, 12);
        _mm_storeu_ps(hv, Hi);
        if (sphere_exact(pv, sv, lv, hv, f, fz, &sp)) goto boundary;
        uint32_t v[8];
        memcpy(v, &sp, 32);
        for (int i = 0; i < 8; i++)
            if ((v[i] & 0x7fffffffu) >= 0x7f800000u) goto value;
        memcpy(out->center, v, 32);
    } else {
        __m128 r = _mm_mul_ps(q, _mm_set1_ps(f));                         /* radius, f*sqrt(ground) */
        __m128 a = _mm_add_ps(r, _mm_setr_ps(10.0f, u2f(MB), 0.0f, 0.0f)); /* t, ground_reach */
        __m128 far = _mm_mul_ss(a, a);
        /* radius, far_reach_sq, f*sqrt(ground) (finite exactly when ground_reach is) */
        const __m128i am = _mm_set1_epi32(0x7fffffff), big = _mm_set1_epi32(0x7f7fffff);
        __m128 v = _mm_unpacklo_ps(r, far);
        bad |= _mm_movemask_epi8(_mm_cmpgt_epi32(_mm_and_si128(_mm_castps_si128(v), am), big)) & 0xfff;
        if (bad) goto value;
        _mm_store_ss((float *)(void *)&out->radius, r);
        out->ground_reach = (uint32_t)_mm_cvtsi128_si32(_mm_shuffle_epi32(_mm_castps_si128(a), 1));
        _mm_store_ss((float *)(void *)&out->far_reach_sq, far);
    }
    *reason = BOUNDS_ROTLOOPS_DONE;
    return 1;

range:
    *reason = BOUNDS_ROTLOOPS_RANGE; return 0;
path:
    *reason = BOUNDS_ROTLOOPS_PATH; return 0;
boundary:
    *reason = BOUNDS_ROTLOOPS_BOUNDARY; return 0;
value:
    *reason = BOUNDS_ROTLOOPS_VALUE; return 0;
}

static COLD int pass_checked(const BoundsRotloopsCall *call, BoundsRotloopsResult *out, int *reason)
{
    return pass(call, out, reason, 1);
}

int bounds_rotloops(const BoundsRotloopsCall *call, BoundsRotloopsResult *out, int *reason)
{
    return pass(call, out, reason, 0);
}
