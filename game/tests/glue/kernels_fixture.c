#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include "glue_kernels.h"

static const char *what = "";
static int trial;
#define CHECK(x) do { \
    if (!(x)) { \
        fprintf(stderr, "FAIL:%d %s (%s, trial %d)\n", __LINE__, #x, what, trial); \
        exit(EXIT_FAILURE); \
    } \
} while (0)

static uint64_t rs = 0x9e3779b97f4a7c15ull;
static uint32_t rnd(void) { rs ^= rs << 13; rs ^= rs >> 7; rs ^= rs << 17; return (uint32_t)(rs >> 16); }
static uint64_t digest = 1469598103934665603ull;
static void dig(const void *p, size_t n) { for (size_t i = 0; i < n; i++) digest = (digest ^ ((const uint8_t *)p)[i]) * 1099511628211ull; }

enum { COARSE, FINE, EDGE, KINDS };
static const char *const KIND[KINDS] = {"coarse", "fine", "edge"};

/* coarse: a multiple of 1/4 in [-8, 8]; fine: a full fraction in (-64, 64) */
static float value(int kind) {
    if (kind == COARSE) return (float)((int)(rnd() % 65) - 32) / 4.0f;
    return ((float)(rnd() & 0xffffff) / 8388608.0f - 1.0f) * (float)(1 + rnd() % 64);
}
static void put(uint8_t *p, int n, int kind) { for (int i = 0; i < n; i++) { const float f = value(kind); memcpy(p + 4 * i, &f, 4); } }

static const uint32_t EDGES[] = {0x7fc00000u, 0xffc00000u, 0x7f800001u, 0x7fa00000u, 0x7f800000u, 0xff800000u, 0x00000001u,
                                 0x807fffffu, 0x00400000u, 0x00800000u, 0x80800000u, 0x7f7fffffu, 0x71000000u, 0x0e000000u,
                                 0x00000000u, 0x80000000u, 0x20000000u, 0x5f000000u};
static void edge_into(uint8_t *p, int n) {
    for (int k = 1 + (int)(rnd() % 2); k > 0; k--) {
        const uint32_t e = EDGES[rnd() % (sizeof EDGES / sizeof EDGES[0])];
        memcpy(p + 4 * (rnd() % (uint32_t)n), &e, 4);
    }
}

#define MEM 512
static uint8_t mem[MEM], before[MEM];
static long calls[3][KINDS], done[3][KINDS];

static void fill(void) { for (int i = 0; i < MEM; i++) mem[i] = (uint8_t)rnd(); }
static uint32_t fpsr_in(void) { static const uint32_t F[] = {0x00u, 0x10u, 0x9fu, 0x08000010u, 0x80u}; return F[rnd() % 5]; }

/* a call's result against the interface: done, the output alone written and status bits only ORed in; declined, nothing */
static void after(int k, int kind, int r, size_t out, size_t len, uint32_t fpsr0, uint32_t fpsr) {
    calls[k][kind]++;
    CHECK(r == 0 || r == 1);
    if (!r) {
        CHECK(memcmp(mem, before, MEM) == 0);
        CHECK(fpsr == fpsr0);
    } else {
        for (size_t i = 0; i < MEM; i++)
            if (i < out || i >= out + len) CHECK(mem[i] == before[i]);
        CHECK((fpsr & fpsr0) == fpsr0);
        CHECK((fpsr & ~(fpsr0 | 0x9fu)) == 0);
        done[k][kind]++;
        dig(mem + out, len);
        dig(&fpsr, 4);
    }
    dig(&r, sizeof r);
    if (kind == COARSE) CHECK(r == 1);
}

/* the output's place: apart from the inputs, or on one of them (its start, or across it) */
static size_t out_at(size_t apart, size_t input, size_t span) {
    switch (rnd() % 4) {
    case 0: return input;
    case 1: return input + 4 * (rnd() % (uint32_t)(span / 4));
    default: return apart;
    }
}

