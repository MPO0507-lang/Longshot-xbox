/* tests/test_native_sync_bridge.py's fixture: host/nn_os_sync.c itself, whole, with the host around it stood in for
   here, linked with game/crates/hos-sync's library. Every step goes through the entry points the game and the host call
   (imp_<nn::os function>, hos_event_signal); the fixture reads nn_os_sync.c's own state (mw_waiting, its table) only to
   know when a thread is asleep and which side has an object. Windows only: the file is compiled against Win32's own
   locks and threads.

   fixture switch             prints "native <0|1>" (which way HOS_NATIVE_SYNC_FAST went for this environment) and ends
   fixture run <0|1>          the scenarios; the argument is the way the run must have gone */
#define WIN32_LEAN_AND_MEAN
#include <windows.h>
#include <stdarg.h>
#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>

/* (every wake of WaitAny's condition variable is counted: poke_multiwait's is the only one) */
static void test_wake_all(CONDITION_VARIABLE *cv);
#define WakeAllConditionVariable(cv) test_wake_all(cv)
#include "../host/nn_os_sync.c"
#undef WakeAllConditionVariable

#define FAIL(...) do { fprintf(stderr, "FAIL: " __VA_ARGS__); fputc('\n', stderr); exit(1); } while (0)
#define CHECK(cond, ...) do { if (!(cond)) FAIL(__VA_ARGS__); } while (0)

/* ---- the host, stood in for ------------------------------------------------------------------------------------ */
static volatile int pokes;        /* wakes of mw_cv */
static volatile int mw_sleeps;    /* WaitAny's sleeps */
static volatile int mw_no_poll;   /* 1: a WaitAny's sleep ends only when it is woken, never at its 5 ms look */
static void test_wake_all(CONDITION_VARIABLE *cv) {
    if (cv == &mw_cv) __atomic_add_fetch(&pokes, 1, __ATOMIC_SEQ_CST);
    WakeAllConditionVariable(cv);
}
/* (WaitAny looks at its holders again every 5 ms whether it was woken or not. With mw_no_poll its sleep has no end
   of its own, so a WaitAny that returns was notified, and the count of wakes is exact: no look of its own finds the
   object changed just before the signal reads whether a WaitAny waits) */
int hos_cv_sleep(void *cv, void *lk, unsigned ms) {
    if (cv == (void *)&mw_cv) {
        __atomic_add_fetch(&mw_sleeps, 1, __ATOMIC_SEQ_CST);
        if (__atomic_load_n(&mw_no_poll, __ATOMIC_SEQ_CST)) ms = INFINITE;
    }
    return SleepConditionVariableSRW((CONDITION_VARIABLE *)cv, (SRWLOCK *)lk, ms, 0);
}
volatile int hos_chain_on;
void hos_chain_note(int kind, uint64_t key, uint64_t lr) { (void)kind, (void)key, (void)lr; }
int hos_hle_stats;
void hos_hle_counted(HleCount *h, void (*fn)(Ctx *c), Ctx *c) { (void)h; fn(c); }
void hos_fatal(Ctx *c, const char *fmt, ...) { (void)c; FAIL("hos_fatal: %s", fmt); }
void hos_log(const char *fmt, ...) {
    va_list ap;
    va_start(ap, fmt);
    fputs("log: ", stdout), vprintf(fmt, ap), fputc('\n', stdout);
    va_end(ap);
}
int64_t hos_now_ns(void) {
    LARGE_INTEGER ticks, rate;
    QueryPerformanceCounter(&ticks), QueryPerformanceFrequency(&rate);
    return (int64_t)(ticks.QuadPart / rate.QuadPart * 1000000000ll + ticks.QuadPart % rate.QuadPart * 1000000000ll / rate.QuadPart);
}
void hos_sleep_ns(int64_t ns) { Sleep((DWORD)(ns / 1000000)); }
int64_t hos_spin_ns(void) { return 0; }
static _Thread_local char self_byte;
HosThread *hos_self(void) { return (HosThread *)&self_byte; }
const char *hos_thread_name(HosThread *t) { (void)t; return "fixture"; }
void hos_thread_name_copy(HosThread *t, char *out, size_t cap) { (void)t; snprintf(out, cap, "fixture"); }
void hos_vcore_checkpoint(void) {}
int hos_vcore_away(void) { return 0; }
void hos_vcore_back(void) {}
int nvn_detached_take_present_wait(void) { return 0; }
void nvn_detached_present_wait(const int *length, SRWLOCK *queue_lock, const unsigned *life) { (void)length, (void)queue_lock, (void)life; }
void nvn_detached_present_received(SRWLOCK *queue_lock, unsigned instance) { (void)queue_lock, (void)instance; }
/* (HOS_WRITTEN: the page marks. The last word marked and how many marks) */
static const void *volatile marked_at;
static volatile int marks;
void hos_mark_written(const void *p, size_t n) {
    (void)n;
    __atomic_store_n(&marked_at, p, __ATOMIC_SEQ_CST);
    __atomic_add_fetch(&marks, 1, __ATOMIC_SEQ_CST);
}

