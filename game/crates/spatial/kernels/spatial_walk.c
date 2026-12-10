/* spatial_walk.c: the actor distance walk (SPEC.md), answered on the host.

   Arithmetic runs natively in binary32 (SSE; FMA3 when the build has it). The caller's MXCSR supplies FTZ and DAZ
   for flush-to-zero calls: with them, every sum, difference, comparison and every product or fused step
   outside the boundary class gives the Arm's value. The boundary class is found from the exact value (double
   arithmetic) for each [class] operation. NaN bits matter only where the spec compares a computed value with the
   sentinel (the rise of 3.4 and thr2 of 3.9): when the native value is a NaN there, it is recomputed with the exact
   Arm rules of spatial_arm.h.

   There are two walks. The stepwise walk follows the routine read by read and answers or declines every call: guest
   records open at their first read; a whole record can use one span when every page it covers is needed, otherwise
   its parts resolve at their first fields; if a span cannot be supplied, reads fall back to individual fields. Image
   spans are read in place. The straight walk (AVX2 and FMA3 builds, further down) answers the calls it can follow
   without the routine's branches, and leaves the rest to the stepwise walk. */
#include <stdint.h>
#include <string.h>
#include <math.h>
#include <immintrin.h>
#include "spatial_walk.h"
#include "spatial_arm.h"

#if defined(__GNUC__)
#define LIKELY(x) __builtin_expect(!!(x), 1)
#define UNLIKELY(x) __builtin_expect(!!(x), 0)
#define NOINLINE __attribute__((noinline))
#define INLINE static inline __attribute__((always_inline))
#else
#define LIKELY(x) (x)
#define UNLIKELY(x) (x)
#define NOINLINE
#define INLINE static inline
#endif

#define SENT 0x7fc00000u
#define PAGE 4096u

/* ---------------------------------------------------------------------------------------------------------------- */
/* Float helpers                                                                                                    */

INLINE float fb(uint32_t u) { float f; memcpy(&f, &u, 4); return f; }
INLINE uint32_t bf(float f) { uint32_t u; memcpy(&u, &f, 4); return u; }

/* acc + a * b, one rounding (inputs as the operation reads them: the caller's MXCSR DAZ handles fz on FMA3). */
INLINE float fused(float acc, float a, float b, int fz)
{
#if defined(__FMA__)
    (void)fz;
    return __builtin_fmaf(a, b, acc);
#else
    if (fz) {
        acc = fb(sa_in(bf(acc), 1));
        a = fb(sa_in(bf(a), 1));
        b = fb(sa_in(bf(b), 1));
    }
    const double p = (double)a * (double)b; /* exact */
    const double c = (double)acc;
    const double s = p + c;
    if (UNLIKELY(!(s - s == 0.0))) return (float)s; /* infinity or NaN */
    const double bb = s - p;
    const double e = (p - (s - bb)) + (c - bb);
    double t = s;
    uint64_t u;
    memcpy(&u, &s, 8);
    if (e != 0.0 && !(u & 1)) {
        if ((e > 0) == (s > 0)) u += 1; else u -= 1;
        memcpy(&t, &u, 8);
    }
    return (float)t;
#endif
}

/* The boundary class of a product a * b (raw operands, flushed as the operation reads them under fz). */
INLINE int cls_mul(float a, float b)
{
    const uint32_t ua = bf(a), ub = bf(b);
    const uint32_t ea = ua & 0x7f800000u, eb = ub & 0x7f800000u;
    /* At an unbiased exponent sum of -128 even the two largest significands
       fall below the class. At -126 the smallest product is already normal. */
    if (ea + eb != 0x3f800000u || ea == 0 || eb == 0) return 0;
    const double p = fabs((double)a * (double)b);
    return p >= 0x1p-126 - 0x1p-150 && p < 0x1p-126;
}

/* The boundary class of a fused step acc + a * b. */
INLINE int cls_fma(float acc, float a, float b)
{
    const double p = (double)a * (double)b;
    const double c = (double)acc;
    const double s = p + c;
    const uint64_t bits = sa_dbits(s) & UINT64_C(0x7fffffffffffffff);
    const uint64_t low = sa_dbits(0x1p-126 - 0x1p-150), high = sa_dbits(0x1p-126);
    if (bits - low > high - low) return 0;
    if (bits != low && bits != high) return 1;
    /* A rounded endpoint needs the exact residual to decide which side it is on. */
    const double bb = s - p;
    const double e = (p - (s - bb)) + (c - bb);
    return sa_class2(s, e);
}

/* ---------------------------------------------------------------------------------------------------------------- */
/* Guest reads                                                                                                      */

typedef struct Ctx {
    SpatialView view;
    const uint8_t *img;
    uint64_t ibase, ibytes;
    int fz;
    int reason;
} Ctx;

/* Offsets are relative to g. When opened in parts, part 0 is [lo, split) and part 1 is [split, hi). */
typedef struct Rec {
    uint64_t g;
    uintptr_t hb[2];  /* Host address of offset 0, for the full span or each resolved part. */
    uint16_t lo, split, hi;
    uint16_t hot_end; /* 0 if unresolved, UINT16_MAX if fully resolved, otherwise the first part's end. */
    uint8_t mode[2];  /* 0 unresolved, 1 resolved, 2 per field */
} Rec;

INLINE void rec_init(Rec *r, uint64_t g, uint64_t lo, uint64_t hi)
{
    r->g = g;
    r->lo = lo;
    r->hi = hi;
    const uint64_t s = lo + (PAGE - ((g + lo) & (PAGE - 1)));
    r->split = s < hi ? s : hi;
    r->hot_end = 0;
    r->mode[0] = r->mode[1] = 0;
}

INLINE int in_image(const Ctx *X, uint64_t a, uint64_t n)
{
    const uint64_t o = a - X->ibase;
    const uint64_t end = o + n;
    return end <= X->ibytes && end >= o;
}

INLINE const uint8_t *view_span(Ctx *X, uint64_t a, uint64_t n)
{
    if (UNLIKELY(a + n < a)) return NULL;
    if (in_image(X, a, n)) return X->img + (a - X->ibase);
    return X->view(a, n);
}

INLINE void resolve(Ctx *X, Rec *r, int part)
{
    const uint64_t a = r->g + (part ? r->split : r->lo);
    const uint64_t n = part ? r->hi - r->split : r->split - r->lo;
    const uint64_t delta = a - r->g; /* offset of a */
    const uint8_t *v = view_span(X, a, n);
    if (v) {
        r->hb[part] = (uintptr_t)v - (uintptr_t)delta;
        r->mode[part] = 1;
        if (part == 0) r->hot_end = r->split;
        return;
    }
    r->mode[part] = 2;
}

/* n bytes (1 to 8) without a library call. */
INLINE void copy_n(uint8_t *d, const uint8_t *s, unsigned n)
{
    for (unsigned i = 0; i < 8; i++)
        if (i < n) d[i] = s[i];
}

/* Bytes [off, off + n) of one part (n at most 8). */
static NOINLINE void rd_part_slow(Ctx *X, Rec *r, int part, uint64_t off, unsigned n, uint8_t *out)
{
    if (r->mode[part] == 0) resolve(X, r, part);
    if (r->mode[part] == 1) {
        copy_n(out, (const uint8_t *)(r->hb[part] + (uintptr_t)off), n);
        return;
    }
    const uint64_t a = r->g + off;
    const uint8_t *v = view_span(X, a, n);
    if (!v) {
        X->reason = SPATIAL_WALK_RANGE;
        for (unsigned i = 0; i < 8; i++)
            if (i < n) out[i] = 0;
        return;
    }
    copy_n(out, v, n);
}

/* The general read: an unresolved part, a field across the parts' edge, or a part read field by field. */
static NOINLINE uint64_t rd_slow(Ctx *X, Rec *r, uint64_t off, unsigned n)
{
    if (X->reason) return 0;
    uint64_t bits = 0;
    uint8_t *out = (uint8_t *)&bits;
    if (off + n <= r->split) {
        rd_part_slow(X, r, 0, off, n, out);
    } else if (off >= r->split) {
        rd_part_slow(X, r, 1, off, n, out);
    } else {
        const unsigned k = (unsigned)(r->split - off);
        rd_part_slow(X, r, 0, off, k, out);
        if (!X->reason) rd_part_slow(X, r, 1, r->split, n - k, out + k);
    }
    return bits;
}

static NOINLINE void rec_open_slow(Rec *r, uint64_t g, uint64_t lo, uint64_t hi, int single_page)
{
    rec_init(r, g, lo, hi);
    if (single_page) r->mode[0] = 2;
}

/* A record is shorter than one page. Open it whole if it lies on one page,
   or if two required fields establish that both pages are read. */
INLINE void rec_open_needed(Ctx *X, Rec *r, uint64_t g, uint64_t lo, uint64_t hi,
                            uint64_t first, uint64_t last)
{
    const uint64_t a = g + lo;
    const int single_page = (a & (PAGE - 1)) <= PAGE - (hi - lo);
    if (LIKELY(single_page) || (first != last && ((g + first) >> 12) != ((g + last) >> 12))) {
        const uint8_t *p = view_span(X, a, hi - lo);
        if (LIKELY(p != NULL)) {
            /* Only the split and per-field paths use the remaining record state. */
            r->hb[0] = (uintptr_t)p - (uintptr_t)lo;
            r->hot_end = UINT16_MAX;
            return;
        }
    }
    rec_open_slow(r, g, lo, hi, single_page);
}

INLINE void rec_open(Ctx *X, Rec *r, uint64_t g, uint64_t lo, uint64_t hi)
{
    rec_open_needed(X, r, g, lo, hi, 0, 0);
}

INLINE uint64_t rd(Ctx *X, Rec *r, uint64_t off, unsigned n)
{
    if (LIKELY(off + n <= r->hot_end)) {
        uint64_t bits = 0;
        memcpy(&bits, (const uint8_t *)(r->hb[0] + (uintptr_t)off), n);
        return bits;
    }
    return rd_slow(X, r, off, n);
}

INLINE uint8_t rd8(Ctx *X, Rec *r, uint64_t off) { return (uint8_t)rd(X, r, off, 1); }
INLINE uint16_t rd16(Ctx *X, Rec *r, uint64_t off) { return (uint16_t)rd(X, r, off, 2); }
INLINE uint32_t rd32(Ctx *X, Rec *r, uint64_t off) { return (uint32_t)rd(X, r, off, 4); }
INLINE uint64_t rd64(Ctx *X, Rec *r, uint64_t off) { return rd(X, r, off, 8); }
INLINE float rdf(Ctx *X, Rec *r, uint64_t off) { return fb(rd32(X, r, off)); }

