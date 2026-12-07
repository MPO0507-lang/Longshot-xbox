/* vis_occloops.c: the occlusion test's two hot stretches (SPEC.md), answered on the host.
   Box loop: guest reads go through a small per-call page cache (one range call per 4 KiB page touched, falling back to
   the exact bytes when a whole page is not mapped). Under flush to zero the work runs with MXCSR FTZ|DAZ and every
   product / fused step that could underflow is checked against its exact value (SPEC.md 1.8). */
#include <stdint.h>
#include <string.h>
#include <math.h>
#include <immintrin.h>
#include "vis_occloops.h"
#include "vis_occ_arm.h"

#define LIKELY(x) __builtin_expect(!!(x), 1)
#define UNLIKELY(x) __builtin_expect(!!(x), 0)
#define AINL static inline __attribute__((always_inline))
#define NOINL static __attribute__((noinline))

/* ---------------------------------------------------------------- page cache */
#define NSLOT 16u
#define PGMASK (~(uint64_t)0xfff)

typedef struct {
    uint64_t tag[NSLOT];
    const uint8_t *host[NSLOT];
    VisOccRange range;
} Pc;

NOINL const uint8_t *pc_miss(Pc *c, uint64_t a, uint64_t n) {
    const uint64_t e = a + n - 1;
    if (((a ^ e) >> 12) == 0 && (a & PGMASK) != PGMASK) {
        const uint64_t pg = a & PGMASK;
        const uint8_t *p = (const uint8_t *)c->range(pg, 4096);
        if (p) {
            const unsigned s = (unsigned)(pg >> 12) & (NSLOT - 1);
            c->tag[s] = pg;
            c->host[s] = p;
            return p + (a - pg);
        }
    }
    return (const uint8_t *)c->range(a, n);
}

AINL const uint8_t *pc_get(Pc *c, uint64_t a, uint64_t n) {
    if (LIKELY(((a ^ (a + n - 1)) >> 12) == 0)) {
        const unsigned s = (unsigned)(a >> 12) & (NSLOT - 1);
        if (LIKELY(c->tag[s] == (a & PGMASK)))
            return c->host[s] + (a & 0xfff);
    }
    return pc_miss(c, a, n);
}

AINL float ld_f(const uint8_t *p) { float f; memcpy(&f, p, 4); return f; }
AINL uint32_t ld_u32(const uint8_t *p) { uint32_t v; memcpy(&v, p, 4); return v; }
AINL uint16_t ld_u16(const uint8_t *p) { uint16_t v; memcpy(&v, p, 2); return v; }
AINL uint64_t ld_u64(const uint8_t *p) { uint64_t v; memcpy(&v, p, 8); return v; }

/* ---------------------------------------------------------------- flush-to-zero boundary (SPEC.md 1.8) */
#define TINY 0x1p-126f

static inline double ftz_d(float x) {
    uint32_t u = vis_bits(x);
    if ((u & 0x7f800000u) == 0)
        u &= 0x80000000u;
    return (double)vis_float(u);
}

/* exact a*b nonzero and below 2^-126 */
NOINL int mul_uf(float a, float b) {
    const double p = ftz_d(a) * ftz_d(b);
    return p != 0.0 && fabs(p) < 0x1p-126;
}

/* exact c + a*b nonzero and below 2^-126 */
NOINL int fma_uf(float a, float b, float c) {
    const double p = ftz_d(a) * ftz_d(b), cc = ftz_d(c);
    const double s = p + cc;
    if (!(s != 0.0))
        return 0;
    const double as = fabs(s);
    if (as < 0x1p-126)
        return 1;
    if (!(as == 0x1p-126))
        return 0;
    const double bv = s - p;
    const double err = (p - (s - bv)) + (cc - bv);
    return err != 0.0 && ((err < 0.0) == (s > 0.0));
}

AINL int ck_mul(float a, float b, float r) {
    if (UNLIKELY(fabsf(r) <= TINY) && a != 0.0f && b != 0.0f)
        return mul_uf(a, b);
    return 0;
}
AINL int ck_fma(float a, float b, float c, float f) {
    if (UNLIKELY(fabsf(f) <= TINY) && !(c == 0.0f && (a == 0.0f || b == 0.0f)))
        return fma_uf(a, b, c);
    return 0;
}

