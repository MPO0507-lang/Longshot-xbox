//! The kernels' C interfaces (`kernels/anim_*.h`), field for field, by meaning. Each struct is checked against the C
//! compiler's layout of it (`kernels/layout.c`) by the test below, and so are the guest fields both sides name
//! (`kernels/anim_layout.h`, [`crate::layout`]).

use core::ffi::{c_int, c_void};

/// A guest range resolver: the host pointer of `[a, a + n)`, or null (`AnimMem`, `AnimWorldRange`).
pub type Range = unsafe extern "C" fn(a: u64, n: u64) -> *mut c_void;
/// The bone matrices' read resolver (`AnimBonesRange`): as [`Range`], a read-only pointer.
pub type ConstRange = unsafe extern "C" fn(a: u64, n: u64) -> *const c_void;
/// The bone matrices' store check (`AnimBonesStore`): 1 when `[a, a + n)` may be stored.
pub type StoreOk = unsafe extern "C" fn(a: u64, n: u64) -> c_int;

// ---- anim_rotations.h: the two blends and the rotation rows ----

/// One bone's animation result (bytes).
#[cfg(test)]
pub const BLEND_RESULT: usize = 0x30;
/// The bytes of a blended record the blends read and write (of its 0x50).
#[cfg(test)]
pub const RECORD_WRITTEN: usize = 0x48;
/// The library's sine table (bytes).
#[cfg(test)]
pub const SINCOS_BYTES: usize = 0x1000;
/// The rotation rows' output (bytes), and each coefficient table's.
#[cfg(test)]
pub const ROWS_BYTES: usize = 48;
#[cfg(test)]
pub const COEF_BYTES: usize = 20;

// ---- anim_curves.h ----

/// `AnimCurveLib`: the library's evaluator dispatch (guest addresses of four table words, and the twelve function
/// words of the evaluators the kernel knows).
#[repr(C)]
#[derive(Clone, Copy)]
pub struct CurveLib {
    pub search_table: u64,
    pub cubic_table: u64,
    pub linear_table: u64,
    pub step_table: u64,
    pub search_f32: u64,
    pub search_s16: u64,
    pub search_u8: u64,
    pub cubic_f32: u64,
    pub cubic_u16: u64,
    pub cubic_u8: u64,
    pub linear_f32: u64,
    pub linear_u16: u64,
    pub linear_u8: u64,
    pub step_f32: u64,
    pub step_u16: u64,
    pub step_u8: u64,
}

/// `ANIM_MAX_CURVES`.
pub const MAX_CURVES: usize = 255;
/// A curve's cache record (bytes), and the bytes of it a call may write (the last three are never touched).
pub const CACHE_RECORD: usize = 32;
pub const CACHE_TOUCHED: usize = 0x1d;

/// `AnimCurvesPlan`: every write of a done call, for the hook to store in order.
#[repr(C)]
pub struct CurvesPlan {
    /// The curves.
    pub n: u32,
    /// Each curve's cache record after the call.
    pub rec: [[u8; CACHE_RECORD]; MAX_CURVES],
    /// 1 where the record's bytes changed.
    pub changed: [u8; MAX_CURVES],
    /// Where each value goes: the result + this.
    pub off: [u32; MAX_CURVES],
    /// Each curve's value.
    pub val: [f32; MAX_CURVES],
}

// ---- anim_world.h ----

/// `AnimWorldCall`: the world matrices routine's arguments.
#[repr(C)]
#[cfg(test)]
pub struct WorldCall {
    pub pose: u64,
    pub first: i32,
    pub end: i32,
    pub fz: c_int,
    /// Ranges the routine reads.
    pub range: Range,
    /// The range it writes: null when not all mapped or when any byte lies in the game's image.
    pub store: Range,
}

/// `ANIM_WORLD_MAX`, and one matrix's bytes.
#[cfg(test)]
pub const WORLD_MAX: usize = 256;
#[cfg(test)]
pub const WORLD_MATRIX: usize = 64;

/// `AnimWorldOut`: what a done call leaves.
#[repr(C)]
#[cfg(test)]
pub struct WorldOut {
    pub written: c_int,
    pub at: u64,
    pub bytes: u32,
    pub data: [u8; WORLD_MAX * WORLD_MATRIX],
}

