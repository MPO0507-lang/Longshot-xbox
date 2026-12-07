//! Build e0f3ccfa's addresses and the guest fields the hooks read (docs/dev/reference/hooks.md: a callback naming an
//! address belongs to the build whose table names its site; a second build's table brings its own values for these).
//! The registers each routine takes its arguments in are the AArch64 calling convention's; the stretch's are the ones
//! `f_81500200` keeps them in (the site's signature holds them to it).

/// The game build these addresses and fields are of: the hooks are installed only in it.
pub(crate) const BUILD: &str = "e0f3ccfaf50065ae4ea01eb5aeb13b1a45da3348";

// ---- the routines, run whole from their callbacks in check mode ----

/// The additive blend, rotation as three angles: `animation.blend`'s function.
#[cfg(test)]
pub(crate) const BLEND_FN: u64 = 0x814f_6c60;
/// The blend whose rotation may be a quaternion: `animation.blendQuat`'s.
#[cfg(test)]
pub(crate) const BLEND_QUAT_FN: u64 = 0x814f_7080;
/// A bone's rotation as three rows: `animation.rotRows`' (unwired: no site).
#[cfg(test)]
pub(crate) const ROT_ROWS_FN: u64 = 0x814f_5430;
/// One bone's curves at a frame: `animation.curves`'.
pub(crate) const CURVES_FN: u64 = 0x814f_0620;
/// The world matrices: `animation.world`'s.
#[cfg(test)]
pub(crate) const WORLD_FN: u64 = 0x8150_1180;
/// The bone matrices: `animation.bones`'.
pub(crate) const BONES_FN: u64 = 0x814f_9460;
/// The world matrices' only caller, which ends in a tail branch to them.
#[cfg(test)]
pub(crate) const WORLD_CALLER_FN: u64 = 0x8150_0960;
/// The bone matrices' thunk, which tail-branches to them.
pub(crate) const BONES_THUNK_FN: u64 = 0x802c_8380;
/// Main's import stub for `sqrtf`, which the bone matrices call.
pub(crate) const SQRTF_STUB: u64 = 0x83c6_1d40;
/// The routine the palette's loops are in (`animation.palette` at its +0x30, the loops' way out at +0x330; unwired: no
/// site).
#[cfg(test)]
pub(crate) const PALETTE_FN: u64 = 0x8150_0200;
/// The pose evaluator's bone-modifier routine the pose stretches are in (`animation.poseSum*`, `animation.poseScan*`).
pub(crate) const POSE_FN: u64 = 0x801d_99a0;

// ---- the code each wired piece stands in for (`native_hook::Stock`: a patched byte runs the piece lifted) ----
//
// Each span runs from a routine's entry to the next function's entry in the lift's function table of this build
// (`functions.txt` of the lift's `gen/`, a line a function: entry, instructions, unit), so it holds every instruction
// the table gives the routine (the count in each comment, times 4 bytes) and the padding after them. The routines
// are the piece's own, the ones its kernel computes itself instead of calling (the curves' key searches and
// evaluators, the bone matrices' `sqrtf` stub) and the callers the kits' port notes name (the world matrices' caller,
// the bone matrices' thunk); the code before and after the palette's loops is in its span too, as the hook's answer
// rests on what that code leaves and reads (the loops are 0x81500230 to 0x81500530 of it).

