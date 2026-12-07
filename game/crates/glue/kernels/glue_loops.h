#ifndef GLUE_LOOPS_H
#define GLUE_LOOPS_H
/* The two loops of the physics glue routine that files the world's bodies for the frame: the item list walk and the
   pair loop. SPEC.md says what they compute; INTERFACE.md how a kernel is called. */
#include <stddef.h>
#include <stdint.h>

#ifdef __cplusplus
extern "C" {
#endif

/* Guest addresses below this are never usable: the kernel stops before touching one (SPEC.md 0.3). */
#define GLUE_LOW UINT64_C(0x10000)

/* One run of bytes to store: guest bytes [at, at + n) receive bytes[0, n). */
typedef struct GlueRun {
    uint64_t at;
    const uint8_t *bytes;
    uint32_t n;
} GlueRun;

/* Guest memory as the host has it: one flat window. The guest bytes [at, at + n) are at window + at when
   GLUE_LOW <= at < end and n <= end - at. Reads go straight to the window (no request, no crossing). Stores go through
   `publish`, one call a list of runs, which writes the runs to the guest at once, in list order: later reads see
   them. The kernel never writes the window itself. */
typedef struct GlueMemory {
    const uint8_t *window;
    uint64_t end;
    void (*publish)(void *ctx, const GlueRun *runs, uint32_t count);
    void *ctx;
} GlueMemory;

/* The host pointer of the guest bytes [at, at + n), or NULL when they are not all usable. */
static inline const uint8_t *glue_at(const GlueMemory *m, uint64_t at, uint64_t n) {
    return at >= GLUE_LOW && at < m->end && n <= m->end - at ? m->window + at : NULL;
}

/* Answers (the return value of both kernels). */
enum GlueAnswer {
    GLUE_DECLINED = 0, /* nothing published; the game's loop runs from where the kernel was called */
    GLUE_DONE = 1,     /* the rest of the loop is done and published; the routine continues after the loop */
    GLUE_PART = 2      /* the first `done` iterations are published; the game's loop runs from iteration `done` */
};

/* Why a kernel stopped (result field `why`). */
enum GlueWhy {
    GLUE_WHY_NONE = 0,    /* GLUE_DONE */
    GLUE_WHY_ADDRESS = 1, /* the next iteration would use an unusable guest address */
    GLUE_WHY_ALIAS = 2,   /* the next iteration stores over bytes of another object it reads after (SPEC.md 0.5) */
    GLUE_WHY_COUNT = 3    /* the iteration count is 0, or above 2^31: a kernel must decline */
};

/* The item walk (SPEC.md section 1), from the entry it is at to its end. All addresses are guest addresses. */
typedef struct GlueItemsCall {
    uint64_t owner;         /* the world: its pool cell and frame counter */
    uint64_t entry;         /* the entry the walk visits next */
    uint32_t count;         /* how many entries the walk still visits, this one included (0 or above 2^31: decline) */
    uint64_t slots;         /* the first of the eight list headers, for the end test */
    uint32_t slot_stride;   /* the bytes between two list headers */
    uint64_t other_cell;    /* the cell holding the paired object's address (read for the first pair) */
    uint32_t self_id;       /* the id put second in the second pair */
    uint32_t idle_id;       /* the id an idle record receives; also an item's last word */
    uint32_t style_default; /* the style used when a record's style byte is 0xff */
    uint32_t code;          /* an item's code (its low 16 bits are stored) */
    uint64_t item_seed;     /* the word an item's third double word holds before its tag is written */
    uint64_t pair_seed;     /* the word a pair node holds before its two ids are written */
    int second_pair;        /* nonzero: each active record also files the second pair; 0: not */
    GlueMemory mem;
} GlueItemsCall;

/* `why` is read on every answer; `done` and `next` only on GLUE_PART. */
typedef struct GlueItemsResult {
    int why;       /* enum GlueWhy: GLUE_WHY_NONE on GLUE_DONE */
    uint32_t done; /* GLUE_PART: entries completed and published, at least 1 and below count */
    uint64_t next; /* GLUE_PART: the entry iteration `done` visits (what the last completed entry's end test gave) */
} GlueItemsResult;

/* The pair loop (SPEC.md section 2), from the element it is at to its end. */
typedef struct GluePairsCall {
    uint64_t owner;      /* the world: its pool cell */
    uint64_t layer_cell; /* where the current layer is kept (a double word; re-read for each element) */
    uint64_t cell;      /* the address of the element list's cell for the element the loop visits next */
    uint64_t remaining; /* how many elements the loop still visits, this one included (0 or above 2^31: decline) */
    uint64_t layer;     /* the layer: its lane block is 0x38 + 64 * layer into a body, while the current layer is below 4 */
    uint32_t lanes;     /* bit j set: lane j is visited (bits 0 to 7; higher bits are ignored) */
    uint64_t pair_seed; /* the word a pair node holds before its two ids are written */
    GlueMemory mem;
} GluePairsCall;

/* `why` is read on every answer; `done` only on GLUE_PART. */
typedef struct GluePairsResult {
    int why;       /* enum GlueWhy: GLUE_WHY_NONE on GLUE_DONE */
    uint64_t done; /* GLUE_PART: elements completed and published, at least 1 and below remaining */
} GluePairsResult;

/* Each returns enum GlueAnswer and fills its result. Neither touches the float state. */
int glue_items(const GlueItemsCall *call, GlueItemsResult *result);
int glue_pairs(const GluePairsCall *call, GluePairsResult *result);

#ifdef __cplusplus
}
#endif
#endif