/// The world kernel's reasons (`ANIM_WORLD_*`, by code).
pub const WORLD_WHY: [&str; 9] = [
    "(none)",
    "a range it reads not mapped, or a negative first bone",
    "the matrices it writes not mapped, or in the game's image",
    "the matrices it writes over something else it reads",
    "more than 256 bones",
    "a value outside the class it answers",
    "no fused multiply-add in this build",
    "flush-to-zero's boundary, where the lift and the Arm store different values",
    "a NaN an operation makes, whose bits the lift and the Arm can give differently",
];

// ---- anim_bones.h ----

/// `AnimBonesCall`: the bone matrices routine's arguments.
#[repr(C)]
pub struct BonesCall {
    pub pose: u64,
    pub out: u64,
    pub fz: c_int,
    pub range: ConstRange,
    pub store: StoreOk,
    /// A host buffer of `room` bytes for the new output records.
    pub scratch: *mut u8,
    pub room: usize,
}

/// `AnimBonesResult`.
#[repr(C)]
#[derive(Default)]
pub struct BonesResult {
    pub at: u64,
    pub bytes: u64,
}

/// One output record (bytes), and the most records the hook's buffer holds.
pub const BONES_RECORD: usize = 96;
pub const BONES_MAX: usize = 256;

/// The bone kernel's reasons (`ANIM_BONES_*`, by code).
pub const BONES_WHY: [&str; 7] = [
    "(none)",
    "a range it reads not mapped",
    "the records it writes not mapped, or in the game's image",
    "the records it writes over the header or the input records",
    "more records than the buffer holds",
    "a value outside the class it answers",
    "no fused multiply-add in this build",
];

// ---- anim_pose.h: the pose evaluator's driver-list sum and descendant scan ----

/// `PoseRange`: the host pointer of guest bytes `[a, a + n)`, or null.
pub type PoseRange = unsafe extern "C" fn(a: u64, n: u64) -> *const u8;
/// `PoseStore`: 1 when `[a, a + n)` may be stored (all mapped, none in the game's image).
pub type PoseStore = unsafe extern "C" fn(a: u64, n: u64) -> c_int;

/// `PoseWrite`: one run of bytes an answer writes (`n` from 1 to 12).
#[repr(C)]
#[derive(Clone, Copy, Default)]
pub struct PoseWrite {
    pub at: u64,
    pub n: u32,
    pub bytes: [u8; 12],
}

/// `PoseSumCall`: one pass of the driver-list sum.
#[repr(C)]
pub struct PoseSumCall {
    pub state: u64,
    pub list: u64,
    pub count: u32,
    pub fz: c_int,
    pub stack: u64,
    pub range: PoseRange,
    pub store: PoseStore,
    pub writes: *mut PoseWrite,
    pub room: u32,
}

/// `PoseScanCall`: one descendant scan.
#[repr(C)]
pub struct PoseScanCall {
    pub skeleton: u64,
    pub first: i64,
    pub count: u32,
    pub stack: u64,
    pub range: PoseRange,
    pub store: PoseStore,
    pub writes: *mut PoseWrite,
    pub room: u32,
}

/// The pose kernels' reasons (`POSE_*`, by code: `POSE_REASON_NAMES`).
pub const POSE_WHY: [&str; 12] = [
    "(none)",
    "a range the loop reads not mapped",
    "a range the loop writes not mapped, or in the game's image",
    "a range over the loop's own stack, a fill's output over what it reads, or the scan's writes inside what it reads",
    "the driver list a live link to another list",
    "a property inherited from a live parent",
    "an input of a kind the kernel does not fill, not in the cache",
    "a curve of a kind the kernel does not evaluate",
    "a bone transform the skeleton has not brought up to date",
    "a float outside the class the kernel answers",
    "no fused multiply-add in this build",
    "more runs than the room, a list chain too deep, or a scan outside its limits",
];

/// The reason of a kernel that gives none (the blends, the rotation rows, the curves, the palette).
pub const DECLINED: &str = "declined by its spec (a value, a range or an overlap)";

