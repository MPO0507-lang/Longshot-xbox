/* glue_loops.c: host kernels for the physics glue's item walk and pair loop (SPEC.md). */
#include "glue_loops.h"
#include <string.h>
#include <emmintrin.h>

#if defined(__clang__) && defined(__x86_64__)
#define KEEP_REGISTERS __attribute__((preserve_most))
#else
#define KEEP_REGISTERS
#endif

/* ---------- exact per-iteration overlay (slow path) ---------- */
typedef struct { uint64_t at; uint32_t n; uint8_t b[16]; } OvRun;
typedef struct { const GlueMemory *m; int nr; OvRun r[48]; } Ov;

static int ov_rd(const Ov *o, uint64_t at, uint32_t n, void *outv) {
    uint8_t *out = outv;
    const uint8_t *p = glue_at(o->m, at, n);
    if (!p) return 0;
    memcpy(out, p, n);
    for (int k = 0; k < o->nr; k++) {
        const OvRun *r = &o->r[k];
        if (r->at < at + n && at < r->at + r->n) {
            uint64_t lo = r->at > at ? r->at : at;
            uint64_t hi = r->at + r->n < at + n ? r->at + r->n : at + n;
            memcpy(out + (lo - at), r->b + (lo - r->at), hi - lo);
        }
    }
    return 1;
}
static int ov_wr(Ov *o, uint64_t at, uint32_t n, const void *v) {
    if (!glue_at(o->m, at, n)) return 0;
    OvRun *r = &o->r[o->nr++];
    r->at = at; r->n = n; memcpy(r->b, v, n);
    return 1;
}
static void ov_publish(Ov *o) {
    GlueRun runs[48];
    for (int k = 0; k < o->nr; k++) { runs[k].at = o->r[k].at; runs[k].bytes = o->r[k].b; runs[k].n = o->r[k].n; }
    if (o->nr) o->m->publish(o->m->ctx, runs, (uint32_t)o->nr);
    o->nr = 0;
}
#define RD(a, n, v) do { if (!ov_rd(o, (a), (n), (v))) return 0; } while (0)
#define WR(a, n, v) do { if (!ov_wr(o, (a), (n), (v))) return 0; } while (0)
#define WRV(a, n, val) do { uint64_t t_ = (uint64_t)(val); WR((a), (n), &t_); } while (0)

static int ov_pool(Ov *o, uint64_t owner, uint64_t *P) {
    uint64_t c = 0;
    RD(owner + 0x80, 8, &c);
    RD(c, 8, P);
    return 1;
}
/* SPEC 0.5 filing; caller found P and saw room. */
static int ov_file(Ov *o, uint64_t P, uint32_t first, uint32_t second, uint64_t seed) {
    uint64_t node = 0, nx = 0;
    RD(P + 0x40, 8, &node);
    if (node) { RD(node, 8, &nx); WRV(P + 0x40, 8, nx); }
    WRV(node, 8, seed);
    int32_t pc = 0, pcap = 0;
    RD(P + 0x30, 4, &pc); RD(P + 0x34, 4, &pcap);
    if (pc < pcap) {
        uint64_t S = 0; uint32_t pc2 = 0;
        RD(P + 0x38, 8, &S);
        WRV(S + 8 * (uint64_t)(int64_t)pc, 8, node);
        RD(P + 0x30, 4, &pc2);
        WRV(P + 0x30, 4, pc2 + 1);
    }
    WRV(node, 4, first);
    WRV(node + 4, 4, second);
    return 1;
}

/* One entry of the walk, exactly. Returns 1 with *next set, 0 when an unusable range is met. */
static int ov_item(Ov *o, const GlueItemsCall *c, uint64_t E, uint64_t *next) {
    uint64_t R = 0, P = 0;
    uint8_t period = 0, b = 0;
    RD(E + 0x28, 8, &R);
    RD(R + 0x14, 1, &period);
    int active;
    if (period == 0) active = 0;
    else if (period == 1) active = 1;
    else {
        uint32_t f = 0; uint8_t ph = 0;
        RD(c->owner + 0x440, 4, &f);
        RD(R + 0x15, 1, &ph);
        active = (uint32_t)(f - ph) % period == 0;
    }
    if (!active) {
        RD(R + 0x17, 1, &b);
        WRV(R + 0x10, 4, c->idle_id);
        WRV(R + 0x17, 1, b & 0xfd);
    } else {
        uint8_t kind = 0, marked = 0;
        RD(E + 0x22, 1, &kind);
        uint32_t h = (kind & 1) ? 0x8000 : 0xfffe;
        if (kind & 2) h = 0;
        if (!ov_pool(o, c->owner, &P)) return 0;
        RD(R + 0x17, 1, &marked);
        int32_t ni = 0, icap = 0;
        RD(P + 0x08, 4, &ni); RD(P + 0x0c, 4, &icap);
        uint32_t id;
        if (ni >= icap) id = 0xffffffffu;
        else {
            uint8_t style = 0, group = 0;
            uint64_t I = 0, nx = 0;
            RD(R + 0x16, 1, &style); RD(R + 0x20, 1, &group);
            RD(P + 0x18, 8, &I);
            if (I) { RD(I, 8, &nx); WRV(P + 0x18, 8, nx); }
            uint8_t z[16] = {0};
            WR(I, 16, z);
            WRV(I + 0x10, 8, c->item_seed);
            RD(P + 0x08, 4, &ni); RD(P + 0x0c, 4, &icap);
            if (ni < icap) {
                uint64_t S = 0; uint32_t n3 = 0;
                RD(P + 0x10, 8, &S);
                WRV(S + 8 * (uint64_t)(int64_t)ni, 8, I);
                RD(P + 0x08, 4, &n3);
                WRV(P + 0x08, 4, n3 + 1);
            }
            WRV(I, 2, h);
            WRV(I + 8, 8, R | 1);
            uint32_t t = 0;
            RD(P + 0x28, 4, &t);
            uint32_t s = style == 0xff ? c->style_default : style;
            s = (marked & 1) ? (s | 0x20) : (s & ~0x20u);
            WRV(I + 2, 2, c->code);
            WRV(I + 4, 1, 0);
            WRV(I + 5, 1, s);
            WRV(I + 6, 1, group);
            WRV(I + 0x10, 4, t);
            WRV(I + 0x14, 4, c->idle_id);
            RD(P + 0x28, 4, &t);
            WRV(P + 0x28, 4, t + 1);
            RD(I + 0x10, 4, &id);
        }
        RD(R + 0x17, 1, &b);
        WRV(R + 0x10, 4, id);
        WRV(R + 0x17, 1, b | 2);
        int32_t pc = 0, pcap = 0;
        if (!ov_pool(o, c->owner, &P)) return 0;
        RD(P + 0x30, 4, &pc); RD(P + 0x34, 4, &pcap);
        if (pc < pcap) {
            uint64_t O = 0; uint32_t oid = 0;
            RD(c->other_cell, 8, &O);
            RD(O + 0x10, 4, &oid);
            if (!ov_file(o, P, oid, id, c->pair_seed)) return 0;
        }
        if (c->second_pair) {
            if (!ov_pool(o, c->owner, &P)) return 0;
            RD(P + 0x30, 4, &pc); RD(P + 0x34, 4, &pcap);
            if (pc < pcap && !ov_file(o, P, id, c->self_id, c->pair_seed)) return 0;
        }
    }
    uint8_t k = 0; uint64_t nx = 0;
    RD(E + 0x20, 1, &k);
    RD(E + 0x08, 8, &nx);
    uint64_t L = k < 8 ? c->slots + (uint64_t)k * c->slot_stride : c->slots;
    *next = nx == L ? 0 : nx;
    return 1;
}

