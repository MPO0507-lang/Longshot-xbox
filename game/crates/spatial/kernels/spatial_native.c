/* The whole-function adapter for spatial.distWalk. The kernel only reads guest data. */
#include "native_hook.h"
#include "spatial_walk.h"

#define METRIC_TABLE UINT64_C(0x83f10410)
#define SCALE_A UINT64_C(0x83e60c8c)
#define SCALE_B UINT64_C(0x83e607c0)
#define REGION_CELL UINT64_C(0x84e8c938)
#define ORIGIN_CELL UINT64_C(0x84c9f6c0)
#define WORLD_CELL UINT64_C(0x84eb6888)
enum { WALKER_X = 0, OTHER_X = 1, RESULT_X = 0, WALK_GATE = 4 };

static const SpatialWalkLibrary library = {METRIC_TABLE, SCALE_A, SCALE_B, REGION_CELL, ORIGIN_CELL, WORLD_CELL};

#ifdef NATIVE_HOOK_FAKE
const uint64_t NH_NAME(spatial_native_layout)[] = {
    METRIC_TABLE, SCALE_A, SCALE_B, REGION_CELL, ORIGIN_CELL, WORLD_CELL,
    WALKER_X, OTHER_X, RESULT_X, WALK_GATE,
};
void spatial_fake_image_span(uint64_t *base, uint64_t *end);
#else
/* The host knows which guest spans are backed, and which stack the current context uses (including fibers). */
int hos_mem_mapped(uint64_t at, uint64_t size);
void hos_ctx_stack(Ctx *c, uint64_t *base, uint64_t *size);
static _Thread_local uint64_t stack_base, stack_size;
#endif

static const void *walk_view(uint64_t at, uint64_t n) {
    const void *p = nh_range(at, n);
#ifndef NATIVE_HOOK_FAKE
    if (p && (nh_overlaps(at, n, stack_base, stack_size) || !hos_mem_mapped(at, n))) return NULL;
#endif
    return p;
}

static inline __attribute__((always_inline)) int answer(Ctx *c, uint32_t *result, int *reason) {
    const uint64_t fpcr = c->fpcr;
    if (!nh_gate_open(fpcr)) {
        *reason = WALK_GATE;
        return 0;
    }

    uint64_t base, end;
#ifdef NATIVE_HOOK_FAKE
    spatial_fake_image_span(&base, &end);
#else
    base = hos_image_base;
    end = hos_image_end;
    hos_ctx_stack(c, &stack_base, &stack_size);
#endif
    /* The area is installed only in the build with this layout. A fake may have no image. */
    const void *image = nh_range(base, end - base);
    if (!image || base > SCALE_B || end < WORLD_CELL + sizeof(uint64_t)) {
        *reason = SPATIAL_WALK_RANGE;
        return 0;
    }

    const int fz = (int)nh_fz(fpcr);
    const SpatialWalkCall call = {c->x[WALKER_X], c->x[OTHER_X], fz, &library, walk_view, image, base, end - base};
    const unsigned caller = _mm_getcsr();
    const unsigned entry = (fz ? 0x9fc0u : 0x1f80u) | (caller & 0x3fu);
    if (caller != entry) _mm_setcsr(entry);
    const int path = spatial_walk(&call, result, reason);
    if (caller != entry) _mm_setcsr(caller);
    return path;
}

void NH_NAME(native_spatial_distWalk)(Ctx *c, A64Fn body) {
    uint32_t result;
    int reason;
    if (answer(c, &result, &reason)) c->x[RESULT_X] = result;
    else body(c);
}

/* The body's return and every guest byte are kept. Rust compares the caller-visible registers and logs the counts. */
void spatial_compare(Ctx *c, A64Fn body, int path, uint32_t result, int reason);

void NH_NAME(native_check_spatial_distWalk)(Ctx *c, A64Fn body) {
    uint32_t result = 0;
    int reason = SPATIAL_WALK_DONE;
    const int path = answer(c, &result, &reason);
    spatial_compare(c, body, path, result, reason);
}
