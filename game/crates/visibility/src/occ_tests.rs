//! The occlusion stretches' hooks on the stand-in host, game-free: made-up inputs whose outcome the spec decides (a
//! plane that culls the boxes whose minimum x is positive, flag words that skip the depth tests), at the bottom of the
//! guest heap and just below the window's top.

use core::ffi::c_int;
use core::sync::atomic::Ordering::Relaxed;
use std::sync::Mutex;

use game_sites::{Handler, SiteId};
use host_sys::{Ctx, fake};

use crate::layout::{
    BOX_TEST, OCC_BOXES, OCC_COUNT, OCC_CURSOR, OCC_FLAGS_CELL, OCC_HALF, OCC_INDEX, OCC_JOB, OCC_PROJECTION,
    OCC_RECORD_BYTES, OCC_RECORDS, OCC_RECORDS_AT, OCC_RECORDS_COUNTER, OCC_RELOAD, OCC_RELOAD_REG, OCC_TAG, OCC_VIEW,
    OCC_VOLUME, OCC_VOLUME_SLOT, VIEW_PROJECTION,
};
use crate::occloops::{
    self, BoxesCall, BoxesKernel, BoxesOut, RECORDS_BYTES, RecordsKernel, RecordsOut, TEST_KERNELS, TEST_NO_COPY,
    vis_occ_boxes, vis_occ_records,
};
use crate::{Mode, callbacks, end, occ_stats};

const HEAP: u64 = 1 << 36;
const TOP: u64 = (1 << 39) - ARENA as u64;
const ARENA: usize = 0x10000;
const FPCR_FZ: u64 = 1 << 24;
const FPCR_DN: u64 = 1 << 25;

static LOCK: Mutex<()> = Mutex::new(());

/// Runs `f` alone, on a thread of its own (its stand-in host, its counts, joined before the next test), in mode `m`,
/// with no code patched.
fn alone(m: Mode, f: impl FnOnce() + Send + 'static) {
    let _guard = LOCK.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
    let run = std::thread::spawn(move || {
        fake::reset();
        host_sys::info::set_exefs_writes(Some(Vec::new()));
        occloops::forget_stock();
        occloops::MODE.store(m as u8, Relaxed);
        occ_stats::reset();
        f();
    });
    if let Err(e) = run.join() {
        std::panic::resume_unwind(e);
    }
}

/// The site's callback, as `callbacks()` gives it, run on `raw`.
fn run(site: &str, raw: &mut Ctx) -> i32 {
    let f = callbacks().into_iter().find(|&(s, _)| s == site).unwrap_or_else(|| panic!("no callback for {site}")).1;
    Handler::Fn(f).run_for_test(SiteId::by_name(site).expect("the site's row"), raw)
}

fn log_has(text: &str) -> bool {
    fake::log_lines().iter().any(|(_, line)| line.contains(text))
}

/// A box loop's call at `base`: the view, the volume (one plane, x >= 0 away), the boxes (box `i` kept by the plane
/// when `kept[i]`), every flag word set (visible without the depth tests), the cursor's room, the frame.
struct Boxes {
    view: u64,
    volume: u64,
    boxes: u64,
    cell: u64,
    cursor: u64,
    sp: u64,
    n: usize,
}

const TAG: u64 = 0x5555_0000_0000_beef;
const RELOAD: u32 = 0x1234_5678;

impl Boxes {
    fn new(base: u64, kept: &[bool]) -> Self {
        fake::map(base, ARENA);
        let b = Boxes {
            view: base + 0x1000,
            volume: base + 0x2000,
            boxes: base + 0x3000,
            cell: base + 0x4000,
            cursor: base + 0x5000,
            sp: base + 0x8000,
            n: kept.len(),
        };
        // the volume: no box of its own, one plane (1, 0, 0, 0) at distance 0
        fake::write_u32(b.volume + 0xe0, 1);
        fake::write(b.volume + 0x20, &1.0_f32.to_le_bytes());
        for (i, &k) in kept.iter().enumerate() {
            let x = if k { -1.0_f32 } else { 1.0 };
            let at = b.boxes + 32 * i as u64;
            fake::write(at, &x.to_le_bytes());
            fake::write(at + 16, &(x + 1.0).to_le_bytes());
        }
        let table = b.cell + 0x100;
        fake::write_u64(b.cell, table);
        for i in 0..kept.len() as u64 {
            fake::write_u32(table + 8 * i + 4, 0x8000_0000);
        }
        fake::write(b.cursor, &[0xcc; 0x100]);
        for (at, v) in [
            (OCC_PROJECTION, b.view + VIEW_PROJECTION),
            (OCC_TAG, TAG),
            (OCC_CURSOR, b.cursor),
            (OCC_FLAGS_CELL, b.cell),
            (OCC_VOLUME_SLOT, b.volume),
        ] {
            fake::write_u64(b.sp + at, v);
        }
        fake::write_u32(b.sp + OCC_RELOAD, RELOAD);
        b
    }

