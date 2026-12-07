/* The object's bounding sphere (a stretch inside the bounds update): one pass for one object, answered or declined
   whole. SPEC.md says what it computes, INTERFACE.md how this interface is used. */
#ifndef BOUNDS_ROTLOOPS_H
#define BOUNDS_ROTLOOPS_H
#include <stdint.h>

#ifdef __cplusplus
extern "C" {
#endif

/* The guest bytes [at, at + n) as they are during the call, read only, contiguous; NULL when the caller cannot supply
   the whole span (not mapped, outside the guest window). One request is one crossing to the host: ask for whole spans
   (a record's part), not single fields, and only on pages the routine reads (INTERFACE.md, "Views"). */
typedef const void *(*BoundsRotloopsView)(uint64_t at, uint64_t n);

typedef struct BoundsRotloopsCall {
    uint64_t object;          /* the object record (SPEC.md 2) */
    uint64_t system;          /* the system record */
    uint64_t state;           /* the object's new state word: the pass stores it first (SPEC.md 2.1) */
    uint64_t viewers_end;     /* the viewer list's end marker (SPEC.md 2.3, 2.4) */
    uint64_t listener_method; /* the address of the listener method the pass expects (SPEC.md 2.3) */
    int fz;                   /* 1: flush-to-zero is on, 0: off (no other value) */
    BoundsRotloopsView view;
} BoundsRotloopsCall;

/* What the pass leaves, by meaning. Every value is a binary32 bit pattern unless said otherwise. */
typedef struct BoundsRotloopsResult {
    uint32_t center[3];     /* the sphere's centre x, y, z (SPEC.md 3.1, 3.2) */
    uint32_t radius;        /* the sphere's radius (SPEC.md 3.3) */
    uint32_t height_reach;  /* the scaled height plus M (SPEC.md 3.4) */
    uint32_t ground_reach;  /* M plus the scaled ground radius (SPEC.md 3.4) */
    uint32_t far_reach_sq;  /* (radius + 10)^2 (SPEC.md 4) */
    uint32_t half_height;   /* height_reach / 2 (SPEC.md 4) */
    uint32_t margin;        /* the margin setting, or +0 (SPEC.md 2.4) */
    uint32_t bias;          /* the object's bias word, copied (SPEC.md 2.4) */
    uint32_t marks;         /* the object's mark word as the pass stores it; looked at only when marks_written is 1 */
    uint32_t marks_written; /* 1: the pass stores the mark word (SPEC.md 2.1); 0: it does not */
    uint64_t first_viewer;  /* the viewer list's first entry (SPEC.md 2.3, 2.4) */
} BoundsRotloopsResult;

enum BoundsRotloopsReason {
    BOUNDS_ROTLOOPS_DONE = 0,
    BOUNDS_ROTLOOPS_RANGE = 1,    /* a view came back NULL, or a read overlaps a stored word (SPEC.md 2.3, 7) */
    BOUNDS_ROTLOOPS_PATH = 2,     /* a condition of SPEC.md 2.3 marked "leave" or "parent" fails */
    BOUNDS_ROTLOOPS_BOUNDARY = 3, /* the flush-to-zero boundary class (SPEC.md 1.3) */
    BOUNDS_ROTLOOPS_VALUE = 4     /* a NaN or an infinity (SPEC.md 1.2), or any value the kernel chooses not to answer */
};

/* 1: answered, *out filled as SPEC.md says, *reason = BOUNDS_ROTLOOPS_DONE.
   0: declined, *reason says why, *out is not looked at; the translated code runs. Nothing is written to guest memory. */
int bounds_rotloops(const BoundsRotloopsCall *call, BoundsRotloopsResult *out, int *reason);

#ifdef __cplusplus
}
#endif
#endif