/// `f_814f5430` (195 instructions).
#[cfg(test)]
pub(crate) static ROT_ROWS_CODE: native_hook::Stock = native_hook::Stock::new(&[(ROT_ROWS_FN, 0x310)]);
/// `f_814f0620` (51 instructions), then the twelve functions of [`CURVE_LIB`] it calls through the library's tables,
/// which the kernel evaluates itself: the key searches (91, 95, 95 instructions), the cubic (44, 56, 56), linear (26,
/// 33, 33) and step (11, 14, 14) evaluators.
pub(crate) static CURVES_CODE: native_hook::Stock = native_hook::Stock::guarded(CURVES_SPANS, || {
    game_sites::mod_sites_clear("animation.curves", CURVES_FN, CURVES_SPANS)
});
const CURVES_SPANS: &[(u64, u64)] = &[
    (CURVES_FN, 0xe0),
    (0x814e_f080, 0x180),
    (0x814e_f200, 0x180),
    (0x814e_f380, 0x180),
    (0x814e_f870, 0xb0),
    (0x814e_f920, 0xe0),
    (0x814e_fa00, 0xe0),
    (0x814e_fae0, 0x70),
    (0x814e_fb50, 0x90),
    (0x814e_fbe0, 0x90),
    (0x814e_fc70, 0x30),
    (0x814e_fca0, 0x40),
    (0x814e_fce0, 0x40),
];
/// `f_81500200` (215 instructions), the palette's loops and the code around them.
#[cfg(test)]
pub(crate) static PALETTE_CODE: native_hook::Stock = native_hook::Stock::new(&[(PALETTE_FN, 0x360)]);
/// `f_81501180` (156 instructions; a leaf), then its only caller `f_81500960` (65 instructions), which ends in the tail
/// branch to it and calls it only with `first` 1 and `end` above it: the kit's port notes (world PORT.md, "A code mod
/// that patches f_81501180 (or f_81500960, which ends in it) makes the site stand aside").
#[cfg(test)]
pub(crate) static WORLD_CODE: native_hook::Stock =
    native_hook::Stock::new(&[(WORLD_FN, 0x280), (WORLD_CALLER_FN, 0x120)]);
/// `f_814f9460` (267 instructions), then its thunk `f_802c8380` (2 instructions; the kit's port notes, bones PORT.md:
/// "A code mod that patches `f_814f9460` (or its thunk) makes the site stand aside"), then `f_83c61d40` (4
/// instructions), main's import stub the routine calls for `sqrtf`: the stubs of main's PLT follow its `.rela.plt`
/// entries in order, and this one is the 14th, `sqrtf` (the 11th's stub, `f_83c61d10`, is `powf`, the blends' power
/// function). `sqrtf` itself is the SDK's, which no patch can write: `game_files::patches` makes a file that writes
/// outside main unsupported, and `game_files::modules::REPLACED` never loads a mod's sdk; nor can a patch write the
/// stub's slot, a pointer the dynamic linker binds (unsupported too).
pub(crate) static BONES_CODE: native_hook::Stock =
    native_hook::Stock::guarded(BONES_SPANS, || game_sites::mod_sites_clear("animation.bones", BONES_FN, BONES_SPANS));
const BONES_SPANS: &[(u64, u64)] = &[(BONES_FN, 0x430), (BONES_THUNK_FN, 0x10), (SQRTF_STUB, 0x10)];

/// `f_801d99a0` (14,411 instructions), the pose evaluator's bone-modifier routine, whose four driver-list sums the
/// sum kernel stands in for, then what the sum's kernel computes in place of calling it on the calls it answers: the
/// list's segment walk `f_80021a20` (16 instructions); the drivers' and setup objects' property reads `f_8032a6b0`,
/// `f_8032a710`, `f_8032d090`, `f_8032d0f0`, `f_8032d150`, `f_8032d1b0` (23 instructions each) and the handle tests they
/// make, `f_837f5660` (44), `f_837f57c0` (47), `f_837f5c30` (47); the fill's rotation to three angles `f_8052f020`
/// (243); and the three import stubs of main's the fill calls into the library (`f_83c61d20`, `f_83c61d40`,
/// `f_83c61d90`, 4 instructions each; the second is `sqrtf`'s, as [`BONES_CODE`] says). The routine's code around the
/// stretches is in the span too, as the hooks' answers rest on what that code leaves and reads.
pub(crate) static POSE_SUM_CODE: native_hook::Stock = native_hook::Stock::new(&[
    (POSE_FN, 0xe130),
    (0x8002_1a20, 0x40),
    (0x8032_a6b0, 0x60),
    (0x8032_a710, 0x70),
    (0x8032_d090, 0x60),
    (0x8032_d0f0, 0x60),
    (0x8032_d150, 0x60),
    (0x8032_d1b0, 0x60),
    (0x8052_f020, 0x3d0),
    (0x837f_5660, 0xb0),
    (0x837f_57c0, 0xc0),
    (0x837f_5c30, 0xc0),
    (0x83c6_1d20, 0x10),
    (SQRTF_STUB, 0x10),
    (0x83c6_1d90, 0x10),
]);
/// `f_801d99a0`, whose two descendant scans the scan kernel stands in for (they call nothing on the calls it answers).
pub(crate) static POSE_SCAN_CODE: native_hook::Stock = native_hook::Stock::new(&[(POSE_FN, 0xe130)]);