/// The row of a code outside a kernel's list.
pub const NO_REASON: &str = "(an unknown reason)";

unsafe extern "C" {
    /// The additive blend, rotation as three angles (anim-a SPEC.md section 2).
    #[cfg(test)]
    pub fn anim_blend_euler(res: *const u8, rec: *mut u8, sincos: *const u8, w: f32) -> c_int;
    /// The additive blend, rotation as a quaternion or three angles (section 3).
    #[cfg(test)]
    pub fn anim_blend_quat(res: *const u8, rec: *mut u8, sincos: *const u8, w: f32) -> c_int;
    /// A bone's rotation as three rows of its local matrix (section 4).
    #[cfg(test)]
    pub fn anim_rot_rows(res: *const u8, out: *mut u8, sin_coef: *const u8, cos_coef: *const u8) -> c_int;
    /// One bone's curves at a frame (anim-b SPEC.md).
    pub fn anim_bone_curves(
        mem: Range,
        lib: *const CurveLib,
        anim: u64,
        result: u64,
        cache: u64,
        frame: f32,
        plan: *mut CurvesPlan,
    ) -> c_int;
    /// The skinning palette's two loops (anim-c SPEC.md).
    #[cfg(test)]
    pub fn anim_skin_palette(mem: Range, obj: u64, out: u64, scratch: *mut u8, room: usize, bytes: *mut u32) -> c_int;
    /// The bones' world matrices from their parents (world SPEC.md).
    #[cfg(test)]
    pub fn anim_world(call: *const WorldCall, o: *mut WorldOut, why: *mut c_int) -> c_int;
    /// Bone records to matrices (bones SPEC.md).
    pub fn anim_bone_matrices(call: *const BonesCall, res: *mut BonesResult, why: *mut c_int) -> c_int;
    /// One pass of the pose evaluator's driver-list sum (pose SPEC.md sections 3 to 5).
    pub fn anim_pose_driver_sum(
        call: *const PoseSumCall,
        sum: *mut u32,
        write_count: *mut u32,
        why: *mut c_int,
    ) -> c_int;
    /// The pose evaluator's descendant scan (pose SPEC.md section 6).
    pub fn anim_pose_descendant_scan(call: *const PoseScanCall, write_count: *mut u32, why: *mut c_int) -> c_int;
}

#[cfg(test)]
unsafe extern "C" {
    /// `kernels/layout.c`: [`rust_layout`]'s values as the C compiler has them.
    static animation_layout: [u64; LAYOUT_N];
    /// `kernels/layout.c`: 1 when the kernels were built with SSE4.1 and FMA.
    static animation_kernels_fma: c_int;
}

/// Whether the rotations, curves and palette kernels can answer in this build (SSE4.1 and FMA); the world and bone
/// kernels answer in any.
#[cfg(test)]
pub fn kernels_fma() -> bool {
    // SAFETY: a constant the kernels' object defines.
    unsafe { animation_kernels_fma != 0 }
}

#[cfg(test)]
const LAYOUT_N: usize = 63;

