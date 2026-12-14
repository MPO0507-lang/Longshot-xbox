/* host/nvn_native.c's recording, the programs' serials, set_shaders, the submit, the dead copies and the virtual pools'
   maps (cut), with the fixture's queue, lowering and guest memory (keep_replay.cpp replays it). */
#include <stdarg.h>
#include <stddef.h>
#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <windows.h>   /* (Linux: host/posix's) */
#include "../../nvn_records.h"
#include "longshot_env.h"
#ifndef _WIN32   /* (host/posix/win32_posix.c's: the one function of it the cut code calls, not inline in its windows.h) */
#include "cut/nvn_keep_posix.inc"
#endif

typedef struct { uint64_t x[32]; } Ctx;
#define RET(v) (c->x[0] = (uint64_t)(v))
#define WINDOW 0x100000ull
#define HOS_SYSTEM_BASE 0x1000ull   /* (the fixture's guest window: nvn_gpu_snapshot's floor) */
uint8_t *fx_mem;
#define A64_MEM fx_mem
#define HOS_SPACE_END WINDOW
static void *hos_guest_range(uint64_t a, uint64_t n) { return a < WINDOW && n <= WINDOW - a ? fx_mem + a : NULL; }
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
static unsigned fx_retire_grows, fx_retire_updates;
static void *hos_xrealloc(void *p, size_t n, const char *what) {
    if (!strcmp(what, "native NVN: let-go copies' serials")) ++fx_retire_grows;
    p = realloc(p, n);
    if (!p) exit(4);
    return p;
}
uint64_t fx_read_at;   /* (a case's, once: the game's thread while the replay reads that address) */
void (*fx_on_read)(void);
int nvn_gpu_read(uint64_t gpu, void *dst, uint64_t n) {   /* (the fixture's GPU addresses are its memory's offsets) */
    if (gpu >= WINDOW || n > WINDOW - gpu) return 0;
    if (fx_on_read && gpu == fx_read_at) {
        void (*f)(void) = fx_on_read;
        fx_on_read = NULL;
        f();
    }
    memcpy(dst, fx_mem + gpu, n);
    return 1;
}
int hos_mem_copy_out(uint64_t a, void *dst, uint64_t n);   /* (game_guest.c's: below) */
int hos_pages_given_back(uint64_t a, uint64_t n);   /* (hos_mem.c's: below) */

/* ---- the back end: the replay's queue (replay.cpp), submits and program releases in order ---- */
void fx_push(const uint64_t *h, int n);
uint64_t fx_pushed, fx_replayed;
void rx_nvn_submit(const uint64_t *h, int n) { fx_push(h, n); }
void rx_nvn_submit_q(const uint64_t *h, int n, uint64_t queue) { (void)queue; rx_nvn_submit(h, n); }
uint64_t rx_nvn_pushed(void) { return fx_pushed; }
uint64_t rx_nvn_replayed(void) { return fx_replayed; }
void program_released_locked_c(const nvn_prog *p);   /* (the renderer's nvn_program_released: replay.cpp) */
void rx_nvn_program_released(const nvn_prog *p) { program_released_locked_c(p); }
void rx_nvn_program_created(const nvn_prog *p) { (void)p; }
uint64_t fx_serial = 0x10;   /* (a case may skip serials) */
static uint64_t new_serial(void) { return ++fx_serial; }
static const char *stage_dump_dir(void) { return NULL; }
static void dump_stage(uint64_t code, uint64_t ctl) { (void)code, (void)ctl; }
void (*fx_away)(void);   /* (a case's, once: another thread, between a submission's resolve and its push) */
static int hos_vcore_away(void) { void (*f)(void) = fx_away; fx_away = NULL; if (f) f(); return 0; }
static void hos_vcore_back(void) {}
void hos_renderer_wait(void) {}