/// Every wired piece's code (the tests forget each answer between cases).
#[cfg(test)]
pub(crate) static CODE: [&native_hook::Stock; 7] =
    [&ROT_ROWS_CODE, &CURVES_CODE, &PALETTE_CODE, &WORLD_CODE, &BONES_CODE, &POSE_SUM_CODE, &POSE_SCAN_CODE];

// ---- the library's data cells (each holds the guest address of a table the game owns) ----

/// The cell holding the sine table's address (the blends' angle path).
#[cfg(test)]
pub(crate) const SINCOS_CELL: u64 = 0x84cb_4dc8;
/// The cells holding the sine and cosine polynomials' coefficients' addresses (the rotation rows' angle path).
#[cfg(test)]
pub(crate) const SIN_COEF_CELL: u64 = 0x84ca_2be8;
#[cfg(test)]
pub(crate) const COS_COEF_CELL: u64 = 0x84ca_2bf0;

/// The curves' evaluator dispatch: the four table words, and the twelve evaluators' entries (the kernel compares the
/// function words it reads with them).
pub(crate) static CURVE_LIB: crate::ffi::CurveLib = crate::ffi::CurveLib {
    search_table: 0x84cb_4db0,
    cubic_table: 0x84cb_4da8,
    linear_table: 0x84cb_4d98,
    step_table: 0x84cb_4da0,
    search_f32: 0x814e_f080,
    search_s16: 0x814e_f200,
    search_u8: 0x814e_f380,
    cubic_f32: 0x814e_f870,
    cubic_u16: 0x814e_f920,
    cubic_u8: 0x814e_fa00,
    linear_f32: 0x814e_fae0,
    linear_u16: 0x814e_fb50,
    linear_u8: 0x814e_fbe0,
    step_f32: 0x814e_fc70,
    step_u16: 0x814e_fca0,
    step_u8: 0x814e_fce0,
};

// ---- the blends' arguments (both routines) ----

/// The blender, the blended records, the bone's animation result, the bone's index (32-bit, signed).
#[cfg(test)]
pub(crate) const BLENDER_X: usize = 0;
#[cfg(test)]
pub(crate) const RECORDS_X: usize = 1;
#[cfg(test)]
pub(crate) const RESULT_X: usize = 2;
#[cfg(test)]
pub(crate) const BONE_X: usize = 3;
/// The weight (s0).
#[cfg(test)]
pub(crate) const WEIGHT_V: usize = 0;
/// The blender's mode byte, and its bit for the multiplicative scale mode (which the kernels leave to the game).
#[cfg(test)]
pub(crate) const BLENDER_MODE: u64 = 0xc;
#[cfg(test)]
pub(crate) const MODE_MULTIPLY: u8 = 1;
/// One blended record's bytes (the stride of the records).
#[cfg(test)]
pub(crate) const RECORD_STRIDE: u64 = 0x50;

// ---- the rotation rows' ----

/// The 48 bytes of rows out, the bone's animation result.
#[cfg(test)]
pub(crate) const ROWS_OUT_X: usize = 0;
#[cfg(test)]
pub(crate) const ROWS_RESULT_X: usize = 1;
/// The routine's return value.
#[cfg(test)]
pub(crate) const ROWS_RETURNS: u64 = 1;
/// The result's byte that chooses the rotation's form, and its bits: either set, a quaternion at +0x20 (16 bytes);
/// both clear, three angles there (12 bytes), turned through the coefficient tables (`anim_rotations.h`).
#[cfg(test)]
pub(crate) const RESULT_KIND: usize = 2;
#[cfg(test)]
pub(crate) const KIND_QUAT: u8 = 0x30;
#[cfg(test)]
pub(crate) const RESULT_ROTATION: usize = 0x20;

// ---- the curves' ----