static int ov_element(Ov *o, const GluePairsCall *c, uint64_t i) {
    uint64_t e = 0, ab[2] = {0, 0}, cur = 0;
    RD(c->cell + 8 * i, 8, &e);
    RD(e, 16, ab);
    if (!ab[0] || !ab[1]) return 1;
    RD(c->layer_cell, 8, &cur);
    uint64_t a = ab[0] + 0x38, b = ab[1] + 0x38;
    if ((uint32_t)cur < 4) { a += c->layer * 64; b += c->layer * 64; }
    for (unsigned j = 0; j < 8; j++) {
        if (!(c->lanes >> j & 1)) continue;
        uint64_t sa = 0, sb = 0, ra = 0, rb = 0, P = 0;
        uint8_t fa = 0, fb = 0;
        RD(a + 8 * j, 8, &sa); if (!sa) continue;
        RD(b + 8 * j, 8, &sb); if (!sb) continue;
        RD(sa + 0x28, 8, &ra); RD(ra + 0x17, 1, &fa); if (!(fa & 2)) continue;
        RD(sb + 0x28, 8, &rb); RD(rb + 0x17, 1, &fb); if (!(fb & 2)) continue;
        if (!ov_pool(o, c->owner, &P)) return 0;
        int32_t pc = 0, pcap = 0;
        RD(P + 0x30, 4, &pc); RD(P + 0x34, 4, &pcap);
        if (!(pc < pcap)) continue;
        uint32_t ida = 0, idb = 0;
        RD(ra + 0x10, 4, &ida); RD(rb + 0x10, 4, &idb);
        if (!ov_file(o, P, ida, idb, c->pair_seed)) return 0;
    }
    return 1;
}

/* The item walk stages disjoint stores and publishes completed entries in
   batches. The bitmap filters overlap checks against the pending stores
   and cached fields. An unsafe case replays one iteration above. The pair
   loop publishes element by element and has no such checks (see there). */
#define ITEM_BITMAP_BYTES 2048
#define CH 64

/* The caller has already validated this field, possibly as part of a span. */
static inline const uint8_t *checked_at(const GlueMemory *mem, uint64_t at, uint64_t n) {
    const uint8_t *p = glue_at(mem, at, n);
    if (!p) __builtin_unreachable();
    return p;
}

static inline const uint8_t *window_at(const uint8_t *window, uint64_t lim, uint64_t at, uint64_t n) {
    const GlueMemory mem = {.window = window, .end = GLUE_LOW + lim};
    return checked_at(&mem, at, n);
}

static inline uint64_t ld8(const uint8_t *p) { uint64_t v; memcpy(&v, p, 8); return v; }
static inline uint32_t ld4(const uint8_t *p) { uint32_t v; memcpy(&v, p, 4); return v; }
/* A range of length n can overlap [b, b + m) at n + m - 1 starts. */
static inline int lap(uint64_t a, uint64_t n, uint64_t b, uint64_t m) {
    return a - (b + 1 - n) < n + m - 1;
}

/* The low six address bits determine the mask within two bitmap bytes.
   The first byte and its mirror are permanently marked so lookups can
   span the end of the bitmap without a wrap check. */
#define BM_ENTRY(i, n) (((1u << (((i) % 8 + (n) + 7) / 8)) - 1) << ((i) / 8))
#define BM_ROW(i, n) BM_ENTRY(i, n), BM_ENTRY(i+1, n), BM_ENTRY(i+2, n), BM_ENTRY(i+3, n), \
                     BM_ENTRY(i+4, n), BM_ENTRY(i+5, n), BM_ENTRY(i+6, n), BM_ENTRY(i+7, n)
#define BM_TABLE(n) { BM_ROW(0, n), BM_ROW(8, n), BM_ROW(16, n), BM_ROW(24, n), \
                      BM_ROW(32, n), BM_ROW(40, n), BM_ROW(48, n), BM_ROW(56, n) }
static const uint16_t bm8[64] = BM_TABLE(8);
static const uint16_t bm17[64] = BM_TABLE(17);
static const uint16_t bm24[64] = BM_TABLE(24);
static const uint16_t bm40[64] = BM_TABLE(40);
static const uint16_t bm64[64] = BM_TABLE(64);
#undef BM_TABLE
#undef BM_ROW
#undef BM_ENTRY

static inline uint16_t bm_mask(uint64_t at, uint64_t n) {
    unsigned i = at & 63;
    if (__builtin_constant_p(n)) {
        if (n == 8) return bm8[i];
        if (n == 17) return bm17[i];
        if (n == 24) return bm24[i];
        if (n == 40) return bm40[i];
        if (n == 64) return bm64[i];
    }
    unsigned len = ((at & 7) + n + 7) >> 3;
    return ((1u << len) - 1) << ((at >> 3) & 7);
}
static inline unsigned bm_get(const uint8_t *bm, unsigned size, uint64_t at, uint64_t n) {
    uint16_t bits;
    memcpy(&bits, bm + ((at >> 6) & (size - 1)), sizeof bits);
    return bits & bm_mask(at, n);
}
static inline unsigned bm_add(uint8_t *bm, unsigned size, uint64_t at, uint64_t check, uint64_t mark) {
    unsigned k = (at >> 6) & (size - 1);
    uint16_t old, updated;
    memcpy(&old, bm + k, sizeof old);
    updated = old | bm_mask(at, mark);
    memcpy(bm + k, &updated, sizeof updated);
    return old & bm_mask(at, check);
}

/* x mod d == 0 for 32-bit x and 2 <= d < 256 (Lemire, Kaser, Kurz 2019) */
#define DM(d) (UINT64_C(0xffffffffffffffff) / ((d) ? (d) : 1) + 1)
#define DM4(d) DM(d), DM(d + 1), DM(d + 2), DM(d + 3)
#define DM16(d) DM4(d), DM4(d + 4), DM4(d + 8), DM4(d + 12)
#define DM64(d) DM16(d), DM16(d + 16), DM16(d + 32), DM16(d + 48)
static const uint64_t divm[256] = {DM64(0), DM64(64), DM64(128), DM64(192)};

/* ===== item walk ===== */
typedef struct {
    const GlueItemsCall *c;
    const uint8_t *window;
    uint64_t lim; /* end - GLUE_LOW */
    int nst;
    uint64_t sta[8], stn[8];
    uint8_t have_f, have_pool, have_O;
    uint32_t f, oid;
    uint64_t P;
    int32_t ni, icap, pc, pcap, initial_ni, initial_pc;
    uint64_t S, ihead, S2, nhead;
    uint32_t tag, initial_tag;
    uint32_t cr, ci, cn;            /* committed counts */
    uint32_t wr, wi, wis, wn, wps;  /* working counts */
    uint64_t islot0, pslot0;
    uint64_t rR[CH]; uint32_t rid[CH]; uint8_t rfl[CH];
    uint64_t iat[CH]; uint64_t iw[CH][3];
    uint64_t nat[2 * CH]; uint64_t nw[2 * CH];
    uint8_t bm[ITEM_BITMAP_BYTES + 1];
} FI;

#define US(F, at, n) ((uint64_t)(at) - GLUE_LOW <= (F)->lim - (n))
#define UL(at, n) ((uint64_t)(at) - GLUE_LOW <= lim - (n))