/* ---- the pool: malloc'd blocks ---- */
#define POOL_MAX 26
static volatile LONG64 seg_bytes, seg_count;
static int pool_off(void) { return 1; }   /* observe the retain count on every allocation */
static unsigned pool_class(size_t n) { (void)n; return 0; }
void (*fx_on_pool)(void);   /* (a case's, once: at the next pool block taken) */
static void *pool_get(size_t n, unsigned *cls, const char *what) {
    (void)what;
    if (fx_on_pool) {
        void (*f)(void) = fx_on_pool;
        fx_on_pool = NULL;
        f();
    }
    *cls = 0;
    void *b = malloc(n);
    if (!b) exit(4);
    return b;
}
static void pool_put(void *b, unsigned cls) { (void)cls; free(b); }
static void *hos_xmalloc(size_t n, const char *what) {
    unsigned cls;
    return pool_get(n, &cls, what);
}
#include "cut/nvn_keep_types.inc"
static cmd_rec first_chunk[1u << CMD_CHUNK_BITS];
static cmd_rec *cmd_chunks[CMD_CHUNKS] = {first_chunk};
#define host_rec first_chunk[1]
static cmd_rec *cmd_host(nvn_cmd *o) { (void)o; return &host_rec; }
static SRWLOCK cmd_lock = SRWLOCK_INIT;   /* (recording_lists': the one command buffer, slot 1) */
static uint32_t cmd_next = 2;
void (*fx_settle)(void);   /* (a case's: once, in copy_unlock_let_go, between the unlock and the count down) */
int fx_copy_lock_free(void);
static void fx_down_locked(void) {   /* (progs_count's: a count down with copy_lock held, which no caller may make) */
    printf("FAIL: own count: serials counted down with copy_lock held (copy_unlock_let_go counts after its unlock)\n");
    fflush(stdout);
    _Exit(1);
}
static uint64_t *live_handles;
static size_t live_cap, nlive;
static void live_handle_remove(uint64_t h) { (void)h; }   /* (release_copies' and the sweep's: no recording's block goes) */
static uint64_t held_count(void);   /* (release_copies' and the sweep's: defined with the held submits, later) */
static void fx_left_behind(void) {   /* (free_dead_copies': an earlier walk's serials still listed at a walk's start) */
    printf("FAIL: own count: an earlier walk's let-go serials still listed: copy_lock let go without copy_unlock_let_go\n");
    fflush(stdout);
    _Exit(1);
}
static void (*fx_between)(void);   /* (a case's: once, between nvn_program_bound's look at the lists and at the counts) */
int fx_remap_check, fx_remapped;   /* (a case's: another thread tries a remap during each copy, and between two) */
static int fx_mid;   /* (a copy ended at a virtual page's end: the next page's copy is to come) */
static _Thread_local unsigned fx_list_unlocks;
static _Thread_local unsigned fx_list_writes;
static _Thread_local unsigned fx_count_up;
static _Thread_local unsigned fx_shared_locks;
static void (*fx_before_list)(void);
static void fx_acquire_shared(SRWLOCK *l) {
    ++fx_shared_locks;
    if (l == &host_rec.plock && fx_before_list) {
        void (*f)(void) = fx_before_list;
        fx_before_list = NULL;
        f();
    }
    AcquireSRWLockShared(l);
}
static void fx_release_shared(SRWLOCK *l) {   /* (a remap could run between the two: the snapshot let its lock go) */
    if (l == &host_rec.plock) ++fx_list_unlocks;
    if (fx_remap_check && fx_mid) fx_remapped = 1;
    ReleaseSRWLockShared(l);
}
static void fx_acquire_exclusive(SRWLOCK *l) {
    if (l == &host_rec.plock) ++fx_list_writes;
    AcquireSRWLockExclusive(l);
}
#define AcquireSRWLockExclusive(l) fx_acquire_exclusive(l)
#define AcquireSRWLockShared(l) fx_acquire_shared(l)
#define ReleaseSRWLockShared(l) fx_release_shared(l)
static void check_handle(uint64_t h);
static LONG64 fx_add(volatile LONG64 *p, LONG64 delta) {
    if (delta < 0) ++fx_retire_updates;
    return InterlockedAdd64(p, delta);
}
#undef InterlockedAdd64
#define InterlockedAdd64 fx_add
#include "cut/nvn_keep_host.inc"
#undef InterlockedAdd64
#undef AcquireSRWLockExclusive
#undef AcquireSRWLockShared
#undef ReleaseSRWLockShared
#undef vmap_lock   /* (a broken build's) */
int fx_snapshot_edges(void) {
    uint8_t bytes[8] = {0x5a};
    fx_shared_locks = 0;
    for (unsigned i = 0; i < 64; ++i) {
        if (!nvn_gpu_snapshot(i, NULL, 0) || nvn_gpu_snapshot(i, bytes, 1) || bytes[0] != 0x5a) return 0;
    }
    unsigned skipped = fx_shared_locks;
    printf("empty and unbound snapshot locks: %u\n", skipped);
#ifdef A64_RUNTIME
    if (skipped || nvn_gpu_snapshot(HOS_SYSTEM_BASE, NULL, 1)) return 0;
#else
    if (skipped != 128) return 0;
#endif
    uint8_t memory[HOS_SYSTEM_BASE + sizeof bytes] = {0}, *saved = fx_mem;
    fx_mem = memory;
    int ok = nvn_gpu_snapshot(HOS_SYSTEM_BASE, bytes, sizeof bytes) &&
             fx_shared_locks == skipped + 1 && !memcmp(bytes, fx_mem + HOS_SYSTEM_BASE, sizeof bytes);
    fx_mem = saved;
    return ok;
}
static uint64_t fx_vpage[2];
static uint32_t fx_vrun[2];
uint64_t fx_gone_at, fx_gone_n;   /* (a case's: guest bytes the game gave back, which a copy that commits nothing fails on) */
uint64_t fx_back_at, fx_back_n, fx_back_mid;   /* (a case's: bytes given back that still read, zeros; _mid: given back mid-copy) */
uint64_t fx_map_end;   /* (a case's: the given-back bytes mapped again as their copy ends) */
int hos_pages_given_back(uint64_t a, uint64_t n) { return fx_back_n && a < fx_back_at + fx_back_n && fx_back_at < a + n; }
int hos_mem_copy_out(uint64_t a, void *dst, uint64_t n) {
    if (fx_remap_check && TryAcquireSRWLockExclusive(&vmap_lock)) fx_remapped = 1, ReleaseSRWLockExclusive(&vmap_lock);
    fx_mid = fx_remap_check && a + n == fx_vpage[0] + VPAGE;
    if (fx_gone_n && a < fx_gone_at + fx_gone_n && fx_gone_at < a + n) return 0;
    const void *src = hos_guest_range(a, n);
    if (!src) return 0;
    if (fx_back_mid && a < fx_back_mid + 0x100 && fx_back_mid < a + n) {   /* (the first half copied, then the pages given back) */
        memcpy(dst, src, n / 2);
        memset(fx_mem + fx_back_mid, 0, 0x100);
        fx_back_at = fx_back_mid, fx_back_n = 0x100, fx_back_mid = 0;
        memcpy((uint8_t *)dst + n / 2, (const uint8_t *)src + n / 2, n - n / 2);
        return 1;
    }
    if (fx_map_end && a < fx_map_end + 0x100 && fx_map_end < a + n) {   /* (the zeros copied, then the pages mapped again) */
        memcpy(dst, src, n);
        fx_back_n = fx_map_end = 0;
        return 1;
    }
    memcpy(dst, src, n);
    return 1;
}
#if defined(A64_RUNTIME) && !defined(LS_NVN_C)
static hos_nvn_map_view fx_vm;
#else
static struct nvn_vmap fx_vm;
#endif
void fx_vmap(uint64_t g0, uint64_t g1) {   /* (a virtual pool of two pages at VBASE, each a run of its own) */
    fx_vpage[0] = g0, fx_vpage[1] = g1, fx_vrun[0] = fx_vrun[1] = 1;
#if defined(A64_RUNTIME) && !defined(LS_NVN_C)
    if (hos_nvn_map_create(2 * VPAGE) != VBASE) abort();
    fx_vm = hos_nvn_map_find(VBASE);
    hos_nvn_remap(fx_vm.page, fx_vm.size, 0, VPAGE, g0);
    hos_nvn_remap(fx_vm.page, fx_vm.size, VPAGE, VPAGE, g1);
#else
    fx_vm.gpu = VBASE, fx_vm.size = 2 * VPAGE, fx_vm.page = fx_vpage, fx_vm.run = fx_vrun, fx_vm.next = NULL;
    vmaps = &fx_vm;
#endif
}
void fx_vmap_page(int i, uint64_t g) {   /* (a remap, under the lock as nvnMemoryPoolMapVirtual's) */
    AcquireSRWLockExclusive(&vmap_lock);
    fx_vpage[i] = g;
#if defined(A64_RUNTIME) && !defined(LS_NVN_C)
    hos_nvn_remap(fx_vm.page, fx_vm.size, i * VPAGE, VPAGE, g);
#endif
    ReleaseSRWLockExclusive(&vmap_lock);
}
static uint64_t fx_watch;
static int32_t fx_refs_at;
static void fx_note_refs(void) {
    const prog_ref *e = prog_at(fx_watch);
    fx_refs_at = e ? e->n : 0;
#if defined(A64_RUNTIME) && !defined(LS_NVN_C)
    if (!env_on_or("HOS_NVN_PROG_KEEP", 1) && fx_count_up) die("empty submission counted programs");
#endif
}
static void fx_abandon_list(void) { rec_progs_let_go(&host_rec); }
#if defined(A64_RUNTIME) && !defined(LS_NVN_C)
static int fx_saw_transfer;
static void *fx_reject_copy(size_t n, const char *what) {
    (void)what;
    fx_saw_transfer = n == sizeof(copy_prefix) + 8 + 33 * 8 && host_rec.nprogs == 33 && prog_used == 33;
    return NULL;
}
#endif
int fx_pending_drop(void) {
    fx_list_writes = 0;
    for (uint64_t serial = 42; serial <= 74; ++serial) {
        rec_prog(&host_rec, serial);
        rec_prog(&host_rec, serial);
        if (host_rec.nprogs != serial - 41 || nvn_program_bound(serial) != 2) return 0;
    }
    printf("program list: 33 appends, 33 repeats, %u writer locks\n", fx_list_writes);
    rec_prog(&host_rec, 42);   /* this filter word must survive both replacements */
    if (host_rec.nprogs != 33) return 0;
#if defined(A64_RUNTIME) && !defined(LS_NVN_C)
    if (fx_list_writes != 3) return 0;   /* allocate, then grow twice */
#else
    if (fx_list_writes != 33) return 0;
#endif
    if (host_rec.cap_progs != 64) return 0;
    for (unsigned i = 0; i < 33; ++i)
        if (host_rec.progs[i] != 42 + i) return 0;
    if (nvn_program_bound(42) != 2 || nvn_program_bound(74) != 2) return 0;
#if defined(A64_RUNTIME) && !defined(LS_NVN_C)
    /* A failed allocation rolls back only the counts. Readers still see the list. */
    _Alignas(8) uint8_t end[8 + OP_RESERVE];
    host_rec.seg = host_rec.cur = end;
    host_rec.end = end + sizeof end;
    nvn_cmd cmd = {.recording = 1};
    const nvn_end_host host = {cmd_grow_rec, fx_reject_copy, progs_count, unpublish_progs, gw};
    fx_saw_transfer = 0;
    const nvn_finished failed = hos_nvn_end_recording(&host_rec, &cmd, 1, &host, (volatile int64_t *)&copy_bytes);
    if (failed.copy || failed.node || cmd.recording || cmd.cmd_used != 8 || cmd.ctl_used) return 0;
    host_rec.seg = host_rec.cur = host_rec.end = NULL;
    if (!fx_saw_transfer || prog_used || copy_bytes || fx_list_writes != 3) return 0;
    rec_prog(&host_rec, 42);
    if (host_rec.nprogs != 33 || nvn_program_bound(74) != 2) return 0;
#endif
    fx_before_list = fx_abandon_list;   /* the writer clears the list just before the reader takes plock */
    int status = nvn_program_bound(74);
    free(host_rec.progs - PSEEN);
    host_rec.progs = NULL;
    host_rec.cap_progs = 0;
    return !fx_before_list && status == 1 && !host_rec.nprogs;
}
/* Simulate unrelated recordings moving between the list and count checks.
   The eighth change keeps the code. Seven allow a stable last look. */
