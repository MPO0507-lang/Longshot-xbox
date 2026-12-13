/* nvnDeviceGetWindowOriginMode and GetDepthMode (host/nvn_native.c, cut) answer what the game set, NVN's defaults before
   (they were missing from the proc table: the stub's 0 drew a mod's overlay upside down). */
#include "../../nvn_records.h"
#include <setjmp.h>
#include <stdatomic.h>
#include <stdio.h>
#include <string.h>
typedef long LONG;
static LONG InterlockedExchange(volatile LONG *p, LONG v) { LONG o = *p; *p = v; return o; }
static unsigned warnings;
static void hos_log(const char *f, ...) { warnings += strstr(f, "prepared shaders") != NULL; }
static int env_on(const char *name) { return !strcmp(name, "HOS_NVN_DEVINFO_LOG"); }
static jmp_buf failed;
static void die(const char *fmt, ...) { longjmp(failed, 1); }
typedef struct { uint64_t x[32]; } Ctx;
static _Alignas(8) uint8_t mem[256];
static void *gw(uint64_t a, uint64_t n) {
    if (a >= sizeof mem || n > sizeof mem - a) die("guest window");
    return mem + a;
}
#define NVN_OBJ_MIN 1
#define HOS_TICK_HZ 31250000ULL
static uint64_t now;
static uint64_t hos_ticks(void) { return now; }
#define RET(v) (c->x[0] = (uint64_t)(v))
#define NV(name) static void n_##name(Ctx *c)
#include "cut/nvn_device_modes.inc"
#define CALL(fn, a1) (c = (Ctx){{0x10, (a1)}}, fn(&c), c.x[0])
#define CHECK(x) do { if (!(x)) { fprintf(stderr, "FAIL:%d %s\n", __LINE__, #x); return 1; } } while (0)
int main(void) {
    memset(mem, 0xa5, sizeof mem);
    CHECK(nvn_depth_minus_w());
    Ctx c = {{0x80, UINT64_C(0x1111111180000001)}};
    n_nvnDeviceBuilderSetDefaults(&c);
    nvn_dev_builder *b = (nvn_dev_builder *)(mem + 0x80);
    CHECK(!b->flags && mem[0x84] == 0xa5);
    n_nvnDeviceBuilderSetFlags(&c);
    c = (Ctx){{0x10, 0x80}};
    n_nvnDeviceInitialize(&c);
    nvn_dev *d = (nvn_dev *)(mem + 0x10);
    CHECK(c.x[0] == 1 && d->magic == NVN_MAGIC('D','E','V',0) && d->flags == 0x80000001 && mem[0x20] == 0xa5);
    CHECK(CALL(n_nvnDeviceGetWindowOriginMode, 0) == 0 && CALL(n_nvnDeviceGetDepthMode, 0) == 0);
    CALL(n_nvnDeviceSetWindowOriginMode, 1);   /* (upper left, as the game sets it) */
    CALL(n_nvnDeviceSetDepthMode, 1);          /* (near = 0) */
    CHECK(CALL(n_nvnDeviceGetWindowOriginMode, 0) == 1 && CALL(n_nvnDeviceGetDepthMode, 0) == 1);
    CHECK(!nvn_depth_minus_w() && warnings == 1);
    CALL(n_nvnDeviceSetDepthMode, 1);
    CALL(n_nvnDeviceSetDepthMode, 0);
    CHECK(CALL(n_nvnDeviceGetDepthMode, 0) == 0 && nvn_depth_minus_w() && warnings == 2);
    uint32_t hash = 2166136261u;
    for (unsigned i = 0; i < 192; ++i) {
        c = (Ctx){{0x10, i, 0x40}};
        n_nvnDeviceGetInteger(&c);
        uint32_t v;
        memcpy(&v, mem + 0x40, sizeof v);
        hash = (hash ^ v) * 16777619u;
        CHECK(c.x[0] == 0x10 && mem[0x3f] == 0xa5 && mem[0x44] == 0xa5);
    }
    CHECK(hash == 0x22714a2e);  /* all 192 answers in the pinned C table, including 231.40 */
    if (!setjmp(failed)) {
        c = (Ctx){{0x10, 192, 0x40}};
        n_nvnDeviceGetInteger(&c);
        CHECK(0);
    }
    for (unsigned i = 0; i < 4096; ++i) {
        now = i < 24 ? i : i < 48 ? UINT64_MAX - (i - 24) : i * UINT64_C(0x9e3779b97f4a7c15);
        NVNcounterData data = {~now, now};
        memcpy(mem + 0x60, &data, sizeof data);
        CHECK(CALL(n_nvnDeviceGetCurrentTimestampInNanoseconds, 0) == now * 32);
        CHECK(CALL(n_nvnDeviceGetTimestampInNanoseconds, 0x60) == (uint64_t)((__uint128_t)now * 625 / 12));
    }
    CHECK(CALL(n_nvnDeviceGetImageHandle, UINT32_MAX) == UINT64_MAX);
    CHECK(CALL(n_nvnDeviceGetSeparateTextureHandle, UINT32_MAX) == UINT64_MAX);
    CHECK(CALL(n_nvnDeviceGetTexelFetchHandle, UINT32_MAX) == UINT64_MAX);
    CHECK(CALL(n_nvnDeviceGetSeparateSamplerHandle, UINT32_MAX) == UINT64_MAX << 20);
#if defined(A64_RUNTIME) && !defined(LS_NVN_C)
    /* A full unaligned report is valid. Truncated spans must fail before reading or writing. */
    NVNcounterData odd = {0, 12};
    memcpy(mem + 0x61, &odd, sizeof odd);
    CHECK(CALL(n_nvnDeviceGetTimestampInNanoseconds, 0x61) == 625);
    if (!setjmp(failed)) {
        CALL(n_nvnDeviceGetTimestampInNanoseconds, 0xf1);
        CHECK(0);
    }
    if (!setjmp(failed)) {
        c = (Ctx){{0x10, 0, 0xfd}};
        n_nvnDeviceGetInteger(&c);
        CHECK(0);
    }
    if (!setjmp(failed)) {
        c = (Ctx){{0xf4, 0x80}};
        n_nvnDeviceInitialize(&c);
        CHECK(0);
    }
    CHECK(mem[0xf4] == 0xa5 && mem[0xfd] == 0xa5);
#endif
    CALL(n_nvnDeviceFinalize, 0);
    CHECK(!d->magic && d->flags == b->flags && d->origin == 1 && nvn_depth_minus_w());
    puts("device queries: 192 limits, 4096 pairs of timestamps, mode changes and signed ids");
    return 0;
}