static __attribute__((noinline)) KEEP_REGISTERS int fi_exr(const FI *F, uint64_t a, uint64_t n) {
    for (uint32_t k = 0; k < F->wr; k++)
        if (lap(a, n, F->rR[k] + 0x10, 4) || lap(a, n, F->rR[k] + 0x17, 1)) return 1;
    for (uint32_t k = 0; k < F->wi; k++) if (lap(a, n, F->iat[k], 0x18)) return 1;
    if (F->wis && lap(a, n, F->islot0, 8 * (uint64_t)F->wis)) return 1;
    for (uint32_t k = 0; k < F->wn; k++) if (lap(a, n, F->nat[k], 8)) return 1;
    if (F->wps && lap(a, n, F->pslot0, 8 * (uint64_t)F->wps)) return 1;
    if (F->have_pool && lap(a, n, F->P + 8, 0x40)) return 1;
    return 0;
}
static __attribute__((noinline)) KEEP_REGISTERS int fi_exs(const FI *F, uint64_t a, uint64_t n) {
    for (int k = 0; k < F->nst; k++) if (lap(a, n, F->sta[k], F->stn[k])) return 1;
    return fi_exr(F, a, n);
}
#define FCHK(F, a, n) (bm_get((F)->bm, ITEM_BITMAP_BYTES, (a), (n)) && fi_exr((F), (a), (n)))
static inline __attribute__((always_inline)) int fi_ins(FI *F, uint64_t a, uint64_t n) {
    if (bm_add(F->bm, ITEM_BITMAP_BYTES, a, n, n) && fi_exs(F, a, n)) return 0;
    return 1;
}
static __attribute__((noinline)) KEEP_REGISTERS int fi_static(FI *F, uint64_t a, uint64_t n) {
    if (!US(F, a, n) || F->nst == 8 || (bm_add(F->bm, ITEM_BITMAP_BYTES, a, n, n) && fi_exr(F, a, n))) return 0;
    F->sta[F->nst] = a; F->stn[F->nst++] = n;
    return 1;
}
static int fi_pool(FI *F) {
    uint64_t o = F->c->owner + 0x80;
    if (!fi_static(F, o, 8)) return 0;
    uint64_t C = ld8(window_at(F->window, F->lim, o, 8));
    if (!fi_static(F, C, 8)) return 0;
    uint64_t P = ld8(window_at(F->window, F->lim, C, 8));
    if (!US(F, P + 8, 0x40)) return 0;
    if (bm_add(F->bm, ITEM_BITMAP_BYTES, P + 8, 0x40, 0x40) && fi_exs(F, P + 8, 0x40)) return 0;
    F->P = P; F->have_pool = 1;
    return 1;
}
static void fi_reset(FI *F) {
    F->nst = 0;
    F->have_f = F->have_pool = F->have_O = 0;
    F->cr = F->ci = F->cn = F->wr = F->wi = F->wis = F->wn = F->wps = 0;
    memset(F->bm, 0, sizeof F->bm);
    F->bm[0] = F->bm[ITEM_BITMAP_BYTES] = UINT8_MAX;
}
static __attribute__((noinline)) void fi_flush(FI *F) {
    GlueRun runs[5 * CH + 8];
    GlueRun *run = runs;
    uint32_t ni = 0, tag = 0, pc = 0;
    uint64_t ihead = 0, nhead = 0;
    for (uint32_t k = 0; k < F->cr; ++k) {
        *run++ = (GlueRun){F->rR[k] + 0x10, (const uint8_t *)&F->rid[k], 4};
        *run++ = (GlueRun){F->rR[k] + 0x17, &F->rfl[k], 1};
    }
    for (uint32_t k = 0; k < F->ci; ++k)
        *run++ = (GlueRun){F->iat[k], (const uint8_t *)F->iw[k], 0x18};
    for (uint32_t k = 0; k < F->cn; ++k)
        *run++ = (GlueRun){F->nat[k], (const uint8_t *)&F->nw[k], 8};
    if (F->ci) {
        ni = (uint32_t)F->ni; ihead = F->ihead; tag = F->tag;
        *run++ = (GlueRun){F->islot0, (const uint8_t *)F->iat, 8 * F->ci};
        *run++ = (GlueRun){F->P + 0x08, (const uint8_t *)&ni, 4};
        *run++ = (GlueRun){F->P + 0x18, (const uint8_t *)&ihead, 8};
        *run++ = (GlueRun){F->P + 0x28, (const uint8_t *)&tag, 4};
    }
    if (F->cn) {
        pc = (uint32_t)F->pc; nhead = F->nhead;
        *run++ = (GlueRun){F->pslot0, (const uint8_t *)F->nat, 8 * F->cn};
        *run++ = (GlueRun){F->P + 0x30, (const uint8_t *)&pc, 4};
        *run++ = (GlueRun){F->P + 0x40, (const uint8_t *)&nhead, 8};
    }
    if (run != runs) F->c->mem.publish(F->c->mem.ctx, runs, (uint32_t)(run - runs));
    F->cr = F->ci = F->cn = F->wr = F->wi = F->wis = F->wn = F->wps = 0;
}

static inline __attribute__((always_inline)) int fi_file(FI *F, const uint64_t lim, uint32_t first, uint32_t second) {
    if (!F->wn) {
        F->S2 = ld8(window_at(F->window, F->lim, F->P + 0x38, 8));
        F->nhead = ld8(window_at(F->window, F->lim, F->P + 0x40, 8));
    }
    uint64_t node = F->nhead;
    if (!UL(node, 8)) return 0;
    if (bm_add(F->bm, ITEM_BITMAP_BYTES, node, 8, 8) && fi_exs(F, node, 8)) return 0;
    uint64_t nx = ld8(window_at(F->window, F->lim, node, 8));
    uint64_t sl = F->S2 + 8 * (uint64_t)(int64_t)F->pc;
    if (F->wn == 0) F->pslot0 = sl;
    uint32_t k = F->wn++;
    F->nat[k] = node; F->nw[k] = first | (uint64_t)second << 32;
    if (!UL(sl, 8) || !fi_ins(F, sl, 8)) return 0;
    F->wps++;
    F->nhead = nx; F->pc++;
    return 1;
}

