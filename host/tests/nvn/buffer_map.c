/* nvnBufferMap (host/nvn_native.c scratch_map, map_null, the entry; cut): a pool-less buffer gets zeroed writable scratch
   (ca58d6c, not address 0) large enough, kept over repeated maps and growth; a pooled map its pointer; a pool with no
   storage and no buffer answer 0, each logged as a warning naming it, at most 4 times. "zero-size": a fresh process. */
#include "../../nvn_records.h"
#include <setjmp.h>
#include <stdarg.h>
#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>

typedef struct { uint64_t x[32]; } Ctx;
#define GP(a) ((void *)(uintptr_t)(a))
#define P(i) ((void *)(c->x[i] ? GP(c->x[i]) : NULL))
#define PN(i, n) P(i)
#define U64(i) c->x[i]
#define RET(v) (c->x[0] = (uint64_t)(v))
#define RETP(p) RET((uint64_t)(uintptr_t)(p))
#define A64_MEM window_base
static uintptr_t window_base, window_size = UINTPTR_MAX;
static void *hos_guest_range(uint64_t a, uint64_t n) {
    return a < window_size && n <= window_size - a ? GP(A64_MEM + a) : NULL;
}
#define NV(name) static void n_##name(Ctx *c, void *u_)

/* Single-threaded fixture: the host lock and allocator are stand-ins, not tested implementations. */
typedef int SRWLOCK;
#define SRWLOCK_INIT 0
static unsigned locks, increments;
static void AcquireSRWLockExclusive(SRWLOCK *lock) { (void)lock; ++locks; }
static void ReleaseSRWLockExclusive(SRWLOCK *lock) { (void)lock; }
static void hos_log(const char *format, ...) { (void)format; }
/* map_null's log: each line's level, its reason (the first argument) and the whole line as written, counted */
typedef long LONG;
static LONG InterlockedIncrement(volatile LONG *v) { ++increments; return ++*v; }
enum { HOS_LOG_ERROR, HOS_LOG_WARN, HOS_LOG_INFO };
static int warn_lines, last_level = -1;
static char last_why[64], last_line[512];
static void hos_log_at(int level, const char *format, ...) {
    va_list a;
    va_start(a, format);
    snprintf(last_why, sizeof last_why, "%s", va_arg(a, const char *));
    va_end(a);
    va_start(a, format);
    vsnprintf(last_line, sizeof last_line, format, a);
    va_end(a);
    last_level = level;
    warn_lines++;
}
static uint64_t h2g(const void *p) { return (uint64_t)(uintptr_t)p; }
static void *allocations[4];
static unsigned allocation_count;
static uint64_t allocation_size;
static uint64_t hos_sys_xalloc(uint64_t size, uint64_t alignment) {
    (void)alignment;
    if (!size || size > 1024 * 1024 || allocation_count == 4) exit(2);
    void *p = calloc(1, (size_t)size);
    if (!p) exit(2);
    allocations[allocation_count++] = p;
    allocation_size = size;
    return (uint64_t)(uintptr_t)p;
}
static unsigned invalidations;
static uint64_t invalidated_at, invalidated_size;
void rx_nvn_invalidate(uint64_t gpu, uint64_t size) {
    ++invalidations;
    invalidated_at = gpu;
    invalidated_size = size;
}
static jmp_buf bad_map;
static const char *expected_error;
static void die(const char *fmt, ...) {
    if (expected_error && !strcmp(fmt, expected_error)) longjmp(bad_map, 1);
    fprintf(stderr, "%s\n", fmt);
    exit(2);
}
#include "cut/nvn_buffer_map.inc"

