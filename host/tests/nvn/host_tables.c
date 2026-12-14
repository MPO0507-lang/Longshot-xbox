/* The native NVN layer's host tables (host/nvn_native.c, cut): guest ranges only inside the window, a command buffer's
   recording found through its own slot only, Finalize gives it back, recording handles live while in the set (the
   lock-free read agrees, through a growth), ReadTexels' extent covers every row and refuses a wrap. */
#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <stdarg.h>
#include <setjmp.h>
#include "../../nvn_records.h"

#define WINDOW (1u << 20)
static uint8_t *A64_MEM;
#define GP(a) ((void *)(A64_MEM + (uint64_t)(a)))
#define HOS_SPACE_END ((uint64_t)WINDOW)
typedef int SRWLOCK;
typedef long LONG;
typedef long long LONG64;
#define SRWLOCK_INIT 0
static unsigned exclusive_locks;
static void AcquireSRWLockExclusive(SRWLOCK *l) { (void)l; ++exclusive_locks; }
static void ReleaseSRWLockExclusive(SRWLOCK *l) { (void)l; }
static SRWLOCK copy_lock;
static unsigned locked_lookups;
static void AcquireSRWLockShared(SRWLOCK *l) { if (l == &copy_lock) ++locked_lookups; }
static void ReleaseSRWLockShared(SRWLOCK *l) { (void)l; }
static LONG InterlockedIncrement(volatile LONG *v) { return ++*v; }
static LONG64 InterlockedAdd64(volatile LONG64 *v, LONG64 d) { return *v += d; }
static LONG64 InterlockedIncrement64(volatile LONG64 *v) { return ++*v; }
static LONG64 InterlockedDecrement64(volatile LONG64 *v) { return --*v; }
static void hos_log(const char *f, ...) { (void)f; }
static jmp_buf died;
static int dying;
static void die(const char *fmt, ...) { (void)fmt; if (dying) longjmp(died, 1); fprintf(stderr, "unexpected die\n"); exit(3); }
static uint64_t h2g(const void *p) { return p ? (uint64_t)((const uint8_t *)p - A64_MEM) : 0; }
#define POOL_MAX 26
static int pool_off(void) { return 0; }
static unsigned pool_class(size_t n) { (void)n; return 0; }
static int puts_count;
static void pool_put(void *b, unsigned c) { (void)c; free(b); puts_count++; }
/* (host/mkw_glue.c's: never NULL; host/tests/memory/alloc_wait.c checks their wait and notice) */
static void *hos_xmalloc(size_t s, const char *what) { void *p = malloc(s); if (!p) { fprintf(stderr, "%s\n", what); exit(3); } return p; }
static unsigned chunks, growths;
static void *hos_xcalloc(size_t n, size_t s, const char *what) {
    if (!strcmp(what, "native NVN: command buffer table")) ++chunks;
    void *p = calloc(n, s);
    if (!p) { fprintf(stderr, "%s\n", what); exit(3); }
    return p;
}
static void *hos_xrealloc(void *o, size_t s, const char *what) {
    if (!strcmp(what, "native NVN: command buffer table")) ++growths;
    void *p = realloc(o, s);
    if (!p) { fprintf(stderr, "%s\n", what); exit(3); }
    return p;
}
#include "cut/bs_range.inc"
static volatile LONG64 seg_bytes, seg_count;
#include "cut/nvn_host_tables.inc"

