/* host/nvn_native.c's submit and recording (cut) with the fixture's back end: a submit is queued, the replay
   (submit_own_replay.cpp) takes the queue when a case says, as the render thread does behind the game. */
#include <stdarg.h>
#include <stddef.h>
#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <windows.h>   /* (Linux: host/posix's) */
#include "../../nvn_records.h"
#include "longshot_env.h"

typedef struct { uint64_t x[32]; } Ctx;
#define WINDOW 0x100000ull
uint8_t *fx_mem;
#define A64_MEM fx_mem
#define CMD_G 0x1000ull    /* (the command buffer object) */
#define QUEUE_G 0x2000ull  /* (the queue) */
#define LIST_G 0x3000ull   /* (the submit's handle array) */
#define TEX_G 0x4000ull    /* (the deferred binds' arrays) */
#define BUFS_G 0x5000ull
#define PROG_G 0x6000ull   /* (the program object) */
#define CTL_G 0x8000ull    /* (the recording's control memory: AddControlMemory over it releases the recording) */
_Thread_local int fx_pause_here;   /* (a case's writer thread: its next read of the buffer array waits for fx_go) */
volatile int fx_paused, fx_go;
void fx_yield(void);
static _Thread_local unsigned fx_tex_reads, fx_buf_reads;
uint64_t fx_prog_span;
void fx_reset_reads(void) { fx_tex_reads = fx_buf_reads = 0; }
int fx_replayed_reads(void) {
    printf("replayed resubmit guest reads: textures %u, buffers %u\n", fx_tex_reads, fx_buf_reads);
#if defined(A64_RUNTIME) && !defined(LS_NVN_C)
    return fx_tex_reads == 2 && fx_buf_reads == 1;
#else
    return fx_tex_reads == 3 && fx_buf_reads == 1;
#endif
}
static void *hos_guest_range(uint64_t a, uint64_t n) {
    if (a == TEX_G) ++fx_tex_reads;
    if (a == BUFS_G) ++fx_buf_reads;
    if (a == PROG_G) fx_prog_span = n;
    if (fx_pause_here && a == BUFS_G) {   /* (in resolve_deferred: the texture binds written, the buffers not yet) */
        fx_pause_here = 0;
        __atomic_store_n(&fx_paused, 1, __ATOMIC_SEQ_CST);
        while (!__atomic_load_n(&fx_go, __ATOMIC_SEQ_CST)) fx_yield();
    }
    return a < WINDOW && n <= WINDOW - a ? fx_mem + a : NULL;
}
static void die(const char *fmt, ...) {
    va_list ap;
    va_start(ap, fmt);
    printf("FAIL: stopped: ");
    vprintf(fmt, ap);
    printf("\n");
    va_end(ap);
    exit(3);
}
static void hos_log(const char *fmt, ...) {
    va_list ap;
    va_start(ap, fmt);
    printf("log: ");
    vprintf(fmt, ap);
    printf("\n");
    va_end(ap);
}
static void *hos_xrealloc(void *p, size_t n, const char *what) { (void)what; p = realloc(p, n); if (!p) exit(4); return p; }
static void *hos_xcalloc(size_t n, size_t m, const char *what) { (void)what; void *p = calloc(n, m); if (!p) exit(4); return p; }
static void *hos_xmalloc(size_t n, const char *what) { (void)what; void *p = malloc(n); if (!p) exit(4); return p; }
/* (a case's: the takes of one lock, resolve_lock, that had to wait, counted) */
static SRWLOCK *fx_watched;
volatile LONG fx_waits;
static SRWLOCK *fx_take_at;   /* (a case's, once: fx_take_then runs right before the next take of this lock) */
static void (*fx_take_then)(void);
static void fx_take(SRWLOCK *l) {
    if (l == __atomic_load_n(&fx_take_at, __ATOMIC_SEQ_CST) && __atomic_exchange_n(&fx_take_at, (SRWLOCK *)0, __ATOMIC_SEQ_CST))
        fx_take_then();
    if (l != fx_watched) {
        AcquireSRWLockExclusive(l);
    } else if (!TryAcquireSRWLockExclusive(l)) {
        __atomic_add_fetch(&fx_waits, 1, __ATOMIC_SEQ_CST);
        AcquireSRWLockExclusive(l);
    }
}
#define AcquireSRWLockExclusive fx_take
/* (a case's: a recording's mark. A compare-and-swap on it while it holds no token (SUBMIT_MARK, bit 62) is counted: a submission
   reading its recording again after its own mark settled it) */
