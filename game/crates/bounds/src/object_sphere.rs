//! The object's bounding sphere: one stretch of the bounds update's object pass (kit `rotloops`), from the store of the
//! object's new state word to the viewer walk. The kernel reads guest memory through views and hands back values by
//! meaning; this hook stores the state and mark words and the routine's working copies, and sets the registers the
//! viewer walk reads.
use super::{Error, OBJECT_SPHERE_COUNTER as COUNTER, ab_off, input, layout::object_sphere::*, stats};
use crate::ffi::{RotloopsCall as Call, RotloopsResult as Answer, bounds_rotloops};
use core::{cell::Cell, ffi::c_void};
use game_sites::{SiteCx, SiteFn};
use native_hook::{Mode, Regs, mem, regs};

// The kernel's reasons (`BoundsRotloopsReason`).
const DONE: i32 = 0;
const RANGE: i32 = 1;
const PATH: i32 = 2;
const BOUNDARY: i32 = 3;
const VALUE: i32 = 4;
/// Below this guest address a view comes back null, as `hook_read` declines there.
const NULL_GUARD: u64 = 0x10_0000;
/// The object's bytes from its mark word to the end of its state word: the span its two stores lie in.
const OBJECT_STORES: usize = (OBJECT_STATE + 8 - OBJECT_MARKS) as usize;
const FRAME_STORES: usize = FRAME_END - FRAME_FIRST;

type Kernel = unsafe extern "C" fn(&Call, &mut Answer, &mut i32) -> i32;
#[cfg(test)]
thread_local! {
    pub(super) static KERNEL: Cell<Kernel> = const { Cell::new(bounds_rotloops) };
}
thread_local! {
    /// The running call's SP: a view that meets the routine's frame comes back null.
    static FRAME_AT: Cell<u64> = const { Cell::new(0) };
}

/// The kernel's view of guest memory: a host pointer straight into the guest window, for spans on pages the routine
/// reads on that call (the kernel's contract), or null outside the window, at the null guard or on the frame.
unsafe extern "C" fn view(at: u64, n: u64) -> *const c_void {
    if n == 0 || at < NULL_GUARD || mem::overlaps(at, n, FRAME_AT.get(), FRAME) {
        return core::ptr::null();
    }
    mem::host(at, n).map_or(core::ptr::null(), |p| p.cast_const().cast())
}

fn in_image(at: u64, n: u64, (base, end): (u64, u64)) -> bool {
    end > base && mem::overlaps(at, n, base, end - base)
}

/// The frame's working copies of an answer, written at `base` (the host pointer of SP + `FRAME_FIRST`).
///
/// # Safety
///
/// `base` is writable for `FRAME_STORES` bytes.
#[inline(always)]
unsafe fn frame_stores(base: *mut u8, r: &Answer) {
    let [x, y, z] = r.center;
    let radius = r.radius;
    let put = |off: usize, words: &[u32]| {
        for (i, &word) in words.iter().enumerate() {
            // SAFETY: every offset below lies in [FRAME_FIRST, FRAME_END), which the caller's base covers.
            unsafe { base.add(off - FRAME_FIRST + 4 * i).cast::<u32>().write_unaligned(word) };
        }
    };
    put(HALF_HEIGHT, &[r.half_height]);
    for off in ZERO_WORDS {
        put(off, &[0]);
    }
    put(SPHERE_YZRX, &[y, z, radius, x]);
    put(SPHERE_XYZR, &[x, y, z, radius]);
    put(SPHERE_ZRXY, &[z, radius, x, y]);
    put(FAR_REACH_SQ, &[r.far_reach_sq]);
    put(BIAS, &[r.bias]);
    put(GROUND_REACH, &[r.ground_reach]);
    put(CENTER_Z_WORD, &[z]);
    put(ONE_WORD, &[1]);
    put(SPLAT_ZYX, &[z, z, z, z, y, y, y, y, x, x, x, x]);
    put(SINGLE_XYZ, &[x, 0, 0, 0, y, 0, 0, 0, z, 0, 0, 0]);
    put(SPHERE_SIX, &[x, y, z, radius, x, y]);
}

/// The registers the viewer walk reads, from an answer.
#[inline(always)]
fn registers(x: &mut [u64; 32], v: &mut [[u64; 2]; 32], r: &Answer) {
    x[FIRST_VIEWER] = r.first_viewer;
    for (i, word) in WALK {
        x[i] = word;
    }
    for (i, word) in [
        (RADIUS, r.radius),
        (HEIGHT_REACH, r.height_reach),
        (MARGIN, r.margin),
        (ZERO, 0),
        (CENTER_X, r.center[0]),
        (CENTER_Z, r.center[2]),
        (CENTER_Y, r.center[1]),
    ] {
        v[i] = [word.into(), 0];
    }
}

