/* The wired physics pieces' adapters: the vertex box (f_81746440) and the EPA box (f_8170a4e0), which the lift's
   wrapper of each routine jumps to with the routine's own body while HOS_NATIVE_PHYSICS is on (game/sites/sites.toml's
   native rows; the wrapper reads the area's byte, hos_native_physics). An adapter does the call, or runs the body. Each does what the
   crate's plain path does for an answered call (src/whole.rs `answer`, src/vbox.rs, src/epabox.rs), over native-hook's
   inline helpers (include/native_hook.h): nothing of the guest's code, the registers and the data the kits' interfaces
   name by meaning (docs/dev/reference/native-physics/), build e0f3ccfa's addresses (src/layout.rs, which its tests
   hold these to: physics_native_layout).

   What a done call hands back is what a caller can see of the routine: the box's 32 bytes, marked written; it returns
   nothing, and its scratch registers and flags are read by no caller, so nothing else of the context changes (the
   README's "What a hook hands back"). A decline writes nothing and runs the body: the lifted routine, as without this.

   Built twice (build.rs): for the game, and over the stand-in host for the tests (NATIVE_HOOK_FAKE: fake_native_...). */
#include <string.h>
#include "native_hook.h"
#include "physics_epabox.h"
#include "physics_vbox.h"

/* (src/layout.rs's INITIAL_BOUND, BOX_BYTES and the arguments' registers) */
#define INITIAL_BOUND UINT64_C(0x83eb0c20)
#define BOX_BYTES 32u
enum { VBOX_DESCRIPTOR_X = 0, VBOX_TRANSFORM_X = 1, VBOX_BOX_X = 2 };
enum { EPA_POINTS_X = 0, EPA_COUNT_X = 1, EPA_TRANSFORM_X = 2, EPA_BOX_X = 3 };

const uint64_t NH_NAME(physics_native_layout)[] = {
    INITIAL_BOUND, BOX_BYTES, VBOX_DESCRIPTOR_X, VBOX_TRANSFORM_X, VBOX_BOX_X,
    EPA_POINTS_X, EPA_COUNT_X, EPA_TRANSFORM_X, EPA_BOX_X,
};

/* The shared initial bound's four words (the module's data, read at each call), or 0 */
static inline int initial_bound(uint32_t out[4]) {
    const void *p = nh_range(INITIAL_BOUND, 16);
    if (!p) return 0;
    memcpy(out, p, 16);
    return 1;
}

/* f_81746440, physics.vertexBox: a convex vertex set's box under a transform, 1 done, 0 declined. The kernel keeps the
   caller's MXCSR rounding (it masks the exceptions and clears FTZ and DAZ), so it runs at the default word its proof
   had */
static inline __attribute__((always_inline)) int vertex_box(Ctx *c) {
    const uint64_t fpcr = c->fpcr, box = c->x[VBOX_BOX_X];
    if (!nh_gate_open(fpcr) || nh_in_image(box, BOX_BYTES)) return 0;
    PhysicsVBoxCall call = {
        .descriptor = c->x[VBOX_DESCRIPTOR_X], .transform = c->x[VBOX_TRANSFORM_X], .box = box,
        .flush_to_zero = nh_fz(fpcr), .status_already_set = NH_FPSR_FLAGS, .range = nh_resolver,
    };
    if (!initial_bound(call.initial)) return 0;
    uint32_t raised = 0;
    const unsigned caller = nh_default_enter();
    const int r = physics_vbox(&call, &raised);
    nh_default_leave(caller);
    if (r != PHYSICS_VBOX_DONE) return 0;
    nh_mark(box, BOX_BYTES);
    return 1;
}

/* f_8170a4e0, physics.epaBox: the box of a set of points under a transform, 1 done, 0 declined. No float guard: the
   kernel sets the whole MXCSR word itself (0x1F80, or under FZ 0x1FC0) before its first float operation, and puts the
   caller's back */
static inline __attribute__((always_inline)) int epa_box(Ctx *c) {
    const uint64_t fpcr = c->fpcr, box = c->x[EPA_BOX_X];
    if (!nh_gate_open(fpcr) || nh_in_image(box, BOX_BYTES)) return 0;
    PhysicsEpaBoxCall call = {
        .points = c->x[EPA_POINTS_X], .transform = c->x[EPA_TRANSFORM_X], .box = box,
        .count = (int32_t)(uint32_t)c->x[EPA_COUNT_X], .flush_to_zero = (int)nh_fz(fpcr),
        .status_already_set = NH_FPSR_FLAGS, .range = nh_resolver,
    };
    if (!initial_bound(call.initial)) return 0;
    uint32_t raised = 0;
    if (physics_epabox(&call, &raised) != PHYSICS_EPABOX_DONE) return 0;
    nh_mark(box, BOX_BYTES);
    return 1;
}

/* The adapters the lift's wrappers jump to (a call the wrapper's own tail call: no frame of the wrapper's on any path) */
void NH_NAME(native_physics_vertexBox)(Ctx *c, A64Fn body) {
    if (!vertex_box(c)) body(c);
}

void NH_NAME(native_physics_epaBox)(Ctx *c, A64Fn body) {
    if (!epa_box(c)) body(c);
}