static void require(int ok, const char *m) { if (!ok) { fprintf(stderr, "FAIL: %s\n", m); exit(1); } }
static int dies(void *(*f)(uint64_t, uint64_t), uint64_t a, uint64_t n) {
    dying = 1;
    if (setjmp(died)) { dying = 0; return 1; }
    f(a, n);
    dying = 0;
    return 0;
}
static void check_live_textures(void) {
    /* All addresses hash to the last slot. The 64 probes wrap to slot 62. */
    const uint64_t base = 0x16a4000;
#if !defined(A64_RUNTIME) || defined(LS_NVN_C)
    require(live_slot(base) == LIVE_SLOTS - 1, "test input no longer wraps");
    for (unsigned i = 0; i < 63; ++i)
        require((uintptr_t)&live[i].gpu / 64 != (uintptr_t)&live[(i - 1) & (LIVE_SLOTS - 1)].gpu / 64,
                "two adjacent C keys now share one line");
#endif
    nvn_tex t = {0}, out;
    require(nvn_tex_live_at(0, &out) && !out.gpu && !out.serial, "initial empty texture slot");
    t.serial = 9;
    live_put(&t);
    require(nvn_tex_live_at(0, &out) && !out.serial, "address zero was inserted");
    for (unsigned i = 0; i < 64; ++i) {
        t.gpu = base + i;
        t.serial = i + 1;
        t.d.width = 100 + i;
        live_put(&t);
    }
    for (unsigned i = 0; i < 64; ++i) {
        require(nvn_tex_live_at(base + i, &out) && out.serial == i + 1 && out.d.width == 100 + i, "collision lost a texture");
    }
    require(!nvn_tex_live_at(base + 64, &out) && out.serial == 64, "miss changed the destination");
    t.gpu = base + 64;
    t.serial = 65;
    live_put(&t);
    require(!nvn_tex_live_at(base, &out) && nvn_tex_live_at(base + 64, &out) && out.serial == 65, "full run rewrote the wrong slot");
    t.gpu = base + 1;
    live_del(&t);
    require(nvn_tex_live_at(t.gpu, &out) && out.serial == 2, "stale serial removed a newer texture");
    live_del(&out);
    require(!nvn_tex_live_at(t.gpu, &out), "deletion failed");
    require(nvn_tex_live_at(0, &out) && out.gpu == base + 1 && !out.serial, "cleared slot lost the old payload");
    require(nvn_tex_live_at(base + 3, &out) && out.serial == 4, "lookup stopped at a hole");
    t.gpu = base + 3;
    t.serial = 200;
    live_put(&t);   /* C chooses the first hole, even before a matching later key. */
    live_del(&out);
    require(nvn_tex_live_at(t.gpu, &out) && out.serial == 200, "delete skipped a serial mismatch");
    live_del(&t);
    require(nvn_tex_live_at(t.gpu, &out) && out.serial == 4, "first-hole insertion changed");
}
static void check_command_slots(void) {
    enum { count = 2051 };
    nvn_cmd *cmd = GP(0x10000);
    cmd_rec *records[count];
    require(!cmd_slot(0) && !cmd_slot(CMD_CHUNKS << CMD_CHUNK_BITS), "slot bounds");
    exclusive_locks = 0;
    for (unsigned i = 0; i < count; ++i) {
        records[i] = cmd_host(&cmd[i]);
        require(cmd[i].slot == i + 1 && records[i]->owner == h2g(&cmd[i]), "cold command slot");
    }
    require(chunks == 3 && exclusive_locks == count, "chunk growth");
    for (unsigned i = 0; i < count; ++i)
        require(cmd_host(&cmd[i]) == records[i], "unstable chunk");
    require(exclusive_locks == count, "locked command lookup");
    nvn_cmd *other = GP(0x6000);
    other->slot = cmd[1023].slot;
    cmd_release(other);
    require(!other->slot && cmd_host(&cmd[1023]) == records[1023], "foreign release retired a live slot");
    records[1023]->progs = calloc(PSEEN + 16, sizeof(uint64_t));
    require(records[1023]->progs != NULL, "test program list");
    records[1023]->progs += PSEEN;
    records[1023]->cap_progs = 16;
    for (unsigned i = 0; i < count; ++i) cmd_release(&cmd[i]);
    require(exclusive_locks == 2 * count, "command retirement");
    printf("command slots: %u chunks, %u free stack allocations, %u locks, %u lookups\n",
           chunks, growths, exclusive_locks, count);
#if defined(A64_RUNTIME) && !defined(LS_NVN_C)
    require(!growths, "retired slots needed a separate free stack");
#else
    require(growths == 5, "unexpected free stack growth");
#endif
    for (unsigned i = 0; i < count; ++i) {
        cmd_rec *r = cmd_host(&cmd[i]);
        require(r == records[count - 1 - i] && r->owner == h2g(&cmd[i]), "slot reuse order");
        require(!r->seg && !r->cur && !r->end && !r->progs && !r->nprogs && !r->cap_progs, "stale recording");
    }
    for (unsigned i = 0; i < count; ++i) cmd_release(&cmd[i]);
    require(chunks == 3 && cmd_next == count + 1, "reused slots allocated new chunks");
}
static int rejected(uint64_t h) {
    dying = 1;
    if (setjmp(died)) { dying = 0; return 1; }
    check_handle(h);
    dying = 0;
    return 0;
}
int main(void) {
    check_live_textures();
    A64_MEM = calloc(1, WINDOW);
    require(A64_MEM != NULL, "test window");
    /* the guest window */
    require(hos_guest_range(0x1000, 16) == A64_MEM + 0x1000, "a range inside the window");
    require(hos_guest_range(WINDOW - 16, 16) != NULL, "a range ending at the window's end");
    require(hos_guest_range(WINDOW - 16, 17) == NULL, "a range past the window's end");
    require(hos_guest_range(WINDOW, 0) == NULL, "an address at the window's end");
    require(hos_guest_range(~0ull - 8, 16) == NULL, "a range that wraps around");
    require(hos_guest_range(0x1000, ~0ull) == NULL, "a size that wraps around");
    require(dies(gw, ~0ull - 0x100, 8), "gw accepted an address below the window");
    require(!dies(gw, 0x2000, 8), "gw refused a range inside the window");
    require(in_window(A64_MEM + 0x100, 8) == A64_MEM + 0x100, "in_window refused an object in the window");
    dying = 1;
    if (!setjmp(died)) { in_window(A64_MEM - 64, 8); require(0, "in_window accepted a pointer below the window"); }
    dying = 0;

    /* command buffers: a slot names its object */
    check_command_slots();
    nvn_cmd *a = (nvn_cmd *)GP(0x4000), *b = (nvn_cmd *)GP(0x5000);
    cmd_rec *ra = cmd_adopt(a), *rb = cmd_adopt(b);
    require(ra != rb && a->slot && b->slot && a->slot != b->slot, "two command buffers share a slot");
    ra->seg = ra->cur = malloc(64), ra->end = ra->seg + 64;
    seg_bytes = 64;
    seg_count = 1;
    require(cmd_host(a) == ra, "a command buffer lost its own slot");
    const uint32_t a_slot = a->slot;
    b->slot = a_slot;   /* b's memory names a's slot */
    cmd_rec *forged = cmd_host(b);
    require(forged != ra && b->slot != a_slot && forged->seg == NULL, "a command buffer got another one's recording buffer");
    a->slot = 0x7fffffffu;   /* out of range */
    cmd_rec *fresh = cmd_host(a);
    require(fresh != ra && fresh->seg == NULL, "an out-of-range slot was used");
    a->slot = a_slot;
    require(cmd_host(a) == ra, "the object's own slot was not found again");
    puts_count = 0;
    cmd_release(a);
    require(puts_count == 1 && a->slot == 0 && ra->owner == 0, "Finalize did not give the slot and buffer back");
    require(!seg_count && !seg_bytes, "Finalize left a segment in the recording counters");
    b->slot = a_slot;   /* a freed slot is no one's */
    require(cmd_host(b) == ra && !ra->seg && !ra->cur && !ra->end, "a freed slot's buffer was used");

    /* recording handles */
    require(rejected(0) && rejected(UINT64_MAX), "unknown handle dereferenced");
    live_handle_add(0);
    require(!nlive, "zero is the vacant slot marker");
    /* All three hash to the final slot in the first table. Removal shifts two entries across zero. */
    const uint64_t x = 0x473900, y = x + (1ull << 40), z = y + (1ull << 40);
    live_handle_add(x);
    live_handle_add(y);
    live_handle_add(z);
    live_handle_add(y);
    require(nlive == 3 && live_handles[live_cap - 1] == x && live_handles[0] == y, "wrapped cluster");
    live_handle_remove(x);
    live_handle_remove(x);
    require(nlive == 2 && live_handle_seen(y) && live_handle_seen(z) && !live_handle_seen(x), "shift through zero");
    live_handle_remove(y);
    live_handle_remove(z);
    uint64_t h[5000];
    for (int i = 0; i < 5000; i++) { h[i] = 0x7f0000000000ull + (uint64_t)i * 0x40; live_handle_add(h[i]); }
    for (int i = 0; i < 5000; i++) require(live_handle_has(h[i]), "a live handle was not found");
    require(!live_handle_has(0x7f0000000008ull) && !live_handle_has(0) && !live_handle_has(0x1234),
            "a handle that was never made counts as live");
    for (int i = 0; i < 5000; i += 3) live_handle_remove(h[i]);
    for (int i = 0; i < 5000; i++) require(live_handle_has(h[i]) == (i % 3 != 0), "removing handles lost others");
    require(nlive == 5000 - 1667, "the live count");
    /* the same set read without the lock (check_handle's first look): what the locked read says, through a growth too */
    for (int i = 0; i < 5000; i++) require(live_handle_seen(h[i]) == (i % 3 != 0), "the lock-free read disagrees with the set");
    require(!live_handle_seen(0x7f0000000008ull) && !live_handle_seen(0), "the lock-free read found a handle never made");
    live_table *before = live_pub;
    static uint64_t g[40000];
    for (int i = 0; i < 40000; i++) { g[i] = 0x7e0000000000ull + (uint64_t)i * 0x40; live_handle_add(g[i]); }
    require(live_pub != before && live_pub->slots == live_handles && live_pub->cap == live_cap, "a growth not published");
    const size_t after_growth = nlive;
    live_handle_add(h[1]);
    require(nlive == after_growth, "duplicate handle inserted after growth");
    copy_prefix prefix = {.magic = COPY_MAGIC};
    uint64_t handle = (uint64_t)(uintptr_t)(&prefix + 1);
    require(rejected(handle), "unpublished handle accepted on magic alone");
    live_handle_add(handle);
    locked_lookups = 0;
    check_handle(handle);
    require(!locked_lookups, "live hit took copy_lock");
    live_table *current = live_pub;
    live_pub = before;   /* model a reader that acquired the preceding publication */
    require(live_handle_seen(h[1]) && !live_handle_seen(handle), "old publication changed");
    check_handle(handle);
    require(locked_lookups == 1, "miss was not checked under copy_lock");
    live_pub = current;
    prefix.magic = 0;
    require(rejected(handle), "cleared magic accepted");
    live_handle_remove(handle);
    for (int i = 0; i < 40000; i++) require(live_handle_seen(g[i]) && live_handle_has(g[i]), "a handle lost in the growth");
    for (int i = 0; i < 5000; i++) require(live_handle_seen(h[i]) == (i % 3 != 0), "the growth changed the older handles");
    /* ReadTexels / WriteTexels: the buffer span the strides reach */
    require(texels_extent(64, 4, 1, 64, 256) == 256, "a packed 64x4 region");
    require(texels_extent(64, 4, 2, 128, 1024) == 1024 + 3 * 128 + 64, "strided rows and images");
    require(texels_extent(0, 4, 1, 0, 0) == 1 && texels_extent(64, 0, 1, 64, 0) == 1, "an empty region");
    require(texels_extent(64, 4, 1, 1ull << 63, 0) == 0, "a row stride that wraps around");
    require(texels_extent(64, 1, 3, 64, 1ull << 63) == 0, "an image stride that wraps around");
    require(!hos_guest_range(0x1000, texels_extent(64, 2, 1, WINDOW, 0)), "a row stride past the window was accepted");
    return 0;
}