/// An answered pass, with every destination resolved and checked.
struct Pass {
    object: u64,
    sp: u64,
    state: u64,
    answer: Answer,
    object_stores: *mut u8,
    frame: *mut u8,
}
impl Pass {
    #[inline(always)]
    fn compute(cx: &mut SiteCx) -> Result<Self, Error> {
        if !super::stock(COUNTER.0) {
            return Err(Error::Patch);
        }
        let c = regs::ctx(cx);
        // SAFETY: these guest register fields belong to the executing thread throughout the site.
        let (fpcr, sp, state, object, system, viewers_end) =
            unsafe { ((*c).fpcr, (*c).x[31], (*c).x[STATE], (*c).x[OBJECT], (*c).x[SYSTEM], (*c).x[VIEWERS_END]) };
        if fpcr & regs::FPCR_NOT_PLAIN != 0 {
            return Err(Error::Gate);
        }
        // Where the pass stores: the object's two words and the frame's working copies, resolved before the kernel.
        let stores_at = object.checked_add(OBJECT_MARKS).ok_or(Error::Range)?;
        let frame_at = sp.checked_add(FRAME_FIRST as u64).ok_or(Error::Range)?;
        let object_stores = mem::host(stores_at, OBJECT_STORES as u64).ok_or(Error::Range)?;
        let frame = mem::host(frame_at, FRAME_STORES as u64).ok_or(Error::Range)?;
        let image = host_sys::info::image_span();
        if in_image(stores_at, OBJECT_STORES as u64, image) || in_image(frame_at, FRAME_STORES as u64, image) {
            return Err(Error::Image);
        }
        // The image cell is committed from the start: read in place.
        let listener_method = mem::span(LISTENER_CELL, 8).ok_or(Error::Range)?.ld64(0);
        FRAME_AT.set(sp);
        let call = Call { object, system, state, viewers_end, listener_method, fz: ((fpcr >> 24) & 1) as i32, view };
        let mut answer = Answer::default();
        let mut reason = -1;
        #[cfg(test)]
        let kernel: Kernel = KERNEL.get();
        #[cfg(not(test))]
        let kernel: Kernel = bounds_rotloops;
        // At the float control the kernel's proof had (native_hook::fp), the caller's put back after.
        let done = native_hook::fp::at_default(|| {
            // SAFETY: both structures are local; the kernel reads guest memory only through `view`.
            unsafe { kernel(&call, &mut answer, &mut reason) }
        });
        if done == 0 {
            return Err(match reason {
                RANGE => Error::Range,
                PATH => Error::Path,
                BOUNDARY => Error::Float,
                VALUE => Error::Value,
                _ => Error::Other,
            });
        }
        if reason != DONE || answer.marks_written > 1 {
            return Err(Error::Other);
        }
        Ok(Self { object, sp, state, answer, object_stores, frame })
    }

    #[inline(always)]
    fn store(&self, cx: &mut SiteCx) {
        let r = &self.answer;
        // SAFETY: compute resolved both spans in the window and outside the image; the kernel's views kept every
        // record it read off the frame, so the object's span and the frame's are apart.
        unsafe {
            self.object_stores.add((OBJECT_STATE - OBJECT_MARKS) as usize).cast::<u64>().write_unaligned(self.state);
            if r.marks_written != 0 {
                self.object_stores.cast::<u32>().write_unaligned(r.marks);
            }
            frame_stores(self.frame, r);
        }
        mem::mark(self.object + OBJECT_STATE, 8);
        if r.marks_written != 0 {
            mem::mark(self.object + OBJECT_MARKS, 4);
        }
        // Shorter than a page and written at both ends: every page it touches holds a store.
        mem::mark(self.sp + FRAME_FIRST as u64, FRAME_STORES as u64);
        let c = regs::ctx(cx);
        // SAFETY: only these register fields of the current guest thread are borrowed.
        unsafe { registers(&mut (*c).x, &mut (*c).vreg, r) };
    }
}