static unsigned moves_left;
static void fx_move_again(void) {
    __atomic_fetch_add(&prog_moved, 1, __ATOMIC_SEQ_CST);
    if (--moves_left) fx_between = fx_move_again;
}
void fx_arm_moves(unsigned n) {
    moves_left = n;
    fx_between = fx_move_again;
}
int fx_pending_moves(void) {
    const uint64_t absent = UINT64_MAX;
    fx_shared_locks = 0;
    if (nvn_program_bound(0) || fx_shared_locks) return 0;
    for (unsigned n = 7; n <= 8; ++n) {
        fx_arm_moves(n);
        const int result = nvn_program_bound(absent);
        fx_between = NULL;
        if (moves_left || result != (n == 8 ? 2 : 0)) return 0;
    }
    return nvn_program_bound(absent) == 0;
}
/* A batch that grows twice, including exact duplicates and many serials sharing a seen slot. */
int fx_count_batches(void) {
    uint64_t serials[1536];
    for (size_t i = 0; i < 1536; ++i) serials[i] = 13 + 65536 * i;
    progs_count(serials, 1536, 1);
    progs_count(serials, 512, 1);
    progs_count(serials, 1024, -1);
    if (prog_used != 1024) return 0;
    fx_list_unlocks = 0;
    for (size_t i = 0; i < 1536; ++i) {
        const int live = i < 512 || i >= 1024;
        if (nvn_program_bound(serials[i]) != (live ? 2 : 0)) return 0;
        const prog_ref *e = prog_at(serials[i]);
        if (live ? !e || e->n != 1 : e != NULL) return 0;
    }
    printf("empty pending list: %u shared lock pairs for 1536 lookups\n", fx_list_unlocks);
#if defined(A64_RUNTIME) && !defined(LS_NVN_C)
    if (fx_list_unlocks) return 0;
#endif
    progs_count(serials, 1536, -1);
    return prog_used == 0;
}
/* A later walk may overwrite every reusable word before progs_count runs.
   The preceding batch must have detached its large allocation by then. */