INLINE void rd_words(Ctx *X, Rec *r, uint64_t off, uint32_t *out, unsigned count)
{
    if (LIKELY(off + 4 * count <= r->hot_end)) {
        memcpy(out, (const void *)(r->hb[0] + (uintptr_t)off), 4 * count);
    } else {
        for (unsigned i = 0; i < count; i++) out[i] = rd32(X, r, off + 4 * i);
    }
}

/* Standalone fields have no record state to retain. */
static NOINLINE uint64_t field_split(Ctx *X, uint64_t a, unsigned n)
{
    Rec r;
    rec_init(&r, a, 0, n);
    return rd_slow(X, &r, 0, n);
}

INLINE uint64_t field(Ctx *X, uint64_t a, unsigned n)
{
    if (UNLIKELY((a & (PAGE - 1)) > PAGE - n)) return field_split(X, a, n);
    const uint8_t *p = view_span(X, a, n);
    uint64_t bits = 0;
    if (LIKELY(p != NULL)) memcpy(&bits, p, n);
    else X->reason = SPATIAL_WALK_RANGE;
    return bits;
}

/* The image's own fixed locations (wholly inside the image). */
INLINE uint32_t img32(const Ctx *X, uint64_t a) { uint32_t v; memcpy(&v, X->img + (a - X->ibase), 4); return v; }
INLINE uint64_t img64(const Ctx *X, uint64_t a) { uint64_t v; memcpy(&v, X->img + (a - X->ibase), 8); return v; }

typedef struct ShapeFlags {
    uint16_t bits;
    unsigned have;
} ShapeFlags;

INLINE uint8_t shape_byte(Ctx *X, Rec *shape, ShapeFlags *flags, unsigned i)
{
    if (!(flags->have & (1u << i))) {
        flags->bits |= (uint16_t)rd8(X, shape, 0xbc + i) << (8 * i);
        flags->have |= 1u << i;
    }
    return (uint8_t)(flags->bits >> (8 * i));
}

/* ---------------------------------------------------------------------------------------------------------------- */
/* A reference point, read lazily                                                                                   */

typedef struct Ref {
    Rec *rec;
    uint64_t off;
    uint32_t w;   /* metric word */
    int needy;    /* the metric reads y */
    int have;     /* bit 0 x, bit 1 y, bit 2 z */
    float x, y, z;
} Ref;

INLINE float ref_x(Ctx *X, Ref *f) { if (!(f->have & 1)) { f->x = rdf(X, f->rec, f->off); f->have |= 1; } return f->x; }
INLINE float ref_y(Ctx *X, Ref *f) { if (!(f->have & 2)) { f->y = rdf(X, f->rec, f->off + 4); f->have |= 2; } return f->y; }
INLINE float ref_z(Ctx *X, Ref *f) { if (!(f->have & 4)) { f->z = rdf(X, f->rec, f->off + 8); f->have |= 4; } return f->z; }

INLINE void ref_init(Ref *f, Rec *rec, uint64_t off, uint32_t w)
{
    f->rec = rec;
    f->off = off;
    f->w = w;
    f->needy = !(w == 1 || w == 11 || w == 21);
    f->have = 0;
}

/* range(p, r, metric, thr) of 4.1 (thr2 = thr * thr precomputed). */
INLINE int range(Ctx *X, Ref *f, float px, float py, float pz, float thr, float thr2)
{
    const float dx = px - ref_x(X, f);
    float dy = 0.0f;
    if (f->needy) dy = py - ref_y(X, f);
    const float dz = pz - ref_z(X, f);
    switch (f->w) {
    case 1: {
        float d = dx * dx;
        d = fused(d, dz, dz, X->fz);
        return d <= thr2;
    }
    case 10: return (fabsf(dy) + fabsf(dx)) + fabsf(dz) <= thr;
    case 11: return fabsf(dz) + fabsf(dx) <= thr;
    case 20: {
        const float a = fabsf(dx), b = fabsf(dy), c = fabsf(dz);
        const float l = (a > b) ? ((a > c) ? a : c) : ((b > c) ? b : c);
        return l <= thr;
    }
    case 21: {
        const float a = fabsf(dx), c = fabsf(dz);
        return ((a > c) ? a : c) <= thr;
    }
    default: {
        float d = dx * dx;
        d = fused(d, dy, dy, X->fz);
        d = fused(d, dz, dz, X->fz);
        return d <= thr2;
    }
    }
}

/* above and below of 3.6 for ref.y. */
INLINE int vert(Ctx *X, Ref *f, float py, float up, float down)
{
    if (!(up <= 0.0f) && !(py <= ref_y(X, f) + up)) return 0;
    if (!(down <= 0.0f) && !(ref_y(X, f) - down <= py)) return 0;
    return 1;
}

/* ---------------------------------------------------------------------------------------------------------------- */
/* The extent (4.2)                                                                                                 */

enum { F_LT, F_CT, F_NT, F_LP, F_NP, F_SP, F_SC };

typedef struct Ext {
    int form;
    float cap;
    float v;              /* L, C or len (native) */
    uint32_t xb, yb, zb;  /* the box's raw bits as read */
} Ext;

INLINE float largest(float a, float b, float c) { return (a > b) ? ((a > c) ? a : c) : ((b > c) ? b : c); }

static void ext_prepare(Ctx *X, Ext *e, Rec *body, uint8_t sw0, Rec *size, uint64_t sizep, int *bflags_have,
                        uint16_t *bflags)
{
    int form = -1;
    if (sw0 & 1) {
        if (!*bflags_have) { *bflags = rd16(X, body, 0x9c); *bflags_have = 1; }
        const int f = (*bflags >> 1) & 7;
        if (f == 1) form = F_NP;
        else if (f == 0) form = F_LP;
    }
    e->cap = 0.0f;
    if (form < 0) {
        if (sizep == 0) {
            form = F_LT;
        } else {
            const int32_t m = (int32_t)rd32(X, size, 0x80);
            static const uint8_t forms[] = {F_CT, F_CT, F_CT, F_LT, F_NT, F_LP, F_NP, F_SP, F_SC};
            static const float caps[] = {100.0f, 10.0f, 2.0f};
            form = (unsigned)m < sizeof(forms) ? forms[m] : F_LT;
            if ((unsigned)m < 3) {
                e->cap = caps[m];
            }
        }
    }
    e->form = form;
    e->xb = e->yb = e->zb = 0;
    e->v = 0.0f;
    if (form == F_SC) return;
    uint32_t box[3];
    if (form == F_SP) rd_words(X, body, 0x48, box, 2);
    else rd_words(X, body, 0x48, box, 3);
    e->xb = box[0];
    e->yb = box[1];
    if (form == F_SP) return;
    e->zb = box[2];
    const float x = fb(e->xb), y = fb(e->yb), z = fb(e->zb);
    if (form == F_NT || form == F_NP) {
        float s = x * x;
        s = fused(s, y, y, X->fz);
        s = fused(s, z, z, X->fz);
        e->v = sqrtf(s);
    } else {
        const float l = largest(x, y, z);
        e->v = (form == F_CT) ? ((l > e->cap) ? e->cap : l) : l;
    }
}

INLINE float ext_eval(Ctx *X, const Ext *e, float scale)
{
    switch (e->form) {
    case F_LT: case F_CT: case F_NT:
        if (X->fz && cls_mul(e->v, scale)) X->reason = SPATIAL_WALK_BOUNDARY;
        return e->v * scale;
    case F_LP: case F_NP: return e->v + scale;
    case F_SP: return (fb(e->xb) + scale) + fb(e->yb);
    default: return scale;
    }
}

/* The same with the Arm's exact NaN rules (bits). */
static uint32_t ext_eval_exact(const Ctx *X, const Ext *e, uint32_t scale)
{
    const int fz = X->fz;
    int b = 0;
    uint32_t v = 0;
    switch (e->form) {
    case F_LT: case F_CT: case F_LP: {
        const uint32_t x = e->xb, y = e->yb, z = e->zb;
        v = sa_gt(x, y, fz) ? (sa_gt(x, z, fz) ? x : z) : (sa_gt(y, z, fz) ? y : z);
        if (e->form == F_CT && sa_gt(v, bf(e->cap), fz)) v = bf(e->cap);
        break;
    }
    case F_NT: case F_NP: {
        uint32_t s = sa_mul(e->xb, e->xb, fz, &b);
        s = sa_fma(s, e->yb, e->yb, fz, &b);
        s = sa_fma(s, e->zb, e->zb, fz, &b);
        v = sa_sqrt(s, fz);
        break;
    }
    default: break;
    }
    switch (e->form) {
    case F_LT: case F_CT: case F_NT: return sa_mul(v, scale, fz, &b);
    case F_LP: case F_NP: return sa_add(v, scale, fz);
    case F_SP: return sa_add(sa_add(e->xb, scale, fz), e->yb, fz);
    default: return scale;
    }
}

/* ---------------------------------------------------------------------------------------------------------------- */
/* The region test (4.3)                                                                                            */

INLINE int in_list(uint64_t k, const uint64_t *l, unsigned n)
{
    int f = 0;
    for (unsigned i = 0; i < n; i++) f |= (l[i] == k);
    return f;
}

/* One row of the matrix: fused(fused(fused(m3 + m0 x) + m1 y) + m2 z). */
INLINE float mrow(Ctx *X, const float *m, float vx, float vy, float vz)
{
    if (X->fz) {
        if (cls_fma(m[3], m[0], vx)) X->reason = SPATIAL_WALK_BOUNDARY;
        const float a = fused(m[3], m[0], vx, 1);
        if (cls_fma(a, m[1], vy)) X->reason = SPATIAL_WALK_BOUNDARY;
        const float b = fused(a, m[1], vy, 1);
        if (cls_fma(b, m[2], vz)) X->reason = SPATIAL_WALK_BOUNDARY;
        return fused(b, m[2], vz, 1);
    }
    return fused(fused(fused(m[3], m[0], vx, 0), m[1], vy, 0), m[2], vz, 0);
}