/// Check mode's prediction of one pass: the registers the walk reads, the frame and the object's stored span as they
/// should be at the way out (`None`: check mode could not copy them, so they are not compared).
struct Expected {
    owner: usize,
    regs: Regs,
    sp: u64,
    frame: Option<Box<[u8; FRAME as usize]>>,
    object: u64,
    object_bytes: Option<[u8; OBJECT_STORES]>,
}
impl Expected {
    fn new(owner: usize, regs: &Regs, pass: &Pass) -> Self {
        let mut regs = regs.clone();
        registers(&mut regs.x, &mut regs.v, &pass.answer);
        let mut frame = Box::new([0; FRAME as usize]);
        let frame = input::snapshot(pass.sp, &mut frame[..]).then(|| {
            // SAFETY: the copy is FRAME bytes, and [FRAME_FIRST, FRAME_END) lies inside it.
            unsafe { frame_stores(frame.as_mut_ptr().add(FRAME_FIRST), &pass.answer) };
            frame
        });
        let mut bytes = [0; OBJECT_STORES];
        let object_bytes = input::snapshot(pass.object + OBJECT_MARKS, &mut bytes).then(|| {
            let state = (OBJECT_STATE - OBJECT_MARKS) as usize;
            bytes[state..].copy_from_slice(&pass.state.to_le_bytes());
            if pass.answer.marks_written != 0 {
                bytes[..4].copy_from_slice(&pass.answer.marks.to_le_bytes());
            }
            bytes
        });
        Self { owner, regs, sp: pass.sp, frame, object: pass.object, object_bytes }
    }

    /// Every difference at the way out, said in words, a word of memory at a time.
    fn differences(&self, got: &Regs, mismatch: &mut impl FnMut(String)) {
        for difference in native_hook::check::kept_differences(&self.regs, got, CHECKED_X, LIVE_V) {
            mismatch(difference);
        }
        let mut compare = |what: &str, at: u64, want: &[u8]| {
            let mut now = vec![0; want.len()];
            // Not compared where the guest has no memory behind the bytes now.
            if !input::snapshot(at, &mut now) {
                return;
            }
            for (i, (a, b)) in want.chunks(4).zip(now.chunks(4)).enumerate() {
                if a != b {
                    mismatch(format!("{what} word at +{:#x} native {} lifted {}", 4 * i, hex(a), hex(b)));
                }
            }
        };
        if let Some(frame) = &self.frame {
            compare("frame (SP)", self.sp, &frame[..]);
        }
        if let Some(bytes) = &self.object_bytes {
            compare("object stores (mark word)", self.object + OBJECT_MARKS, bytes);
        }
    }
}

fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|b| format!("{b:02x}")).collect()
}

thread_local! {
    static EXPECTED: Cell<Option<Expected>> = const { Cell::new(None) };
}

fn start<const CHECK: bool>(cx: &mut SiteCx) -> i32 {
    if CHECK {
        // A prediction still pending here never reached its way out: it stays counted as not compared.
        EXPECTED.set(None);
    }
    let pass = match Pass::compute(cx) {
        Ok(pass) => pass,
        Err(error) => {
            stats::call(COUNTER.0, Some(error));
            return 0;
        }
    };
    if CHECK {
        stats::expect_exit(COUNTER.0);
        let owner = regs::ctx(cx) as usize;
        EXPECTED.set(Some(Expected::new(owner, &Regs::of(cx), &pass)));
        stats::call(COUNTER.0, None);
        // The translated code runs the pass; the way out compares.
        return 0;
    }
    pass.store(cx);
    stats::call(COUNTER.0, None);
    1
}

/// Check mode, at the way out (the viewer walk's first step, also reached once a viewer): the first arrival after an
/// answered pass compares it.
fn compare(cx: &mut SiteCx) -> i32 {
    let Some(expected) = EXPECTED.take() else { return 0 };
    if expected.owner != regs::ctx(cx) as usize {
        EXPECTED.set(Some(expected));
        return 0;
    }
    let got = Regs::of(cx);
    let mut differs = false;
    expected.differences(&got, &mut |difference| {
        differs = true;
        host_sys::log::info(&format!("{} MISMATCH {difference}", COUNTER.1));
    });
    stats::compare(COUNTER.0, differs);
    0
}

/// The jump and, in check mode, its way out. Unwired: slower than main's lift (100.63 against 67.43 ns a pass), so
/// `callbacks` installs neither and the sites have no rows; the tests install them on the stand-in host.
#[cfg_attr(not(test), allow(dead_code, reason = "measured slower than main's lift; kept for offline checks"))]
pub(super) fn install(mut sites: Vec<(&'static str, SiteFn)>, mode: Mode, ab: bool) -> Vec<(&'static str, SiteFn)> {
    sites.push((
        COUNTER.1,
        if mode == Mode::Check {
            start::<true>
        } else if ab {
            |cx| if ab_off() { 0 } else { start::<false>(cx) }
        } else {
            start::<false>
        },
    ));
    if mode == Mode::Check {
        sites.push(("bounds.objectSphereEnd", compare));
    }
    sites
}

#[cfg(test)]
mod tests;
