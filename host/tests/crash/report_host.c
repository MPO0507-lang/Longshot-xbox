/* The CRASH lines' host part (host/mkw_glue.c report_crash, cut out: cuts.toml report_crash): the host registers the
   fault left and the code bytes around rip. Linux's crash record keeps no host context (hos_crash_record.c copies
   Windows' CONTEXT only), so without these lines a Linux crash in lifted code says where it was and never with what: a
   player's 0xc0000005 at a raw guest address could not be told apart into "the base register lost" and "the address
   register held another value". Built twice on any host: -DFIXTURE_LINUX=0 runs the cut's Windows side (the unwind
   walk), -DFIXTURE_LINUX=1 its Linux side (glibc's backtrace), each with the stand-ins below. No game. */
#include <stdarg.h>
#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#if FIXTURE_LINUX   /* (after the C library's headers: only the cut code sees the platform chosen here) */
#undef _WIN32
#elif !defined _WIN32
#define _WIN32 1
#endif

#define CHECK(x) do { if (!(x)) { fprintf(stderr, "FAIL %s:%d: %s\n%s", scenario, __LINE__, #x, logs); exit(1); } } while (0)

typedef long LONG;
typedef unsigned long DWORD;
typedef unsigned long long DWORD64;
typedef uintptr_t ULONG_PTR;
typedef void *HMODULE;
typedef const char *LPCSTR;
#define WINAPI
#define MAX_PATH 260
#define EXCEPTION_CONTINUE_SEARCH 0
#define GET_MODULE_HANDLE_EX_FLAG_FROM_ADDRESS 4
#define GET_MODULE_HANDLE_EX_FLAG_UNCHANGED_REFCOUNT 2
typedef struct { DWORD ExceptionCode, NumberParameters; ULONG_PTR ExceptionInformation[15]; } EXCEPTION_RECORD;
typedef struct {   /* (Windows' CONTEXT's general registers, in its order: Rax to R15, as win32_posix.c fills it on Linux) */
    DWORD64 Rax, Rcx, Rdx, Rbx, Rsp, Rbp, Rsi, Rdi, R8, R9, R10, R11, R12, R13, R14, R15, Rip;
    DWORD EFlags;
} CONTEXT;
typedef struct { EXCEPTION_RECORD *ExceptionRecord; CONTEXT *ContextRecord; } EXCEPTION_POINTERS;
typedef struct { uint64_t x[32]; } Ctx;
#define A64_MEM ((uint8_t *)(uintptr_t)0x100000000000ull)

static const char *scenario = "";
static char logs[16384];

void hos_log(const char *fmt, ...) {
    const size_t n = strlen(logs);
    va_list a;
    va_start(a, fmt);
    vsnprintf(logs + n, sizeof logs - n - 1, fmt, a);
    va_end(a);
    strcat(logs, "\n");
}
static void record_exception(EXCEPTION_POINTERS *info) { (void)info; }
static int hos_log_crash_begin(void) { return 1; }
static void hos_log_crash_end(void) {}
void hos_hostcall_crash_stats(void) {}
static Ctx *thread_ctx;   /* (hos_ctx's answer: NULL a host thread; the guest part after is other checks') */
static Ctx *hos_ctx(void) { return thread_ctx; }
static void *hos_self(void) { return NULL; }
static const char *hos_thread_name(void *t) { (void)t; return "fixture"; }
static uint64_t peek_guest(uint64_t a) { (void)a; return 0; }
static int GetModuleHandleExA(DWORD flags, LPCSTR at, HMODULE *m) { (void)flags, (void)at; *m = NULL; return 0; }
static DWORD GetModuleFileNameA(HMODULE m, char *out, DWORD cap) { (void)m, (void)out, (void)cap; return 0; }
#ifdef _WIN32
typedef struct { uint64_t lo, hi; } StackRange;
static StackRange own_stack(void) { StackRange r = {0, 0}; return r; }
static int unwind_step(CONTEXT *ctx, StackRange s) { (void)ctx, (void)s; return 0; }
#else
typedef struct { const char *dli_fname; void *dli_fbase; } Dl_info;
static int backtrace(void **pcs, int n) { (void)pcs, (void)n; return 0; }
static int dladdr(const void *p, Dl_info *d) { (void)p, (void)d; return 0; }
#endif

#include "hos_crash_host.h"
#include "cut/report_crash.inc"

/* two pages of known bytes (byte i of the pair holds i & 0xff), rip somewhere in them */
static _Alignas(4096) unsigned char code[8192];