/// The bone's animation header, its result, its curves' cache records; the frame (s0).
pub(crate) const ANIM_X: usize = 0;
pub(crate) const CURVES_RESULT_X: usize = 1;
pub(crate) const CACHE_X: usize = 2;
pub(crate) const FRAME_V: usize = 0;
/// The header's curves address and curve count (u8).
pub(crate) const HEADER_CURVES: u64 = 0x8;
pub(crate) const HEADER_COUNT: u64 = 0x2e;
/// A curve's bytes, and where its value's offset in the result is (u32).
pub(crate) const CURVE_BYTES: u64 = 0x30;
pub(crate) const CURVE_OFF: u64 = 0x14;

// ---- the palette's loops in f_81500200, at their site (after the call that gives the palette's buffer) ----

/// The palette's buffer (the call's result), the model object, the model's index (32-bit).
#[cfg(test)]
pub(crate) const PALETTE_OUT_X: usize = 0;
#[cfg(test)]
pub(crate) const OBJ_X: usize = 19;
#[cfg(test)]
pub(crate) const INDEX_X: usize = 20;
/// The register the rest of the routine reads of what the loops leave: the model's index, sign-extended.
#[cfg(test)]
pub(crate) const WAY_OUT_X: usize = 10;
/// The object's resource (its first word), and the resource's smooth and rigid matrix counts (u16s).
#[cfg(test)]
pub(crate) const OBJ_RESOURCE: u64 = 0;
#[cfg(test)]
pub(crate) const RES_SMOOTH: u64 = 0x3a;
#[cfg(test)]
pub(crate) const RES_RIGID: u64 = 0x3c;
/// One palette matrix's bytes, and the most the hook's buffer holds (more runs lifted).
#[cfg(test)]
pub(crate) const PALETTE_MATRIX: usize = 48;
#[cfg(test)]
pub(crate) const PALETTE_MAX: usize = 1024;
/// The integer registers the rest of the routine reads that the loops leave as they were: x19 (the object), x29 (the
/// frame), SP (the epilogue's).
#[cfg(test)]
pub(crate) const LIVE_THROUGH_X: [usize; 3] = [OBJ_X, 29, 31];

// ---- the world matrices' ----

/// The pose, the first bone's index and one past the last (32-bit, signed).
#[cfg(test)]
pub(crate) const POSE_X: usize = 0;
#[cfg(test)]
pub(crate) const FIRST_X: usize = 1;
#[cfg(test)]
pub(crate) const END_X: usize = 2;
/// The pose's world matrices' address.
#[cfg(test)]
pub(crate) const POSE_WORLD: u64 = 0x20;

// ---- the bone matrices' ----

/// The pose header, output record 0.
pub(crate) const BONES_POSE_X: usize = 0;
pub(crate) const BONES_OUT_X: usize = 1;
/// The header's record count (u16); its first word is the input records' address.
pub(crate) const BONES_COUNT: u64 = 0x0a;
/// The header's bytes through its mode byte at +0x0c, the last the routine reads (the kernel asks for these 13; the
/// routine skips the two before the count).
pub(crate) const BONES_HEADER: u64 = 0x0d;
/// An input record's bytes, and where its weight is (a float's bits).
pub(crate) const IN_RECORD: usize = 80;
pub(crate) const IN_WEIGHT: usize = 0x44;
/// A weight whose magnitude's bits lie below this is skipped (1e-5 as a float).
pub(crate) const SKIP_BELOW: u32 = 0x3727_c5ac;
/// An output record's header word (4 bytes), and the start of its scale, rows and translation (to its end).
pub(crate) const OUT_HEADER: usize = 4;
pub(crate) const OUT_BODY: usize = 0x10;
/// An output record's three matrix rows, and its translation (to its end). A computed record's rows end in `+0`
/// (each row's lane 3; bones SPEC.md 3.14 and 4); a record the two-row way stops at its zero tests keeps its old rows.
pub(crate) const OUT_ROWS: usize = 0x20;
pub(crate) const OUT_TRANSLATION: usize = 0x50;

// ---- the pose evaluator's stretches in f_801d99a0, at their sites (pose PORT.md) ----

/// One driver-list sum's site: the registers the routine keeps the modifier state, the driver list and the pass's
/// driver count in there (the count 32-bit), the register the sum is in at the way out, and what the rest of the
/// routine reads after it in registers the skipped set-up writes (each a float constant, the whole register: its other
/// lanes zero) and in registers whose low 32 bits pass through the loop unchanged.
pub(crate) struct SumSite {
    pub name: &'static str,
    pub state_x: usize,
    pub list_x: usize,
    pub count_x: usize,
    pub sum_v: usize,
    pub set: &'static [(usize, [u32; 4])],
    pub through_v: &'static [usize],
}

