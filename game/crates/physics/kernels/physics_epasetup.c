/* physics_epasetup.c - host kernel for the EPA plane set-up (SPEC.md, INTERFACE.md).

   Structure:
   1. Integer part (fresh step, retire step, closing the ring, the fan's links), scalar,
      with every index range-checked before it is used to read.
   2. Planes, several faces at once (8 lanes with AVX2, 4 with SSE2), structure of arrays.
      Faces whose squared length is at most the threshold are then redone one at a time
      on the double-precision path.

   Float model: x86 IEEE arithmetic in the spec's order. Under flush to zero the planes are
   first computed with gradual underflow; if no denormal-operand or underflow flag was raised
   and no final output is subnormal, nothing the Arm would flush occurred and that answer
   stands. Otherwise they are recomputed with MXCSR.FTZ|DAZ (MXCSR restored after), which
   matches the Arm's flush except for results whose exact value is in [2^-126 - 2^-150, 2^-126):
   x86 rounds products and quotients to +-2^-126 and keeps them (narrowings are tested on the
   double). Any listed result (SPEC.md section 6) in that class declines the call.
   Any NaN declines the call (x86 and Arm NaN rules differ); every NaN the routine can make
   reaches a checked output, so only the outputs are tested for NaN. */
#include <immintrin.h>
#include <stddef.h>
#include <string.h>
#include "physics_epasetup.h"

enum {
    OFF_T = 0x68, OFF_P = 0x90, OFF_Q = 0xa0, OFF_EPS = 0xb0, OFF_VCOUNT = 0xc0,
    OFF_VERTEX = 0x8d0, OFF_FIRST = 0xcd0, OFF_EBV = 0xcd4, OFF_HORIZON = 0xd54,
    OFF_MARK = 0xd58, OFF_RECORD = 0xd60, OFF_HEAD = 0x4be0, OFF_NEXT = 0x4be4, OFF_SPARE = 0x4de4
};

#define SMALLEST_NORMAL_BITS 0x00800000u

_Static_assert(offsetof(EpaSetupFace, distance) == offsetof(EpaSetupFace, inverse_length) + 4, "layout");
_Static_assert(offsetof(EpaSetupFace, tolerance) == offsetof(EpaSetupFace, inverse_length) + 8, "layout");
_Static_assert(offsetof(EpaSetupFace, snapped) >= offsetof(EpaSetupFace, inverse_length) + 16, "layout");

static inline int32_t rd32(const uint8_t *p) { int32_t v; memcpy(&v, p, 4); return v; }
static inline uint64_t rd64(const uint8_t *p) { uint64_t v; memcpy(&v, p, 8); return v; }
static inline int16_t rd16(const uint8_t *p) { int16_t v; memcpy(&v, p, 2); return v; }
static inline uint32_t f2u(float f) { uint32_t u; memcpy(&u, &f, 4); return u; }
static inline float u2f(uint32_t u) { float f; memcpy(&f, &u, 4); return f; }
static inline uint64_t d2u(double d) { uint64_t u; memcpy(&u, &d, 8); return u; }
static inline float rdf(const uint8_t *p) { float f; memcpy(&f, p, 4); return f; }

static inline uint32_t is_n(float x) { return (f2u(x) & 0x7fffffffu) == SMALLEST_NORMAL_BITS; }
static inline uint32_t is_nan(float x) { return (f2u(x) & 0x7fffffffu) > 0x7f800000u; }
/* A double whose narrowing to single lies in the flush-to-zero round-up class (SPEC.md 6):
   |d| in [2^-126 - 2^-150, 2^-126). (x86's narrowing under FTZ does not keep +-2^-126 here.) */
static inline uint32_t is_rc_d(double d)
{
    return ((d2u(d) & 0x7fffffffffffffffull) - 0x380FFFFFE0000000ull) < 0x20000000ull;
}
static inline uint32_t is_sub(float x) { return ((f2u(x) & 0x7fffffffu) - 1u) < 0x007fffffu; }
static inline float sqrt1(float x) { return _mm_cvtss_f32(_mm_sqrt_ss(_mm_set_ss(x))); }

