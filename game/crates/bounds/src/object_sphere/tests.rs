use super::*;
use crate::layout::{OBJECT_SPHERE_CODE, WINDOW};
use crate::tests::{TEST, setup};
use game_sites::{Handler, SiteId};
use host_sys::{ctx::Ctx, fake};

const END_SITE: &str = "bounds.objectSphereEnd";
/// The test's arena: 16 KiB from its base (the crate's setup maps the first page).
const ARENA: u64 = 0x4000;
const BASES: [u64; 2] = [1 << 36, WINDOW - ARENA];
// Records inside the arena (offsets from its base), apart from each other and from the frame.
const SP: u64 = 0x100;
const OBJ: u64 = 0xc00;
const SYS: u64 = 0x1000;
const LIS: u64 = 0x1a00;
const TABLE: u64 = 0x1a40;
const ENT: u64 = 0x2000;
const OWNER: u64 = 0x2400;
const SETTINGS: u64 = 0x2600;
const FIRST: u64 = 0x3000;
const METHOD: u64 = 0x00ab_cdef_0120;
const STATE_WORD: u64 = 0x0123_4567_89ab_cd10;
const MARKS_WORD: u32 = 0x1234_1f00 & !0x800 & !8;
// Fields of the records (SPEC.md 2).
const O_ENTITY: u64 = 0x10;
const O_OWNER: u64 = 0x18;
const O_BIAS: u64 = 0x68;
const O_LINK: u64 = 0xa0;
const Y_FIRST: u64 = 0x8e0;
const Y_LISTENER: u64 = 0x950;
const E_KIND: u64 = 0x2c;
const E_POS: u64 = 0x31c;
const E_SCALE: u64 = 0x34c;
const E_LO: u64 = 0x3b8;
const E_HI: u64 = 0x3c4;
const S_FACTOR: u64 = 0x38;
const S_MARGIN: u64 = 0x78;
const S_SET: [u64; 3] = [0xaf, 0xb6, 0xb7];
const M: f32 = 1.4;

/// The unwired sites have no rows, so no `SiteId`: the callbacks use only the context, and run under a wired site's.
fn fire(name: &str, c: &mut Ctx) -> i32 {
    let (_, callback) = crate::unwired_callbacks().into_iter().find(|(site, _)| *site == name).unwrap();
    Handler::Fn(callback).run_for_test(SiteId::by_name(crate::MODEL_BOX.site).unwrap(), c)
}

fn f32s(at: u64, values: &[f32]) {
    for (i, v) in values.iter().enumerate() {
        fake::write(at + 4 * i as u64, &v.to_le_bytes());
    }
}

/// One object pass: a full box (or an empty one), a listener and settings, the frame filled with a pattern.
fn case(base: u64, mode: &str, empty: bool) -> Ctx {
    setup(mode, base);
    fake::map(base + 0x1000, (ARENA - 0x1000) as usize);
    fake::map(LISTENER_CELL, 8);
    fake::write_u64(LISTENER_CELL, METHOD);
    fake::write(base + SP, &[0xa5; FRAME as usize]);
    let (o, y, e, s) = (base + OBJ, base + SYS, base + ENT, base + SETTINGS);
    fake::write_u64(o + O_ENTITY, e);
    fake::write_u64(o + O_OWNER, base + OWNER);
    f32s(o + O_BIAS, &[-7.25]);
    fake::write_u32(o + OBJECT_MARKS, MARKS_WORD);
    fake::write_u64(o + O_LINK, 0x40);
    fake::write_u64(o + OBJECT_STATE, 0x5a5a);
    fake::write_u64(y + Y_FIRST, base + FIRST);
    fake::write_u64(y + Y_LISTENER, base + LIS);
    fake::write_u64(base + LIS, base + TABLE);
    fake::write_u64(base + TABLE + 0x30, METHOD);
    fake::write_u32(e + E_KIND, 4);
    f32s(e + E_POS, &[1.0, 2.0, 3.0]);
    f32s(e + E_SCALE, &[1.0, 1.0, 1.0]);
    if empty {
        f32s(e + E_LO, &[f32::MAX; 3]);
        f32s(e + E_HI, &[f32::MIN; 3]);
    } else {
        f32s(e + E_LO, &[-1.0, -1.0, -1.0]);
        f32s(e + E_HI, &[1.0, 2.0, 3.0]);
    }
    fake::write_u64(base + OWNER + 0x150, s);
    f32s(s + S_FACTOR, &[1.0]);
    f32s(s + S_MARGIN, &[2.5]);
    for at in S_SET {
        fake::write(s + at, &[1]);
    }
    let mut c = Ctx::zeroed();
    c.x = core::array::from_fn(|i| 0x1111 * (i as u64 + 1));
    c.vreg = core::array::from_fn(|i| [0x2222 * (i as u64 + 1), u64::MAX - i as u64]);
    c.x[31] = base + SP;
    c.x[STATE] = STATE_WORD;
    c.x[OBJECT] = o;
    c.x[SYSTEM] = y;
    c.x[VIEWERS_END] = y + 0x8d8;
    c.fpcr = 1 << 24;
    c.fpsr = 0x80;
    c.n = 1;
    c
}

