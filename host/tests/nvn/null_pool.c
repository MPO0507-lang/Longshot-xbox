/* Every NVN memory-pool accessor (host/nvn_native.c, cut, built at -O2) answers 0 for no pool instead of reading through
   it (nvnMemoryPoolGetFlags(NULL) read guest 0x4 while Kakariko turned to night), and a real pool still answers. */
#include "../../nvn_records.h"
#include <setjmp.h>
#include <stdlib.h>
#include <stdio.h>
#include <string.h>
typedef struct { uint64_t x[32]; } Ctx;
static unsigned lookups;
static void *gw(uint64_t a, uint64_t n) {
    (void)n;
    ++lookups;
    return a == UINT64_MAX ? NULL : (void *)(uintptr_t)a;
}
#define hos_guest_range gw
#define HOS_SYSTEM_BASE 0x1000000ull
#define HOS_SPACE_END 0x8000000000ull
static uint8_t guest[HOS_SYSTEM_BASE + 4 * 65536];
#define GP(a) ((void *)((uintptr_t)guest + (a)))
static unsigned finds, visited, marks;
static uint64_t marked[3], lengths[3];
static void written(const void *p, size_t n) {
    if (marks == 3 || !n || ((const uint8_t *)p)[n - 1] != 0xab) abort();
    marked[marks] = (const uint8_t *)p - guest;
    lengths[marks++] = n;
}
#define HOS_WRITTEN written
#define PN(i, n) (c->x[i] ? gw(c->x[i], n) : NULL)
#define P(i) PN(i, 1)
#define I(i) ((int)c->x[i])
#define U32(i) ((uint32_t)c->x[i])
#define RET(v) (c->x[0] = (uint64_t)(v))
#define NV(name) __attribute__((noinline)) static void n_##name(Ctx *c, void *u_)
typedef int SRWLOCK;
typedef int32_t LONG;
#define InterlockedIncrement(p) (++*(p))
#define SRWLOCK_INIT 0
#define AcquireSRWLockExclusive(p) ((void)++*(p))
#define ReleaseSRWLockExclusive(p) ((void)--*(p))
#define AcquireSRWLockShared AcquireSRWLockExclusive
#define ReleaseSRWLockShared ReleaseSRWLockExclusive
#define OLOG(...) ((void)0)
#define getenv(key) ((const char *)NULL)
static jmp_buf error;
static int logs;
static void hos_log(const char *fmt, ...) { (void)fmt; logs++; }
static void die(const char *fmt, ...) { (void)fmt; longjmp(error, 1); }
static uint64_t h2g(void *p) { return (uint64_t)(uintptr_t)p; }
#define RETP(p) RET(h2g(p))
#define U64(i) (c->x[i])
static char order[16];
static unsigned events;
static nvn_pool *observed;
static void step(char code, uint64_t address, uint64_t size) {
    if (events >= sizeof order - 1 || observed->magic != NVN_MAGIC('P','O','O','L') ||
        observed->gpu != address || observed->size != size) abort();
    order[events++] = code;
}
static void hos_gpu_track(uint64_t a, uint64_t n, int on) { step(on ? '+' : '-', a, n); }
void rx_nvn_pool_created(uint64_t a, uint64_t n) { step('c', a, n); }
static void game_prompts_pool(uint64_t a, uint64_t n) { step('p', a, n); }
static void game_prompts_pool_gone(uint64_t a) { step('g', a, observed->size); }
void rx_nvn_invalidate(uint64_t a, uint64_t n) {
    if (a != observed->gpu + 7 || n != 99) abort();
    step('i', observed->gpu, observed->size);
}
#include "cut/nvn_null_pool.inc"
static int nvn_native_on(void) { return 1; }
static uint64_t hos_guest_size(void) { return HOS_SPACE_END; }
static uint8_t *native_ptr(uint64_t va, uint64_t *avail) {
#include "cut/nvn_native_ptr.inc"
    abort();
}
typedef void (*Fn)(Ctx *, void *);
#define CHECK(x) do { if (!(x)) { fprintf(stderr, "pool check line %d: %s\n", __LINE__, #x); return 1; } } while (0)
static int rejected(Fn fn, Ctx args) {
    if (setjmp(error)) return 1;
    fn(&args, NULL);
    return 0;
}
enum { PAGES = 257, STEPS = 512 };
static int live_mapping(const nvn_pool *p) {
#ifdef A64_RUNTIME
    return pool_vmap(p).page != NULL;
#else
    return pool_vmap(p) != NULL;
#endif
}
static uint64_t pages[PAGES], changing_at, changing_size;
static unsigned changing;
static uint8_t *next_request;
void rx_nvn_vmap_changing(uint64_t a, uint64_t n) {
    if (vmap_lock || !observed->magic || changing++ || a != changing_at || n != changing_size) abort();
    for (unsigned j = 0; j < PAGES; ++j)
        if (nvn_gpu_guest(observed->gpu + j * VPAGE) != pages[j]) abort();
    /* A later request is guest memory. It must still be read after this notification. */
    if (next_request) {
        memset(next_request + 24, 0, 8);
        next_request = NULL;
    }
}
static int remaps(void) {
    nvn_pool_builder b = {.flags = NVN_MEMORY_POOL_FLAGS_VIRTUAL, .size = PAGES * VPAGE};
    nvn_pool p, storage = {.mem = 0x3000003, .gpu = 0x3000003, .size = PAGES * VPAGE};
    observed = &p;
    Ctx c = {.x = {h2g(&p), h2g(&b)}};
    n_nvnMemoryPoolInitialize(&c, NULL);
    CHECK(c.x[0] == 1 && live_mapping(&p) && p.gpu == VBASE + 2 * VPAGE);
    const uint32_t generation = nvn_vmap_generation();
    for (unsigned i = 0; i < STEPS; ++i) {
        unsigned first = i ? i * 73 % PAGES : 0;
        unsigned count = i ? 1 + (i % 7) % (PAGES - first) : PAGES;
        unsigned source = i % 5 == 1 ? i * 13 % (PAGES - count + 1) : first;
        uint64_t request[5] = {i % 4 == 2 ? 0 : h2g(&storage), source * VPAGE, first * VPAGE, count * VPAGE, UINT64_MAX};
        uint8_t bytes[41];
        memcpy(bytes + 1, request, sizeof request);
        c = (Ctx){.x = {h2g(&p), 1, h2g(bytes + 1)}};
        changing_at = p.gpu + first * VPAGE;
        changing_size = count * VPAGE;
        changing = 0;
        unsigned mapped = 0;
        for (unsigned j = first; j < first + count; ++j) mapped |= pages[j] != 0;
        n_nvnMemoryPoolMapVirtual(&c, NULL);
        CHECK(c.x[0] == 1 && !vmap_lock && changing == mapped && nvn_vmap_generation() == generation + i + 1);
        for (unsigned j = 0; j < count; ++j)
            pages[first + j] = request[0] ? storage.gpu + (source + j) * VPAGE : 0;
        uint64_t run = 0;
        for (unsigned j = PAGES; j-- > 0;) {
            run = !pages[j] ? 0 : j + 1 < PAGES && pages[j + 1] == pages[j] + VPAGE ? run + 1 : 1;
            uint64_t offset = (i * 13 + j) % 2 ? 17 : VPAGE - 1;
            uint64_t address = p.gpu + j * VPAGE + offset;
            CHECK(nvn_gpu_guest(address) == (run ? pages[j] + offset : 0));
            CHECK(nvn_gpu_contiguous(address, UINT64_MAX) == (run ? run * VPAGE - offset : 0));
            CHECK(nvn_gpu_contiguous(address, 1) == !!run);
        }
    }
    CHECK(!nvn_gpu_guest(p.gpu + p.size) && !nvn_gpu_contiguous(p.gpu + p.size, 1));
    uint64_t invalid[][5] = {{0, 0, 0, 0}, {0, 1, 0, VPAGE}, {0, 0, UINT64_MAX, VPAGE},
                             {0, 0, p.size, VPAGE}, {h2g(&storage), storage.size, 0, VPAGE}};
    for (unsigned i = 0; i < sizeof invalid / sizeof *invalid; ++i)
        CHECK(rejected(n_nvnMemoryPoolMapVirtual, (Ctx){.x = {h2g(&p), 1, h2g(invalid[i])}}));
    CHECK(nvn_vmap_generation() == generation + STEPS);
    /* The notification for an unmap invalidates the second request. Keep the
       first publication and generation bump when the now-empty request fails. */
    unsigned at = 0;
    while (at < PAGES && !pages[at]) ++at;
    CHECK(at < PAGES);
    uint64_t pair[][5] = {{0, 0, at * VPAGE, VPAGE, UINT64_MAX}, {h2g(&storage), 0, at * VPAGE, VPAGE, 0}};
    _Alignas(8) uint8_t batch[1 + sizeof pair];
    memcpy(batch + 1, pair, sizeof pair);
    next_request = batch + 1 + sizeof *pair;
    changing_at = p.gpu + at * VPAGE;
    changing_size = VPAGE;
    changing = 0;
    CHECK(rejected(n_nvnMemoryPoolMapVirtual, (Ctx){.x = {h2g(&p), 2, h2g(batch + 1)}}));
    CHECK(!next_request && changing == 1 && !vmap_lock && !nvn_gpu_guest(changing_at));
    CHECK(nvn_vmap_generation() == generation + STEPS + 1);
    pages[at] = 0;
#ifdef A64_RUNTIME
    CHECK(pool_vmap(&p).size == p.size);
    CHECK(rejected(n_nvnMemoryPoolMapVirtual, (Ctx){.x = {h2g(&p), 1, 0}}));
    uint64_t malformed[] = {h2g(&storage) + 1, 0, 0, VPAGE, 0};
    CHECK(rejected(n_nvnMemoryPoolMapVirtual, (Ctx){.x = {h2g(&p), 1, h2g(malformed)}}));
    malformed[0] = UINT64_MAX;
    CHECK(rejected(n_nvnMemoryPoolMapVirtual, (Ctx){.x = {h2g(&p), 1, h2g(malformed)}}));
    CHECK(nvn_vmap_generation() == generation + STEPS + 1 && !vmap_lock);
#endif
    changing_at = p.gpu;
    changing_size = p.size;
    changing = 0;
    c = (Ctx){.x = {h2g(&p)}};
    n_nvnMemoryPoolFinalize(&c, NULL);
    CHECK(changing == 1 && !nvn_gpu_guest(p.gpu) && !vmap_lock);
    printf("virtual pool: %u page checks, %u generation changes\n", PAGES * STEPS, STEPS + 1);
    return 0;
}
static int transfers(void) {
    nvn_pool_builder b = {.flags = NVN_MEMORY_POOL_FLAGS_VIRTUAL, .size = 3 * VPAGE};
    nvn_pool p, storage = {.mem = HOS_SYSTEM_BASE, .gpu = HOS_SYSTEM_BASE, .size = 3 * VPAGE};
    observed = &p;
    Ctx c = {.x = {h2g(&p), h2g(&b)}};
    n_nvnMemoryPoolInitialize(&c, NULL);
    uint64_t req[][5] = {{h2g(&storage), 0, 0, VPAGE}, {h2g(&storage), 2 * VPAGE, VPAGE, VPAGE}};
    c = (Ctx){.x = {h2g(&p), 2, h2g(req)}};
    n_nvnMemoryPoolMapVirtual(&c, NULL);
    CHECK(c.x[0] == 1);
    const uint64_t address = p.gpu + VPAGE - 5, first = storage.gpu + VPAGE - 5, second = storage.gpu + 2 * VPAGE;
    uint8_t src[12], dst[12] = {0};
    memset(src, 0xab, sizeof src);
    uint64_t avail = 0;
    finds = 0;
    CHECK(native_ptr(address, &avail) == GP(first) && avail == 5);
    CHECK(nvn_gpu_write(address, src, sizeof src));
    CHECK(marks == 2 && marked[0] == first && lengths[0] == 5 && marked[1] == second && lengths[1] == 7);
    CHECK(nvn_gpu_read(address, dst, sizeof dst) && !memcmp(src, dst, sizeof src));
    printf("transfer C map lookups: %u\n", finds);
#ifdef A64_RUNTIME
    CHECK(finds == 0);
#else
    CHECK(finds == 10);
#endif
    memset(dst, 0, sizeof dst);
    CHECK(!nvn_gpu_write(address + VPAGE, src, sizeof src) && marks == 3 && lengths[2] == 5);
    CHECK(!nvn_gpu_read(address + VPAGE, dst, sizeof dst) && !memcmp(dst, src, 5) && !dst[5]);
    CHECK(!native_ptr(p.gpu + VPAGE * 2, &avail));
    CHECK(!native_ptr(HOS_SYSTEM_BASE - 1, &avail) && !native_ptr(HOS_SPACE_END, &avail));
    CHECK(native_ptr(HOS_SYSTEM_BASE, &avail) == GP(HOS_SYSTEM_BASE) && avail == HOS_SPACE_END - HOS_SYSTEM_BASE);
    CHECK(nvn_gpu_contiguous(HOS_SPACE_END - 3, 10) == 3);
    CHECK(nvn_gpu_read(0, NULL, 0) && nvn_gpu_write(0, NULL, 0) && marks == 3);
    /* No backing bytes are touched. Only the renderer's pointer result is capped. */
    b.size = storage.size = (1ull << 30) + VPAGE;
    nvn_pool large;
    c = (Ctx){.x = {h2g(&large), h2g(&b)}};
    n_nvnMemoryPoolInitialize(&c, NULL);
    uint64_t all[] = {h2g(&storage), 0, 0, b.size, 0};
    c = (Ctx){.x = {h2g(&large), 1, h2g(all)}};
    n_nvnMemoryPoolMapVirtual(&c, NULL);
    CHECK(native_ptr(large.gpu, &avail) == GP(storage.gpu) && avail == (1ull << 30));
    CHECK(nvn_gpu_contiguous(large.gpu, UINT64_MAX) == b.size);
    return 0;
}
static int alternating(void) {
    nvn_pool_builder b = {.flags = NVN_MEMORY_POOL_FLAGS_VIRTUAL, .size = VPAGE};
    nvn_pool pools[64];
    nvn_pool storage = {.mem = HOS_SYSTEM_BASE, .gpu = HOS_SYSTEM_BASE, .size = 2 * VPAGE};
    for (unsigned i = 0; i < 64; ++i) {
        Ctx c = {.x = {h2g(&pools[i]), h2g(&b)}};
        n_nvnMemoryPoolInitialize(&c, NULL);
        CHECK(c.x[0] == 1 && (!i || pools[i].gpu == pools[i-1].gpu + VPAGE));
        uint64_t req[] = {h2g(&storage), (i & 1) * VPAGE, 0, VPAGE, 0};
        c = (Ctx){.x = {h2g(&pools[i]), 1, h2g(req)}};
        n_nvnMemoryPoolMapVirtual(&c, NULL);
        CHECK(c.x[0] == 1);
    }
    visited = 0;
    for (unsigned i = 0; i < 1024; ++i)
        CHECK(nvn_gpu_guest(pools[i & 1].gpu) == storage.gpu + (i & 1) * VPAGE);
    printf("alternating maps: %u C list entries visited\n", visited);
#ifdef A64_RUNTIME
    CHECK(visited == 0);
#else
    CHECK(visited == 512 * (64 + 63));
#endif
    return 0;
}
static int lifecycle(void) {
    nvn_pool_builder b;
    nvn_pool p;
    observed = &p;
    uint64_t builder = h2g(&b), obj = h2g(&p);
    Ctx c;
#define CALL(fn, ...) (c = (Ctx){.x = {__VA_ARGS__}}, n_nvnMemoryPool##fn(&c, NULL), c.x[0])
    memset(&b, 0x5a, sizeof b);
    CALL(BuilderSetDefaults, builder);
    CHECK(!memcmp(&b, (char[sizeof b]){0}, sizeof b));
    CALL(BuilderSetDevice, builder, obj);
    CALL(BuilderSetFlags, builder, 0x100000040ull);
    CHECK(b.dev == &p && b.flags == 0x40);
    CHECK(rejected(n_nvnMemoryPoolInitialize, (Ctx){.x = {obj, builder}}));
    CHECK(p.magic == NVN_MAGIC('P','O','O','L') && p.flags == 0x40 && !p.size && !p.mem && !events);
#ifdef A64_RUNTIME
    /* A rejected guest span preserves the initialized header but cannot publish. */
    CALL(BuilderSetStorage, builder, UINT64_MAX, 8);
    CHECK(rejected(n_nvnMemoryPoolInitialize, (Ctx){.x = {obj, builder}}));
    CHECK(p.size == 8 && !p.mem && !p.gpu && !events);
#endif
    lookups = 0;
    for (unsigned i = 0; i < 256; ++i) CALL(BuilderSetStorage, builder, 0x6000000, (i + 1) * 4096);
    printf("pool storage lookups: %u\n", lookups);
#ifdef A64_RUNTIME
    CHECK(lookups == 256);
#else
    CHECK(lookups == 512);
#endif
    c = (Ctx){.x = {obj, builder}};
    n_nvnMemoryPoolInitialize(&c, &detached_descriptor_only);
    CHECK(c.x[0] == 1 && !events && p.mem == b.mem && p.gpu == b.mem && p.size == b.size);
    memset(&p, 0x5a, sizeof p);
    CHECK(CALL(Initialize, obj, builder) == 1 && !strcmp(order, "+cp") && !p.reserved);
    CALL(InvalidateMappedRange, obj, 7, 0);
    CALL(InvalidateMappedRange, obj, UINT64_MAX, 99);
    p.flags |= NVN_MEMORY_POOL_FLAGS_CPU_NO_ACCESS;
    CHECK(!CALL(Map, obj));
    CALL(InvalidateMappedRange, obj, 7, 99);
    p.flags = 0;
    CALL(InvalidateMappedRange, obj, 7, 99);
    CALL(Finalize, obj);
    CALL(Finalize, obj);
    CHECK(!p.magic && !CALL(Map, obj) && !strcmp(order, "+cpi-g"));
    CALL(BuilderSetFlags, builder, NVN_MEMORY_POOL_FLAGS_VIRTUAL);
    CHECK(rejected(n_nvnMemoryPoolInitialize, (Ctx){.x = {obj, builder}}));
    CALL(BuilderSetStorage, builder, 0, VPAGE - 1);
    CHECK(rejected(n_nvnMemoryPoolInitialize, (Ctx){.x = {obj, builder}}));
    CALL(BuilderSetStorage, builder, 0, VBASE);
    CHECK(rejected(n_nvnMemoryPoolInitialize, (Ctx){.x = {obj, builder}}));
    CHECK(!vmap_lock && !p.mem && !p.gpu && p.size == VBASE);
    CALL(BuilderSetStorage, builder, 0, VPAGE * 2);
    CHECK(CALL(Initialize, obj, builder) == 1 && !p.mem && p.gpu == VBASE && !p.reserved);
    CHECK(rejected(n_nvnMemoryPoolMap, (Ctx){.x = {obj}}));
    p.flags |= NVN_MEMORY_POOL_FLAGS_CPU_NO_ACCESS;
    CHECK(!CALL(Map, obj));
    CHECK(live_mapping(&p) && !vmap_lock);
    CALL(Finalize, obj);
    CHECK(!p.magic && !live_mapping(&p) && !strcmp(order, "+cpi-g") && !vmap_lock);
    const uint32_t generation = nvn_vmap_generation();
    CALL(Finalize, obj);
    CHECK(nvn_vmap_generation() == generation && !vmap_lock);
#undef CALL
    return 0;
}

