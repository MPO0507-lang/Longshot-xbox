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
#define HOS_SPACE_END WINDOW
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
static _Thread_local unsigned cmd_reads, slot_reads, handle_checks;
static _Thread_local uint64_t expected_handle;
static void *hos_guest_range(uint64_t a, uint64_t n) {
    if (a == CMD_G) ++cmd_reads;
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
static unsigned node_allocations;
static void *hos_xmalloc(size_t n, const char *what) {
    if (!strcmp(what, "native NVN: recording node")) ++node_allocations;
    void *p = malloc(n);
    if (!p) exit(4);
    return p;
}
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
static _Thread_local unsigned fx_mark_calls;
#if defined(A64_RUNTIME) && !defined(LS_NVN_C)
static uint64_t fx_publish(const uint64_t *, const int *, size_t, uint64_t, uint64_t);
#define hos_nvn_publish_marks fx_publish
#endif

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
static _Thread_local unsigned fx_pool_calls;
static void fx_pool_put(void *b, unsigned cls) {
    ++fx_pool_calls;
    if (count_only) ++fx_frees;
    else pool_put(b, cls);
}
#if defined(A64_RUNTIME) && !defined(LS_NVN_C)
static size_t fx_recycle(void *eligible, size_t count) {
    ++fx_pool_calls;
    if (!count_only) return hos_nvn_recycle_copies(eligible, count);
    fx_frees += (int)count;
    return 0;   /* keep the same submitted blocks readable as fx_pool_put */
}
#define hos_nvn_recycle_copies fx_recycle
#endif
static cmd_rec first_chunk[1u << CMD_CHUNK_BITS];
static cmd_rec *cmd_chunks[CMD_CHUNKS] = {first_chunk};
#define host_rec first_chunk[1]
static cmd_rec *cmd_host(nvn_cmd *o) { (void)o; ++slot_reads; return &host_rec; }
static SRWLOCK cmd_lock = SRWLOCK_INIT;   /* (recording_lists': the one command buffer, slot 1) */
static uint32_t cmd_next = 2;
static void check_handle(uint64_t h);
static unsigned nwatch_handles, watches;
static const char *watch_action;
static void watch_handle_called(Ctx *c, uint64_t h, const char *how, unsigned n) {
    if (!c || !h || n != 1 || strcmp(how, watch_action)) die("incorrect handle watch");
    ++watches;
    /* A recording may change a later word before it is read. */
    if (watches < c->x[1]) memcpy(fx_mem + c->x[2] + 8 * watches, &h, sizeof h);
}
static unsigned fx_retire_scans, fx_bucket_visits, fx_remove_calls, fx_release_visits;
static _Thread_local unsigned fx_unlocks[2];
#if defined(A64_RUNTIME) && !defined(LS_NVN_C)
static _Thread_local unsigned fx_drains;
#define hos_nvn_drain_retired(...) (++fx_drains, hos_nvn_drain_retired(__VA_ARGS__))
#endif
static _Thread_local unsigned fx_prior_checks, fx_copy_checks, fx_copy_callbacks;
static _Thread_local unsigned fx_segment_updates;
static _Thread_local unsigned fx_inline_calls;
static LONG64 fx_add(volatile LONG64 *p, LONG64 delta) {
    if (p == &seg_bytes) ++fx_segment_updates;
    return InterlockedAdd64(p, delta);
}
#undef InterlockedAdd64
#define InterlockedAdd64 fx_add
#define pool_put fx_pool_put
#define hos_nvn_inline_recording(...) (++fx_inline_calls, hos_nvn_inline_recording(__VA_ARGS__))
#define hos_nvn_inline_copy(...) (++fx_inline_calls, hos_nvn_inline_copy(__VA_ARGS__))
#define hos_nvn_inline_programs(...) (++fx_inline_calls, hos_nvn_inline_programs(__VA_ARGS__))
#define hos_nvn_prog_record(...) (++fx_inline_calls, hos_nvn_prog_record(__VA_ARGS__))
#include "cut/nvn_own_host.inc"
#undef hos_nvn_drain_retired
#undef hos_nvn_prog_record
#undef hos_nvn_inline_programs
#undef hos_nvn_inline_recording
#undef hos_nvn_inline_copy
#undef pool_put
#undef hos_nvn_recycle_copies
#undef InterlockedAdd64
#if defined(A64_RUNTIME) && !defined(LS_NVN_C)
#undef hos_nvn_publish_marks
static uint64_t fx_publish(const uint64_t *own, const int *made, size_t n, uint64_t token, uint64_t to) {
    ++fx_mark_calls;
    if (!fx_cas_watch) return hos_nvn_publish_marks(own, made, n, token, to);
    /* A batch cannot intercept individual Rust atomics. Redirect each occurrence
       after the watched claim to storage that exposes an attempted publication. */
    copy_prefix late = {.queued = token};
    uint64_t batch[64];
    int live = (__atomic_load_n(fx_cas_watch, __ATOMIC_ACQUIRE) & SUBMIT_MARK) != 0;
    for (size_t i = 0; i < n; ++i) {
        batch[i] = own[i];
        if (own[i] != (uintptr_t)(fx_cas_watch + 1)) continue;
        if (!live) batch[i] = (uintptr_t)(&late + 1);
        live = 0;
    }
    const uint64_t copies = hos_nvn_publish_marks(batch, made, n, token, to);
    if (late.queued != token) ++fx_cas_late;
    return copies;
}
static uint64_t mark_position(uint64_t q) { return hos_nvn_mark_position(q, &held_gen, held_flush_after); }
#endif
static void check_handle(uint64_t h) {
    ++handle_checks;
    if (expected_handle && h != expected_handle) die("read the next handle before charging the previous one");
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
    cmd_rec *r = &host_rec;
    const size_t used = 65536 - OP_RESERVE;
    uint8_t *seed = NULL;
    if (!pool_off()) {
        seed = hos_xmalloc(65536, "seed recording pool");
        pool_put(seed, 16);
    }
    fx_segment_updates = 0;
    uint8_t *first = cmd_space_rec(r, used - 8, NULL);
    if (r->seg != first || r->cur != first + used - 8 || (seed && first != seed)) return 0;
    memset(first, 0xab, used);
    if (cmd_space_rec(r, 8, NULL) != first + used - 8 || r->cur != first + used) return 0;
    if (cmd_space_rec(r, 0, NULL) != first + used || r->seg != first || r->end - r->seg != 65536 || fx_segment_updates != 1)
        return 0;
    fx_segment_updates = 0;
    /* END needs a new segment. BEGIN rewinds it and wraps the physical count.
       Neither marker charges the guest's hardware budget. */
    const nvn_op_hdr end = {NOP_END, 8}, begin = {NOP_BEGIN, 8};
    nvn_cmd o = {.recording = 1, .cmd_used = UINT64_MAX - 15, .hw_used = UINT64_MAX};
    rec_node *node = finish_recording(&o, r);
    copy_prefix *p = (copy_prefix *)node->copy - 1;
    if (node->marked || node->ctl != UINT64_MAX || o.ctl_used != 64 || p->bytes != sizeof *p + used + 8 ||
        memcmp(node->copy, r->seg, used + 8)) return 0;
    if (!node->embedded) free(node);
    AcquireSRWLockExclusive(&copy_lock);
    dead_copy_add(p, 0, 0);
    free_dead_copies(0);
    copy_unlock_let_go();
    if (ndead || copy_bytes) return 0;
    printf("segment byte counter updates on growth: %u\n", fx_segment_updates);
    if (fx_segment_updates != 1 || o.recording || o.cmd_used != UINT64_MAX - 7 || o.last_rec != 8 || o.hw_used != UINT64_MAX)
        return 0;
    if (r->end - r->seg != 131072 || r->cur != r->seg + used + 8 || seg_bytes != 131072 || seg_count != 1 ||
        memcmp(r->seg + used, &end, sizeof end)) return 0;
    for (size_t i = 0; i < used; ++i) if (r->seg[i] != 0xab) return 0;
    o.recording = 1;
    cmd_boundary(&o, r, NOP_BEGIN);
    if (fx_segment_updates != 1 || !o.recording || o.cmd_used || o.rec_start != UINT64_MAX - 7 ||
        o.hw_start != UINT64_MAX || o.hw_used != UINT64_MAX || o.last_rec != 8 || r->cur != r->seg + 8 ||
        memcmp(r->seg, &begin, sizeof begin)) return 0;
    if (!pool_off()) {
        unsigned cls;
#if defined(A64_RUNTIME) && !defined(LS_NVN_C)
        void *block = hos_nvn_pool_take(65535, &cls);
#else
        void *block = pool_get(65535, &cls, "reuse");
#endif
        if (block != first || cls != 16) return 0;
        free(block);
    }
    free(r->seg);
    r->seg = r->cur = r->end = NULL;
    return 1;
}
#if defined(A64_RUNTIME) && !defined(LS_NVN_C)
static void *fx_reject_node(size_t n, const char *what) {
    return !strcmp(what, "native NVN: recording node") ? NULL : hos_xmalloc(n, what);
}
static unsigned mark_probes;
static void *fx_reject_mark(uint64_t a, uint64_t n) {
    if (a != WINDOW - 8 || n != 16 || mark_probes++) abort();
    return NULL;
}
static void *fx_no_mark(uint64_t a, uint64_t n) {
    (void)a;
    (void)n;
    die("marked a failed descriptor");
    return NULL;
}
#endif
int fx_recording_copies(void) {
    const nvn_op_hdr ops[] = {{NOP_BEGIN, 8}, {NOP_END, 8}};
    const uint64_t ids[] = {7, 0x100000007ull, 11};
    const LONG64 before = copy_bytes;
#if defined(A64_RUNTIME) && !defined(LS_NVN_C)
    /* A separate node can fail after END and the copy. Retire that copy once. */
    _Alignas(8) uint8_t bytes[sizeof ops + OP_RESERVE];
    memcpy(bytes, ops, 8);
    cmd_rec slot = {.seg = bytes, .cur = bytes + 8, .end = bytes + sizeof bytes};
    nvn_cmd cmd = {.recording = 1, .ctl = CTL_G, .ctl_size = 64};
    const nvn_end_host host = {cmd_grow_rec, fx_reject_node, progs_count, unpublish_progs, fx_no_mark};
    const nvn_finished failed = hos_nvn_end_recording(&slot, &cmd, 1, &host, (volatile int64_t *)&copy_bytes);
    if (failed.node || !failed.copy || cmd.ctl_used != 64 || cmd.recording || copy_bytes != before + 48 ||
        memcmp(failed.copy, ops, sizeof ops)) return 0;
    AcquireSRWLockExclusive(&copy_lock);
    dead_copy_add((copy_prefix *)failed.copy - 1, 0, 0);
    free_dead_copies(0);
    copy_unlock_let_go();
    if (ndead || copy_bytes != before) return 0;
    /* A failed range check happens after the descriptor charge. Both
       objects remain private and the caller can retire the copy once. */
    slot.cur = bytes + 8;
    cmd = (nvn_cmd){.recording = 1, .ctl = WINDOW - 8, .ctl_size = 64};
    const nvn_end_host checked = {cmd_grow_rec, hos_xmalloc, progs_count, unpublish_progs, fx_reject_mark};
    mark_probes = 0;
    const nvn_finished rejected = hos_nvn_end_recording(&slot, &cmd, 1, &checked, (volatile int64_t *)&copy_bytes);
    if (!rejected.node || !rejected.copy || rejected.node->copy != rejected.copy || rejected.node->embedded ||
        rejected.node->marked != HOS_NVN_MARK_RANGE || rejected.node->ctl != WINDOW - 8 || mark_probes != 1 ||
        cmd.ctl_used != 64 || cmd.recording || copy_bytes != before + 48 || memcmp(rejected.copy, ops, sizeof ops))
        return 0;
    free(rejected.node);
    AcquireSRWLockExclusive(&copy_lock);
    dead_copy_add((copy_prefix *)rejected.copy - 1, 0, 0);
    free_dead_copies(0);
    copy_unlock_let_go();
    if (ndead || copy_bytes != before) return 0;
#endif
    for (unsigned k = 1; k <= 3; ++k) {
        /* 56, 64 and 72 bytes. Only the last needs the next size class. */
        const unsigned cls = pool_off() ? POOL_MAX + 1 : k == 3 ? 7 : 6;
        void *seed = NULL;
        if (!pool_off()) {
            seed = hos_xmalloc((size_t)1 << cls, "seed recording copy");
            memset(seed, 0xab, (size_t)1 << cls);
            pool_put(seed, cls);
        }
        progs_count(ids, k, 1);
        uint8_t *copy = flatten((const uint8_t *)ops, sizeof ops, ids, k);
        copy_prefix *p = (copy_prefix *)copy - 1;
        if ((seed && p != seed) || p->cls != cls || p->magic != COPY_MAGIC || p->queued ||
            p->bytes != sizeof *p + sizeof ops || p->nprogs != k || copy_bytes - before != 48 + 8 * k ||
            memcmp(copy, ops, sizeof ops) || memcmp(copy_progs(p), ids, 8 * k)) return 0;
#if defined(A64_RUNTIME) && !defined(LS_NVN_C)
        /* A resubmission owns a separate count and mark, even on a bad header.
           The host can retire both allocations without touching the old mark. */
        uint8_t *again = NULL;
        nvn_op_hdr bad = {0};
        p->queued = SUBMIT_MARK | 7;
        if (k == 3) put_hdr(copy, NOP_COUNT_, 8);
        const int result = hos_nvn_submit_copy(p, pool_off(), hos_xmalloc, progs_count, (volatile int64_t *)&copy_bytes,
                                               gw, &bad, &again);
        if (!again || again == copy || p->queued != (SUBMIT_MARK | 7) || result != (k == 3 ? -1 : 0) ||
            (k == 3 && (bad.op != NOP_COUNT_ || bad.size != 8))) return 0;
        const copy_prefix *other = (const copy_prefix *)again - 1;
        if (other->queued || other->nprogs != k || other->bytes != p->bytes || copy_bytes - before != 2 * (48 + 8 * k) ||
            memcmp(again, copy, sizeof ops) || memcmp(copy_progs(other), ids, 8 * k)) return 0;
        p->queued = 0;
#endif
        AcquireSRWLockExclusive(&copy_lock);
#if defined(A64_RUNTIME) && !defined(LS_NVN_C)
        dead_copy_add((copy_prefix *)again - 1, 0, 1);
#endif
        dead_copy_add(p, 0, 0);
        free_dead_copies(0);
        copy_unlock_let_go();
        if (copy_bytes != before || prog_used) return 0;
    }
    /* Two passes before unlocking append to the same list. Only copies
       1 and 3 belong to the submit. The zero-serial original still costs bytes. */
    copy_prefix *copies[4];
    for (unsigned k = 0; k < 4; ++k) {
        progs_count(ids, k, 1);
        copies[k] = (copy_prefix *)flatten((const uint8_t *)ops, sizeof ops, ids, k) - 1;
    }
    const uint64_t expected[] = {7, 7, 0x100000007ull, 11, 7, 0x100000007ull};
    AcquireSRWLockExclusive(&copy_lock);
    for (unsigned k = 0; k < 4; ++k) dead_copy_add(copies[k], 0, k & 1);
    free_dead_copies(1);
    int ok = ndead == 2 && nlet_go == 4 && !memcmp(let_go, expected, 4 * sizeof *let_go) && copy_bytes - before == 112;
    free_dead_copies(0);
    ok &= !ndead && nlet_go == 6 && !memcmp(let_go, expected, sizeof expected) && copy_bytes == before && prog_used == 3;
    copy_unlock_let_go();
    return ok && !nlet_go && !prog_used;
}
static void fx_release_middle(unsigned step, int sweep, unsigned stride) {
    const nvn_op_hdr ops[] = {{NOP_BEGIN, 8}, {NOP_END, 8}};
    const uint64_t ids[] = {7, 0x100000007ull, 11};
    uint64_t handles[34];
    const unsigned shift = rec_shift;
    if (stride == 4096) rec_shift = 12;
    nvn_cmd cmd = {.ctl = CTL_G + sweep, .ctl_size = 34 * stride};
    for (unsigned i = 0; i < 34; ++i) {
        const unsigned count = i % 2 ? 3 : 2;
        cmd.ctl_used = ((i * step) % 34) * stride;
        progs_count(ids, count, 1);
        uint8_t *copy = flatten((const uint8_t *)ops, sizeof ops, ids, count);
        handles[i] = (uintptr_t)copy;
        rec_node *n = recording_node(&cmd, copy);
        AcquireSRWLockExclusive(&copy_lock);
        publish_recording(n);
        ReleaseSRWLockExclusive(&copy_lock);
    }
    fx_remove_calls = fx_release_visits = 0;
    ++fx_pushed;
    if (sweep) {
        /* Bucket zero is in the first slice. Change either word of an unaligned mark. */
        for (unsigned i = 1; i < 33; ++i) fx_mem[cmd.ctl + i * stride + (i % 2 ? 0 : 8)] ^= 1;
        AcquireSRWLockExclusive(&copy_lock);
        if (sweep_overwritten_copies() != 32) die("changed control marks");
        copy_unlock_let_go();
    } else release_copies(CTL_G + stride, CTL_G + 33 * stride);
    printf("Rust calls to %s 32 of 34 handles: %u\n", sweep ? "sweep" : stride == 4096 ? "unmap" : "remove", fx_remove_calls);
#if defined(A64_RUNTIME) && !defined(LS_NVN_C)
    if (fx_remove_calls != 1) die("expected a single removal pass");
#endif
    if (nlive != 2 || ncopies != 2 || ndead != 32) die("release range counts");
    printf("host release visits: %u / 32\n", fx_release_visits);
#if defined(A64_RUNTIME) && !defined(LS_NVN_C)
    if (fx_release_visits != (pool_off() ? 32u : 16u)) die("incorrect standalone node count");
#endif
    if (dead_first != fx_pushed) die("release boundary position");
#if defined(A64_RUNTIME) && !defined(LS_NVN_C)
    if (dead_first_owned != UINT64_MAX) die("an original advanced the owned-copy threshold");
#endif
    for (size_t i = 0; i < ndead; ++i)
        if (dead[i].own || dead[i].after != fx_pushed) die("release ownership or position");
    release_copies(1, 2);
    if (ndead != 32) die("release before replay");
    unsigned remaining = 32;
    for (unsigned i = 0; i < 34; ++i) {
        const unsigned slot = (i * step) % 34;
        const int survives = !slot || slot == 33;
        const copy_prefix *p = (copy_prefix *)(uintptr_t)handles[i] - 1;
        if (live_handle_seen(handles[i]) != survives || p->magic != (survives ? COPY_MAGIC : 0)) die("release boundary");
        if (!survives && dead[stride == 4096 ? slot - 1 : --remaining].p != p) die("release order");
    }
    /* A second release can grow a full array with earlier entries pending. */
    copy_prefix *first = dead[0].p;
    ++fx_pushed;
    release_copies(CTL_G, CTL_G + 34 * stride);
    if (ndead != 34 || dead[0].p != first || dead_first != fx_pushed - 1 ||
        dead[31].after != fx_pushed - 1 || dead[32].after != fx_pushed || dead[33].after != fx_pushed)
        die("release lost the pending batch");
    fx_replayed = fx_pushed - 1;
    fx_pool_calls = 0;
    release_copies(1, 2);
    printf("host pool calls for 32 retirements: %u\n", fx_pool_calls);
#if defined(A64_RUNTIME) && !defined(LS_NVN_C)
    if (fx_pool_calls != 1) die("expected one pool return batch");
#endif
    if (ndead != 2 || dead_first != fx_pushed) die("second release retired early");
    fx_replayed = fx_pushed;
    release_copies(1, 2);
    rec_shift = shift;
    if (nlive || ncopies || ndead || prog_used || copy_bytes) die("survivor retirement");
}
static void fx_sweep_wrap(void) {
    /* The first slice ran in fx_release_middle. Advance to the slice crossing bucket zero. */
    const unsigned start = REC_BUCKETS / SWEEP_SLICE * SWEEP_SLICE;
    const unsigned stop = start + SWEEP_SLICE - REC_BUCKETS;
    const unsigned bins[] = {start, REC_BUCKETS - 1, 0, stop - 1, start - 1, stop, 1, 2, 3};
    const uint64_t address[] = {8, 24, 40, WINDOW - 16, 56, 72, WINDOW - 15, UINT64_MAX - 7, 88};
    const nvn_op_hdr ops[] = {{NOP_BEGIN, 8}, {NOP_END, 8}};
    uint64_t handles[9];
    AcquireSRWLockExclusive(&copy_lock);
    for (unsigned i = 1; i < REC_BUCKETS / SWEEP_SLICE; ++i) sweep_overwritten_copies();
    for (unsigned i = 0; i < 9; ++i) {
        /* Place the links directly to isolate traversal from the address hash. */
        rec_node *n = calloc(1, sizeof *n);
        if (!n) exit(4);
        n->copy = flatten((const uint8_t *)ops, sizeof ops, NULL, 0);
        n->ctl = address[i];
        n->marked = i != 8;
        rec_buckets[bins[i]] = n;
        ++ncopies;
        handles[i] = (uintptr_t)n->copy;
        live_handle_add(handles[i]);
    }
    if (sweep_overwritten_copies() != 4 || ncopies != 5 || nlive != 5 || ndead != 4) die("wrapped sweep counts");
    for (unsigned i = 0; i < 9; ++i) {
        if (live_handle_has(handles[i]) != (i >= 4)) die("swept outside the slice or readable marks");
        if (i < 4 && dead[i].p != (copy_prefix *)(uintptr_t)handles[i] - 1) die("wrapped sweep order");
    }
    copy_unlock_let_go();
    release_copies(0, UINT64_MAX);
    release_copies(1, 2);
    if (nlive || ncopies || ndead || copy_bytes) die("wrapped sweep retirement");
}
int fx_recording_nodes(void) {
#if defined(A64_RUNTIME) && !defined(LS_NVN_C)
    /* A mixed suffix crosses two pool lock boundaries. Fallback blocks
       reach free in removal order, pooled blocks come back in reverse. */
    enum { N = 131 };
    dead_copy entries[N];
    copy_prefix *blocks[N];
    size_t heap = 0;
    for (unsigned i = 0; i < N; ++i) {
        const int pooled = !pool_off() && i % 3;
        heap += !pooled;
        blocks[i] = hos_xcalloc(1, pooled ? 256 : sizeof(copy_prefix), "retired recording");
        blocks[i]->cls = pooled ? 8 : POOL_MAX + 1;
        entries[i] = (dead_copy){blocks[i], 0, 0};
    }
    AcquireSRWLockExclusive(&copy_lock);
    const size_t discard = hos_nvn_recycle_copies(entries, N);
    ReleaseSRWLockExclusive(&copy_lock);
    if (discard != heap) die("heap fallback count");
    size_t end = N;
    for (unsigned i = N; i--;)
        if (pool_off() || !(i % 3)) {
            if (entries[--end].p != blocks[i]) die("heap fallback order");
            free(blocks[i]);
        }
    for (unsigned i = 0; i < N; ++i)
        if (!pool_off() && i % 3) {
            unsigned cls;
            if (hos_nvn_pool_take(256, &cls) != blocks[i] || cls != 8) die("recycled recording order");
            free(blocks[i]);
        }
    printf("mixed retirement: %zu heap, %zu pooled\n", heap, N - heap);
#endif
    fx_mem = calloc(1, WINDOW);
    rec_buckets = calloc(REC_BUCKETS, sizeof *rec_buckets);
    if (!fx_mem || !rec_buckets) exit(4);
    /* Exercise repeated growth inside a single retirement batch. */
    cap_dead = 2;
    dead = hos_xcalloc(cap_dead, sizeof *dead, "retirement fixture");
    fx_release_middle(13, 1, 64);
    fx_sweep_wrap();
    node_allocations = 0;
    fx_unlocks[0] = fx_unlocks[1] = 0;
#if defined(A64_RUNTIME) && !defined(LS_NVN_C)
    fx_drains = 0;
#endif
    const nvn_op_hdr ops[] = {{NOP_BEGIN, 8}, {NOP_END, 8}};
    const uint64_t ids[] = {7, 0x100000007ull, 11, 12, 13, 14, 15};
    _Alignas(8) uint8_t segment[sizeof ops + OP_RESERVE];
    host_rec.seg = host_rec.cur = segment;
    host_rec.end = segment + sizeof segment;
    for (int sweep = 0; sweep < 2; ++sweep) {
        for (unsigned k = 2; k <= 7; ++k) {
            nvn_cmd cmd = {.recording = 1, .ctl = CTL_G, .ctl_size = 128, .ctl_used = 64};
            if (!sweep && k == 2) cmd.ctl_size = 64;   /* exhausted, tied to the base */
            if (!sweep && k == 3) cmd.ctl_size = 96;   /* partial descriptor */
            if (!sweep && k == 4) cmd.ctl = 0;
            if (k == 7) ++cmd.ctl;   /* marks need not be word-aligned */
            memset(fx_mem + CTL_G, 0, 128);
            cmd_boundary(&cmd, &host_rec, NOP_BEGIN);
            for (unsigned i = 0; i < k; ++i) rec_prog(&host_rec, ids[i]);
            rec_node *n = finish_recording(&cmd, &host_rec);
            uint8_t *copy = n->copy;
            copy_prefix *p = (copy_prefix *)copy - 1;
            if (cmd.recording || cmd.cmd_used != sizeof ops || cmd.hw_used || host_rec.nprogs || p->nprogs != k ||
                p->bytes != sizeof *p + sizeof ops || memcmp(copy, ops, sizeof ops) ||
                memcmp(copy_progs(p), ids, k * sizeof *ids)) die("finished recording");
            const uint64_t mark_at = CTL_G + 64 + (k == 7);
            uint64_t mark[2];
            memcpy(mark, fx_mem + mark_at, sizeof mark);
            const uint64_t at = !cmd.ctl ? UINT64_MAX : cmd.ctl_size == 64 ? CTL_G : mark_at;
            const int marked = sweep || k >= 5;
            if (cmd.ctl_used != 128 || n->ctl != at || n->marked != marked ||
                mark[0] != (marked ? COPY_MARK : 0) || mark[1] != (marked ? (uintptr_t)copy : 0) ||
                fx_mem[CTL_G] || fx_mem[mark_at - 1] || fx_mem[mark_at + sizeof mark]) die("recording descriptor");
            int fits = 0;
#if defined(A64_RUNTIME) && !defined(LS_NVN_C)
            /* 64 and 104 bytes lack room. 72 through 96 fit with their serials in 128 bytes. */
            fits = !pool_off() && k >= 3 && k <= 6;
#endif
            if (n->embedded != fits || (fits && (void *)n != (void *)(copy_progs(p) + k))) die("node placement");
            p->queued = SUBMIT_MARK | 7;
            AcquireSRWLockExclusive(&copy_lock);
            publish_recording(n);
            if (!cmd.ctl) unlink_recording(&rec_buckets[rec_bucket(n->ctl)], 0);   /* no range covers the sentinel */
            if (sweep) {
                for (unsigned i = 0; i < REC_BUCKETS; i += SWEEP_SLICE) sweep_overwritten_copies();
                if (!ncopies) die("swept a live mark");
                fx_mem[mark_at] ^= 1;
                for (unsigned i = 0; i < REC_BUCKETS; i += SWEEP_SLICE) sweep_overwritten_copies();
            }
            copy_unlock_let_go();
            if (!sweep) {
                fx_bucket_visits = fx_remove_calls = 0;
                if (k == 6) release_copies(0, UINT64_MAX);
                else release_copies(CTL_G, CTL_G + 128);
                if (k == 6 && fx_bucket_visits + fx_remove_calls != 1) die("unexpected full-range work");
            }
            fx_bucket_visits = fx_remove_calls = 0;
            release_copies(0, UINT64_MAX);
            if (nlive || ncopies || ndead != 1 || p->magic || prog_used != k ||
                memcmp(copy, ops, sizeof ops) || memcmp(copy_progs(p), ids, 8 * k)) die("unsettled recording");
            __atomic_store_n(&p->queued, 0, __ATOMIC_RELEASE);
            release_copies(0, UINT64_MAX);
            if (k == 2 && !sweep) printf("two full ranges with only pending retirement: %u visits\n", fx_bucket_visits);
            if (fx_bucket_visits || fx_remove_calls) die("walked empty recording buckets");
            if (ndead || prog_used || copy_bytes) die("settled recording");
        }
    }
    free(host_rec.progs - PSEEN);
    host_rec.progs = NULL;
    host_rec.cap_progs = 0;
    host_rec.seg = host_rec.cur = host_rec.end = NULL;
    printf("recording node allocations: %u / 12\n", node_allocations);
    printf("retirement unlocks: %u empty, %u with serials\n", fx_unlocks[0], fx_unlocks[1]);
    if (fx_unlocks[0] != 30 || fx_unlocks[1] != 12) die("unexpected retirement batches");
#if defined(A64_RUNTIME) && !defined(LS_NVN_C)
    if (fx_drains != fx_unlocks[1]) die("empty batch crossed into Rust");
#endif
    unsigned expected = 12;
#if defined(A64_RUNTIME) && !defined(LS_NVN_C)
    if (!pool_off()) expected = 4;
#endif
    if (node_allocations != expected) die("recording node allocation count");
    fx_release_middle(1, 0, 64);
    fx_release_middle(13, 0, 64);   /* interleaved addresses put a survivor inside the removed run */
    fx_release_middle(13, 0, 4096);   /* 32 occupied buckets, in page order */
    return 0;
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
    if (o->recording) die("END left command recording");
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
int fx_invalid_mark(void) {
    fx_open();
    _Alignas(8) uint8_t bytes[16 + OP_RESERVE] = {0};
    const nvn_op_hdr begin = {NOP_BEGIN, 8};
    memcpy(bytes, &begin, sizeof begin);
    cmd_rec slot = {.seg = bytes, .cur = bytes + 8, .end = bytes + sizeof bytes};
    nvn_cmd cmd = {.recording = 1, .ctl = WINDOW - 8, .ctl_size = 64};
    (void)finish_recording(&cmd, &slot);
    return 0;
}
int fx_invalid_commands(int truncated, int submit) {
    fx_open();
    Ctx c = {.x = {submit ? QUEUE_G : CMD_G, 2, truncated ? WINDOW - 8 : 0}};
    if (submit) n_nvnQueueSubmitCommands(&c, NULL);
    else n_nvnCommandBufferCallCommands(&c, NULL);
    return 0;
}
#if defined(A64_RUNTIME) && !defined(LS_NVN_C)
static unsigned list_allocations, fail_at;
static void *fail_list(void *old, size_t size, const char *what) {
    if (old) die("resized a published program list in place");
    return ++list_allocations == fail_at ? NULL : hos_xrealloc(NULL, size, what);
}
#endif
uint64_t fx_inline_hw(void) {   /* (a recording with a program bind, called by another: what the call adds to GetCommandMemoryUsed) */
    Ctx c;
    memset(&c, 0, sizeof c);
    nvn_cmd *o = (nvn_cmd *)(fx_mem + CMD_G);
    c.x[0] = CMD_G;
    n_nvnCommandBufferBeginRecording(&c, NULL);
    c.x[1] = PROG_G, c.x[2] = 0x1f;
    n_nvnCommandBufferBindProgram(&c, NULL);
    const uint64_t called = fx_end(o);
    const size_t body = host_rec.cur - host_rec.seg - 16;
    n_nvnCommandBufferBeginRecording(&c, NULL);
    const uint64_t empty = fx_end(o);
    c.x[1] = c.x[2] = 0;
    n_nvnCommandBufferBeginRecording(&c, NULL);
    const uint64_t hw0 = o->hw_used;
    inline_recording(o, called, NULL);
    const uint64_t charge = o->hw_used - hw0;
    for (int copy = 0; copy <= 1; ++copy) {
        watch_action = copy ? "copied" : "called";
        nwatch_handles = 1;
        const uint64_t start = o->hw_used;
        void (*invoke)(Ctx *, void *) = copy ? n_nvnCommandBufferCopyCommands : n_nvnCommandBufferCallCommands;
        c.x[1] = c.x[2] = 0;
        cmd_reads = slot_reads = handle_checks = watches = 0;
        invoke(&c, NULL);
        if (cmd_reads || slot_reads || handle_checks || watches || o->hw_used != start) die("empty inline batch changed state");
        c.x[1] = 8, c.x[2] = LIST_G + copy;   /* also exercise an unaligned array */
        memset(fx_mem + c.x[2], 0, 64);
        memcpy(fx_mem + c.x[2], &called, sizeof called);
        invoke(&c, NULL);
        printf("%s: command lookups %u, slot lookups %u, handle checks %u, watches %u\n",
               watch_action, cmd_reads, slot_reads, handle_checks, watches);
#if defined(A64_RUNTIME) && !defined(LS_NVN_C)
        const unsigned watched_slots = 1, mixed_slots = 1;
#else
        const unsigned watched_slots = 8, mixed_slots = 509;
#endif
        if (cmd_reads != 1 || slot_reads != watched_slots || handle_checks != 8 || watches != 8 || o->hw_used - start != 8 * charge)
            die("incorrect inline batch");
        /* Empty bodies validate their handles but never acquire a slot. The
           mixed batch crosses the initial 64 KiB segment with snapshot binds. */
        nwatch_handles = 0;
        c.x[1] = 1, c.x[2] = LIST_G;
        memcpy(fx_mem + LIST_G, &empty, 8);
        cmd_reads = slot_reads = handle_checks = 0;
        const size_t used = host_rec.cur - host_rec.seg;
        const uint64_t old = o->cmd_used, hw = o->hw_used;
        o->last_rec = 7;
        invoke(&c, NULL);
        if (cmd_reads != 1 || slot_reads || handle_checks != 1 || o->last_rec != 7 || o->cmd_used != old || o->hw_used != hw)
            die("empty recording changed state");
        c.x[1] = 512;
        for (unsigned i = 0; i < 512; ++i)
            memcpy(fx_mem + LIST_G + 8 * i, i == 0 || i == 256 || i == 511 ? &empty : &called, 8);
        cmd_reads = slot_reads = handle_checks = fx_inline_calls = 0;
        invoke(&c, NULL);
        printf("%s: 512 handles, 509 nonempty, %u slot lookups\n", watch_action, slot_reads);
#if defined(A64_RUNTIME) && !defined(LS_NVN_C)
        if (fx_inline_calls != 509) die("expected one inline call per nonempty recording");
#endif
        if (cmd_reads != 1 || slot_reads != mixed_slots || handle_checks != 512 || o->last_rec ||
            o->cmd_used - old != 509 * body || o->hw_used - hw != 509 * charge || host_rec.cur != host_rec.seg + used + 509 * body)
            die("incorrect mixed inline batch");
        for (unsigned i = 0; i < 509; ++i)
            if (memcmp(host_rec.seg + used + i * body, (const uint8_t *)(uintptr_t)called + 8, body)) die("incorrect inline bytes");
        /* The first copy makes the next word a valid handle. Also check
           unsigned wraparound of the guest's separate hardware charge. */
        c.x[1] = 2, c.x[2] = CMD_G + offsetof(nvn_cmd, game_size);
        o->game_size = expected_handle = called;
        o->cmd_used = called - body;
        o->hw_used = UINT64_MAX;
        invoke(&c, NULL);
        expected_handle = 0;
        if (o->cmd_used != called + body || o->hw_used != 2 * charge - 1 || o->last_rec) die("aliased inline accounting");
    }
    /* A recording with a serial tail. All 33 filter indices are distinct. */
    nwatch_handles = 0;
    o->recording = 0;
    n_nvnCommandBufferBeginRecording(&c, NULL);
    c.x[1] = PROG_G, c.x[2] = 0x1f;
    for (unsigned i = 0; i < 33; ++i) {
        fx_prog()->serial = 42 + i;
        n_nvnCommandBufferBindProgram(&c, NULL);
    }
    cmd_boundary(o, &host_rec, NOP_END);
    if (o->recording) die("END left serial batch recording");
    const unsigned count = host_rec.nprogs;
    const unsigned kept = env_on_or("HOS_NVN_PROG_COPY", 1) && env_on_or("HOS_NVN_PROG_KEEP", 1);
    if (count != (kept ? 33 : 0)) die("inline source serials");
    const size_t bytes = (size_t)(host_rec.cur - host_rec.seg);
    uint8_t *batch = flatten(host_rec.seg, bytes, host_rec.progs, count);
    n_nvnCommandBufferBeginRecording(&c, NULL);
    const int64_t moved = prog_moved;
    const uint64_t before = o->hw_used;
#if defined(A64_RUNTIME) && !defined(LS_NVN_C)
    const hos_nvn_inline_host failing = {prog_seen, &prog_moved, fail_list, publish_progs, cmd_grow_rec};
    /* Reject unrepresentable copy bounds before a single body read, growth
       callback or counter change. The queued field is independent metadata. */
    copy_prefix bad = {.bytes = sizeof bad + 15, .queued = UINT64_MAX};
    const uint64_t initial = o->cmd_used;
    uint8_t *const cursor = host_rec.cur;
    if (hos_nvn_inline_copy(o, &host_rec, &bad, &failing) != -1) die("short recording accepted");
    bad.bytes = sizeof bad + 17, bad.nprogs = 1;
    if (hos_nvn_inline_copy(o, &host_rec, &bad, &failing) != -1) die("misaligned program tail accepted");
    bad.bytes = PTRDIFF_MAX - 7;
    if (hos_nvn_inline_copy(o, &host_rec, &bad, &failing) != -1 || host_rec.cur != cursor ||
        o->cmd_used != initial || o->hw_used != before || prog_moved != moved || bad.queued != UINT64_MAX)
        die("overflowing program tail changed recording");
    for (fail_at = 1; count && fail_at <= 2; ++fail_at) {
        /* Each successful append is visible even if the next growth fails.
           The cursor, guest charges and transfer counter commit only at the end. */
        cmd_rec slot = {.seg = host_rec.seg, .cur = host_rec.cur, .end = host_rec.end};
        const uint64_t used = o->cmd_used, last = o->last_rec;
        const unsigned published = fail_at == 1 ? 0 : 16;
        list_allocations = 0;
        if (hos_nvn_inline_copy(o, &slot, (const copy_prefix *)batch - 1, &failing) ||
            list_allocations != fail_at || slot.cur != host_rec.cur || prog_moved != moved ||
            o->cmd_used != used || o->hw_used != before || o->last_rec != last)
            die("failed inline allocation %u committed a recording", fail_at);
        if (slot.nprogs != published || slot.cap_progs != published || !!slot.progs != !!published)
            die("failed inline allocation %u changed the published prefix", fail_at);
        if (published) {
            for (unsigned i = 0; i < published; ++i)
                if (slot.progs[i] != 42 + i) die("lost inline serial %u on growth failure", i);
            unpublish_progs(&slot);
            free(slot.progs - PSEEN);
        }
    }
#endif
    fx_inline_calls = 0;
    inline_recording(o, (uintptr_t)batch, NULL);
    printf("Rust calls to inline %u program serials: %u\n", count, fx_inline_calls);
#if defined(A64_RUNTIME) && !defined(LS_NVN_C)
    if (fx_inline_calls != 1) die("expected one inline call");
#endif
    if (host_rec.nprogs != count || prog_moved != moved + (count != 0) ||
        o->hw_used - before != 33 * charge || memcmp(host_rec.seg + 8, batch + 8, bytes - 16))
        die("inline transfer mismatch");
    for (unsigned i = 0; i < count; ++i)
        if (host_rec.progs[i] != 42 + i) die("inline serial order");
    return charge;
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
    /* One or eight different originals, and the final slot of a full batch. */
    const uint64_t token = SUBMIT_MARK | 13;
    copy_prefix originals[64] = {0};
    uint64_t handles[64];
    int made[64] = {0};
    for (int n = 1; n <= 64; n *= 8) {
        for (int i = 0; i < n; ++i) {
            originals[i].queued = token;
            handles[i] = (uintptr_t)(&originals[i] + 1);
        }
        fx_mark_calls = 0;
        mark_held(handles, made, n, token, 11);
        printf("Rust mark calls for %d originals: %u\n", n, fx_mark_calls);
#if defined(A64_RUNTIME) && !defined(LS_NVN_C)
        if (fx_mark_calls != 1) return 0;
#endif
        for (int i = 0; i < n; ++i)
            if (originals[i].queued != 11) return 0;
    }
    fx_arrays(1);
    uint64_t prior = fx_recording(), a = fx_recording(), b = fx_recording();
    /* A handle can alias the queue's counter. Copy before incrementing. */
    nvn_queue *queue = (nvn_queue *)(fx_mem + QUEUE_G);
    queue->submits = prior;
    Ctx first = {.x = {QUEUE_G, 1, QUEUE_G + offsetof(nvn_queue, submits)}};
    n_nvnQueueSubmitCommands(&first, NULL);
    held_flush();
    if (fx_pushed != 1 || fx_jobs[0].n != 1 || fx_jobs[0].h[0] != prior || queue->submits != prior + 1) return 0;
    /* A single submission can append more than one doubling's worth of
       owned copies. Seed a small list, as the release-range fixture does. */
    if (ndead || dead || cap_dead) return 0;
    cap_dead = 2;
    dead = hos_xcalloc(cap_dead, sizeof *dead, "owned retirement fixture");
    const size_t originals_before = ncopies;
    fx_arrays(2);
    uint64_t list[64];
    for (int i = 0; i < 64; ++i) list[i] = i % 3 == 0 ? prior : i % 3 == 1 ? a : b;
    memcpy(fx_mem + LIST_G + 1, list, sizeof list);
    Ctx c = {.x = {QUEUE_G, 64, LIST_G + 1}};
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
    if (copies != 22 || ndead != copies || cap_dead != 32 || dead_first != 2 || ncopies != originals_before) return 0;
#if defined(A64_RUNTIME) && !defined(LS_NVN_C)
    if (dead_first_owned != 2) return 0;
#endif
    /* Empty batches still receive tokens and are both pushed at flush. */
    Ctx empty = {.x = {QUEUE_G, 0, 0}};
    n_nvnQueueSubmitCommands(&empty, NULL);
    empty.x[2] = WINDOW - 1;
    n_nvnQueueSubmitCommands(&empty, NULL);
    held_flush();
    return fx_pushed == 4 && !fx_jobs[2].n && !fx_jobs[3].n && queue->submits == prior + 4 && submit_tokens == 4;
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
    n->ctl = CTL_G, n->copy = (uint8_t *)(uintptr_t)h;
    publish_recording(n);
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