static void fx_reuse_serials(void) {
    if (!TryAcquireSRWLockExclusive(&copy_lock)) die("still locked at retirement");
    if (nlet_go || (prog_used > 256 ? let_go != NULL || cap_let_go : !let_go || cap_let_go != 257))
        die("incorrect retirement ownership");
    if (!let_go) {
        cap_let_go = 257;
        let_go = malloc(cap_let_go * sizeof *let_go);
        if (!let_go) exit(4);
    }
    memset(let_go, 0, cap_let_go * sizeof *let_go);
    let_go[0] = 8888;
    nlet_go = 1;
    ReleaseSRWLockExclusive(&copy_lock);
}
int fx_retire_batches(void) {
    const unsigned sizes[] = {0, 1, 2, 255, 256, 257};
    cap_let_go = 257;
    let_go = malloc(cap_let_go * sizeof *let_go);
    if (!let_go) exit(4);
    for (unsigned i = 0; i < sizeof sizes / sizeof *sizes; ++i) {
        nlet_go = sizes[i];
        for (size_t j = 0; j < nlet_go; ++j) let_go[j] = j + 1;
        progs_count(let_go, nlet_go, 1);
        fx_settle = fx_reuse_serials;
        AcquireSRWLockExclusive(&copy_lock);
        copy_unlock_let_go();
        if (fx_settle || prog_used || nlet_go != 1 || let_go[0] != 8888) return 0;
    }
    free(let_go);
    let_go = NULL;
    nlet_go = cap_let_go = 0;
    return 1;
}
void fx_watch_copy(uint64_t serial) {
    fx_count_up = 0;
    fx_watch = serial, fx_refs_at = -1, fx_on_pool = fx_note_refs;
}
int32_t fx_refs_at_copy(void) { return fx_refs_at; }
static void check_handle(uint64_t h) {
    if (((const copy_prefix *)(uintptr_t)h - 1)->magic != COPY_MAGIC) die("command handle %#llx is not a live recording", (unsigned long long)h);
}

