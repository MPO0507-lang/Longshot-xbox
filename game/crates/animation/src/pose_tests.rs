//! The pose stretches' hooks on the stand-in host, game-free: what each site stores and hands back against its kernel
//! on the same bytes, the declines and their reasons (nothing written), the float-mode gate, `HOS_AB`, patched code,
//! check mode's compare at the ways out (and planted faults it must catch: a byte off, a run left out, a register
//! off), and the counts' lines. The data are made up: a list of two curve drivers over cached inputs, a short bone
//! hierarchy; guest memory at 64 GB and just below 2^39. The kernels' exactness against the game's loops is held
//! offline, in an Arm emulator: it needs the game.

use core::ffi::c_int;
use core::sync::atomic::Ordering::Relaxed;

use game_sites::{Handler, SiteId};
use host_sys::Ctx;
use host_sys::fake;

use crate::ffi::{self, PoseScanCall, PoseSumCall, PoseWrite};
use crate::layout::{POSE_SCAN_CODE, POSE_SUM_CODE, SCANS, SUMS};
use crate::pose::{self, ROOM};
use crate::stats::{self, Piece, Reason, S};
use crate::{Mode, test_start};

/// The heap's start (64 GB): the state, the list, the drivers, the skeleton; just below the window's top (2^39): the
/// cache, the flag bytes (what the loops write).
const HEAP: u64 = 1 << 36;
const TOP: u64 = (1 << 39) - 0x1_0000;

const STATE: u64 = HEAP + 0x7000;
const LIST: u64 = HEAP + 0x7100;
const SLOTS: u64 = HEAP + 0x7200;
const DRIVERS: u64 = HEAP + 0x7300;
const KEYS: u64 = HEAP + 0x7600;
const CACHE: u64 = TOP + 0x3000;
const CACHE_FLAGS: u64 = TOP + 0x3200;

const SKEL: u64 = HEAP + 0x8000;
const HIER: u64 = HEAP + 0x8100;
const PARENTS: u64 = HEAP + 0x8200;
const BONE_FLAGS: u64 = TOP + 0x4000;

/// The stack pointer at the sites (the loop's stack is the 4 KiB below it and its frame above).
const SP: u64 = TOP + 0x8000;

fn f32s(v: &[f32]) -> Vec<u8> {
    v.iter().flat_map(|f| f.to_le_bytes()).collect()
}

fn mapped() {
    if host_sys::mem::range(HEAP, 1).is_none() {
        fake::map(HEAP, 0x1_0000);
        fake::map(TOP, 0x1_0000);
    }
}

/// The site's callback run on `c`, as the hook would.
fn run(site: &str, c: &mut Ctx) -> i32 {
    if let Some(&(_, f)) = crate::UNWIRED_POSE.iter().find(|(s, _)| *s == site) {
        // An unwired site has no row, so no id: its callback reads the guest context alone, so the bone site's ID works.
        return Handler::Fn(f).run_for_test(SiteId::by_name("animation.bones").expect("a site of the table"), c);
    }
    let f = crate::callbacks().into_iter().find(|(s, _)| *s == site).unwrap_or_else(|| panic!("{site}: no callback")).1;
    Handler::Fn(f).run_for_test(SiteId::by_name(site).expect("a site of the table"), c)
}

