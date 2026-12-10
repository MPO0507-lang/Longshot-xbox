//! The hooks on the stand-in host, game-free: the area's byte the switch sets (and `HOS_AB` flips), what each hook
//! writes and hands back against its kernel run on the same bytes, the wired pieces' adapters (the C the lift's
//! wrappers call) against their hooks on every kind of call, the declines and their reasons, check mode's compare (its
//! entries given the routine's body, and planted faults it must catch: a byte wrong, a write dropped, a lifted routine
//! that differs), the counts' lines. The data
//! are made up (unit rotations, small boxes and points); guest memory sits at 64 GB and just below the window's top
//! (2^39), as the game's heap and stacks do, and the module's data cells at their guest addresses. The kernels'
//! exactness against the game's routines is held offline, in an Arm emulator: it needs the game.

use core::ffi::{c_int, c_void};

use game_sites::{Handler, SiteId};
use host_sys::Ctx;
use host_sys::call::CallResult;
use host_sys::fake;

use crate::ffi::{self, BODYBOX_QC};
use crate::layout::{
    BODYBOX_FN, BOX_BYTES, CONSTANTS_CELL, CONTACT_FN, EPA_BOX_X, EPA_COUNT_X, EPA_POINTS_X, EPA_TRANSFORM_X,
    EPABOX_FN, EPASETUP_FN, EPASETUP_TABLE, EPASETUP_TABLE_CELL, INITIAL_BOUND, RELXF_FN, SHAPE_TABLE_CELL, SUPPORT_FN,
    SUPPORT_GROUPING, SUPPORT_LABELS, SUPPORT_ROUND_CELL, SUPPORT_THREE_WAY, TRIANGLE_FN, TRIANGLE_UNIT, VBOX_BOX_X,
    VBOX_DESCRIPTOR_X, VBOX_FN, VBOX_TRANSFORM_X, WORLDBOX_FN,
};
use crate::stats::{self, Piece, Reason, S};
use crate::whole::{FAULT, Fault};
use crate::{Mode, test_start};

/// The heap's start (64 GB): the inputs.
const HEAP: u64 = 1 << 36;
/// Just below the window's top (2^39): the outputs and the stack.
const TOP: u64 = (1 << 39) - 0x1_0000;
/// The stack pointer at a call (the routines' frames below it).
const SP: u64 = TOP + 0x8000;
/// The first address outside the guest window (2^39), where nothing can be mapped.
const OUTSIDE: u64 = 1 << 39;

/// The module's data pages (the stand-in's image: its cells at their guest addresses).
const DATA_PAGE: u64 = 0x83eb_0000;
const CELLS_PAGE: u64 = 0x84ca_0000;
const ROUND_PAGE: u64 = 0x84cb_8000;
/// The EPA plane set-up's table cell's page.
const EPA_CELL_PAGE: u64 = 0x84cb_e000;

const CONSTANTS: u64 = HEAP + 0x600;
const TRANSFORM: u64 = HEAP + 0x200;
const SHAPE_TABLE: u64 = HEAP + 0x3000;
const ROUND: u64 = HEAP + 0xc000;

fn f32s(v: &[f32]) -> Vec<u8> {
    v.iter().flat_map(|f| f.to_le_bytes()).collect()
}

/// The memory every piece reads: the heap, the top, the module's data (made up).
fn world() {
    if host_sys::mem::range(HEAP, 1).is_none() {
        fake::map(HEAP, 0x1_0000);
        fake::map(TOP, 0x1_0000);
        fake::map(DATA_PAGE, 0x1_0000);
        fake::map(CELLS_PAGE, 0x1_0000);
        fake::map(ROUND_PAGE, 0x1000);
        fake::map(EPA_CELL_PAGE, 0x1000);
    }
    // (the game's image as the host reports it: the module's data in it, the heap and the stacks outside)
    fake::set_image_span(0x8000_0000, 0x8500_0000);
    fake::write(INITIAL_BOUND, &f32s(&[1.0e30, 1.0e30, 1.0e30, 1.0e30]));
    fake::write_u64(CONSTANTS_CELL, CONSTANTS);
    // the constants block: the bias pair, the speed caps, the padding score (+48), the margins' factors, the inline
    // extents' factors, an added speed
    fake::write(CONSTANTS + 48, &f32s(&[-1.0e30, 0.0]));
    fake::write(CONSTANTS + 80, &f32s(&[0.015625, 0.03125, 0.0, 0.0, 10.0, 10.0]));
    fake::write(CONSTANTS + 336, &f32s(&[0.125, 0.25]));
    fake::write(CONSTANTS + 512, &f32s(&[0.5, 0.5]));
    fake::write(CONSTANTS + 640, &f32s(&[0.0]));
    // a transform: unit rows, a high and a low translation
    fake::write(TRANSFORM, &f32s(&[1.0, 0.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 0.0, 1.0, 0.0]));
    fake::write(TRANSFORM + 48, &f32s(&[10.0, 20.0, 30.0, 0.0, 0.5, 0.25, 0.125, 0.0]));
    // the support point's tables
    fake::write(SUPPORT_GROUPING, &[1, 2, 3, 4]);
    fake::write(SUPPORT_LABELS, &[0, 0, 0, 0, 1, 0, 0, 0, 2, 0, 0, 0, 3, 0, 0, 0]);
    fake::write(SUPPORT_THREE_WAY, &[0, 0, 1, 1, 2, 2, 2, 2]);
    fake::write_u64(SUPPORT_ROUND_CELL, ROUND);
    fake::write(
        ROUND + 64,
        &[4, 0, 0, 0, 4, 0, 0, 0, 4, 0, 0, 0, 4, 0, 0, 0, 0, 0, 0, 0, 1, 0, 0, 0, 2, 0, 0, 0, 3, 0, 0, 0],
    );
    fake::write(TRIANGLE_UNIT, &f32s(&[1.0, 1.0]));
    fake::write_u64(SHAPE_TABLE_CELL, SHAPE_TABLE);
    // the EPA plane set-up's constants: the single-precision plane's scale and factor, the second table (in the image's
    // data) with the double-precision plane's scale
    fake::write(EPASETUP_TABLE + 0x60, &f32s(&[1.0, 0.0]));
    fake::write(EPASETUP_TABLE + 0xd0, &f32s(&[1.0, 0.0, 0.0, 0.0]));
    fake::write_u64(EPASETUP_TABLE_CELL, EPA_TABLE2);
    fake::write(EPA_TABLE2 + 0x60, &f32s(&[1.0, 0.0, 0.0, 0.0]));
    // (the build's ExeFS patches: none)
    host_sys::info::set_exefs_writes(Some(Vec::new()));
}

/// A call's context: the stack pointer, made-up callee-saved registers.
fn ctx() -> Ctx {
    let mut c = Ctx::zeroed();
    c.x[31] = SP;
    for r in 19..30 {
        c.x[r] = 0x1900 + r as u64;
    }
    for r in 8..16 {
        c.vreg[r] = [0x0808_0000 + r as u64, 0xdead_0000 + r as u64];
    }
    c
}

/// The site's hook run on `c`, behind a site's callback (a wired piece's is its adapter's reference).
///
/// No piece has a flag and a slot (the wired rows are native, the unwired ones absent), and a hook uses only the raw
/// context: any site's id stands in.
fn run(site: &str, c: &mut Ctx) -> i32 {
    let f = crate::WIRED
        .iter()
        .find(|(s, _)| *s == site)
        .map(|&(_, f)| f)
        .or_else(|| crate::UNWIRED.iter().find(|(s, _, _)| *s == site).map(|&(_, f, _)| f))
        .unwrap_or_else(|| panic!("{site}: no hook"));
    Handler::Fn(f).run_for_test(SiteId::all().next().expect("a site"), c)
}

#[allow(non_snake_case)]
unsafe extern "C" {
    /// The wired pieces' adapters as `kernels/physics_native.c` is built over the stand-in host.
    fn fake_native_physics_vertexBox(c: *mut Ctx, body: crate::whole::Body);
    fn fake_native_physics_epaBox(c: *mut Ctx, body: crate::whole::Body);
    fn fake_native_physics_epaSetup(c: *mut Ctx, body: crate::whole::Body);
    /// The values that file takes from `layout.rs`, in its order.
    static fake_physics_native_layout: [u64; 9];
    static fake_physics_native_epasetup_layout: [u64; 20];
}

/// A wired site's adapter, as the lift's wrapper jumps to it.
fn adapter(site: &str) -> unsafe extern "C" fn(*mut Ctx, crate::whole::Body) {
    match site {
        "physics.vertexBox" => fake_native_physics_vertexBox,
        "physics.epaBox" => fake_native_physics_epaBox,
        "physics.epaSetup" => fake_native_physics_epaSetup,
        _ => panic!("{site}: not wired"),
    }
}

thread_local! {
    /// Whether the body an adapter was given ran (it declined).
    static DECLINED: core::cell::Cell<bool> = const { core::cell::Cell::new(false) };
}

/// The body an adapter is given in these tests: it notes that it ran and does nothing (the hooks' declines run
/// nothing either), so a decline leaves the call as it found it.
unsafe extern "C" fn noted_body(_: *mut Ctx) {
    DECLINED.set(true);
}

/// A wired site's adapter run on `c`: 1 done, 0 declined (its body run).
fn run_adapter(site: &str, c: &mut Ctx) -> i32 {
    DECLINED.set(false);
    // SAFETY: the stand-in's memory, as the made-up call set it up.
    unsafe { adapter(site)(c, noted_body) };
    i32::from(!DECLINED.get())
}

/// A resolver for the tests' own kernel calls: the stand-in's range check.
extern "C" fn resolve(a: u64, n: u64) -> *mut c_void {
    host_sys::mem::range(a, n).map_or(core::ptr::null_mut(), |p| p.as_ptr().cast())
}

// ---- the pieces' calls, made up ----

const BOX: u64 = TOP + 0x100;

fn vbox_call() -> Ctx {
    world();
    let desc = HEAP + 0x100;
    fake::write(desc, &[16, 0, 0, 0, 2, 0, 0, 0]);
    fake::write(desc + 16, &f32s(&[1.0, 2.0, 3.0, -1.0, 0.5, 2.0]));
    fake::write(BOX, &[0xaa; 32]);
    let mut c = ctx();
    (c.x[0], c.x[1], c.x[2]) = (desc, TRANSFORM, BOX);
    c
}

fn vbox_kernel(c: &Ctx) -> c_int {
    let init: [u32; 4] = core::array::from_fn(|i| {
        f32::to_bits(f32::from_le_bytes(fake::read(INITIAL_BOUND + 4 * i as u64, 4).try_into().unwrap()))
    });
    let call = ffi::VBoxCall {
        descriptor: c.x[0],
        transform: c.x[1],
        box_: c.x[2],
        initial: init,
        flush_to_zero: 0,
        status_already_set: 0x9f,
        range: resolve,
    };
    let mut raised = 0;
    // SAFETY: the stand-in's resolver.
    unsafe { ffi::physics_vbox(&call, &mut raised) }
}

