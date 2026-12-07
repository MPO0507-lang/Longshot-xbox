//! The pair loop's hooks and the unwired item walk's on the stand-in host, game-free: a small world built by hand (two
//! elements, two bodies, two active records, a pool with room for four pairs), the pairs it files worked out by hand
//! from the kit's spec.
use core::{cell::Cell, ffi::c_void};

use game_sites::SiteId;
use host_sys::{Ctx, fake};

use super::*;
use crate::{
    end,
    tests::{run, setup},
};

const HEAP: u64 = 1 << 36;
const SIZE: u64 = 0x1_0000;
const TOP: u64 = (1 << 39) - SIZE;
const SEED: u64 = 0x5eed_5eed_5eed_5eed;
const ID_1: u32 = 0x11;
const ID_2: u32 = 0x22;
const UNUSABLE: u64 = 0x18;

/// Where the world's records sit, from `base`.
struct World {
    base: u64,
}

impl World {
    fn owner(&self) -> u64 {
        self.base + 0x100
    }
    fn cell(&self) -> u64 {
        self.base + 0x300
    }
    fn pool(&self) -> u64 {
        self.base + 0x400
    }
    fn slots(&self) -> u64 {
        self.base + 0x500
    }
    fn node(&self, i: u64) -> u64 {
        self.base + 0x600 + 0x10 * i
    }
    fn frame(&self) -> u64 {
        self.base + 0x800
    }
    fn elements(&self) -> u64 {
        self.base + 0x900
    }
    fn pair_record(&self, i: u64) -> u64 {
        self.base + 0xa00 + 0x10 * i
    }
    fn body(&self, i: u64) -> u64 {
        self.base + 0xb00 + 0x100 * i
    }
    fn lane_object(&self, i: u64) -> u64 {
        self.base + 0xd00 + 0x40 * i
    }
    fn record(&self, i: u64) -> u64 {
        self.base + 0xe00 + 0x40 * i
    }

    /// The world mapped at `base` as the kernels' window, its records written.
    fn build(base: u64) -> Self {
        let w = Self { base };
        fake::map(base, SIZE as usize);
        set_test_window(Some((base, SIZE)));
        w.write();
        w
    }

    fn write(&self) {
        fake::write_u64(self.owner() + POOL_CELL, self.cell());
        fake::write_u64(self.cell(), self.pool());
        let pool = self.pool();
        fake::write_u32(pool + PAIR_COUNT, 0);
        fake::write_u32(pool + PAIR_COUNT + 4, 4);
        fake::write_u64(pool + PAIR_SLOTS, self.slots());
        fake::write_u64(pool + PAIR_FREE, self.node(0));
        fake::write_u64(self.node(0), self.node(1));
        fake::write_u64(self.node(1), self.node(2));
        fake::write_u64(self.node(2), 0);
        // The current layer 0: the lane block of layer 0, at +0x38 of a body.
        fake::write_u64(self.frame() - CURRENT_LAYER_BELOW_FRAME, 0);
        fake::write_u64(self.elements(), self.pair_record(0));
        fake::write_u64(self.elements() + 8, self.pair_record(1));
        fake::write(self.pair_record(0), &bytes(&[self.body(0), self.body(1)]));
        fake::write(self.pair_record(1), &bytes(&[self.body(1), self.body(0)]));
        fake::write(self.body(0) + 0x38, &bytes(&[self.lane_object(0), self.lane_object(1)]));
        fake::write_u64(self.body(1) + 0x38, self.lane_object(1));
        fake::write_u64(self.lane_object(0) + 0x28, self.record(0));
        fake::write_u64(self.lane_object(1) + 0x28, self.record(1));
        for (i, id) in [(0, ID_1), (1, ID_2)] {
            fake::write_u32(self.record(i) + 0x10, id);
            fake::write(self.record(i) + 0x17, &[2]);
        }
    }