static inline int fi_item(FI *F, const uint64_t lim, uint64_t E, uint64_t *next) {
    const GlueItemsCall *c = F->c;
    if (!UL(E + 8, 0x28) || FCHK(F, E + 8, 0x28)) return 0;
    uint64_t R = ld8(window_at(F->window, lim, E + 0x28, 8));
    /* The record pointer read touches this page even if the entry
       faults before the end test. Recheck aliases before using the link. */
    uint64_t predicted = 0;
    int early = ((E + 8) & 4095) <= 4096 - 0x28;
    if (early) {
        uint32_t k = *window_at(F->window, lim, E + 0x20, 1);
        uint64_t nx = ld8(window_at(F->window, lim, E + 8, 8));
        uint64_t header = c->slots + (uint64_t)(k < 8 ? k : 0) * c->slot_stride;
        predicted = nx == header ? 0 : nx;
    }
    if (!UL(R + 0x10, 0x11) || ((R + 0x14) & 4095) > 4096 - 4) return 0;
    /* the record: its reads [R+0x14, R+0x21) and its stores (R+0x10, R+0x17), checked and marked at once */
    if (bm_add(F->bm, ITEM_BITMAP_BYTES, R + 0x10, 0x11, 8) && (fi_exr(F, R + 0x14, 0xd) || fi_exs(F, R + 0x10, 4) || fi_exs(F, R + 0x17, 1)))
        return 0;
    uint32_t rk = F->wr++;
    F->rR[rk] = R;
    /* All four bytes are on the page touched by the period read. */
    uint32_t fields = ld4(window_at(F->window, lim, R + 0x14, 4));
    uint32_t period = fields & 0xff, marked = fields >> 24;
    int active;
    if (period <= 1) active = (int)period;
    else {
        if (!F->have_f) {
            if (!fi_static(F, c->owner + 0x440, 4)) return 0;
            F->f = ld4(window_at(F->window, lim, c->owner + 0x440, 4)); F->have_f = 1;
        }
        uint64_t M = divm[period];
        active = (uint64_t)(uint32_t)(F->f - (uint8_t)(fields >> 8)) * M <= M - 1;
    }
    if (!active) {
        F->rid[rk] = c->idle_id;
        F->rfl[rk] = marked & 0xfd;
    } else {
        uint32_t id;
        uint32_t kind = *window_at(F->window, lim, E + 0x22, 1);
        uint32_t h = (kind & 1) ? 0x8000 : 0xfffe;
        if (kind & 2) h = 0;
        int first_active = !F->have_pool;
        if (first_active && !fi_pool(F)) return 0;
        uint64_t P = F->P;
        if (first_active) {
            uint64_t counts = ld8(window_at(F->window, lim, P + 8, 8));
            F->ni = F->initial_ni = (int32_t)counts;
            F->icap = (int32_t)(counts >> 32);
        }
        if (F->ni >= F->icap) id = 0xffffffffu;
        else {
            uint32_t style = (uint8_t)(fields >> 16), group = *window_at(F->window, lim, R + 0x20, 1);
            if (!F->wi) {
                F->S = ld8(window_at(F->window, lim, P + 0x10, 8));
                F->ihead = ld8(window_at(F->window, lim, P + 0x18, 8));
            }
            uint64_t I = F->ihead;
            if (!UL(I, 0x18)) return 0;
            if (bm_add(F->bm, ITEM_BITMAP_BYTES, I, 0x18, 0x18) && fi_exs(F, I, 0x18)) return 0;
            uint64_t inx = ld8(window_at(F->window, lim, I, 8));
            uint64_t sl = F->S + 8 * (uint64_t)(int64_t)F->ni;
            if (F->wi == 0) F->islot0 = sl;
            uint32_t k = F->wi++;
            F->iat[k] = I;
            if (!UL(sl, 8) || !fi_ins(F, sl, 8)) return 0;
            F->wis++;
            if (!k)
                F->tag = F->initial_tag = ld4(window_at(F->window, lim, P + 0x28, 4));
            uint32_t t = F->tag;
            uint32_t s = style == 0xff ? c->style_default : style;
            s = (marked & 1) ? (s | 0x20) : (s & ~0x20u);
            F->iw[k][0] = (h & 0xffff) | (uint64_t)(c->code & 0xffff) << 16 | (uint64_t)(s & 0xff) << 40 |
                          (uint64_t)group << 48;
            F->iw[k][1] = R | 1;
            F->iw[k][2] = t | (uint64_t)c->idle_id << 32;
            F->ihead = inx; F->ni++; F->tag = t + 1;
            id = t;
        }
        F->rid[rk] = id;
        F->rfl[rk] = marked | 2;
        if (first_active) {
            uint64_t counts = ld8(window_at(F->window, lim, P + 0x30, 8));
            F->pc = F->initial_pc = (int32_t)counts;
            F->pcap = (int32_t)(counts >> 32);
        }
        if (F->pc < F->pcap) {
            if (!F->have_O) {
                if (!fi_static(F, c->other_cell, 8)) return 0;
                uint64_t O = ld8(window_at(F->window, lim, c->other_cell, 8));
                if (!fi_static(F, O + 0x10, 4)) return 0;
                F->oid = ld4(window_at(F->window, lim, O + 0x10, 4)); F->have_O = 1;
            }
            if (!fi_file(F, lim, F->oid, id)) return 0;
        }
        if (c->second_pair && F->pc < F->pcap && !fi_file(F, lim, id, c->self_id)) return 0;
    }
    if (bm_get(F->bm, ITEM_BITMAP_BYTES, E + 8, 0x28) && (fi_exr(F, E + 8, 8) || fi_exr(F, E + 0x20, 1))) return 0;
    if (early) { *next = predicted; return 1; }
    uint32_t kk = *window_at(F->window, lim, E + 0x20, 1);
    uint64_t nx = ld8(window_at(F->window, lim, E + 8, 8));
    uint64_t L = kk < 8 ? c->slots + (uint64_t)kk * c->slot_stride : c->slots;
    *next = nx == L ? 0 : nx;
    return 1;
}

int glue_items(const GlueItemsCall *c, GlueItemsResult *res) {
    if (c->count == 0 || c->count > 0x80000000u) { res->why = GLUE_WHY_COUNT; return GLUE_DECLINED; }
    FI F;
    F.c = c; F.window = c->mem.window; F.lim = c->mem.end > GLUE_LOW + 0x1000 ? c->mem.end - GLUE_LOW : 0;
    fi_reset(&F);
    uint64_t E = c->entry;
    for (uint32_t i = 0; i < c->count; i++) {
        uint64_t nx = 0;
        if (F.lim && fi_item(&F, F.lim, E, &nx)) {
            F.cr = F.wr; F.ci = F.wi; F.cn = F.wn;
            if (F.cr == CH) { fi_flush(&F); fi_reset(&F); }
            E = nx;
            continue;
        }
        /* Restore the pool state at the last completed entry. The
           accepted allocations left their next pointers unpublished. */
        if (F.ci) {
            F.ni = (int32_t)((uint32_t)F.initial_ni + F.ci);
            F.tag = F.initial_tag + F.ci;
            F.ihead = ld8(window_at(F.window, F.lim, F.iat[F.ci - 1], 8));
        }
        if (F.cn) {
            F.pc = (int32_t)((uint32_t)F.initial_pc + F.cn);
            F.nhead = ld8(window_at(F.window, F.lim, F.nat[F.cn - 1], 8));
        }
        fi_flush(&F);
        Ov o; o.m = &c->mem; o.nr = 0;
        if (!ov_item(&o, c, E, &nx)) {
            res->why = GLUE_WHY_ADDRESS;
            if (i == 0) return GLUE_DECLINED;
            res->done = i; res->next = E; return GLUE_PART;
        }
        ov_publish(&o);
        fi_reset(&F);
        E = nx;
    }
    fi_flush(&F);
    res->why = GLUE_WHY_NONE;
    return GLUE_DONE;
}

/* ===== pair loop ===== */
/* An element that files publishes its stores before anything after it is
   used, so no read is ever checked against pending stores of other
   elements. The loop runs in blocks. A scan reads each element's cell,
   pair record and two lane blocks and notes the lanes whose two objects
   are not 0; it is straight-line code, and the lane work that follows it
   takes its branches on values already in hand.

   The scan runs ahead of the lane work, and an element the lane work
   stops at (an unusable address: the routine faults there) is one the
   routine never gets past. So the scan reads ahead only on pages the loop
   has already read on this call (`known`); an element with anything else
   waits until all before it are done. A filing may land on what the scan
   read for the elements after it: that is tested before it is published,
   and those elements are then scanned again.

   A call starts by learning pages (pair_learn): its first LEARN_N
   elements go one at a time in the loop's order, the page of whatever
   they read noted. After that a page is noted when an element that needs
   it comes up in order (pair_element). */
#define TAGS 256 /* pages the table tells apart */
#define BLK 16   /* elements a block */
#define LEARN_N 24 /* elements a call learns pages on */

/* The pages the loop has read so far that lie wholly below the window's
   end: every byte of a known page is usable. `tags` holds them by number.
   [run, run + span) is a run of them, where most tests end once it holds
   them all (known_run finds it): [at, at + n) lies in it when
   (at - run) < run_n, for n of 16 and of 64. */
typedef struct {
    uint64_t tags[TAGS];
    uint64_t end_pages; /* the pages below this number lie wholly below the window's end */
    uint64_t pages;     /* counts the pages known_add found new */
    uint64_t first, last; /* the lowest and the highest of them */
    uint64_t run, span, run_16, run_64;
} PK;

/* Notes the page of a byte the loop has read (or stored). */
static inline void known_add(PK *K, uint64_t at) {
    uint64_t page = at >> 12;
    if (__builtin_expect(page >= K->end_pages, 0)) return;
    uint64_t *tag = &K->tags[page & (TAGS - 1)];
    K->pages += *tag != page;
    *tag = page;
    K->first = page < K->first ? page : K->first;
    K->last = page > K->last ? page : K->last;
}
/* The run, when the known pages are one run; else none. */
static __attribute__((noinline)) void known_run(PK *K) {
    K->run = K->span = K->run_16 = K->run_64 = 0;
    if (K->first > K->last || K->last - K->first >= TAGS) return;
    for (uint64_t page = K->first; page <= K->last; page++)
        if (K->tags[page & (TAGS - 1)] != page) return;
    K->run = K->first << 12;
    K->span = (K->last - K->first + 1) << 12;
    K->run_16 = K->span - 15;
    K->run_64 = K->span - 63;
}
/* [at, at + n) lies on one known page */
static inline int known(const uint64_t *tags, uint64_t at, uint64_t n) {
    return tags[((at + n - 1) >> 12) & (TAGS - 1)] == at >> 12;
}
/* [at, at + n) lies on known pages (n <= 4096) */
static inline int known_span(const uint64_t *tags, uint64_t at, uint64_t n) {
    return known(tags, at, 1) && known(tags, at + n - 1, 1);
}
static inline int known_16(const PK *K, uint64_t at) {
    return at - K->run < K->run_16 || known(K->tags, at, 16) || known_span(K->tags, at, 16);
}
static inline int known_64(const PK *K, uint64_t at) {
    return at - K->run < K->run_64 || known(K->tags, at, 64) || known_span(K->tags, at, 64);
}