/* ---- vector layer ---- */
#if defined(__AVX2__)
#define LANES 8
typedef __m256 vf;
#define V_ADD _mm256_add_ps
#define V_SUB _mm256_sub_ps
#define V_MUL _mm256_mul_ps
#define V_DIV _mm256_div_ps
#define V_SQRT _mm256_sqrt_ps
#define V_MAX _mm256_max_ps
#define V_AND _mm256_and_ps
#define V_OR _mm256_or_ps
#define V_SET1 _mm256_set1_ps
#define V_ZERO _mm256_setzero_ps
#define V_LE(a, b) _mm256_cmp_ps((a), (b), _CMP_LE_OQ)
#define V_EQ(a, b) _mm256_cmp_ps((a), (b), _CMP_EQ_OQ)
#define V_UNORD(a, b) _mm256_cmp_ps((a), (b), _CMP_UNORD_Q)
#define V_MASK _mm256_movemask_ps

static inline void load_xyz(const uint8_t *const *r, vf *x, vf *y, vf *z)
{
    vf t0 = _mm256_insertf128_ps(_mm256_castps128_ps256(_mm_loadu_ps((const float *)r[0])), _mm_loadu_ps((const float *)r[4]), 1);
    vf t1 = _mm256_insertf128_ps(_mm256_castps128_ps256(_mm_loadu_ps((const float *)r[1])), _mm_loadu_ps((const float *)r[5]), 1);
    vf t2 = _mm256_insertf128_ps(_mm256_castps128_ps256(_mm_loadu_ps((const float *)r[2])), _mm_loadu_ps((const float *)r[6]), 1);
    vf t3 = _mm256_insertf128_ps(_mm256_castps128_ps256(_mm_loadu_ps((const float *)r[3])), _mm_loadu_ps((const float *)r[7]), 1);
    vf a = _mm256_unpacklo_ps(t0, t1), b = _mm256_unpacklo_ps(t2, t3);
    vf c = _mm256_unpackhi_ps(t0, t1), d = _mm256_unpackhi_ps(t2, t3);
    *x = _mm256_shuffle_ps(a, b, 0x44);
    *y = _mm256_shuffle_ps(a, b, 0xEE);
    *z = _mm256_shuffle_ps(c, d, 0x44);
}

/* Write lane l's (x, y, z, w) as 16 bytes at dst + l * stride, for l < m. */
static inline void store_rows(vf x, vf y, vf z, vf w, uint8_t *dst, size_t stride, int m)
{
    vf a = _mm256_unpacklo_ps(x, y), b = _mm256_unpackhi_ps(x, y);
    vf c = _mm256_unpacklo_ps(z, w), d = _mm256_unpackhi_ps(z, w);
    vf r[4];
    r[0] = _mm256_shuffle_ps(a, c, 0x44);
    r[1] = _mm256_shuffle_ps(a, c, 0xEE);
    r[2] = _mm256_shuffle_ps(b, d, 0x44);
    r[3] = _mm256_shuffle_ps(b, d, 0xEE);
    for (int l = 0; l < 4 && l < m; l++)
        _mm_storeu_ps((float *)(dst + (size_t)l * stride), _mm256_castps256_ps128(r[l]));
    for (int l = 4; l < m; l++)
        _mm_storeu_ps((float *)(dst + (size_t)l * stride), _mm256_extractf128_ps(r[l - 4], 1));
}
#else
#define LANES 4
typedef __m128 vf;
#define V_ADD _mm_add_ps
#define V_SUB _mm_sub_ps
#define V_MUL _mm_mul_ps
#define V_DIV _mm_div_ps
#define V_SQRT _mm_sqrt_ps
#define V_MAX _mm_max_ps
#define V_AND _mm_and_ps
#define V_OR _mm_or_ps
#define V_SET1 _mm_set1_ps
#define V_ZERO _mm_setzero_ps
#define V_LE(a, b) _mm_cmple_ps((a), (b))
#define V_EQ(a, b) _mm_cmpeq_ps((a), (b))
#define V_UNORD(a, b) _mm_cmpunord_ps((a), (b))
#define V_MASK _mm_movemask_ps