    /// The registers at the loop's way in, noise in the rest.
    fn ctx(&self) -> Ctx {
        let mut raw = noise();
        raw.x[OCC_VIEW] = self.view;
        raw.x[OCC_COUNT] = self.n as u64;
        raw.x[OCC_VOLUME] = self.volume;
        raw.x[OCC_INDEX] = 0;
        raw.x[OCC_BOXES] = self.boxes;
        raw.x[31] = self.sp;
        raw.vreg[OCC_HALF] = [u64::from(0.5_f32.to_bits()) | 0xdead_0000_0000, 7];
        raw
    }

    /// The run records the spec gives for `kept` (each run's first box, its length, the tag).
    fn records(kept: &[bool]) -> Vec<u8> {
        let mut out = Vec::new();
        let mut i = 0;
        while i < kept.len() {
            if !kept[i] {
                i += 1;
                continue;
            }
            let mut j = i + 1;
            while j < kept.len() && kept[j] {
                j += 1;
            }
            for v in [i as u16, (j - i) as u16, TAG as u16] {
                out.extend_from_slice(&v.to_le_bytes());
            }
            i = j + 1;
        }
        out
    }

    /// What the lifted loop leaves, from `kept` (a stand-in for the lift in check mode's tests).
    fn lift(&self, raw: &mut Ctx, kept: &[bool]) {
        let rec = Self::records(kept);
        if !rec.is_empty() {
            fake::write(self.cursor, &rec);
            fake::write_u64(self.sp + OCC_CURSOR, self.cursor + rec.len() as u64);
        }
        raw.x[OCC_RELOAD_REG] = u64::from(RELOAD);
    }
}

fn noise() -> Ctx {
    let mut raw = Ctx::zeroed();
    for (i, v) in raw.x.iter_mut().enumerate() {
        *v = 1000 + i as u64;
    }
    for (i, v) in raw.vreg.iter_mut().enumerate() {
        *v = [2000 + i as u64, 3000 + i as u64];
    }
    raw.fpcr = FPCR_FZ;
    raw.fpsr = 1 << 27;
    raw.n = 1;
    raw.c = 1;
    raw
}

/// Every register of `raw` as `before`, but the x registers in `changed` (number, value).
fn regs_as(before: &Ctx, raw: &Ctx, changed: &[(usize, u64)]) {
    let mut x = before.x;
    for &(r, v) in changed {
        x[r] = v;
    }
    assert_eq!(raw.x, x);
    assert_eq!(raw.vreg, before.vreg);
    assert_eq!((raw.fpcr, raw.fpsr, raw.n, raw.z, raw.c, raw.v), (before.fpcr, before.fpsr, 1, 0, 1, 0));
}

fn copy_ctx(raw: &Ctx) -> Ctx {
    let mut c = Ctx::zeroed();
    c.x = raw.x;
    c.vreg = raw.vreg;
    c.fpcr = raw.fpcr;
    c.fpsr = raw.fpsr;
    c.n = raw.n;
    c.z = raw.z;
    c.c = raw.c;
    c.v = raw.v;
    c
}

#[test]
fn box_loop_answers_at_both_ends_of_the_guest_heap() {
    alone(Mode::On, || {
        let kept = [true, true, false, true, false, false, true];
        for base in [HEAP, TOP] {
            let b = Boxes::new(base, &kept);
            let mut raw = b.ctx();
            let before = copy_ctx(&raw);
            let marks = fake::marks().len();
            assert_eq!(run("visibility.occBoxes", &mut raw), 1, "at {base:#x}");
            let rec = Boxes::records(&kept);
            assert_eq!(rec.len(), 18);
            assert_eq!(fake::read(b.cursor, 0x100)[..18], rec[..]);
            assert!(fake::read(b.cursor + 18, 0x100 - 18).iter().all(|&v| v == 0xcc), "past the records");
            assert_eq!(u64::from_le_bytes(fake::read(b.sp + OCC_CURSOR, 8).try_into().unwrap()), b.cursor + 18);
            regs_as(&before, &raw, &[(OCC_RELOAD_REG, u64::from(RELOAD))]);
            assert_eq!(fake::marks()[marks..], [(b.cursor, 18), (b.sp + OCC_CURSOR, 8)]);
        }
        end();
        assert!(log_has("occlusion boxes: calls 2 (native 2, declined 0)"));
    });
}