#ifdef __AVX2__
#include <immintrin.h>
/* One bit a lane. */
#define LANE_STEP 8u
#define LANE_SELECT(lanes) (lanes)
#define LANE_LIST(sel) (sel)
static inline unsigned lane_bits(const uint8_t *p) {
    __m256i v0, v1;
    memcpy(&v0, p, 32);
    memcpy(&v1, p + 32, 32);
    const __m256i zero = _mm256_setzero_si256();
    unsigned m0 = (unsigned)_mm256_movemask_pd(_mm256_castsi256_pd(_mm256_cmpeq_epi64(v0, zero)));
    unsigned m1 = (unsigned)_mm256_movemask_pd(_mm256_castsi256_pd(_mm256_cmpeq_epi64(v1, zero)));
    return ~(m0 | m1 << 4);
}
static inline unsigned lane_bits2(const uint8_t *p, const uint8_t *q) {
    __m256i v0, v1, w0, w1;
    memcpy(&v0, p, 32);
    memcpy(&v1, p + 32, 32);
    memcpy(&w0, q, 32);
    memcpy(&w1, q + 32, 32);
    const __m256i zero = _mm256_setzero_si256();
    __m256i n0 = _mm256_or_si256(_mm256_cmpeq_epi64(v0, zero), _mm256_cmpeq_epi64(w0, zero));
    __m256i n1 = _mm256_or_si256(_mm256_cmpeq_epi64(v1, zero), _mm256_cmpeq_epi64(w1, zero));
    unsigned m0 = (unsigned)_mm256_movemask_pd(_mm256_castsi256_pd(n0));
    unsigned m1 = (unsigned)_mm256_movemask_pd(_mm256_castsi256_pd(n1));
    return ~(m0 | m1 << 4);
}
#else
/* Two bits a lane: bits 2j and 2j + 1. */
#define LANE_STEP 4u
#define LANE_SELECT(lanes) spread_lanes(lanes)
#define LANE_LIST(sel) lane_list(sel)
static inline __m128i lane_words(const uint8_t *p) {
    __m128i v0, v1, v2, v3;
    memcpy(&v0, p, 16);
    memcpy(&v1, p + 16, 16);
    memcpy(&v2, p + 32, 16);
    memcpy(&v3, p + 48, 16);
    /* Narrowing with signed saturation keeps a lane zero or nonzero. */
    return _mm_packs_epi16(_mm_packs_epi32(v0, v1), _mm_packs_epi32(v2, v3));
}
/* lane j of the 64 bytes at p is not 0 */
static inline unsigned lane_bits(const uint8_t *p) {
    return (unsigned)~_mm_movemask_epi8(_mm_cmpeq_epi16(lane_words(p), _mm_setzero_si128()));
}
/* lane j is not 0 at p and not 0 at q */
static inline unsigned lane_bits2(const uint8_t *p, const uint8_t *q) {
    const __m128i zero = _mm_setzero_si128();
    __m128i none = _mm_or_si128(_mm_cmpeq_epi16(lane_words(p), zero), _mm_cmpeq_epi16(lane_words(q), zero));
    return (unsigned)~_mm_movemask_epi8(none);
}
static inline unsigned spread_lanes(unsigned lanes) {
    lanes = (lanes | (lanes << 4)) & 0x0f0f;
    lanes = (lanes | (lanes << 2)) & 0x3333;
    return (lanes | (lanes << 1)) & 0x5555;
}
static inline unsigned lane_list(unsigned sel) {
    sel = (sel | (sel >> 1)) & 0x3333;
    sel = (sel | (sel >> 2)) & 0x0f0f;
    return (sel | (sel >> 4)) & 0xff;
}
#endif

/* The filings of one element, held until the element is done. */
typedef struct {
    uint32_t wn;
    int32_t pc, capacity;
    uint64_t P, S2, head, pslot0;
    uint64_t nat[8], nw[8];
} PT;

static int pt_hit(const PT *T, uint64_t at, uint64_t n) {
    for (uint32_t k = 0; k < T->wn; k++) if (lap(at, n, T->nat[k], 8)) return 1;
    return lap(at, n, T->pslot0, 8 * (uint64_t)T->wn) || lap(at, n, T->P + 0x30, 0x18);
}
static inline int pt_read(const PT *T, uint64_t lim, uint64_t at, uint64_t n) {
    return UL(at, n) && (!T->wn || !pt_hit(T, at, n));
}

/* The lanes of `mask` of one element, in order, all elements before it
   being done. Returns 1 when the element is done but for publishing its
   filings, which T holds (pt_publish); 0 when it must be replayed by
   ov_element. With `blocks` the caller has read both lane blocks whole
   and `mask` holds the lanes whose two objects are not 0: every store is
   then kept off both blocks. */
static __attribute__((noinline)) int pair_lanes(const GluePairsCall *c, uint64_t lim, uint64_t a, uint64_t b,
                                                unsigned mask, int blocks, PT *T) {
    const uint8_t *W = c->mem.window;
    T->wn = 0;
    for (unsigned m = mask; m; m &= m - 1) {
        uint64_t j8 = 8 * (uint64_t)__builtin_ctz(m);
        if (!pt_read(T, lim, a + j8, 8)) return 0;
        uint64_t sa = ld8(window_at(W, lim, a + j8, 8));
        if (!sa) continue;
        if (!pt_read(T, lim, b + j8, 8)) return 0;
        uint64_t sb = ld8(window_at(W, lim, b + j8, 8));
        if (!sb) continue;
        if (!pt_read(T, lim, sa + 0x28, 8)) return 0;
        uint64_t ra = ld8(window_at(W, lim, sa + 0x28, 8));
        if (!pt_read(T, lim, ra + 0x17, 1)) return 0;
        if (!(*window_at(W, lim, ra + 0x17, 1) & 2)) continue;
        if (!pt_read(T, lim, sb + 0x28, 8)) return 0;
        uint64_t rb = ld8(window_at(W, lim, sb + 0x28, 8));
        if (!pt_read(T, lim, rb + 0x17, 1)) return 0;
        if (!(*window_at(W, lim, rb + 0x17, 1) & 2)) continue;
        uint64_t owner_cell = c->owner + 0x80;
        if (!pt_read(T, lim, owner_cell, 8)) return 0;
        uint64_t pool_cell = ld8(window_at(W, lim, owner_cell, 8));
        if (!pt_read(T, lim, pool_cell, 8)) return 0;
        uint64_t P = ld8(window_at(W, lim, pool_cell, 8));
        if (!T->wn) {
            if (!UL(P + 0x30, 8)) return 0;
            uint64_t counts = ld8(window_at(W, lim, P + 0x30, 8));
            T->P = P;
            T->pc = (int32_t)counts;
            T->capacity = (int32_t)(counts >> 32);
        }
        if (T->pc >= T->capacity) continue;
        if (!pt_read(T, lim, ra + 0x10, 4) || !pt_read(T, lim, rb + 0x10, 4)) return 0;
        uint64_t ids = ld4(window_at(W, lim, ra + 0x10, 4)) | (uint64_t)ld4(window_at(W, lim, rb + 0x10, 4)) << 32;
        uint64_t at = P + 0x30;
        if (!T->wn) {
            if (!UL(at, 0x18)) return 0;
            T->S2 = ld8(window_at(W, lim, at + 8, 8));
            T->head = ld8(window_at(W, lim, at + 16, 8));
        }
        uint64_t node = T->head;
        uint64_t slot = T->S2 + 8 * (uint64_t)(int64_t)T->pc;
        if (!UL(node, 8) || !UL(slot, 8) || lap(node, 8, at, 0x18) || lap(slot, 8, at, 0x18) || lap(slot, 8, node, 8))
            return 0;
        for (uint32_t k = 0; k < T->wn; k++)
            if (lap(node, 8, T->nat[k], 8) || lap(slot, 8, T->nat[k], 8)) return 0;
        if (T->wn && lap(node, 8, T->pslot0, 8 * (uint64_t)T->wn)) return 0;
        if (blocks && (lap(node, 8, a, 64) || lap(node, 8, b, 64) || lap(slot, 8, a, 64) || lap(slot, 8, b, 64) ||
                       lap(at, 0x18, a, 64) || lap(at, 0x18, b, 64)))
            return 0;
        if (!T->wn) T->pslot0 = slot;
        T->nat[T->wn] = node;
        T->nw[T->wn++] = ids;
        T->head = ld8(window_at(W, lim, node, 8));
        ++T->pc;
    }
    return 1;
}