static inline void load_xyz(const uint8_t *const *r, vf *x, vf *y, vf *z)
{
    vf t0 = _mm_loadu_ps((const float *)r[0]), t1 = _mm_loadu_ps((const float *)r[1]);
    vf t2 = _mm_loadu_ps((const float *)r[2]), t3 = _mm_loadu_ps((const float *)r[3]);
    vf a = _mm_unpacklo_ps(t0, t1), b = _mm_unpacklo_ps(t2, t3);
    vf c = _mm_unpackhi_ps(t0, t1), d = _mm_unpackhi_ps(t2, t3);
    *x = _mm_movelh_ps(a, b);
    *y = _mm_movehl_ps(b, a);
    *z = _mm_movelh_ps(c, d);
}

static inline void store_rows(vf x, vf y, vf z, vf w, uint8_t *dst, size_t stride, int m)
{
    vf a = _mm_unpacklo_ps(x, y), b = _mm_unpackhi_ps(x, y);
    vf c = _mm_unpacklo_ps(z, w), d = _mm_unpackhi_ps(z, w);
    vf r[4];
    r[0] = _mm_movelh_ps(a, c);
    r[1] = _mm_movehl_ps(c, a);
    r[2] = _mm_movelh_ps(b, d);
    r[3] = _mm_movehl_ps(d, b);
    for (int l = 0; l < m; l++)
        _mm_storeu_ps((float *)(dst + (size_t)l * stride), r[l]);
}
#endif

/* ---- constants ---- */
static const void *const_view(const EpaSetupCall *c, uint64_t a, uint64_t len)
{
    const void *p = c->image ? c->image(a, len) : NULL;
    if (!p && c->view)
        p = c->view(a, len);
    return p;
}

/* 0, or a decline code: the block [a, a + len) refused or lying in the state's span. */
static int const_block(const EpaSetupCall *c, uint64_t a, uint64_t len, const uint8_t **out)
{
    uint64_t s = c->state;
    if (a > UINT64_MAX - 0x100)
        return EPA_SETUP_RANGE;
    const void *p = const_view(c, a, len);
    if (!p)
        return EPA_SETUP_RANGE;
    if (a < s + EPA_SETUP_SPAN_END && a + len > s + EPA_SETUP_SPAN_START)
        return EPA_SETUP_INDEX;
    *out = (const uint8_t *)p;
    return 0;
}

/* ---- the double-precision plane (SPEC.md 5.3) ---- */
typedef struct {
    float ax, ay, az;
    double dx, dy, dz;
    float q[4];
    float eps;
    uint32_t eps_bits;
    float scale2;
} Path1;