static void crash(uint64_t rip, uint64_t fault) {
    EXCEPTION_RECORD rec;
    memset(&rec, 0, sizeof rec);
    rec.ExceptionCode = 0xc0000005u, rec.NumberParameters = 2, rec.ExceptionInformation[0] = 1;
    rec.ExceptionInformation[1] = (ULONG_PTR)fault;
    CONTEXT c;   /* (each register a value of its own: the line that names it must show that one) */
    c.Rax = 0x1111111111111111ull, c.Rcx = 0x2222222222222222ull, c.Rdx = 0x3333333333333333ull;
    c.Rbx = 0x00001000000000f0ull, c.Rsp = 0x00007ffc12345670ull, c.Rbp = 0x00007ffc123456a0ull;
    c.Rsi = 0x000000008079e138ull, c.Rdi = 0x0000100000000000ull, c.R8 = 0x0000000000000008ull;
    c.R9 = 0x0000000000000009ull, c.R10 = 0x00000000000000aaull, c.R11 = 0x00000000000000bbull;
    c.R12 = 0x0000000000000ccdull, c.R13 = 0x00000000dddddddull, c.R14 = 0x0eeeeeeeeeeeeeeeull;
    c.R15 = 0xfffffffffffffff1ull, c.Rip = rip, c.EFlags = 0x10246;
    EXCEPTION_POINTERS info = {&rec, &c};
    logs[0] = 0;
    CHECK(report_crash(&info) == EXCEPTION_CONTINUE_SEARCH);
}

/* "<name>" then spaces then the value's 16 hex digits, on a CRASH line */
static int shows(const char *name, unsigned long long value) {
    char want[24];
    snprintf(want, sizeof want, "%016llx", value);
    for (const char *p = strstr(logs, name); p; p = strstr(p + 1, name)) {
        if (p > logs && p[-1] != ' ') continue;
        const char *v = p + strlen(name);
        if (*v != ' ') continue;
        while (*v == ' ') v++;
        if (!strncmp(v, want, 16) && (v[16] == ' ' || v[16] == '\n')) return 1;
    }
    return 0;
}

static void registers_shown(void) {
    static const struct { const char *name; unsigned long long v; } r[] = {
        {"rax", 0x1111111111111111ull}, {"rcx", 0x2222222222222222ull}, {"rdx", 0x3333333333333333ull},
        {"rbx", 0x00001000000000f0ull}, {"rsp", 0x00007ffc12345670ull}, {"rbp", 0x00007ffc123456a0ull},
        {"rsi", 0x000000008079e138ull}, {"rdi", 0x0000100000000000ull}, {"r8", 8}, {"r9", 9}, {"r10", 0xaa},
        {"r11", 0xbb}, {"r12", 0xccd}, {"r13", 0xdddddddull}, {"r14", 0x0eeeeeeeeeeeeeeeull}, {"r15", 0xfffffffffffffff1ull},
    };
    for (size_t i = 0; i < sizeof r / sizeof r[0]; i++) {
        if (!shows(r[i].name, r[i].v)) fprintf(stderr, "no %s\n", r[i].name);
        CHECK(shows(r[i].name, r[i].v));
    }
    CHECK(strstr(logs, "eflags 00010246"));
}

int main(int argc, char **argv) {
    (void)argc, (void)argv;
    for (int i = 0; i < (int)sizeof code; i++) code[i] = (unsigned char)i;

    scenario = "a fault in the middle of a page: every register, the guest context, then 16 bytes each side of rip";
    static Ctx guest;   /* (all 0: the guest part's dumps skip it) */
    thread_ctx = &guest;
    const uint64_t mid = (uint64_t)(uintptr_t)&code[0x40];
    crash(mid, 0x8079e228);
    registers_shown();
    CHECK(shows("rip", mid));
    CHECK(shows("ctx", (uint64_t)(uintptr_t)&guest));
    thread_ctx = NULL;
    CHECK(strstr(logs, "CRASH: host code at rip-16: 30 31 32 33 34 35 36 37 38 39 3a 3b 3c 3d 3e 3f | "
                       "40 41 42 43 44 45 46 47 48 49 4a 4b 4c 4d 4e 4f\n"));
    CHECK(strstr(logs, "CRASH: exception 0xc0000005 (write 0x8079e228,"));   /* (the line before, unchanged) */
    CHECK(strstr(logs, "CRASH: exception") < strstr(logs, "CRASH: host code"));

    scenario = "rip 4 bytes into its page: only that page's bytes (the one before may not be mapped)";
    crash((uint64_t)(uintptr_t)&code[4096 + 4], 0x10);
    registers_shown();
    CHECK(strstr(logs, "CRASH: host code at rip-4: 00 01 02 03 | 04 05 06 07 08 09 0a 0b 0c 0d 0e 0f 10 11 12 13\n"));

    scenario = "rip 3 bytes before its page's end: only up to it";
    crash((uint64_t)(uintptr_t)&code[4096 - 3], 0x10);
    CHECK(strstr(logs, "CRASH: host code at rip-16: ed ee ef f0 f1 f2 f3 f4 f5 f6 f7 f8 f9 fa fb fc | fd fe ff\n"));

    scenario = "a jump to a bad address (the fault on rip's page): the registers, no code read";
    crash(0x10, 0x10);   /* (a read of rip's page here would crash this check) */
    registers_shown();
    CHECK(shows("rip", 0x10));
    CHECK(!strstr(logs, "CRASH: host code"));
    CHECK(shows("ctx", 0));   /* (a host thread: none) */

    scenario = "a fault elsewhere on rip's page: no code read either";
    crash((uint64_t)(uintptr_t)&code[0x40], (uint64_t)(uintptr_t)&code[0x800]);
    registers_shown();
    CHECK(!strstr(logs, "CRASH: host code"));

    printf("report_host: the host registers and the code around rip in the CRASH lines\n");
    return 0;
}