/// The full box's values by SPEC.md 3 and 4: centre (1, 2.5, 4), half extents (1, 1.5, 2), factor 1.
fn full_answer() -> Answer {
    let ground = 2.0f32 * 2.0 + 1.0 * 1.0;
    let radius = (1.5f32 * 1.5 + ground).sqrt();
    let height_reach = 3.0 + M;
    Answer {
        center: [1.0f32.to_bits(), 2.5f32.to_bits(), 4.0f32.to_bits()],
        radius: radius.to_bits(),
        height_reach: height_reach.to_bits(),
        ground_reach: (M + ground.sqrt()).to_bits(),
        far_reach_sq: ((radius + 10.0) * (radius + 10.0)).to_bits(),
        half_height: (height_reach * 0.5).to_bits(),
        margin: 2.5f32.to_bits(),
        bias: (-7.25f32).to_bits(),
        marks: MARKS_WORD & !0x1000,
        marks_written: 1,
        first_viewer: 0,
    }
}

/// The guest's state after a pass, for comparing two runs.
type State = (Vec<u8>, [u64; 32], [[u64; 2]; 32], u64, u8, u8, u8, u8);
fn state(base: u64, c: &Ctx) -> State {
    // (the arena is mapped in two parts: the crate's first page, then the rest)
    let mut bytes = fake::read(base, 0x1000);
    bytes.extend(fake::read(base + 0x1000, (ARENA - 0x1000) as usize));
    (bytes, c.x, c.vreg, c.fpsr, c.n, c.z, c.c, c.v)
}

fn word(at: u64) -> u32 {
    u32::from_le_bytes(fake::read(at, 4).try_into().unwrap())
}

#[test]
fn a_full_box_is_answered_at_both_ends_of_the_heap_with_every_store_and_register() {
    let _lock = TEST.lock().unwrap();
    for base in BASES {
        let mut c = case(base, "1", false);
        let before = c.x;
        let before_v = c.vreg;
        let frame_before = fake::read(base + SP, FRAME as usize);
        assert_eq!(fire(COUNTER.1, &mut c), 1);
        let want = Answer { first_viewer: base + FIRST, ..full_answer() };
        // The registers the walk reads, the rest as they were.
        let mut x = before;
        let mut v = before_v;
        registers(&mut x, &mut v, &want);
        assert_eq!((c.x, c.vreg), (x, v));
        assert_eq!(c.x[FIRST_VIEWER], base + FIRST);
        assert_eq!(c.vreg[RADIUS], [want.radius.into(), 0]);
        assert_eq!((c.fpsr, c.n, c.z, c.c, c.v), (0x80, 1, 0, 0, 0));
        // The object's two words.
        let o = base + OBJ;
        assert_eq!(fake::read(o + OBJECT_STATE, 8), STATE_WORD.to_le_bytes());
        assert_eq!(word(o + OBJECT_MARKS), MARKS_WORD & !0x1000);
        // The frame: the working copies, every other byte as it was.
        let mut frame = frame_before;
        // SAFETY: the copy is FRAME bytes.
        unsafe { frame_stores(frame.as_mut_ptr().add(FRAME_FIRST), &want) };
        assert_eq!(fake::read(base + SP, FRAME as usize), frame);
        let sp = base + SP;
        let f = |off: usize| word(sp + off as u64);
        assert_eq!(
            [f(SPHERE_XYZR), f(SPHERE_XYZR + 12), f(SPHERE_SIX + 16)],
            [want.center[0], want.radius, want.center[0]]
        );
        assert_eq!([f(ONE_WORD), f(BIAS), f(SPLAT_ZYX + 8)], [1, want.bias, want.center[2]]);
        assert_eq!(fake::marks(), [(o + OBJECT_STATE, 8), (o + OBJECT_MARKS, 4), (sp + 0x88, 0x910)]);
    }
    assert!(stats::test_reason(COUNTER.0, None) >= 2);
}