const volatile uint64_t *fx_cas_watch;
volatile LONG fx_cas_late;
static void fx_cas_at(const volatile void *p) {
    if (p == (const volatile void *)fx_cas_watch && !(__atomic_load_n(fx_cas_watch, __ATOMIC_SEQ_CST) & (1ull << 62)))
        __atomic_add_fetch(&fx_cas_late, 1, __ATOMIC_SEQ_CST);
}
#define __atomic_compare_exchange_n(p, e, d, w, s, f) (fx_cas_at(p), __atomic_compare_exchange_n(p, e, d, w, s, f))
#define hos_nvn_publish_mark(p, token, to) (fx_cas_at(p), hos_nvn_publish_mark(p, token, to))

/* ---- the back end: submits queued; the fixture replays them when a case says (the render thread behind the game) ---- */
typedef struct { int n; uint64_t h[64]; } fx_job_t;
static fx_job_t fx_jobs[257];
uint64_t fx_pushed, fx_replayed;
static SRWLOCK fx_push_lock = SRWLOCK_INIT;   /* (two threads' submits in a case) */
void (*fx_pushed_then)(void);   /* (a case's, once: what another thread does right after a push, before the submit marks) */
void rx_nvn_submit(const uint64_t *h, int n) {
    AcquireSRWLockExclusive(&fx_push_lock);
    if (fx_pushed == sizeof fx_jobs / sizeof *fx_jobs) exit(4);
    fx_jobs[fx_pushed].n = n;
    memcpy(fx_jobs[fx_pushed].h, h, 8 * (size_t)n);
    __atomic_store_n(&fx_pushed, fx_pushed + 1, __ATOMIC_RELEASE);
    ReleaseSRWLockExclusive(&fx_push_lock);
    void (*f)(void) = __atomic_exchange_n(&fx_pushed_then, (void (*)(void))0, __ATOMIC_SEQ_CST);
    if (f) f();
}
void rx_nvn_submit_q(const uint64_t *h, int n, uint64_t queue) { (void)queue; rx_nvn_submit(h, n); }
uint64_t rx_nvn_pushed(void) { return __atomic_load_n(&fx_pushed, __ATOMIC_ACQUIRE); }
volatile LONG fx_replayed_locked;   /* (asked while resolve_lock was held: a case of one thread wants none) */
void (*fx_on_progress)(void);
uint64_t rx_nvn_replayed(void) {
    if (fx_watched && TryAcquireSRWLockExclusive(fx_watched)) ReleaseSRWLockExclusive(fx_watched);
    else if (fx_watched) __atomic_add_fetch(&fx_replayed_locked, 1, __ATOMIC_SEQ_CST);
    void (*f)(void) = __atomic_exchange_n(&fx_on_progress, (void (*)(void))0, __ATOMIC_SEQ_CST);
    if (f && !fx_replayed_locked) f();   /* never reenter a deliberately broken locked query */
    return fx_replayed;
}
void (*fx_away)(void);   /* (a case's, once: another thread's submit, between a submission's resolve and its push) */
static int hos_vcore_away(void) {   /* (two threads' submits may come here at once) */
    void (*f)(void) = __atomic_exchange_n(&fx_away, (void (*)(void))0, __ATOMIC_SEQ_CST);
    if (f) f();
    return 0;
}
static void hos_vcore_back(void) {}
void hos_renderer_wait(void) {}