const SHAPE: u64 = HEAP + 0x400;

fn worldbox_call() -> Ctx {
    world();
    fake::write(SHAPE + 104, &f32s(&[0.0625]));
    fake::write(
        SHAPE + 128,
        &f32s(&[1.0, 0.0, 0.0, 0.5, 0.0, 1.0, 0.0, 0.75, 0.0, 0.0, 1.0, 1.25, 0.25, -0.5, 1.0, 0.0]),
    );
    fake::write(BOX, &[0xaa; 32]);
    let mut c = ctx();
    (c.x[0], c.x[1], c.x[2]) = (SHAPE, TRANSFORM, BOX);
    c
}

fn worldbox_kernel(c: &Ctx) -> c_int {
    let call = ffi::WorldBoxCall {
        shape: c.x[0],
        transform: c.x[1],
        box_: c.x[2],
        constants: CONSTANTS,
        stack_top: c.x[31],
        flush_to_zero: 0,
        status_already_set: 0x9f,
        range: resolve,
        writable: resolve,
    };
    let mut raised = 0;
    // SAFETY: the stand-in's resolver.
    unsafe { ffi::physics_worldbox(&call, &mut raised) }
}

fn epabox_call() -> Ctx {
    world();
    let points = HEAP + 0x800;
    fake::write(points, &f32s(&[1.0, 2.0, 3.0, -1.0, 0.5, 2.0, 0.25, -4.0, 1.5]));
    fake::write(BOX, &[0xaa; 32]);
    let mut c = ctx();
    (c.x[0], c.x[1], c.x[2], c.x[3]) = (points, 3, TRANSFORM, BOX);
    c
}

fn epabox_kernel(c: &Ctx) -> c_int {
    let init: [u32; 4] =
        core::array::from_fn(|i| u32::from_le_bytes(fake::read(INITIAL_BOUND + 4 * i as u64, 4).try_into().unwrap()));
    let call = ffi::EpaBoxCall {
        points: c.x[0],
        transform: c.x[2],
        box_: c.x[3],
        count: c.x[1] as i32,
        initial: init,
        flush_to_zero: 0,
        status_already_set: 0x9f,
        range: resolve,
    };
    let mut raised = 0;
    // SAFETY: the stand-in's resolver.
    unsafe { ffi::physics_epabox(&call, &mut raised) }
}

const PLACEMENT: u64 = TOP + 0x200;

fn relxf_call() -> Ctx {
    world();
    let subject = HEAP + 0x900;
    fake::write(subject, &f32s(&[0.0, 1.0, 0.0, 0.0, -1.0, 0.0, 0.0, 0.0, 0.0, 0.0, 1.0, 0.0]));
    fake::write(subject + 48, &f32s(&[12.0, 18.0, 33.0, 0.0, 0.75, -0.25, 0.5]));
    fake::write(PLACEMENT, &[0xaa; 80]);
    let mut c = ctx();
    (c.x[0], c.x[1], c.x[2]) = (PLACEMENT, TRANSFORM, subject);
    c
}

fn relxf_kernel(c: &Ctx) -> c_int {
    let call = ffi::RelXfCall {
        result: c.x[0],
        reference: c.x[1],
        subject: c.x[2],
        flush_to_zero: 0,
        status_already_set: 0x9f,
        range: resolve,
    };
    let mut raised = 0;
    // SAFETY: the stand-in's resolver.
    unsafe { ffi::physics_relxf(&call, &mut raised) }
}

const POINT: u64 = TOP + 0x300;

fn support_call() -> Ctx {
    world();
    let desc = HEAP + 0xa00;
    fake::write(desc, &[16, 0, 0, 0, 6, 0, 0, 0]);
    fake::write(
        desc + 16,
        &f32s(&[1.0, 2.0, 3.0, -1.0, 0.5, 2.0, 0.25, -4.0, 1.5, 2.0, 2.0, 2.0, -3.0, 1.0, 0.5, 0.5, 0.5, 4.0]),
    );
    let dir = HEAP + 0xb00;
    fake::write(dir, &f32s(&[0.5, 1.0, -0.25, 0.0]));
    fake::write(POINT, &[0xaa; 16]);
    let mut c = ctx();
    (c.x[0], c.x[1], c.x[2]) = (desc, dir, POINT);
    c
}

fn support_kernel(c: &Ctx) -> c_int {
    let labels = fake::read(SUPPORT_LABELS, 16);
    let three = fake::read(SUPPORT_THREE_WAY, 8);
    let call = ffi::SupportCall {
        descriptor: c.x[0],
        direction: c.x[1],
        result: c.x[2],
        tables: ffi::SupportTables {
            padding_block: CONSTANTS,
            round_block: ROUND,
            first_label: core::array::from_fn(|i| u32::from_le_bytes(labels[4 * i..4 * i + 4].try_into().unwrap())),
            three_way: core::array::from_fn(|i| three[i] as i8),
            grouping_verified: 1,
        },
        flush_to_zero: 0,
        status_already_set: 0x9f,
        range: resolve,
    };
    let mut raised = 0;
    // SAFETY: the stand-in's resolver.
    unsafe { ffi::physics_support(&call, &mut raised) }
}

const WORK: u64 = HEAP + 0x1000;
const TRI: u64 = HEAP + 0x2000;
// (the arrays within a signed 32-bit displacement of the shape)
const VERTS: u64 = HEAP + 0x2400;
const PLANES: u64 = HEAP + 0x2500;
const MARKS: u64 = HEAP + 0x2600;

fn triangle_call() -> Ctx {
    world();
    fake::write(WORK + 2384, &f32s(&[0.0, 0.0, 0.0, 2.0, 0.0, 0.0, 0.0, 3.0, 0.0, 9.0, 9.0, 9.0]));
    fake::write_u64(WORK + 2432, 0x1234_5678_9abc_def0);
    fake::write_u32(WORK + 2440, 0x0bad_f00d);
    fake::write(WORK + 2444, &[0x00, 0x00]);
    let disp = |field: u64, to: u64| fake::write_u32(field, (to.wrapping_sub(field)) as u32);
    disp(TRI + 56, VERTS);
    disp(TRI + 64, PLANES);
    disp(TRI + 80, MARKS);
    let mut c = ctx();
    (c.x[0], c.x[1]) = (WORK, TRI);
    c
}

fn triangle_kernel(c: &Ctx) -> c_int {
    let call = ffi::TriangleCall {
        work: c.x[0],
        shape: c.x[1],
        unit: TRIANGLE_UNIT,
        flush_to_zero: 0,
        status_already_set: 0x9f,
        range: resolve,
        writable: resolve,
    };
    let mut raised = 0;
    // SAFETY: the stand-in's resolver.
    unsafe { ffi::physics_triangle(&call, &mut raised) }
}

const BODY: u64 = HEAP + 0x4000;
const MOTION: u64 = HEAP + 0x4100;
const RECORD: u64 = HEAP + 0x4200;
const GIVEN: u64 = HEAP + 0x4300;
const STATE: u64 = HEAP + 0x4400;
const THREAD: u64 = HEAP + 0x5000;
const BLOCK: u64 = TOP + 0x1000;

/// A still body with an inline box, its stored box empty (so the first stream gets a record), at `time_scale`.
fn bodybox_call(time_scale: f32) -> Ctx {
    world();
    fake::write(BODY, &f32s(&[1.0, 0.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 0.0, 1.0, 0.0, 10.0, 20.0, 30.0, 0.5]));
    fake::write(BODY + 64, &f32s(&[0.0, 0.0, 0.0]));
    fake::write_u32(BODY + 88, 77);
    fake::write(BODY + 92, &[0, 0]);
    fake::write(BODY + 140, &[1 << 3]);
    fake::write(BODY + 154, &[0x80, 0x3f, 0, 2, 3, 4]); // (the scale 1.0, its upper half)
    fake::write(BODY + 160, &f32s(&[0.0, 0.0, 0.0, 1.0]));
    fake::write_u64(BODY + 176, 0x5151_5151_5151_5151);
    fake::write(MOTION + 48, &f32s(&[1.0, 1.0]));
    fake::write(MOTION + 64, &f32s(&[time_scale, time_scale, 0.0, 0.0, 0.0]));
    fake::write(MOTION + 96, &f32s(&[1.0, 1.0, 1.0, 1.0]));
    fake::write(MOTION + 120, &f32s(&[1.0, 1.0]));
    fake::write(RECORD + 76, &f32s(&[0.0625]));
    fake::write(GIVEN, &f32s(&[-1000.0, -1000.0, -1000.0, 0.0, 1000.0, 1000.0, 1000.0, 0.0]));
    fake::write(STATE, &f32s(&[0.0, 0.0, 0.0, 1.0]));
    // the thread's context: the first stream's block; the second stream's index minus one
    fake::write_u64(THREAD + 1568, BLOCK);
    fake::write_u64(THREAD + 1888, THREAD + 0x800);
    fake::write(THREAD + 0x800 + 677, &[0xff]);
    fake::write_u64(THREAD + 1896, THREAD + 0x900);
    fake::write_u32(BLOCK, 0x0002_0020);
    let mut c = ctx();
    (c.x[0], c.x[1], c.x[2], c.x[3], c.x[4], c.x[5]) = (THREAD, MOTION, RECORD, GIVEN, BODY, STATE);
    c
}

fn bodybox_kernel(c: &Ctx) -> (c_int, u32) {
    let init: [u32; 3] =
        core::array::from_fn(|i| u32::from_le_bytes(fake::read(INITIAL_BOUND + 4 * i as u64, 4).try_into().unwrap()));
    let call = ffi::BodyBoxCall {
        context: c.x[0],
        motion: c.x[1],
        record: c.x[2],
        previous: c.x[3],
        body: c.x[4],
        state: c.x[5],
        constants: CONSTANTS,
        vertex_initial: init,
        shape_box: ffi::SHAPE_OTHER,
        flush_to_zero: 0,
        status_already_set: 0x9f,
        range: resolve,
    };
    let mut raised = 0;
    // SAFETY: the stand-in's resolver.
    let r = unsafe { ffi::physics_bodybox(&call, &mut raised) };
    (r, raised)
}

const STEP: u64 = HEAP + 0x6000;
const MANIFOLD: u64 = HEAP + 0x6200;
const PAIR: u64 = HEAP + 0x6400;
const MASSES: u64 = HEAP + 0x6600;
const CACHE: u64 = HEAP + 0x6700;
const BODIES: u64 = HEAP + 0x6800;
const WORLD_OBJ: u64 = HEAP + 0x7000;
const SOLVER_RECORD: u64 = TOP + 0x2000;