static void pt_publish(const GluePairsCall *c, const PT *T) {
    GlueRun runs[8 + 3];
    uint32_t count = T->wn, pc = (uint32_t)T->pc;
    for (uint32_t k = 0; k < count; ++k)
        runs[k] = (GlueRun){T->nat[k], (const uint8_t *)&T->nw[k], 8};
    runs[count] = (GlueRun){T->pslot0, (const uint8_t *)T->nat, 8 * count};
    runs[count + 1] = (GlueRun){T->P + 0x30, (const uint8_t *)&pc, 4};
    runs[count + 2] = (GlueRun){T->P + 0x40, (const uint8_t *)&T->head, 8};
    c->mem.publish(c->mem.ctx, runs, count + 3);
}

/* The block's elements as the scan noted them: the lanes whose two objects
   are not 0 (as lane_bits gives them; 0 for an element with nothing to
   do), and the two blocks it read (0: none). */
typedef struct {
    uint16_t sel[BLK];
    uint64_t a[BLK], b[BLK];
} PB;

/* The state of one call. */
typedef struct {
    const GluePairsCall *c;
    uint64_t lim;
    uint64_t layer_offset; /* 1: the current layer is not read yet (1 is neither of the possible offsets) */
    uint64_t cells_known;  /* the cells below this index lie on known pages */
    unsigned lanes, select;
    int learning;          /* the pages of whatever is read are noted */
    PB N;
    PK K;
} PS;

/* Whether a store of the filings T holds (their nodes, their slots, the
   pool's fields from +0x30 on) lands on bytes the scan has read for the
   block's elements first .. last - 1 (their cells, at `cells`; their pair
   records; their lane blocks) or on the current layer's cell. Asked before
   T is published: memory is as the scan saw it. */
static __attribute__((noinline)) int pair_stale(const GluePairsCall *c, const uint8_t *W, const PB *N, uint64_t cells,
                                                unsigned first, unsigned last, const PT *T) {
    const uint64_t pool = T->P + 0x30, slots = T->pslot0, slot_bytes = 8 * (uint64_t)T->wn, node = T->nat[0];
    unsigned hit = lap(pool, 0x18, c->layer_cell, 8) | lap(slots, slot_bytes, c->layer_cell, 8) | lap(node, 8, c->layer_cell, 8);
    if (first < last) {
        uint64_t at = cells + 8 * first, n = 8 * (uint64_t)(last - first);
        hit |= lap(pool, 0x18, at, n) | lap(slots, slot_bytes, at, n) | lap(node, 8, at, n);
    }
    for (unsigned q = first; q < last; q++) {
        uint64_t e = ld8(W + cells + 8 * q), a = N->a[q], b = N->b[q];
        hit |= lap(pool, 0x18, e, 16) | lap(slots, slot_bytes, e, 16) | lap(node, 8, e, 16) |
               lap(pool, 0x18, a, 64) | lap(slots, slot_bytes, a, 64) | lap(node, 8, a, 64) |
               lap(pool, 0x18, b, 64) | lap(slots, slot_bytes, b, 64) | lap(node, 8, b, 64);
    }
    if (T->wn > 1) {
        /* the other nodes */
        for (uint32_t k = 1; k < T->wn; k++) {
            uint64_t other = T->nat[k];
            hit |= lap(other, 8, c->layer_cell, 8);
            if (first < last) hit |= lap(other, 8, cells + 8 * first, 8 * (uint64_t)(last - first));
            for (unsigned q = first; q < last; q++)
                hit |= lap(other, 8, ld8(W + cells + 8 * q), 16) | lap(other, 8, N->a[q], 64) | lap(other, 8, N->b[q], 64);
        }
    }
    return hit != 0;
}

/* Without a window that holds a page, every element is replayed. */
static __attribute__((noinline, cold)) int pairs_replayed(const GluePairsCall *c, GluePairsResult *res) {
    for (uint64_t j = 0; j < c->remaining; j++) {
        Ov o; o.m = &c->mem; o.nr = 0;
        if (!ov_element(&o, c, j)) {
            res->why = GLUE_WHY_ADDRESS;
            if (j == 0) return GLUE_DECLINED;
            res->done = j; return GLUE_PART;
        }
        ov_publish(&o);
    }
    res->why = GLUE_WHY_NONE;
    return GLUE_DONE;
}

/* The scan over slots k .. fast - 1 of a block whose cells are at `cells`
   (host) and lie on known pages; the current layer is read and a lane is
   selected. It stops at the first element it cannot take: something off
   the known pages (off the run when `by_run`: the run then holds every
   known page), or a body address of 0. A bit of *noted is set for each
   element with a lane to work on. */
static inline __attribute__((always_inline)) unsigned pair_scan(const uint8_t *W, const uint8_t *cells, unsigned k,
                                                                unsigned fast, const PK *K, int by_run,
                                                                uint64_t layer_offset, unsigned select, PB *N,
                                                                unsigned *noted) {
    const uint64_t run = K->run, run_16 = K->run_16, run_64 = K->run_64;
    unsigned mask = *noted;
    for (; k < fast; k++) {
        uint64_t e = ld8(cells + 8 * k);
        if (by_run ? __builtin_expect(e - run >= run_16, 0) : __builtin_expect(!known(K->tags, e, 16), 0)) break;
        uint64_t A = ld8(W + e), B = ld8(W + e + 8);
        if (__builtin_expect(!A, 0)) break;
        if (__builtin_expect(!B, 0)) break;
        uint64_t a = A + layer_offset, b = B + layer_offset;
        if (by_run) {
            if (__builtin_expect(a - run >= run_64, 0)) break;
            if (__builtin_expect(b - run >= run_64, 0)) break;
        } else {
            if (__builtin_expect(!known(K->tags, a, 64), 0)) break;
            if (__builtin_expect(!known(K->tags, b, 64), 0)) break;
        }
        unsigned sel = select & lane_bits2(W + a, W + b);
        N->sel[k] = (uint16_t)sel;
        N->a[k] = a; N->b[k] = b;
        mask |= (unsigned)(sel != 0) << k;
    }
    *noted = mask;
    return k;
}
static __attribute__((noinline)) unsigned pair_block(const uint8_t *W, const uint8_t *cells, unsigned k, unsigned fast,
                                                     PS *S, unsigned *noted) {
    if (S->K.span)
        return pair_scan(W, cells, k, fast, &S->K, 1, S->layer_offset, S->select, &S->N, noted);
    return pair_scan(W, cells, k, fast, &S->K, 0, S->layer_offset, S->select, &S->N, noted);
}

enum { EL_NOTED, EL_DONE, EL_WAIT, EL_STOP };

/* Element j, slot k of its block, in the loop's order where it has to be.
   EL_NOTED: slot k is set as the scan sets it. EL_DONE: the element is
   done, and published if it filed. EL_WAIT: something of it is off the
   known pages and `waiting` says an element before it waits for its lane
   work. EL_STOP: the routine faults in it; nothing of it is published. */
