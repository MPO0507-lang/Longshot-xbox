/* glue_loops.c: host kernels for the physics glue's item walk and pair loop (SPEC.md). */
#include "glue_loops.h"
#include <string.h>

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

/* ---------- fast path: optimistic, batched, verified ---------- */
/* Stores are kept pending and published once; a bitmap of 8-byte granules marks the bytes stored so far, the fixed
   reads (world fields, pool cell, other object) and the pool's fields. Every read whose value steers the loop is
   tested against it before use; a marked granule gets an exact test, and a real overlap (or an unusable address)
   sends that one iteration through the exact path above. */
#define NBITS 8192
#define NW (NBITS / 64)
#define CH 64

static inline uint64_t ld8(const uint8_t *p) { uint64_t v; memcpy(&v, p, 8); return v; }
static inline uint32_t ld4(const uint8_t *p) { uint32_t v; memcpy(&v, p, 4); return v; }
static inline int lap(uint64_t a, uint64_t n, uint64_t b, uint64_t m) { return a < b + m && b < a + n; }

/* nonzero when a granule of [a, a+n) is marked (n <= 0x38) */
static inline uint64_t bm_get(const uint64_t *bm, uint64_t a, uint64_t n) {
    uint64_t g = a >> 3, len = ((a + n - 1) >> 3) - g + 1;
    uint64_t k = g & (NBITS - 1), w = k >> 6, s = k & 63, m = ((uint64_t)1 << len) - 1;
    uint64_t r = bm[w] & (m << s);
    if (__builtin_expect(s + len > 64, 0)) r |= bm[(w + 1) & (NW - 1)] & (m >> (64 - s));
    return r;
}
static inline void bm_set(uint64_t *bm, uint64_t a, uint64_t n) {
    uint64_t g = a >> 3, len = ((a + n - 1) >> 3) - g + 1;
    uint64_t k = g & (NBITS - 1), w = k >> 6, s = k & 63, m = ((uint64_t)1 << len) - 1;
    bm[w] |= m << s;
    if (__builtin_expect(s + len > 64, 0)) bm[(w + 1) & (NW - 1)] |= m >> (64 - s);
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
    const uint8_t *W;
    uint64_t lim; /* end - GLUE_LOW */
    int nst;
    uint64_t sta[8], stn[8];
    uint8_t have_f, have_pool, have_O, gA, gB, gT, gD, gE;
    uint32_t f, oid;
    uint64_t P;
    int32_t ni, icap, pc, pcap;
    uint64_t S, ihead, S2, nhead;
    uint32_t tag;
    uint32_t cr, ci, cn, crun;            /* committed counts */
    uint32_t wr, wi, wis, wn, wps, wrun;  /* working counts */
    uint64_t islot0, pslot0;
    uint64_t rR[CH]; uint32_t rid[CH]; uint8_t rfl[CH];
    uint64_t iat[CH]; uint64_t iw[CH][3];
    uint64_t nat[2 * CH]; uint64_t nw[2 * CH];
    GlueRun runs[5 * CH + 8];
    uint64_t pf[5];
    uint64_t bm[NW];
} FI;

#define US(F, at, n) ((uint64_t)(at) - GLUE_LOW <= (F)->lim - (n))
#define UL(at, n) ((uint64_t)(at) - GLUE_LOW <= lim - (n))