#[test]
fn an_empty_box_with_no_listener_leaves_the_mark_word_and_zero_reaches() {
    let _lock = TEST.lock().unwrap();
    let base = BASES[0];
    let mut c = case(base, "1", true);
    fake::write_u64(base + SYS + Y_LISTENER, 0);
    // With an empty box none of the full box's fields are read: an unset hide bit or factor changes nothing.
    fake::write(base + SETTINGS + S_SET[1], &[0]);
    assert_eq!(fire(COUNTER.1, &mut c), 1);
    assert_eq!(word(base + OBJ + OBJECT_MARKS), MARKS_WORD);
    assert_eq!(c.vreg[RADIUS], [0, 0]);
    assert_eq!(c.vreg[HEIGHT_REACH], [0, 0]);
    assert_eq!(c.vreg[MARGIN], [2.5f32.to_bits().into(), 0]);
    assert_eq!(
        [c.vreg[CENTER_X][0], c.vreg[CENTER_Y][0], c.vreg[CENTER_Z][0]],
        [1.0f32, 2.0, 3.0].map(|v| v.to_bits().into())
    );
    assert_eq!(word(base + SP + FAR_REACH_SQ as u64), 100.0f32.to_bits());
    assert_eq!(fake::marks().len(), 2, "the state word and the frame, not the mark word");
}

#[test]
fn every_decline_writes_nothing_and_is_counted_by_its_reason() {
    let _lock = TEST.lock().unwrap();
    let base = BASES[1];
    type Change = fn(u64, &mut Ctx);
    let cases: [(Error, Change); 10] = [
        (Error::Gate, |_, c| c.fpcr |= 1 << 25),
        (Error::Path, |b, _| fake::write_u64(b + SYS + Y_FIRST, b + SYS + 0x8d8)),
        (Error::Path, |b, _| fake::write_u64(b + TABLE + 0x30, METHOD ^ 8)),
        (Error::Path, |_, c| c.x[STATE] |= 0x20),
        (Error::Value, |b, _| f32s(b + ENT + E_SCALE, &[f32::INFINITY])),
        (Error::Float, |b, _| f32s(b + ENT + E_SCALE, &[f32::from_bits(0x00ff_ffff)])),
        (Error::Range, |b, _| fake::write_u64(b + OBJ + O_ENTITY, WINDOW + 0x1000)),
        // An entity record on the routine's frame: its view comes back null.
        (Error::Range, |b, _| fake::write_u64(b + OBJ + O_ENTITY, b + SP + 0x400 - E_KIND)),
        (Error::Image, |b, _| fake::set_image_span(b + OBJ + OBJECT_STATE + 7, b + OBJ + OBJECT_STATE + 8)),
        (Error::Patch, |_, _| {
            let (at, len) = OBJECT_SPHERE_CODE[3];
            host_sys::info::set_exefs_writes(Some(vec![(at + len - 1, at + len)]));
            crate::refresh_patch_ranges();
        }),
    ];
    for (why, change) in cases {
        let mut c = case(base, "1", false);
        change(base, &mut c);
        let before = state(base, &c);
        let counted = stats::test_reason(COUNTER.0, Some(why));
        assert_eq!(fire(COUNTER.1, &mut c), 0, "{why:?}");
        assert!(state(base, &c) == before, "{why:?}: nothing written");
        assert!(fake::marks().is_empty(), "{why:?}");
        assert_eq!(stats::test_reason(COUNTER.0, Some(why)), counted + 1, "{why:?}");
    }
}

#[test]
fn a_view_is_null_off_the_window_at_the_null_guard_and_on_the_frame() {
    let _lock = TEST.lock().unwrap();
    let base = BASES[0];
    case(base, "1", false);
    FRAME_AT.set(base + SP);
    // SAFETY: the views only resolve addresses.
    unsafe {
        assert!(!view(base + ENT, 0x3a4).is_null());
        assert!(view(base + ENT, 0).is_null());
        assert!(view(0x10, 8).is_null());
        assert!(view(WINDOW - 4, 8).is_null());
        assert!(view(base + SP + FRAME - 1, 4).is_null());
        assert!(view(base + SP - 4, 5).is_null());
        assert!(!view(base + SP - 4, 4).is_null());
        assert!(!view(base + SP + FRAME, 4).is_null());
    }
}