NOINL int vmul_uf(__m128 a, __m128 b, int m) {
    float fa[4], fb[4];
    _mm_storeu_ps(fa, a);
    _mm_storeu_ps(fb, b);
    for (int l = 0; l < 4; l++)
        if (((m >> l) & 1) && mul_uf(fa[l], fb[l]))
            return 1;
    return 0;
}
/* lanes `lanes` of r = a * b */
AINL int vck_mul(__m128 a, __m128 b, __m128 r, int lanes) {
    const __m128 z = _mm_setzero_ps();
    const __m128 ar = _mm_and_ps(r, _mm_castsi128_ps(_mm_set1_epi32(0x7fffffff)));
    const __m128 m = _mm_and_ps(_mm_cmple_ps(ar, _mm_set1_ps(TINY)), _mm_and_ps(_mm_cmpneq_ps(a, z), _mm_cmpneq_ps(b, z)));
    const int mm = _mm_movemask_ps(m) & lanes;
    if (UNLIKELY(mm))
        return vmul_uf(a, b, mm);
    return 0;
}

AINL float fmaf_(float a, float b, float c) { return vis_fmaf(a, b, c); }
AINL float A(float p) { return (p < 0.0f) ? -p : p; }
AINL float est(float x, int fz) { return vis_float(vis_arm_recip_estimate(vis_bits(x), fz)); }

/* ---------------------------------------------------------------- the box loop */
enum { V_NO = 0, V_YES = 1 };

typedef struct {
    Pc pc;
    uint64_t view, volume, boxes, flags_cell;
    float h;
    int have_ub, have_planes, have_vmn, have_vmx, have_T;
    uint32_t use_box;
    int32_t planes;
    uint32_t kmax;
    int any_plane;
    __m128 vmn, vmx;
    uint64_t T;
    int g1, g2, g3, g4, g5;
    float D[4], thr;
    float B[4], G[4];
    uint8_t cm;
    float nearv, SX, SY, OX, OY;
    int32_t width, height, top;
    uint32_t options;
    uint32_t tile_count, level_count;
    uint64_t tiles, levels;
    uint64_t stride8, cells;
    uint64_t lv_lo, lv_hi, tl_lo, tl_hi, cl_lo, cl_hi;
    uint32_t bx_lo, bx_hi, fw_lo, fw_hi; /* boxes read, flag words read (indices) */
} St;

#define DECL(r) (-(r))