static void quat(int kind) {
    what = "quaternion";
    fill();
    const size_t m = 8 + rnd() % 8;
    put(mem + m, 12, kind);
    if (rnd() % 4 == 0) { const float z = 0.0f; memcpy(mem + m + 4 * (rnd() % 12), &z, 4); }
    if (kind == EDGE) edge_into(mem + m, 12);
    const size_t out = out_at(256 + rnd() % 8, m, 48);
    const int fz = (int)(rnd() & 1);
    uint32_t fpsr = fpsr_in();
    const uint32_t fpsr0 = fpsr;
    memcpy(before, mem, MEM);
    const int r = glue_quat_801c0d7c(mem + m, mem + out, fz, &fpsr);
    after(0, kind, r, out, 16, fpsr0, fpsr);
}

static void box(int kind) {
    what = "box";
    fill();
    const size_t xf = 8 + rnd() % 8, bx = 128 + rnd() % 8, half = 224 + rnd() % 4, bias = 240 + rnd() % 4;
    put(mem + xf, 19, kind);
    /* a box: hi = lo + a non-negative extent, a lane swapped now and then (empty, or lane 3 only) */
    float b[8];
    for (int i = 0; i < 4; i++) {
        const float lo = value(kind), ext = value(kind);
        b[i] = lo;
        b[i + 4] = lo + (ext < 0.0f ? -ext : ext);
        if (rnd() % 8 == 0) { const float t = b[i]; b[i] = b[i + 4]; b[i + 4] = t; }
    }
    if (rnd() % 2) { b[3] = 0.0f; b[7] = 0.0f; }   /* (lane 3 zero, as in the game's boxes: the zero bounds) */
    memcpy(mem + bx, b, 32);
    const float hb[4] = {0.5f, 0.5f, 0.0f, 0.0f};
    if (kind == COARSE || rnd() % 2) {
        memcpy(mem + half, hb, 8);
        memcpy(mem + bias, hb + 2, 8);
    } else {
        put(mem + half, 2, kind);
        put(mem + bias, 2, kind);
    }
    if (kind == EDGE) {
        switch (rnd() % 3) {
        case 0: edge_into(mem + xf, 19); break;
        case 1: edge_into(mem + bx, 8); break;
        default: edge_into(mem + (rnd() & 1 ? half : bias), 2);
        }
    }
    size_t out = out_at(288 + rnd() % 8, bx, 32);
    if (rnd() % 8 == 0) out = bx - 4 * (1 + rnd() % 7);   /* (across the box from below) */
    const int fz = (int)(rnd() & 1);
    uint32_t fpsr = fpsr_in();
    const uint32_t fpsr0 = fpsr;
    memcpy(before, mem, MEM);
    const int r = glue_aabb_80825860(mem + xf, mem + bx, mem + out, mem + half, mem + bias, fz, &fpsr);
    after(1, kind, r, out, 32, fpsr0, fpsr);
}

static void point(int kind) {
    what = "point";
    fill();
    const size_t xf = 8 + rnd() % 8, p = 128 + rnd() % 8, half = 192 + rnd() % 4;
    put(mem + xf, 12, kind);
    put(mem + p, 4, kind);
    const float h[2] = {0.5f, 0.5f};
    if (kind == COARSE || rnd() % 2) memcpy(mem + half, h, 8);
    else put(mem + half, 2, kind);
    if (kind == EDGE) {
        if (rnd() & 1) edge_into(mem + xf, 12);
        else edge_into(mem + p, 4);
    }
    const size_t out = rnd() & 1 ? out_at(256 + rnd() % 8, xf, 48) : out_at(256 + rnd() % 8, p, 16);
    const int fz = (int)(rnd() & 1);
    uint32_t fpsr = fpsr_in();
    const uint32_t fpsr0 = fpsr;
    memcpy(before, mem, MEM);
    const int r = glue_qst_80171890(mem + xf, mem + p, mem + out, mem + half, fz, &fpsr);
    after(2, kind, r, out, 16, fpsr0, fpsr);
}

uint64_t glue_kernel_digest(void) {
    const int trials = 20000;
    for (trial = 0; trial < trials; trial++) {
        for (int kind = 0; kind < KINDS; kind++) {
            quat(kind);
            box(kind);
            point(kind);
        }
    }
    static const char *const NAME[3] = {"quaternion", "box", "point"};
    for (int k = 0; k < 3; k++) {
        printf("calls %s", NAME[k]);
        for (int kind = 0; kind < KINDS; kind++) printf(" %s %ld/%ld", KIND[kind], done[k][kind], calls[k][kind]);
        printf("\n");
    }
    return digest;
}