/// The translated pass on `c`: what the plain hook leaves for the same case, run on a fresh copy of it.
fn translated(base: u64, empty: bool) -> State {
    let mut lifted = case(base, "1", empty);
    assert_eq!(fire(COUNTER.1, &mut lifted), 1);
    state(base, &lifted)
}
fn put_state(base: u64, c: &mut Ctx, s: &State) {
    fake::write(base, &s.0[..0x1000]);
    fake::write(base + 0x1000, &s.0[0x1000..]);
    (c.x, c.vreg, c.fpsr, c.n, c.z, c.c, c.v) = (s.1, s.2, s.3, s.4, s.5, s.6, s.7);
}

#[test]
fn check_mode_predicts_writes_nothing_and_compares_at_the_way_out() {
    let _lock = TEST.lock().unwrap();
    for base in BASES {
        for empty in [false, true] {
            let lifted = translated(base, empty);
            let mut c = case(base, "check", empty);
            let before = state(base, &c);
            let checks = stats::stretch_checks(COUNTER.0);
            assert_eq!(fire(COUNTER.1, &mut c), 0);
            assert!(state(base, &c) == before, "check mode writes nothing at the jump");
            assert!(fake::marks().is_empty());
            put_state(base, &mut c, &lifted);
            assert_eq!(fire(END_SITE, &mut c), 0);
            // Reached again once a viewer: compared once.
            assert_eq!(fire(END_SITE, &mut c), 0);
            assert_eq!(stats::stretch_checks(COUNTER.0), [checks[0] + 1, checks[1] + 1, checks[2]]);
            assert!(!fake::log_lines().iter().any(|(_, s)| s.contains("MISMATCH")));
        }
    }
}

unsafe extern "C" fn drops_the_mark_word(call: &Call, out: &mut Answer, reason: &mut i32) -> i32 {
    // SAFETY: the hook's own arguments, as the real kernel takes them.
    let answered = unsafe { bounds_rotloops(call, out, reason) };
    out.marks_written = 0;
    answered
}
unsafe extern "C" fn rounds_the_radius(call: &Call, out: &mut Answer, reason: &mut i32) -> i32 {
    // SAFETY: as above.
    let answered = unsafe { bounds_rotloops(call, out, reason) };
    out.radius ^= 1;
    answered
}

#[test]
fn planted_faults_and_lifted_differences_are_caught_in_check_mode() {
    let _lock = TEST.lock().unwrap();
    let base = BASES[0];
    let faults: [(Kernel, &[&str]); 2] = [
        (drops_the_mark_word, &["object stores (mark word) word at +0x0"]),
        (rounds_the_radius, &["v8 host", "frame (SP) word at +0xa8", "frame (SP) word at +0x98c"]),
    ];
    for (kernel, expected) in faults {
        let lifted = translated(base, false);
        let mut c = case(base, "check", false);
        KERNEL.set(kernel);
        fire(COUNTER.1, &mut c);
        KERNEL.set(bounds_rotloops);
        let checks = stats::stretch_checks(COUNTER.0);
        put_state(base, &mut c, &lifted);
        fire(END_SITE, &mut c);
        assert_eq!(stats::stretch_checks(COUNTER.0), [checks[0], checks[1] + 1, checks[2] + 1]);
        let logs = fake::log_lines();
        for name in expected {
            assert!(logs.iter().any(|(_, s)| s.contains(&format!("MISMATCH {name}"))), "{name}: {logs:?}");
        }
    }
    // The lift's own differences: a pointer passing through, a counter, the frame pointer, FPSR, a frame byte.
    let lifted = translated(base, false);
    let mut c = case(base, "check", false);
    fire(COUNTER.1, &mut c);
    put_state(base, &mut c, &lifted);
    c.x[22] ^= 1;
    c.x[27] ^= 1;
    c.x[29] ^= 1;
    c.vreg[ZERO][1] ^= 1;
    c.fpsr ^= 1;
    fake::write(base + SP + 0x500, &[0x11]);
    fire(END_SITE, &mut c);
    let logs = fake::log_lines();
    for name in ["x22 host", "x27 host", "x29 host", "v14 host", "FPSR host", "frame (SP) word at +0x500"] {
        assert!(logs.iter().any(|(_, s)| s.contains(&format!("MISMATCH {name}"))), "{name}");
    }
}

#[test]
fn a_prediction_left_pending_stays_not_compared_and_another_thread_does_not_take_it() {
    let _lock = TEST.lock().unwrap();
    let base = BASES[0];
    let checks = stats::stretch_checks(COUNTER.0);
    let mut c = case(base, "check", false);
    // A second entry before the way out drops the first prediction.
    fire(COUNTER.1, &mut c);
    fire(COUNTER.1, &mut c);
    // Another guest context's way out leaves this one's prediction.
    let mut other = Ctx::zeroed();
    fire(END_SITE, &mut other);
    assert_eq!(stats::stretch_checks(COUNTER.0), [checks[0] + 2, checks[1], checks[2]]);
    crate::end();
    let lines = fake::log_lines();
    let line = lines.iter().rev().find(|(_, s)| s.contains("objectSphere: calls")).expect("a bounds line").1.clone();
    assert!(line.contains(" not compared "), "{line}");
}