/* the occlusion test (SPEC.md 1.5): V_YES visible, V_NO occluded, < 0 declined */
AINL int occ_test(St *s, float cx, float cy, float cz, __m128 ev, float r, float dc, float depth, const int fz) {
    Pc *pc = &s->pc;
    const uint64_t vw = s->view;
    if (UNLIKELY(!s->g2)) {
        const uint8_t *p = pc_get(pc, vw + 0x328, 32);
        if (!p) return DECL(VIS_OCC_RANGE);
        memcpy(s->B, p, 16);
        memcpy(s->G, p + 16, 16);
        p = pc_get(pc, vw + 0x6df, 1);
        if (!p) return DECL(VIS_OCC_RANGE);
        s->cm = *p;
        s->g2 = 1;
    }
    if (s->cm == 1)
        return DECL(VIS_OCC_MODE);
    const float *B = s->B, *G = s->G;
    const float bp = B[1] * cy, gp = G[1] * cy;
    const float bf1 = fmaf_(B[0], cx, bp), gf1 = fmaf_(G[0], cx, gp);
    const float bf2 = fmaf_(B[2], cz, bf1), gf2 = fmaf_(G[2], cz, gf1);
    const float X = B[3] + bf2, Y = G[3] + gf2;
    const __m128 bq = _mm_mul_ps(_mm_loadu_ps(B), ev), gq = _mm_mul_ps(_mm_loadu_ps(G), ev);
    float bqa[4], gqa[4];
    _mm_storeu_ps(bqa, bq);
    _mm_storeu_ps(gqa, gq);
    const float RX = (A(bqa[0]) + A(bqa[1])) + A(bqa[2]);
    const float RY = (A(gqa[0]) + A(gqa[1])) + A(gqa[2]);
    if (fz) {
        if (ck_mul(B[1], cy, bp) || ck_mul(G[1], cy, gp) || ck_fma(B[0], cx, bp, bf1) || ck_fma(G[0], cx, gp, gf1) ||
            ck_fma(B[2], cz, bf1, bf2) || ck_fma(G[2], cz, gf1, gf2) || vck_mul(_mm_loadu_ps(B), ev, bq, 7) ||
            vck_mul(_mm_loadu_ps(G), ev, gq, 7))
            return DECL(VIS_OCC_VALUE);
    }
    const float far = r - dc;
    if (UNLIKELY(!s->g3)) {
        const uint8_t *p = pc_get(pc, vw + 0x5c8, 0x1c);
        if (!p) return DECL(VIS_OCC_RANGE);
        s->nearv = ld_f(p);
        s->width = ld_u16(p + 8);
        s->height = ld_u16(p + 10);
        s->SX = ld_f(p + 12);
        s->SY = ld_f(p + 16);
        s->OX = ld_f(p + 20);
        s->OY = ld_f(p + 24);
        p = pc_get(pc, vw, 4);
        if (!p) return DECL(VIS_OCC_RANGE);
        s->options = ld_u32(p);
        p = pc_get(pc, vw + 0x6da, 1);
        if (!p) return DECL(VIS_OCC_RANGE);
        s->top = (int8_t)*p;
        s->g3 = 1;
    }
    const float nr = (s->nearv > depth) ? s->nearv : depth;
    const float EF = est(far, fz), EN = est(nr, fz);
    const __m128 lh = _mm_setr_ps(X - RX, Y - RY, X + RX, Y + RY);
    const __m128 vf = _mm_set1_ps(EF), vn = _mm_set1_ps(EN);
    const __m128 pf = _mm_mul_ps(vf, lh), pn = _mm_mul_ps(vn, lh);
    if (fz && (vck_mul(vf, lh, pf, 15) || vck_mul(vn, lh, pn, 15)))
        return DECL(VIS_OCC_VALUE);
    float af[4], an[4];
    _mm_storeu_ps(af, pf);
    _mm_storeu_ps(an, pn);
    const float xlo = vis_arm_min(af[0], an[0]), ylo = vis_arm_min(af[1], an[1]);
    const float xhi = vis_arm_max(af[2], an[2]), yhi = vis_arm_max(af[3], an[3]);
    const float fx0 = fmaf_(xlo, s->SX, s->OX), fy0 = fmaf_(ylo, s->SY, s->OY);
    const float fx1 = fmaf_(xhi, s->SX, s->OX), fy1 = fmaf_(yhi, s->SY, s->OY);
    if (fz && (ck_fma(xlo, s->SX, s->OX, fx0) || ck_fma(ylo, s->SY, s->OY, fy0) || ck_fma(xhi, s->SX, s->OX, fx1) ||
               ck_fma(yhi, s->SY, s->OY, fy1)))
        return DECL(VIS_OCC_VALUE);
    const int32_t ix0 = vis_arm_to_int32(fx0), iy0 = vis_arm_to_int32(fy0);
    const int32_t ix1 = vis_arm_to_int32(fx1), iy1 = vis_arm_to_int32(fy1);
    const int32_t W = s->width, H = s->height;
    const int32_t xmin = ix0 > 0 ? ix0 : 0;
    const int32_t xmax = ix1 < W ? ix1 : W;
    const int32_t hy1 = (int32_t)((uint32_t)H - (uint32_t)iy1), hy0 = (int32_t)((uint32_t)H - (uint32_t)iy0);
    const int32_t ymin = hy1 > 0 ? hy1 : 0;
    const int32_t ymax = hy0 < H ? hy0 : H;
    const int occl = !(s->options & 2u);

    if (s->top >= 0) {
        if (UNLIKELY(!s->g4)) {
            const uint8_t *p = pc_get(pc, vw + 0x6b0, 0x20);
            if (!p) return DECL(VIS_OCC_RANGE);
            s->tile_count = ld_u32(p);
            s->tiles = ld_u64(p + 8);
            s->level_count = ld_u32(p + 16);
            s->levels = ld_u64(p + 24);
            s->g4 = 1;
        }
        for (int32_t L = s->top; L >= 0; L--) {
            const unsigned sh = (unsigned)(L + 1) & 31u;
            const int32_t ya = ymin >> sh, yb = ymax >> sh;
            if (ya > yb) return occl ? V_NO : V_YES;
            const int32_t xa = xmin >> sh, xb = xmax >> sh;
            if (xa > xb) return occl ? V_NO : V_YES;
            const uint32_t l = ((uint32_t)L < s->level_count) ? (uint32_t)L : 0u;
            const uint64_t la = s->levels + 6u * (uint64_t)l;
            const uint8_t *p = pc_get(pc, la, 6);
            if (!p) return DECL(VIS_OCC_RANGE);
            if (la < s->lv_lo) s->lv_lo = la;
            if (la > s->lv_hi) s->lv_hi = la;
            const uint32_t lw = ld_u16(p), lbase = ld_u16(p + 4);
            const uint32_t tc = s->tile_count;
            const uint64_t tiles = s->tiles;
            for (int32_t y = ya; y <= yb; y++) {
                const uint32_t rowt = lbase + (uint32_t)y * lw;
                for (int32_t x = xa; x <= xb; x++) {
                    uint32_t t = rowt + (uint32_t)x;
                    if (!(t < tc)) t = 0;
                    const uint64_t ta = tiles + (uint64_t)((int64_t)(int32_t)t * 12);
                    if (ta < s->tl_lo) s->tl_lo = ta;
                    if (ta > s->tl_hi) s->tl_hi = ta;
                    const uint8_t *q = pc_get(pc, ta, 4);
                    if (!q) return DECL(VIS_OCC_RANGE);
                    if (depth < ld_f(q)) return V_YES;
                    q = pc_get(pc, ta + 8, 1);
                    if (!q) return DECL(VIS_OCC_RANGE);
                    if (*q & 3u) goto undecided;
                    q = pc_get(pc, ta + 4, 4);
                    if (!q) return DECL(VIS_OCC_RANGE);
                    if (!(ld_f(q) < depth)) goto undecided;
                }
            }
            return occl ? V_NO : V_YES;
        undecided:;
        }
    }
    /* the cells */
    if (ymin > ymax || xmin > xmax)
        return occl ? V_NO : V_YES;
    if (UNLIKELY(!s->g5)) {
        const uint8_t *p = pc_get(pc, vw + 0x5c0, 4);
        if (!p) return DECL(VIS_OCC_RANGE);
        s->stride8 = (uint64_t)(int64_t)(int32_t)ld_u32(p) * 8u;
        p = pc_get(pc, vw + 0x668, 8);
        if (!p) return DECL(VIS_OCC_RANGE);
        s->cells = ld_u64(p);
        s->g5 = 1;
    }
    unsigned cf = 0;
    for (int32_t y = ymin; y <= ymax; y++) {
        const uint64_t row = s->cells + s->stride8 * (uint64_t)(uint32_t)y;
        for (int32_t x = xmin; x <= xmax; x++) {
            const uint64_t ca = row + 8u * (uint64_t)(uint32_t)x;
            if (ca < s->cl_lo) s->cl_lo = ca;
            if (ca > s->cl_hi) s->cl_hi = ca;
            const uint8_t *q = pc_get(pc, ca, 4);
            if (!q) return DECL(VIS_OCC_RANGE);
            if (depth < ld_f(q)) return V_YES;
            q = pc_get(pc, ca + 7, 1);
            if (!q) return DECL(VIS_OCC_RANGE);
            cf |= *q;
        }
    }
    return (occl && !(cf & 3u)) ? V_NO : V_YES;
}