/* ---- guest memory: 64 KiB at the heap's first address, where the objects of the scenarios are ------------------- */
#define GUEST HOS_HEAP_BASE
static void guest_map(void) {
    void *at = GP(GUEST);
    CHECK(VirtualAlloc(at, 0x10000, MEM_RESERVE | MEM_COMMIT, PAGE_READWRITE) == at,
          "the guest window's address %p is not free in this process", at);
}

/* ---- the calls, as the game makes them ------------------------------------------------------------------------- */
#define OS(sym) imp__ZN2nn2os##sym
static uint64_t call(void (*f)(Ctx *), uint64_t a, uint64_t b, uint64_t d) {
    Ctx c;
    memset(&c, 0, sizeof c);
    c.x[0] = a, c.x[1] = b, c.x[2] = d, c.x[30] = 0x7100001234;
    f(&c);
    return c.x[0];
}
#define InitializeEvent OS(15InitializeEventEPNS0_9EventTypeEbNS0_14EventClearModeE)
#define SignalEvent OS(11SignalEventEPNS0_9EventTypeE)
#define ClearEvent OS(10ClearEventEPNS0_9EventTypeE)
#define TryWaitEvent OS(12TryWaitEventEPNS0_9EventTypeE)
#define InitializeSemaphore OS(19InitializeSemaphoreEPNS0_13SemaphoreTypeEii)
#define ReleaseSemaphore OS(16ReleaseSemaphoreEPNS0_13SemaphoreTypeEi)
#define TryAcquireSemaphore OS(19TryAcquireSemaphoreEPNS0_13SemaphoreTypeE)
#define InitializeMultiWait OS(19InitializeMultiWaitEPNS0_13MultiWaitTypeE)
#define HolderOfEvent OS(25InitializeMultiWaitHolderEPNS0_19MultiWaitHolderTypeEPNS0_9EventTypeE)
#define HolderOfSemaphore OS(25InitializeMultiWaitHolderEPNS0_19MultiWaitHolderTypeEPNS0_13SemaphoreTypeE)
#define LinkHolder OS(19LinkMultiWaitHolderEPNS0_13MultiWaitTypeEPNS0_19MultiWaitHolderTypeE)
#define WaitAny OS(7WaitAnyEPNS0_13MultiWaitTypeE)
#define TimedWaitAny OS(12TimedWaitAnyEPNS0_13MultiWaitTypeENS_8TimeSpanE)
#define TryWaitAny OS(10TryWaitAnyEPNS0_13MultiWaitTypeE)
#define InitializeMutex OS(15InitializeMutexEPNS0_9MutexTypeEbi)
#define LockMutex OS(9LockMutexEPNS0_9MutexTypeE)
#define UnlockMutex OS(11UnlockMutexEPNS0_9MutexTypeE)

static void until(volatile int *flag, int at_least, const char *what) {
    const int64_t end = hos_now_ns() + 5000000000ll;
    while (__atomic_load_n(flag, __ATOMIC_SEQ_CST) < at_least) {
        CHECK(hos_now_ns() < end, "still waiting after 5 s: %s", what);
        Sleep(1);
    }
}
/* (whether nn_os_sync.c's own table has a live object at key: with the native objects on, it has none of the five kinds) */
static int c_side_has(uint64_t key) {
    AcquireSRWLockExclusive(&table_lock);
    const int has = find_locked(key) != NULL;
    ReleaseSRWLockExclusive(&table_lock);
    return has;
}