static NOINLINE int region(Ctx *X, uint64_t set, Ref *pos, uint64_t kind)
{
    Rec row;
    const uint8_t n = (uint8_t)field(X, set + 0xa0, 1);
    if (X->reason) return 0;
    rec_open(X, &row, set + 64u * n, 0x20, 0x54);
    const uint32_t F = rd32(X, &row, 0x50);
    if (X->reason) return 0;
    if ((F & (1u << 21)) && in_list(kind, SPATIAL_WALK_KINDS_A, SPATIAL_WALK_KINDS_A_COUNT)) return 1;
    if ((F & (1u << 22)) && in_list(kind, SPATIAL_WALK_KINDS_B, SPATIAL_WALK_KINDS_B_COUNT)) return 1;
    float m[12];
    if (F & (1u << 11)) return ref_y(X, pos) < rdf(X, &row, 0x20);
    if (F & (1u << 12)) return ref_y(X, pos) > rdf(X, &row, 0x20);
    if (F & (1u << 13)) {
        if (!(ref_y(X, pos) < rdf(X, &row, 0x20))) return 0;
        return ref_z(X, pos) < rdf(X, &row, 0x24);
    }
    int cyl, out;
    if (F & 2) cyl = 1, out = 1;
    else if (F & 4) cyl = 1, out = 0;
    else if (F & 1) cyl = 0, out = 1;
    else if (F & 8) cyl = 0, out = 0;
    else return 0;
    const float vx = ref_x(X, pos), vy = ref_y(X, pos), vz = ref_z(X, pos);
    int inside;
    if (cyl) {
        for (int i = 0; i < 4; i++) m[i] = rdf(X, &row, 0x20 + 4 * i);
        for (int i = 8; i < 12; i++) m[i] = rdf(X, &row, 0x20 + 4 * i);
        const float a = mrow(X, m, vx, vy, vz);
        const float c = mrow(X, m + 8, vx, vy, vz);
        const float q = fused(a * a, c, c, X->fz);
        if (!(q < 1.0f)) {
            inside = 0;
        } else {
            for (int i = 4; i < 8; i++) m[i] = rdf(X, &row, 0x20 + 4 * i);
            const float b = mrow(X, m + 4, vx, vy, vz);
            inside = (b > 0.0f) && (b < 1.0f);
        }
    } else {
        for (int i = 0; i < 12; i++) m[i] = rdf(X, &row, 0x20 + 4 * i);
        const float a = mrow(X, m, vx, vy, vz);
        const float b = mrow(X, m + 4, vx, vy, vz);
        const float c = mrow(X, m + 8, vx, vy, vz);
        inside = (fabsf(a) <= 0.5f) && (fabsf(b) <= 0.5f) && (fabsf(c) <= 0.5f);
    }
    return out ? !inside : inside;
}


/* ---------------------------------------------------------------------------------------------------------------- */
/* The stepwise walk                                                                                                */

#define DECLINE_CHECK()                                                                                              \
    do {                                                                                                             \
        if (UNLIKELY(X->reason)) return -1;                                                                          \
    } while (0)

/* Returns 0 or 1 (the routine's answer) or -1 (declined: X->reason says why). */
INLINE int walk(Ctx *X, const SpatialWalkCall *call)
{
    const SpatialWalkLibrary *lib = call->library;
    Rec self, oth, body, shape, size;

    rec_open(X, &self, call->self, 0x10, 0xea);
    const uint8_t skip = rd8(X, &self, 0xe8);
    DECLINE_CHECK();
    if (skip & 1) return 0;

    /* 3.1: both the body pointer and quiet byte are required after the skip test. */
    rec_open_needed(X, &oth, call->other, 0x31c, 0x764, 0x3d8, 0x6a5);
    const uint64_t bodyp = rd64(X, &oth, 0x3d8);
    DECLINE_CHECK();
    rec_open(X, &body, bodyp, 0x10, 0x9e);
    const uint64_t shapep = rd64(X, &body, 0x58);
    DECLINE_CHECK();
    rec_open(X, &shape, shapep, 0x00, 0xd4);
    const uint64_t sizep = rd64(X, &shape, 0xc8);
    DECLINE_CHECK();
    ShapeFlags shape_flags = {0, 0};
    if (LIKELY(shape.hot_end >= 0xbe)) {
        memcpy(&shape_flags.bits, (const void *)(shape.hb[0] + 0xbc), 2);
        shape_flags.have = 3;
    }
    float reach = -1.0f;
    uint32_t metric1 = 0;
    uint32_t rrb = 0;
    if (sizep) {
        rec_open(X, &size, sizep, 0x80, 0xb0);
        uint32_t limits[3];
        rd_words(X, &size, 0xa4, limits, 3);
        const float radius = fb(limits[0]), rr = fb(limits[1]);
        rrb = limits[1];
        metric1 = limits[2];
        if (radius >= 0.0f && rr >= 0.0f) reach = radius + rr;
    } else {
        rec_init(&size, 0, 0x80, 0xb0);
    }

    Ref pos;
    ref_init(&pos, &oth, 0x31c, img32(X, lib->metric_table + 4u * (metric1 < 12 ? metric1 : 0)));

    int kind_have = 0;
    uint64_t kind = 0;
    const uint8_t quiet = rd8(X, &oth, 0x6a5);
    DECLINE_CHECK();
    if (!(quiet & 0x10)) {
        const uint32_t roff = rd32(X, &body, 0x98);
        DECLINE_CHECK();
        if (!(roff & (1u << 22))) {
            const uint8_t sw0 = shape_byte(X, &shape, &shape_flags, 0);
            DECLINE_CHECK();
            if (!(sw0 & 8)) {
                const uint64_t set = img64(X, lib->region_cell);
                if (set) {
                    kind = rd64(X, &body, 0x88);
                    kind_have = 1;
                    DECLINE_CHECK();
                    const int r = region(X, set, &pos, kind);
                    DECLINE_CHECK();
                    if (r) return 1;
                }
            }
        }
    }

    /* 3.2 */
    float up = 0.0f, down = 0.0f;
    const uint64_t hp = rd64(X, &shape, 0x00);
    DECLINE_CHECK();
    if (hp) {
        const float h = fb((uint32_t)field(X, hp + 0x64, 4));
        const uint8_t s0 = shape_byte(X, &shape, &shape_flags, 0);
        float u = h, d = h;
        if (s0 & 0x80) {
            const float sa = fb(img32(X, lib->scale_a)), sb = fb(img32(X, lib->scale_b));
            if (X->fz && (cls_mul(h, sa) || cls_mul(h, sb))) X->reason = SPATIAL_WALK_BOUNDARY;
            u = h * sa;
            d = h * sb;
        } else if (shape_byte(X, &shape, &shape_flags, 1) & 1) {
            const float sa = fb(img32(X, lib->scale_a)), sb = fb(img32(X, lib->scale_b));
            if (X->fz && (cls_mul(h, sa) || cls_mul(h, sb))) X->reason = SPATIAL_WALK_BOUNDARY;
            u = h * sb;
            d = h * sa;
        }
        up = (u > 0.0f) ? u + 5.0f : u;
        down = (d > 0.0f) ? d + 5.0f : d;
        DECLINE_CHECK();
    }

    /* 3.3 */
    int marked = 0;
    {
        const uint64_t origin = img64(X, lib->origin_cell);
        const uint32_t column = (uint32_t)field(X, origin + 0xcc, 4);
        const uint32_t row = rd32(X, &shape, 0xd0);
        DECLINE_CHECK();
        if (!((row | column) & 0x80000000u)) {
            const uint64_t world = img64(X, lib->world_cell);
            Rec grid;
            const uint64_t gp = field(X, world + 0x40, 8);
            DECLINE_CHECK();
            rec_open(X, &grid, gp, 0x50, 0x78);
            uint32_t width = 0;
            if (rd64(X, &grid, 0x68)) {
                width = rd32(X, &grid, 0x60);
            } else {
                const uint8_t f = rd8(X, &grid, 0x5c);
                if ((f >= 0x20 && f <= 0x3f) || f == 0xc0 || f == 0xc1 || f == 0xc4 || f == 0xc8) {
                    const uint64_t hdr = rd64(X, &grid, 0x50);
                    const uint32_t ho = rd32(X, &grid, 0x58);
                    DECLINE_CHECK();
                    const uint32_t word = (uint32_t)field(X, hdr + ho, 4);
                    const uint16_t magic = (uint16_t)field(X, hdr, 2);
                    width = (magic == 0x5942) ? __builtin_bswap32(word) & 0xffffffu : word >> 8;
                }
            }
            const int32_t index = (int32_t)(width * row + column);
            const uint64_t bp = rd64(X, &grid, 0x70);
            DECLINE_CHECK();
            const int32_t q = index / 8;
            const unsigned bit = (unsigned)index & 7;
            const uint8_t byte = (uint8_t)field(X, bp + (uint64_t)(int64_t)q, 1);
            DECLINE_CHECK();
            marked = ((index >= 0) | (bit == 0)) & ((byte >> bit) & 1);
        }
    }

    /* 3.4 */
    int bflags_have = 0;
    uint16_t bflags = 0;
    int pair;
    float nearv = 0.0f, farv = 0.0f, second = 0.0f;
    uint32_t metric2 = 0;
    if (marked) {
        const uint32_t fr = rd32(X, &body, 0x10);
        nearv = (fr == SENT) ? 0.0f : fb(fr);
        pair = 0;
    } else {
        if (!sizep) {
            bflags = rd16(X, &body, 0x9c);
            bflags_have = 1;
            if (!(bflags & 0x40)) (void)shape_byte(X, &shape, &shape_flags, 1);
            second = -1.0f;
        } else {
            const float top = rdf(X, &size, 0x94);
            const float base = rdf(X, &size, 0x88);
            const float sum = top + base;
            const float s = (top >= 0.0f && base >= 0.0f) ? sum : -1.0f;
            bflags = rd16(X, &body, 0x9c);
            bflags_have = 1;
            if (bflags & 0x40) {
                second = (rrb == SENT) ? 0.0f : fb(rrb);
                metric2 = metric1;
            } else {
                if (shape_byte(X, &shape, &shape_flags, 1) & 0x80) {
                    metric2 = rd32(X, &size, 0x8c);
                    second = s;
                } else {
                    float rise = s - base;
                    if (rise < 0.0f) rise = 0.0f;
                    rise = rise + fb(rrb);
                    if (UNLIKELY(rise != rise)) {
                        uint32_t rx = sa_sub(bf(s), bf(base), X->fz);
                        if (sa_lt(rx, 0, X->fz)) rx = 0;
                        rx = sa_add(rx, rrb, X->fz);
                        rise = fb(rx);
                    }
                    second = (bf(rise) == SENT) ? 0.0f : rise;
                    metric2 = metric1;
                }
            }
        }
        const uint32_t fr = rd32(X, &body, 0x10);
        farv = (fr == SENT) ? 0.0f : fb(fr);
        pair = 1;
    }
    DECLINE_CHECK();

    /* 3.5 */
    if (!(reach >= 0.0f)) return 0;
    Ext ext;
    const uint8_t sw0 = shape_byte(X, &shape, &shape_flags, 0);
    ext_prepare(X, &ext, &body, sw0, &size, sizep, &bflags_have, &bflags);
    const float e1 = ext_eval(X, &ext, reach);
    if (!bflags_have) { bflags = rd16(X, &body, 0x9c); bflags_have = 1; }
    const uint8_t exempt = rd8(X, &self, 0xe9);
    DECLINE_CHECK();
    float t = nearv + e1;
    float bonus = 0.0f;
    if ((exempt & 1) && (bflags & 0x10)) {
        bonus = -250.0f;
    } else {
        if (!kind_have) { kind = rd64(X, &body, 0x88); kind_have = 1; }
        unsigned i = SPATIAL_WALK_BONUS_COUNT;
        for (unsigned j = SPATIAL_WALK_BONUS_COUNT; j-- > 0;) i = (SPATIAL_WALK_BONUS_KINDS[j] == kind) ? j : i;
        if (i < SPATIAL_WALK_BONUS_COUNT) bonus = fb(SPATIAL_WALK_BONUS_VALUES[i]);
        else if (bflags & 0x1000) bonus = (kind == SPATIAL_WALK_KIND_SEVENTY) ? 70.0f : 50.0f;
    }
    t = t + bonus;
    const uint8_t sbyte = shape_byte(X, &shape, &shape_flags, 1);
    float thr1 = (t < 0.0f) ? 0.0f : t;
    if (sbyte & 0x40) {
        const uint8_t ff = rd8(X, &oth, 0x763);
        if ((ff & 8) && thr1 < 160.0f) thr1 = 160.0f;
    }
    DECLINE_CHECK();

    /* 3.9's second threshold */
    Ref sec;
    sec.rec = &body; sec.off = 0x18; sec.w = 0; sec.needy = 0; sec.have = 0;
    float thr2 = 0.0f;
    if (pair) {
        const float e2 = ext_eval(X, &ext, second);
        float t2 = e2 + farv;
        t2 = t2 + bonus;
        thr2 = (t2 < 0.0f) ? 0.0f : t2;
        if (UNLIKELY(thr2 != thr2)) {
            uint32_t x = ext_eval_exact(X, &ext, bf(second));
            x = sa_add(x, bf(farv), X->fz);
            x = sa_add(x, bf(bonus), X->fz);
            if (sa_lt(x, 0, X->fz)) x = 0;
            thr2 = fb(x);
        }
        if (bf(thr2) == SENT) thr2 = 0.0f;
        DECLINE_CHECK();
        ref_init(&sec, &body, 0x18, img32(X, lib->metric_table + 4u * (metric2 < 12 ? metric2 : 0)));
    }

    /* 3.7 to 3.9: the slots */
    const uint32_t sw = rd32(X, &self, 0xb8);
    DECLINE_CHECK();
    const float thr1k = thr1 + 40.0f, thr2k = thr2 + 40.0f;
    const float thr1s0 = thr1 * thr1, thr1sk = thr1k * thr1k;
    const float thr2s0 = thr2 * thr2, thr2sk = thr2k * thr2k;
    static const uint8_t slots[6] = {0, 2, 3, 4, 5, 6};
    for (int j = 0; j < 6; j++) {
        const unsigned k = slots[j];
        const unsigned i = 2 * k + ((sw >> k) & 1);
        const uint64_t off = 0x10 + 12 * i;
        const uint32_t pxb = rd32(X, &self, off);
        if (pxb == SENT) continue;
        const float px = fb(pxb), py = rdf(X, &self, off + 4), pz = rdf(X, &self, off + 8);
        DECLINE_CHECK();
        const float ta = j ? thr1k : thr1, tas = j ? thr1sk : thr1s0;
        if (range(X, &pos, px, py, pz, ta, tas) && vert(X, &pos, py, up, down)) {
            DECLINE_CHECK();
            return 0;
        }
        if (pair) {
            const float tb = j ? thr2k : thr2, tbs = j ? thr2sk : thr2s0;
            if (range(X, &sec, px, py, pz, tb, tbs) && vert(X, &sec, py, up, down)) {
                DECLINE_CHECK();
                return 0;
            }
        }
        DECLINE_CHECK();
    }
    return 1;
}

