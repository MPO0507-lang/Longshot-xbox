/* The pose evaluator's driver-list sum answered on the host with the game's exact bits: the interface of its kernel,
   anim_pose.c. What it computes: SPEC.md. What each argument and result means, and when a call is declined:
   INTERFACE.md.
   The kernel reads guest memory only through the call's resolver and never writes guest memory: it returns the bytes
   to store, and the caller stores them. A declined call has returned nothing to store; the caller then runs the
   game's own loop. */
#ifndef ANIM_POSE_H
#define ANIM_POSE_H
#include <stdint.h>
#ifdef __cplusplus
extern "C" {
#endif

/* The host pointer of guest bytes [at, at + n), or NULL when they are not all mapped. Asking reads nothing. Guest
   memory is one flat mapping: within a range it returned, host and guest addresses differ by the same amount. One
   request is one crossing to the host: ask for a record, not for a field. */
typedef const uint8_t *(*PoseRange)(uint64_t at, uint64_t n);
/* 1 when the caller can store guest bytes [at, at + n) (all mapped, none in the game image), else 0. */
typedef int (*PoseStore)(uint64_t at, uint64_t n);

/* Why a call was declined */
enum {
    POSE_DONE = 0,   /* (not declined) */
    POSE_RANGE,      /* a range the loop reads is not mapped */
    POSE_STORE,      /* a range the loop writes cannot be stored */
    POSE_ALIAS,      /* a range overlaps the loop's own stack, or a fill's output overlaps what the fill reads */
    POSE_LINK,       /* the list is a live link to another list */
    POSE_PARENT,     /* a property is inherited from a live parent */
    POSE_KIND,       /* an input of a kind the kernel does not fill is not in the cache */
    POSE_CURVE,      /* a curve of a kind the kernel does not evaluate */
    POSE_SKELETON,   /* a bone transform the skeleton has not brought up to date */
    POSE_VALUE,      /* a float operand outside the class SPEC.md allows */
    POSE_BUILD,      /* the build has no fused multiply-add and the call needs one */
    POSE_ROOM,       /* more writes than the call has room for, or a list chain deeper than the kernel follows */
    POSE_NREASONS
};
#define POSE_REASON_NAMES {"done", "range", "store", "alias", "link", "parent", "kind", "curve", "skeleton", "value", "build", "room"}

/* One run of bytes an answer writes: guest bytes [at, at + n) receive bytes[0, n), n from 1 to 12. */
typedef struct PoseWrite {
    uint64_t at;
    uint32_t n;
    uint8_t bytes[12];
} PoseWrite;

typedef struct PoseSumCall {
    uint64_t state;      /* the character's modifier state (SPEC.md 2.1) */
    uint64_t list;       /* the driver list (SPEC.md 2.3) */
    uint32_t count;      /* how many drivers to sum, from the first (the routine gives at least 1; 0 sums nothing) */
    int fz;              /* non-zero when the call runs with flush-to-zero on, else 0 */
    uint64_t stack;      /* the routine's stack pointer during the loop (SPEC.md 1.3) */
    PoseRange range;
    PoseStore store;
    PoseWrite *writes;   /* room for `room` runs */
    uint32_t room;
} PoseSumCall;

/* Returns 1 when the call is done: *sum is the sum's binary32 bits and writes[0, *write_count) are the runs to store,
   in the loop's order (a later run of the same bytes replaces an earlier one). Returns 0 when it is declined: *why
   says why and nothing is to be stored; *sum, *write_count and the runs are then unspecified and the caller ignores
   them. */
int anim_pose_driver_sum(const PoseSumCall *call, uint32_t *sum, uint32_t *write_count, int *why);

/* The descendant scan (SPEC.md 6): after a bone's local transform is replaced, the bones after it that hang below a
   marked bone are marked, and every marked bone's flags become "model transform stale". */
typedef struct PoseScanCall {
    uint64_t skeleton;   /* the skeleton (SPEC.md 2.2) */
    int64_t first;       /* the first bone the scan visits: the changed bone's number plus one */
    uint32_t count;      /* the hierarchy's id count as the routine read it before the scan: the scan visits bone
                            first, then first + 1, ..., and stops after the visit of the bone j for which the low 32
                            bits of j + 1 equal count (SPEC.md 6) */
    uint64_t stack;      /* the routine's stack pointer during the scan */
    PoseRange range;
    PoseStore store;
    PoseWrite *writes;   /* room for `room` runs (of 1 to 12 bytes each) */
    uint32_t room;
} PoseScanCall;

/* Returns 1 when the scan is done: writes[0, *write_count) are the runs to store (exactly the bytes the scan writes).
   Returns 0 when it is declined: *why says why and nothing is to be stored (*write_count and the runs unspecified). */
int anim_pose_descendant_scan(const PoseScanCall *call, uint32_t *write_count, int *why);

#ifdef __cplusplus
}
#endif
#endif