AINL int load_box(St *s, uint64_t ba, __m128 *mn, __m128 *mx) {
    const uint8_t *p = pc_get(&s->pc, ba + 16, 16);
    if (!p) return 0;
    *mx = _mm_loadu_ps((const float *)p);
    p = pc_get(&s->pc, ba, 16);
    if (!p) return 0;
    *mn = _mm_loadu_ps((const float *)p);
    return 1;
}

/* whether box i is visible (SPEC.md 1.4): V_YES, V_NO, or < 0 declined */
AINL int box_vis(St *s, uint32_t i, const int fz) {
    Pc *pc = &s->pc;
    const uint64_t ba = s->boxes + 32u * (uint64_t)i;
    __m128 mn = _mm_setzero_ps(), mx = _mm_setzero_ps();
    int have_box = 0;
    const uint8_t *p;
    /* 1.2 the box test */
    if (UNLIKELY(!s->have_ub)) {
        p = pc_get(pc, s->volume + 0xe4, 4);
        if (!p) return DECL(VIS_OCC_RANGE);
        s->use_box = ld_u32(p);
        s->have_ub = 1;
    }
    if (s->use_box) {
        p = pc_get(pc, ba + 16, 16);
        if (!p) return DECL(VIS_OCC_RANGE);
        mx = _mm_loadu_ps((const float *)p);
        if (UNLIKELY(s->bx_lo == UINT32_MAX)) s->bx_lo = i;
        s->bx_hi = i;
        if (UNLIKELY(!s->have_vmn)) {
            p = pc_get(pc, s->volume, 16);
            if (!p) return DECL(VIS_OCC_RANGE);
            s->vmn = _mm_loadu_ps((const float *)p);
            s->have_vmn = 1;
        }
        if (_mm_movemask_ps(_mm_cmpgt_ps(s->vmn, mx)))
            return V_NO;
        p = pc_get(pc, ba, 16);
        if (!p) return DECL(VIS_OCC_RANGE);
        mn = _mm_loadu_ps((const float *)p);
        if (UNLIKELY(!s->have_vmx)) {
            p = pc_get(pc, s->volume + 0x10, 16);
            if (!p) return DECL(VIS_OCC_RANGE);
            s->vmx = _mm_loadu_ps((const float *)p);
            s->have_vmx = 1;
        }
        if (_mm_movemask_ps(_mm_cmpgt_ps(mn, s->vmx)))
            return V_NO;
        have_box = 1;
    }
    if (UNLIKELY(!s->have_planes)) {
        p = pc_get(pc, s->volume + 0xe0, 4);
        if (!p) return DECL(VIS_OCC_RANGE);
        s->planes = (int32_t)ld_u32(p);
        s->have_planes = 1;
    }
    if (s->planes >= 1) {
        if (!have_box) {
            if (!load_box(s, ba, &mn, &mx)) return DECL(VIS_OCC_RANGE);
            if (UNLIKELY(s->bx_lo == UINT32_MAX)) s->bx_lo = i;
            s->bx_hi = i;
            have_box = 1;
        }
        const __m128 z = _mm_setzero_ps();
        const uint32_t np = (uint32_t)s->planes;
        for (uint32_t k = 0; k < np; k++) {
            p = pc_get(pc, s->volume + 0x20 + 32u * (uint64_t)k, 20);
            if (!p) return DECL(VIS_OCC_RANGE);
            if (k > s->kmax) s->kmax = k;
            s->any_plane = 1;
            const __m128 P = _mm_loadu_ps((const float *)p);
            const float d = ld_f(p + 16);
            const __m128 ge = _mm_cmpge_ps(P, z);
            const __m128 C = _mm_or_ps(_mm_and_ps(ge, mn), _mm_andnot_ps(ge, mx));
            const __m128 Q = _mm_mul_ps(P, C);
            if (fz && vck_mul(P, C, Q, 15))
                return DECL(VIS_OCC_VALUE);
            const __m128 t = _mm_add_ps(Q, _mm_movehl_ps(Q, Q)); /* Q0+Q2, Q1+Q3 */
            const float sum = (_mm_cvtss_f32(t) + _mm_cvtss_f32(_mm_shuffle_ps(t, t, 1))) + d;
            if (sum > 0.0f)
                return V_NO;
        }
    }
    /* 1.4 step 2: the flag word */
    if (UNLIKELY(!s->have_T)) {
        p = pc_get(pc, s->flags_cell, 8);
        if (!p) return DECL(VIS_OCC_RANGE);
        s->T = ld_u64(p);
        s->have_T = 1;
    }
    p = pc_get(pc, s->T + 8u * (uint64_t)i + 4u, 4);
    if (!p) return DECL(VIS_OCC_RANGE);
    if (UNLIKELY(s->fw_lo == UINT32_MAX)) s->fw_lo = i;
    s->fw_hi = i;
    if (ld_u32(p) & 0x80000000u)
        return V_YES;
    /* steps 3 and 4 */
    if (!have_box) {
        if (!load_box(s, ba, &mn, &mx)) return DECL(VIS_OCC_RANGE);
        if (UNLIKELY(s->bx_lo == UINT32_MAX)) s->bx_lo = i;
        s->bx_hi = i;
    }
    if (UNLIKELY(!s->g1)) {
        p = pc_get(pc, s->view + 0x348, 16);
        if (!p) return DECL(VIS_OCC_RANGE);
        memcpy(s->D, p, 16);
        p = pc_get(pc, s->view + 0x6a0, 4);
        if (!p) return DECL(VIS_OCC_RANGE);
        s->thr = ld_f(p);
        s->g1 = 1;
    }
    const __m128 hv = _mm_set1_ps(s->h);
    const __m128 sm = _mm_add_ps(mn, mx), df = _mm_sub_ps(mx, mn);
    const __m128 cv = _mm_mul_ps(hv, sm), ev = _mm_mul_ps(hv, df);
    float c4[4];
    _mm_storeu_ps(c4, cv);
    const float cx = c4[0], cy = c4[1], cz = c4[2];
    const float *D = s->D;
    const float dp = D[1] * cy;
    const float df1 = fmaf_(D[0], cx, dp);
    const float df2 = fmaf_(D[2], cz, df1);
    const float dc = D[3] + df2;
    const __m128 dq = _mm_mul_ps(_mm_loadu_ps(D), ev);
    float q4[4];
    _mm_storeu_ps(q4, dq);
    const float r = A(q4[2]) + (A(q4[0]) + A(q4[1]));
    const float depth = (-dc) - r;
    if (fz) {
        if (vck_mul(hv, sm, cv, 7) || vck_mul(hv, df, ev, 7) || ck_mul(D[1], cy, dp) || ck_fma(D[0], cx, dp, df1) ||
            ck_fma(D[2], cz, df1, df2) || vck_mul(_mm_loadu_ps(D), ev, dq, 7))
            return DECL(VIS_OCC_VALUE);
    }
    if (depth < s->thr)
        return V_YES;
    return occ_test(s, cx, cy, cz, ev, r, dc, depth, fz);
}