/* ---------------------------------------------------------------------------------------------------------------- */
/* The straight walk (AVX2 and FMA3 builds)

   The stepwise walk follows the routine read by read. This one answers the same calls with few branches: each record
   is viewed once; the flag tests become selections; both references and all six slots are evaluated together. It
   views only spans the routine reads on the call (where a view is not needed on a path, a byte already read is
   viewed in its place), and gives up (-1) on anything it does not follow exactly: a span that cannot be supplied, a
   boundary-class product, a NaN whose bits it cannot tell. The stepwise walk then answers or declines the call.

   Guest memory is expected to be one flat mapping: a view's host address is checked against the last view's host
   minus guest offset, and the loads that follow use the expected address, so that they do not wait for the view.

   A record that straddles a page boundary is opened by the part its first fields are on. Its fields on that part
   are copied to a local shadow, the others left zero there, so that a field the path may not need can still be
   loaded; the other part is viewed when the routine reads a field on it (NEED), and the record is read in guest
   memory from then on. */

#if defined(__AVX2__) && defined(__FMA__)
#define HAVE_STRAIGHT 1

INLINE uint8_t ld8(const uint8_t *p) { return *p; }
INLINE uint16_t ld16(const uint8_t *p) { uint16_t v; memcpy(&v, p, 2); return v; }
INLINE uint32_t ld32(const uint8_t *p) { uint32_t v; memcpy(&v, p, 4); return v; }
INLINE uint64_t ld64(const uint8_t *p) { uint64_t v; memcpy(&v, p, 8); return v; }
INLINE __m128 ld1(const uint8_t *p) { return _mm_load_ss((const float *)(const void *)p); }
INLINE __m128 ld3(const uint8_t *p) { return _mm_loadu_ps((const float *)(const void *)p); } /* and 4 bytes more */

#define GIVE_UP return -1 /* the stepwise walk takes the call */

/* A condition that varies from call to call: kept as one branch, or as a selection. */
#if defined(__clang__)
#define VARIES(x) __builtin_unpredictable(x)
#else
#define VARIES(x) (x)
#endif

/* The spans of fields the routine may read after a record opens, one need bit each (bit i: from SPAN_FROM[i] up to
   SPAN_TO[i]). */
enum {
    S_EXEMPT = 1 << 0, S_WORD = 1 << 1, S_POINTS0 = 1 << 2, S_POINTS1 = 1 << 3,
    O_X = 1 << 4, O_Y = 1 << 5, O_Z = 1 << 6, O_POS = O_X | O_Y | O_Z, O_FLOOR = 1 << 7,
    B_FAR = 1 << 8, B_SECOND = 1 << 9, B_XY = 1 << 10, B_Z = 1 << 11, B_KIND = 1 << 12, B_REGION = 1 << 13,
    B_FLAGS = 1 << 14,
    H_HEIGHT = 1 << 15, H_WORD = 1 << 16, H_BYTE = 1 << 17, H_ROW = 1 << 18,
    Z_MODE = 1 << 19, Z_SUM = 1 << 20, Z_ALT = 1 << 21,
    G_HEADER = 1 << 22, G_FORMAT = 1 << 23, G_WIDTH = 1 << 24,
    W_MATRIX = 1 << 25
};
static const uint16_t SPAN_FROM[26 + 7] = {0xe9, 0xb8, 0x10, 0x1c,                    /* S: the walker */
                                           0x31c, 0x320, 0x324, 0x763,                /* O: the other actor */
                                           0x10, 0x18, 0x48, 0x50, 0x88, 0x98, 0x9c,  /* B: the body */
                                           0x00, 0xbc, 0xbd, 0xd0,                    /* H: the shape */
                                           0x80, 0x88, 0x8c,                          /* Z: the size record */
                                           0x50, 0x5c, 0x60,                          /* G: the grid record */
                                           0x20};                                     /* W: the region row */
static const uint16_t SPAN_TO[26 + 7] = {0xea, 0xbc, 0xbc, 0xbc,
                                         0x320, 0x324, 0x328, 0x764,
                                         0x14, 0x24, 0x50, 0x54, 0x90, 0x9c, 0x9e,
                                         0x08, 0xbd, 0xbe, 0xd4,
                                         0x84, 0x98, 0x90,
                                         0x5c, 0x5d, 0x64,
                                         0x50};

/* A record in parts: one part in view at g + delta, the other, [lo, hi), not yet. */
typedef struct Part {
    uint64_t g;
    uintptr_t delta;  /* host minus guest of the part in view */
    uint32_t miss;    /* the need bits of the spans that reach into the part out of view */
    uint16_t lo, hi;  /* the part out of view (empty when both are read at once) */
} Part;

/* Views the part (or both) of the record at g, bytes [lo, hi), that the fields the routine reads first, [a, b),
   are on. Returns the host address of record offset 0, or NULL when the span cannot be supplied. */
INLINE const uint8_t *part_first(SpatialView view, Part *c, uint64_t g, unsigned lo, unsigned hi, unsigned a,
                                 unsigned b)
{
    const unsigned s = lo + (PAGE - (unsigned)((g + lo) & (PAGE - 1)));
    const unsigned m = (a < s ? 1u : 0u) | (b > s ? 2u : 0u);
    const unsigned vlo = (m & 1) ? lo : s, vhi = (m & 2) ? hi : s;
    const uint64_t at = g + vlo;
    const uint8_t *p = (const uint8_t *)view(at, vhi - vlo);
    c->g = g;
    c->delta = (uintptr_t)p - (uintptr_t)at;
    c->miss = 0;
    c->lo = (uint16_t)(m == 3 ? 0 : (m & 1) ? s : lo);
    c->hi = (uint16_t)(m == 3 ? 0 : (m & 1) ? hi : s);
    return p ? p - vlo : NULL;
}

/* The routine reads a field on the part out of view: views it. Returns the host address of record offset 0 when
   the part lies beside the first in host memory (the record is then whole there), else NULL. */
static NOINLINE const uint8_t *part_more(SpatialView view, const Part *c)
{
    const uint64_t at = c->g + c->lo;
    const uint8_t *p = (const uint8_t *)view(at, (uint64_t)c->hi - c->lo);
    if (!p || (uintptr_t)p != (uintptr_t)at + c->delta) return NULL;
    return (const uint8_t *)((uintptr_t)c->g + c->delta);
}

/* The need bits of a record's spans (`count` of them, at most 8, from bit `first`) that reach out of view. (The
   tables are padded for the eight lanes.) */
INLINE uint32_t part_bits(const Part *c, unsigned first, unsigned count)
{
    const __m128i from = _mm_loadu_si128((const __m128i *)(const void *)(SPAN_FROM + first));
    const __m128i to = _mm_loadu_si128((const __m128i *)(const void *)(SPAN_TO + first));
    const __m128i out = _mm_and_si128(_mm_cmpgt_epi16(_mm_set1_epi16((short)c->hi), from),
                                      _mm_cmpgt_epi16(to, _mm_set1_epi16((short)c->lo)));
    return ((uint32_t)_mm_movemask_epi8(_mm_packs_epi16(out, out)) & ((1u << count) - 1)) << first;
}

