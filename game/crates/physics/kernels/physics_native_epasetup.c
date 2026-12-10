/* The lift's native entry for the EPA plane set-up. The kernel returns the stores by meaning; the adapter checks
   their destinations, publishes in order and marks the pages. See src/epasetup.rs for the check entry's reference. */
#include <string.h>
#include "native_hook.h"
#include "physics_epasetup.h"

#define EPA_SETUP_TABLE UINT64_C(0x83eb33a0)
#define EPA_SETUP_TABLE_CELL UINT64_C(0x84cbe428)
#define EPA_RETIRED_DISTANCE UINT32_C(0xff7fffee)
enum {
    EPA_SETUP_STATE_X = 0,
    EPA_SETUP_FRAME = 0x60,
    SPAN_BYTES = EPA_SETUP_SPAN_END - EPA_SETUP_SPAN_START,
    EPA_MARK = 0xd58, EPA_RECORDS = 0xd60,
    EPA_ANCHORS = 0x1560, EPA_NORMALS = 0x1d60, EPA_INVERSE = 0x2560,
    EPA_DISTANCE = 0x2760, EPA_TOLERANCE = 0x2960, EPA_PATH = 0x2b60,
    EPA_SNAPPED = 0x2be0, EPA_RESIDUAL = 0x3be0, EPA_HEAD = 0x4be0,
    EPA_NEXT = 0x4be4, EPA_SPARE = 0x4de4,
};

/* These match src/layout.rs (the crate's tests compare the two). */
const uint64_t NH_NAME(physics_native_epasetup_layout)[] = {
    EPA_SETUP_STATE_X, EPA_SETUP_FRAME, EPA_SETUP_TABLE, EPA_SETUP_TABLE_CELL,
    EPA_SETUP_SPAN_START, EPA_SETUP_SPAN_END, EPA_RETIRED_DISTANCE,
    EPA_MARK, EPA_RECORDS, EPA_ANCHORS, EPA_NORMALS, EPA_INVERSE, EPA_DISTANCE, EPA_TOLERANCE,
    EPA_PATH, EPA_SNAPPED, EPA_RESIDUAL, EPA_HEAD, EPA_NEXT, EPA_SPARE,
};

/* The kernel's resolver has no context argument. It only runs synchronously, with no calls back into guest code. */
static _Thread_local uint64_t frame_start;
static _Thread_local EpaSetupOut stores;

static const void *epa_setup_view(uint64_t at, uint64_t n) {
    if (nh_overlaps(at, n, frame_start, EPA_SETUP_FRAME)) return NULL;
    return nh_range(at, n);
}

/* Bound every destination before the first store. Casting indices to unsigned also rejects negative values. */
static inline __attribute__((always_inline)) int in_bounds(const EpaSetupOut *o) {
    if ((o->took_fresh && (uint32_t)o->fresh_index >= EPA_SETUP_FACES - 1)
        || o->retired > EPA_SETUP_FACES || o->faces > EPA_SETUP_FACES
        || (uint32_t)o->closing_index >= EPA_SETUP_FACES) return 0;
    for (uint32_t i = 0; i < o->retired; ++i)
        if ((uint32_t)o->retired_face[i] >= EPA_SETUP_FACES) return 0;
    for (uint32_t i = 0; i < o->faces; ++i)
        if ((uint32_t)o->face[i].face >= EPA_SETUP_FACES || (uint32_t)o->face[i].edge >= EPA_SETUP_ENTRIES) return 0;
    return 1;
}

typedef struct {
    uint8_t *span;
    unsigned page_offset;  /* the span's offset in its first page */
    unsigned pages;        /* one bit per page touched, relative to that first page */
} EpaSetupStores;

static inline __attribute__((always_inline)) void put(EpaSetupStores *s, unsigned off, const void *v, unsigned n) {
    const unsigned i = off - EPA_SETUP_SPAN_START;
    memcpy(s->span + i, v, n);
    const unsigned first = s->page_offset + i;
    s->pages |= (2u << ((first + n - 1) >> 12)) - (1u << (first >> 12));
}

static inline void put_word(EpaSetupStores *s, unsigned off, uint32_t word) {
    put(s, off, &word, sizeof(word));
}