AINL int overlap(uint64_t a, uint64_t n, uint64_t b, uint64_t m) {
    return (b - a) < n || (a - b) < m;
}

AINL int boxes_body(const VisOccBoxesCall *call, VisOccBoxesOut *out, int *why, const int fz) {
    St s;
    for (unsigned k = 0; k < NSLOT; k++) {
        s.pc.tag[k] = 1;
        s.pc.host[k] = 0;
    }
    s.pc.range = call->range;
    s.view = call->view;
    s.volume = call->volume;
    s.boxes = call->boxes;
    s.flags_cell = call->flags_cell;
    s.h = vis_float(call->half);
    s.have_ub = s.have_planes = s.have_vmn = s.have_vmx = s.have_T = 0;
    s.g1 = s.g2 = s.g3 = s.g4 = s.g5 = 0;
    s.kmax = 0;
    s.any_plane = 0;
    s.lv_lo = s.tl_lo = s.cl_lo = UINT64_MAX;
    s.lv_hi = s.tl_hi = s.cl_hi = 0;
    s.bx_lo = s.fw_lo = UINT32_MAX;
    s.bx_hi = s.fw_hi = 0;

    const uint32_t count = call->count;
    const uint64_t cursor = call->cursor;
    uint8_t *rec = out->records;
    uint32_t runs = 0;
    uint32_t i = 0;
    int v;
    while (i < count) {
        v = box_vis(&s, i, fz);
        if (UNLIKELY(v < 0)) goto decline;
        if (!v) {
            i++;
            continue;
        }
        uint32_t j = i + 1;
        while (j < count) {
            v = box_vis(&s, j, fz);
            if (UNLIKELY(v < 0)) goto decline;
            if (!v) break;
            j++;
        }
        if (UNLIKELY(cursor + 6u * (uint64_t)runs == 0)) {
            v = DECL(VIS_OCC_CURSOR);
            goto decline;
        }
        const uint16_t r3[3] = {(uint16_t)i, (uint16_t)(j - i), call->tag};
        memcpy(rec + 6u * runs, r3, 6);
        runs++;
        i = j + 1;
    }
    if (runs) {
        const uint64_t n = 6u * (uint64_t)runs;
        /* aliasing: the records against what the loop read */
        const uint64_t vw = s.view, vo = s.volume;
#define OV(a, len) overlap(cursor, n, (a), (len))
        int al = OV(call->frame + 0x78, 0x108);
        if (s.bx_lo != UINT32_MAX)
            al |= OV(s.boxes + 32u * (uint64_t)s.bx_lo, 32u * (uint64_t)(s.bx_hi - s.bx_lo + 1));
        if (s.have_ub) al |= OV(vo + 0xe4, 4);
        if (s.have_planes) al |= OV(vo + 0xe0, 4);
        if (s.have_vmn) al |= OV(vo, 16);
        if (s.have_vmx) al |= OV(vo + 0x10, 16);
        if (s.any_plane) al |= OV(vo + 0x20, 0x14 + 32u * (uint64_t)s.kmax);
        if (s.have_T) al |= OV(s.flags_cell, 8);
        if (s.fw_lo != UINT32_MAX)
            al |= OV(s.T + 8u * (uint64_t)s.fw_lo + 4u, 8u * (uint64_t)(s.fw_hi - s.fw_lo) + 4u);
        if (s.g1) al |= OV(vw + 0x348, 16) | OV(vw + 0x6a0, 4);
        if (s.g2) al |= OV(vw + 0x328, 32) | OV(vw + 0x6df, 1);
        if (s.g3) al |= OV(vw + 0x5c8, 0x1c) | OV(vw, 4) | OV(vw + 0x6da, 1);
        if (s.g4) al |= OV(vw + 0x6b0, 0x20);
        if (s.g5) al |= OV(vw + 0x5c0, 4) | OV(vw + 0x668, 8);
        if (s.lv_hi >= s.lv_lo) al |= OV(s.lv_lo, s.lv_hi - s.lv_lo + 6);
        if (s.tl_hi >= s.tl_lo) al |= OV(s.tl_lo, s.tl_hi - s.tl_lo + 12);
        if (s.cl_hi >= s.cl_lo) al |= OV(s.cl_lo, s.cl_hi - s.cl_lo + 8);
#undef OV
        if (al) {
            v = DECL(VIS_OCC_ALIAS);
            goto decline;
        }
        if (cursor + n - 1 < cursor || !call->store(cursor, n) || !call->store(call->frame + 0xd0, 8)) {
            v = DECL(VIS_OCC_STORE);
            goto decline;
        }
    }
    out->runs = runs;
    out->cursor = cursor + 6u * (uint64_t)runs;
    *why = VIS_OCC_DONE;
    return 1;
decline:
    *why = -v;
    return 0;
}