/* ---- WaitAny over an event holder and a semaphore holder -------------------------------------------------------- */
#define MW (GUEST + 0x100)
#define H_AUTO (GUEST + 0x200)
#define H_SEM (GUEST + 0x300)
#define H_MANUAL (GUEST + 0x400)
#define E_AUTO (GUEST + 0x1000)
#define E_MANUAL (GUEST + 0x1100)
#define E_UNWATCHED (GUEST + 0x1200)
#define SEM (GUEST + 0x1300)
static HANDLE thread(LPTHREAD_START_ROUTINE f) {
    HANDLE t = CreateThread(NULL, 0, f, NULL, 0, NULL);
    CHECK(t != NULL, "no thread");
    return t;
}
static void joined(HANDLE t) {
    CHECK(WaitForSingleObject(t, 5000) == WAIT_OBJECT_0, "a thread did not end");
    CloseHandle(t);
}
static struct { uint64_t timeout; volatile int done; uint64_t found; } waiter;
static DWORD WINAPI wait_any_thread(void *arg) {
    (void)arg;
    waiter.found = waiter.timeout ? call(TimedWaitAny, MW, waiter.timeout, 0) : call(WaitAny, MW, 0, 0);
    __atomic_store_n(&waiter.done, 1, __ATOMIC_SEQ_CST);
    return 0;
}
/* A thread in WaitAny (timeout 0: untimed) with nothing ready, asleep with no end of its own (mw_no_poll): it holds
   WaitAny's lock from its look to its sleep, and a signal's notification takes that lock, so one made from here on
   finds it asleep */