#[test]
fn modes_install_the_jump_and_only_check_mode_its_way_out() {
    let _lock = TEST.lock().unwrap();
    // Unwired: no site rows (an off site still costs the lift a flag check), and nothing installed in any mode.
    for site in [COUNTER.1, END_SITE] {
        assert!(SiteId::by_name(site).is_none(), "{site} would add a flag check to the lift");
    }
    let installed = || crate::callbacks().into_iter().map(|(n, _)| n).collect::<Vec<_>>();
    let names = || crate::unwired_callbacks().into_iter().map(|(n, _)| n).collect::<Vec<_>>();
    setup("0", BASES[0]);
    assert!(names().is_empty());
    setup("1", BASES[0]);
    assert!(names().contains(&COUNTER.1) && !names().contains(&END_SITE));
    assert!(!installed().contains(&COUNTER.1));
    setup("check", BASES[0]);
    assert!(names().contains(&COUNTER.1) && names().contains(&END_SITE));
    assert!(!installed().contains(&COUNTER.1) && !installed().contains(&END_SITE));
    // HOS_AB: the native pass is switched off between calls.
    let mut c = case(BASES[0], "1", false);
    fake::set_switch("HOS_AB", "HOS_NATIVE_BOUNDS=0,3,60");
    fake::set_ab("HOS_NATIVE_BOUNDS", Some(0));
    assert_eq!(fire(COUNTER.1, &mut c), 0);
    fake::set_ab("HOS_NATIVE_BOUNDS", Some(1));
    assert_eq!(fire(COUNTER.1, &mut c), 1);
    // The counts at the end: a line for the piece and its declines.
    let mut c = case(BASES[0], "1", false);
    c.fpcr |= 1 << 22;
    assert_eq!(fire(COUNTER.1, &mut c), 0);
    crate::end();
    let lines = fake::log_lines();
    assert!(lines.iter().any(|(_, s)| s.contains("objectSphere: calls")));
    assert!(lines.iter().any(|(_, s)| s.contains("bounds declines objectSphere") && s.contains("FPCR")));
}

unsafe extern "C" fn seen_pass(call: &Call, out: &mut Answer, reason: &mut i32) -> i32 {
    crate::tests::SEEN.set(native_hook::fp::mxcsr());
    // SAFETY: the hook's own arguments, as the real kernel takes them.
    unsafe { bounds_rotloops(call, out, reason) }
}

#[cfg(target_arch = "x86_64")]
#[test]
fn object_sphere_kernel_enters_at_guest_fz_and_keeps_every_incoming_flag() {
    use crate::tests::{AtWord, GAME_WORD, SEEN};
    use native_hook::fp::{DEFAULT, FLUSH, mxcsr};
    let _lock = TEST.lock().unwrap();
    KERNEL.set(seen_pass);
    let base = BASES[0];
    for (fz, expected) in [(false, DEFAULT), (true, FLUSH)] {
        let mut ordinary = None;
        for flags in 0..64 {
            let word = if flags % 2 == 0 { DEFAULT } else { FLUSH } | flags;
            let mut c = case(base, "1", false);
            c.fpcr = u64::from(fz) << 24;
            SEEN.set(0);
            let at = AtWord::set(word);
            let answered = fire(COUNTER.1, &mut c);
            let after = mxcsr();
            drop(at);
            assert_eq!(answered, 1, "FZ {fz}, flags {flags:#x}");
            assert_eq!(SEEN.get(), expected | flags);
            assert_eq!(after & !0x3f, word & !0x3f);
            assert_eq!(after & flags, flags);
            let got = (fake::marks(), state(base, &c));
            assert!(ordinary.get_or_insert_with(|| got.clone()) == &got);
        }
    }
    KERNEL.set(bounds_rotloops);
    // The FZ boundary class is declined at the game thread's word too, nothing written.
    let mut c = case(base, "1", false);
    c.fpcr = 1 << 24;
    f32s(base + ENT + E_SCALE, &[f32::from_bits(0x00ff_ffff)]);
    let at = AtWord::set(GAME_WORD);
    let answered = fire(COUNTER.1, &mut c);
    drop(at);
    assert_eq!(answered, 0);
    assert!(fake::marks().is_empty());
}