NOINL int boxes_fz(const VisOccBoxesCall *call, VisOccBoxesOut *out, int *why) {
    return boxes_body(call, out, why, 1);
}
NOINL int boxes_nofz(const VisOccBoxesCall *call, VisOccBoxesOut *out, int *why) {
    return boxes_body(call, out, why, 0);
}

int vis_occ_boxes(const VisOccBoxesCall *call, VisOccBoxesOut *out, int *why) {
    if (call->fz) {
        const unsigned int old = _mm_getcsr();
        _mm_setcsr(old | 0x8040u); /* FTZ | DAZ */
        const int r = boxes_fz(call, out, why);
        _mm_setcsr(old);
        return r;
    }
    return boxes_nofz(call, out, why);
}

/* ---------------------------------------------------------------- the frame records */
/* Four records (224 bytes) repeat every 32-byte boundary: byte 27 = 4, bytes 40..43 = 1.0f, all else zero. */
#define REC_PAT(o) [(o) + 27] = 4, [(o) + 42] = 0x80, [(o) + 43] = 0x3f
static const uint8_t rec_pat[224] __attribute__((aligned(32))) = {REC_PAT(0), REC_PAT(56), REC_PAT(112), REC_PAT(168)};

int vis_occ_records(VisOccRecordsOut *out) {
    uint8_t *o = out->bytes;
#if defined(__AVX__)
    __m256i v[7];
    for (int k = 0; k < 7; k++)
        v[k] = _mm256_load_si256((const __m256i *)(rec_pat + 32 * k));
    for (int b = 0; b < 8; b++)
        for (int k = 0; k < 7; k++)
            _mm256_storeu_si256((__m256i *)(o + 224 * b + 32 * k), v[k]);
    _mm256_storeu_si256((__m256i *)(o + 1792), v[0]);
    _mm256_storeu_si256((__m256i *)(o + 1816), _mm256_loadu_si256((const __m256i *)(rec_pat + 24)));
#else
    __m128i v[14];
    for (int k = 0; k < 14; k++)
        v[k] = _mm_load_si128((const __m128i *)(rec_pat + 16 * k));
    for (int b = 0; b < 8; b++)
        for (int k = 0; k < 14; k++)
            _mm_storeu_si128((__m128i *)(o + 224 * b + 16 * k), v[k]);
    _mm_storeu_si128((__m128i *)(o + 1792), v[0]);
    _mm_storeu_si128((__m128i *)(o + 1808), v[1]);
    _mm_storeu_si128((__m128i *)(o + 1824), v[2]);
    _mm_storeu_si128((__m128i *)(o + 1832), _mm_loadu_si128((const __m128i *)(rec_pat + 40)));
#endif
    return 1;
}
