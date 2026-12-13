/* Synthetic host calls. The game and Vulkan are not linked. */
#include "../../nvn_records.h"
#include <setjmp.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>

typedef struct { uint64_t x[32]; } Ctx;
typedef void (*Handler)(Ctx *, void *);
typedef struct { const char *name; Handler fn; } nvn_impl;
typedef int32_t LONG;
typedef int SRWLOCK;
#define SRWLOCK_INIT 0
#define U64(i) c->x[i]
#define RET(v) (c->x[0] = (uint64_t)(v))
#define NV(name) static void n_##name(Ctx *c)
#define HOS_SPACE_END 1024
static uint8_t window[HOS_SPACE_END];
static void *hos_guest_range(uint64_t a, size_t n) {
    if (a >= sizeof window || n > sizeof window - a) abort();
    return window + a;
}
static void AcquireSRWLockExclusive(int *p) { if ((*p)++) abort(); }
static void ReleaseSRWLockExclusive(int *p) { if (--*p) abort(); }
#ifndef _WIN32
#define _strdup strdup
#endif
static unsigned reported, initialized, compared, count;
static int strict;
static int env_on(const char *key) { return !strcmp(key, "HOS_NVN_STRICT") && strict; }
static void hos_log(const char *fmt, ...) {
    if (strstr(fmt, "native NVN layer")) ++initialized;
    if (strstr(fmt, "not implemented")) ++reported;
}
static jmp_buf failed;
static void die(const char *fmt, ...) { (void)fmt; longjmp(failed, 1); }
static void first(Ctx *c, void *u) { if (u) abort(); RET(42); }
static void last(Ctx *c, void *u) { if (u) abort(); RET(99); }
static const nvn_impl impls[] = {
    {"nvnZ", last}, {"nvnFirst", first}, {"nvnAlsoFirst", first},
};
static struct { Handler fn; void *user; } calls[540];
static uint64_t hos_hostcall(const char *name, Handler fn, void *user) {
    if (count == 540 || (user && name != user)) abort();
    calls[count].fn = fn;
    calls[count].user = user;
    return ++count;
}
static int compare_name(const char *a, const char *b) { ++compared; return strcmp(a, b); }
#define strcmp compare_name
uint64_t nvn_native_proc(const char *name);
#include "cut/nvn_procedures.inc"
#undef strcmp

#define CHECK(x) do { if (!(x)) { fprintf(stderr, "FAIL:%d %s\n", __LINE__, #x); return 1; } } while (0)
int main(int argc, char **argv) {
    strict = argc > 1 && !strcmp(argv[1], "strict");
    Ctx c = {{0}};
    n_nvnDeviceGetProcAddress(&c);
    CHECK(!c.x[0] && count == 0);
    memset(window, 'z', sizeof window);
    memcpy(window + sizeof window - 9, "nvnFirst", 9);
    c.x[1] = sizeof window - 9;
    n_nvnDeviceGetProcAddress(&c);
    CHECK(c.x[0] == 1 && calls[0].fn == first);
    CHECK(nvn_native_proc("nvnZ") == 2 && calls[1].fn == last);
    CHECK(nvn_native_proc("nvnAlsoFirst") == 3 && calls[2].fn == first);
    char out[256];
    CHECK(!*guest_name(0, out, sizeof out) && !*guest_name(UINT64_MAX, out, sizeof out));
    CHECK(!*guest_name(1, out, sizeof out));
    window[256] = 0;
    CHECK(strlen(guest_name(1, out, sizeof out)) == 255);
    window[sizeof window - 1] = 'z';
    c.x[1] = sizeof window - 9;
    n_nvnDeviceGetProcAddress(&c);
    CHECK(c.x[0] == 4 && !*(const char *)calls[3].user);
    CHECK(initialized == 1 && !reported);
    if (strict) {
        if (!setjmp(failed)) { calls[3].fn(&c, calls[3].user); CHECK(0); }
        CHECK(!reported);
        return 0;
    }
    char name[80];
    for (unsigned i = 0; i < 520; ++i) {
        snprintf(name, sizeof name, "%c%s%u", 0xff, i % 2 ? "InitializeNext" : "initialize", i);
        CHECK(nvn_native_proc(name) == i + 5);
    }
    CHECK(!reported && count == 524 && initialized == 1);
    compared = 0;
    for (unsigned i = 0; i < 520; ++i) {
        snprintf(name, sizeof name, "%c%s%u", 0xff, i % 2 ? "InitializeNext" : "initialize", i);
        CHECK(nvn_native_proc(name) == i + 5);
        CHECK(!strcmp(calls[i + 4].user, name));
        for (int j = 0; j < 2; ++j) {
            c.x[0] = 123;
            calls[i + 4].fn(&c, calls[i + 4].user);
            CHECK(c.x[0] == i % 2);
        }
    }
    printf("procedure comparisons: %u C strcmp calls on 520 repeats\n", compared);
    CHECK(reported == 512 && count == 524 && nvn_native_proc("nvnFirst") == 1 && count == 524);
    return 0;
}