static void plane1(const Path1 *k, const uint8_t *brow, const uint8_t *crow, EpaSetupFace *o,
                   uint32_t *roundup, uint32_t *nan, uint32_t *sub)
{
    float e1x = rdf(brow) - k->ax, e1y = rdf(brow + 4) - k->ay, e1z = rdf(brow + 8) - k->az;
    float e2x = rdf(crow) - k->ax, e2y = rdf(crow + 4) - k->ay, e2z = rdf(crow + 8) - k->az;
    double E1x = e1x, E1y = e1y, E1z = e1z, E2x = e2x, E2y = e2y, E2z = e2z;
    double nx = (E1y * E2z) - (E1z * E2y);
    double ny = (E1z * E2x) - (E1x * E2z);
    double nz = (E1x * E2y) - (E1y * E2x);
    float sx = (float)nx, sy = (float)ny, sz = (float)nz;
    float qx = sx * sx, qy = sy * sy, qz = sz * sz;
    float l1 = (qx + qy) + qz;
    float r1 = sqrt1(l1);
    float inv = k->scale2 / r1;
    float g0 = (k->q[0] + sx) - k->q[0];
    float g1 = (k->q[1] + sy) - k->q[1];
    float g2 = (k->q[2] + sz) - k->q[2];
    float g3 = (k->q[3] + 0.0f) - k->q[3];
    double G0 = g0, G1 = g1, G2 = g2, G3 = g3;
    double R0 = nx - G0, R1 = ny - G1, R2 = nz - G2, R3 = 0.0 - G3;
    double dot = ((G2 * k->dz) + ((G0 * k->dx) + (G1 * k->dy))) + ((R2 * k->dz) + ((R0 * k->dx) + (R1 * k->dy)));
    float dotf = (float)dot;
    float dist0 = dotf * inv;
    float b1 = k->eps * inv;
    float b2 = k->eps * b1;
    float bound = k->eps * b2;
    uint32_t tol_bits = (k->eps > bound) ? k->eps_bits : f2u(bound);
    float dist = u2f(tol_bits) + dist0;
    float n0 = (float)(G0 + R0), n1 = (float)(G1 + R1), n2 = (float)(G2 + R2), n3 = (float)(G3 + R3);

    *roundup |= is_rc_d(nx) | is_rc_d(ny) | is_rc_d(nz) | is_n(qx) | is_n(qy) | is_n(qz) | is_n(inv)
              | is_rc_d(dot) | is_n(dist0) | is_n(b1) | is_n(b2) | is_n(bound)
              | is_rc_d(G0 + R0) | is_rc_d(G1 + R1) | is_rc_d(G2 + R2) | is_rc_d(G3 + R3);
    *nan |= is_nan(n0) | is_nan(n1) | is_nan(n2) | is_nan(n3) | is_nan(dist);
    *sub |= is_sub(n0) | is_sub(n1) | is_sub(n2) | is_sub(n3) | is_sub(dist);

    o->path = 1;
    o->normal[0] = f2u(n0); o->normal[1] = f2u(n1); o->normal[2] = f2u(n2); o->normal[3] = f2u(n3);
    o->inverse_length = f2u(inv);
    o->tolerance = tol_bits;
    o->distance = f2u(dist);
    o->snapped[0] = d2u(G0); o->snapped[1] = d2u(G1); o->snapped[2] = d2u(G2); o->snapped[3] = d2u(G3);
    o->residual[0] = d2u(R0); o->residual[1] = d2u(R1); o->residual[2] = d2u(R2); o->residual[3] = d2u(R3);
}

/* ---- the planes of the fan ---- */
static inline float fabs_b(float x) { return u2f(f2u(x) & 0x7fffffffu); }

#define RU(x) V_EQ(V_AND((x), absmask), vnorm)