/// A list of two drivers (curve kind 11, one key: the input below the key's position) over bone 0's cached angle
/// input 0.5; the state's cache of two bones, bone 0's inputs filled. Registers as at sum `i`'s site.
fn sum_call(i: usize) -> Ctx {
    mapped();
    fake::write(STATE, &[0u8; 0x70]);
    fake::write_u32(STATE + 0x50, 2);
    fake::write_u64(STATE + 0x58, CACHE);
    fake::write_u32(STATE + 0x60, 2);
    fake::write_u64(STATE + 0x68, CACHE_FLAGS);
    let mut cache = vec![0u8; 0x50];
    cache[..4].copy_from_slice(&0.5f32.to_le_bytes());
    fake::write(CACHE, &cache);
    fake::write(CACHE_FLAGS, &[1, 0]);
    // the list: no link handle, the first segment in the list (two slots, no next), a real list
    fake::write(LIST, &[0u8; 0x70]);
    fake::write_u32(LIST + 0x40, 2);
    fake::write_u64(LIST + 0x48, SLOTS);
    fake::write(LIST + 0x6e, &[1]);
    for d in 0..2u64 {
        let at = DRIVERS + 0x80 * d;
        fake::write_u64(SLOTS + 8 * d, at);
        fake::write(at, &[0u8; 0x80]);
        // its own properties: source bone 0, input kind 1 (angle input 0), a curve of kind 11 with one key
        fake::write(at + 0x60, &[1, 1, 1]);
        fake::write_u32(at + 0x5c, 0);
        fake::write_u32(at + 0x58, 1);
        fake::write_u32(at + 0x40, 11);
        fake::write(at + 0x48, &[4]);
        fake::write_u64(at + 0x50, KEYS + 0x10 * d);
    }
    // (position 1, value 2 or 3, slope in 0.5, slope out 0.25)
    fake::write(KEYS, &f32s(&[1.0, 2.0, 0.5, 0.25, 1.0, 3.0, 0.5, 0.25]));
    let s = &SUMS[i];
    let mut c = Ctx::zeroed();
    for r in 0..31 {
        c.x[r] = 0x5100 + r as u64;
    }
    for r in 0..32 {
        c.vreg[r] = [0x1111_0000_0000_0000 | r as u64, 0x2222_0000_0000_0000 | r as u64];
    }
    (c.x[s.state_x], c.x[s.list_x], c.x[s.count_x]) = (STATE, LIST, 2);
    (c.x[29], c.x[31]) = (SP + 0x260, SP);
    c
}

/// A hierarchy of four bones (parents none, 0, 1, 0), bone 0 changed and marked; registers as at scan `i`'s site,
/// the scan from bone 1 to the id count 4.
fn scan_call(i: usize) -> Ctx {
    mapped();
    fake::write(SKEL, &[0u8; 0x78]);
    fake::write_u64(SKEL + 8, HIER);
    fake::write_u32(SKEL + 0x60, 4);
    fake::write_u64(SKEL + 0x68, BONE_FLAGS);
    fake::write(SKEL + 0x70, &[1]);
    fake::write(HIER, &[0u8; 0x28]);
    fake::write_u32(HIER + 8, 4);
    fake::write_u32(HIER + 0x18, 4);
    fake::write_u64(HIER + 0x20, PARENTS);
    let mut parents = Vec::new();
    for p in [-1i16, 0, 1, 0] {
        parents.extend(p.to_le_bytes());
        parents.extend([0, 0]);
    }
    fake::write(PARENTS, &parents);
    fake::write(BONE_FLAGS, &[4, 0, 8, 0, 0x55]);
    let s = &SCANS[i];
    let mut c = Ctx::zeroed();
    for r in 0..31 {
        c.x[r] = 0x5200 + r as u64;
    }
    (c.x[s.skeleton_x], c.x[s.first_x], c.x[s.count_x]) = (SKEL, 1, 4);
    (c.x[29], c.x[31]) = (SP + 0x260, SP);
    c
}

/// The sum's kernel on the stand-in's bytes at `c` (sum `i`): its sum's bits and runs (`None`: declined).
fn sum_kernel(i: usize, c: &Ctx) -> Option<(u32, Vec<PoseWrite>)> {
    let s = &SUMS[i];
    let mut runs = vec![PoseWrite::default(); ROOM];
    let call = PoseSumCall {
        state: c.x[s.state_x],
        list: c.x[s.list_x],
        count: c.x[s.count_x] as u32,
        fz: crate::fz(c.fpcr),
        stack: c.x[31],
        range: range_for_test,
        store: crate::store_ok,
        writes: runs.as_mut_ptr(),
        room: ROOM as u32,
    };
    let (mut sum, mut n, mut why) = (0, 0, 0);
    (pose::real_sum(&call, &mut sum, &mut n, &mut why) != 0).then(|| (sum, runs[..n as usize].to_vec()))
}

extern "C" fn range_for_test(a: u64, n: u64) -> *const u8 {
    native_hook::mem::host(a, n).map_or(core::ptr::null(), <*mut u8>::cast_const)
}