static int fi_exr(const FI *F, uint64_t a, uint64_t n) {
    for (uint32_t k = 0; k < F->wr; k++)
        if (lap(a, n, F->rR[k] + 0x10, 4) || lap(a, n, F->rR[k] + 0x17, 1)) return 1;
    for (uint32_t k = 0; k < F->wi; k++) if (lap(a, n, F->iat[k], 0x18)) return 1;
    if (F->wis && lap(a, n, F->islot0, 8 * (uint64_t)F->wis)) return 1;
    for (uint32_t k = 0; k < F->wn; k++) if (lap(a, n, F->nat[k], 8)) return 1;
    if (F->wps && lap(a, n, F->pslot0, 8 * (uint64_t)F->wps)) return 1;
    if (F->have_pool && lap(a, n, F->P + 8, 0x40)) return 1;
    return 0;
}
static int fi_exs(const FI *F, uint64_t a, uint64_t n) {
    for (int k = 0; k < F->nst; k++) if (lap(a, n, F->sta[k], F->stn[k])) return 1;
    return fi_exr(F, a, n);
}
#define FCHK(F, a, n) (bm_get((F)->bm, (a), (n)) && fi_exr((F), (a), (n)))
static inline int fi_ins(FI *F, uint64_t a, uint64_t n) {
    if (bm_get(F->bm, a, n) && fi_exs(F, a, n)) return 0;
    bm_set(F->bm, a, n);
    return 1;
}
static int fi_static(FI *F, uint64_t a, uint64_t n) {
    if (!US(F, a, n) || FCHK(F, a, n) || F->nst == 8) return 0;
    bm_set(F->bm, a, n);
    F->sta[F->nst] = a; F->stn[F->nst++] = n;
    return 1;
}
static int fi_pool(FI *F) {
    uint64_t o = F->c->owner + 0x80;
    if (!fi_static(F, o, 8)) return 0;
    uint64_t C = ld8(F->W + o);
    if (!fi_static(F, C, 8)) return 0;
    uint64_t P = ld8(F->W + C);
    if (bm_get(F->bm, P + 8, 0x40) && fi_exs(F, P + 8, 0x40)) return 0;
    bm_set(F->bm, P + 8, 0x40);
    F->P = P; F->have_pool = 1;
    return 1;
}
static void fi_reset(FI *F) {
    F->nst = 0;
    F->have_f = F->have_pool = F->have_O = F->gA = F->gB = F->gT = F->gD = F->gE = 0;
    F->cr = F->ci = F->cn = F->crun = F->wr = F->wi = F->wis = F->wn = F->wps = F->wrun = 0;
    memset(F->bm, 0, sizeof F->bm);
}
static inline void fi_run(FI *F, uint64_t at, const void *b, uint32_t n) {
    GlueRun *r = &F->runs[F->wrun++];
    r->at = at; r->bytes = b; r->n = n;
}
static void fi_flush(FI *F) {
    F->wrun = F->crun;
    if (F->ci) {
        fi_run(F, F->islot0, F->iat, 8 * F->ci);
        F->pf[0] = (uint32_t)F->ni; F->pf[1] = F->ihead; F->pf[2] = F->tag;
        fi_run(F, F->P + 0x08, &F->pf[0], 4);
        fi_run(F, F->P + 0x18, &F->pf[1], 8);
        fi_run(F, F->P + 0x28, &F->pf[2], 4);
    }
    if (F->cn) {
        fi_run(F, F->pslot0, F->nat, 8 * F->cn);
        F->pf[3] = (uint32_t)F->pc; F->pf[4] = F->nhead;
        fi_run(F, F->P + 0x30, &F->pf[3], 4);
        fi_run(F, F->P + 0x40, &F->pf[4], 8);
    }
    if (F->wrun) F->c->mem.publish(F->c->mem.ctx, F->runs, F->wrun);
    F->cr = F->ci = F->cn = F->crun = F->wr = F->wi = F->wis = F->wn = F->wps = F->wrun = 0;
}

static inline int fi_file(FI *F, const uint64_t lim, uint32_t first, uint32_t second) {
    const uint8_t *W = F->W;
    if (!F->gE) {
        if (!UL(F->P + 0x38, 16)) return 0;
        F->S2 = ld8(W + F->P + 0x38); F->nhead = ld8(W + F->P + 0x40); F->gE = 1;
    }
    uint64_t node = F->nhead;
    if (!UL(node, 8)) return 0;
    if (bm_get(F->bm, node, 8) && fi_exs(F, node, 8)) return 0;
    bm_set(F->bm, node, 8);
    uint64_t nx = ld8(W + node);
    uint64_t sl = F->S2 + 8 * (uint64_t)(int64_t)F->pc;
    if (F->wn == 0) F->pslot0 = sl;
    uint32_t k = F->wn++;
    F->nat[k] = node; F->nw[k] = first | (uint64_t)second << 32;
    fi_run(F, node, &F->nw[k], 8);
    if (!UL(sl, 8) || !fi_ins(F, sl, 8)) return 0;
    F->wps++;
    F->nhead = nx; F->pc++;
    return 1;
}