/* The walker's fields are read only where the routine reads them: it needs no shadow. */
static NOINLINE const uint8_t *self_open(SpatialView view, Part *c, uint64_t g)
{
    const uint8_t *real = part_first(view, c, g, 0x10, 0xea, 0xe8, 0xe9);
    if (real) c->miss = part_bits(c, 0, 4);
    return real;
}

/* The other records open into a shadow, indexed by record offset: the fields on the part in view, the others
   zero, so that a field the path may not need can still be loaded. When the other part comes into view the record
   is read in guest memory from then on (a field is still used from one read only: RE_* below). In a record's list
   F is a field of n bytes, F3 three floats loaded together (kept as 16 bytes), Z padding that a 16-byte load
   covers. */
static const uint8_t ZEROS[16] = {0};
#define OUT_OF_VIEW(off, n) ((off) < c->hi && (off) + (n) > c->lo)
#define FIRST_FIELD(off, n) memcpy(shadow + (off), OUT_OF_VIEW(off, n) ? ZEROS : real + (off), n);
#define FIRST_ZERO(off, n) memset(shadow + (off), 0, n);
INLINE __m128i three(const uint8_t *p)
{
    return _mm_insert_epi32(_mm_loadl_epi64((const __m128i *)(const void *)p), (int)ld32(p + 8), 2);
}
#define FIRST_FIELD3(off)                                                                                            \
    _mm_storeu_si128((__m128i *)(void *)(shadow + (off)), three(OUT_OF_VIEW(off, 12) ? ZEROS : real + (off)));
#define PART_RECORD(name, lo_, hi_, a_, first, count, FIELDS)                                                        \
    static NOINLINE const uint8_t *name##_open(SpatialView view, Part *c, uint64_t g, uint8_t *shadow, unsigned b)   \
    {                                                                                                                \
        const uint8_t *real = part_first(view, c, g, lo_, hi_, a_, b);                                               \
        if (!real || c->lo == c->hi) return real;                                                                    \
        FIELDS(FIRST_FIELD, FIRST_FIELD3, FIRST_ZERO)                                                                \
        c->miss = part_bits(c, first, count);                                                                        \
        return shadow;                                                                                               \
    }
#define OTH_FIELDS(F, F3, Z) F(0x31c, 4) F(0x320, 4) F(0x324, 4) Z(0x328, 4) F(0x3d8, 8) F(0x6a5, 1) F(0x763, 1)
#define BODY_FIELDS(F, F3, Z)                                                                                        \
    F(0x10, 4) F3(0x18) F(0x48, 4) F(0x4c, 4) F(0x50, 4) Z(0x54, 4) F(0x58, 8) F(0x88, 8) F(0x98, 4) F(0x9c, 2)
#define SHAPE_FIELDS(F, F3, Z) F(0x00, 8) F(0xbc, 1) F(0xbd, 1) F(0xc8, 8) F(0xd0, 4)
#define SIZE_FIELDS(F, F3, Z) F(0x80, 4) F(0x88, 4) F(0x8c, 4) F(0x94, 4) F(0xa4, 4) F(0xa8, 4) F(0xac, 4)
#define GRID_FIELDS(F, F3, Z) F(0x50, 8) F(0x58, 4) F(0x5c, 1) F(0x60, 4) F(0x68, 8) F(0x70, 8)
#define RGN_FIELDS(F, F3, Z) F(0x20, 16) F(0x30, 16) F(0x40, 16) F(0x50, 4)
PART_RECORD(oth, 0x31c, 0x764, 0x3d8, 4, 4, OTH_FIELDS)
PART_RECORD(body, 0x10, 0x9e, 0x58, 8, 7, BODY_FIELDS)
PART_RECORD(shape, 0x00, 0xd4, 0xc8, 15, 4, SHAPE_FIELDS)
PART_RECORD(size, 0x80, 0xb0, 0xa4, 19, 3, SIZE_FIELDS)
PART_RECORD(grid, 0x50, 0x78, 0x68, 22, 3, GRID_FIELDS)
PART_RECORD(rgn, 0x20, 0x54, 0x50, 25, 1, RGN_FIELDS)

/* A field of n bytes (2 to 8) across a page boundary, by its two pieces. 0: cannot be supplied. */
static NOINLINE int field_across(SpatialView view, uint64_t at, unsigned n, uint64_t *value)
{
    const unsigned k = PAGE - (unsigned)(at & (PAGE - 1));
    uint64_t v = 0;
    const uint8_t *p = (const uint8_t *)view(at, k);
    if (!p) return 0;
    copy_n((uint8_t *)&v, p, k);
    p = (const uint8_t *)view(at + k, n - k);
    if (!p) return 0;
    copy_n((uint8_t *)&v + k, p, n - k);
    *value = v;
    return 1;
}

/* The second reach by way of the rise (3.4) when the native rise is a NaN: with the Arm's NaN rules. */
static NOINLINE uint32_t rise_exact(uint32_t s, uint32_t base, uint32_t raw_reach, int fz)
{
    uint32_t r = sa_sub(s, base, fz);
    if (sa_lt(r, 0, fz)) r = 0;
    r = sa_add(r, raw_reach, fz);
    return r == SENT ? 0 : r;
}

static NOINLINE uintptr_t rebase(uintptr_t p, uint64_t at) { return p - (uintptr_t)at; }

/* The boundary class in the given rows of the region matrix (bit r: row r is computed). */
static NOINLINE int region_class(__m128 r0, __m128 r1, __m128 r2, __m128 v, unsigned rows)
{
    float m[12], p[4];
    _mm_storeu_ps(m, r0);
    _mm_storeu_ps(m + 4, r1);
    _mm_storeu_ps(m + 8, r2);
    _mm_storeu_ps(p, v);
    for (unsigned r = 0; r < 3; r++) {
        if (!((rows >> r) & 1)) continue;
        const float *k = m + 4 * r;
        if (cls_fma(k[3], k[0], p[0])) return 1;
        const float a = fused(k[3], k[0], p[0], 1);
        if (cls_fma(a, k[1], p[1])) return 1;
        const float b = fused(a, k[1], p[1], 1);
        if (cls_fma(b, k[2], p[2])) return 1;
    }
    return 0;
}
static NOINLINE int mul_class(uint32_t a, uint32_t b) { return cls_mul(fb(a), fb(b)); }

INLINE unsigned kinds4(const uint64_t *l, __m256i k)
{
    return (unsigned)_mm256_movemask_pd(
        _mm256_castsi256_pd(_mm256_cmpeq_epi64(_mm256_loadu_si256((const __m256i *)(const void *)l), k)));
}

/* The value, with what the compiler knows of it forgotten: a mask made from a flag then stays an AND, where the
   compiler would branch on the flag (the flags here vary from call to call). */
INLINE uint32_t veiled(uint32_t x)
{
    __asm__("" : "+r"(x));
    return x;
}

#define lane(v, i) _mm_shuffle_ps(v, v, (i) * 0x55)
#define wide(v, i) _mm256_broadcastss_ps(lane(v, i))
INLINE __m128 mask1(unsigned c) { return _mm_castsi128_ps(_mm_cvtsi32_si128(-(int)(c != 0))); }
INLINE uint32_t bits1(__m128 v) { return (uint32_t)_mm_cvtsi128_si32(_mm_castps_si128(v)); }

/* Under flush-to-zero a product or fused step in the boundary class comes out as a zero or as the smallest normal:
   the lanes of v that are one of the two. */
INLINE unsigned tiny(__m128 v)
{
    const __m128i mag = _mm_and_si128(_mm_castps_si128(v), _mm_set1_epi32(0x7fffffff));
    return (unsigned)_mm_movemask_ps(_mm_castsi128_ps(_mm_cmpgt_epi32(_mm_set1_epi32(0x00800001), mag)));
}

/* The region flags' deciding bit (4.3): the key holds bits 11, 12, 13, 0, 1, 2, 3 of the flags in its bits 0 to 6;
   they are tested in the order 11, 12, 13, 1, 2, 0, 3. The entry is the key bit that decides, 7 when none is set. */
#define RF1(k)                                                                                                       \
    (uint8_t)(((k) & 1) ? 0 : ((k) & 2) ? 1 : ((k) & 4) ? 2 : ((k) & 16) ? 4 : ((k) & 32) ? 5 : ((k) & 8) ? 3 :      \
              ((k) & 64) ? 6 : 7)
#define RF4(k) RF1(k), RF1((k) + 1), RF1((k) + 2), RF1((k) + 3)
#define RF16(k) RF4(k), RF4((k) + 4), RF4((k) + 8), RF4((k) + 12)
#define RF64(k) RF16(k), RF16((k) + 16), RF16((k) + 32), RF16((k) + 48)
static const uint8_t REGION_FIRST[128] = {RF64(0), RF64(64)};

/* The metric words of 4.1 as selections: {the y difference counts, dist is compared with thr (else thr * thr), dist
   is the largest (else the sum)}. With the y difference zeroed, the three-term forms give the two-term ones. */
static const uint8_t METRIC_ROW[22] = {[1] = 1, [10] = 2, [11] = 3, [20] = 4, [21] = 5};
static const int32_t METRIC_SEL[6][4] = {{-1, 0, 0, 0}, {0, 0, 0, 0}, {-1, -1, 0, 0}, {0, -1, 0, 0}, {-1, -1, -1, 0},
                                         {0, -1, -1, 0}};

/* range() for the eight lanes: tv is the threshold of each lane. */
INLINE __m256 hits(__m256 X, __m256 Y, __m256 Z, __m128 ref, uint32_t w, __m256 tv)
{
    const int32_t *sel = METRIC_SEL[METRIC_ROW[w < 22 ? w : 0]];
    const __m256 ysel = _mm256_castsi256_ps(_mm256_set1_epi32(sel[0]));
    const __m256 lin = _mm256_castsi256_ps(_mm256_set1_epi32(sel[1]));
    const __m256 big = _mm256_castsi256_ps(_mm256_set1_epi32(sel[2]));
    const __m256 absm = _mm256_castsi256_ps(_mm256_set1_epi32(0x7fffffff));
    const __m256 dx = _mm256_sub_ps(X, wide(ref, 0));
    const __m256 dy = _mm256_and_ps(_mm256_sub_ps(Y, wide(ref, 1)), ysel);
    const __m256 dz = _mm256_sub_ps(Z, wide(ref, 2));
    const __m256 sq = _mm256_fmadd_ps(dz, dz, _mm256_fmadd_ps(dy, dy, _mm256_mul_ps(dx, dx)));
    const __m256 ax = _mm256_and_ps(dx, absm), ay = _mm256_and_ps(dy, absm), az = _mm256_and_ps(dz, absm);
    const __m256 sum = _mm256_add_ps(_mm256_add_ps(ay, ax), az);
    /* MAXPS gives its second operand unless the first is greater: largest() of 4.1. */
    const __m256 top = _mm256_max_ps(_mm256_max_ps(ax, ay), az);
    const __m256 d = _mm256_blendv_ps(sq, _mm256_blendv_ps(sum, top, big), lin);
    const __m256 t = _mm256_blendv_ps(_mm256_mul_ps(tv, tv), tv, lin);
    return _mm256_cmp_ps(d, t, _CMP_LE_OQ);
}