    /// The registers at a head: two elements, lanes 0 and 1 (a lane count of 1, or the first two lane masks clear).
    fn context(&self, other: bool) -> Ctx {
        let mut c = Ctx::zeroed();
        for (i, v) in c.x.iter_mut().enumerate() {
            *v = 0x1000 + i as u64;
        }
        c.x[OWNER] = self.owner();
        c.x[FRAME_POINTER] = self.frame();
        c.x[31] = self.frame() - 0x100;
        c.x[CELL] = self.elements();
        c.x[CELL_BYTES] = 16;
        c.x[LAYER] = 0;
        c.x[PAIR_SEED] = SEED;
        if other {
            for j in 0..LANES {
                c.x[LANE_MASKS + j] = u64::from(j >= 2);
            }
        } else {
            c.x[LANE_COUNT] = 1;
        }
        c.vreg[9] = [7, 8];
        c.fpsr = 0x10;
        c.n = 1;
        c
    }

    /// The world's bytes.
    fn bytes(&self) -> Vec<u8> {
        fake::read(self.base, SIZE as usize)
    }

    /// The world's bytes after the loop's first `elements` elements: element 0 files (1, 2) in node 0, element 1
    /// files (2, 1) in node 1 (lane 1 of each element has no object on one side).
    fn after(&self, before: &[u8], elements: u64) -> Vec<u8> {
        let mut m = before.to_vec();
        let mut put = |at: u64, v: &[u8]| {
            let o = (at - self.base) as usize;
            m[o..o + v.len()].copy_from_slice(v);
        };
        let ids = [[ID_1, ID_2], [ID_2, ID_1]];
        for i in 0..elements {
            let [a, b] = ids[i as usize];
            put(self.node(i), &(u64::from(a) | u64::from(b) << 32).to_le_bytes());
            put(self.slots() + 8 * i, &self.node(i).to_le_bytes());
        }
        put(self.pool() + PAIR_COUNT, &(elements as u32).to_le_bytes());
        put(self.pool() + PAIR_FREE, &self.node(elements).to_le_bytes());
        m
    }
}

fn bytes(words: &[u64]) -> Vec<u8> {
    words.iter().flat_map(|w| w.to_le_bytes()).collect()
}

fn head(other: bool) -> &'static str {
    if other { "glue.pairsOther" } else { "glue.pairs" }
}

/// The registers a hook leaves, but for x8 and x9.
fn kept(c: &Ctx) -> ([u64; 32], [[u64; 2]; 32], u64, u8) {
    let mut x = c.x;
    x[CELL] = 0;
    x[CELL_BYTES] = 0;
    (x, c.vreg, c.fpsr, c.n)
}

fn log() -> String {
    fake::log_lines().into_iter().map(|(_, line)| line).collect::<Vec<_>>().join("\n")
}

#[test]
fn both_heads_answer_at_64_gb_and_at_the_windows_top() {
    for base in [HEAP, TOP] {
        for other in [false, true] {
            let _lock = setup("1");
            let w = World::build(base);
            let before = w.bytes();
            let mut c = w.context(other);
            let given = c.x;
            assert_eq!(run(head(other), &mut c), 1, "{base:#x} {other}");
            assert_eq!(w.bytes(), w.after(&before, 2));
            assert_eq!((c.x, c.vreg, c.fpsr, c.n), (given, w.context(other).vreg, 0x10, 1));
            // Every byte that changed is on a marked page.
            let (marks, after) = (fake::marks(), w.bytes());
            for i in (0..before.len()).filter(|&i| before[i] != after[i]) {
                let page = (base + i as u64) >> 12;
                assert!(marks.iter().any(|&(at, n)| at >> 12 <= page && page <= (at + n - 1) >> 12));
            }
            // The bytes stored are the loop's: two nodes, two slots, the pair count and the free-list head.
            let mut stored: Vec<u64> = take_stored_runs().iter().flat_map(|&(at, n)| at..at + u64::from(n)).collect();
            stored.sort_unstable();
            stored.dedup();
            let mut want: Vec<u64> = [(w.node(0), 8), (w.node(1), 8), (w.slots(), 16)]
                .into_iter()
                .chain([(w.pool() + PAIR_COUNT, 4), (w.pool() + PAIR_FREE, 8)])
                .flat_map(|(at, n)| at..at + n)
                .collect();
            want.sort_unstable();
            assert_eq!(stored, want);
            assert_eq!(stats::loop_counts(Piece::Pairs), [1, 0, 0, 0, 0, 0]);
        }
    }
}