/* The tracking table counts registrations by range. Retiring one of two
   pools twice must not untrack its peer, even when both spans are identical. */
static int shared_storage(void) {
    events = 0;
    memset(order, 0, sizeof order);
    nvn_pool pools[2];
    nvn_pool_builder b = {.mem = 0x6000000, .size = 4096};
    for (unsigned i = 0; i < 2; ++i) {
        observed = &pools[i];
        Ctx c = {.x = {h2g(observed), h2g(&b)}};
        n_nvnMemoryPoolInitialize(&c, NULL);
        CHECK(c.x[0] == 1 && observed->mem == b.mem);
    }
    observed = &pools[0];
    Ctx c = {.x = {h2g(observed)}};
    n_nvnMemoryPoolFinalize(&c, NULL);
    n_nvnMemoryPoolFinalize(&c, NULL);
    CHECK(!observed->magic && pools[1].magic && !strcmp(order, "+cp+cp-g"));
    observed = &pools[1];
    c.x[0] = h2g(observed);
    n_nvnMemoryPoolFinalize(&c, NULL);
    CHECK(!observed->magic && !strcmp(order, "+cp+cp-g-g"));
    return 0;
}
int main(void) {
    static const Fn fns[] = {n_nvnMemoryPoolGetFlags, n_nvnMemoryPoolGetSize, n_nvnMemoryPoolMap, n_nvnMemoryPoolGetBufferAddress,
                             n_nvnMemoryPoolInvalidateMappedRange};
    static const uint64_t real[] = {0x40, 0x2000, 0x1234, 0x5678};   /* (flags, size, the CPU mapping, the GPU address) */
    nvn_pool pool = {NVN_MAGIC('P', 'O', 'O', 'L'), 0x40, 0x1234, 0x2000, 0x5678, 0};
    for (int i = 0; i < 5; i++) {
        Ctx c;
        memset(&c, 0, sizeof c);
        fns[i](&c, NULL);
        if (i < 4 && c.x[0]) return fprintf(stderr, "FAIL: accessor %d of no pool = %#llx\n", i, (unsigned long long)c.x[0]), 1;
        c.x[0] = (uint64_t)(uintptr_t)&pool;
        fns[i](&c, NULL);
        if (i < 4 && c.x[0] != real[i]) return fprintf(stderr, "FAIL: accessor %d of a real pool = %#llx\n", i, (unsigned long long)c.x[0]), 1;
    }
    CHECK(logs == 4);
    return lifecycle() || remaps() || transfers() || alternating() || shared_storage();
}
