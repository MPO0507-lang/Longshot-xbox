/* Sizes and field offsets of the specification interfaces used from Rust. */
#include <stddef.h>
#include "box/bounds_kernels.h"
#include "sphere/bounds_kernels.h"
#include "bsphere/bounds_bsphere.h"
#include "rot/bounds_rot.h"
#include "rotloops/bounds_rotloops.h"

const size_t bounds_layout_BoxCall[] = {
    sizeof(BoundsBoxCall), _Alignof(BoundsBoxCall),
    offsetof(BoundsBoxCall, mem),
    offsetof(BoundsBoxCall, end),
    offsetof(BoundsBoxCall, model),
    offsetof(BoundsBoxCall, out),
    offsetof(BoundsBoxCall, flags),
    offsetof(BoundsBoxCall, stack),
    offsetof(BoundsBoxCall, shape_fn),
    offsetof(BoundsBoxCall, mesh_box_fn),
    offsetof(BoundsBoxCall, fz),
    offsetof(BoundsBoxCall, fpsr),
};
const size_t bounds_layout_BoxLeft[] = {
    sizeof(BoundsBoxLeft), _Alignof(BoundsBoxLeft),
    offsetof(BoundsBoxLeft, parts),
    offsetof(BoundsBoxLeft, key),
    offsetof(BoundsBoxLeft, holder),
    offsetof(BoundsBoxLeft, entry),
    offsetof(BoundsBoxLeft, local_box),
    offsetof(BoundsBoxLeft, mesh_box),
    offsetof(BoundsBoxLeft, lo),
    offsetof(BoundsBoxLeft, hi),
};
const size_t bounds_layout_BoxResult[] = {
    sizeof(BoundsBoxResult), _Alignof(BoundsBoxResult),
    offsetof(BoundsBoxResult, box),
    offsetof(BoundsBoxResult, fpsr),
    offsetof(BoundsBoxResult, meshes),
    offsetof(BoundsBoxResult, boxes),
    offsetof(BoundsBoxResult, left),
    offsetof(BoundsBoxResult, why),
};
const size_t bounds_layout_BoundingSphere[] = {
    sizeof(BoundsBsphere), _Alignof(BoundsBsphere),
    offsetof(BoundsBsphere, mem),
    offsetof(BoundsBsphere, bounds),
    offsetof(BoundsBsphere, owner),
    offsetof(BoundsBsphere, stack),
    offsetof(BoundsBsphere, fz),
    offsetof(BoundsBsphere, why),
    offsetof(BoundsBsphere, spheres),
    offsetof(BoundsBsphere, merged),
    offsetof(BoundsBsphere, replaced),
    offsetof(BoundsBsphere, left),
    offsetof(BoundsBsphere, last),
};
const size_t bounds_layout_Merge[] = {
    sizeof(BoundsSphere), _Alignof(BoundsSphere),
    offsetof(BoundsSphere, mem),
    offsetof(BoundsSphere, out),
    offsetof(BoundsSphere, a),
    offsetof(BoundsSphere, b),
    offsetof(BoundsSphere, fz),
    offsetof(BoundsSphere, why),
    offsetof(BoundsSphere, path),
};
const size_t bounds_layout_RotationArgs[] = {
    sizeof(BoundsRotArgs), _Alignof(BoundsRotArgs),
    offsetof(BoundsRotArgs, prev),
    offsetof(BoundsRotArgs, latest),
    offsetof(BoundsRotArgs, eps),
    offsetof(BoundsRotArgs, fz),
};
const size_t bounds_layout_RotationResult[] = {
    sizeof(BoundsRotResult), _Alignof(BoundsRotResult),
    offsetof(BoundsRotResult, w),
    offsetof(BoundsRotResult, x),
    offsetof(BoundsRotResult, y),
    offsetof(BoundsRotResult, z),
    offsetof(BoundsRotResult, axis),
    offsetof(BoundsRotResult, axis_len),
    offsetof(BoundsRotResult, axis_inv),
    offsetof(BoundsRotResult, q_scaled),
    offsetof(BoundsRotResult, axis_scaled),
    offsetof(BoundsRotResult, negative),
    offsetof(BoundsRotResult, ends),
};
const size_t bounds_layout_RotloopsCall[] = {
    sizeof(BoundsRotloopsCall), _Alignof(BoundsRotloopsCall),
    offsetof(BoundsRotloopsCall, object),
    offsetof(BoundsRotloopsCall, system),
    offsetof(BoundsRotloopsCall, state),
    offsetof(BoundsRotloopsCall, viewers_end),
    offsetof(BoundsRotloopsCall, listener_method),
    offsetof(BoundsRotloopsCall, fz),
    offsetof(BoundsRotloopsCall, view),
};
const size_t bounds_layout_RotloopsResult[] = {
    sizeof(BoundsRotloopsResult), _Alignof(BoundsRotloopsResult),
    offsetof(BoundsRotloopsResult, center),
    offsetof(BoundsRotloopsResult, radius),
    offsetof(BoundsRotloopsResult, height_reach),
    offsetof(BoundsRotloopsResult, ground_reach),
    offsetof(BoundsRotloopsResult, far_reach_sq),
    offsetof(BoundsRotloopsResult, half_height),
    offsetof(BoundsRotloopsResult, margin),
    offsetof(BoundsRotloopsResult, bias),
    offsetof(BoundsRotloopsResult, marks),
    offsetof(BoundsRotloopsResult, marks_written),
    offsetof(BoundsRotloopsResult, first_viewer),
};
/* Use the same compiler and flags as the kernel, including custom CPU targets. */
int bounds_has_native_rotation(void) {
#if defined(__FMA__) || defined(__aarch64__)
    return 1;
#else
    return 0;
#endif
}
