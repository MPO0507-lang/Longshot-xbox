/* Exercise the real startup queue with mutable inputs and no window or renderer. */
#include "../../nvn_records.h"
#include <stdarg.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>

typedef int32_t LONG;
typedef int SRWLOCK;
#define SRWLOCK_INIT 0
#define AcquireSRWLockExclusive(p) ((void)++*(p))
#define ReleaseSRWLockExclusive(p) ((void)--*(p))
#define InterlockedExchange(p, n) ((void)(*(p) = (n)))

enum { ROUNDS = 205, BYTES = 1024 + 3 * 128 + 64 };
static unsigned calls, logs, lookups, held = 1;
static void check(int ok, int line) {
    if (!ok) { fprintf(stderr, "early call %u failed at line %d\n", calls, line); exit(1); }
}
#define REQUIRE(x) check(!!(x), __LINE__)
static int env_on(const char *k) { REQUIRE(!strcmp(k, "HOS_TEXELS_KEEP_CORE")); return 0; }
static int hos_vcore_away(void) { REQUIRE(held); held = 0; return 1; }
static void hos_vcore_back(void) { REQUIRE(!held); held = 1; }
static void hos_log(const char *fmt, ...) {
    va_list args;
    va_start(args, fmt);
    REQUIRE(va_arg(args, size_t) == ROUNDS * 6);
    REQUIRE(va_arg(args, size_t) == ROUNDS);
    va_end(args);
    ++logs;
}
int nvn_fmt_bpb(int f, int *bw, int *bh) {
    REQUIRE(f == 0x25);
    ++lookups;
    *bw = *bh = 1;
    return 4;
}
static void registered(int id, const nvn_tex *t, const nvn_view *v) {
    unsigned i = calls / 6;
    REQUIRE(calls % 6 == 0 && id == (int)i && t->serial == i);
    REQUIRE(i & 1 ? v && v->base_level == i : !v);
    ++calls;
}
static void sampled(int id, const nvn_samp_par *s) {
    REQUIRE(calls % 6 == 1 && id == (int)(calls / 6) && s->lod_bias == (float)id);
    REQUIRE(s->minf == (uint8_t)id && s->lod_snap == -(float)id);
    ++calls;
}
static void size_changed(int n) { REQUIRE(calls % 6 == 2 && n == (int)(calls / 6) + 10); ++calls; }
static void released(const nvn_tex *t) { REQUIRE(calls % 6 == 3 && t->serial == calls / 6); ++calls; }
static void created(const nvn_tex *t) { REQUIRE(calls % 6 == 4 && t->serial == calls / 6); ++calls; }
static void uploaded(const nvn_tex *t, unsigned level, unsigned layer, const NVNcopyRegion *r, const uint8_t *src,
                     size_t row, size_t image) {
    unsigned i = calls / 6;
    if (i == ROUNDS) {
        REQUIRE(!held && *src == 0xee);
    } else {
        REQUIRE(held && calls % 6 == 5 && t->serial == i && level == i && layer == i + 1);
        REQUIRE(r->width == 16 && r->height == 4 && r->depth == 2 && row == 128 && image == 1024);
        for (unsigned j = 0; j < BYTES; ++j) REQUIRE(src[j] == (uint8_t)(i + j));
    }
    ++calls;
}
#define wgr_nvn_register_texture registered
#define wgr_nvn_register_sampler sampled
#define wgr_nvn_set_texture_pool_size size_changed
#define wgr_nvn_texture_released released
#define wgr_nvn_write_texels uploaded
static struct {
    __typeof__(registered) *nvn_register_texture;
    __typeof__(sampled) *nvn_register_sampler;
    __typeof__(size_changed) *nvn_set_texture_pool_size;
    __typeof__(released) *nvn_texture_released;
    __typeof__(created) *nvn_texture_created;
    __typeof__(uploaded) *nvn_write_texels;
} api = {registered, sampled, size_changed, released, created, uploaded}, *vk;
#include "cut/nvn_early_calls.inc"

int main(void) {
    uint8_t bytes[BYTES];
    nvn_tex t = {.d.format = 0x25};
    nvn_view view = {0};
    nvn_samp_par sampler = {0};
    NVNcopyRegion region = {.width = 16, .height = 4, .depth = 2};
    for (unsigned i = 0; i < ROUNDS; ++i) {
        for (unsigned j = 0; j < BYTES; ++j) bytes[j] = (uint8_t)(i + j);
        t.serial = i;
        sampler.lod_bias = (float)i;
        sampler.minf = (uint8_t)i;
        sampler.lod_snap = -(float)i;
        view.base_level = (uint8_t)i;
        rx_nvn_register_texture(i, &t, i & 1 ? &view : NULL);
        rx_nvn_register_sampler(i, &sampler);
        rx_nvn_set_texture_pool_size(i + 10);
        rx_nvn_texture_released(&t);
        rx_nvn_texture_created(&t);
#ifdef A64_RUNTIME
        rx_nvn_write_texels_checked(&t, i, i + 1, &region, bytes, 128, 1024, sizeof bytes);
#else
        rx_nvn_write_texels(&t, i, i + 1, &region, bytes, 128, 1024);
#endif
    }
    memset(bytes, 0xee, sizeof bytes);
    t.serial = UINT64_MAX;
    region.width = 3;
    REQUIRE(!calls && !started);
    vk = &api;
    flush_early();
    REQUIRE(started && calls == ROUNDS * 6 && logs == 1);
    REQUIRE(!keep_descriptor(2, 1, NULL, NULL, NULL));
    rx_nvn_write_texels(&t, 0, 0, &region, bytes, 128, 1024);
    REQUIRE(calls == ROUNDS * 6 + 1 && held);
    printf("startup: %u calls, %u format lookups\n", calls, lookups);
#ifdef A64_RUNTIME
    REQUIRE(lookups == 0);
#else
    REQUIRE(lookups == ROUNDS);
#endif
    return 0;
}