/// The scan's kernel on the stand-in's bytes at `c` (scan `i`).
fn scan_kernel(i: usize, c: &Ctx) -> Option<Vec<PoseWrite>> {
    let s = &SCANS[i];
    let mut runs = vec![PoseWrite::default(); ROOM];
    let call = PoseScanCall {
        skeleton: c.x[s.skeleton_x],
        first: c.x[s.first_x] as i64,
        count: c.x[s.count_x] as u32,
        stack: c.x[31],
        range: range_for_test,
        store: crate::store_ok,
        writes: runs.as_mut_ptr(),
        room: ROOM as u32,
    };
    let (mut n, mut why) = (0, 0);
    (pose::real_scan(&call, &mut n, &mut why) != 0).then(|| runs[..n as usize].to_vec())
}

/// The bytes the loops may write, as they stand.
fn written() -> (Vec<u8>, Vec<u8>) {
    let mut sum = fake::read(CACHE, 0x50);
    sum.extend(fake::read(CACHE_FLAGS, 2));
    let mut scan = fake::read(BONE_FLAGS, 5);
    scan.extend(fake::read(SKEL + 0x70, 1));
    (sum, scan)
}

/// `runs` laid over the stand-in's bytes.
fn apply(runs: &[PoseWrite]) {
    for w in runs {
        fake::write(w.at, &w.bytes[..w.n as usize]);
    }
}

#[test]
fn the_switch_installs_the_wired_pose_site_and_check_mode_its_way_out() {
    let _g = test_start(Mode::On);
    let on: Vec<&str> = crate::callbacks().iter().map(|(s, _)| *s).collect();
    crate::MODE.store(Mode::Check as u8, Relaxed);
    let check: Vec<&str> = crate::callbacks().iter().map(|(s, _)| *s).collect();
    let unwired: Vec<&str> = crate::UNWIRED_POSE.iter().map(|(s, _)| *s).collect();
    for (i, (s, e)) in pose::SITE_NAMES.into_iter().zip(pose::END_NAMES).enumerate() {
        if pose::WIRED >> i & 1 != 0 {
            assert!(on.contains(&s) && check.contains(&s), "{s}");
            assert!(!on.contains(&e) && check.contains(&e), "{e}: the way out only in check mode");
            assert!(SiteId::by_name(s).is_some() && SiteId::by_name(e).is_some(), "{s}");
        } else {
            // Unwired: no row (an off site still costs the lift a flag check), nothing installed in any mode.
            for n in [s, e] {
                assert!(!on.contains(&n) && !check.contains(&n), "{n}");
                assert!(SiteId::by_name(n).is_none(), "{n} would add a flag check to the lift");
                assert!(unwired.contains(&n), "{n}: its callback kept");
            }
        }
    }
    assert_eq!(pose::ENDS_MISSING.load(Relaxed), 0);
}

#[test]
fn a_sum_hands_back_the_sum_and_the_set_ups_constants_and_nothing_else() {
    let _g = test_start(Mode::On);
    for (i, s) in SUMS.iter().enumerate() {
        let mut c = sum_call(i);
        let entry = (c.x, c.vreg, c.fpsr, c.n, c.z);
        let want = sum_kernel(i, &c);
        let before = written();
        let answered = run(s.name, &mut c);
        if !ffi::kernels_fma() {
            // (a build without FMA: every driver here reaches its curve)
            assert_eq!((answered, want.is_none()), (0, true), "{}", s.name);
            assert_eq!((c.x, c.vreg, written()), (entry.0, entry.1, before), "{}", s.name);
            continue;
        }
        let (sum, runs) = want.expect("the kernel does this call");
        // (1.75 and 2.75: each key's value less half its slope in)
        assert_eq!(sum, 4.5f32.to_bits(), "{}", s.name);
        assert!(runs.is_empty(), "every input cached: nothing to fill");
        assert_eq!(answered, 1, "{}", s.name);
        assert_eq!(written(), before, "{}", s.name);
        let mut v = entry.1;
        v[s.sum_v] = [u64::from(sum), 0];
        for &(r, l) in s.set {
            v[r] = [native_hook::regs::lo64(l[0], l[1]), native_hook::regs::lo64(l[2], l[3])];
        }
        assert_eq!((c.x, c.vreg, c.fpsr, c.n, c.z), (entry.0, v, entry.2, entry.3, entry.4), "{}", s.name);
    }
    assert_eq!(stats::total(Piece::PoseSum, S::Native), if ffi::kernels_fma() { 4 } else { 0 });
}