static __attribute__((noinline)) int pair_element(PS *S, uint64_t j, unsigned k, int waiting) {
    const GluePairsCall *c = S->c;
    const uint8_t *W = c->mem.window;
    const uint64_t lim = S->lim;
    PK *K = &S->K;
    uint64_t ca = c->cell + 8 * j;
    S->N.sel[k] = 0; S->N.a[k] = S->N.b[k] = 0;
    if (j >= S->cells_known) {
        if (waiting) return EL_WAIT;
        if (!UL(ca, 8)) goto replay;
        known_add(K, ca);
        known_add(K, ca + 7);
        if ((ca + 7) >> 12 < K->end_pages) S->cells_known = ((((ca + 7) >> 12) + 1) * 4096 - c->cell) / 8;
    }
    uint64_t e = ld8(W + ca);
    if (!known_16(K, e)) {
        if (waiting) return EL_WAIT;
        if (!UL(e, 16)) goto replay;
        known_add(K, e);
        known_add(K, e + 15);
    }
    uint64_t A = ld8(W + e), B = ld8(W + e + 8);
    if (!A || !B) return EL_DONE;
    if (S->layer_offset == 1) {
        if (waiting) return EL_WAIT;
        if (!UL(c->layer_cell, 8)) goto replay;
        S->layer_offset = ld4(window_at(W, lim, c->layer_cell, 4)) < 4 ? 0x38 + c->layer * 64 : 0x38;
    }
    if (!S->select) return EL_DONE;
    uint64_t a = A + S->layer_offset, b = B + S->layer_offset;
    unsigned sel;
    if (known_64(K, a) && known_64(K, b)) {
        sel = S->select & lane_bits2(W + a, W + b);
    } else {
        if (waiting) return EL_WAIT;
        /* A whole block is read only when it lies on one page, the page of
           the first lane the loop reads; a nonzero A lane has the loop
           read B. */
        if (!UL(a, 64) || (a & 4095) > 4096 - 64) goto lane_by_lane;
        known_add(K, a);
        sel = S->select & lane_bits(window_at(W, lim, a, 64));
        if (sel) {
            if (!UL(b, 64) || (b & 4095) > 4096 - 64) goto lane_by_lane;
            known_add(K, b);
            sel &= lane_bits(window_at(W, lim, b, 64));
        }
    }
    S->N.sel[k] = (uint16_t)sel; S->N.a[k] = a; S->N.b[k] = b;
    return EL_NOTED;
lane_by_lane: {
        PT T;
        if (pair_lanes(c, lim, a, b, S->lanes, 0, &T)) {
            if (T.wn) { pt_publish(c, &T); S->layer_offset = 1; }
            return EL_DONE;
        }
    }
replay: {
        /* nothing waits here: element j is the next in order */
        Ov o; o.m = &c->mem; o.nr = 0;
        if (!ov_element(&o, c, j)) return EL_STOP;
        ov_publish(&o);
        S->layer_offset = 1;
        return EL_DONE;
    }
}

enum { LEARN_END, LEARN_WARM, LEARN_ELEMENT, LEARN_NOTED };

static const uint8_t zero_lanes[64] __attribute__((aligned(64))) = {0};

/* Learning: elements from *at on, one at a time in the loop's order, the
   page of each read noted; *left counts them down. It ends at the call's
   end (LEARN_END), when *left is 0 (LEARN_WARM), at an element with lane
   work beyond looking at its lane's two records, which slot 0 then holds
   (LEARN_NOTED), or at an element for pair_element (LEARN_ELEMENT). */
static __attribute__((noinline)) int pair_learn(PS *S, uint64_t *at, unsigned *left_at) {
    const GluePairsCall *c = S->c;
    const uint8_t *W = c->mem.window;
    const uint64_t lim = S->lim, n = c->remaining, cell = c->cell, layer_offset = S->layer_offset;
    const unsigned select = S->select;
    uint64_t *const tags = S->K.tags;
    const uint64_t end_pages = S->K.end_pages;
    uint64_t first = S->K.first, last = S->K.last;
    uint64_t j = *at;
    unsigned left = *left_at;
    int stop = LEARN_END;
    if (layer_offset == 1 || !select) return j < n ? LEARN_ELEMENT : LEARN_END;
#define NOTE(where) do { \
        uint64_t page_ = (uint64_t)(where) >> 12; \
        if (__builtin_expect(page_ < end_pages, 1)) { \
            tags[page_ & (TAGS - 1)] = page_; \
            first = page_ < first ? page_ : first; \
            last = page_ > last ? page_ : last; \
        } \
    } while (0)
    for (; j < n; j++, left--) {
        if (!left) { stop = LEARN_WARM; break; }
        uint64_t ca = cell + 8 * j;
        stop = LEARN_ELEMENT;
        if (!UL(ca, 8)) break;
        if (__builtin_expect(j >= S->cells_known, 0)) {
            NOTE(ca);
            NOTE(ca + 7);
            if ((ca + 7) >> 12 < end_pages) S->cells_known = ((((ca + 7) >> 12) + 1) * 4096 - cell) / 8;
        }
        uint64_t e = ld8(window_at(W, lim, ca, 8));
        if (!UL(e, 16)) break;
        NOTE(e);
        if (__builtin_expect(((e ^ (e + 15)) >> 12) != 0, 0)) NOTE(e + 15);
        uint64_t A = ld8(window_at(W, lim, e, 8)), B = ld8(window_at(W, lim, e + 8, 8));
        stop = LEARN_END;
        if (!A) continue;
        if (!B) continue;
        stop = LEARN_ELEMENT;
        uint64_t a = A + layer_offset, b = B + layer_offset;
        /* A whole block is read only when it lies on one page, the page of
           the first lane the loop reads; a nonzero A lane has the loop
           read B (else the zeros are read in its place). */
        if (!UL(a, 64) || (a & 4095) > 4096 - 64) break;
        NOTE(a);
        unsigned sel = select & lane_bits(window_at(W, lim, a, 64));
        const int whole_b = UL(b, 64) && (b & 4095) <= 4096 - 64;
        if (__builtin_expect(sel && !whole_b, 0)) break;
        const uint64_t read_b = __builtin_unpredictable(sel != 0) ? b : a;
        NOTE(read_b);
        sel &= lane_bits(__builtin_unpredictable(sel != 0) ? W + b : zero_lanes);
        if (sel) {
            stop = LEARN_NOTED;
            S->N.sel[0] = (uint16_t)sel; S->N.a[0] = a; S->N.b[0] = b;
            uint64_t j8 = LANE_STEP * (uint64_t)__builtin_ctz(sel);
            uint64_t sa = ld8(W + a + j8), sb = ld8(W + b + j8);
            if (!UL(sa + 0x28, 8)) break;
            NOTE(sa + 0x28);
            NOTE(sa + 0x2f);
            uint64_t ra = ld8(window_at(W, lim, sa + 0x28, 8));
            if (!UL(ra + 0x10, 8) || (sel & (sel - 1))) break;
            NOTE(ra + 0x17);
            if (*window_at(W, lim, ra + 0x17, 1) & 2) {
                if (!UL(sb + 0x28, 8)) break;
                NOTE(sb + 0x28);
                NOTE(sb + 0x2f);
                uint64_t rb = ld8(window_at(W, lim, sb + 0x28, 8));
                if (!UL(rb + 0x10, 8)) break;
                NOTE(rb + 0x17);
                if (*window_at(W, lim, rb + 0x17, 1) & 2) break;
            }
        }
        stop = LEARN_END;
    }
#undef NOTE
    S->K.first = first; S->K.last = last;
    *at = j;
    *left_at = left;
    return stop;
}

enum { WORK_DONE, WORK_AGAIN, WORK_STOP };

/* The lane work of a block of `count` scanned elements, the first being
   element j0, in order. `noted` has a bit for each element with a lane
   whose two objects are not 0. WORK_DONE: all of it is done. WORK_AGAIN:
   done up to element *at - 1, whose filing changed memory under the
   elements scanned after it. WORK_STOP: the routine faults in element
   *at; nothing of it is published. */