/* The extent's forms by `extent mode` (4.2): the cap, then whether it uses the length, multiplies, adds, or is
   the sum form. Mode 8 keeps the scale. */
static const struct ExtRow {
    float cap;
    int32_t len, mul, add, sum;
} EXT_ROW[9] = {{100.0f, 0, -1, 0, 0}, {10.0f, 0, -1, 0, 0}, {2.0f, 0, -1, 0, 0},
                {INFINITY, 0, -1, 0, 0}, {INFINITY, -1, -1, 0, 0}, {INFINITY, 0, 0, -1, 0},
                {INFINITY, -1, 0, -1, 0}, {INFINITY, 0, 0, 0, -1}, {INFINITY, 0, 0, 0, 0}};

static const uint8_t NO_SIZE[0xb0] = {[0xa6] = 0x80, [0xa7] = 0xbf}; /* radius -1.0: no reach */

/* One view; `ptr` is its host address, expected where the last view put guest memory. */
#define VIEW_AT(ptr, at_, n_)                                                                                        \
    do {                                                                                                             \
        const uint64_t at__ = (at_);                                                                                 \
        const uintptr_t guess__ = (uintptr_t)at__ + delta;                                                           \
        const uintptr_t p__ = (uintptr_t)view(at__, (n_));                                                           \
        if (UNLIKELY(p__ != guess__ || !p__)) {                                                                      \
            if (!p__) GIVE_UP;                                                                                       \
            delta = rebase(p__, at__);                                                                               \
        }                                                                                                            \
        (ptr) = (const uint8_t *)((uintptr_t)at__ + delta);                                                          \
    } while (0)

/* Opens a record: in one view when it lies on one page, else by parts (name_open): the fields the routine reads
   first end at offset b. */
#define OPEN(name, g_, lo, hi, b)                                                                                    \
    do {                                                                                                             \
        const uint64_t g__ = (g_);                                                                                   \
        if (LIKELY(((g__ + (lo)) & (PAGE - 1)) <= PAGE - ((hi) - (lo)))) {                                           \
            VIEW_AT(name, g__ + (lo), (hi) - (lo));                                                                  \
            (name) -= (lo);                                                                                          \
        } else {                                                                                                     \
            (name) = name##_open(view, &c##name, g__, sh_##name, b);                                                 \
            if (!(name)) GIVE_UP;                                                                                    \
            miss |= c##name.miss;                                                                                    \
        }                                                                                                            \
    } while (0)

/* The routine reads the span of this need bit on this path: when it reaches into the part out of view, bring that
   part in. The record is whole in guest memory then; AGAIN loads the fields that were loaded before and were out of
   view (`was`: the need bits before). */
