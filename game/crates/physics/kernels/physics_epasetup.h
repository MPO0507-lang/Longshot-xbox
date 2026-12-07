#ifndef PHYSICS_EPASETUP_H
#define PHYSICS_EPASETUP_H
#include <stdint.h>

#ifdef __cplusplus
extern "C" {
#endif

/* Sizes of the solver state's arrays (SPEC.md, "The state"). */
enum { EPA_SETUP_FACES = 128, EPA_SETUP_VERTICES = 64, EPA_SETUP_ENTRIES = 4 * EPA_SETUP_FACES };

/* The span of the state the call may touch: offsets 0x68 up to 0x4de8 from the state's address. */
enum { EPA_SETUP_SPAN_START = 0x68, EPA_SETUP_SPAN_END = 0x4de8 };

/* A host view of readable guest bytes [address, address + length), or NULL when they are not all mapped.
   Asking reads nothing. Within one view host and guest addresses differ by a constant. */
typedef const void *(*EpaSetupView)(uint64_t address, uint64_t length);

typedef struct {
    uint64_t state;              /* guest address of the solver state */
    uint64_t table;              /* guest address of the constant table (SPEC.md, "Constants") */
    uint64_t table_cell;         /* guest address of the 8-byte cell holding the second constant table's address */
    uint32_t flush_to_zero;      /* 1: the call runs with flush-to-zero; 0: gradual underflow */
    uint32_t status_already_set; /* always 0x9f: every cumulative float status flag is already set */
    EpaSetupView view;           /* views of guest data (the state, a table outside the image) */
    EpaSetupView image;          /* views of bytes inside the game image (always mapped, never written) */
} EpaSetupCall;

/* One face the fan builds (SPEC.md, "The fan" and "The plane of a face"). Floats are their bits. */
typedef struct {
    int32_t face;                /* the face's index */
    uint16_t link[3];            /* the link fields of its entries 0, 1 and 2 */
    uint8_t vertex[3];           /* the vertex fields of its entries 0, 1 and 2 */
    uint8_t path;                /* the path byte: 0 (the single-precision plane) or 1 (the double-precision plane) */
    int32_t edge;                /* the horizon entry whose link field the call sets */
    uint16_t edge_link;          /* that link field's new value */
    uint32_t anchor[4];          /* the anchor row */
    uint32_t normal[4];          /* the normal row */
    uint32_t inverse_length;
    uint32_t distance;
    uint32_t tolerance;
    uint64_t snapped[4];         /* path 1 only: the snapped-normal row */
    uint64_t residual[4];        /* path 1 only: the residual row */
} EpaSetupFace;

/* Everything a done call writes, in the order the caller publishes it (INTERFACE.md, "What a done call leaves"). */
typedef struct {
    uint32_t took_fresh;         /* 1: the fresh step ran (next[fresh_index], next[fresh_index + 1], mark, spare) */
    int32_t fresh_index;         /* the mark as the call found it */
    uint32_t retired;            /* how many faces the retire step retired, 0 to EPA_SETUP_FACES */
    int32_t retired_face[EPA_SETUP_FACES];   /* in the order retired */
    int32_t mark, spare, head;   /* the final values of the three counters the call writes */
    int32_t closing_index;       /* the next-list word the closing step writes ... */
    int32_t closing_value;       /* ... and its value */
    uint32_t faces;              /* how many faces the fan builds, 0 to EPA_SETUP_FACES */
    EpaSetupFace face[EPA_SETUP_FACES];      /* in the order built */
} EpaSetupOut;

enum EpaSetupAnswer {
    EPA_SETUP_DONE = 1,
    EPA_SETUP_RANGE = -1,        /* a view was refused */
    EPA_SETUP_INDEX = -2,        /* a count, index or overlap outside the supported class */
    EPA_SETUP_FLOAT = -3         /* a value outside the supported class, or the required flush-to-zero decline */
};

/* Fill *out and return EPA_SETUP_DONE, or return a decline (then *out is ignored and the game's code runs).
   Never write guest memory. Set *raised to zero on every return. */
int physics_epasetup(const EpaSetupCall *call, EpaSetupOut *out, uint32_t *raised);

#ifdef __cplusplus
}
#endif
#endif