static __attribute__((noinline)) int pair_work(PS *S, uint64_t j0, unsigned count, unsigned noted, uint64_t *at) {
    const GluePairsCall *c = S->c;
    const uint8_t *W = c->mem.window;
    const uint64_t lim = S->lim, cells = c->cell + 8 * j0;
    const PB *N = &S->N;
    for (; noted; noted &= noted - 1) {
        const unsigned p = (unsigned)__builtin_ctz(noted);
        const unsigned sel = N->sel[p];
        const uint64_t a = N->a[p], b = N->b[p];
        PT T;
        /* The first of its lanes; any other is rare. */
        uint64_t j8 = LANE_STEP * (uint64_t)__builtin_ctz(sel);
        uint64_t sa = ld8(W + a + j8), sb = ld8(W + b + j8);
        if (__builtin_expect(UL(sa + 0x28, 8), 1)) {
            uint64_t ra = ld8(window_at(W, lim, sa + 0x28, 8));
            if (__builtin_expect(UL(ra + 0x10, 8), 1) && __builtin_expect(!(sel & (sel - 1)), 1)) {
                if (!(*window_at(W, lim, ra + 0x17, 1) & 2)) continue;
                if (__builtin_expect(UL(sb + 0x28, 8), 1)) {
                    uint64_t rb = ld8(window_at(W, lim, sb + 0x28, 8));
                    if (__builtin_expect(UL(rb + 0x10, 8), 1)) {
                        if (!(*window_at(W, lim, rb + 0x17, 1) & 2)) continue;
                        /* One lane, both records active: the filing, when
                           nothing about it is out of the way. */
                        uint64_t owner_cell = c->owner + 0x80;
                        if (__builtin_expect(UL(owner_cell, 8), 1)) {
                            uint64_t pool_cell = ld8(window_at(W, lim, owner_cell, 8));
                            if (__builtin_expect(UL(pool_cell, 8), 1)) {
                                uint64_t fields = ld8(window_at(W, lim, pool_cell, 8)) + 0x30;
                                if (__builtin_expect(UL(fields, 0x18), 1)) {
                                    uint64_t counts = ld8(window_at(W, lim, fields, 8));
                                    int32_t pc = (int32_t)counts;
                                    if (pc >= (int32_t)(counts >> 32)) continue;
                                    uint64_t node = ld8(window_at(W, lim, fields + 16, 8));
                                    uint64_t slot = ld8(window_at(W, lim, fields + 8, 8)) + 8 * (uint64_t)(int64_t)pc;
                                    if (__builtin_expect(UL(node, 8) && UL(slot, 8) &&
                                                         !(lap(node, 8, fields, 0x18) | lap(slot, 8, fields, 0x18) |
                                                           lap(slot, 8, node, 8) | lap(node, 8, a, 64) | lap(node, 8, b, 64) |
                                                           lap(slot, 8, a, 64) | lap(slot, 8, b, 64) |
                                                           lap(fields, 0x18, a, 64) | lap(fields, 0x18, b, 64)), 1)) {
                                        T.wn = 1;
                                        T.P = fields - 0x30;
                                        T.pslot0 = slot;
                                        T.pc = pc + 1;
                                        T.nat[0] = node;
                                        T.nw[0] = ld4(window_at(W, lim, ra + 0x10, 4)) |
                                                  (uint64_t)ld4(window_at(W, lim, rb + 0x10, 4)) << 32;
                                        T.head = ld8(window_at(W, lim, node, 8));
                                        if (S->learning) {
                                            known_add(&S->K, owner_cell); known_add(&S->K, owner_cell + 7);
                                            known_add(&S->K, pool_cell); known_add(&S->K, pool_cell + 7);
                                            known_add(&S->K, fields); known_add(&S->K, fields + 0x17);
                                            known_add(&S->K, node); known_add(&S->K, node + 7);
                                            known_add(&S->K, slot); known_add(&S->K, slot + 7);
                                        }
                                        goto filed;
                                    }
                                }
                            }
                        }
                    }
                }
            }
        }
        if (pair_lanes(c, lim, a, b, LANE_LIST(sel), 1, &T)) {
            if (!T.wn) continue;
        filed:;
            int stale = pair_stale(c, W, N, cells, p + 1, count, &T);
            pt_publish(c, &T);
            if (!stale) continue;
        } else {
            Ov o; o.m = &c->mem; o.nr = 0;
            *at = j0 + p;
            if (!ov_element(&o, c, j0 + p)) return WORK_STOP;
            ov_publish(&o);
        }
        /* Memory changed under the elements scanned after this one: they are scanned again. */
        S->layer_offset = 1;
        *at = j0 + p + 1;
        return WORK_AGAIN;
    }
    return WORK_DONE;
}

int glue_pairs(const GluePairsCall *c, GluePairsResult *res) {
    const uint8_t *W = c->mem.window;
    if (c->remaining == 0 || c->remaining > 0x80000000u) { res->why = GLUE_WHY_COUNT; return GLUE_DECLINED; }
    const uint64_t lim = c->mem.end > GLUE_LOW + 0x1000 ? c->mem.end - GLUE_LOW : 0;
    if (!lim) return pairs_replayed(c, res);
    const uint64_t n = c->remaining;
    PS S;
    S.c = c; S.lim = lim;
    S.layer_offset = 1;
    S.cells_known = 0;
    S.lanes = c->lanes & 0xff;
    S.select = LANE_SELECT(S.lanes);
    S.learning = 1;
    memset(S.K.tags, 0xff, sizeof S.K.tags); /* no page has this number */
    S.K.end_pages = c->mem.end >> 12;
    S.K.run = S.K.span = S.K.run_16 = S.K.run_64 = S.K.pages = 0;
    S.K.first = UINT64_MAX; /* no page has this number either */
    S.K.last = 0;
    unsigned learn = LEARN_N; /* elements to go on learning for */
    uint64_t j0 = 0;
    while (j0 < n) {
        unsigned count, k = 0, noted = 0; /* bit k: slot k of the block has a lane to work on */
        const uint64_t pages = S.K.pages;
        if (S.learning) {
            int stop = pair_learn(&S, &j0, &learn);
            if (stop == LEARN_END) break;
            if (stop == LEARN_WARM) { S.learning = 0; known_run(&S.K); continue; }
            count = 1;
            if (stop == LEARN_NOTED) { noted = 1; k = 1; }
        } else {
            count = n - j0 > BLK ? BLK : (unsigned)(n - j0);
        }
        while (k < count) {
            if (!S.learning && S.layer_offset != 1 && S.select && S.cells_known > j0) {
                const unsigned fast = S.cells_known - j0 < count ? (unsigned)(S.cells_known - j0) : count;
                if (k < fast) k = pair_block(W, W + c->cell + 8 * j0, k, fast, &S, &noted);
                if (k == count) break;
            }
            /* Element j0 + k has something off the known pages (or the
               layer is not read yet, or no lane is selected): that is read
               in the loop's order, when no element before it waits for its
               lane work. */
            int did = pair_element(&S, j0 + k, k, noted != 0);
            if (did == EL_WAIT) break;
            if (did == EL_STOP) {
                res->why = GLUE_WHY_ADDRESS;
                if (j0 + k == 0) return GLUE_DECLINED;
                res->done = j0 + k; return GLUE_PART;
            }
            noted |= (unsigned)(S.N.sel[k] != 0) << k;
            k++;
        }
        /* Slot k and what follows it is not scanned. */
        uint64_t next = j0 + k;
        if (noted && pair_work(&S, j0, k, noted, &next) == WORK_STOP) {
            res->why = GLUE_WHY_ADDRESS;
            if (next == 0) return GLUE_DECLINED;
            res->done = next; return GLUE_PART;
        }
        j0 = next;
        if (!S.learning && S.K.pages != pages) known_run(&S.K);
    }
    res->why = GLUE_WHY_NONE;
    return GLUE_DONE;
}