#define NEED_IF(cond, bit, name, AGAIN)                                                                              \
    do {                                                                                                             \
        if (UNLIKELY(miss & (bit)) && (cond)) {                                                                      \
            const uint32_t was = miss;                                                                               \
            (name) = part_more(view, &c##name);                                                                      \
            if (!(name)) GIVE_UP;                                                                                    \
            miss &= ~c##name.miss;                                                                                   \
            (void)was;                                                                                               \
            AGAIN;                                                                                                   \
        }                                                                                                            \
    } while (0)
#define NEED(bit, name, AGAIN) NEED_IF(1, bit, name, AGAIN)

/* 0 or 1: the routine's answer; -1: not followed here. */
INLINE int walk_straight(const SpatialWalkCall *call)
{
    const SpatialView view = call->view;
    const SpatialWalkLibrary *const lib = call->library;
    const uintptr_t imgb = (uintptr_t)call->image - (uintptr_t)call->image_base;
#define IMG(a) ((const uint8_t *)(imgb + (uintptr_t)(a)))
    const int fz = call->fz != 0;
    const uint32_t fzm = veiled(0u - (uint32_t)fz); /* all ones under flush-to-zero */
    static const uint8_t zero8[8] = {0};
    uint32_t miss = 0; /* need bits of the records in parts */
    Part cself, coth, cbody, cshape, csize, cgrid, crgn;
    uint8_t oth_bytes[0x764 - 0x31c], sh_body[0x9e], sh_shape[0xd4], sh_size[0xb0], sh_grid[0x78], sh_rgn[0x54];
    uint8_t *const sh_oth = (uint8_t *)((uintptr_t)oth_bytes - 0x31c);
    uintptr_t delta;
    const uint8_t *self, *oth, *body, *shape, *size;
    const __m128 zero = _mm_setzero_ps();

    /* 3.0 */
    {
        const uint64_t g = call->self, at = g + 0x10;
        if (LIKELY((at & (PAGE - 1)) <= PAGE - 0xda)) {
            const uint8_t *p = (const uint8_t *)view(at, 0xda);
            if (UNLIKELY(!p)) GIVE_UP;
            delta = (uintptr_t)p - (uintptr_t)at;
            self = p - 0x10;
        } else {
            self = self_open(view, &cself, g);
            if (!self) GIVE_UP;
            miss = cself.miss;
            delta = cself.delta;
        }
    }
    if (ld8(self + 0xe8) & 1) return 0;
    const uint64_t spare = call->self + 0xe8; /* a byte the routine has read: stands in for a view not needed */

    /* 3.1: the records. A field used at more than one step is loaded once (RE_*: again when its part comes). */
    OPEN(oth, call->other, 0x31c, 0x764, 0x6a6); /* the body pointer and `quiet` */
    const uint64_t bodyp = ld64(oth + 0x3d8);
    const uint8_t quiet = ld8(oth + 0x6a5);
    __m128 vpos = ld3(oth + 0x31c);
#define RE_OTH()                                                                                                     \
    (vpos = _mm_blendv_ps(vpos, ld3(oth + 0x31c),                                                                    \
                          _mm_castsi128_ps(_mm_setr_epi32((was & O_X) ? -1 : 0, (was & O_Y) ? -1 : 0,                \
                                                          (was & O_Z) ? -1 : 0, 0))))
    /* The shape pointer, and `region off` (3.1) unless `quiet` skips it */
    OPEN(body, bodyp, 0x10, 0x9e, (quiet & 0x10) ? 0x60 : 0x9c);
    const uint64_t shapep = ld64(body + 0x58);
    uint64_t kind = ld64(body + 0x88);
    uint16_t bflags = ld16(body + 0x9c);
#define RE_BODY()                                                                                                    \
    (kind = (was & B_KIND) ? ld64(body + 0x88) : kind, bflags = (was & B_FLAGS) ? ld16(body + 0x9c) : bflags)
    OPEN(shape, shapep, 0x00, 0xd4, 0xd0);
    const uint64_t sizep = ld64(shape + 0xc8);
    uint8_t sw0 = ld8(shape + 0xbc), sb1 = ld8(shape + 0xbd);
#define RE_SHAPE() (sw0 = (was & H_WORD) ? ld8(shape + 0xbc) : sw0, sb1 = (was & H_BYTE) ? ld8(shape + 0xbd) : sb1)
    if (LIKELY(sizep != 0)) OPEN(size, sizep, 0x80, 0xb0, 0xb0);
    else size = NO_SIZE;
    const uint32_t rrb = ld32(size + 0xa8), metric1 = ld32(size + 0xac);
    const __m128 vradius = ld1(size + 0xa4);
    const __m128 vrr = _mm_castsi128_ps(_mm_cvtsi32_si128((int)rrb));
    const __m128 reach_ok = _mm_and_ps(_mm_cmpge_ss(vradius, zero), _mm_cmpge_ss(vrr, zero));
    const __m128 vreach = _mm_blendv_ps(_mm_set_ss(-1.0f), _mm_add_ss(vradius, vrr), reach_ok);

    /* 3.1: the region test */
    {
        const unsigned g1 = !(quiet & 0x10);
        NEED_IF(g1, B_REGION, body, RE_BODY());
        const unsigned g2 = g1 & !(ld32(body + 0x98) & (1u << 22));
        NEED_IF(g2, H_WORD, shape, RE_SHAPE());
        const uint64_t set = ld64(IMG(lib->region_cell));
        if (VARIES((g2 & !(sw0 & 8) & (set != 0)) != 0)) {
            NEED(B_KIND, body, RE_BODY());
            const uint8_t *pn, *rgn;
            VIEW_AT(pn, set + 0xa0, 1);
            OPEN(rgn, set + 64u * (uint64_t)ld8(pn), 0x20, 0x54, 0x54);
            const uint32_t F = ld32(rgn + 0x50);
            const __m256i kv = _mm256_set1_epi64x((long long)kind);
            const unsigned in_a = kinds4(SPATIAL_WALK_KINDS_A, kv) | kinds4(SPATIAL_WALK_KINDS_A + 4, kv) |
                                  (kind == SPATIAL_WALK_KINDS_A[8]);
            const unsigned in_b = kinds4(SPATIAL_WALK_KINDS_B, kv) | (kind == SPATIAL_WALK_KINDS_B[4]);
            const unsigned listed = (((F >> 21) & (in_a != 0)) | ((F >> 22) & (in_b != 0))) & 1;
            const unsigned first = REGION_FIRST[((F >> 11) & 7) | ((F & 0xf) << 3)];
            if (UNLIKELY(miss & (W_MATRIX | O_POS)) && !listed && first != 7) {
                /* Every test reads m0 (a row in parts has it out of view) and v.y; the matrix reads all of v. */
                NEED(W_MATRIX, rgn, (void)0);
                NEED(first < 3 ? O_Y : O_POS, oth, RE_OTH());
            }
            const __m128 r0 = ld3(rgn + 0x20), r1 = ld3(rgn + 0x30), r2 = ld3(rgn + 0x40);
            /* The planes */
            const float vy = _mm_cvtss_f32(lane(vpos, 1));
            const float m0 = _mm_cvtss_f32(r0), m1 = _mm_cvtss_f32(lane(r0, 1));
            const unsigned lt = vy < m0, gt = vy > m0;
            NEED_IF(!listed && first == 2 && lt, O_Z, oth, RE_OTH()); /* bit 13 goes on to v.z */
            const unsigned lt2 = lt & (_mm_cvtss_f32(lane(vpos, 2)) < m1);
            /* The matrix: the three rows in lanes 0 to 2, step by step */
            const __m128 t0 = _mm_unpacklo_ps(r0, r1), t1 = _mm_unpackhi_ps(r0, r1);
            const __m128 t2 = _mm_unpacklo_ps(r2, zero), t3 = _mm_unpackhi_ps(r2, zero);
            const __m128 c0 = _mm_movelh_ps(t0, t2), c1 = _mm_movehl_ps(t2, t0);
            const __m128 c2 = _mm_movelh_ps(t1, t3), c3 = _mm_movehl_ps(t3, t1);
            const __m128 s1 = _mm_fmadd_ps(c0, lane(vpos, 0), c3);
            const __m128 s2 = _mm_fmadd_ps(c1, lane(vpos, 1), s1);
            const __m128 s3 = _mm_fmadd_ps(c2, lane(vpos, 2), s2);
            const __m128 cc = lane(s3, 2);
            const float q = _mm_cvtss_f32(_mm_fmadd_ss(cc, cc, _mm_mul_ss(s3, s3)));
            const float b = _mm_cvtss_f32(lane(s3, 1));
            const unsigned qlt = q < 1.0f;
            const unsigned cyl = qlt & (b > 0.0f) & (b < 1.0f);
            const unsigned box = (_mm_movemask_ps(_mm_cmple_ps(
                                      _mm_and_ps(s3, _mm_castsi128_ps(_mm_set1_epi32(0x7fffffff))),
                                      _mm_set1_ps(0.5f))) & 7) == 7;
            /* The answer by deciding bit: 11, 12, 13, then outside the box, outside the cylinder, inside it,
               inside the box, none. */
            const unsigned by_bit =
                lt | (gt << 1) | (lt2 << 2) | ((box ^ 1) << 3) | ((cyl ^ 1) << 4) | (cyl << 5) | (box << 6);
            /* The rows the routine computes: both ends of the cylinder's, its middle only inside the circle */
            const unsigned rows = ((first - 4) < 2 ? (5u | (qlt << 1)) : 7u) & -(unsigned)((first - 3) < 4);
            const unsigned near_class = (tiny(s1) | tiny(s2) | tiny(s3)) & veiled(rows & (listed - 1)) & fzm;
            if (UNLIKELY(near_class) && region_class(r0, r1, r2, vpos, rows)) GIVE_UP;
            if (((by_bit >> first) | listed) & 1) return 1;
        }
    }

    /* 3.2: the height margins, (up, down) in lanes 0 and 1 */
    __m128 ud;
    {
        NEED(H_HEIGHT, shape, RE_SHAPE());
        const uint64_t hp = ld64(shape);
        const unsigned has = hp != 0;
        const uint64_t ha = has ? hp + 0x64 : spare;
        uint32_t hb;
        if (UNLIKELY(has & ((ha & (PAGE - 1)) > PAGE - 4))) {
            uint64_t v;
            if (!field_across(view, ha, 4, &v)) GIVE_UP;
            hb = (uint32_t)v;
        } else {
            const uint8_t *ph = (const uint8_t *)view(ha, has ? 4 : 1);
            if (UNLIKELY(!ph)) GIVE_UP;
            hb = ld32(has ? ph : zero8);
        }
        NEED_IF(has, H_WORD, shape, RE_SHAPE());
        NEED_IF(has && !(sw0 & 0x80), H_BYTE, shape, RE_SHAPE());
        const uint64_t sa = ld32(IMG(lib->scale_a)), sb = ld32(IMG(lib->scale_b));
        /* u = h fu and d = h fd: the scales one way round or the other, or 1 (h itself, +0 with no record) */
        const unsigned b7 = has & (sw0 >> 7), b8 = has & sb1 & (b7 ^ 1);
        uint64_t f = 0x3f8000003f800000ull;
        f = b7 ? (sa | (sb << 32)) : f;
        f = b8 ? (sb | (sa << 32)) : f;
        const __m128 v = _mm_mul_ps(_mm_castsi128_ps(_mm_set1_epi32((int)hb)),
                                    _mm_castsi128_ps(_mm_cvtsi64_si128((long long)f)));
        if (UNLIKELY(tiny(v) & veiled(3 & (0u - (b7 | b8))) & fzm) &&
            (mul_class(hb, (uint32_t)sa) || mul_class(hb, (uint32_t)sb)))
            GIVE_UP;
        ud = _mm_blendv_ps(v, _mm_add_ps(v, _mm_set1_ps(5.0f)), _mm_cmpgt_ps(v, zero));
    }

    /* 3.3: the marked cell */
    unsigned marked = 0;
    {
        const uint64_t ca = ld64(IMG(lib->origin_cell)) + 0xcc;
        uint32_t column;
        if (UNLIKELY((ca & (PAGE - 1)) > PAGE - 4)) {
            uint64_t v;
            if (!field_across(view, ca, 4, &v)) GIVE_UP;
            column = (uint32_t)v;
        } else {
            const uint8_t *pc = (const uint8_t *)view(ca, 4);
            if (UNLIKELY(!pc)) GIVE_UP;
            column = ld32(pc);
        }
        NEED(H_ROW, shape, RE_SHAPE());
        const uint32_t row = ld32(shape + 0xd0);
        if (!((row | column) & 0x80000000u)) {
            const uint64_t wa = ld64(IMG(lib->world_cell)) + 0x40;
            const uint8_t *grid, *pb;
            uint64_t gridp;
            if (UNLIKELY((wa & (PAGE - 1)) > PAGE - 8)) {
                if (!field_across(view, wa, 8, &gridp)) GIVE_UP;
            } else {
                const uint8_t *pw;
                VIEW_AT(pw, wa, 8);
                gridp = ld64(pw);
            }
            OPEN(grid, gridp, 0x50, 0x78, 0x78); /* the marker and the bitmap pointer */
            const uint64_t marker = ld64(grid + 0x68);
            NEED_IF(marker != 0, G_WIDTH, grid, (void)0);
            NEED_IF(marker == 0, G_FORMAT, grid, (void)0);
            const uint8_t f = ld8(grid + 0x5c);
            const unsigned in_header =
                ((unsigned)(f - 0x20) < 0x20) | (f == 0xc0) | (f == 0xc1) | (f == 0xc4) | (f == 0xc8);
            const unsigned hdr_read = (marker == 0) & in_header;
            NEED_IF(hdr_read, G_HEADER, grid, (void)0);
            const uint64_t hdr = ld64(grid + 0x50);
            const uint64_t ho = ld32(grid + 0x58);
            const uint32_t stored = ld32(grid + 0x60);
            const uint8_t *pword, *pmagic;
            if (UNLIKELY(hdr_read & ((hdr & (PAGE - 1)) + ho + 4 > PAGE))) {
                /* The word and the magic are on different pages. */
                if (((hdr + ho) & (PAGE - 1)) > PAGE - 4 || (hdr & (PAGE - 1)) > PAGE - 2) GIVE_UP;
                pword = (const uint8_t *)view(hdr + ho, 4);
                if (!pword) GIVE_UP;
                pmagic = (const uint8_t *)view(hdr, 2);
                if (!pmagic) GIVE_UP;
            } else {
                const uint8_t *p = (const uint8_t *)view(hdr_read ? hdr : spare, hdr_read ? ho + 4 : 1);
                if (UNLIKELY(!p)) GIVE_UP;
                pword = hdr_read ? p + ho : zero8;
                pmagic = hdr_read ? p : zero8;
            }
            const uint32_t word = ld32(pword);
            const uint32_t in_word = (ld16(pmagic) == 0x5942) ? (__builtin_bswap32(word) & 0xffffffu) : (word >> 8);
            const uint32_t width = marker ? stored : in_word; /* 0 when no header is read */
            const int32_t index = (int32_t)(width * row + column);
            const uint64_t bp = ld64(grid + 0x70);
            VIEW_AT(pb, bp + (uint64_t)(int64_t)(index / 8), 1);
            const unsigned bit = (unsigned)index & 7;
            marked = ((index >= 0) | (bit == 0)) & ((unsigned)(ld8(pb) >> bit) & 1);
        }
    }
    const unsigned pair = marked ^ 1;

    /* 3.4: the reads */
    NEED(B_FAR, body, RE_BODY());
    NEED_IF(pair, B_FLAGS, body, RE_BODY());
    const unsigned keep = (bflags >> 6) & 1;
    NEED_IF(pair & (keep ^ 1), H_BYTE, shape, RE_SHAPE());
    const unsigned other_word = (keep ^ 1) & (sb1 >> 7);
    NEED_IF(pair, Z_SUM, size, (void)0);
    NEED_IF(pair & other_word, Z_ALT, size, (void)0);

    /* 3.5 */
    if (!(_mm_movemask_ps(reach_ok) & 1)) return 0;
    NEED(H_WORD | H_BYTE, shape, RE_SHAPE());
    NEED(B_FLAGS, body, RE_BODY());
    const unsigned bform = (bflags >> 1) & 7;
    const unsigned by_size = ((sw0 & 1u) ^ 1) | (bform > 1);
    NEED_IF(by_size, Z_MODE, size, (void)0);
    const uint32_t mode = ld32(size + 0x80);
    const unsigned form = by_size ? (mode < 9 ? mode : 3) : 5 + bform;
    NEED_IF(form != 8, form == 7 ? B_XY : B_XY | B_Z, body, RE_BODY());
    NEED(S_EXEMPT, self, (void)0);
    const unsigned fixed = ld8(self + 0xe9) & (bflags >> 4) & 1;
    NEED_IF(!fixed, B_KIND, body, RE_BODY());
    NEED_IF(sb1 & 0x40, O_FLOOR, oth, RE_OTH());
    const unsigned floor160 = (sb1 >> 6) & (ld8(oth + 0x763) >> 3) & 1;

    /* The second reach (3.4) */
    const __m128 vbase = ld1(size + 0x88), vtop = ld1(size + 0x94);
    const __m128 s = _mm_blendv_ps(_mm_set_ss(-1.0f), _mm_add_ss(vtop, vbase),
                                   _mm_and_ps(_mm_cmpge_ss(vtop, zero), _mm_cmpge_ss(vbase, zero)));
    __m128 rise = _mm_add_ss(_mm_max_ss(zero, _mm_sub_ss(s, vbase)), vrr);
    if (UNLIKELY(_mm_movemask_ps(_mm_cmpunord_ps(rise, rise)) & 1)) /* the sentinel or not by its bits */
        rise = _mm_castsi128_ps(_mm_cvtsi32_si128((int)rise_exact(bits1(s), bits1(vbase), rrb, fz)));
    const __m128 kept = _mm_castsi128_ps(_mm_cvtsi32_si128((int)(rrb == SENT ? 0 : rrb)));
    const __m128 second = _mm_blendv_ps(_mm_blendv_ps(rise, s, mask1(other_word)), kept, mask1(keep));
    const uint32_t alt_metric = ld32(size + 0x8c);
    const uint32_t metric2 = VARIES(other_word != 0) ? alt_metric : metric1;
    const uint32_t fr = ld32(body + 0x10);
    const uint32_t frb = (fr == SENT) ? 0 : fr;
    const __m128 near_far = _mm_castsi128_ps(_mm_unpacklo_epi32(_mm_cvtsi32_si128((int)(marked ? frb : 0)),
                                                                 _mm_cvtsi32_si128((int)frb)));

    /* The extent of both reaches (4.2), in lanes 0 and 1 */
    const struct ExtRow *er = &EXT_ROW[form];
    const __m128 vbox = ld3(body + 0x48);
    const __m128 by = lane(vbox, 1), bz = lane(vbox, 2);
    const __m128 largest_ = _mm_max_ss(_mm_max_ss(vbox, by), bz);
    const __m128 capped = _mm_min_ss(_mm_load_ss(&er->cap), largest_);
    const __m128 length = _mm_sqrt_ss(_mm_fmadd_ss(bz, bz, _mm_fmadd_ss(by, by, _mm_mul_ss(vbox, vbox))));
    const __m128 use_len = _mm_castsi128_ps(_mm_cvtsi32_si128(er->len));
    const __m128 factor = _mm_blendv_ps(capped, length, use_len), term = _mm_blendv_ps(largest_, length, use_len);
    const __m128 scales = _mm_unpacklo_ps(vreach, second);
    const __m128 product = _mm_mul_ps(lane(factor, 0), scales);
    if (UNLIKELY(tiny(product) & veiled((1 | (pair << 1)) & (uint32_t)er->mul) & fzm) &&
        (mul_class(bits1(factor), bits1(vreach)) || (pair && mul_class(bits1(factor), bits1(second)))))
        GIVE_UP;
    __m128 ext = scales;
    ext = _mm_blendv_ps(ext, _mm_add_ps(_mm_add_ps(lane(vbox, 0), scales), by),
                        _mm_castsi128_ps(_mm_set1_epi32(er->sum)));
    ext = _mm_blendv_ps(ext, _mm_add_ps(lane(term, 0), scales), _mm_castsi128_ps(_mm_set1_epi32(er->add)));
    ext = _mm_blendv_ps(ext, product, _mm_castsi128_ps(_mm_set1_epi32(er->mul)));

    /* The bonus (3.5) */
    uint32_t bonus;
    {
        const __m256i kv = _mm256_set1_epi64x((long long)kind);
        const unsigned found = kinds4(SPATIAL_WALK_BONUS_KINDS, kv) | (kinds4(SPATIAL_WALK_BONUS_KINDS + 4, kv) << 4) |
                               (kinds4(SPATIAL_WALK_BONUS_KINDS + 8, kv) << 8) |
                               ((unsigned)(kind == SPATIAL_WALK_BONUS_KINDS[12]) << 12);
        const unsigned i = (unsigned)__builtin_ctz(found | 0x2000u);
        const uint32_t plain =
            (bflags & 0x1000) ? (kind == SPATIAL_WALK_KIND_SEVENTY ? 0x428c0000u : 0x42480000u) : 0u; /* 70, 50 */
        bonus = SPATIAL_WALK_BONUS_VALUES[i < 13 ? i : 12];
        bonus = i < 13 ? bonus : plain;
        bonus = fixed ? 0xc37a0000u : bonus; /* -250 */
    }

    /* The thresholds: thr1 in lane 0, thr2 in lane 1 */
    __m128 thr = _mm_add_ps(_mm_add_ps(ext, near_far), _mm_castsi128_ps(_mm_set1_epi32((int)bonus)));
    thr = _mm_max_ps(zero, thr); /* +0 when below zero; a NaN stays */
    thr = _mm_max_ps(_mm_blendv_ps(_mm_set1_ps(-INFINITY), _mm_set_ss(160.0f), mask1(floor160)), thr);
    if (UNLIKELY(_mm_movemask_ps(_mm_cmpunord_ps(thr, thr)) & 2) && pair) {
        /* A NaN second threshold is +0 when its bits are the sentinel. The Arm's NaN is the sentinel (its default
           NaN) when every NaN that went in is: here only the box can hold one, the second reach and the far reach
           being other NaNs if any. Other NaNs go by the Arm's rules, in the walk above. */
        const __m128 in = _mm_unpacklo_ps(second, _mm_castsi128_ps(_mm_cvtsi32_si128((int)frb)));
        const __m128 box_sentinel =
            _mm_castsi128_ps(_mm_cmpeq_epi32(_mm_castps_si128(vbox), _mm_set1_epi32((int)SENT)));
        if ((_mm_movemask_ps(_mm_cmpunord_ps(in, in)) & 3) ||
            (_mm_movemask_ps(_mm_andnot_ps(box_sentinel, _mm_cmpunord_ps(vbox, vbox))) & 7))
            GIVE_UP;
        thr = _mm_blend_ps(thr, zero, 2);
    }
    const __m128 later = _mm_add_ps(thr, _mm_set1_ps(40.0f));
    const __m256 tv1 = _mm256_blend_ps(wide(later, 0), _mm256_castps128_ps256(thr), 1);
    const __m256 tv2 = _mm256_blend_ps(wide(later, 1), _mm256_castps128_ps256(lane(thr, 1)), 1);

    /* 3.7 to 3.9: the six slots in lanes 0 to 5 (lanes 6 and 7 repeat lanes 2 and 3) */
    NEED(S_WORD, self, (void)0);
    const uint32_t sw = ld32(self + 0xb8);
    NEED((sw & 1) ? S_POINTS1 : S_POINTS0, self, (void)0);
    const uint8_t *pts = self + 0x10;
#define POINT(k) ld3(pts + 24 * (k) + 12 * ((sw >> (k)) & 1))
    const __m128 p0 = POINT(0), p2 = POINT(2), p3 = POINT(3), p4 = POINT(4), p5 = POINT(5), p6 = POINT(6);
#undef POINT
    const __m256 a = _mm256_insertf128_ps(_mm256_castps128_ps256(p0), p5, 1);
    const __m256 b = _mm256_insertf128_ps(_mm256_castps128_ps256(p2), p6, 1);
    const __m256 c = _mm256_insertf128_ps(_mm256_castps128_ps256(p3), p3, 1);
    const __m256 d = _mm256_insertf128_ps(_mm256_castps128_ps256(p4), p4, 1);
    const __m256 xy_ab = _mm256_unpacklo_ps(a, b), z_ab = _mm256_unpackhi_ps(a, b);
    const __m256 xy_cd = _mm256_unpacklo_ps(c, d), z_cd = _mm256_unpackhi_ps(c, d);
    const __m256 X = _mm256_shuffle_ps(xy_ab, xy_cd, _MM_SHUFFLE(1, 0, 1, 0));
    const __m256 Y = _mm256_shuffle_ps(xy_ab, xy_cd, _MM_SHUFFLE(3, 2, 3, 2));
    const __m256 Z = _mm256_shuffle_ps(z_ab, z_cd, _MM_SHUFFLE(1, 0, 1, 0));
    const __m256 empty =
        _mm256_castsi256_ps(_mm256_cmpeq_epi32(_mm256_castps_si256(X), _mm256_set1_epi32((int)SENT)));
    const unsigned active = ~(unsigned)_mm256_movemask_ps(empty) & 0xff;

    /* The vertical tests (3.6): ref.y + up and ref.y - down for both references */
    const __m128 no_margin = _mm_cmple_ps(ud, zero);
    const __m256 no_up = wide(no_margin, 0), no_down = wide(no_margin, 1);
    const __m128 margin = _mm_xor_ps(_mm_movelh_ps(ud, ud), _mm_setr_ps(0.0f, -0.0f, 0.0f, -0.0f));

    NEED_IF(active != 0, O_POS, oth, RE_OTH());
    __m128 vsec = ld3(body + 0x18);
    __m128 bound = _mm_add_ps(_mm_shuffle_ps(vpos, vsec, _MM_SHUFFLE(1, 1, 1, 1)), margin); /* by pos.y, by sec.y */
    const __m256 in1 = _mm256_and_ps(_mm256_or_ps(no_up, _mm256_cmp_ps(Y, wide(bound, 0), _CMP_LE_OQ)),
                                     _mm256_or_ps(no_down, _mm256_cmp_ps(wide(bound, 1), Y, _CMP_LE_OQ)));
    const uint32_t w1 = ld32(IMG(lib->metric_table + 4u * (metric1 < 12 ? metric1 : 0)));
    const unsigned ret1 =
        (unsigned)_mm256_movemask_ps(_mm256_andnot_ps(empty, _mm256_and_ps(hits(X, Y, Z, vpos, w1, tv1), in1)));
    if (UNLIKELY(miss & B_SECOND) && pair && active && !((ret1 >> __builtin_ctz(active)) & 1)) {
        /* The first filled slot goes on to the second point. */
        NEED(B_SECOND, body, RE_BODY());
        vsec = ld3(body + 0x18);
        bound = _mm_add_ps(_mm_shuffle_ps(vpos, vsec, _MM_SHUFFLE(1, 1, 1, 1)), margin);
    }
    const __m256 in2 = _mm256_and_ps(_mm256_or_ps(no_up, _mm256_cmp_ps(Y, wide(bound, 2), _CMP_LE_OQ)),
                                     _mm256_or_ps(no_down, _mm256_cmp_ps(wide(bound, 3), Y, _CMP_LE_OQ)));
    const uint32_t w2 = ld32(IMG(lib->metric_table + 4u * (metric2 < 12 ? metric2 : 0)));
    const unsigned ret2 =
        (unsigned)_mm256_movemask_ps(_mm256_andnot_ps(empty, _mm256_and_ps(hits(X, Y, Z, vsec, w2, tv2), in2)));
    return (ret1 | (pair ? ret2 : 0)) == 0;
#undef IMG
}
#endif

static NOINLINE int walk_stepwise(const SpatialWalkCall *call, uint32_t *result, int *reason)
{
    Ctx X;
    X.view = call->view;
    X.img = call->image;
    X.ibase = call->image_base;
    X.ibytes = call->image_bytes;
    X.fz = call->fz != 0;
    X.reason = SPATIAL_WALK_DONE;

    const int r = walk(&X, call);
    if (r < 0) {
        *reason = X.reason;
        return 0;
    }
    *result = (uint32_t)r;
    *reason = SPATIAL_WALK_DONE;
    return SPATIAL_WALK_STEPWISE;
}

int spatial_walk(const SpatialWalkCall *call, uint32_t *result, int *reason)
{
#ifdef HAVE_STRAIGHT
    const int s = walk_straight(call);
    if (LIKELY(s >= 0)) {
        *result = (uint32_t)s;
        *reason = SPATIAL_WALK_DONE;
        return SPATIAL_WALK_STRAIGHT;
    }
#endif
    return walk_stepwise(call, result, reason);
}
