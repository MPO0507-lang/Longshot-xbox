//! The EPA plane set-up (`kernels/physics_epasetup.c`): `f_8173a5c0`, with the plane step `f_8173a830` it calls once a
//! new face, which the kernel absorbs. Its argument: the solver state (x0). It builds the expanding polytope's new
//! faces (their slots, their links, each face's plane) in the state and returns nothing; it leaves x0 as it found it,
//! and its two callers read none of its scratch registers or flags before writing them. Its frame (96 bytes, its saved
//! registers) is written before it reads the state: an input there is declined by the resolver, and nothing reads
//! what it leaves there after the return.
//!
//! The kernel writes no guest memory: it reads the state's span and the constants through its views and returns what a
//! done call stores ([`EpaSetupOut`]); the hook makes those stores in the routine's order into the span (every one
//! lies in it: [`publish`]) and marks the pages it wrote. The span is the only region the routine writes on a call the
//! kernel answers: check mode compares all of it.

use core::cell::{Cell, RefCell};
use std::thread::LocalKey;

use game_sites::SiteCx;
use host_sys::ctx::Ctx;
use native_hook::Regs;

use crate::ffi::{self, EPA_SETUP_ENTRIES, EPA_SETUP_FACES, EpaSetupCall, EpaSetupOut};
use crate::layout::{
    EPA_ANCHORS, EPA_DISTANCE, EPA_HEAD, EPA_INVERSE, EPA_MARK, EPA_NEXT, EPA_NORMALS, EPA_PATH, EPA_RECORDS,
    EPA_RESIDUAL, EPA_RETIRED_DISTANCE, EPA_SNAPPED, EPA_SPARE, EPA_TOLERANCE, EPASETUP_FN, EPASETUP_FRAME,
    EPASETUP_SPAN_END, EPASETUP_SPAN_START, EPASETUP_STATE_X, EPASETUP_TABLE, EPASETUP_TABLE_CELL,
};
use crate::stats::{Piece, Reason};
use crate::whole::{self, Done, Region, Whole};

/// The span's bytes.
const SPAN_BYTES: u64 = EPASETUP_SPAN_END - EPASETUP_SPAN_START;

thread_local! {
    static INSIDE: Cell<bool> = const { Cell::new(false) };
    /// A done call's stores (about 14 KB): the thread's own, never shared between threads.
    static OUT: RefCell<Box<EpaSetupOut>> = RefCell::new(
        // SAFETY: integers only: all zero bytes is a valid value.
        unsafe { Box::<EpaSetupOut>::new_zeroed().assume_init() },
    );
}

/// Whether every index a done call reports lies in its array (so every store lies in the span). The kernel checks
/// each before it reads through it; checked again here before the first store.
fn in_bounds(o: &EpaSetupOut) -> bool {
    let face = |f: i32| usize::try_from(f).is_ok_and(|f| f < EPA_SETUP_FACES);
    let (retired, faces) = (o.retired as usize, o.faces as usize);
    (o.took_fresh == 0 || (face(o.fresh_index) && face(o.fresh_index.wrapping_add(1))))
        && retired <= EPA_SETUP_FACES
        && o.retired_face[..retired].iter().all(|&h| face(h))
        && face(o.closing_index)
        && faces <= EPA_SETUP_FACES
        && o.face[..faces].iter().all(|f| face(f.face) && usize::try_from(f.edge).is_ok_and(|e| e < EPA_SETUP_ENTRIES))
}

/// The span's host bytes and guest address, and the pages a call's stores met (bit k: the k-th page from the span's
/// first; the span meets at most six).
struct Stores {
    p: *mut u8,
    at: u64,
    pages: u32,
}

impl Stores {
    /// `b` stored at the state's offset `off` (inside the span: [`in_bounds`]).
    #[inline]
    fn put(&mut self, off: u64, b: &[u8]) {
        let i = off - EPASETUP_SPAN_START;
        debug_assert!(i + b.len() as u64 <= SPAN_BYTES);
        // SAFETY: `p` is the host pointer of the span's SPAN_BYTES bytes, and `[i, i + b.len())` lies in it.
        unsafe { core::ptr::copy_nonoverlapping(b.as_ptr(), self.p.add(i as usize), b.len()) };
        let first = self.at >> 12;
        let (lo, hi) = (((self.at + i) >> 12) - first, ((self.at + i + b.len() as u64 - 1) >> 12) - first);
        self.pages |= (2u32 << hi) - (1u32 << lo);
    }

    fn put32(&mut self, off: u64, v: u32) {
        self.put(off, &v.to_le_bytes());
    }

    fn put32s(&mut self, off: u64, v: &[u32; 4]) {
        let mut b = [0u8; 16];
        for (d, w) in b.as_chunks_mut::<4>().0.iter_mut().zip(v) {
            *d = w.to_le_bytes();
        }
        self.put(off, &b);
    }

    fn put64s(&mut self, off: u64, v: &[u64; 4]) {
        let mut b = [0u8; 32];
        for (d, w) in b.as_chunks_mut::<8>().0.iter_mut().zip(v) {
            *d = w.to_le_bytes();
        }
        self.put(off, &b);
    }

    /// The pages met, marked for the renderer's write watch as the lifted code's stores mark them (page by page).
    fn mark<const CHECK: bool>(&self) {
        let (end, mut pages, mut k) = (self.at + SPAN_BYTES, self.pages, 0u64);
        while pages != 0 {
            if pages & 1 != 0 {
                let page = ((self.at >> 12) + k) << 12;
                let (lo, hi) = (page.max(self.at), (page + 4096).min(end));
                whole::mark::<CHECK>(lo, hi - lo);
            }
            pages >>= 1;
            k += 1;
        }
    }
}