/// One moving body's contact of one point, no friction, no extras.
fn contact_call() -> Ctx {
    world();
    fake::write(STEP + 0x10, &f32s(&[1.0, 1.0]));
    fake::write(STEP + 0x58, &f32s(&[0.5, 0.0, 0.25, 0.25, 0.0, 0.0, 0.125, 0.125]));
    fake::write(STEP + 0x80, &f32s(&[0.75, 0.0, 0.5, 0.25]));
    fake::write(STEP + 0xe0, &f32s(&[0.25, 0.25, 0.5, 0.5]));
    fake::write(MANIFOLD + 0x30, &f32s(&[0.0625, 0.0, 0.0, 0.0]));
    for (i, d) in [1.0f64, 2.0, 3.0].iter().enumerate() {
        fake::write(MANIFOLD + 0x40 + 8 * i as u64, &d.to_le_bytes());
    }
    fake::write_u32(MANIFOLD + 0x58, 1);
    fake::write(MANIFOLD + 0x60, &f32s(&[0.0, 1.0, 0.0, 0.0]));
    for (i, d) in [1.5f64, 2.5, 3.5, 0.5, 1.5, 2.5].iter().enumerate() {
        fake::write(PAIR + 0x10 + 8 * i as u64, &d.to_le_bytes());
    }
    fake::write(PAIR + 0x40, &f32s(&[0.25, 0.5, 0.75, 0.0, 0.25, 0.5, 0.75, 0.0]));
    fake::write(PAIR + 0x60, &f32s(&[1.0, 0.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 0.0, 1.0, 0.0]));
    fake::write(PAIR + 0x90, &f32s(&[1.0, 0.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 0.0, 1.0, 0.0]));
    fake::write(PAIR + 0xc0, &f32s(&[1.0, 1.0, 0.0625, 0.0625, 1.0, 0.0, 0.5]));
    fake::write_u64(PAIR + 0xf8, WORLD_OBJ);
    fake::write(MASSES, &f32s(&[1.0, 1.0, 1.0, 1.0, 1.0, 1.0, 1.0, 1.0]));
    fake::write_u64(MASSES + 0x20, CACHE);
    fake::write(CACHE + 0x10, &f32s(&[0.0; 12]));
    // the bodies' pointer pairs: each body and its motion
    for b in 0..2u64 {
        let (pp, body, motion) = (BODIES + 0x10 * b, BODIES + 0x100 + 0x100 * b, BODIES + 0x400 + 0x100 * b);
        fake::write_u64(pp, body);
        fake::write_u64(pp + 8, motion);
        fake::write_u32(body + 0x58, 5 + b as u32);
        fake::write(motion + 0x28, &f32s(&[0.125, 0.25, 0.5, 0.25, 0.5, 0.75]));
        fake::write(motion + 0x48, &f32s(&[1.0, 1.0, 1.0, 1.0]));
        fake::write_u32(motion + 0x58, 9 + b as u32);
    }
    // the stack arguments: the four bytes, the record's size, the record's address
    fake::write(SP, &[0u8; 0x30]);
    fake::write_u32(SP + 0x20, 0x60);
    fake::write_u64(SP + 0x28, SOLVER_RECORD);
    fake::write(SOLVER_RECORD, &[0xaa; 0x60]);
    let mut c = ctx();
    (c.x[0], c.x[1], c.x[2], c.x[3], c.x[4], c.x[5], c.x[6], c.x[7]) =
        (1, STEP, MANIFOLD, PAIR, MASSES, 2, BODIES, BODIES + 0x10);
    c.vreg[0] = [u64::from(0.5f32.to_bits()), 0];
    c
}

fn contact_kernel(c: &Ctx) -> (c_int, c_int) {
    let call = ffi::ContactCall {
        step: c.x[1],
        manifold: c.x[2],
        pair: c.x[3],
        masses: c.x[4],
        body_a: c.x[6],
        body_b: c.x[7],
        out: SOLVER_RECORD,
        stack: c.x[31],
        one_body: 1,
        solver_bits: 2,
        impulse_sum: 0.5f32.to_bits(),
        record_flag: 0,
        extras: 0,
        friction: 0,
        flag_12: 0,
        block_size: 0x60,
        fz: 0,
        range: resolve,
        store: resolve,
    };
    // SAFETY: zero bytes are a valid answer.
    let mut o: Box<ffi::ContactOut> = unsafe { Box::new_zeroed().assume_init() };
    let mut why = 0;
    // SAFETY: the stand-in's resolver; the kernel writes only `o` and `why`.
    let r = unsafe { ffi::physics_contact(&call, &raw mut *o, &mut why) };
    if r == 1 {
        for s in &o.store[..o.nstores as usize] {
            fake::write(s.at, &o.bytes[s.off as usize..(s.off + s.len) as usize]);
        }
    }
    (r, why)
}

// ---- the EPA plane set-up: a state whose horizon has three edges, its fields at the kit's offsets (SPEC.md 1) ----

/// The solver state (just below the window's top, above the stack pointer); its span; the second constant table.
const EPA_STATE: u64 = TOP + 0x9000;
const EPA_SPAN: u64 = EPA_STATE + 0x68;
const EPA_SPAN_BYTES: usize = 0x4d80;
const EPA_TABLE2: u64 = DATA_PAGE + 0x4000;

/// The state's fields.
const EPA_T: u64 = 0x68;
const EPA_VERTICES: u64 = 0x8d0;
const EPA_NEXT: u64 = 0x4be4;

/// Every span byte 0xaa, then a call that takes two fresh slots (spare 1, horizon 3, mark 10, the spare list 5 then
/// 10): new faces 10, 11 and 5 on horizon entries 80, 85 and 90 (faces 20 to 22), the new vertex 7 over the unit axes'
/// three points. With the threshold `t`, face 10 (squared normal 3) takes the double-precision plane when `t` is 3 or
/// more; faces 11 and 5 (9) when it is 9 or more.
fn epasetup_at(t: f32) -> Ctx {
    world();
    let s = EPA_STATE;
    fake::write(EPA_SPAN, &[0xaa; EPA_SPAN_BYTES]);
    fake::write(s + EPA_T, &f32s(&[t, 0.0]));
    fake::write(s + 0x90, &f32s(&[0.5, 0.25, 0.125, 0.0]));
    fake::write(s + 0xa0, &f32s(&[1024.0; 4]));
    fake::write(s + 0xb0, &f32s(&[1.0e-3]));
    fake::write_u32(s + 0xc0, 8);
    for (v, xyz) in [(1, [1.0, 0.0, 0.0]), (2, [0.0, 1.0, 0.0]), (3, [-2.0, 0.0, 0.0]), (7, [0.0, 0.0, 1.0])] {
        fake::write(s + EPA_VERTICES + 16 * v, &f32s(&[xyz[0], xyz[1], xyz[2], 0.0]));
    }
    // the horizon: entry 80 (vertex 1, the next entry's vertex 2), 85 (2, then 3), 90 (3, then 1)
    fake::write_u32(s + 0xcd0, 80);
    fake::write(s + 0xcd4 + 2, &85i16.to_le_bytes());
    fake::write(s + 0xcd4 + 4, &90i16.to_le_bytes());
    for (e, v) in [(80, 1), (81, 2), (85, 2), (86, 3), (90, 3), (88, 1)] {
        fake::write(s + 0xd60 + 4 * e + 2, &[v]);
    }
    fake::write_u32(s + 0xd54, 3);
    fake::write_u32(s + 0xd58, 10);
    fake::write_u32(s + 0x4be0, 5);
    fake::write_u32(s + EPA_NEXT + 4 * 5, 10);
    fake::write_u32(s + 0x4de4, 1);
    let mut c = ctx();
    c.x[0] = s;
    c
}

fn epasetup_call() -> Ctx {
    epasetup_at(5.0)
}

/// The kernel on the call, and when done its stores made as the kit's interface lists them, in its order.
fn epasetup_kernel(c: &Ctx) -> c_int {
    let call = ffi::EpaSetupCall {
        state: c.x[0],
        table: EPASETUP_TABLE,
        table_cell: EPASETUP_TABLE_CELL,
        flush_to_zero: 0,
        status_already_set: 0x9f,
        view: resolve,
        image: resolve,
    };
    // SAFETY: integers only: zero bytes are a valid value.
    let mut o: Box<ffi::EpaSetupOut> = unsafe { Box::new_zeroed().assume_init() };
    let mut raised = 0;
    // SAFETY: the stand-in's resolver; the kernel writes only `o` and `raised`.
    let r = unsafe { ffi::physics_epasetup(&call, &raw mut *o, &mut raised) };
    if r != 1 {
        return r;
    }
    let s = c.x[0];
    let w = |at: u64, v: u32| fake::write_u32(s + at, v);
    if o.took_fresh != 0 {
        let j = o.fresh_index as u64;
        w(EPA_NEXT + 4 * j, j as u32 + 1);
        w(EPA_NEXT + 4 * (j + 1), j as u32 + 2);
        w(0xd58, o.mark as u32);
        w(0x4de4, o.spare as u32);
    }
    for &h in &o.retired_face[..o.retired as usize] {
        fake::write(s + 0x1d60 + 16 * h as u64, &[0; 16]);
        w(0x2760 + 4 * h as u64, 0xff7f_ffee);
    }
    if o.retired != 0 {
        w(0x4de4, o.spare as u32);
        w(0x4be0, o.head as u32);
    }
    w(EPA_NEXT + 4 * o.closing_index as u64, o.closing_value as u32);
    for f in &o.face[..o.faces as usize] {
        let i = f.face as u64;
        for k in 0..3 {
            fake::write(s + 0xd60 + 16 * i + 4 * k as u64, &f.link[k].to_le_bytes());
            fake::write(s + 0xd60 + 16 * i + 4 * k as u64 + 2, &[f.vertex[k]]);
        }
        fake::write(s + 0xd60 + 4 * f.edge as u64, &f.edge_link.to_le_bytes());
        let words = |v: &[u32]| v.iter().flat_map(|x| x.to_le_bytes()).collect::<Vec<u8>>();
        fake::write(s + 0x1560 + 16 * i, &words(&f.anchor));
        fake::write(s + 0x1d60 + 16 * i, &words(&f.normal));
        fake::write(s + 0x2b60 + i, &[f.path]);
        w(0x2560 + 4 * i, f.inverse_length);
        w(0x2960 + 4 * i, f.tolerance);
        w(0x2760 + 4 * i, f.distance);
        if f.path != 0 {
            let doubles = |v: &[u64]| v.iter().flat_map(|x| x.to_le_bytes()).collect::<Vec<u8>>();
            fake::write(s + 0x2be0 + 32 * i, &doubles(&f.snapped));
            fake::write(s + 0x3be0 + 32 * i, &doubles(&f.residual));
        }
    }
    r
}

// ---- the regions each call may write (for the comparisons here) ----

fn regions_of(site: &str) -> Vec<(u64, usize)> {
    match site {
        "physics.vertexBox" | "physics.worldBox" | "physics.epaBox" => vec![(BOX, 32)],
        "physics.relXf" => vec![(PLACEMENT, 80)],
        "physics.support" => vec![(POINT, 16)],
        "physics.triangle" => vec![(TRI + 26, 82), (VERTS, 48), (PLANES, 64), (MARKS + 3, 5)],
        "physics.bodyBox" => vec![(BODY, 192), (BLOCK, 4), (BLOCK + 32 + 0x20, 32)],
        "physics.contact" => vec![(SOLVER_RECORD, 0x60), (CACHE + 0x10, 0x20)],
        "physics.epaSetup" => vec![(EPA_SPAN, EPA_SPAN_BYTES)],
        _ => unreachable!(),
    }
}

