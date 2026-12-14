/* Race several finishers for one draw, then exercise the two independent log limits. */
#include <windows.h>
#include "../../nvn_records.h"
#include "c_check.h"
#include <stdlib.h>
#include <string.h>

typedef struct { int unused; } Ctx;
static Ctx command, other;
static int64_t now;
static int draws, recordings, calls, reads, ready;
static const char *thread_name = "worker";
static const char *setting(const char *key) {
    if (!strcmp(key, "HOS_NVN_WATCH_DRAW")) { ++reads; return "73,1"; }
    return "worker";
}
static int64_t hos_now_ns(void) { return now; }
static Ctx *hos_self(void) { return &command; }
static const char *hos_thread_name(Ctx *c) { (void)c; return thread_name; }
static void guest_chain(Ctx *c, char *out, size_t cap) { (void)c; (void)cap; *out = 0; }
static void hos_log(const char *fmt, ...) {
    int *counter = strstr(fmt, "watched recording") ? &calls : strstr(fmt, "draw's recording") ? &recordings : &draws;
    __atomic_fetch_add(counter, 1, __ATOMIC_RELAXED);
}
#define P(i) ((void *)c)
#define getenv setting
#include "cut/nvn_watch_draw.inc"
#undef getenv

enum { WORKERS = 4 };
#ifdef _WIN32
static DWORD WINAPI finish(void *arg)
#else
static void *finish(void *arg)
#endif
{
    __atomic_fetch_add(&ready, 1, __ATOMIC_RELEASE);
    while (__atomic_load_n(&ready, __ATOMIC_ACQUIRE) != WORKERS) {}
    watch_recording(arg, 42);
    unsigned n = __atomic_load_n(&nwatch_handles, __ATOMIC_ACQUIRE);
    watch_handle_called(arg, 42, "called", n);
    return 0;
}

int main(void) {
    watch_draw(&command, 73);
    now = 1000000000;
    thread_name = "loader";
    watch_draw(&command, 73);
    thread_name = "worker";
    watch_draw(&command, 72);
    CHECK(!draws && reads == 1);
    watch_draw(&command, 73);
    watch_recording(&other, 17);
    CHECK(draws == 1 && !recordings);
#ifdef _WIN32
    HANDLE t[WORKERS];
    for (int i = 0; i < WORKERS; ++i)
        if (!(t[i] = CreateThread(NULL, 0, finish, &command, 0, NULL))) return 1;
    if (WaitForMultipleObjects(WORKERS, t, TRUE, INFINITE) != WAIT_OBJECT_0) return 1;
    for (int i = 0; i < WORKERS; ++i) CloseHandle(t[i]);
#else
    pthread_t t[WORKERS];
    for (int i = 0; i < WORKERS; ++i) if (pthread_create(t+i, NULL, finish, &command)) return 1;
    for (int i = 0; i < WORKERS; ++i) if (pthread_join(t[i], NULL)) return 1;
#endif
    CHECK(recordings == 1 && calls == WORKERS);
    for (int i = 0; i < 80; ++i) {
        watch_draw(&command, 73);
        watch_recording(&command, 42);
    }
    CHECK(draws == 60 && recordings == 16 && nwatch_handles == 16);
    watch_handle_called(&command, 17, "called", nwatch_handles);
    CHECK(calls == WORKERS);
    watch_handle_called(&command, 42, "copied", nwatch_handles);
    CHECK(calls == WORKERS + 16);
    for (int i = 0; i < 4; ++i) watch_handle_called(&command, 42, "called", nwatch_handles);
    CHECK(calls == 60 && reads == 1);
    return LS_DONE();
}