/// A sum kernel that answers with a fill's two runs (made up: bone 1's angle inputs and its flag byte), as a fill
/// would leave them, so the stores' order and marks are seen whatever the build.
fn filling(call: &PoseSumCall, sum: &mut u32, n: &mut u32, why: &mut c_int) -> c_int {
    // SAFETY: the call's runs, `room` of them.
    let w = unsafe { core::slice::from_raw_parts_mut(call.writes, 2) };
    w[0] = PoseWrite { at: CACHE + 0x28, n: 12, bytes: [0x11; 12] };
    w[1] = PoseWrite { at: CACHE_FLAGS + 1, n: 1, bytes: [1; 12] };
    (*sum, *n, *why) = (0.5f32.to_bits(), 2, 0);
    1
}

#[test]
fn a_sums_runs_are_stored_in_order_and_marked() {
    let _g = test_start(Mode::On);
    pose::KERNELS.set((filling, pose::real_scan));
    let mut c = sum_call(2);
    let marks = fake::marks().len();
    assert_eq!(run("animation.poseSumC", &mut c), 1);
    assert_eq!(fake::read(CACHE + 0x28, 13), [[0x11u8; 12].as_slice(), &[0]].concat());
    assert_eq!(fake::read(CACHE_FLAGS, 2), [1, 1]);
    assert_eq!(fake::marks().len(), marks + 2);
    assert_eq!(c.vreg[8], [u64::from(0.5f32.to_bits()), 0]);
}

#[test]
fn a_scan_stores_the_kernels_runs_and_sets_no_register() {
    let _g = test_start(Mode::On);
    for (i, s) in SCANS.iter().enumerate() {
        let mut c = scan_call(i);
        let entry = (c.x, c.vreg, c.fpsr, c.n, c.z);
        let runs = scan_kernel(i, &c).expect("the kernel does this scan");
        // bones 1 to 3 hang below bone 0: all three become "model transform stale", and the skeleton is not current
        apply(&runs);
        let want = written().1;
        assert_eq!(want, [4, 2, 2, 2, 0x55, 0]);
        scan_call(i);
        assert_eq!(run(s.name, &mut c), 1, "{}", s.name);
        assert_eq!(written().1, want, "{}", s.name);
        assert_eq!((c.x, c.vreg, c.fpsr, c.n, c.z), entry, "{}", s.name);
    }
    assert_eq!(stats::total(Piece::PoseScan, S::Native), 2);
}

#[test]
fn declined_calls_write_nothing_and_count_their_reasons() {
    let _g = test_start(Mode::On);
    let k = Piece::PoseSum;
    let decline = |c: &mut Ctx, site: &str| {
        let entry = (c.x, c.vreg);
        let before = written();
        assert_eq!(run(site, c), 0, "{site}");
        assert_eq!(((c.x, c.vreg), written()), (entry, before), "{site}");
    };
    // the float-mode gate (FPCR other than its default but FZ)
    let mut c = sum_call(0);
    c.fpcr = 1 << 22;
    decline(&mut c, "animation.poseSumA");
    assert_eq!(stats::total_why(k, Reason::Gate), 1);
    // a live link to another list: the kernel's reason
    let mut c = sum_call(1);
    fake::write(LIST + 0x6e, &[0]);
    let entry = HEAP + 0x7800;
    fake::write_u64(LIST + 0x10, HEAP + 0x7900);
    fake::write_u64(LIST + 0x18, entry);
    fake::write_u32(LIST + 0x20, 7);
    fake::write_u64(entry, HEAP + 0x7a00);
    fake::write_u32(entry + 0xc, 7);
    decline(&mut c, "animation.poseSumB");
    assert_eq!(stats::total_why(k, Reason::Kernel(4)), 1, "link");
    // the list outside the window
    let mut c = sum_call(3);
    c.x[24] = 1 << 39;
    decline(&mut c, "animation.poseSumD");
    assert_eq!(stats::total_why(k, Reason::Kernel(1)), 1, "range");
    // the list over the loop's own stack
    let mut c = sum_call(2);
    c.x[31] = LIST + 0x100;
    decline(&mut c, "animation.poseSumC");
    assert_eq!(stats::total_why(k, Reason::Kernel(3)), 1, "alias");
    // a scan whose flag bytes are in the game's image: its runs cannot be stored
    let mut c = scan_call(0);
    let image = HEAP + 0xc000;
    fake::set_image_span(image, image + 0x1000);
    fake::write(image, &[4, 0, 8, 0]);
    fake::write_u64(SKEL + 0x68, image);
    let entry = (c.x, c.vreg);
    assert_eq!(run("animation.poseScanE", &mut c), 0);
    assert_eq!((c.x, c.vreg), entry);
    assert_eq!(stats::total_why(Piece::PoseScan, Reason::Kernel(2)), 1, "store");
    // a marked bone's child whose local transform is stale: the skeleton would rebuild it first
    fake::set_image_span(0, 0);
    let mut c = scan_call(1);
    fake::write(BONE_FLAGS + 1, &[1]);
    let before = written();
    assert_eq!(run("animation.poseScanF", &mut c), 0);
    assert_eq!(written(), before);
    assert_eq!(stats::total_why(Piece::PoseScan, Reason::Kernel(8)), 1, "skeleton");
    assert_eq!(stats::total(k, S::Native) + stats::total(Piece::PoseScan, S::Native), 0);
}