/// 1.0, 3.0 and the two-lane 2^-23 the set-ups load (float bits).
const ONE: u32 = 0x3f80_0000;
const THREE: u32 = 0x4040_0000;
const EPS: u32 = 0x3400_0000;

/// The four sums, in the routine's order (pose PORT.md, "The sites").
pub(crate) const SUMS: [SumSite; 4] = [
    SumSite {
        name: "animation.poseSumA",
        state_x: 19,
        list_x: 24,
        count_x: 0,
        sum_v: 14,
        set: &[(13, [ONE, 0, 0, 0]), (15, [EPS, EPS, 0, 0])],
        through_v: &[8, 11, 12],
    },
    SumSite {
        name: "animation.poseSumB",
        state_x: 19,
        list_x: 24,
        count_x: 0,
        sum_v: 14,
        set: &[(15, [THREE, 0, 0, 0])],
        through_v: &[10, 11, 12],
    },
    SumSite {
        name: "animation.poseSumC",
        state_x: 19,
        list_x: 24,
        count_x: 0,
        sum_v: 8,
        set: &[(10, [THREE, 0, 0, 0]), (15, [ONE, 0, 0, 0])],
        through_v: &[14],
    },
    SumSite {
        name: "animation.poseSumD",
        state_x: 19,
        list_x: 24,
        count_x: 0,
        sum_v: 8,
        set: &[(15, [ONE, 0, 0, 0])],
        through_v: &[11, 12, 14],
    },
];

/// One descendant scan's site: the registers the routine keeps the skeleton, the first bone (64-bit, signed) and the
/// hierarchy's id count (32-bit) in there.
pub(crate) struct ScanSite {
    pub name: &'static str,
    pub skeleton_x: usize,
    pub first_x: usize,
    pub count_x: usize,
}

/// The two scans, in the routine's order.
pub(crate) const SCANS: [ScanSite; 2] = [
    ScanSite { name: "animation.poseScanE", skeleton_x: 0, first_x: 10, count_x: 9 },
    ScanSite { name: "animation.poseScanF", skeleton_x: 8, first_x: 11, count_x: 10 },
];

/// The integer registers the rest of the routine reads after each sum's way out, all as at the site (none of them
/// written by the loop): x19, x21 to x24, the frame x29 and SP.
pub(crate) const SUM_LIVE_X: u32 = 1 << 19 | 0xf << 21 | 1 << 29 | 1 << 31;
/// The same after each scan's way out: x19, x22, x23, x28, x29, SP, with the skeleton's register and the scan's
/// caller's (x0 and x8 at the first; x8 and x9 at the second); and the low 32 bits of v14 after the first.
pub(crate) const SCAN_LIVE_X: [u32; 2] = [
    1 | 1 << 8 | 1 << 19 | 3 << 22 | 1 << 28 | 1 << 29 | 1 << 31,
    3 << 8 | 1 << 19 | 3 << 22 | 1 << 28 | 1 << 29 | 1 << 31,
];
pub(crate) const SCAN_THROUGH_V: [&[usize]; 2] = [&[14], &[]];

/// The modifier state's input cache records (count u32, array u64; records of 0x28 bytes, the first 12 of each a
/// fill's output) and its cache flag bytes (count u32, array u64; one a bone): what a sum may write.
pub(crate) const STATE_CACHE_N: u64 = 0x50;
pub(crate) const STATE_CACHE: u64 = 0x58;
pub(crate) const CACHE_RECORD: u64 = 0x28;
pub(crate) const STATE_FLAGS_N: u64 = 0x60;
pub(crate) const STATE_FLAGS: u64 = 0x68;
/// The skeleton's bone flag bytes (count u32, array u64) and its "all model transforms current" byte: what a scan
/// may write.
pub(crate) const SKEL_FLAGS_N: u64 = 0x60;
pub(crate) const SKEL_FLAGS: u64 = 0x68;
pub(crate) const SKEL_CURRENT: u64 = 0x70;
/// The most records or flag bytes check mode copies a region of (a larger one is not compared).
pub(crate) const POSE_CHECK_MAX: u64 = 8192;