static inline __attribute__((always_inline)) void publish(uint8_t *p, uint64_t span, const EpaSetupOut *o) {
    EpaSetupStores s = { .span = p, .page_offset = span & 4095u, .pages = 0 };
    if (o->took_fresh) {
        const unsigned j = (unsigned)o->fresh_index;
        put_word(&s, EPA_NEXT + 4 * j, j + 1);
        put_word(&s, EPA_NEXT + 4 * (j + 1), j + 2);
        put_word(&s, EPA_MARK, (uint32_t)o->mark);
        put_word(&s, EPA_SPARE, (uint32_t)o->spare);
    }
    for (uint32_t i = 0; i < o->retired; ++i) {
        const unsigned h = (unsigned)o->retired_face[i];
        const uint32_t zero[4] = {0};
        put(&s, EPA_NORMALS + 16 * h, zero, sizeof(zero));
        put_word(&s, EPA_DISTANCE + 4 * h, EPA_RETIRED_DISTANCE);
    }
    if (o->retired) {
        put_word(&s, EPA_SPARE, (uint32_t)o->spare);
        put_word(&s, EPA_HEAD, (uint32_t)o->head);
    }
    put_word(&s, EPA_NEXT + 4 * (unsigned)o->closing_index, (uint32_t)o->closing_value);
    for (uint32_t i = 0; i < o->faces; ++i) {
        const EpaSetupFace *f = &o->face[i];
        const unsigned face = (unsigned)f->face;
        const unsigned record = EPA_RECORDS + 16 * face;
        for (unsigned k = 0; k < 3; ++k) {
            put(&s, record + 4 * k, &f->link[k], sizeof(f->link[k]));
            put(&s, record + 4 * k + 2, &f->vertex[k], sizeof(f->vertex[k]));
        }
        put(&s, EPA_RECORDS + 4 * (unsigned)f->edge, &f->edge_link, sizeof(f->edge_link));
        put(&s, EPA_ANCHORS + 16 * face, f->anchor, sizeof(f->anchor));
        put(&s, EPA_NORMALS + 16 * face, f->normal, sizeof(f->normal));
        put(&s, EPA_PATH + face, &f->path, sizeof(f->path));
        put_word(&s, EPA_INVERSE + 4 * face, f->inverse_length);
        put_word(&s, EPA_TOLERANCE + 4 * face, f->tolerance);
        put_word(&s, EPA_DISTANCE + 4 * face, f->distance);
        if (f->path) {
            put(&s, EPA_SNAPPED + 32 * face, f->snapped, sizeof(f->snapped));
            put(&s, EPA_RESIDUAL + 32 * face, f->residual, sizeof(f->residual));
        }
    }
    const uint64_t end = span + SPAN_BYTES;
    for (unsigned pages = s.pages; pages; pages &= pages - 1) {
        const uint64_t page = (span & ~UINT64_C(4095)) + ((uint64_t)__builtin_ctz(pages) << 12);
        const uint64_t lo = page < span ? span : page;
        const uint64_t hi = page + 4096 > end ? end : page + 4096;
        nh_mark(lo, hi - lo);
    }
}

static inline __attribute__((always_inline)) int epa_setup(Ctx *c) {
    const uint64_t fpcr = c->fpcr, sp = c->x[31], frame = sp - EPA_SETUP_FRAME;
    if (!nh_gate_open(fpcr) || (sp & 15u) || sp < EPA_SETUP_FRAME
        || !nh_range(frame, EPA_SETUP_FRAME) || nh_in_image(frame, EPA_SETUP_FRAME)) return 0;

    const uint64_t state = c->x[EPA_SETUP_STATE_X], span = state + EPA_SETUP_SPAN_START;
    if (nh_in_image(span, SPAN_BYTES)) return 0;
    frame_start = frame;
    const EpaSetupCall call = {
        .state = state, .table = EPA_SETUP_TABLE, .table_cell = EPA_SETUP_TABLE_CELL,
        .flush_to_zero = nh_fz(fpcr), .status_already_set = NH_FPSR_FLAGS,
        .view = epa_setup_view, .image = epa_setup_view,
    };
    uint32_t raised = 0;
    const unsigned caller = nh_default_enter();
    const int result = physics_epasetup(&call, &stores, &raised);
    nh_default_leave(caller);
    if (result != EPA_SETUP_DONE || !in_bounds(&stores)) return 0;

    uint8_t *p = nh_range(span, SPAN_BYTES);  /* the kernel already resolved this span and ruled out the frame */
    if (!p) return 0;
    publish(p, span, &stores);
    return 1;  /* x0 still holds the state address, as it does on the lifted routine's return. */
}

void NH_NAME(native_physics_epaSetup)(Ctx *c, A64Fn body) {
    if (!epa_setup(c)) body(c);
}