static HANDLE wait_any_asleep(uint64_t timeout) {
    memset(&waiter, 0, sizeof waiter);
    waiter.timeout = timeout;
    __atomic_store_n(&mw_no_poll, 1, __ATOMIC_SEQ_CST);
    const int slept = __atomic_load_n(&mw_sleeps, __ATOMIC_SEQ_CST);
    HANDLE t = thread(wait_any_thread);
    until(&mw_sleeps, slept + 1, "WaitAny asleep (one that returned at once, with nothing ready, never sleeps)");
    CHECK(!__atomic_load_n(&waiter.done, __ATOMIC_SEQ_CST) && __atomic_load_n(&mw_waiting, __ATOMIC_SEQ_CST) == 1,
          "WaitAny returned with nothing ready (timeout %#llx)", (unsigned long long)timeout);
    return t;
}
static uint64_t wait_any_ended(HANDLE t) {
    until(&waiter.done, 1, "WaitAny to return after its holder's object changed: it was not notified, or its look found nothing");
    joined(t);
    __atomic_store_n(&mw_no_poll, 0, __ATOMIC_SEQ_CST);
    return waiter.found;
}
static void multiwait(int native) {
    call(InitializeEvent, E_AUTO, 0, 1);       /* (EventClearMode_AutoClear) */
    call(InitializeEvent, E_MANUAL, 0, 0);
    call(InitializeEvent, E_UNWATCHED, 0, 0);
    call(InitializeSemaphore, SEM, 0, 4);
    call(InitializeMultiWait, MW, 0, 0);
    call(HolderOfEvent, H_AUTO, E_AUTO, 0), call(HolderOfSemaphore, H_SEM, SEM, 0), call(HolderOfEvent, H_MANUAL, E_MANUAL, 0);
    call(LinkHolder, MW, H_AUTO, 0), call(LinkHolder, MW, H_SEM, 0), call(LinkHolder, MW, H_MANUAL, 0);
    /* (each kind's objects on one side: the events and the semaphore the Rust's when the switch is on, the multi-wait
       and its holders nn_os_sync.c's either way) */
    CHECK(c_side_has(E_AUTO) == !native && c_side_has(SEM) == !native, "an event or a semaphore on the wrong side");
    CHECK(c_side_has(MW) && c_side_has(H_AUTO), "the multi-wait and its holders are nn_os_sync.c's");
    CHECK(call(TryWaitAny, MW, 0, 0) == 0, "TryWaitAny found a holder ready when none was");
    const int64_t t0 = hos_now_ns();
    CHECK(call(TimedWaitAny, MW, 20000000, 0) == 0, "a timed WaitAny found a holder ready when none was");
    CHECK(hos_now_ns() - t0 >= 15000000, "a 20 ms WaitAny came back after %lld ns", (long long)(hos_now_ns() - t0));

    /* the event: a timed WaitAny with the longest time there is does not end at once (the time added to the clock
       wrapped to the past), sleeps, and the signal through the HLE notifies it and is consumed by it */
    HANDLE t = wait_any_asleep((uint64_t)INT64_MAX);
    int before = __atomic_load_n(&pokes, __ATOMIC_SEQ_CST);
    call(SignalEvent, E_UNWATCHED, 0, 0);
    CHECK(__atomic_load_n(&pokes, __ATOMIC_SEQ_CST) == before, "an event no holder watches woke WaitAny");
    call(SignalEvent, E_AUTO, 0, 0);
    CHECK(__atomic_load_n(&pokes, __ATOMIC_SEQ_CST) == before + 1, "SignalEvent on a watched event did not notify WaitAny (%d wakes)",
          __atomic_load_n(&pokes, __ATOMIC_SEQ_CST) - before);
    CHECK(wait_any_ended(t) == H_AUTO, "WaitAny returned %#llx, not the signaled event's holder", (unsigned long long)waiter.found);
    CHECK(call(TryWaitEvent, E_AUTO, 0, 0) == 0, "the auto-clear event's signal was not consumed by the WaitAny it ended");
    CHECK(call(TryWaitAny, MW, 0, 0) == 0, "the auto-clear event still ends a WaitAny after one consumed it");
    /* (the host's own signal, hos.h: the same notification) */
    t = wait_any_asleep(0);
    before = __atomic_load_n(&pokes, __ATOMIC_SEQ_CST);
    hos_event_signal(E_AUTO);
    CHECK(__atomic_load_n(&pokes, __ATOMIC_SEQ_CST) == before + 1, "hos_event_signal did not notify WaitAny");
    CHECK(wait_any_ended(t) == H_AUTO, "WaitAny returned %#llx after hos_event_signal", (unsigned long long)waiter.found);
    /* (a signal of an event that is signaled already changes nothing and wakes nobody; one consumed by a wait of
       its own is gone for WaitAny) */
    call(SignalEvent, E_AUTO, 0, 0);
    CHECK(call(TryWaitEvent, E_AUTO, 0, 0) == 1 && call(TryWaitAny, MW, 0, 0) == 0, "TryWaitEvent did not take the signal");

    /* the semaphore: a release notifies, and WaitAny's probe takes nothing from the count */
    t = wait_any_asleep(0);
    before = __atomic_load_n(&pokes, __ATOMIC_SEQ_CST);
    call(ReleaseSemaphore, SEM, 1, 0);
    CHECK(__atomic_load_n(&pokes, __ATOMIC_SEQ_CST) == before + 1, "ReleaseSemaphore did not notify WaitAny");
    CHECK(wait_any_ended(t) == H_SEM, "WaitAny returned %#llx, not the released semaphore's holder", (unsigned long long)waiter.found);
    CHECK(call(TryWaitAny, MW, 0, 0) == H_SEM, "WaitAny's probe took the semaphore's count");
    CHECK(call(TryAcquireSemaphore, SEM, 0, 0) == 1, "the count WaitAny saw was not there to acquire");
    CHECK(call(TryWaitAny, MW, 0, 0) == 0 && call(TryAcquireSemaphore, SEM, 0, 0) == 0, "the semaphore ready with a count of 0");

    /* a manual event stays ready until it is cleared; the first ready holder in link order wins */
    call(SignalEvent, E_MANUAL, 0, 0);
    CHECK(call(TryWaitAny, MW, 0, 0) == H_MANUAL && call(TryWaitAny, MW, 0, 0) == H_MANUAL, "a manual event consumed by WaitAny");
    call(ReleaseSemaphore, SEM, 2, 0);
    CHECK(call(TryWaitAny, MW, 0, 0) == H_SEM, "not the first ready holder in link order");
    call(ClearEvent, E_MANUAL, 0, 0);
    CHECK(call(TryAcquireSemaphore, SEM, 0, 0) == 1 && call(TryAcquireSemaphore, SEM, 0, 0) == 1, "two released, two acquired");
    CHECK(call(TryWaitAny, MW, 0, 0) == 0, "a cleared event or an empty semaphore ends a WaitAny");
    CHECK(__atomic_load_n(&mw_waiting, __ATOMIC_SEQ_CST) == 0, "a WaitAny still counted as waiting");
    puts("ok: WaitAny over an event holder and a semaphore holder: notified by SignalEvent, hos_event_signal and "
         "ReleaseSemaphore, an auto-clear signal consumed once, a semaphore's count left");
}