#[test]
fn hos_ab_and_patched_code_run_the_loops_lifted() {
    let _g = test_start(Mode::On);
    fake::set_ab("HOS_NATIVE_ANIMATION", Some(0));
    let mut c = scan_call(0);
    let before = written();
    assert_eq!(run("animation.poseScanE", &mut c), 0);
    assert_eq!(written(), before);
    assert_eq!(stats::total_why(Piece::PoseScan, Reason::Ab), 1);
    fake::set_ab("HOS_NATIVE_ANIMATION", None);
    // a patch of the routine's last byte, of a callee's the sum's kernel stands in for, or a build that says nothing
    // of its patches: lifted; a patch elsewhere: answered
    let sum_last = POSE_SUM_CODE.spans().last().map(|&(a, n)| a + n - 1).expect("a span");
    let (at, n) = POSE_SCAN_CODE.spans()[0];
    assert_eq!(POSE_SUM_CODE.spans()[0], (at, n), "both pieces' routine");
    let fn_end = at + n;
    for (ranges, sum_stock, scan_stock) in [
        (Some(vec![(fn_end - 1, fn_end)]), false, false),
        (Some(vec![(sum_last, sum_last + 1)]), false, true),
        (None, false, false),
        (Some(vec![(fn_end, fn_end + 1)]), true, true),
    ] {
        host_sys::info::set_exefs_writes(ranges);
        POSE_SUM_CODE.forget();
        POSE_SCAN_CODE.forget();
        let mut c = scan_call(1);
        assert_eq!(run("animation.poseScanF", &mut c), i32::from(scan_stock));
        let mut c = sum_call(0);
        assert_eq!(run("animation.poseSumA", &mut c), i32::from(sum_stock && ffi::kernels_fma()));
    }
    assert_eq!(stats::total_why(Piece::PoseSum, Reason::Patched), 3);
    assert_eq!(stats::total_why(Piece::PoseScan, Reason::Patched), 2);
}

/// The lifted loop at a way out, as the test makes it: the answer's bytes and registers (`fault` changes one).
fn lifted_sum(i: usize, c: &mut Ctx, sum: u32) {
    let s = &SUMS[i];
    c.vreg[s.sum_v] = [u64::from(sum), 0];
    for &(r, l) in s.set {
        c.vreg[r] = [native_hook::regs::lo64(l[0], l[1]), native_hook::regs::lo64(l[2], l[3])];
    }
    // (the loop leaves its scratch registers, the upper lanes of what lives through it, the flags otherwise)
    c.x[9] ^= 0x77;
    c.x[20] ^= 0x77;
    c.vreg[s.through_v[0]][1] ^= 0x77;
    c.vreg[31] = [5, 5];
    c.n ^= 1;
}