/// A done call's stores, in the routine's order (the kit's INTERFACE.md, "What a done call leaves"): the fresh step's
/// two links and counts, each retired face's normal and distance then the spare count and head, the closing link, then
/// each new face in turn (its record's entries 0 to 2, the horizon entry's link, its rows, its double rows on the
/// double-precision path). A field stored twice keeps the last value, as in the routine. `o` is [`in_bounds`].
fn publish(s: &mut Stores, o: &EpaSetupOut) {
    let at = |base: u64, size: u64, i: i32| base + size * i as u64;
    if o.took_fresh != 0 {
        let j = o.fresh_index;
        s.put32(at(EPA_NEXT, 4, j), (j + 1) as u32);
        s.put32(at(EPA_NEXT, 4, j + 1), (j + 2) as u32);
        s.put32(EPA_MARK, o.mark as u32);
        s.put32(EPA_SPARE, o.spare as u32);
    }
    for &h in &o.retired_face[..o.retired as usize] {
        s.put(at(EPA_NORMALS, 16, h), &[0; 16]);
        s.put32(at(EPA_DISTANCE, 4, h), EPA_RETIRED_DISTANCE);
    }
    if o.retired != 0 {
        s.put32(EPA_SPARE, o.spare as u32);
        s.put32(EPA_HEAD, o.head as u32);
    }
    s.put32(at(EPA_NEXT, 4, o.closing_index), o.closing_value as u32);
    for f in &o.face[..o.faces as usize] {
        let record = at(EPA_RECORDS, 16, f.face);
        for k in 0..3 {
            s.put(record + 4 * k as u64, &f.link[k].to_le_bytes());
            s.put(record + 4 * k as u64 + 2, &[f.vertex[k]]);
        }
        s.put(at(EPA_RECORDS, 4, f.edge), &f.edge_link.to_le_bytes());
        s.put32s(at(EPA_ANCHORS, 16, f.face), &f.anchor);
        s.put32s(at(EPA_NORMALS, 16, f.face), &f.normal);
        s.put(at(EPA_PATH, 1, f.face), &[f.path]);
        s.put32(at(EPA_INVERSE, 4, f.face), f.inverse_length);
        s.put32(at(EPA_TOLERANCE, 4, f.face), f.tolerance);
        s.put32(at(EPA_DISTANCE, 4, f.face), f.distance);
        if f.path != 0 {
            s.put64s(at(EPA_SNAPPED, 32, f.face), &f.snapped);
            s.put64s(at(EPA_RESIDUAL, 32, f.face), &f.residual);
        }
    }
}

/// `f_8173a5c0`.
pub(crate) struct EpaSetup;

impl Whole for EpaSetup {
    const PIECE: Piece = Piece::EpaSetup;
    const FN: u64 = EPASETUP_FN;
    /// (its frame: the state, its span or a constant in it is declined by the resolver)
    const FRAME: u64 = EPASETUP_FRAME;
    const STACK: u64 = EPASETUP_FRAME;
    fn inside() -> &'static LocalKey<Cell<bool>> {
        &INSIDE
    }
    fn answer<const CHECK: bool>(c: &Ctx) -> Result<Done, Reason> {
        let state = c.x[EPASETUP_STATE_X];
        let span = state.wrapping_add(EPASETUP_SPAN_START);
        if crate::in_image(span, SPAN_BYTES) {
            return Err(Reason::Output);
        }
        let call = EpaSetupCall {
            state,
            table: EPASETUP_TABLE,
            table_cell: EPASETUP_TABLE_CELL,
            flush_to_zero: crate::fz(c.fpcr),
            status_already_set: crate::FPSR_IN,
            view: crate::range::<CHECK, true>,
            image: crate::range::<CHECK, true>,
        };
        OUT.with_borrow_mut(|o| {
            let o: &mut EpaSetupOut = o;
            let mut raised = 0u32;
            // The kernel ORs FTZ and DAZ into the caller's MXCSR for a stretch under FZ and reads the caller's status
            // flags: it runs from the default word its proof had, the game thread's put back after.
            // SAFETY: the call's resolvers check every guest range the kernel reads; it writes only `o` and `raised`.
            match native_hook::fp::at_default(|| unsafe { ffi::physics_epasetup(&call, o, &mut raised) }) {
                1 => {}
                why => return Err(Reason::Kernel(-why)),
            }
            if !in_bounds(o) {
                return Err(Reason::Kernel(2));
            }
            // (the span the kernel read, writable: the same range through the same resolver)
            let p = crate::guest::<CHECK, true>(span, SPAN_BYTES).ok_or(Reason::Range)?;
            let mut s = Stores { p, at: span, pages: 0 };
            publish(&mut s, o);
            s.mark::<CHECK>();
            // (x0 as the routine leaves it: the state's address, which it keeps)
            Ok(Done { x0: Some(state), fpsr: 0 })
        })
    }
    fn destinations(entry: &Regs) -> Vec<Region> {
        let span = entry.x[EPASETUP_STATE_X].wrapping_add(EPASETUP_SPAN_START);
        vec![Region { at: span, n: SPAN_BYTES as usize, what: "the state's span" }]
    }
}

/// `physics.epaSetup` (entry, can return), first in `f_8173a5c0`.
pub(crate) fn on_epasetup(cx: &mut SiteCx<'_, '_>) -> i32 {
    whole::hook::<EpaSetup>(cx)
}