#[test]
fn the_window_from_guest_address_zero() {
    let _lock = setup("1");
    fake::map(0, 0x2_0000);
    let w = World { base: 0x1_0000 };
    w.write();
    let before = w.bytes();
    assert_eq!(run("glue.pairs", &mut w.context(false)), 1);
    assert_eq!(w.bytes(), w.after(&before, 2));
}

#[test]
fn declines_store_nothing_and_count_their_reasons() {
    let _lock = setup("1");
    let w = World::build(HEAP);
    let before = w.bytes();
    let declined = |c: &mut Ctx, why: Decline| {
        let given = c.x;
        assert_eq!(run("glue.pairs", c), 0);
        assert_eq!(c.x, given);
        assert_eq!(w.bytes(), before);
        assert!(fake::marks().is_empty());
        assert!(stats::declined(Piece::Pairs, why) >= 1);
    };
    // A count of 0, and one above 2^31 (a negative count's bytes).
    let mut c = w.context(false);
    c.x[CELL_BYTES] = 0;
    declined(&mut c, Decline::LoopCount);
    c.x[CELL_BYTES] = (-1_i64 << 3) as u64;
    declined(&mut c, Decline::LoopCount);
    // The first element's cell holds an unusable address: the translated loop faults there.
    fake::write_u64(w.elements(), UNUSABLE);
    let before_unusable = w.bytes();
    let mut c = w.context(true);
    assert_eq!(run("glue.pairsOther", &mut c), 0);
    assert_eq!(w.bytes(), before_unusable);
    assert_eq!(stats::declined(Piece::Pairs, Decline::Range), 1);
    fake::write_u64(w.elements(), w.pair_record(0));
    // The pair slots inside the game's image: nothing stored.
    fake::set_image_span(w.slots(), w.slots() + 0x100);
    declined(&mut w.context(false), Decline::Image);
    fake::set_image_span(0, 0);
    // No window.
    set_test_window(None);
    declined(&mut w.context(false), Decline::Range);
    set_test_window(Some((HEAP, SIZE)));
    // Patched code.
    host_sys::info::set_exefs_writes(Some(vec![(FILE_BODIES + 0xe00, 4)]));
    CODE.forget();
    declined(&mut w.context(false), Decline::Patched);
}

#[test]
fn a_part_answer_sets_the_loop_at_the_element_it_stopped_before() {
    let _lock = setup("1");
    let w = World::build(TOP);
    fake::write_u64(w.elements() + 8, UNUSABLE);
    let before = w.bytes();
    let mut c = w.context(false);
    let given = kept(&c);
    assert_eq!(run("glue.pairs", &mut c), 0);
    assert_eq!((c.x[CELL], c.x[CELL_BYTES]), (w.elements() + 8, 8));
    assert_eq!(kept(&c), given);
    assert_eq!(w.bytes(), w.after(&before, 1));
    assert_eq!(stats::loop_counts(Piece::Pairs)[1], 1);
}

#[test]
fn the_ab_readers_off_side_runs_the_translated_loop() {
    let _lock = setup("1");
    let w = World::build(HEAP);
    let before = w.bytes();
    fake::set_switch("HOS_AB", "HOS_NATIVE_GLUE=0");
    fake::set_ab(crate::SWITCH, Some(0));
    // The head is unwired (no site row): its A/B handler is driven directly, as the engine would install it.
    let entry = crate::GROUPS.iter().flat_map(|group| group.entries).find(|entry| entry.name == "glue.pairs").unwrap();
    let handler = entry.handler(crate::mode(), true);
    let site = SiteId::by_name("glue.boxTransform").unwrap();
    assert_eq!(handler.run_for_test(site, &mut w.context(false)), 0);
    assert_eq!(w.bytes(), before);
    fake::set_ab(crate::SWITCH, None);
    assert_eq!(handler.run_for_test(site, &mut w.context(false)), 1);
    assert_eq!(w.bytes(), w.after(&before, 2));
}