#[test]
fn box_loop_with_no_visible_box_stores_nothing() {
    alone(Mode::On, || {
        let kept = [false, false, false];
        let b = Boxes::new(HEAP, &kept);
        let mut raw = b.ctx();
        let before = copy_ctx(&raw);
        let mem = fake::read(HEAP, ARENA);
        assert_eq!(run("visibility.occBoxes", &mut raw), 1);
        assert_eq!(fake::read(HEAP, ARENA), mem);
        regs_as(&before, &raw, &[(OCC_RELOAD_REG, u64::from(RELOAD))]);
        assert!(fake::marks().is_empty());
    });
}

#[test]
fn box_loop_declines_leave_everything() {
    alone(Mode::On, || {
        let kept = [true, false, true];
        let b = Boxes::new(HEAP, &kept);
        type Change = fn(&Boxes, &mut Ctx);
        let cases: [(&str, Change); 9] = [
            ("guest FPCR", |_, r| r.fpcr = FPCR_FZ | FPCR_DN),
            ("set-up values", |_, r| r.x[OCC_INDEX] = 1),
            ("set-up values", |_, r| r.x[OCC_VOLUME] += 0x20),
            ("box count", |_, r| r.x[OCC_COUNT] = 0),
            ("box count", |_, r| r.x[OCC_COUNT] = 0x1_0000),
            ("frame range", |_, r| r.x[31] = 0x10),
            // (a record due at a null cursor: the routine calls out)
            ("null cursor (kernel)", |b, _| fake::write_u64(b.sp + OCC_CURSOR, 0)),
            // (the volume's plane count on a page no one mapped)
            ("range (kernel)", |b, r| {
                r.x[OCC_VOLUME] = HEAP + 0x10_0000;
                fake::write_u64(b.sp + OCC_VOLUME_SLOT, HEAP + 0x10_0000);
            }),
            // (the records over the volume the loop reads)
            ("records over what the loop reads (kernel)", |b, _| fake::write_u64(b.sp + OCC_CURSOR, b.volume + 0xdc)),
        ];
        for (why, set) in cases {
            let saved = fake::read(HEAP, ARENA);
            let mut raw = b.ctx();
            set(&b, &mut raw);
            let before = copy_ctx(&raw);
            let mem = fake::read(HEAP, ARENA);
            assert_eq!(run("visibility.occBoxes", &mut raw), 0, "{why}");
            assert_eq!(fake::read(HEAP, ARENA), mem, "{why}");
            regs_as(&before, &raw, &[]);
            fake::write(HEAP, &saved);
        }
        assert!(fake::marks().is_empty());
        // the code patched (the box test the loop calls): stands aside
        host_sys::info::set_exefs_writes(Some(vec![(BOX_TEST + 0x10, BOX_TEST + 0x14)]));
        occloops::forget_stock();
        let mut raw = b.ctx();
        assert_eq!(run("visibility.occBoxes", &mut raw), 0);
        // the build's patches unknown: the same
        host_sys::info::set_exefs_writes(None);
        occloops::forget_stock();
        assert_eq!(run("visibility.occBoxes", &mut raw), 0);
        host_sys::info::set_exefs_writes(Some(Vec::new()));
        occloops::forget_stock();
        // HOS_AB's side off
        fake::set_ab("HOS_NATIVE_VISIBILITY", Some(0));
        assert_eq!(run("visibility.occBoxes", &mut raw), 0);
        fake::set_ab("HOS_NATIVE_VISIBILITY", None);
        assert_eq!(run("visibility.occBoxes", &mut raw), 1);
        end();
        for line in [
            "occlusion boxes: calls 13 (native 1, declined 12)",
            "guest FPCR call: calls 1",
            "set-up values call: calls 2",
            "box count call: calls 2",
            "frame range call: calls 1",
            "null cursor (kernel): calls 1",
            "range (kernel): calls 1",
            "records over what the loop reads (kernel): calls 1",
            "code patched call: calls 2",
            "HOS_AB side off call: calls 1",
        ] {
            assert!(log_has(line), "{line}: {:?}", fake::log_lines());
        }
    });
}