fn snapshot(r: &[(u64, usize)]) -> Vec<Vec<u8>> {
    r.iter().map(|&(a, n)| fake::read(a, n)).collect()
}

fn restore(r: &[(u64, usize)], b: &[Vec<u8>]) {
    for (&(a, _), b) in r.iter().zip(b) {
        fake::write(a, b);
    }
}

/// The site's call made by `make`, its kernel run directly on it (`kernel`: 1 done): the bytes it leaves, then the
/// memory as it was.
fn kernel_bytes(site: &str, c: &Ctx, kernel: impl Fn(&Ctx) -> c_int) -> Vec<Vec<u8>> {
    let r = regions_of(site);
    let before = snapshot(&r);
    assert_eq!(kernel(c), 1, "{site}: the kernel declines the made-up call");
    let after = snapshot(&r);
    restore(&r, &before);
    assert_ne!(before, after, "{site}: the kernel wrote nothing");
    after
}

/// Each piece's site, call and kernel.
type Case = (&'static str, Piece, fn() -> Ctx, fn(&Ctx) -> c_int);

const CASES: [Case; 9] = [
    ("physics.vertexBox", Piece::VertexBox, vbox_call, vbox_kernel),
    ("physics.worldBox", Piece::WorldBox, worldbox_call, worldbox_kernel),
    ("physics.bodyBox", Piece::BodyBox, || bodybox_call(100.0), |c| bodybox_kernel(c).0),
    ("physics.contact", Piece::Contact, contact_call, |c| contact_kernel(c).0),
    ("physics.epaBox", Piece::EpaBox, epabox_call, epabox_kernel),
    ("physics.support", Piece::Support, support_call, support_kernel),
    ("physics.relXf", Piece::RelXf, relxf_call, relxf_kernel),
    ("physics.triangle", Piece::Triangle, triangle_call, triangle_kernel),
    ("physics.epaSetup", Piece::EpaSetup, epasetup_call, epasetup_kernel),
];

/// The registers a hook may change: x0 (the triangle's result) and FPSR (QC); the rest as given.
fn same_but_result(site: &str, a: &Ctx, b: &Ctx) {
    for r in 1..32 {
        assert_eq!(a.x[r], b.x[r], "{site}: x{r} changed");
    }
    assert_eq!(a.vreg, b.vreg, "{site}: a vector register changed");
    assert_eq!((a.n, a.z, a.c, a.v, a.fpcr), (b.n, b.z, b.c, b.v, b.fpcr), "{site}: flags or FPCR changed");
}

#[test]
fn the_switch_sets_the_areas_byte_and_hos_ab_flips_it_on_the_plain_path() {
    use core::sync::atomic::Ordering::Relaxed;
    for (m, byte) in [(Mode::Off, 0), (Mode::On, 1), (Mode::Check, 2)] {
        let _g = test_start(m);
        crate::start();
        assert_eq!(crate::hos_native_physics.load(Relaxed), byte, "{m:?}");
        // (HOS_AB=HOS_NATIVE_PHYSICS=0: its side 1 turns the plain path off; check mode is not measured)
        fake::set_ab("HOS_NATIVE_PHYSICS", Some(0));
        assert_eq!(crate::hos_native_physics.load(Relaxed), if m == Mode::On { 0 } else { byte }, "{m:?}");
        fake::set_ab("HOS_NATIVE_PHYSICS", None);
        assert_eq!(crate::hos_native_physics.load(Relaxed), byte, "{m:?}");
    }
    let names: Vec<&str> = crate::WIRED.iter().map(|(s, _)| *s).collect();
    assert_eq!(names, ["physics.vertexBox", "physics.epaBox", "physics.epaSetup"]);
    for &(n, _, _) in crate::UNWIRED {
        assert!(SiteId::by_name(n).is_none(), "{n}: an unwired site still costs a flag check");
    }
    for n in names {
        assert!(SiteId::by_name(n).is_none(), "{n}: a native row has no flag and no slot");
    }
}

fn epabox_with_no_points_writes_only_the_initial_box(count: i32) {
    let _g = test_start(Mode::On);
    let mut c = epabox_call();
    let page_end = HEAP + 0x1_0000;
    let points = page_end - 12;
    let point = f32s(&[1.0, 2.0, 3.0]);
    fake::write(points, &point);
    // The fake host represents a decommitted page by leaving it unmapped.
    assert!(host_sys::mem::range(page_end, 1).is_none());
    c.x[0] = page_end;
    c.x[1] = u64::from(count as u32);
    c.x[2] = page_end;
    let given = c.clone_regs();
    assert_eq!(run("physics.epaBox", &mut c), 1);
    let lower = 1.0e30_f32;
    assert_eq!(fake::read(BOX, 32), f32s(&[lower, lower, lower, lower, -lower, -lower, -lower, -lower]));
    assert_eq!(fake::read(points, 12), point);
    assert_eq!(fake::marks(), [(BOX, 32)]);
    same_but_result("physics.epaBox", &given, &c);
    assert_eq!((c.x[0], c.fpsr), (given.x[0], given.fpsr));
}

#[test]
fn epabox_zero_count_leaves_the_page_after_the_points_untouched() {
    epabox_with_no_points_writes_only_the_initial_box(0);
}

#[test]
fn epabox_negative_count_leaves_the_page_after_the_points_untouched() {
    epabox_with_no_points_writes_only_the_initial_box(-1);
}

#[test]
fn each_hook_writes_its_kernels_bytes_and_hands_back_only_its_result() {
    for (site, piece, make, kernel) in CASES {
        let _g = test_start(Mode::On);
        let mut c = make();
        let want = kernel_bytes(site, &c, kernel);
        let given = c.clone_regs();
        assert_eq!(run(site, &mut c), 1, "{site}: declined");
        assert_eq!(snapshot(&regions_of(site)), want, "{site}: the bytes differ from its kernel's");
        same_but_result(site, &given, &c);
        let x0 = if site == "physics.triangle" { TRI } else { given.x[0] };
        assert_eq!(c.x[0], x0, "{site}: x0");
        assert_eq!(c.fpsr, given.fpsr, "{site}: FPSR");
        // (the marks: the first region's whole, every one inside a region the call wrote, none elsewhere)
        let marks = fake::marks();
        let r = regions_of(site);
        let (a, n) = r[0];
        // (the contact set-up's record is marked store by store: two of its bytes are never written)
        let covered = |at: u64| marks.iter().any(|&(m, l)| m <= at && at < m + l);
        let unwritten = |i: u64| match site {
            "physics.contact" => i == 0x36 || i == 0x37,
            // (the shape's span: the four fields the call writes, the rest never)
            "physics.triangle" => ![(0, 2), (22, 8), (34, 4), (78, 4)].iter().any(|&(o, l)| o <= i && i < o + l),
            // (the state's span, marked page by page where the call stored: its own test)
            "physics.epaSetup" => true,
            _ => false,
        };
        assert!((0..n as u64).all(|i| unwritten(i) || covered(a + i)), "{site}: {a:#x} not marked whole");
        for &(m, l) in &marks {
            assert!(r.iter().any(|&(a, n)| a <= m && m + l <= a + n as u64), "{site}: {m:#x}+{l} marked, not written");
        }
        stats::commit();
        assert_eq!((stats::total(piece, S::Calls), stats::total(piece, S::Native)), (1, 1), "{site}");
    }
}

/// `Ctx` is not `Clone`: the registers a hook could change, copied.
trait CloneRegs {
    fn clone_regs(&self) -> Ctx;
}

impl CloneRegs for Ctx {
    fn clone_regs(&self) -> Ctx {
        let mut c = Ctx::zeroed();
        c.x = self.x;
        c.vreg = self.vreg;
        (c.n, c.z, c.c, c.v, c.fpcr, c.fpsr) = (self.n, self.z, self.c, self.v, self.fpcr, self.fpsr);
        c
    }
}

#[test]
fn each_hook_declines_an_input_outside_the_window_and_writes_nothing() {
    // (the call's first input argument moved to 2^39, where nothing can be mapped)
    let input = |site: &str| match site {
        "physics.vertexBox" | "physics.worldBox" | "physics.epaBox" | "physics.support" | "physics.triangle"
        | "physics.epaSetup" => 0,
        "physics.relXf" => 1,
        "physics.bodyBox" => 1,
        "physics.contact" => 1,
        _ => unreachable!(),
    };
    for (site, piece, make, _) in CASES {
        let _g = test_start(Mode::On);
        let mut c = make();
        c.x[input(site)] = OUTSIDE;
        let r = regions_of(site);
        let before = snapshot(&r);
        let given = c.clone_regs();
        assert_eq!(run(site, &mut c), 0, "{site}: answered");
        assert_eq!(snapshot(&r), before, "{site}: a declined call wrote");
        same_but_result(site, &given, &c);
        assert_eq!(c.x[0], given.x[0]);
        stats::commit();
        assert_eq!(stats::total(piece, S::Lifted), 1, "{site}");
        let range = match piece {
            Piece::Contact => 1,
            _ => 1,
        };
        assert_eq!(stats::total_why(piece, Reason::Kernel(range)), 1, "{site}: not the kernel's range reason");
    }
}

#[test]
fn an_output_in_the_games_image_is_declined_before_any_store() {
    let _g = test_start(Mode::On);
    let mut c = vbox_call();
    let in_image = DATA_PAGE + 0x8000;
    fake::write(in_image, &[0x55; 32]);
    c.x[2] = in_image;
    assert_eq!(run("physics.vertexBox", &mut c), 0);
    assert_eq!(fake::read(in_image, 32), vec![0x55; 32]);
    stats::commit();
    assert_eq!(stats::total_why(Piece::VertexBox, Reason::Output), 1);
}

#[test]
fn the_float_mode_gate_runs_the_lifted_code() {
    let _g = test_start(Mode::On);
    let mut c = relxf_call();
    c.fpcr = 1 << 25; // (default NaN)
    assert_eq!(run("physics.relXf", &mut c), 0);
    c.fpcr = 0;
    assert_eq!(run("physics.relXf", &mut c), 1);
    stats::commit();
    assert_eq!(stats::total_why(Piece::RelXf, Reason::Gate), 1);
    assert_eq!(stats::total(Piece::RelXf, S::Native), 1);
}

#[test]
fn flush_to_zero_is_the_guests() {
    let _g = test_start(Mode::On);
    let mut c = vbox_call();
    c.fpcr = 1 << 24;
    assert_eq!(run("physics.vertexBox", &mut c), 1, "an ordinary call answers under FZ");
}

#[test]
fn the_body_box_ors_its_saturation_into_fpsr() {
    let _g = test_start(Mode::On);
    let mut c = bodybox_call(1.0e9);
    let (r, raised) = bodybox_kernel(&c);
    assert_eq!((r, raised), (1, BODYBOX_QC), "the made-up call saturates");
    restore(&regions_of("physics.bodyBox"), &snapshot(&regions_of("physics.bodyBox")));
    let mut c2 = bodybox_call(1.0e9);
    c2.fpsr = 0x10;
    assert_eq!(run("physics.bodyBox", &mut c2), 1);
    assert_eq!(c2.fpsr, 0x10 | u64::from(BODYBOX_QC));
    c.fpsr = 0;
    let _ = c;
}

#[test]
fn the_body_box_declines_an_input_in_its_frame() {
    let _g = test_start(Mode::On);
    let mut c = bodybox_call(100.0);
    // (the given box copied into the 416 bytes below the stack pointer, which the routine's frames take)
    let in_frame = SP - 0x100;
    fake::write(in_frame, &fake::read(GIVEN, 32));
    c.x[3] = in_frame;
    assert_eq!(run("physics.bodyBox", &mut c), 0);
    c.x[3] = SP - 0x200;
    fake::write(SP - 0x200, &fake::read(GIVEN, 32));
    assert_eq!(run("physics.bodyBox", &mut c), 1, "below the frames: answered");
}

/// A stand-in lifted routine for `f`: it reads the call's regions, and when they are as the call found them (as they
/// stand now) writes `bytes` over them and returns `x0`; when anything changed them first (a native path that
/// touched what the lifted routine reads), it writes other bytes.
fn lifted(f: u64, regions: Vec<(u64, usize)>, bytes: Vec<Vec<u8>>, x0: u64) {
    let entry = snapshot(&regions);
    fake::add_function(f, move |_| {
        let untouched = snapshot(&regions) == entry;
        for (&(a, n), b) in regions.iter().zip(&bytes) {
            let other = vec![0xee; n];
            fake::write(a, if untouched { b } else { &other });
        }
        CallResult { x0, s0: 0.0, s1: 0.0 }
    });
}

fn routine(site: &str) -> u64 {
    match site {
        "physics.vertexBox" => VBOX_FN,
        "physics.worldBox" => WORLDBOX_FN,
        "physics.bodyBox" => BODYBOX_FN,
        "physics.contact" => CONTACT_FN,
        "physics.epaBox" => EPABOX_FN,
        "physics.support" => SUPPORT_FN,
        "physics.relXf" => RELXF_FN,
        "physics.triangle" => TRIANGLE_FN,
        "physics.epaSetup" => EPASETUP_FN,
        _ => unreachable!(),
    }
}

/// Check mode on each piece: the lifted routine giving the kernel's bytes, compared, no mismatch; then a planted fault.
fn check_each(fault: Option<fn(Piece) -> Fault>, lifted_off: bool) -> Vec<(Piece, i64, i64)> {
    let mut out = Vec::new();
    for (site, piece, make, kernel) in CASES {
        let _g = test_start(Mode::Check);
        let c0 = make();
        let mut want = kernel_bytes(site, &c0, kernel);
        if lifted_off {
            // (the lifted routine leaves one byte otherwise)
            want[0][0] ^= 1;
        }
        // (x0 as the routine leaves it where the hook hands it back: the triangle's shape, the EPA set-up's state)
        let x0 = match site {
            "physics.triangle" => TRI,
            "physics.epaSetup" => EPA_STATE,
            _ => 0x77,
        };
        lifted(routine(site), regions_of(site), want.clone(), x0);
        FAULT.set(fault.map(|f| f(piece)));
        let mut c = make();
        let before = snapshot(&regions_of(site));
        assert_eq!(run(site, &mut c), 1, "{site}: the lifted routine did not run");
        assert_eq!(snapshot(&regions_of(site)), want, "{site}: the lifted bytes are not the ones kept");
        assert_ne!(before, want);
        stats::commit();
        assert_eq!(stats::total(piece, S::Checked), 1, "{site}: not compared");
        out.push((piece, stats::total(piece, S::Mismatch), stats::total(piece, S::Native)));
    }
    out
}

#[test]
fn check_mode_compares_and_finds_no_difference_where_there_is_none() {
    for (p, mism, native) in check_each(None, false) {
        assert_eq!((mism, native), (0, 1), "{p:?}");
    }
}

#[test]
fn check_mode_catches_a_wrong_byte() {
    for (p, mism, _) in check_each(Some(Fault::Byte), false) {
        assert_eq!(mism, 1, "{p:?}: a wrong byte not caught");
    }
}

#[test]
fn check_mode_catches_a_dropped_write() {
    for (p, mism, _) in check_each(Some(Fault::Drop), false) {
        assert_eq!(mism, 1, "{p:?}: a dropped write not caught");
    }
}

#[test]
fn check_mode_catches_a_lifted_routine_that_differs() {
    for (p, mism, _) in check_each(None, true) {
        assert_eq!(mism, 1, "{p:?}: the difference not caught");
    }
    let lines: Vec<String> = fake::log_lines().into_iter().map(|(_, l)| l).collect();
    assert!(lines.iter().any(|l| l.contains("physics: MISMATCH (the first)")), "{lines:?}");
}

#[test]
fn check_mode_compares_the_triangles_result_and_the_body_boxs_status() {
    let _g = test_start(Mode::Check);
    let c0 = triangle_call();
    let want = kernel_bytes("physics.triangle", &c0, triangle_kernel);
    lifted(TRIANGLE_FN, regions_of("physics.triangle"), want, TRI + 8);
    let mut c = triangle_call();
    assert_eq!(run("physics.triangle", &mut c), 1);
    stats::commit();
    assert_eq!(stats::total(Piece::Triangle, S::Mismatch), 1, "x0 left otherwise: not caught");

    let _g = {
        drop(_g);
        test_start(Mode::Check)
    };
    let c0 = bodybox_call(1.0e9);
    let r = regions_of("physics.bodyBox");
    let before = snapshot(&r);
    assert_eq!(bodybox_kernel(&c0).0, 1);
    let want = snapshot(&r);
    restore(&r, &before);
    // (the lifted routine raises QC as the kernel does: no difference; then one that does not)
    lifted(BODYBOX_FN, r.clone(), want.clone(), 0);
    let mut c = bodybox_call(1.0e9);
    assert_eq!(run("physics.bodyBox", &mut c), 1);
    stats::commit();
    assert_eq!(stats::total(Piece::BodyBox, S::Mismatch), 1, "FPSR without QC from the stand-in: a difference");
}

#[test]
fn check_mode_leaves_a_declined_call_to_the_lifted_code_uncompared() {
    let _g = test_start(Mode::Check);
    let mut c = vbox_call();
    c.x[0] = OUTSIDE;
    lifted(VBOX_FN, vec![(BOX, 32)], vec![vec![0x11; 32]], 0);
    assert_eq!(run("physics.vertexBox", &mut c), 0, "the lifted routine runs on its own");
    assert_eq!(fake::read(BOX, 32), vec![0xaa; 32]);
    stats::commit();
    assert_eq!((stats::total(Piece::VertexBox, S::Checked), stats::total(Piece::VertexBox, S::Lifted)), (0, 1));
}

#[test]
fn the_counts_lines_name_every_piece_and_each_reason() {
    let _g = test_start(Mode::On);
    let mut c = vbox_call();
    assert_eq!(run("physics.vertexBox", &mut c), 1);
    c.x[0] = OUTSIDE;
    assert_eq!(run("physics.vertexBox", &mut c), 0);
    // (the plain path in the game is the adapters', which count nothing: the close says so, and the lines are a check
    // run's, or the hooks' here)
    crate::end();
    let close: Vec<String> = fake::log_lines().into_iter().map(|(_, l)| l).collect();
    assert!(
        close.iter().any(|l| l.contains("called by the lift directly") && l.contains("counts nothing")),
        "{close:?}"
    );
    stats::end();
    let lines: Vec<String> = fake::log_lines().into_iter().map(|(_, l)| l).collect();
    let all = lines.join("\n");
    assert!(all.contains("physics (HOS_NATIVE_PHYSICS=1) vertex box f_81746440: calls 2, native 1, lifted 1"), "{all}");
    for (_, p, _, _) in CASES {
        assert!(all.contains(&format!("physics declines {}", p.name())), "{all}");
    }
    assert!(all.contains("a range it reads or writes not available (kernel): calls 1"), "{all}");
}

#[test]
fn the_support_point_falls_through_when_a_patch_may_write_its_grouping_policy() {
    let _g = test_start(Mode::On);
    let mut c = support_call();
    let before = fake::read(POINT, 16);
    // (a patch over the policy's bytes, already applied when the run starts; then a host that cannot tell)
    host_sys::info::set_exefs_writes(Some(vec![(SUPPORT_GROUPING + 2, SUPPORT_GROUPING + 3)]));
    assert_eq!(run("physics.support", &mut c), 0);
    host_sys::info::set_exefs_writes(None);
    assert_eq!(run("physics.support", &mut c), 0);
    assert_eq!(fake::read(POINT, 16), before);
    host_sys::info::set_exefs_writes(Some(vec![(SUPPORT_GROUPING + 4, SUPPORT_GROUPING + 8)]));
    assert_eq!(run("physics.support", &mut c), 1, "a patch beside the policy");
    stats::commit();
    assert_eq!(stats::total_why(Piece::Support, Reason::Patched), 2);
}

#[test]
fn a_kernel_given_the_store_resolver_refuses_an_output_in_the_image_itself() {
    let _g = test_start(Mode::On);
    let mut c = worldbox_call();
    let in_image = DATA_PAGE + 0x8000;
    fake::write(in_image, &[0x55; 32]);
    c.x[2] = in_image;
    assert_eq!(run("physics.worldBox", &mut c), 0);
    assert_eq!(fake::read(in_image, 32), vec![0x55; 32]);
    stats::commit();
    assert_eq!(stats::total_why(Piece::WorldBox, Reason::Output), 0, "not the hook's");
    assert_eq!(stats::total_why(Piece::WorldBox, Reason::Kernel(1)), 1, "the kernel's range reason");
}

#[test]
fn the_routines_frame_must_be_writable_and_aligned() {
    let _g = test_start(Mode::On);
    let mut c = bodybox_call(100.0);
    c.x[31] = 0x100; // (the frame below would wrap under 0)
    assert_eq!(run("physics.bodyBox", &mut c), 0);
    let mut c = worldbox_call();
    c.x[31] = SP + 8; // (misaligned)
    assert_eq!(run("physics.worldBox", &mut c), 0);
    let mut c = contact_call();
    // (the stack arguments readable at the start of a mapping, the frame below them not mapped)
    fake::map(HEAP + 0x2_0000, 0x1000);
    fake::write(HEAP + 0x2_0000, &fake::read(SP, 0x30));
    c.x[31] = HEAP + 0x2_0000;
    assert_eq!(run("physics.contact", &mut c), 0);
    stats::commit();
    for p in [Piece::BodyBox, Piece::WorldBox, Piece::Contact] {
        assert_eq!(stats::total_why(p, Reason::Stack), 1, "{p:?}");
    }
}

#[test]
fn the_body_box_declines_a_block_header_it_cannot_read_and_a_lookup_over_its_writes() {
    let _g = test_start(Mode::On);
    let mut c = bodybox_call(100.0);
    // (the first stream's block where nothing is mapped: the kernel would read its header through its own resolver)
    fake::write_u64(THREAD + 1568, OUTSIDE);
    assert_eq!(run("physics.bodyBox", &mut c), 0);
    stats::commit();
    assert_eq!(stats::total_why(Piece::BodyBox, Reason::Range), 1);
    // (a shape whose registry row's word lies in the body, which the routine writes before it looks the shape up)
    let mut c = bodybox_call(100.0);
    let shape = HEAP + 0x8000;
    fake::write(BODY + 140, &[0]);
    fake::write_u64(BODY + 120, shape);
    fake::write(shape + 24, &[0]);
    fake::write_u64(SHAPE_TABLE_CELL, HEAP + 0x8100);
    fake::write_u64(HEAP + 0x8100, BODY + 76 - 24);
    assert_eq!(run("physics.bodyBox", &mut c), 0);
    stats::commit();
    assert_eq!(stats::total_why(Piece::BodyBox, Reason::Overlap), 1);
}

#[test]
fn check_mode_does_not_compare_a_call_whose_regions_it_could_not_copy() {
    let _g = test_start(Mode::Check);
    // (the first stream's block at the end of a mapping: the record fits, its second slot lies past the mapping)
    let block = TOP + 0x1_0000 - 48;
    let c0 = bodybox_call(100.0);
    fake::write_u64(THREAD + 1568, block);
    fake::write_u32(block, 0x0002_0000);
    let entry = fake::read(BODY, 192);
    let (r, _) = bodybox_kernel(&c0);
    assert_eq!(r, 1, "the made-up call answers");
    fake::write(BODY, &entry);
    fake::write_u32(block, 0x0002_0000);
    lifted(BODYBOX_FN, vec![(BODY, 192)], vec![vec![0x33; 192]], 0);
    let mut c = bodybox_call(100.0);
    fake::write_u64(THREAD + 1568, block);
    fake::write_u32(block, 0x0002_0000);
    assert_eq!(run("physics.bodyBox", &mut c), 0, "runs lifted on its own");
    assert_eq!(fake::read(BODY, 192), entry, "nothing of the kernel's reached guest memory");
    stats::commit();
    assert_eq!((stats::total(Piece::BodyBox, S::Checked), stats::total(Piece::BodyBox, S::Unchecked)), (0, 1));
}

#[test]
fn two_mismatches_in_a_run_log_one_detail() {
    let _g = test_start(Mode::Check);
    let c0 = relxf_call();
    let want = kernel_bytes("physics.relXf", &c0, relxf_kernel);
    let mut off = want.clone();
    off[0][79] ^= 0x80;
    lifted(RELXF_FN, regions_of("physics.relXf"), off, 0);
    for _ in 0..2 {
        let mut c = relxf_call();
        assert_eq!(run("physics.relXf", &mut c), 1);
    }
    stats::commit();
    assert_eq!(stats::total(Piece::RelXf, S::Mismatch), 2);
    let details = fake::log_lines().into_iter().filter(|(_, l)| l.contains("MISMATCH (the first)")).count();
    assert_eq!(details, 1);
}

#[test]
fn a_call_inside_another_publishes_its_counts_with_the_outer_one() {
    let _g = test_start(Mode::On);
    stats::begin();
    stats::count(Piece::BodyBox, S::Calls, 1);
    stats::count(Piece::BodyBox, S::Native, 1);
    // (the lifted routine of a checked call reaches another physics hook, which ends first)
    stats::begin();
    stats::count(Piece::VertexBox, S::Calls, 1);
    stats::count(Piece::VertexBox, S::Native, 1);
    stats::call_done();
    assert_eq!(stats::total(Piece::BodyBox, S::Native), 0, "the outer call's counts wait for its end");
    assert_eq!(stats::total(Piece::VertexBox, S::Calls), 0);
    stats::count(Piece::BodyBox, S::Checked, 1);
    stats::call_done();
    assert_eq!(stats::total(Piece::BodyBox, S::Native), stats::total(Piece::BodyBox, S::Checked));
    assert_eq!(stats::total(Piece::VertexBox, S::Calls), 1);
}

#[test]
fn check_mode_catches_a_wrong_result_register() {
    let _g = test_start(Mode::Check);
    let c0 = triangle_call();
    let want = kernel_bytes("physics.triangle", &c0, triangle_kernel);
    lifted(TRIANGLE_FN, regions_of("physics.triangle"), want, TRI);
    FAULT.set(Some(Fault::X0(Piece::Triangle)));
    let mut c = triangle_call();
    assert_eq!(run("physics.triangle", &mut c), 1);
    stats::commit();
    assert_eq!(stats::total(Piece::Triangle, S::Mismatch), 1, "x0 one off: not caught");
}

/// A game thread's MXCSR under FZ since #2235 (FTZ and DAZ), two sticky flags raised.
#[cfg(target_arch = "x86_64")]
const GAME_THREAD: u32 = 0x9FC0 | 0x21;

/// `site`'s callback run on `c` with the thread's MXCSR at `word`: the answer, the bytes of its regions, the word the
/// thread had after the hook.
#[cfg(target_arch = "x86_64")]
fn at_word(site: &str, word: u32, c: &mut Ctx) -> (i32, Vec<Vec<u8>>, u32) {
    use native_hook::fp::{mxcsr, set_mxcsr};
    let start = mxcsr();
    // SAFETY: a valid word; the test thread's own word is put back below.
    unsafe { set_mxcsr(word) };
    let answer = run(site, c);
    let after = mxcsr();
    // SAFETY: the word the test thread had.
    unsafe { set_mxcsr(start) };
    (answer, snapshot(&regions_of(site)), after)
}

#[cfg(target_arch = "x86_64")]
#[test]
fn a_game_threads_float_control_gives_each_wired_pieces_answer_at_the_default() {
    use native_hook::fp::DEFAULT;
    for (site, _, make, _) in CASES.into_iter().filter(|(s, ..)| crate::WIRED.iter().any(|(e, _)| e == s)) {
        for fz in [0, 1] {
            let _g = test_start(Mode::On);
            let mut c = make();
            c.fpcr = fz << 24;
            let default = at_word(site, DEFAULT | 0x21, &mut c);
            assert_eq!(default.0, 1, "{site} FZ {fz}: the made-up call answers at the default word");
            let mut g = make();
            g.fpcr = fz << 24;
            let game = at_word(site, GAME_THREAD, &mut g);
            assert_eq!((game.0, &game.1), (default.0, &default.1), "{site} FZ {fz}: answer or bytes");
            same_but_result(site, &c, &g);
            assert_eq!((g.x[0], g.fpsr), (c.x[0], c.fpsr), "{site} FZ {fz}: x0 or FPSR");
            assert_eq!(game.2, GAME_THREAD, "{site} FZ {fz}: the caller's word back");
        }
    }
}

/// The world box's flush boundary class on a game thread: a projection product of exact value 2^-126·(1 − 2^-24), which
/// x86 rounds up to 2^-126 at the default word (the kernel finds the class and declines, as its spec says) and flushes
/// to zero under FTZ (the kernel would miss the class and answer). The hook enters the kernel at the default: declined.
#[cfg(target_arch = "x86_64")]
#[test]
fn the_world_boxs_flush_boundary_class_declines_on_a_game_thread() {
    use native_hook::fp::{DEFAULT, mxcsr, set_mxcsr};
    let _g = test_start(Mode::On);
    let class = |c: &mut Ctx| {
        // the transform's first row (1 + 2^-12)·2^-60 in x, the box's x axis (1 − 2^-12)·2^-66 in x
        fake::write(TRANSFORM, &f32s(&[(1.0 + 2f32.powi(-12)) * 2f32.powi(-60)]));
        fake::write(SHAPE + 128, &f32s(&[(1.0 - 2f32.powi(-12)) * 2f32.powi(-66)]));
        c.fpcr = 1 << 24;
    };
    let mut c = worldbox_call();
    class(&mut c);
    let kernel_at = |word: u32| {
        let call = ffi::WorldBoxCall {
            shape: c.x[0],
            transform: c.x[1],
            box_: c.x[2],
            constants: CONSTANTS,
            stack_top: c.x[31],
            flush_to_zero: 1,
            status_already_set: 0x9f,
            range: resolve,
            writable: resolve,
        };
        let before = fake::read(BOX, 32);
        let start = mxcsr();
        let mut raised = 0;
        // SAFETY: valid words, the caller's put back; the stand-in's resolver.
        let why = unsafe {
            set_mxcsr(word);
            let why = ffi::physics_worldbox(&call, &mut raised);
            set_mxcsr(start);
            why
        };
        fake::write(BOX, &before);
        why
    };
    assert_eq!(kernel_at(DEFAULT), -3, "the kernel at the default word declines the class (float)");
    assert_eq!(kernel_at(GAME_THREAD), 1, "the kernel at a game thread's word would answer it");
    let game = at_word("physics.worldBox", GAME_THREAD, &mut c);
    assert_eq!(game.0, 0, "the hook on a game thread declines it");
    assert_eq!(game.1, [vec![0xaa; 32]], "and writes nothing");
    assert_eq!(game.2, GAME_THREAD, "the caller's word back");
    stats::commit();
    assert_eq!(stats::total_why(Piece::WorldBox, Reason::Kernel(3)), 1);
}

/// A NaN the routine's own arithmetic makes (both operands NaNs, or an invalid product or sum) has x86's bits on main
/// since #2235, not the Arm's: the hook declines that call (`nan`), writes nothing, and the lifted code gives main's
/// bytes. A NaN that only comes through from an input, and an ordinary call, are answered as before.
fn nan_case(site: &str, piece: Piece, c: &mut Ctx, code: i32) {
    let r = regions_of(site);
    let before = snapshot(&r);
    let given = c.clone_regs();
    assert_eq!(run(site, c), 0, "{site}: a call that makes a NaN answered");
    assert_eq!(snapshot(&r), before, "{site}: a declined call wrote");
    same_but_result(site, &given, c);
    assert_eq!(c.x[0], given.x[0]);
    stats::commit();
    assert_eq!(stats::total(piece, S::Lifted), 1, "{site}");
    assert_eq!(stats::total_why(piece, Reason::Kernel(code)), 1, "{site}: not the kernel's nan reason");
}

fn answers_as_its_kernel(site: &str, piece: Piece, c: &mut Ctx, kernel: fn(&Ctx) -> c_int) -> Vec<Vec<u8>> {
    let want = kernel_bytes(site, c, kernel);
    assert_eq!(run(site, c), 1, "{site}: declined");
    assert_eq!(snapshot(&regions_of(site)), want, "{site}: the bytes differ from its kernel's");
    stats::commit();
    assert_eq!(stats::total(piece, S::Native), 1, "{site}");
    want
}

const VBOX_VERTICES: u64 = HEAP + 0x110;
const NAN_IN: u32 = 0x7fc1_2345;

#[test]
fn the_vertex_box_declines_a_nan_it_makes_and_answers_one_it_carries() {
    // an infinite coordinate: the unit rows' zeros times it are invalid products
    for fz in [0, 1] {
        let _g = test_start(Mode::On);
        let mut c = vbox_call();
        c.fpcr = fz << 24;
        fake::write(VBOX_VERTICES, &f32s(&[f32::INFINITY]));
        nan_case("physics.vertexBox", Piece::VertexBox, &mut c, 5);
    }
    // opposite products that overflow: their sum is infinity minus infinity
    let _g = test_start(Mode::On);
    let mut c = vbox_call();
    let rows = HEAP + 0xa00;
    fake::write(rows, &f32s(&[2f32.powi(100), 0.0, 0.0, 0.0, -2f32.powi(100), 0.0, 0.0, 0.0, 0.0, 0.0, 1.0, 0.0]));
    fake::write(rows + 48, &fake::read(TRANSFORM + 48, 28));
    fake::write(VBOX_VERTICES, &f32s(&[2f32.powi(40), 2f32.powi(40), 1.0]));
    c.x[1] = rows;
    nan_case("physics.vertexBox", Piece::VertexBox, &mut c, 5);
    drop(_g);

    // a NaN coordinate: every product it enters has one NaN operand, so the box carries it, as on main
    let _g = test_start(Mode::On);
    let mut c = vbox_call();
    fake::write(VBOX_VERTICES, &NAN_IN.to_le_bytes());
    let got = answers_as_its_kernel("physics.vertexBox", Piece::VertexBox, &mut c, vbox_kernel);
    let words: Vec<u32> = got[0].chunks(4).map(|w| u32::from_le_bytes(w.try_into().unwrap())).collect();
    assert!(words.iter().all(|w| w & 0x7fff_ffff > 0x7f80_0000), "the box carries the NaN: {words:x?}");
    drop(_g);

    // an ordinary call: answered as before
    let _g = test_start(Mode::On);
    let mut c = vbox_call();
    answers_as_its_kernel("physics.vertexBox", Piece::VertexBox, &mut c, vbox_kernel);
}

#[test]
fn the_relative_placement_declines_a_nan_its_rows_make() {
    // a reference row (2^100, 2^100, 0) and a subject row (2^40, ±2^40, 0): the two products overflow
    let reference = HEAP + 0xa00;
    let call = |y: f32| {
        let mut c = relxf_call();
        let mut a = [0f32; 12];
        a[..2].copy_from_slice(&[2f32.powi(100); 2]);
        (a[5], a[10]) = (1.0, 1.0);
        fake::write(reference, &f32s(&a));
        fake::write(reference + 48, &fake::read(TRANSFORM + 48, 28));
        fake::write(HEAP + 0x900, &f32s(&[2f32.powi(40), y, 0.0]));
        c.x[1] = reference;
        c
    };
    // opposite signs: infinity minus infinity in the first row
    for fz in [0, 1] {
        let _g = test_start(Mode::On);
        let mut c = call(-2f32.powi(40));
        c.fpcr = fz << 24;
        nan_case("physics.relXf", Piece::RelXf, &mut c, 4);
    }
    // the same signs: an infinity, no NaN, answered
    let _g = test_start(Mode::On);
    let mut c = call(2f32.powi(40));
    let got = answers_as_its_kernel("physics.relXf", Piece::RelXf, &mut c, relxf_kernel);
    assert_eq!(&got[0][..4], &f32::INFINITY.to_le_bytes(), "the first row's x overflows");
    drop(_g);

    // an ordinary call: answered as before
    let _g = test_start(Mode::On);
    let mut c = relxf_call();
    answers_as_its_kernel("physics.relXf", Piece::RelXf, &mut c, relxf_kernel);
}

// ---- the wired pieces' adapters (the C the lift's wrappers call) against their hooks ----

#[test]
fn the_adapters_take_layouts_values() {
    // SAFETY: a constant array of the adapters' file.
    let got = unsafe { fake_physics_native_layout };
    let want = [
        INITIAL_BOUND,
        BOX_BYTES as u64,
        VBOX_DESCRIPTOR_X as u64,
        VBOX_TRANSFORM_X as u64,
        VBOX_BOX_X as u64,
        EPA_POINTS_X as u64,
        EPA_COUNT_X as u64,
        EPA_TRANSFORM_X as u64,
        EPA_BOX_X as u64,
    ];
    assert_eq!(got, want, "kernels/physics_native.c's values are not layout.rs's");

    use crate::layout::{
        EPA_ANCHORS, EPA_DISTANCE, EPA_HEAD, EPA_INVERSE, EPA_MARK, EPA_NORMALS, EPA_PATH, EPA_RECORDS, EPA_RESIDUAL,
        EPA_RETIRED_DISTANCE, EPA_SNAPPED, EPA_SPARE, EPA_TOLERANCE, EPASETUP_FRAME, EPASETUP_SPAN_END,
        EPASETUP_SPAN_START, EPASETUP_STATE_X,
    };
    // SAFETY: a constant array from the EPA plane set-up adapter.
    let got = unsafe { fake_physics_native_epasetup_layout };
    let want = [
        EPASETUP_STATE_X as u64,
        EPASETUP_FRAME,
        EPASETUP_TABLE,
        EPASETUP_TABLE_CELL,
        EPASETUP_SPAN_START,
        EPASETUP_SPAN_END,
        u64::from(EPA_RETIRED_DISTANCE),
        EPA_MARK,
        EPA_RECORDS,
        EPA_ANCHORS,
        EPA_NORMALS,
        EPA_INVERSE,
        EPA_DISTANCE,
        EPA_TOLERANCE,
        EPA_PATH,
        EPA_SNAPPED,
        EPA_RESIDUAL,
        EPA_HEAD,
        EPA_NEXT,
        EPA_SPARE,
    ];
    assert_eq!(got, want, "kernels/physics_native_epasetup.c's values are not layout.rs's");
}

/// What a call left: its answer, its regions' bytes, the ranges it marked, the thread's MXCSR after it.
type Outcome = (i32, Vec<Vec<u8>>, Vec<(u64, u64)>, u32);

/// `go` run on `c` with the thread's MXCSR at `word` (x86-64; the thread's own elsewhere), from the regions' bytes
/// `before`, which are put back after.
fn outcome(site: &str, c: &mut Ctx, word: u32, before: &[Vec<u8>], go: fn(&str, &mut Ctx) -> i32) -> Outcome {
    use native_hook::fp::{mxcsr, set_mxcsr};
    let r = regions_of(site);
    restore(&r, before);
    let marked = fake::marks().len();
    let start = mxcsr();
    // SAFETY: a valid word; the test thread's own word is put back below.
    unsafe { set_mxcsr(word) };
    let answer = go(site, c);
    let after = mxcsr();
    // SAFETY: the word the test thread had.
    unsafe { set_mxcsr(start) };
    let bytes = snapshot(&r);
    restore(&r, before);
    (answer, bytes, fake::marks()[marked..].to_vec(), after)
}

/// The kinds of call each wired piece's adapter is held to its hook on: an ordinary one, under FZ, the gate shut, the
/// output in the game's image, an input outside the window, a NaN coming in, a NaN made, a count the kernel declines.
/// A kind of call: its name, and how it changes a made-up call (the site, the context).
type Kind = (&'static str, fn(&str, &mut Ctx));

const KINDS: [Kind; 8] = [
    ("ordinary", |_, _| {}),
    ("FZ", |_, c| c.fpcr = 1 << 24),
    ("the gate shut (DN)", |_, c| c.fpcr = 1 << 25),
    ("the output in the image", |site, c| {
        let at = DATA_PAGE + 0x8000;
        fake::write(at, &[0x55; 32]);
        c.x[if site == "physics.epaBox" { EPA_BOX_X } else { VBOX_BOX_X }] = at;
    }),
    ("an input outside the window", |_, c| c.x[0] = OUTSIDE),
    ("a NaN coming in", |_, _| fake::write(TRANSFORM + 48, &NAN_IN.to_le_bytes())),
    ("a NaN made", |_, _| fake::write(TRANSFORM + 4, &f32s(&[f32::INFINITY]))),
    ("a count declined", |site, c| {
        if site == "physics.epaBox" {
            c.x[EPA_COUNT_X] = 0xffff_ffff;
        } else {
            fake::write(HEAP + 0x104, &(-1i32).to_le_bytes());
        }
    }),
];

const EPA_SETUP_KINDS: &[Kind] = &[
    ("ordinary", |_, _| {}),
    ("FZ", |_, c| c.fpcr = 1 << 24),
    ("the gate shut (DN)", |_, c| c.fpcr = 1 << 25),
    ("the output in the image", |_, c| c.x[0] = DATA_PAGE + 0x8000),
    ("the state outside the window", |_, c| c.x[0] = OUTSIDE),
    ("the frame outside the window", |_, c| c.x[31] = OUTSIDE),
    ("the frame in the image", |_, c| c.x[31] = DATA_PAGE + 0x8000),
    ("an unaligned stack pointer", |_, c| c.x[31] += 1),
    ("the span over the frame", |_, c| c.x[31] = EPA_STATE + 0x160),
    ("the second table over the frame", |_, c| fake::write_u64(EPASETUP_TABLE_CELL, c.x[31] - 0x60)),
    ("the second table outside the window", |_, _| fake::write_u64(EPASETUP_TABLE_CELL, OUTSIDE)),
    ("a NaN coming in", |_, _| fake::write(EPA_STATE + EPA_VERTICES + 16 * 7, &NAN_IN.to_le_bytes())),
    ("a count declined", |_, _| fake::write_u32(EPA_STATE + 0xd54, 200)),
];

#[test]
fn each_wired_pieces_adapter_answers_as_its_hook() {
    // (the thread at the default word, and at a game thread's under FZ: the vertex box's adapter enters its kernel at
    // the default, as the hook does, and the EPA box's kernel sets its own word)
    #[cfg(target_arch = "x86_64")]
    let words = [native_hook::fp::DEFAULT | 0x21, GAME_THREAD];
    #[cfg(not(target_arch = "x86_64"))]
    let words = [native_hook::fp::DEFAULT];
    let (mut answered, mut declined) = (0, 0);
    for (site, _, make, _) in CASES.into_iter().filter(|(s, ..)| crate::WIRED.iter().any(|(e, _)| e == s)) {
        let kinds = if site == "physics.epaSetup" { EPA_SETUP_KINDS } else { &KINDS };
        for &(kind, change) in kinds {
            for word in words {
                let _g = test_start(Mode::On);
                let mut a = make();
                change(site, &mut a);
                let before = snapshot(&regions_of(site));
                let mut b = a.clone_regs();
                let hook = outcome(site, &mut a, word, &before, run);
                let direct = outcome(site, &mut b, word, &before, run_adapter);
                let what = format!("{site}, {kind}, MXCSR {word:#x}");
                assert_eq!(direct.0, hook.0, "{what}: the answer");
                assert_eq!(direct.1, hook.1, "{what}: the bytes");
                assert_eq!(direct.3, hook.3, "{what}: the thread's MXCSR after");
                // (the marks: the hook's are page by page through the host, the adapter's the lifted stores' own,
                // the pages of the first and the last byte: the same pages)
                let pages = |m: &[(u64, u64)]| {
                    let mut p: Vec<u64> = m.iter().flat_map(|&(a, n)| [a >> 12, (a + n - 1) >> 12]).collect();
                    p.dedup();
                    p
                };
                assert_eq!(pages(&direct.2), pages(&hook.2), "{what}: the pages marked");
                same_but_result(site, &a, &b);
                assert_eq!((b.x[0], b.fpsr), (a.x[0], a.fpsr), "{what}: x0 or FPSR");
                if hook.0 == 1 {
                    answered += 1;
                } else {
                    declined += 1;
                }
            }
        }
    }
    assert!(
        answered >= 8 && declined >= 16,
        "the kinds both answer and decline: {answered} answered, {declined} declined"
    );
}

/// A wired site's check entry, as the lift's wrapper jumps to it with the routine's body.
fn check_entry(site: &str) -> unsafe extern "C" fn(*mut Ctx, crate::whole::Body) {
    match site {
        "physics.vertexBox" => crate::native_check_physics_vertexBox,
        "physics.epaBox" => crate::native_check_physics_epaBox,
        "physics.epaSetup" => crate::native_check_physics_epaSetup,
        _ => panic!("{site}: not wired"),
    }
}

/// The routine's own body as the lift hands it to a check entry: here the stand-in's routine at its address.
unsafe extern "C" fn vbox_body(c: *mut Ctx) {
    // SAFETY: the test's own context.
    assert!(unsafe { host_sys::call::run_on(c, VBOX_FN) }, "no stand-in routine");
}

unsafe extern "C" fn epabox_body(c: *mut Ctx) {
    // SAFETY: the test's own context.
    assert!(unsafe { host_sys::call::run_on(c, EPABOX_FN) }, "no stand-in routine");
}

unsafe extern "C" fn epasetup_body(c: *mut Ctx) {
    // SAFETY: the test's own context.
    assert!(unsafe { host_sys::call::run_on(c, EPASETUP_FN) }, "no stand-in routine");
}

fn body(site: &str) -> crate::whole::Body {
    match site {
        "physics.vertexBox" => vbox_body,
        "physics.epaBox" => epabox_body,
        "physics.epaSetup" => epasetup_body,
        _ => panic!("{site}: not wired"),
    }
}

#[test]
fn the_check_entries_compare_with_the_body_they_are_given() {
    // (none planted, a wrong byte, a dropped write, a body that differs: mismatches 0, 1, 1, 1)
    type Planted = (Option<fn(Piece) -> Fault>, bool, i64);
    let faults: [Planted; 4] =
        [(None, false, 0), (Some(Fault::Byte), false, 1), (Some(Fault::Drop), false, 1), (None, true, 1)];
    for (site, piece, make, kernel) in CASES.into_iter().filter(|(s, ..)| crate::WIRED.iter().any(|(e, _)| e == s)) {
        for (fault, body_off, mismatches) in faults {
            let _g = test_start(Mode::Check);
            let c0 = make();
            let mut want = kernel_bytes(site, &c0, kernel);
            if body_off {
                want[0][0] ^= 1;
            }
            let x0 = if site == "physics.epaSetup" { c0.x[0] } else { 0x77 };
            lifted(routine(site), regions_of(site), want.clone(), x0);
            FAULT.set(fault.map(|f| f(piece)));
            let mut c = make();
            // SAFETY: the stand-in's memory and the test's own context.
            unsafe { check_entry(site)(&mut c, body(site)) };
            assert_eq!(snapshot(&regions_of(site)), want, "{site}: the body's bytes are not the ones kept");
            assert_eq!(c.x[0], x0, "{site}: the body's x0 not kept");
            stats::commit();
            assert_eq!(stats::total(piece, S::Checked), 1, "{site}: not compared");
            assert_eq!(stats::total(piece, S::Mismatch), mismatches, "{site}, {fault:?} {body_off}");
        }
    }
}

/// The EPA plane set-up's path byte, a face's first snapped double, a word of the state.
fn epa_path(face: u64) -> u8 {
    fake::read(EPA_STATE + 0x2b60 + face, 1)[0]
}

fn epa_snapped(face: u64) -> Vec<u8> {
    fake::read(EPA_STATE + 0x2be0 + 32 * face, 8)
}

#[test]
fn the_epa_setup_answers_both_planes_the_retire_step_and_the_closing_walk() {
    // (the threshold between the faces' squared normals: face 10 on the double-precision plane, 11 and 5 not)
    let _g = test_start(Mode::On);
    let mut c = epasetup_call();
    answers_as_its_kernel("physics.epaSetup", Piece::EpaSetup, &mut c, epasetup_kernel);
    assert_eq!((epa_path(10), epa_path(11), epa_path(5)), (1, 0, 0), "the paths");
    assert_ne!(epa_snapped(10), [0xaa; 8], "face 10's snapped row stored");
    assert_eq!(epa_snapped(11), [0xaa; 8], "face 11's snapped row left alone");
    drop(_g);

    // every face on the double-precision plane, then every one on the single
    for (t, path) in [(100.0, 1), (0.0, 0)] {
        let _g = test_start(Mode::On);
        let mut c = epasetup_at(t);
        answers_as_its_kernel("physics.epaSetup", Piece::EpaSetup, &mut c, epasetup_kernel);
        assert_eq!((epa_path(10), epa_path(11), epa_path(5)), (path, path, path), "t {t}");
    }

    // spare 5 over a horizon of 3: faces 30 and 31 retired from the list 30 to 34, the ring 32 to 34 closed by walking
    // it (the slot below the mark, 39, does not link to the mark)
    let _g = test_start(Mode::On);
    let mut c = epasetup_call();
    let s = EPA_STATE;
    fake::write_u32(s + 0x4de4, 5);
    fake::write_u32(s + 0x4be0, 30);
    for f in 30..34 {
        fake::write_u32(s + EPA_NEXT + 4 * f, f as u32 + 1);
    }
    fake::write_u32(s + 0xd58, 40);
    answers_as_its_kernel("physics.epaSetup", Piece::EpaSetup, &mut c, epasetup_kernel);
    assert_eq!(fake::read(s + 0x2760 + 4 * 30, 4), 0xff7f_ffeeu32.to_le_bytes(), "face 30 retired");
    assert_eq!(fake::read(s + EPA_NEXT + 4 * 34, 4), 32u32.to_le_bytes(), "the ring closed on the new head");
    assert_eq!(fake::read(s + 0x4be0, 4), 32u32.to_le_bytes(), "the new head");
    assert_eq!(fake::read(s + 0x4de4, 4), 3u32.to_le_bytes(), "spare at the horizon's count");
    assert_eq!(fake::read(s + EPA_NEXT + 4 * 39, 4), [0xaa; 4], "no fresh slot taken");
}

#[test]
fn the_epa_setup_marks_the_pages_it_stores_on_and_no_other() {
    // (every face on the single-precision plane: the residual rows' page holds no store)
    let _g = test_start(Mode::On);
    let mut c = epasetup_at(0.0);
    let before = fake::read(EPA_SPAN, EPA_SPAN_BYTES);
    assert_eq!(run("physics.epaSetup", &mut c), 1);
    let after = fake::read(EPA_SPAN, EPA_SPAN_BYTES);
    let page = |i: usize| (EPA_SPAN + i as u64) >> 12;
    let mut stored: Vec<u64> = (0..EPA_SPAN_BYTES).filter(|&i| before[i] != after[i]).map(page).collect();
    stored.dedup();
    let mut marked: Vec<u64> = Vec::new();
    for (m, l) in fake::marks() {
        assert!(EPA_SPAN <= m && m + l <= EPA_SPAN + EPA_SPAN_BYTES as u64, "{m:#x}+{l} marked outside the span");
        assert_eq!(m >> 12, (m + l - 1) >> 12, "a mark a page");
        marked.push(m >> 12);
    }
    marked.sort_unstable();
    assert_eq!(marked, stored, "the pages marked are the pages stored on");
    assert!(!marked.contains(&((EPA_STATE + 0x3be0) >> 12)), "the residual rows' page holds no store");
}

#[test]
fn the_epa_setup_declines_with_nothing_written() {
    let decline = |c: &mut Ctx, why: Reason, what: &str| {
        let r = regions_of("physics.epaSetup");
        let before = snapshot(&r);
        let given = c.clone_regs();
        assert_eq!(run("physics.epaSetup", c), 0, "{what}: answered");
        assert_eq!(snapshot(&r), before, "{what}: a declined call wrote");
        same_but_result("physics.epaSetup", &given, c);
        assert_eq!(c.x[0], given.x[0], "{what}");
        stats::commit();
        assert_eq!(stats::total_why(Piece::EpaSetup, why), 1, "{what}: not its reason");
    };
    // a horizon count above the face slots
    let _g = test_start(Mode::On);
    let mut c = epasetup_call();
    fake::write_u32(EPA_STATE + 0xd54, 200);
    decline(&mut c, Reason::Kernel(2), "a horizon of 200");
    drop(_g);
    // a NaN in the new vertex, which every new face's plane reads
    let _g = test_start(Mode::On);
    let mut c = epasetup_call();
    fake::write(EPA_STATE + EPA_VERTICES + 16 * 7, &NAN_IN.to_le_bytes());
    decline(&mut c, Reason::Kernel(3), "a NaN vertex");
    drop(_g);
    // the second table's cell pointing outside the window: the double-precision plane's scale cannot be read
    let _g = test_start(Mode::On);
    let mut c = epasetup_call();
    fake::write_u64(EPASETUP_TABLE_CELL, OUTSIDE);
    decline(&mut c, Reason::Kernel(1), "the second table outside the window");
    drop(_g);
    // the state's span over the routine's frame (the 96 bytes below the stack pointer, written before the state is
    // read)
    let _g = test_start(Mode::On);
    let mut c = epasetup_call();
    c.x[0] = SP - 0x4000;
    decline(&mut c, Reason::Kernel(1), "the span over the frame");
    drop(_g);
    // the state in the game's image
    let _g = test_start(Mode::On);
    let mut c = epasetup_call();
    c.x[0] = DATA_PAGE + 0x8000;
    let image = fake::read(DATA_PAGE + 0x8000, 0x4de8);
    decline(&mut c, Reason::Output, "the state in the image");
    assert_eq!(fake::read(DATA_PAGE + 0x8000, 0x4de8), image);
}

#[test]
fn check_mode_compares_the_epa_setups_state_address() {
    // (the lifted routine leaves x0 as it found it; a kernel answer handing back another is a difference)
    let _g = test_start(Mode::Check);
    let c0 = epasetup_call();
    let want = kernel_bytes("physics.epaSetup", &c0, epasetup_kernel);
    lifted(EPASETUP_FN, regions_of("physics.epaSetup"), want, EPA_STATE);
    FAULT.set(Some(Fault::X0(Piece::EpaSetup)));
    let mut c = epasetup_call();
    assert_eq!(run("physics.epaSetup", &mut c), 1);
    stats::commit();
    assert_eq!(stats::total(Piece::EpaSetup, S::Mismatch), 1, "x0 one off: not caught");
}