static inline int fi_item(FI *F, const uint64_t lim, uint64_t E, uint64_t *next) {
    const GlueItemsCall *c = F->c;
    const uint8_t *W = F->W;
    if (!UL(E + 8, 0x28) || FCHK(F, E + 8, 0x28)) return 0;
    uint64_t R = ld8(W + E + 0x28);
    if (!UL(R + 0x10, 0x11)) return 0;
    /* the record: its reads [R+0x14, R+0x21) and its stores (R+0x10, R+0x17), checked and marked at once */
    if (bm_get(F->bm, R + 0x10, 0x11) && (fi_exr(F, R + 0x14, 0xd) || fi_exs(F, R + 0x10, 4) || fi_exs(F, R + 0x17, 1)))
        return 0;
    bm_set(F->bm, R + 0x10, 8);
    uint32_t rk = F->wr++;
    F->rR[rk] = R;
    fi_run(F, R + 0x10, &F->rid[rk], 4);
    fi_run(F, R + 0x17, &F->rfl[rk], 1);
    uint32_t period = W[R + 0x14];
    int active;
    if (period <= 1) active = (int)period;
    else {
        if (!F->have_f) {
            if (!fi_static(F, c->owner + 0x440, 4)) return 0;
            F->f = ld4(W + c->owner + 0x440); F->have_f = 1;
        }
        uint64_t M = divm[period];
        active = (uint64_t)(uint32_t)(F->f - W[R + 0x15]) * M <= M - 1;
    }
    if (!active) {
        F->rid[rk] = c->idle_id;
        F->rfl[rk] = W[R + 0x17] & 0xfd;
    } else {
        uint32_t id;
        uint32_t kind = W[E + 0x22];
        uint32_t h = (kind & 1) ? 0x8000 : 0xfffe;
        if (kind & 2) h = 0;
        if (!F->have_pool && !fi_pool(F)) return 0;
        uint64_t P = F->P;
        uint8_t marked = W[R + 0x17];
        if (!F->gA) {
            if (!UL(P + 8, 8)) return 0;
            F->ni = (int32_t)ld4(W + P + 8); F->icap = (int32_t)ld4(W + P + 0xc); F->gA = 1;
        }
        if (F->ni >= F->icap) id = 0xffffffffu;
        else {
            uint32_t style = W[R + 0x16], group = W[R + 0x20];
            if (!F->gB) {
                if (!UL(P + 0x10, 16)) return 0;
                F->S = ld8(W + P + 0x10); F->ihead = ld8(W + P + 0x18); F->gB = 1;
            }
            uint64_t I = F->ihead;
            if (!UL(I, 0x18)) return 0;
            if (bm_get(F->bm, I, 0x18) && (fi_exr(F, I, 8) || fi_exs(F, I, 0x18))) return 0;
            bm_set(F->bm, I, 0x18);
            uint64_t inx = ld8(W + I);
            uint64_t sl = F->S + 8 * (uint64_t)(int64_t)F->ni;
            if (F->wi == 0) F->islot0 = sl;
            uint32_t k = F->wi++;
            F->iat[k] = I;
            fi_run(F, I, F->iw[k], 0x18);
            if (!UL(sl, 8) || !fi_ins(F, sl, 8)) return 0;
            F->wis++;
            if (!F->gT) {
                if (!UL(P + 0x28, 4)) return 0;
                F->tag = ld4(W + P + 0x28); F->gT = 1;
            }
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
        if (!F->gD) {
            if (!UL(P + 0x30, 8)) return 0;
            F->pc = (int32_t)ld4(W + P + 0x30); F->pcap = (int32_t)ld4(W + P + 0x34); F->gD = 1;
        }
        if (F->pc < F->pcap) {
            if (!F->have_O) {
                if (!fi_static(F, c->other_cell, 8)) return 0;
                uint64_t O = ld8(W + c->other_cell);
                if (!fi_static(F, O + 0x10, 4)) return 0;
                F->oid = ld4(W + O + 0x10); F->have_O = 1;
            }
            if (!fi_file(F, lim, F->oid, id)) return 0;
        }
        if (c->second_pair && F->pc < F->pcap && !fi_file(F, lim, id, c->self_id)) return 0;
    }
    if (FCHK(F, E + 8, 0x28) && (fi_exr(F, E + 8, 8) || fi_exr(F, E + 0x20, 1))) return 0;
    uint32_t kk = W[E + 0x20];
    uint64_t nx = ld8(W + E + 8);
    uint64_t L = kk < 8 ? c->slots + (uint64_t)kk * c->slot_stride : c->slots;
    *next = nx == L ? 0 : nx;
    return 1;
}

int glue_items(const GlueItemsCall *c, GlueItemsResult *res) {
    if (c->count == 0 || c->count > 0x80000000u) { res->why = GLUE_WHY_COUNT; return GLUE_DECLINED; }
    FI F;
    F.c = c; F.W = c->mem.window; F.lim = c->mem.end > GLUE_LOW + 0x1000 ? c->mem.end - GLUE_LOW : 0;
    fi_reset(&F);
    uint64_t E = c->entry;
    for (uint32_t i = 0; i < c->count; i++) {
        int32_t s_ni = F.ni, s_pc = F.pc; uint64_t s_ih = F.ihead, s_nh = F.nhead; uint32_t s_tag = F.tag;
        uint64_t nx = 0;
        if (F.lim && fi_item(&F, F.lim, E, &nx)) {
            F.cr = F.wr; F.ci = F.wi; F.cn = F.wn; F.crun = F.wrun;
            if (F.cr == CH || F.cn > 2 * CH - 2) fi_flush(&F);
            E = nx;
            continue;
        }
        F.ni = s_ni; F.pc = s_pc; F.ihead = s_ih; F.nhead = s_nh; F.tag = s_tag;
        F.wr = F.cr; F.wi = F.wis = F.ci; F.wn = F.wps = F.cn; F.wrun = F.crun;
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
/* A coarse mask of 256-byte blocks holding pending stores: a store [s, s+n) marks the blocks of [s-15, s+n), so a read
   of at most 16 bytes that overlaps it starts in a marked block. */
static inline int blk_hit(const uint64_t *blk, uint64_t a) {
    uint64_t k = (a >> 8) & 1023;
    return (int)(blk[k >> 6] >> (k & 63) & 1);
}
static inline void blk_mark(uint64_t *blk, uint64_t a, uint64_t n) {
    for (uint64_t b = (a - 15) >> 8, e = (a + n - 1) >> 8;; b++) {
        uint64_t k = b & 1023;
        blk[k >> 6] |= (uint64_t)1 << (k & 63);
        if (b == e) break;
    }
}
#define PCH 256
typedef struct {
    int nst;
    uint64_t sta[4], stn[4];
    uint32_t wn, wps;
    uint64_t pslot0, P;
    int pool_marked;
    uint64_t nat[PCH], nw[PCH];
    uint64_t bm[NW];
} FP;

static int fp_exr(const FP *F, uint64_t a, uint64_t n) {
    for (uint32_t k = 0; k < F->wn; k++) if (lap(a, n, F->nat[k], 8)) return 1;
    if (F->wps && lap(a, n, F->pslot0, 8 * (uint64_t)F->wps)) return 1;
    if (F->pool_marked && lap(a, n, F->P + 0x30, 0x18)) return 1;
    return 0;
}
static int fp_exs(const FP *F, uint64_t a, uint64_t n) {
    for (int k = 0; k < F->nst; k++) if (lap(a, n, F->sta[k], F->stn[k])) return 1;
    return fp_exr(F, a, n);
}

int glue_pairs(const GluePairsCall *c, GluePairsResult *res) {
    if (c->remaining == 0 || c->remaining > 0x80000000u) { res->why = GLUE_WHY_COUNT; return GLUE_DECLINED; }
    const uint8_t *W = c->mem.window;
    const uint64_t lim = c->mem.end > GLUE_LOW + 0x1000 ? c->mem.end - GLUE_LOW : 0;
    const uint64_t cell = c->cell, owner = c->owner, lay64 = c->layer * 64;
    const uint32_t lanes = c->lanes & 0xff;
    /* the lane slots the mask selects span [jlo8, jlo8 + jspan) of a lane block */
    const uint64_t jlo8 = lanes ? 8 * (uint64_t)__builtin_ctz(lanes) : 0;
    const uint64_t jspan = lanes ? 8 * (uint64_t)(31 - __builtin_clz(lanes)) + 8 - jlo8 : 0;
    FP F;
    uint64_t i = 0, n = c->remaining;
restart:
    F.nst = 0; F.wn = F.wps = 0; F.pool_marked = 0;
    {
        int have_layer = 0, have_pool = 0, gD = 0, gE = 0, bm_ready = 0;
        uint64_t cur = 0, P = 0, S2 = 0, nhead = 0;
        uint64_t blk[16];
        memset(blk, 0, sizeof blk);
        int32_t pc = 0, pcap = 0;
        uint32_t cn = 0;
        uint64_t c_pc = 0, c_nh = 0;
#define PUS(at, k) ((uint64_t)(at) - GLUE_LOW <= lim - (k))
#define PCHK(at, k) (blk_hit(blk, (at)) && bm_get(F.bm, (at), (k)) && fp_exr(&F, (at), (k)))
#define PREAD(at, k) do { if (!PUS(at, k) || PCHK(at, k)) goto slow; } while (0)
#define PSTATIC(at, k) do { if (!PUS(at, k) || PCHK(at, k)) goto slow; \
        F.sta[F.nst] = (at); F.stn[F.nst++] = (k); if (bm_ready) bm_set(F.bm, (at), (k)); } while (0)
#define PINS(at, k) do { if (bm_get(F.bm, (at), (k)) && fp_exs(&F, (at), (k))) goto slow; bm_set(F.bm, (at), (k)); \
        blk_mark(blk, (at), (k)); } while (0)
        if (!lim) goto slow_noflush;
        const int cells_ok = PUS(cell + 8 * i, 8 * (n - i));
        for (; i < n; i++) {
            uint64_t ca = cell + 8 * i;
            if (!cells_ok && !PUS(ca, 8)) goto slow;
            if (PCHK(ca, 8)) goto slow;
            uint64_t e = ld8(W + ca);
            PREAD(e, 16);
            uint64_t A = ld8(W + e), B = ld8(W + e + 8);
            if (!A || !B) continue;
            if (!have_layer) {
                PSTATIC(c->layer_cell, 8);
                cur = ld8(W + c->layer_cell); have_layer = 1;
            }
            uint64_t a = A + 0x38, b = B + 0x38;
            if ((uint32_t)cur < 4) { a += lay64; b += lay64; }
            if (!lanes) continue;
            /* every lane read of this element checked at once while nothing is filed in it */
            uint64_t la = a + jlo8, lb = b + jlo8;
            int pre = PUS(la, jspan) && PUS(lb, jspan) &&
                      !(blk_hit(blk, la) | blk_hit(blk, la + jspan - 8) | blk_hit(blk, lb) | blk_hit(blk, lb + jspan - 8));
            for (uint32_t m = lanes; m; m &= m - 1) {
                uint64_t j8 = 8 * (uint64_t)__builtin_ctz(m);
                uint64_t pa = a + j8, pb = b + j8;
                if (!pre) PREAD(pa, 8);
                uint64_t sa = ld8(W + pa);
                if (!sa) continue;
                if (!pre) PREAD(pb, 8);
                uint64_t sb = ld8(W + pb);
                if (!sb) continue;
                PREAD(sa + 0x28, 8);
                uint64_t ra = ld8(W + sa + 0x28);
                PREAD(ra + 0x17, 1);
                if (!(W[ra + 0x17] & 2)) continue;
                PREAD(sb + 0x28, 8);
                uint64_t rb = ld8(W + sb + 0x28);
                PREAD(rb + 0x17, 1);
                if (!(W[rb + 0x17] & 2)) continue;
                if (!have_pool) {
                    PSTATIC(owner + 0x80, 8);
                    uint64_t C = ld8(W + owner + 0x80);
                    PSTATIC(C, 8);
                    P = ld8(W + C); have_pool = 1;
                }
                if (!gD) {
                    if (!PUS(P + 0x30, 8)) goto slow;
                    pc = (int32_t)ld4(W + P + 0x30); pcap = (int32_t)ld4(W + P + 0x34); gD = 1;
                }
                if (pc >= pcap) continue;
                PREAD(ra + 0x10, 4);
                PREAD(rb + 0x10, 4);
                uint32_t ida = ld4(W + ra + 0x10), idb = ld4(W + rb + 0x10);
                /* file (ida, idb) */
                if (!bm_ready) {
                    memset(F.bm, 0, sizeof F.bm);
                    for (int k = 0; k < F.nst; k++) bm_set(F.bm, F.sta[k], F.stn[k]);
                    bm_ready = 1;
                }
                if (!F.pool_marked) {
                    for (int k = 0; k < F.nst; k++) if (lap(P + 0x30, 0x18, F.sta[k], F.stn[k])) goto slow;
                    if (bm_get(F.bm, P + 0x30, 0x18) && fp_exr(&F, P + 0x30, 0x18)) goto slow;
                    bm_set(F.bm, P + 0x30, 0x18);
                    F.P = P; F.pool_marked = 1;
                    blk_mark(blk, P + 0x30, 0x18);
                }
                if (!gE) {
                    if (!PUS(P + 0x38, 16)) goto slow;
                    S2 = ld8(W + P + 0x38); nhead = ld8(W + P + 0x40); gE = 1;
                }
                uint64_t node = nhead;
                PREAD(node, 8);
                uint64_t nx = ld8(W + node);
                PINS(node, 8);
                uint64_t sl = S2 + 8 * (uint64_t)(int64_t)pc;
                if (F.wn == 0) F.pslot0 = sl;
                F.nat[F.wn] = node; F.nw[F.wn++] = ida | (uint64_t)idb << 32;
                if (!PUS(sl, 8)) goto slow;
                PINS(sl, 8);
                F.wps++;
                nhead = nx; pc++;
                pre = 0;
            }
            cn = F.wn; c_pc = (uint32_t)pc; c_nh = nhead;
            if (cn > PCH - 8) {
                /* publish what is done and go on with an empty pending list */
                i++;
                goto flush_restart;
            }
        }
        /* done: publish */
        {
            GlueRun runs[PCH + 4]; uint32_t nr = 0;
            uint64_t pf[2] = {(uint32_t)pc, nhead};
            for (uint32_t k = 0; k < cn; k++) { runs[nr].at = F.nat[k]; runs[nr].bytes = (const uint8_t *)&F.nw[k]; runs[nr++].n = 8; }
            if (cn) {
                runs[nr].at = F.pslot0; runs[nr].bytes = (const uint8_t *)F.nat; runs[nr++].n = 8 * cn;
                runs[nr].at = P + 0x30; runs[nr].bytes = (const uint8_t *)&pf[0]; runs[nr++].n = 4;
                runs[nr].at = P + 0x40; runs[nr].bytes = (const uint8_t *)&pf[1]; runs[nr++].n = 8;
                c->mem.publish(c->mem.ctx, runs, nr);
            }
        }
        res->why = GLUE_WHY_NONE;
        return GLUE_DONE;
    flush_restart:
    slow:
        {
            /* publish the completed elements (their pool state is the state before element i) */
            GlueRun runs[PCH + 4]; uint32_t nr = 0;
            uint64_t pf[2] = {c_pc, c_nh};
            for (uint32_t k = 0; k < cn; k++) { runs[nr].at = F.nat[k]; runs[nr].bytes = (const uint8_t *)&F.nw[k]; runs[nr++].n = 8; }
            if (cn) {
                runs[nr].at = F.pslot0; runs[nr].bytes = (const uint8_t *)F.nat; runs[nr++].n = 8 * cn;
                runs[nr].at = P + 0x30; runs[nr].bytes = (const uint8_t *)&pf[0]; runs[nr++].n = 4;
                runs[nr].at = P + 0x40; runs[nr].bytes = (const uint8_t *)&pf[1]; runs[nr++].n = 8;
                c->mem.publish(c->mem.ctx, runs, nr);
            }
        }
    }
slow_noflush:
    ;
    goto slow_elem;
slow_elem:
    if (i >= n) { res->why = GLUE_WHY_NONE; return GLUE_DONE; }
    {
        Ov o; o.m = &c->mem; o.nr = 0;
        if (!ov_element(&o, c, i)) {
            res->why = GLUE_WHY_ADDRESS;
            if (i == 0) return GLUE_DECLINED;
            res->done = i; return GLUE_PART;
        }
        ov_publish(&o);
        i++;
    }
    goto restart;
}