/// The structs' sizes and offsets and the headers' values, as Rust has them, in `kernels/layout.c`'s order.
#[cfg(test)]
fn rust_layout() -> [(&'static str, u64); LAYOUT_N] {
    use core::mem::{offset_of, size_of};

    use crate::layout as L;
    let o = |v: usize| v as u64;
    [
        ("ANIM_BLEND_RESULT", o(BLEND_RESULT)),
        ("ANIM_RECORD", 0x50),
        ("ANIM_SINCOS_BYTES", o(SINCOS_BYTES)),
        ("sizeof AnimCurveLib", o(size_of::<CurveLib>())),
        ("step_table", o(offset_of!(CurveLib, step_table))),
        ("search_f32", o(offset_of!(CurveLib, search_f32))),
        ("step_u8", o(offset_of!(CurveLib, step_u8))),
        ("ANIM_MAX_CURVES", o(MAX_CURVES)),
        ("sizeof AnimCurvesPlan", o(size_of::<CurvesPlan>())),
        ("plan rec", o(offset_of!(CurvesPlan, rec))),
        ("plan changed", o(offset_of!(CurvesPlan, changed))),
        ("plan off", o(offset_of!(CurvesPlan, off))),
        ("plan val", o(offset_of!(CurvesPlan, val))),
        ("sizeof AnimWorldCall", o(size_of::<WorldCall>())),
        ("world first", o(offset_of!(WorldCall, first))),
        ("world end", o(offset_of!(WorldCall, end))),
        ("world fz", o(offset_of!(WorldCall, fz))),
        ("world range", o(offset_of!(WorldCall, range))),
        ("world store", o(offset_of!(WorldCall, store))),
        ("sizeof AnimWorldOut", o(size_of::<WorldOut>())),
        ("world out at", o(offset_of!(WorldOut, at))),
        ("world out bytes", o(offset_of!(WorldOut, bytes))),
        ("world out data", o(offset_of!(WorldOut, data))),
        ("ANIM_WORLD_MAX", o(WORLD_MAX)),
        ("ANIM_WORLD_NREASONS", o(WORLD_WHY.len())),
        ("sizeof AnimBonesCall", o(size_of::<BonesCall>())),
        ("bones out", o(offset_of!(BonesCall, out))),
        ("bones fz", o(offset_of!(BonesCall, fz))),
        ("bones range", o(offset_of!(BonesCall, range))),
        ("bones store", o(offset_of!(BonesCall, store))),
        ("bones scratch", o(offset_of!(BonesCall, scratch))),
        ("bones room", o(offset_of!(BonesCall, room))),
        ("sizeof AnimBonesResult", o(size_of::<BonesResult>())),
        ("bones result bytes", o(offset_of!(BonesResult, bytes))),
        ("ANIM_BONES_NREASONS", o(BONES_WHY.len())),
        ("ANIM_PAL_OBJ_RESOURCE", L::OBJ_RESOURCE),
        ("ANIM_PAL_RES_SMOOTH", L::RES_SMOOTH),
        ("ANIM_PAL_RES_RIGID", L::RES_RIGID),
        ("ANIM_PAL_ENTRY", o(L::PALETTE_MATRIX)),
        ("ANIM_BONES_POSE_COUNT", L::BONES_COUNT),
        ("ANIM_BONES_IN_WEIGHT", o(L::IN_WEIGHT)),
        ("ANIM_BONES_OUT_SCALE", o(L::OUT_BODY)),
        ("sizeof PoseWrite", o(size_of::<PoseWrite>())),
        ("pose write n", o(offset_of!(PoseWrite, n))),
        ("pose write bytes", o(offset_of!(PoseWrite, bytes))),
        ("sizeof PoseSumCall", o(size_of::<PoseSumCall>())),
        ("sum list", o(offset_of!(PoseSumCall, list))),
        ("sum count", o(offset_of!(PoseSumCall, count))),
        ("sum fz", o(offset_of!(PoseSumCall, fz))),
        ("sum stack", o(offset_of!(PoseSumCall, stack))),
        ("sum range", o(offset_of!(PoseSumCall, range))),
        ("sum store", o(offset_of!(PoseSumCall, store))),
        ("sum writes", o(offset_of!(PoseSumCall, writes))),
        ("sum room", o(offset_of!(PoseSumCall, room))),
        ("sizeof PoseScanCall", o(size_of::<PoseScanCall>())),
        ("scan first", o(offset_of!(PoseScanCall, first))),
        ("scan count", o(offset_of!(PoseScanCall, count))),
        ("scan stack", o(offset_of!(PoseScanCall, stack))),
        ("scan range", o(offset_of!(PoseScanCall, range))),
        ("scan store", o(offset_of!(PoseScanCall, store))),
        ("scan writes", o(offset_of!(PoseScanCall, writes))),
        ("scan room", o(offset_of!(PoseScanCall, room))),
        ("POSE_NREASONS", o(POSE_WHY.len())),
    ]
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_interfaces_are_laid_out_as_the_kernels_have_them() {
        // SAFETY: a constant array the kernels' object defines.
        let c = unsafe { animation_layout };
        for (i, (name, v)) in rust_layout().into_iter().enumerate() {
            assert_eq!(v, c[i], "{name}");
        }
        assert_eq!(RECORD_WRITTEN, 0x48);
    }
}