#[test]
fn check_mode_compares_each_loop_at_its_way_out_and_catches_planted_faults() {
    let _g = test_start(Mode::Check);
    pose::KERNELS.set((filling, pose::real_scan));
    let end = |i: usize| pose::END_NAMES[i];
    let sum_k = |x| stats::total(Piece::PoseSum, x);
    // the lifted sum leaves what the answer would: compared, equal
    let mut c = sum_call(0);
    assert_eq!(run("animation.poseSumA", &mut c), 0, "check mode: the lifted loop runs");
    apply(&[
        PoseWrite { at: CACHE + 0x28, n: 12, bytes: [0x11; 12] },
        PoseWrite { at: CACHE_FLAGS + 1, n: 1, bytes: [1; 12] },
    ]);
    lifted_sum(0, &mut c, 0.5f32.to_bits());
    assert_eq!(run(end(0), &mut c), 0);
    assert_eq!((sum_k(S::Checked), sum_k(S::Mismatch)), (1, 0));
    // planted: a byte the answer writes otherwise; a run it leaves out; the sum; a constant; a register the rest of
    // the routine reads (x21, x29) changed; the low 32 bits of one that lives through; FPCR: each a mismatch
    for fault in 0..8 {
        let mut c = sum_call(0);
        run("animation.poseSumA", &mut c);
        let mut bytes = [0x11u8; 12];
        if fault == 0 {
            bytes[3] = 0x12;
        }
        apply(&[PoseWrite { at: CACHE + 0x28, n: 12, bytes }]);
        if fault != 1 {
            apply(&[PoseWrite { at: CACHE_FLAGS + 1, n: 1, bytes: [1; 12] }]);
        }
        lifted_sum(0, &mut c, 0.5f32.to_bits() ^ u32::from(fault == 2));
        match fault {
            3 => c.vreg[15][0] ^= 1,
            4 => c.x[21] ^= 1,
            5 => c.x[29] ^= 8,
            6 => c.vreg[11][0] ^= 1,
            7 => c.fpcr = 1 << 24,
            _ => {}
        }
        run(end(0), &mut c);
        assert_eq!(sum_k(S::Mismatch), i64::from(fault) + 1, "fault {fault}");
    }
    assert!(
        fake::log_lines().iter().any(|(_, l)| l.contains("in pose sum f_801d99a0: animation.poseSumA: the byte at"))
    );
    // a scan, its runs laid over the lifted loop's bytes; and the real kernel planted with a write dropped
    let scan_k = |x| stats::total(Piece::PoseScan, x);
    let mut c = scan_call(1);
    let runs = scan_kernel(1, &c).expect("the kernel does this scan");
    assert_eq!(run("animation.poseScanF", &mut c), 0);
    apply(&runs);
    assert_eq!(run(end(5), &mut c), 0);
    assert_eq!((scan_k(S::Checked), scan_k(S::Mismatch)), (1, 0));
    pose::KERNELS.set((filling, dropping));
    let mut c = scan_call(1);
    assert_eq!(run("animation.poseScanF", &mut c), 0);
    apply(&runs);
    run(end(5), &mut c);
    assert_eq!(scan_k(S::Mismatch), 1, "a run the kernel leaves out");
    // an answer whose way out does not come (another site entered first), and one left waiting at the close
    pose::KERNELS.set((filling, pose::real_scan));
    let mut c = scan_call(0);
    run("animation.poseScanE", &mut c);
    let mut c = sum_call(3);
    run("animation.poseSumD", &mut c);
    run(end(0), &mut c); // (not its way out)
    let mut c = scan_call(0);
    run("animation.poseScanE", &mut c);
    assert_eq!((scan_k(S::Native), scan_k(S::Checked), scan_k(S::Unchecked), scan_k(S::Pending)), (4, 2, 1, 1));
    crate::end();
    let lines: Vec<String> = fake::log_lines().into_iter().map(|(_, l)| l).collect();
    assert!(
        lines
            .iter()
            .any(|l| l.contains("pose scan f_801d99a0: calls 4, native 4, lifted 0, compared 2, not compared 2")),
        "{lines:?}"
    );
    assert!(
        lines
            .iter()
            .any(|l| l.contains("pose sum f_801d99a0: calls 10, native 10, lifted 0, compared 9, not compared 1")),
        "{lines:?}"
    );
}

/// The real scan kernel, its first run left out (a planted fault).
fn dropping(call: &PoseScanCall, n: &mut u32, why: &mut c_int) -> c_int {
    let done = pose::real_scan(call, n, why);
    if done != 0 && *n > 1 {
        // SAFETY: the call's runs, `*n` of them.
        let w = unsafe { core::slice::from_raw_parts_mut(call.writes, *n as usize) };
        w.copy_within(1.., 0);
        *n -= 1;
    }
    done
}