#define CMD_G 0x1000ull    /* (the command buffer object) */
#define QUEUE_G 0x2000ull  /* (the queue) */
#define LIST_G 0x3000ull   /* (the submit's handle array) */
#define TEX_G 0x4000ull    /* (the deferred binds' array) */
#define PROG_G 0x6000ull   /* (the program object) */
#define PROG2_G 0x6200ull  /* (two more: REPLAY's PROG2_G, PROG3_G) */
#define PROG3_G 0x6400ull
#define SD_G 0x6800ull     /* (nvnProgramSetShaders' stage array) */
void fx_open(void) {
    fx_mem = (uint8_t *)calloc(1, WINDOW);
    if (!fx_mem) exit(4);
    const uint64_t objs[] = {PROG_G, PROG2_G, PROG3_G};
    for (int i = 0; i < 3; i++) ((nvn_prog *)(fx_mem + objs[i]))->magic = 0x474f5250;   /* (nvnProgramInitialize's) */
}
nvn_prog *fx_prog(void) { return (nvn_prog *)(fx_mem + PROG_G); }
void fx_stage(uint64_t code, uint64_t ctl, uint32_t code_tag, uint32_t ctl_tag) {   /* (a vertex stage: control section, code) */
    uint8_t *k = fx_mem + ctl;
    memset(k, 0, 0x100);
    const uint32_t magic = 0x98761234, len = 0x80, end = 0x100;
    memcpy(k, &magic, 4);
    memcpy(k + 0x38, &len, 4);
    memcpy(k + 0x44, &end, 4);
    memcpy(k + 0x60, &ctl_tag, 4);
    memset(fx_mem + code, 0, end);
    memcpy(fx_mem + code, &code_tag, 4);
}
uint64_t fx_set_shaders_obj(uint64_t obj, int n, const uint64_t *sd) {   /* (the game's nvnProgramSetShaders: n code, control
                                                                              pairs): the new serial */
    Ctx c;
    memset(&c, 0, sizeof c);
    memcpy(fx_mem + SD_G, sd, 16 * (size_t)n);
    c.x[0] = obj, c.x[1] = (uint64_t)n, c.x[2] = SD_G;
    n_nvnProgramSetShaders(&c, NULL);
    return ((nvn_prog *)(fx_mem + obj))->serial;
}
uint64_t fx_set_shaders(uint64_t code, uint64_t ctl) {   /* (the program object's, one stage) */
    const uint64_t sd[2] = {code, ctl};
    return fx_set_shaders_obj(PROG_G, 1, sd);
}
void fx_arrays(uint64_t k) {   /* (the game fills its deferred binds' array: two handles of the value k) */
    uint64_t *t = (uint64_t *)(fx_mem + TEX_G);
    t[0] = 0x100 * k + 1, t[1] = 0x100 * k + 2;
}
static void fx_begin(Ctx *c) {
    memset(c, 0, sizeof *c);
    c->x[0] = CMD_G;
    n_nvnCommandBufferBeginRecording(c, NULL);
}
static void fx_bind_obj(Ctx *c, uint64_t obj) {
    c->x[0] = CMD_G, c->x[1] = obj, c->x[2] = 0x1f;
    n_nvnCommandBufferBindProgram(c, NULL);
}
static void fx_bind(Ctx *c) { fx_bind_obj(c, PROG_G); }
static uint64_t fx_end(void) {   /* The fixture tracks the copy without publishing a live handle. */
    nvn_cmd *o = (nvn_cmd *)(fx_mem + CMD_G);
    cmd_rec *r = cmd_host(o);
    const unsigned listed = r->nprogs;
    fx_list_writes = 0;
    fx_count_up = 0;
    rec_node *node = finish_recording(o, r);
    uint8_t *copy = node->copy;
    if (!node->embedded) free(node);
    if (o->recording) die("END left command recording");
#if defined(A64_RUNTIME) && !defined(LS_NVN_C)
    const unsigned expected = listed != 0;
#else
    const unsigned expected = 1;
#endif
    if (fx_count_up != expected) die("program transfer: %u serials, %u count calls", listed, fx_count_up);
    if (fx_list_writes != (listed != 0))
        die("program list: %u serials, %u writer locks at end", listed, fx_list_writes);
    return (uint64_t)(uintptr_t)copy;
}
uint64_t fx_record(int deferred) {   /* (a program bind, and with deferred: deferred texture binds of stage 1) */
    Ctx c;
    fx_begin(&c);
    fx_bind(&c);
    if (deferred) {
        c.x[1] = 1, c.x[2] = 0, c.x[3] = 2, c.x[4] = TEX_G;
        n_nvnCommandBufferBindSeparateTexturesDeferred(&c, NULL);
    }
    return fx_end();
}
uint64_t fx_record_none(void) { Ctx c; fx_begin(&c); return fx_end(); }
uint64_t fx_record_prog(uint64_t obj) { Ctx c; fx_begin(&c); fx_bind_obj(&c, obj); return fx_end(); }   /* (another program's bind) */
uint64_t fx_record_calling(uint64_t called) {   /* (CallCommands of a recording) */
    Ctx c;
    fx_begin(&c);
    inline_recording((nvn_cmd *)(fx_mem + CMD_G), called, NULL);
    return fx_end();
}
void fx_begin_bind(void) { Ctx c; fx_begin(&c); fx_bind(&c); }   /* (a recording left before its end) */
uint64_t fx_end_recording(void) { return fx_end(); }   /* (fx_begin_bind's, ended) */
void fx_bind_more(uint64_t obj) { Ctx c; memset(&c, 0, sizeof c); fx_bind_obj(&c, obj); }   /* (in the recording begun) */
void fx_list(uint64_t *list, uint32_t *n, uint32_t *cap, size_t *slot) {   /* (the command buffer's: rec_prog's list) */
    *list = (uint64_t)(uintptr_t)host_rec.progs, *n = host_rec.nprogs, *cap = host_rec.cap_progs, *slot = sizeof host_rec;
}
void fx_submit(uint64_t h) {   /* (the game's nvnQueueSubmitCommands of one handle) */
    Ctx c;
    memset(&c, 0, sizeof c);
    memcpy(fx_mem + LIST_G, &h, 8);
    c.x[0] = QUEUE_G, c.x[1] = 1, c.x[2] = LIST_G;
    n_nvnQueueSubmitCommands(&c, NULL);
}
void fx_kill(uint64_t h) {   /* (AddControlMemory over the recording's block: release_copies' lines for one copy) */
    copy_prefix *p = (copy_prefix *)(uintptr_t)h - 1;
    AcquireSRWLockExclusive(&copy_lock);
    p->magic = 0;
    dead_copy_add(p, rx_nvn_pushed() + held_count(), 0);
    ReleaseSRWLockExclusive(&copy_lock);
}
void fx_free_dead(void) {   /* (the walk: release_copies itself, over a range no recording holds) */
    if (!rec_buckets) rec_buckets = (rec_node **)calloc(REC_BUCKETS, sizeof *rec_buckets);
    release_copies(1, 2);
}
void fx_sweep(void) {   /* (EndRecording's every 1024th: the sweep under its copy_lock, let go through copy_unlock_let_go) */
    if (!rec_buckets) rec_buckets = (rec_node **)calloc(REC_BUCKETS, sizeof *rec_buckets);
    AcquireSRWLockExclusive(&copy_lock);
    fx_retire_updates = fx_retire_grows = 0;
    sweep_overwritten_copies();
    printf("retired %zu serials: %u byte updates, %u allocations\n", nlet_go, fx_retire_updates, fx_retire_grows);
    const unsigned expected = env_on_or("HOS_NVN_PROG_KEEP", 1) && env_on_or("HOS_NVN_PROG_COPY", 1) ? 300 : 0;
    if (ndead || copy_bytes || nlet_go != expected) die("lost a retired copy or serial");
#if defined(A64_RUNTIME) && !defined(LS_NVN_C)
    if (fx_retire_updates != 1 || fx_retire_grows != !!expected) die("expected one retirement batch");
#endif
    copy_unlock_let_go();
}
size_t fx_ndead(void) { return ndead; }   /* (the copies let go, not yet freed) */
int fx_copy_lock_free(void) {   /* (copy_lock held by none) */
    if (!TryAcquireSRWLockExclusive(&copy_lock)) return 0;
    ReleaseSRWLockExclusive(&copy_lock);
    return 1;
}
static uint64_t fx_moving;
static void fx_move(void) {   /* (a caller, not ended, calls fx_moving, which is then let go) */
    Ctx c;
    fx_begin(&c);
    inline_recording((nvn_cmd *)(fx_mem + CMD_G), fx_moving, NULL);
    fx_kill(fx_moving);
    fx_free_dead();
}
void fx_arm_move(uint64_t called) { fx_moving = called, fx_between = fx_move; }
int fx_moved(void) { return !fx_between; }   /* (the armed move made: the look ran between the lists and the counts) */