/* Keep retired copies readable in the submit cases so early releases are observable. */
int fx_frees;
static volatile LONG64 seg_bytes, seg_count;
static uint64_t held_count(void);   /* (the held submits come after the copies in this file) */
#include "cut/nvn_own_types.inc"
static int count_only;
static void fx_pool_put(void *b, unsigned cls) {
    if (count_only) ++fx_frees;
    else pool_put(b, cls);
}
static cmd_rec host_rec;
static cmd_rec *cmd_host(nvn_cmd *o) { (void)o; return &host_rec; }
static SRWLOCK cmd_lock = SRWLOCK_INIT;   /* (recording_lists': the one command buffer, slot 1) */
static uint32_t cmd_next = 2;
static cmd_rec *cmd_slot(uint32_t s) { return s == 1 ? &host_rec : NULL; }
static void check_handle(uint64_t h);
static unsigned fx_retire_scans;
static _Thread_local unsigned fx_prior_checks, fx_copy_checks, fx_copy_callbacks;
#define pool_put fx_pool_put
#include "cut/nvn_own_host.inc"
#undef pool_put
#if defined(A64_RUNTIME) && !defined(LS_NVN_C)
static uint64_t mark_position(uint64_t q) { return hos_nvn_mark_position(q, &held_gen, held_flush_after); }
#endif
static void check_handle(uint64_t h) {
    if (((const copy_prefix *)(uintptr_t)h - 1)->magic != COPY_MAGIC) die("command handle %#llx is not a live recording", (unsigned long long)h);
}

/* ---- for the replay's side ---- */
int fx_retire_progress(void) {
    copy_prefix original = {.bytes = sizeof original, .queued = SUBMIT_MARK | 7};
    copy_prefix owned = {.bytes = sizeof owned};
    count_only = 1;
    fx_frees = 0;
    copy_bytes = 2 * sizeof original;
    AcquireSRWLockExclusive(&copy_lock);
    dead_copy_add(&original, 0, 0);
    fx_retire_scans = 0;
    for (int i = 0; i < 32; ++i) free_dead_copies(1);
    unsigned empty = fx_retire_scans;
    dead_copy_add(&owned, 0, 1);
    free_dead_copies(1);
    int ok = ndead == 1 && dead[0].p == &original && fx_frees == 1;
    free_dead_copies(0);
    ok &= ndead == 1 && fx_frees == 1;
    __atomic_store_n(&original.queued, 0, __ATOMIC_RELEASE);
    free_dead_copies(0);   /* the token settled, but the replay position is unchanged */
    ok &= !ndead && fx_frees == 2 && !copy_bytes;
    ReleaseSRWLockExclusive(&copy_lock);
    count_only = 0;
    printf("submission-only scans with no owned copies: %u / 32\n", empty);
#if defined(A64_RUNTIME) && !defined(LS_NVN_C)
    ok &= empty == 0;
#endif
    return ok;
}