static __attribute__((noinline)) int planes(const EpaSetupCall *call, const uint8_t *b, EpaSetupOut *out,
                                            int n, unsigned vnew, const uint8_t *vb, const uint8_t *vc,
                                            uint32_t ftz)
{
    const uint8_t *vert = b + OFF_VERTEX;
    const uint8_t *arow = vert + 16 * vnew;
    __m128i anchor = _mm_loadu_si128((const __m128i *)arow);
    float ax = rdf(arow), ay = rdf(arow + 4), az = rdf(arow + 8);
    float t = rdf(b + OFF_T);
    float dx = rdf(b + OFF_P) - ax, dy = rdf(b + OFF_P + 4) - ay, dz = rdf(b + OFF_P + 8) - az;
    float md = _mm_cvtss_f32(_mm_max_ss(_mm_max_ss(_mm_set_ss(fabs_b(dx)), _mm_set_ss(fabs_b(dy))),
                                        _mm_set_ss(fabs_b(dz))));
    const vf vax = V_SET1(ax), vay = V_SET1(ay), vaz = V_SET1(az);
    const vf vdx = V_SET1(dx), vdy = V_SET1(dy), vdz = V_SET1(dz), vmd = V_SET1(md), vt = V_SET1(t);
    const vf absmask = V_SET1(u2f(0x7fffffffu)), vnorm = V_SET1(u2f(SMALLEST_NORMAL_BITS));
    const vf k23 = V_SET1(0x1p-23f);
    vf vscale = V_SET1(1.0f), vfactor = V_SET1(1.0f);
    int have0 = 0, have1 = 0;
    Path1 k1;
    uint32_t ru1 = 0, nan1 = 0, sub1 = 0;
    int mru = 0, mnan = 0;

    for (int base = 0; base < n; base += LANES) {
        int m = n - base < LANES ? n - base : LANES;
        const uint8_t *rb[LANES], *rc[LANES];
        for (int l = 0; l < LANES; l++) {
            int i = base + (l < m ? l : m - 1);
            rb[l] = vert + 16 * vb[i];
            rc[l] = vert + 16 * vc[i];
        }
        vf bx, by, bz, cx, cy, cz;
        load_xyz(rb, &bx, &by, &bz);
        load_xyz(rc, &cx, &cy, &cz);
        vf e1x = V_SUB(bx, vax), e1y = V_SUB(by, vay), e1z = V_SUB(bz, vaz);
        vf e2x = V_SUB(cx, vax), e2y = V_SUB(cy, vay), e2z = V_SUB(cz, vaz);
        vf a1 = V_MUL(e1y, e2z), b1 = V_MUL(e2y, e1z);
        vf a2 = V_MUL(e1z, e2x), b2 = V_MUL(e2z, e1x);
        vf a3 = V_MUL(e1x, e2y), b3 = V_MUL(e2x, e1y);
        vf nx = V_SUB(a1, b1), ny = V_SUB(a2, b2), nz = V_SUB(a3, b3);
        vf sx = V_MUL(nx, nx), sy = V_MUL(ny, ny), sz = V_MUL(nz, nz);
        vf len2 = V_ADD(V_ADD(sx, sy), sz);
        int valid = (1 << m) - 1;
        int p1 = V_MASK(V_LE(len2, vt)) & valid;
        int p0 = valid & ~p1;
        if (p0 && !have0) {
            const uint8_t *ps, *pf;
            int r = const_block(call, call->table + 0x60, 8, &ps);
            if (r) return r;
            r = const_block(call, call->table + 0xd0, 16, &pf);
            if (r) return r;
            vscale = V_SET1(rdf(ps));
            vfactor = V_SET1(rdf(pf));
            have0 = 1;
        }
        vf inv = V_DIV(vscale, V_SQRT(len2));
        vf pdx = V_MUL(vdx, nx), pdy = V_MUL(vdy, ny), pdz = V_MUL(vdz, nz);
        vf dist0 = V_MUL(inv, V_ADD(pdz, V_ADD(pdx, pdy)));
        vf m1 = V_MAX(V_MAX(V_AND(e1x, absmask), V_AND(e1y, absmask)), V_AND(e1z, absmask));
        vf m2 = V_MAX(V_MAX(V_AND(e2x, absmask), V_AND(e2y, absmask)), V_AND(e2z, absmask));
        vf q1 = V_MUL(m1, m2), q2 = V_MUL(vmd, q1), q3 = V_MUL(vfactor, q2), q4 = V_MUL(inv, q3);
        vf tol = V_MUL(k23, q4);
        vf dist = V_ADD(dist0, tol);

        vf rall = V_OR(V_OR(V_OR(RU(a1), RU(b1)), V_OR(RU(a2), RU(b2))),
                       V_OR(V_OR(RU(a3), RU(b3)), V_OR(V_OR(RU(sx), RU(sy)), RU(sz))));
        vf r0 = V_OR(V_OR(V_OR(RU(pdx), RU(pdy)), V_OR(RU(pdz), RU(inv))),
                     V_OR(V_OR(RU(dist0), RU(q1)), V_OR(V_OR(RU(q2), RU(q3)), V_OR(RU(q4), RU(tol)))));
        vf nn = V_OR(V_UNORD(nx, ny), V_UNORD(nz, dist));
        mru |= (V_MASK(rall) & valid) | (V_MASK(r0) & p0);
        mnan |= V_MASK(nn) & p0;

        EpaSetupFace *fo = &out->face[base];
        store_rows(nx, ny, nz, V_ZERO(), (uint8_t *)fo->normal, sizeof(EpaSetupFace), m);
        store_rows(inv, dist, tol, V_ZERO(), (uint8_t *)&fo->inverse_length, sizeof(EpaSetupFace), m);
        for (int l = 0; l < m; l++) {
            _mm_storeu_si128((__m128i *)fo[l].anchor, anchor);
            fo[l].path = 0;
        }
        if (p1) {
            if (!have1) {
                const uint8_t *pc, *p2;
                int r = const_block(call, call->table_cell, 8, &pc);
                if (r) return r;
                r = const_block(call, rd64(pc) + 0x60, 16, &p2);
                if (r) return r;
                k1.scale2 = rdf(p2);
                k1.ax = ax; k1.ay = ay; k1.az = az;
                k1.dx = dx; k1.dy = dy; k1.dz = dz;
                for (int j = 0; j < 4; j++)
                    k1.q[j] = rdf(b + OFF_Q + 4 * j);
                k1.eps = rdf(b + OFF_EPS);
                k1.eps_bits = f2u(k1.eps);
                have1 = 1;
            }
            for (int bits = p1; bits; bits &= bits - 1) {
                int l = __builtin_ctz(bits);
                plane1(&k1, rb[l], rc[l], &fo[l], &ru1, &nan1, &sub1);
            }
        }
    }
    if (sub1 && ftz == 2)
        return 0;
    if (mnan | nan1)
        return EPA_SETUP_FLOAT;
    if (ftz && (mru | ru1))
        return EPA_SETUP_FLOAT;
    return EPA_SETUP_DONE;
}