#[test]
fn a_build_without_a_way_out_compares_nothing_there() {
    let _g = test_start(Mode::Check);
    // (a build of these addresses whose lift placed no way out for the first scan: as the start found it)
    pose::ENDS_MISSING.store(1 << 4, Relaxed);
    let mut c = scan_call(0);
    // The callback reads the guest context alone.
    let id = SiteId::by_name("animation.bones").expect("a site of the table");
    assert_eq!(Handler::Fn(pose::on_scan_e).run_for_test(id, &mut c), 0);
    let s = |x| stats::total(Piece::PoseScan, x);
    assert_eq!((s(S::Native), s(S::Unchecked), s(S::Pending)), (1, 1, 0));
    assert!(pose::PENDING.with_borrow(Option::is_none));
}

#[test]
fn the_close_logs_a_line_and_a_declines_line_for_each_pose_piece() {
    let _g = test_start(Mode::On);
    let mut c = scan_call(0);
    assert_eq!(run("animation.poseScanE", &mut c), 1);
    let mut c = sum_call(0);
    c.fpcr = 1 << 23;
    assert_eq!(run("animation.poseSumA", &mut c), 0);
    crate::end();
    let lines: Vec<String> = fake::log_lines().into_iter().map(|(_, l)| l).collect();
    let all = lines.join("\n");
    assert!(all.contains("pose sum f_801d99a0: calls 1, native 0, lifted 1"), "{all}");
    assert!(all.contains("pose scan f_801d99a0: calls 1, native 1, lifted 0"), "{all}");
    assert!(
        lines.iter().any(|l| l.starts_with("animation declines pose sum f_801d99a0: calls 1 (declined 1)")
            && l.contains("gate: FPCR call: calls 1")),
        "{all}"
    );
    assert!(
        lines.iter().any(|l| l.starts_with("animation declines pose scan f_801d99a0: calls 1 (declined 0)")),
        "{all}"
    );
    assert!(lines.iter().all(|l| l.len() < 1023));
}

#[cfg(target_arch = "x86_64")]
#[test]
fn pose_kernels_enter_at_guest_fz_and_keep_every_incoming_flag() {
    use native_hook::fp::{DEFAULT, FLUSH, mxcsr, set_mxcsr};
    let _g = test_start(Mode::On);
    pose::KERNELS.set((seen_sum, seen_scan));
    let fma = ffi::kernels_fma();
    for (site, sum) in [("animation.poseSumB", true), ("animation.poseScanE", false)] {
        for (fz, expected) in [(false, DEFAULT), (true, FLUSH)] {
            let mut ordinary = None;
            for flags in 0..64 {
                let word = if flags % 2 == 0 { DEFAULT } else { FLUSH } | flags;
                let mut c = if sum { sum_call(1) } else { scan_call(0) };
                if sum && !fma {
                    // Keep both drivers in the sum, with absent source bones so neither needs a curve.
                    fake::write_u32(DRIVERS + 0x5c, u32::MAX);
                    fake::write_u32(DRIVERS + 0x80 + 0x5c, u32::MAX);
                }
                c.fpcr = u64::from(fz) << 24;
                SEEN.set(0);
                let own = mxcsr();
                // SAFETY: a valid word; the thread's own is put back below.
                unsafe { set_mxcsr(word) };
                let answered = run(site, &mut c);
                let after = mxcsr();
                // SAFETY: the thread's own word.
                unsafe { set_mxcsr(own) };
                assert_eq!(answered, 1, "{site}, FZ {fz}, flags {flags:#x}");
                if sum {
                    let bits = if fma { 4.5f32.to_bits() } else { 0 };
                    assert_eq!(c.vreg[SUMS[1].sum_v], [u64::from(bits), 0], "{site}");
                }
                assert_eq!(SEEN.get(), expected | flags, "{site}");
                assert_eq!(after & !0x3f, word & !0x3f, "{site}");
                assert_eq!(after & flags, flags, "{site}");
                let got = (written(), c.vreg);
                assert_eq!(ordinary.get_or_insert_with(|| got.clone()), &got, "{site}");
            }
        }
    }
}

thread_local! {
    static SEEN: core::cell::Cell<u32> = const { core::cell::Cell::new(0) };
}

fn seen_sum(call: &PoseSumCall, sum: &mut u32, n: &mut u32, why: &mut c_int) -> c_int {
    SEEN.set(native_hook::fp::mxcsr());
    pose::real_sum(call, sum, n, why)
}

fn seen_scan(call: &PoseScanCall, n: &mut u32, why: &mut c_int) -> c_int {
    SEEN.set(native_hook::fp::mxcsr());
    pose::real_scan(call, n, why)
}