// ---- planted kernels ----

thread_local! {
    static INNER: Cell<Option<(Publish, *mut c_void)>> = const { Cell::new(None) };
    static STRAY: Cell<u64> = const { Cell::new(0) };
}

/// The kernel with its call's `publish` replaced by `with`.
unsafe fn through(call: *const PairsCall, result: *mut PairsResult, with: Publish) -> i32 {
    // SAFETY: the hook's call, copied with another publish.
    let mut copy = unsafe { core::ptr::read(call) };
    INNER.set(Some((copy.mem.publish, copy.mem.ctx)));
    copy.mem.publish = with;
    // SAFETY: the real kernel on the hook's call.
    unsafe { glue_pairs(&copy, result) }
}

unsafe extern "C" fn drop_last(ctx: *mut c_void, runs: *const Run, count: u32) {
    let (publish, inner) = INNER.get().unwrap();
    let _ = ctx;
    // SAFETY: the hook's publish, on all but the list's last run.
    unsafe { publish(inner, runs, count.saturating_sub(1)) };
}

/// A broken copy of the kernel: it leaves out the last run of each list it stores.
unsafe extern "C" fn dropping_kernel(call: *const PairsCall, result: *mut PairsResult) -> i32 {
    // SAFETY: as `through`.
    unsafe { through(call, result, drop_last) }
}

unsafe extern "C" fn with_stray(ctx: *mut c_void, runs: *const Run, count: u32) {
    let (publish, inner) = INNER.get().unwrap();
    let _ = ctx;
    let byte = [0xa5_u8];
    let stray = Run { at: STRAY.get(), bytes: byte.as_ptr(), n: 1 };
    // SAFETY: the hook's publish, on the list and then one run of its own.
    unsafe {
        publish(inner, runs, count);
        publish(inner, &stray, 1);
    }
}

/// A broken copy of the kernel: after each list, a byte the loop never writes.
unsafe extern "C" fn straying_kernel(call: *const PairsCall, result: *mut PairsResult) -> i32 {
    // SAFETY: as `through`.
    unsafe { through(call, result, with_stray) }
}

fn planted<R>(kernel: PairsKernel, f: impl FnOnce() -> R) -> R {
    let real = PAIRS_KERNEL.replace(kernel);
    let r = f();
    PAIRS_KERNEL.set(real);
    r
}

#[test]
fn a_list_refused_after_another_puts_back_what_the_call_stored() {
    let _lock = setup("1");
    let w = World::build(HEAP);
    let before = w.bytes();
    // The kernel's first list stored, its second a byte in the game's image: refused, and the first put back.
    fake::set_image_span(w.owner(), w.owner() + 1);
    STRAY.set(w.owner());
    let mut c = w.context(false);
    let given = c.x;
    assert_eq!(planted(straying_kernel, || run("glue.pairs", &mut c)), 0);
    assert_eq!(c.x, given);
    assert_eq!(w.bytes(), before);
    assert_eq!(stats::declined(Piece::Pairs, Decline::Image), 1);
}

// ---- check mode ----

/// The translated loop's work in the stand-in: the world's bytes after `elements` elements.
fn lift(w: &World, before: &[u8], elements: u64) {
    fake::write(w.base, &w.after(before, elements));
}