#[test]
fn box_loop_declines_records_into_the_game_image() {
    alone(Mode::On, || {
        let b = Boxes::new(HEAP, &[true]);
        fake::set_image_span(b.cursor, b.cursor + 0x1000);
        let mut raw = b.ctx();
        let mem = fake::read(HEAP, ARENA);
        assert_eq!(run("visibility.occBoxes", &mut raw), 0);
        assert_eq!(fake::read(HEAP, ARENA), mem);
        end();
        assert!(log_has("store (kernel): calls 1"));
    });
}

#[test]
fn frame_records_are_set_at_both_ends_of_the_guest_heap() {
    alone(Mode::On, || {
        let mut want = RecordsOut { bytes: [0; RECORDS_BYTES] };
        // SAFETY: a writable local of the kernel's layout.
        assert_eq!(unsafe { vis_occ_records(&mut want) }, 1);
        for base in [HEAP, TOP] {
            fake::map(base, ARENA);
            let sp = base + 0x8000;
            fake::write(sp, &[0xa5; 0x900]);
            let mut raw = noise();
            raw.x[31] = sp;
            let before = copy_ctx(&raw);
            assert_eq!(run("visibility.occRecords", &mut raw), 1);
            let got = fake::read(sp + OCC_RECORDS_AT, RECORDS_BYTES);
            for r in 0..OCC_RECORDS {
                let at = r * OCC_RECORD_BYTES;
                assert_eq!(got[at..at + 45], want.bytes[at..at + 45], "record {r}");
                assert_eq!(got[at + 48..at + 52], want.bytes[at + 48..at + 52], "record {r}");
                assert_eq!(got[at + 45..at + 48], [0xa5; 3], "record {r}: bytes it keeps");
                assert_eq!(got[at + 52..at + 56], [0xa5; 4], "record {r}: bytes it keeps");
            }
            assert!(fake::read(sp, OCC_RECORDS_AT as usize).iter().all(|&v| v == 0xa5));
            assert!(fake::read(sp + OCC_RECORDS_AT + RECORDS_BYTES as u64, 0x10).iter().all(|&v| v == 0xa5));
            regs_as(&before, &raw, &[(OCC_RECORDS_COUNTER, 0)]);
            assert_eq!(fake::marks().last(), Some(&(sp + OCC_RECORDS_AT, RECORDS_BYTES as u64)));
        }
    });
}

#[test]
fn frame_records_decline_where_they_cannot_be_stored() {
    alone(Mode::On, || {
        fake::map(HEAP, ARENA);
        let sp = HEAP + 0x8000;
        let mut raw = noise();
        raw.x[31] = sp;
        let before = copy_ctx(&raw);
        let mem = fake::read(HEAP, ARENA);
        fake::set_image_span(sp + 0x200, sp + 0x300);
        assert_eq!(run("visibility.occRecords", &mut raw), 0);
        fake::set_image_span(0, 0);
        raw.x[31] = HEAP + ARENA as u64 - 0x100;
        assert_eq!(run("visibility.occRecords", &mut raw), 0);
        raw.x[31] = sp;
        host_sys::info::set_exefs_writes(Some(vec![(OCC_JOB + 0x110, OCC_JOB + 0x114)]));
        occloops::forget_stock();
        assert_eq!(run("visibility.occRecords", &mut raw), 0);
        assert_eq!(fake::read(HEAP, ARENA), mem);
        regs_as(&before, &raw, &[]);
        end();
        assert!(log_has("frame records: calls 3 (native 0, declined 3)"));
        assert!(log_has("store range call: calls 2"));
        assert!(log_has("code patched call: calls 1"));
    });
}

/// A box loop that drops every record (the planted fault: a write left out).
unsafe extern "C" fn drops_records(call: *const BoxesCall, out: *mut BoxesOut, why: *mut c_int) -> c_int {
    // SAFETY: the hook's own arguments, passed on.
    let done = unsafe { vis_occ_boxes(call, out, why) };
    if done != 0 {
        // SAFETY: the kernel just filled it.
        unsafe {
            (*out).runs = 0;
            (*out).cursor = (*call).cursor;
        }
    }
    done
}

/// Frame records with one byte wrong (the planted fault).
unsafe extern "C" fn flips_a_record(out: *mut RecordsOut) -> c_int {
    // SAFETY: the hook's own argument, passed on.
    let done = unsafe { vis_occ_records(out) };
    // SAFETY: as above.
    unsafe { (*out).bytes[5 * OCC_RECORD_BYTES + 27] ^= 1 };
    done
}