/* ---- the call ---- */
int physics_epasetup(const EpaSetupCall *call, EpaSetupOut *out, uint32_t *raised)
{
    *raised = 0;
    const uint64_t s = call->state;
    const void *sv = call->view(s + EPA_SETUP_SPAN_START, EPA_SETUP_SPAN_END - EPA_SETUP_SPAN_START);
    if (!sv)
        return EPA_SETUP_RANGE;
    const uint8_t *b = (const uint8_t *)((uintptr_t)sv - EPA_SETUP_SPAN_START);
    const uint8_t *nxt = b + OFF_NEXT;
    const uint8_t *rec = b + OFF_RECORD;

    int32_t vcount = rd32(b + OFF_VCOUNT), n = rd32(b + OFF_HORIZON), k = rd32(b + OFF_SPARE);
    int32_t mark = rd32(b + OFF_MARK), head = rd32(b + OFF_HEAD);
    if ((uint32_t)n > EPA_SETUP_FACES || (uint32_t)k > EPA_SETUP_FACES)
        return EPA_SETUP_INDEX;

    /* 3.1 and 3.2 */
    int32_t fj = mark, spare = k;
    int fresh = (n == k + 2);
    out->took_fresh = (uint32_t)fresh;
    out->fresh_index = fj;
    out->retired = 0;
    if (fresh) {
        if ((uint32_t)fj > EPA_SETUP_FACES - 2)
            return EPA_SETUP_INDEX;
        mark = fj + 2;
        spare = k + 2;
    } else if (k > n) {
        uint32_t r = 0;
        do {
            if ((uint32_t)head >= EPA_SETUP_FACES)
                return EPA_SETUP_INDEX;
            out->retired_face[r++] = head;
            head = rd32(nxt + 4 * head);
        } while (--spare > n);
        out->retired = r;
    }
    out->mark = mark;
    out->spare = spare;
    out->head = head;

    /* 3.3 */
    if (mark < 1 || mark > EPA_SETUP_FACES)
        return EPA_SETUP_INDEX;
    int32_t ci;
    if (fresh || rd32(nxt + 4 * (mark - 1)) == mark) {
        ci = mark - 1;
    } else {
        int32_t tail = head;
        if ((uint32_t)tail >= EPA_SETUP_FACES)
            return EPA_SETUP_INDEX;
        for (int i = 1; i < n; i++) {
            tail = rd32(nxt + 4 * tail);
            if ((uint32_t)tail >= EPA_SETUP_FACES)
                return EPA_SETUP_INDEX;
        }
        ci = tail;
    }
    out->closing_index = ci;
    out->closing_value = head;
    out->faces = 0;
    if (n < 1)
        return EPA_SETUP_DONE;

    /* 3.4: the fan's links */
    if ((uint32_t)head >= EPA_SETUP_FACES)
        return EPA_SETUP_INDEX;
    unsigned vnew = (uint32_t)(vcount - 1) & 0xffu;
    if (vnew >= EPA_SETUP_VERTICES)
        return EPA_SETUP_INDEX;
#define NEXT_OF(x) ((x) == ci ? head : (fresh && (x) == fj) ? fj + 1 : rd32(nxt + 4 * (x)))
    uint64_t fan_faces[2] = {0, 0}, edge_faces[2] = {0, 0};
    uint8_t vb[EPA_SETUP_FACES], vc[EPA_SETUP_FACES];
    int32_t e = rd32(b + OFF_FIRST);
    int32_t prev = head;
    int32_t f = NEXT_OF(head);
    for (int i = 0; i < n; i++) {
        if ((uint32_t)f >= EPA_SETUP_FACES || ((edge_faces[f >> 6] >> (f & 63)) & 1))
            return EPA_SETUP_INDEX;
        fan_faces[f >> 6] |= 1ull << (f & 63);
        if ((uint32_t)e >= EPA_SETUP_ENTRIES)
            return EPA_SETUP_INDEX;
        int32_t ef = e >> 2;
        if ((fan_faces[ef >> 6] >> (ef & 63)) & 1)
            return EPA_SETUP_INDEX;
        edge_faces[ef >> 6] |= 1ull << (ef & 63);
        int32_t nf = NEXT_OF(f);
        int32_t ea = (e & ~3) | ((0xC9 >> (2 * (e & 3))) & 3);
        unsigned u = rec[4 * e + 2], va = rec[4 * ea + 2];
        if (u >= EPA_SETUP_VERTICES || va >= EPA_SETUP_VERTICES)
            return EPA_SETUP_INDEX;
        EpaSetupFace *o = &out->face[i];
        o->face = f;
        o->link[0] = (uint16_t)(((uint32_t)prev << 2) | 2);
        o->link[1] = (uint16_t)e;
        o->link[2] = (uint16_t)((uint32_t)nf << 2);
        o->vertex[0] = (uint8_t)vnew;
        o->vertex[1] = (uint8_t)va;
        o->vertex[2] = (uint8_t)u;
        o->edge = e;
        o->edge_link = (uint16_t)(((uint32_t)f << 2) | 1);
        vb[i] = (uint8_t)va;
        vc[i] = (uint8_t)u;
        prev = f;
        f = nf;
        if (i + 1 < n)
            e = rd16(b + OFF_EBV + 2 * u);
    }
#undef NEXT_OF
    out->faces = (uint32_t)n;

    /* 5: the planes. Flush to zero off: x86 IEEE as it stands. Flush to zero on: first without
       changing MXCSR (gradual underflow); when nothing subnormal was met (no denormal-operand or
       underflow flag raised, no subnormal final output), the Arm's flushes changed nothing and the
       answer stands. Otherwise again under FTZ|DAZ, restoring MXCSR after. */
    if (!call->flush_to_zero)
        return planes(call, b, out, n, vnew, vb, vc, 0);
    unsigned csr = _mm_getcsr();
    if ((csr & 0x12u) == 0) {
        int r = planes(call, b, out, n, vnew, vb, vc, 2);
        if (r != 0 && (_mm_getcsr() & 0x12u) == 0)
            return r;
    }
    _mm_setcsr(csr | 0x8040u);
    int r = planes(call, b, out, n, vnew, vb, vc, 1);
    _mm_setcsr(csr);
    return r;
}