#[test]
fn check_mode_stores_nothing_and_compares_at_the_way_out() {
    for other in [false, true] {
        let _lock = setup("check");
        let w = World::build(HEAP);
        let before = w.bytes();
        let mut c = w.context(other);
        let given = c.x;
        assert_eq!(run(head(other), &mut c), 0);
        assert_eq!((c.x, w.bytes()), (given, before.clone()));
        assert!(fake::marks().is_empty() && pending());
        // The translated loop's second arrival at the head, and its end.
        c.x[CELL] += 8;
        c.x[CELL_BYTES] -= 8;
        assert_eq!(run(head(other), &mut c), 0);
        lift(&w, &before, 2);
        c.x[CELL] += 8;
        c.x[CELL_BYTES] -= 8;
        assert_eq!(run("glue.pairsEnd", &mut c), 0);
        assert!(!pending());
        assert!(!log().contains("MISMATCH"), "{}", log());
        // answered, part, covered, compared, not compared, mismatches
        assert_eq!(stats::loop_counts(Piece::Pairs), [1, 0, 1, 1, 0, 0]);
    }
}

#[test]
fn check_mode_catches_a_kernel_that_drops_a_store_and_one_that_strays() {
    let _lock = setup("check");
    let w = World::build(TOP);
    let before = w.bytes();
    let mut c = w.context(false);
    assert_eq!(planted(dropping_kernel, || run("glue.pairs", &mut c)), 0);
    assert_eq!(w.bytes(), before);
    lift(&w, &before, 2);
    assert_eq!(run("glue.pairsEnd", &mut c), 0);
    assert!(log().contains("glue: pairs check MISMATCH byte"), "{}", log());
    assert_eq!(stats::loop_counts(Piece::Pairs)[5], 1);

    fake::write(w.base, &before);
    STRAY.set(w.owner());
    assert_eq!(planted(straying_kernel, || run("glue.pairs", &mut c)), 0);
    assert_eq!(w.bytes(), before);
    lift(&w, &before, 2);
    assert_eq!(run("glue.pairsEnd", &mut c), 0);
    assert!(log().contains("outside the regions the loop can write"), "{}", log());
    assert_eq!(stats::loop_counts(Piece::Pairs)[5], 2);
}

#[test]
fn check_mode_reports_what_the_translated_loop_left_otherwise() {
    let _lock = setup("check");
    let w = World::build(HEAP);
    let before = w.bytes();
    let pass = |change: &dyn Fn(&mut Ctx)| {
        let mut c = w.context(true);
        assert_eq!(run("glue.pairsOther", &mut c), 0);
        lift(&w, &before, 2);
        change(&mut c);
        assert_eq!(run("glue.pairsEnd", &mut c), 0);
        fake::write(w.base, &before);
    };
    // A register the rest of the routine reads, FPSR, a byte the loop wrote, and none.
    pass(&|c| c.x[20] ^= 1);
    pass(&|c| c.fpsr |= 1);
    pass(&|_| fake::write_u32(w.slots() + 4, 7));
    pass(&|_| {});
    let text = log();
    for what in ["x20 host", "FPSR host", &format!("byte {:#x}", w.slots() + 4)] {
        assert!(text.contains(what), "{what}: {text}");
    }
    assert_eq!(stats::loop_counts(Piece::Pairs)[3..], [4, 0, 3]);
}

#[test]
fn check_mode_compares_a_part_answer_where_the_translated_loop_reaches_its_element() {
    let _lock = setup("check");
    let w = World::build(HEAP);
    fake::write_u64(w.elements() + 8, UNUSABLE);
    let before = w.bytes();
    let mut c = w.context(false);
    assert_eq!(run("glue.pairs", &mut c), 0);
    assert_eq!(w.bytes(), before);
    lift(&w, &before, 1);
    c.x[CELL] += 8;
    c.x[CELL_BYTES] -= 8;
    // Compared here; the kernel then declines the element (its address is unusable).
    assert_eq!(run("glue.pairs", &mut c), 0);
    assert!(!log().contains("MISMATCH"), "{}", log());
    assert_eq!(stats::loop_counts(Piece::Pairs), [1, 0, 0, 1, 0, 0]);
    assert_eq!(stats::declined(Piece::Pairs, Decline::Range), 1);
}