#[test]
fn check_mode_compares_the_box_loop_and_catches_a_planted_fault() {
    alone(Mode::Check, || {
        let kept = [false, true, true, false, true];
        let b = Boxes::new(HEAP, &kept);
        for fault in [false, true, false] {
            if fault {
                TEST_KERNELS.set((drops_records as BoxesKernel, vis_occ_records as RecordsKernel));
            } else {
                TEST_KERNELS.set((vis_occ_boxes as BoxesKernel, vis_occ_records as RecordsKernel));
            }
            let saved = fake::read(HEAP, ARENA);
            let mut raw = b.ctx();
            assert_eq!(run("visibility.occBoxes", &mut raw), 0, "check mode: the lifted loop runs");
            assert_eq!(fake::read(HEAP, ARENA), saved, "the kernel wrote only copies");
            b.lift(&mut raw, &kept);
            assert_eq!(run("visibility.occBoxesEnd", &mut raw), 0);
            // (the first mismatch is said once)
            assert_eq!(fake::log_lines().len(), usize::from(fault || log_has("MISMATCH")), "fault {fault}");
            fake::write(HEAP, &saved);
        }
        // the lifted loop's x6 or a register that lives through it differing; another frame's way out (not this
        // call's) before its own; registers the job writes again before it reads them (not compared)
        let changes: [fn(&mut Ctx); 4] = [
            |r| r.x[OCC_RELOAD_REG] ^= 1,
            |r| r.vreg[8][0] ^= 1,
            |r| {
                r.x[31] += 0x10;
                assert_eq!(run("visibility.occBoxesEnd", r), 0);
                r.x[31] -= 0x10;
            },
            |r| {
                r.x[20] ^= 1;
                r.vreg[9][1] ^= 1;
            },
        ];
        for change in changes {
            let saved = fake::read(HEAP, ARENA);
            let mut raw = b.ctx();
            assert_eq!(run("visibility.occBoxes", &mut raw), 0);
            b.lift(&mut raw, &kept);
            change(&mut raw);
            assert_eq!(run("visibility.occBoxesEnd", &mut raw), 0);
            fake::write(HEAP, &saved);
        }
        end();
        assert!(log_has("occlusion boxes: calls 7 (native 0, declined 0), compared 7, not compared 0, MISMATCHES 3"));
        assert!(!log_has("v8 low"), "only the first mismatch is said");
        assert!(log_has("occlusion boxes MISMATCH (the first; the lifted result kept): run records byte 0"));
    });
}

#[test]
fn check_mode_compares_the_frame_records_and_catches_a_planted_fault() {
    alone(Mode::Check, || {
        fake::map(HEAP, ARENA);
        let sp = HEAP + 0x8000;
        fake::write(sp, &[0x3c; 0x900]);
        let mut want = RecordsOut { bytes: [0; RECORDS_BYTES] };
        // SAFETY: a writable local of the kernel's layout.
        let _ = unsafe { vis_occ_records(&mut want) };
        // (the lifted loop: the records' bytes, x8 at 0, x9 to x13 its own)
        let lift = |raw: &mut Ctx| {
            for r in 0..OCC_RECORDS {
                for (lo, hi) in [(0, 45), (48, 52)] {
                    let at = r * OCC_RECORD_BYTES;
                    fake::write(sp + OCC_RECORDS_AT + (at + lo) as u64, &want.bytes[at + lo..at + hi]);
                }
            }
            raw.x[OCC_RECORDS_COUNTER] = 0;
            for r in 9..14 {
                raw.x[r] = 0x77;
            }
        };
        for (fault, extra) in [(false, None), (true, None), (false, Some(47_usize)), (false, Some(4000))] {
            TEST_KERNELS.set((
                vis_occ_boxes as BoxesKernel,
                if fault { flips_a_record } else { vis_occ_records } as RecordsKernel,
            ));
            let saved = fake::read(HEAP, ARENA);
            let mut raw = noise();
            raw.x[31] = sp;
            assert_eq!(run("visibility.occRecords", &mut raw), 0);
            assert_eq!(fake::read(HEAP, ARENA), saved);
            lift(&mut raw);
            if let Some(at) = extra {
                // (the lifted code writing a byte the records keep, or a byte past them in the frame)
                let a = sp + OCC_RECORDS_AT + at as u64;
                let v = fake::read(a, 1)[0];
                fake::write(a, &[v ^ 0x40]);
            }
            assert_eq!(run("visibility.occRecordsEnd", &mut raw), 0);
            fake::write(HEAP, &saved);
        }
        end();
        // (the byte past the records is outside every region the stretch can write: it is not compared)
        assert!(log_has("frame records: calls 4 (native 0, declined 0), compared 4, not compared 0, MISMATCHES 2"));
        assert!(log_has("frame records MISMATCH (the first; the lifted result kept): frame records byte 307"));
    });
}

