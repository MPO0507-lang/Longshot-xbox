/* The distance walk: one call of the routine, answered or declined whole. SPEC.md says what it computes,
   INTERFACE.md how this interface is used. */
#ifndef SPATIAL_WALK_H
#define SPATIAL_WALK_H
#include <stddef.h>
#include <stdint.h>

#ifdef __cplusplus
extern "C" {
#endif

/* The guest bytes [at, at + n) as they are during the call, read only, contiguous; NULL when the caller cannot supply
   the whole span (not mapped, in a guest stack, outside the guest window). One request is one crossing to the host:
   ask for whole spans (a record, a page), not single fields, and only on pages the routine reads (INTERFACE.md). */
typedef const void *(*SpatialView)(uint64_t at, uint64_t n);

/* Where the routine's fixed data lives in the game image (read in place through `image`). */
typedef struct SpatialWalkLibrary {
    uint64_t metric_table; /* 12 x u32: the metric words of the range test (SPEC.md 4.1) */
    uint64_t scale_a;      /* binary32: the first height scale (SPEC.md 3.2) */
    uint64_t scale_b;      /* binary32: the second height scale */
    uint64_t region_cell;  /* u64: the region set's address, or 0 (SPEC.md 3.1) */
    uint64_t origin_cell;  /* u64: the cell origin's address (SPEC.md 3.3) */
    uint64_t world_cell;   /* u64: the world record's address (SPEC.md 3.3) */
} SpatialWalkLibrary;

typedef struct SpatialWalkCall {
    uint64_t self;   /* the walker (SPEC.md 2) */
    uint64_t other;  /* the other actor */
    int fz;          /* nonzero: flush-to-zero is on */
    const SpatialWalkLibrary *library;
    SpatialView view;
    /* The game image [image_base, image_base + image_bytes), readable in place without a request. */
    const uint8_t *image;
    uint64_t image_base, image_bytes;
} SpatialWalkCall;

enum SpatialWalkReason {
    SPATIAL_WALK_DONE = 0,
    SPATIAL_WALK_RANGE = 1,    /* a span the routine reads could not be supplied */
    SPATIAL_WALK_BOUNDARY = 2, /* the flush-to-zero boundary class (SPEC.md 1.4) */
    SPATIAL_WALK_VALUE = 3     /* any other value the kernel chooses not to answer (costs speed, never exactness) */
};

enum SpatialWalkPath {
    SPATIAL_WALK_DECLINED = 0,
    SPATIAL_WALK_STRAIGHT = 1,
    SPATIAL_WALK_STEPWISE = 2,
};

/* A nonzero path answered: *result is the routine's return value (0 or 1), *reason is SPATIAL_WALK_DONE.
   A decline sets *reason and leaves *result alone. Neither path writes guest memory. */
int spatial_walk(const SpatialWalkCall *call, uint32_t *result, int *reason);

/* The routine's fixed 64-bit kind identifiers (SPEC.md 3.1 and 3.5). */
static const uint64_t SPATIAL_WALK_KINDS_A[] = {   /* the region set's first exemption list */
    0x8d432758df151371ull, 0xa68cdb700008a1b5ull, 0xd994b3861658a6baull, 0xdddf737d2a5f7b0full,
    0x2523101c04ea2c9eull, 0x30350cbaeaaff8d9ull, 0x3c860e18b23caf0full, 0x3d6c327ae80d028bull,
    0x7070f9cc211774c9ull};
#define SPATIAL_WALK_KINDS_A_COUNT 9u
static const uint64_t SPATIAL_WALK_KINDS_B[] = {   /* the region set's second exemption list */
    0x80966b8073ea88e3ull, 0x8aba912775cfeef1ull, 0x985f8e9cdbdd7ff6ull, 0xd848156ba98522b9ull,
    0x764febda00a99935ull};
#define SPATIAL_WALK_KINDS_B_COUNT 5u
static const uint64_t SPATIAL_WALK_BONUS_KINDS[] = {  /* the reach bonus by kind (binary32 bits beside) */
    0x91d23958400ff1b9ull, 0xb3b35910830a7a39ull,
    0xbdc498f0b697e4fdull, 0xd96d392bfe06391full, 0xe13465e8025641b1ull, 0xeed3f3ccb08202abull,
    0x297d1f5578fa3632ull, 0x38948616355060a4ull, 0x6e921180739f3878ull, 0x6df24fd8024a31a9ull,
    0x084605cd93612695ull, 0x39d722343a4a5761ull,
    0x3d26c2653580ccd7ull};
static const uint32_t SPATIAL_WALK_BONUS_VALUES[] = {
    0xc4fa0000u, 0xc4fa0000u,                                     /* -2000 */
    0x42f00000u, 0x42f00000u, 0x42f00000u, 0x42f00000u,
    0x42f00000u, 0x42f00000u, 0x42f00000u, 0x42f00000u,           /* 120 */
    0x435c0000u, 0x435c0000u,                                     /* 220 */
    0x42c80000u};                                                 /* 100 */
#define SPATIAL_WALK_BONUS_COUNT 13u
#define SPATIAL_WALK_KIND_SEVENTY 0x37ecab662853c6c8ull           /* the kind that gets 70 rather than 50 */

#ifdef __cplusplus
}
#endif
#endif