#[test]
fn a_prediction_that_never_reaches_its_element_is_not_compared() {
    let _lock = setup("check");
    let w = World::build(HEAP);
    fake::write_u64(w.elements() + 8, UNUSABLE);
    let mut c = w.context(false);
    // A part answer, compared where the translated loop reaches its element: here the loop leaves first.
    assert_eq!(run("glue.pairs", &mut c), 0);
    assert!(pending());
    assert_eq!(run("glue.pairsEnd", &mut c), 0);
    assert!(!pending());
    end();
    assert_eq!(stats::loop_counts(Piece::Pairs)[3..], [0, 1, 0]);
    let text = log();
    let line = "pairs: calls 1, answered 1, declined 0, part 0, covered 0, compared 0, not compared 1, mismatches 0";
    assert!(text.contains(line), "{text}");
}

#[test]
fn check_mode_compares_the_frame_and_the_stack_pointer() {
    let _lock = setup("check");
    let w = World::build(HEAP);
    let before = w.bytes();
    for r in [FRAME_POINTER, 31] {
        let mut c = w.context(false);
        assert_eq!(run("glue.pairs", &mut c), 0);
        lift(&w, &before, 2);
        c.x[r] ^= 0x40;
        assert_eq!(run("glue.pairsEnd", &mut c), 0);
        fake::write(w.base, &before);
    }
    let text = log();
    assert!(text.contains("x29 host") && text.contains("x31 host"), "{text}");
    assert_eq!(stats::loop_counts(Piece::Pairs)[3..], [2, 0, 2]);
}

#[test]
fn the_counter_and_declines_lines() {
    let _lock = setup("1");
    let w = World::build(HEAP);
    let before = w.bytes();
    assert_eq!(run("glue.pairs", &mut w.context(false)), 1);
    fake::write(w.base, &before);
    let mut c = w.context(false);
    c.x[CELL_BYTES] = 0;
    assert_eq!(run("glue.pairs", &mut c), 0);
    fake::write_u64(w.elements() + 8, UNUSABLE);
    assert_eq!(run("glue.pairs", &mut w.context(false)), 0);
    end();
    let text = log();
    assert!(text.contains("pairs: calls 3, answered 1, declined 1, part 1"), "{text}");
    assert!(text.contains("glue declines pairs"), "{text}");
    assert!(text.contains("a loop's count 0 or above 2^31"), "{text}");
}

// ---- the item walk (unwired) ----

#[test]
fn the_unwired_item_walk_answers_and_declines() {
    let _lock = setup("1");
    let w = World::build(HEAP);
    // One entry, its record idle (period 0): the walk stores the idle id and clears the record's "filed" bit.
    let (entry, record, slots) = (w.base + 0x2000, w.base + 0x2100, w.base + 0x2200);
    fake::write_u64(entry + 0x28, record);
    fake::write(entry + 0x20, &[0]);
    fake::write_u64(entry + 0x08, slots);
    fake::write(record + 0x14, &[0]);
    fake::write(record + 0x17, &[0xff]);
    fake::write_u32(record + 0x10, 0x1234);
    let mut c = Ctx::zeroed();
    c.x[OWNER] = w.owner();
    c.x[ENTRY] = entry;
    c.x[COUNT] = 1;
    c.x[SLOTS] = slots;
    c.x[SLOT_STRIDE] = 0x18;
    c.x[IDLE_ID] = 3;
    let given = c.x;
    assert_eq!(run("glue.items", &mut c), 1);
    assert_eq!(c.x, given);
    assert_eq!(fake::read(record + 0x10, 8), [3, 0, 0, 0, 0, 0, 0, 0xfd]);
    c.x[COUNT] = 0;
    assert_eq!(run("glue.items", &mut c), 0);
    assert_eq!(stats::declined(Piece::Items, Decline::LoopCount), 1);
}