/* ---- a mutex's guest word: written and its page marked before the lock can sleep --------------------------------- */
#define MUTEX (GUEST + 0x2000)
static struct { volatile int holds, let_go, locked; } mx;
static DWORD WINAPI holder_thread(void *arg) {
    (void)arg;
    call(LockMutex, MUTEX, 0, 0);
    __atomic_store_n(&mx.holds, 1, __ATOMIC_SEQ_CST);
    until(&mx.let_go, 1, "the holder told to unlock");
    call(UnlockMutex, MUTEX, 0, 0);
    return 0;
}
static DWORD WINAPI locker_thread(void *arg) {
    (void)arg;
    call(LockMutex, MUTEX, 0, 0);
    __atomic_store_n(&mx.locked, 1, __ATOMIC_SEQ_CST);
    call(UnlockMutex, MUTEX, 0, 0);
    return 0;
}
static void mutex_word(void) {
    const int mode = mutex_guest_id();
    uint32_t *word = (uint32_t *)GP(MUTEX + MUTEX_GUEST_WORD);
    call(InitializeMutex, MUTEX, 0, 0);
    call(LockMutex, MUTEX, 0, 0);
    call(UnlockMutex, MUTEX, 0, 0);
    if (!mode) {
        CHECK(*word == 0 && marks == 0, "HOS_MUTEX_GUEST_ID=0: the guest MutexType was touched");
        puts("ok: HOS_MUTEX_GUEST_ID=0: the guest MutexType is left alone");
        return;
    }
    const uint32_t id = *word;
    CHECK(id != 0 && marks == 1 && marked_at == (void *)word, "the mutex's number not in its guest word, or its page not marked once (%d)", marks);
    call(LockMutex, MUTEX, 0, 0);
    call(UnlockMutex, MUTEX, 0, 0);
    CHECK(marks == 1 && *word == id, "a word that names its mutex was written again");
    /* a thread holds the mutex; the word is overwritten (the game's bytes); a second thread's lock finds it, writes the
       number back and then waits for the holder: the page must be marked while it waits, not when it has the mutex */
    HANDLE holder = thread(holder_thread);
    until(&mx.holds, 1, "the holder to lock");
    __atomic_store_n(word, 0xdeadbeef, __ATOMIC_SEQ_CST);
    HANDLE locker = thread(locker_thread);
    const int64_t end = hos_now_ns() + 5000000000ll;
    while (__atomic_load_n(&marks, __ATOMIC_SEQ_CST) < 2) {
        CHECK(hos_now_ns() < end, "the guest word's page is not marked while the lock waits for the mutex's owner (word %#x): "
                                  "a capture taken during the wait misses the store", __atomic_load_n(word, __ATOMIC_SEQ_CST));
        Sleep(1);
    }
    CHECK(!__atomic_load_n(&mx.locked, __ATOMIC_SEQ_CST), "the second lock got the mutex beside its holder");
    CHECK(__atomic_load_n(word, __ATOMIC_SEQ_CST) == id && marked_at == (void *)word, "the mark came before the store");
    __atomic_store_n(&mx.let_go, 1, __ATOMIC_SEQ_CST);
    joined(holder), joined(locker);
    CHECK(mx.locked && marks == 2, "the waiter did not get the mutex, or the word was marked again (%d)", marks);
    printf("ok: HOS_MUTEX_GUEST_ID=%d: the mutex's number in its guest word, its page marked at the store, before the lock waits\n", mode);
}

int main(int argc, char **argv) {
    setvbuf(stdout, NULL, _IONBF, 0);
    if (argc == 2 && !strcmp(argv[1], "switch")) {
        printf("native %d\n", native_sync());
        return 0;
    }
    CHECK(argc == 3 && !strcmp(argv[1], "run"), "usage: fixture switch | fixture run <0|1>");
    const int native = native_sync();
    CHECK(native == atoi(argv[2]), "HOS_NATIVE_SYNC_FAST went %d for this run, not %s", native, argv[2]);
    guest_map();
    multiwait(native);
    mutex_word();
    printf("PASS: %s\n", native ? "the native objects" : "nn_os_sync.c's own objects");
    return 0;
}