int fx_recording_pool(void) {
    if (pool_class(0) != POOL_MIN || pool_class(SIZE_MAX) != POOL_MAX + 1) return 0;
    for (unsigned c = POOL_MIN; c <= POOL_MAX; ++c) {
        size_t limit = (size_t)1 << c;
        if (pool_class(limit - 1) != c || pool_class(limit) != c || pool_class(limit + 1) != c + 1) return 0;
    }
    cmd_rec r = {0};
    const size_t used = 65536 - OP_RESERVE;
    cmd_reserve_rec(&r, used);
    uint8_t *first = r.seg;
    memset(first, 0xab, used);
    r.cur += used;
    cmd_reserve_rec(&r, 0);
    if (r.seg != first || r.end - r.seg != 65536) return 0;
    cmd_reserve_rec(&r, 1);
    if (r.end - r.seg != 131072 || (size_t)(r.cur - r.seg) != used || seg_bytes != 131072 || seg_count != 1) return 0;
    for (size_t i = 0; i < used; ++i) if (r.seg[i] != 0xab) return 0;
    if (!pool_off()) {
        unsigned cls;
        void *block = pool_get(65535, &cls, "reuse");
        if (block != first || cls != 16) return 0;
        free(block);
    }
    free(r.seg);
    return 1;
}
void fx_open(void) {
    count_only = 1;
    fx_mem = (uint8_t *)calloc(1, WINDOW);
    if (!fx_mem) exit(4);
    fx_watched = &resolve_lock;
}
nvn_prog *fx_prog(void) { return (nvn_prog *)(fx_mem + PROG_G); }
void fx_arrays(uint64_t k) {   /* (the game fills its arrays: two handles and two ranges, of the value k) */
    uint64_t *t = (uint64_t *)(fx_mem + TEX_G);
    NVNbufferRange *r = (NVNbufferRange *)(fx_mem + BUFS_G);
    t[0] = 0x100 * k + 1, t[1] = 0x100 * k + 2;
    r[0].address = 0x10000 * k, r[0].size = 0x40 * k, r[1].address = 0x10000 * k + 0x100, r[1].size = 0x80 * k;
}
static uint64_t fx_end(nvn_cmd *o) {   /* (EndRecording's END and copy; the live set and control memory are not the case's) */
    const uint64_t hw = o->hw_used;
    cmd_boundary(o, &host_rec, NOP_END);
    o->recording = 0;
    const size_t n = (size_t)(host_rec.cur - host_rec.seg);
    uint8_t *copy = flatten(host_rec.seg, n, NULL, 0);
    const copy_prefix *pre = (const copy_prefix *)copy - 1;
    const nvn_op_hdr begin = {NOP_BEGIN, 8}, end = {NOP_END, 8};
    if (o->hw_used != hw || o->last_rec != 8 || o->cmd_used - o->rec_start != n || n < 16 ||
        pre->bytes != sizeof *pre + n || pre->magic != COPY_MAGIC || pre->queued || pre->nprogs ||
        pre->cls != (pool_off() ? POOL_MAX + 1 : pool_class(sizeof *pre + n)) ||
        memcmp(copy, host_rec.seg, n) || memcmp(copy, &begin, 8) || memcmp(copy + n - 8, &end, 8))
        die("recording frame or copy mismatch");
    return (uint64_t)(uintptr_t)copy;
}
uint64_t fx_recording(void) {   /* (the game's: deferred texture binds of stage 1 and deferred uniform buffers of stage 1, two each) */
    Ctx c;
    memset(&c, 0, sizeof c);
    c.x[0] = CMD_G;
    const nvn_cmd *o = (const nvn_cmd *)(fx_mem + CMD_G);
    const uint64_t hw = o->hw_used, used = o->cmd_used;
    n_nvnCommandBufferBeginRecording(&c, NULL);
    if (!o->recording || o->rec_start != used || o->cmd_used != used + 8 || o->last_rec != 8 ||
        o->hw_start != hw || o->hw_used != hw) die("recording start mismatch");
    c.x[1] = 1, c.x[2] = 0, c.x[3] = 2, c.x[4] = TEX_G;
    n_nvnCommandBufferBindSeparateTexturesDeferred(&c, NULL);
    c.x[4] = BUFS_G;
    n_nvnCommandBufferBindUniformBuffersDeferred(&c, NULL);
    return fx_end((nvn_cmd *)(fx_mem + CMD_G));
}
void fx_present(void) { const uint64_t none = 0; rx_nvn_submit(&none, 0); }
uint64_t fx_inline_hw(void) {   /* (a recording with a program bind, called by another: what the call adds to GetCommandMemoryUsed) */
    Ctx c;
    memset(&c, 0, sizeof c);
    nvn_cmd *o = (nvn_cmd *)(fx_mem + CMD_G);
    c.x[0] = CMD_G;
    n_nvnCommandBufferBeginRecording(&c, NULL);
    c.x[1] = PROG_G, c.x[2] = 0x1f;
    n_nvnCommandBufferBindProgram(&c, NULL);
    const uint64_t called = fx_end(o);
    c.x[1] = c.x[2] = 0;
    n_nvnCommandBufferBeginRecording(&c, NULL);
    const uint64_t hw0 = o->hw_used;
    inline_recording(o, called);
    return o->hw_used - hw0;
}
void fx_submit(uint64_t h) {   /* (the game's nvnQueueSubmitCommands of one handle) */
    Ctx c;
    memset(&c, 0, sizeof c);
    memcpy(fx_mem + LIST_G, &h, 8);
    c.x[0] = QUEUE_G, c.x[1] = 1, c.x[2] = LIST_G;
    n_nvnQueueSubmitCommands(&c, NULL);
}
void fx_submit_twice(uint64_t h) {   /* (one nvnQueueSubmitCommands naming the recording twice) */
    Ctx c;
    memset(&c, 0, sizeof c);
    const uint64_t l[2] = {h, h};
    memcpy(fx_mem + LIST_G, l, sizeof l);
    c.x[0] = QUEUE_G, c.x[1] = 2, c.x[2] = LIST_G;
    n_nvnQueueSubmitCommands(&c, NULL);
}
int fx_mark_batch(void) {
    fx_arrays(1);
    uint64_t prior = fx_recording(), a = fx_recording(), b = fx_recording();
    fx_submit(prior);
    held_flush();
    fx_arrays(2);
    uint64_t *list = (uint64_t *)(fx_mem + LIST_G);
    for (int i = 0; i < 64; ++i) list[i] = i % 3 == 0 ? prior : i % 3 == 1 ? a : b;
    Ctx c = {.x = {QUEUE_G, 64, LIST_G}};
    fx_prior_checks = fx_copy_checks = 0;
    n_nvnQueueSubmitCommands(&c, NULL);
    held_flush();
    printf("prior entries checked when marking 64 handles: %u\n", fx_prior_checks);
    printf("ownership flags revisited at retirement: %u, held bytes: %zu\n", fx_copy_checks, sizeof(held_submit));
#if defined(A64_RUNTIME) && !defined(LS_NVN_C)
    if (fx_prior_checks || fx_copy_checks) return 0;
#endif
    if (fx_pushed != 2 || fx_jobs[1].n != 64) return 0;
    size_t copies = 0;
    for (int i = 0; i < 64; ++i) {
        uint64_t h = list[i];
        if ((fx_jobs[1].h[i] == h) != (h != prior)) return 0;
        if (mark_position(((copy_prefix *)(uintptr_t)h - 1)->queued) != (h == prior ? 1 : 2)) return 0;
        if (h == prior) {
            if (copies >= ndead || !dead[copies].own || dead[copies].after != 2 ||
                dead[copies].p + 1 != (copy_prefix *)(uintptr_t)fx_jobs[1].h[i]) return 0;
            ++copies;
        }
    }
    return copies == 22 && ndead == copies;
}
static void fx_first_push(void) {
    if (held_count() != 256 || held_gen != 0) die("flush was published before its pushes completed");
}
int fx_full_hold(void) {
    fx_arrays(1);
    uint64_t h = fx_recording();
    nvn_queue *queue = (nvn_queue *)(fx_mem + QUEUE_G);
    queue->submits = UINT64_MAX - 256;
    for (int i = 0; i < 256; ++i) fx_submit(h);
    if (fx_pushed || held_count() != 256) return 0;
    fx_pushed_then = fx_first_push;
    fx_submit(h);
    if (fx_pushed != 256 || held_count() != 1 || mark_position(((copy_prefix *)(uintptr_t)h - 1)->queued) != UINT64_MAX)
        return 0;
    held_flush();
    if (fx_pushed != 257 || held_count() || mark_position(((copy_prefix *)(uintptr_t)h - 1)->queued) != 257) return 0;
    for (int i = 0; i < 257; ++i) if (fx_jobs[i].n != 1 || fx_jobs[i].h[0] != h) return 0;
    printf("empty retirement callbacks across two flushes: %u\n", fx_copy_callbacks);
#if defined(A64_RUNTIME) && !defined(LS_NVN_C)
    if (fx_copy_callbacks) return 0;
#endif
    return !queue->submits && !ndead && held_gen == 2 && held_flush_after[0] == 256 && held_flush_after[1] == 257;
}
void fx_watch_mark(uint64_t h) { fx_cas_watch = &((copy_prefix *)(uintptr_t)h - 1)->queued; }
long fx_late_marks(void) { return __atomic_load_n(&fx_cas_late, __ATOMIC_SEQ_CST); }
long fx_replayed_in_lock(void) { return __atomic_load_n(&fx_replayed_locked, __ATOMIC_SEQ_CST); }
void fx_flush(void) { held_flush(); }
const uint64_t *fx_job(uint64_t i, int *n) { *n = i < fx_pushed ? fx_jobs[i].n : 0; return fx_jobs[i].h; }
void fx_free_dead(void) {
    AcquireSRWLockExclusive(&copy_lock);
    free_dead_copies(0);
    ReleaseSRWLockExclusive(&copy_lock);
}
uint64_t fx_token_now(void) { return SUBMIT_MARK | (uint64_t)submit_tokens; }   /* (the last submission's token) */
void fx_token_on(uint64_t h) { ((copy_prefix *)(uintptr_t)h - 1)->queued = fx_token_now(); }
uint64_t fx_mark(uint64_t h) { return ((const copy_prefix *)(uintptr_t)h - 1)->queued; }
uint64_t fx_mark_position(uint64_t h) { return mark_position(fx_mark(h)); }   /* (as a release's walk reads it) */
void fx_before_hold(void (*f)(void)) {   /* (f, once, right before the next take of held_lock: a submission's hold, a flush) */
    fx_take_then = f;
    __atomic_store_n(&fx_take_at, &held_lock, __ATOMIC_SEQ_CST);
}
void fx_release(uint64_t h) {   /* (EndRecording's entry of the recording at its control memory, then AddControlMemory over it) */
    AcquireSRWLockExclusive(&copy_lock);
    if (!rec_buckets) rec_buckets = (rec_node **)calloc(REC_BUCKETS, sizeof *rec_buckets);
    rec_node *n = (rec_node *)calloc(1, sizeof *n);
    if (!rec_buckets || !n) exit(4);
    const unsigned b = rec_bucket(CTL_G);
    n->ctl = CTL_G, n->copy = (uint8_t *)(uintptr_t)h, n->next = rec_buckets[b], rec_buckets[b] = n;
    ncopies++;
    live_handle_add(h);
    ReleaseSRWLockExclusive(&copy_lock);
    release_copies(CTL_G, CTL_G + 64);
}
size_t fx_live_copies(void) { return ncopies; }   /* (the live set's count, as release_copies keeps it) */
void fx_pause_next_read(void) { fx_pause_here = 1; }
int fx_paused_now(void) { return __atomic_load_n(&fx_paused, __ATOMIC_SEQ_CST); }
void fx_go_on(void) { __atomic_store_n(&fx_go, 1, __ATOMIC_SEQ_CST); }
long fx_lock_waits(void) { return __atomic_load_n(&fx_waits, __ATOMIC_SEQ_CST); }
int fx_live(uint64_t h) { return ((const copy_prefix *)(uintptr_t)h - 1)->magic == COPY_MAGIC; }
const uint8_t *fx_bind_program(uint64_t *hw, int null_prog) {   /* (the game's nvnCommandBufferBindProgram: the record, its size) */
    Ctx c;
    memset(&c, 0, sizeof c);
    nvn_cmd *o = (nvn_cmd *)(fx_mem + CMD_G);
    const size_t at = host_rec.seg ? (size_t)(host_rec.cur - host_rec.seg) : 0;
    const uint64_t hw0 = o->hw_used;
    const uint8_t *cur0 = host_rec.cur;
    c.x[0] = CMD_G, c.x[1] = null_prog ? 0 : PROG_G, c.x[2] = 0x1f;
    n_nvnCommandBufferBindProgram(&c, NULL);
    *hw = o->hw_used - hw0;
    if (host_rec.cur == cur0) return NULL;   /* (nothing recorded: not the bytes at the cursor, an older record's maybe) */
    return host_rec.seg + at;
}