#[test]
fn check_mode_counts_answers_it_could_not_compare() {
    alone(Mode::Check, || {
        let kept = [true];
        let b = Boxes::new(HEAP, &kept);
        // a copy that cannot be made
        TEST_NO_COPY.set(true);
        let mut raw = b.ctx();
        assert_eq!(run("visibility.occBoxes", &mut raw), 0);
        TEST_NO_COPY.set(false);
        assert_eq!(run("visibility.occBoxesEnd", &mut raw), 0);
        // an answer whose way out never comes: the next entry finds it waiting
        let mut raw = b.ctx();
        assert_eq!(run("visibility.occBoxes", &mut raw), 0);
        let mut raw = b.ctx();
        assert_eq!(run("visibility.occBoxes", &mut raw), 0);
        b.lift(&mut raw, &kept);
        assert_eq!(run("visibility.occBoxesEnd", &mut raw), 0);
        // the way out reached with nothing waiting (the empty part's skip): nothing compared
        assert_eq!(run("visibility.occBoxesEnd", &mut raw), 0);
        // an answer left waiting when its thread ends
        let mut raw = b.ctx();
        assert_eq!(run("visibility.occBoxes", &mut raw), 0);
        // a declined call
        let mut raw = b.ctx();
        raw.fpcr |= FPCR_DN;
        assert_eq!(run("visibility.occBoxes", &mut raw), 0);
        end();
        assert!(log_has("occlusion boxes: calls 5 (native 0, declined 1), compared 1, not compared 3, MISMATCHES 0"));
    });
}

#[test]
fn counts_reach_the_close_from_live_and_ended_threads() {
    alone(Mode::On, || {
        let worker = std::thread::spawn(|| {
            host_sys::info::set_exefs_writes(Some(Vec::new()));
            let b = Boxes::new(HEAP, &[true]);
            let mut raw = b.ctx();
            assert_eq!(run("visibility.occBoxes", &mut raw), 1);
            raw = b.ctx();
            raw.fpcr = FPCR_DN;
            assert_eq!(run("visibility.occBoxes", &mut raw), 0);
        });
        worker.join().unwrap();
        fake::map(HEAP, ARENA);
        let mut raw = noise();
        raw.x[31] = HEAP + 0x8000;
        assert_eq!(run("visibility.occRecords", &mut raw), 1);
        end();
        assert!(log_has("visibility (native) occlusion boxes: calls 2 (native 1, declined 1); frame records: calls 1"));
        assert!(log_has("visibility declines occlusion boxes: calls 2 (declined 1)"));
        assert!(log_has("visibility declines frame records: calls 1 (declined 0)"));
    });
}

#[test]
fn the_switch_picks_the_callbacks() {
    alone(Mode::Off, || {
        assert!(callbacks().is_empty());
        end();
        assert!(fake::log_lines().is_empty());
    });
    alone(Mode::On, || {
        let names: Vec<_> = callbacks().iter().map(|c| c.0).collect();
        assert_eq!(names, ["visibility.occRecords", "visibility.occBoxes"]);
    });
    alone(Mode::Check, || {
        let names: Vec<_> = callbacks().iter().map(|c| c.0).collect();
        assert_eq!(
            names,
            ["visibility.occRecords", "visibility.occBoxes", "visibility.occRecordsEnd", "visibility.occBoxesEnd"]
        );
        assert!(names.iter().all(|n| SiteId::by_name(n).is_some()));
    });
    let _guard = LOCK.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
    std::thread::spawn(|| {
        fake::reset();
        occloops::MODE.store(0xff, Relaxed);
        fake::set_switch("HOS_NATIVE_VISIBILITY", "0");
        assert_eq!(crate::mode(), Mode::Off);
        occloops::MODE.store(0xff, Relaxed);
        fake::set_switch("HOS_NATIVE_VISIBILITY", "check");
        assert_eq!(crate::mode(), Mode::Check);
        occloops::MODE.store(0xff, Relaxed);
        fake::set_switch("HOS_NATIVE_VISIBILITY", "1");
        assert_eq!(crate::mode(), Mode::On);
    })
    .join()
    .unwrap();
}