static void require(int ok, const char *message) {
    if (!ok) { fprintf(stderr, "FAIL: %s\n", message); exit(1); }
}
static uint8_t *map(nvn_buffer *buffer) {
    Ctx c = {0};
    c.x[0] = (uint64_t)(uintptr_t)buffer;
    c.x[30] = 0x1234;
    n_nvnBufferMap(&c, NULL);
    return (uint8_t *)(uintptr_t)c.x[0];
}
static void rejected(nvn_buffer *buffer, const char *message) {
    expected_error = message;
    if (!setjmp(bad_map)) {
        (void)map(buffer);
        require(0, "invalid mapping accepted");
    }
    expected_error = NULL;
}
static uint8_t *fresh_scratch(nvn_buffer *buffer, uint64_t required) {
    uint8_t *p = map(buffer);
    require(p != NULL, "pool-less buffer map returned zero");
    require(allocation_count && p == allocations[allocation_count - 1] && allocation_size >= required,
            "pool-less buffer map did not provide the required storage");
    for (uint64_t i = 0; i < required; i++) require(p[i] == 0, "new scratch was not zeroed");
    p[0] = 0x2a;
    p[required - 1] = 0x7d;
    require(p[0] == 0x2a && p[required - 1] == 0x7d, "scratch endpoints were not writable");
    return p;
}
static void ranges(void) {
    nvn_pool p = {.magic = NVN_MAGIC('P', 'O', 'O', 'L'), .size = 32, .gpu = UINT64_MAX - 15};
    nvn_buffer_builder b;
    nvn_buffer o, original;
    memset(&b, 0x5a, sizeof b);
    memset(&original, 0x5a, sizeof original);
    const uint64_t obj = h2g(&o), builder = h2g(&b);
    Ctx c;
#define CALL(fn, ...) (c = (Ctx){.x = {__VA_ARGS__}}, n_nvnBuffer##fn(&c, NULL), c.x[0])
    CALL(BuilderSetDevice, builder, h2g(&p));
    CALL(BuilderSetDefaults, builder);
    require(b.dev == &p && !b.pool && !b.off && !b.size, "defaults changed device or retained storage");
    const uint64_t edge[] = {0, 1, 16, 31, 32, 33, INT64_MAX, UINT64_MAX};
    for (unsigned i = 0; i < sizeof edge / sizeof *edge; ++i) {
        for (unsigned j = 0; j < sizeof edge / sizeof *edge; ++j) {
            uint64_t off = edge[i], len = edge[j];
            memcpy(&o, &original, sizeof o);
            CALL(BuilderSetStorage, builder, h2g(&p), off, len);
            require(CALL(BuilderGetMemoryPool, builder) == h2g(&p) &&
                    CALL(BuilderGetMemoryOffset, builder) == off && CALL(BuilderGetSize, builder) == len, "builder query");
            int ok = off <= p.size && len <= p.size - off;
            require(CALL(Initialize, ok ? obj : 0, builder) == (uint64_t)ok, "range admission");
            if (!ok) continue;
            require(o.magic == NVN_MAGIC('B', 'U', 'F', 0) && !memcmp((char *)&o + 4, (char *)&original + 4, 4),
                    "buffer tag or padding");
            require(CALL(GetMemoryPool, obj) == h2g(&p) && CALL(GetMemoryOffset, obj) == off &&
                    CALL(GetSize, obj) == len && CALL(GetAddress, obj) == p.gpu + off, "object query");
            CALL(Finalize, obj);
            require(!memcmp(&o, (char[sizeof o]){0}, sizeof o), "finalize left bytes behind");
        }
    }
    CALL(BuilderSetStorage, builder, 0, 0, 0);
    require(!CALL(Initialize, 0, builder), "missing pool accepted");
    CALL(BuilderSetStorage, builder, h2g(&p), 0, 0);
    p.magic = 0;
    require(!CALL(Initialize, 0, builder), "stale pool accepted");
    for (unsigned i = 0; i < 32; ++i) {
        p.flags = i & 1;
        p.mem = i & 2;
        o.pool = i & 4 ? &p : NULL;
        o.off = 13;
        uint64_t delta = i & 8 ? 7 : UINT64_MAX, len = i & 16 ? UINT64_MAX : 0;
        invalidations = 0;
        CALL(FlushMappedRange, obj, delta, len);
        CALL(InvalidateMappedRange, obj, delta, len);
        require(invalidations == (i == 30), "readback eligibility");
        if (invalidations) require(invalidated_at == 4 && invalidated_size == len, "readback range");
    }
    /* A skipped readback must not translate a malformed pool reference. */
    o.pool = (nvn_pool *)(uintptr_t)1;
    invalidations = 0;
    CALL(InvalidateMappedRange, obj, 0, 0);
    CALL(InvalidateMappedRange, obj, UINT64_MAX, 1);
    require(!invalidations, "skipped readback touched the pool");
#undef CALL
}
int main(int argc, char **argv) {
    (void)argv;
    nvn_buffer buffer = {0};
    if (argc > 1) {
        fresh_scratch(&buffer, 0x1000);  /* Fresh process: size zero must bootstrap a usable map. */
    } else {
        ranges();
        buffer.size = 0x3d0;
        uint8_t *first = fresh_scratch(&buffer, buffer.size);
        require(map(&buffer) == first && first[0] == 0x2a && first[buffer.size - 1] == 0x7d,
                "mapping the same buffer discarded its pointer or contents");
        buffer.size = 0x20001;
        fresh_scratch(&buffer, buffer.size);
        require(first[0] == 0x2a && first[0x3cf] == 0x7d, "growing scratch invalidated the earlier map");
        unsigned before = allocation_count;
        uint8_t memory[32] = {0};
        nvn_pool pool = {0};
        pool.mem = (uint64_t)(uintptr_t)memory;
        buffer.pool = &pool;
        buffer.off = 7;
        buffer.size = 8;
        /* Use the real in_window check for the user-supplied pool. The
           complete pool may end exactly at the exclusive upper bound. */
        window_base = (uintptr_t)&pool;
        window_size = sizeof pool;
        require(map(&buffer) == memory + 7, "a pooled map changed its pointer or offset");
        const char *outside = "object pointer %p is outside the guest window";
        --window_size;
        rejected(&buffer, outside);
        window_base += 8;
        window_size = sizeof pool;
        rejected(&buffer, outside);
        window_base = 0;
        window_size = UINTPTR_MAX;
#if defined(A64_RUNTIME) && !defined(LS_NVN_C)
        buffer.pool = (nvn_pool *)((uintptr_t)&pool + 1);
        rejected(&buffer, "unaligned buffer pool");
        buffer.pool = NULL;
        buffer.size = UINT64_MAX;
        rejected(&buffer, "invalid scratch allocation size");
        buffer.size = 8;
        buffer.pool = &pool;
#endif
        pool.mem = UINT64_MAX - 6;
        require(map(&buffer) == NULL, "wrapped pooled address did not stay zero");
        require(warn_lines == 0, "a map that answered memory was logged as a 0");
        pool.mem = 0;
        buffer.magic = 0x42554600u;   /* (what the line must carry: the caller, the buffer, the pool and its state) */
        pool.magic = 0x4c4f4f50u;
        pool.flags = 0x9u;
        pool.size = 0x20000;
        require(map(&buffer) == NULL, "a pool without CPU memory must remain unmapped");
        require(warn_lines == 1 && last_level == HOS_LOG_WARN && !strcmp(last_why, "a pool with no storage"),
                "a pool without CPU memory's 0 was not logged as a warning naming it");
        char want[512];
        snprintf(want, sizeof want, "nvn: nvnBufferMap of a pool with no storage (lr 0x1234, buffer %#llx magic 0x42554600, "
                 "pool %#llx magic 0x4c4f4f50 flags 0x9 size 0x20000): 0", (unsigned long long)(uintptr_t)&buffer,
                 (unsigned long long)(uintptr_t)&pool);
        if (strcmp(last_line, want)) fprintf(stderr, "got:  %s\nwant: %s\n", last_line, want);
        require(!strcmp(last_line, want), "a pool without CPU memory's line misreports the caller, buffer or pool");
        require(map(NULL) == NULL, "a null buffer object must remain unmapped");
        require(warn_lines == 2 && last_level == HOS_LOG_WARN && !strcmp(last_why, "no buffer"),
                "a null buffer's 0 was not logged as a warning naming it");
        const char *want_null = "nvn: nvnBufferMap of no buffer (lr 0x1234, buffer 0 magic 0, pool 0 magic 0 flags 0 size 0): 0";
        if (strcmp(last_line, want_null)) fprintf(stderr, "got:  %s\nwant: %s\n", last_line, want_null);
        require(!strcmp(last_line, want_null), "a null buffer's line misreports the caller or names an object");
        for (int i = 0; i < 8; i++) require(map(NULL) == NULL, "a null buffer object must remain unmapped");
        require(warn_lines == 4, "the 0 answers were logged more than 4 times");
        require(allocation_count == before, "pooled or null inputs allocated scratch");
        printf("buffer map: %u C lock calls, %u warning increments, %u allocations\n", locks, increments, allocation_count);
#if defined(A64_RUNTIME) && !defined(LS_NVN_C)
        require(increments == 0, "host warning counter still updated");
#endif
    }
    for (unsigned i = 0; i < allocation_count; i++) free(allocations[i]);
    return 0;
}
