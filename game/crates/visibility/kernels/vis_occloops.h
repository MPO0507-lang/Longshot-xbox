/* Two stretches of the per-model visibility job answered on the host with the game's exact results: the interface of
   their kernel, vis_occloops.c. What each computes: SPEC.md. What each argument and result means, and when a call is
   declined: INTERFACE.md.

   A kernel reads guest memory only through the call's resolver and never writes guest memory: it returns the bytes to
   store, and the caller stores them. A declined call has returned nothing to store; the caller then runs the game's
   own code for the stretch. */
#ifndef VIS_OCCLOOPS_H
#define VIS_OCCLOOPS_H
#include <stdint.h>
#ifdef __cplusplus
extern "C" {
#endif

/* The host pointer of guest bytes [a, a + n), or NULL when they are not all mapped. Asking reads nothing, but it
   counts as touching every page of the range (INTERFACE.md, "Reads"). Guest memory is one flat mapping: within a range
   it returned, host and guest addresses differ by the same amount. */
typedef const void *(*VisOccRange)(uint64_t a, uint64_t n);
/* Non-NULL when the caller may store guest bytes [a, a + n): all mapped, none in the game image. */
typedef const void *(*VisOccStore)(uint64_t a, uint64_t n);

/* Why a call was declined */
enum {
    VIS_OCC_DONE = 0, /* (not declined) */
    VIS_OCC_RANGE,    /* a range the routine reads is not mapped */
    VIS_OCC_STORE,    /* a range the call writes is not mapped, or lies in the game image */
    VIS_OCC_ALIAS,    /* the run records overlap bytes the loop reads (SPEC.md 1.7) */
    VIS_OCC_VALUE,    /* a value outside the class SPEC.md allows (1.8: the flush-to-zero boundary) */
    VIS_OCC_MODE,     /* the view's corner mode is on where an occlusion test is needed (SPEC.md 1.5) */
    VIS_OCC_CURSOR,   /* a run record is to be written and the cursor is 0 (SPEC.md 1.6) */
    VIS_OCC_NREASONS
};
#define VIS_OCC_REASON_NAMES {"done", "range", "store", "alias", "value", "mode", "cursor"}

/* ---- 1. the box loop: each box of a part tested against the view and the occlusion grids, visible runs recorded -- */

/* The loop's inputs (SPEC.md 1.1). Every address is a guest address. */
typedef struct VisOccBoxesCall {
    uint64_t view;        /* the occlusion view (its fields: SPEC.md 1.1) */
    uint64_t volume;      /* the culling volume of the box test (SPEC.md 1.2) */
    uint64_t boxes;       /* the part's first box; box i at boxes + 32 i */
    uint64_t flags_cell;  /* the 8-byte cell holding the address of the boxes' flag table */
    uint64_t cursor;      /* where the next run record goes (0: none, SPEC.md 1.6) */
    uint64_t frame;       /* the routine's stack pointer: the loop's own slots (SPEC.md 1.7) */
    uint32_t count;       /* the number of boxes, 1 to 65535 (never 0, never above 65535) */
    uint32_t half;        /* the half factor, as its binary32 bits */
    uint16_t tag;         /* the third field of every run record */
    int fz;               /* nonzero when the call runs with flush-to-zero on (the caller passes 1), else 0 */
    VisOccRange range;    /* ranges the loop reads */
    VisOccStore store;    /* ranges the call writes */
} VisOccBoxesCall;

/* The most run records one call can write: runs are separated by at least one box that is not visible. */
#define VIS_OCC_MAX_RUNS(count) (((count) + 1u) / 2u)
#define VIS_OCC_RECORD_BYTES 6u

/* What a done call leaves. The caller stores records[0 .. 6 runs) at the cursor it passed, then, when runs > 0, the
   new cursor (8 bytes, little-endian) in the frame's cursor slot (INTERFACE.md); nothing when runs is 0. */
typedef struct VisOccBoxesOut {
    uint32_t runs;        /* run records written */
    uint64_t cursor;      /* the cursor after the loop */
    uint8_t *records;     /* the caller's buffer, at least 6 * VIS_OCC_MAX_RUNS(count) bytes: the records, as stored */
} VisOccBoxesOut;

/* Returns 1 when the call is done (*out filled), 0 when it is declined (*why set; nothing to store). */
int vis_occ_boxes(const VisOccBoxesCall *call, VisOccBoxesOut *out, int *why);

/* ---- 2. the frame records: the routine's 33 per-pass records set to their starting state ---------------------------- */

#define VIS_OCC_RECORDS 33u
#define VIS_OCC_RECORD_SIZE 56u

/* The bytes of the records the caller stores, record r at (records base) + 56 r: in each record the bytes
   [0, 45) and [48, 52) (SPEC.md 2). Bytes outside those spans are not stored, whatever the kernel leaves there. */
typedef struct VisOccRecordsOut {
    uint8_t bytes[VIS_OCC_RECORDS * VIS_OCC_RECORD_SIZE];
} VisOccRecordsOut;

/* Fills *out. Always done: returns 1. */
int vis_occ_records(VisOccRecordsOut *out);

#ifdef __cplusplus
}
#endif
#endif
