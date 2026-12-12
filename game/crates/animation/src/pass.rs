//! The primary skeletal part of the model pass. The binding observer has already run. A successful jump
//! publishes sampled clips, blended layers and bone outputs and continues at the secondary part. Pending,
//! secondary and material processing use the game's own code. The kernel recognizes each default pose method.
//!
//! The kernel fetches guest memory in bulk and hands back a finished answer:
//!
//! - **view** ([`view`]), its one request: the host pointer of a guest range's own bytes (in the window, outside the
//!   routine's stack frames), with no copy. The kernel asks for whole spans (a page, an array), a few a pass, only on
//!   pages the pass reads or writes (its interface; the offline proof compares the pages), and only reads through
//!   them. The game's image it reads in place, with no request.
//! - **the store and the run list** ([`Answer`]): the thread lends the kernel 1 MiB of private storage, where it keeps
//!   its own copy of what the pass changes, and a list it fills with the runs of bytes the pass writes (a guest
//!   address, a length, the bytes in the store). Nothing the kernel does before it returns reaches the game.
//!
//! An answer's list is checked whole before anything is stored. Each run's source must be inside the store. The
//! destinations are checked as one enclosing span when possible, or one by one. Then each run is stored in order
//! and its pages marked for the renderer's write watch. A decline, or a list that fails the
//! check, publishes nothing: the lifted pass runs on the memory as it was. A model whose pass declined runs lifted
//! without the kernel for its next seven calls ([`again`]), so a decline that stays with a model costs its kernel's
//! work once in eight calls.

#[cfg(not(any(test, feature = "fake")))]
use core::cell::UnsafeCell;
use core::cell::{Cell, RefCell};
use core::ffi::{c_int, c_void};
use core::mem::MaybeUninit;
use std::thread::LocalKey;

use game_sites::SiteCx;
use host_sys::ctx::Ctx;
use native_hook::Regs;
use native_hook::mem::mark;

use crate::ffi::{self, PASS_MAX_RUNS, PASS_STORE_BYTES, PassCall, PassRun};
use crate::layout::*;
use crate::stats::{Piece, Reason};
use crate::whole::{self, Region, Ret, Whole, peek};

/// The pass kernel on its call: 1 done, the answer's runs counted in the second argument (else `why` says why).
pub(crate) type Kernel = fn(&PassCall, &mut u32, &mut c_int) -> c_int;

/// `kernels/anim_pass.c`'s.
pub(crate) fn real_kernel(call: &PassCall, runs: &mut u32, why: &mut c_int) -> c_int {
    // SAFETY: the kernel reaches guest memory only through the call's view service, which checks every range, and
    // the image the call names; it writes only the call's store and run list, its own memory, `runs` and `why`.
    unsafe { ffi::anim_model_pass(call, runs, why) }
}

#[cfg(test)]
thread_local! {
    pub(crate) static KERNEL: Cell<Kernel> = const { Cell::new(real_kernel) };
}

fn kernel() -> Kernel {
    #[cfg(test)]
    {
        KERNEL.get()
    }
    #[cfg(not(test))]
    {
        real_kernel
    }
}

// ---- the call's answer: the kernel's private storage and its run list ----

/// A page of the store (the kernel is promised storage aligned to 4096).
#[repr(C, align(4096))]
#[derive(Clone, Copy)]
struct StorePage([u8; 4096]);

/// The image mapping stays fixed for the run. Its two spans bound the kernel's reads and the hook's writes.
struct Image {
    spans: [(u64, u64); 2],
    ptr: *const u8,
    base: u64,
    bytes: u64,
}

impl Image {
    fn loaded() -> Self {
        let (base, end) = host_sys::info::image_span();
        let main = host_sys::info::main_image();
        let spans = [(base, end), (main.base, main.base.wrapping_add(main.size))];
        let bytes = end.saturating_sub(base);
        if bytes != 0
            && let Some(ptr) = native_hook::mem::host(base, bytes)
        {
            Self { spans, ptr, base, bytes }
        } else {
            Self { spans, ptr: core::ptr::null(), base: 0, bytes: 0 }
        }
    }

    /// Whether any byte of `[a, a + n)` lies in the game's loaded image or its main module.
    #[inline]
    fn overlaps(&self, a: u64, n: u64) -> bool {
        self.spans.iter().any(|&(lo, hi)| hi > lo && native_hook::mem::overlaps(a, n, lo, hi - lo))
    }
}

/// A thread's storage for one call of the pass: lent to the kernel while it runs, read by the hook once it returned.
/// Empty until the thread's first call that reaches the kernel ([`Answer::room`]).
pub(crate) struct Answer {
    /// The kernel's private storage (`ANIM_PASS_STORE_BYTES`): the bytes of the answer's runs lie in it. Not cleared:
    /// the kernel's contents are undefined at entry, and the hook reads only the runs' bytes, which the kernel wrote.
    store: Vec<MaybeUninit<StorePage>>,
    /// The kernel fills the reserved capacity. The length covers only the accepted runs (none after a decline).
    runs: Vec<PassRun>,
    /// The first guest address and host pointer of a span covering all the destinations, if accepted whole.
    span: Option<(u64, *mut u8)>,
    /// Each run's resolved host pointer when the destinations could not be accepted as a single span.
    dst: Vec<*mut u8>,
    image: Image,
    /// The ranges the last answer stored (the proof's and the tests' look at the bytes the hook wrote).
    #[cfg(any(test, feature = "fake"))]
    stored: Vec<(u64, u64)>,
}

impl Answer {
    /// No storage yet: a thread whose calls never reach the kernel (a patched routine, the gate, the declined-model
    /// memory) allocates none.
    fn new() -> Self {
        Self {
            store: Vec::new(),
            runs: Vec::new(),
            span: None,
            dst: Vec::new(),
            image: Image::loaded(),
            #[cfg(any(test, feature = "fake"))]
            stored: Vec::new(),
        }
    }

    /// The store, the run list and the list's host pointers allocated (once a thread), each fallibly: `false` when
    /// the host cannot give them (the call runs lifted).
    fn room(&mut self) -> bool {
        if !self.store.is_empty() {
            return true;
        }
        let pages = PASS_STORE_BYTES / 4096;
        #[cfg(test)]
        let pages = if FAIL_SCRATCH_RESERVE.get() { usize::MAX } else { pages };
        let mut store: Vec<MaybeUninit<StorePage>> = Vec::new();
        let mut runs: Vec<PassRun> = Vec::new();
        let mut dst: Vec<*mut u8> = Vec::new();
        if store.try_reserve_exact(pages).is_err()
            || runs.try_reserve_exact(PASS_MAX_RUNS).is_err()
            || dst.try_reserve_exact(PASS_MAX_RUNS).is_err()
        {
            return false;
        }
        // SAFETY: the capacity was reserved above, and `MaybeUninit` holds any bytes (the store is not cleared).
        unsafe { store.set_len(pages) };
        (self.store, self.runs, self.dst) = (store, runs, dst);
        true
    }

    /// The stand-in host can replace the image between calls. Reset the per-call diagnostics along with it.
    #[cfg(any(test, feature = "fake"))]
    fn begin(&mut self) {
        self.image = Image::loaded();
        self.stored.clear();
    }

    /// The kernel's list of `n` runs checked whole, before anything is stored: no more runs than the list holds; each
    /// run at least a byte, its bytes inside the store, its guest range in the window (no wrap), outside the game's
    /// image and the routine's stack frames. `false` (no answer: nothing is published) when any run fails.
    ///
    /// # Safety
    ///
    /// On success the kernel must have initialized all `n` reported runs when `n` fits the reserved capacity.
    unsafe fn accept(&mut self, n: u32) -> bool {
        let n = n as usize;
        if n > PASS_MAX_RUNS {
            return false;
        }
        if n == 0 {
            return true;
        }
        let store = self.store.as_ptr() as usize;
        let (mut lo, mut hi) = (u64::MAX, 0);
        // SAFETY: the successful kernel initialized this prefix. It fits the reservation checked above.
        let runs = unsafe { core::slice::from_raw_parts(self.runs.as_ptr(), n) };
        for r in runs {
            let off = (r.bytes as usize).wrapping_sub(store);
            if r.n == 0 || off >= PASS_STORE_BYTES || r.n as usize > PASS_STORE_BYTES - off {
                return false;
            }
            let Some(end) = r.at.checked_add(u64::from(r.n)) else { return false };
            lo = lo.min(r.at);
            hi = hi.max(end);
        }
        self.span = if !self.image.overlaps(lo, hi - lo) {
            // The host range check only resolves a pointer. It does not touch any of the intervening pages.
            crate::guest(lo, hi - lo).map(|p| (lo, p))
        } else {
            None
        };
        if self.span.is_none() && !Self::resolve_runs(&self.image, runs, &mut self.dst) {
            return false;
        }
        // SAFETY: the same initialized prefix has now passed validation.
        unsafe { self.runs.set_len(n) };
        true
    }

    /// A hole in the enclosing span (such as the image or a frame) need not fall in any run.
    #[cold]
    fn resolve_runs(image: &Image, runs: &[PassRun], dst: &mut Vec<*mut u8>) -> bool {
        dst.clear();
        for r in runs {
            let len = u64::from(r.n);
            if image.overlaps(r.at, len) {
                return false;
            }
            let Some(p) = crate::guest(r.at, len) else { return false };
            dst.push(p);
        }
        true
    }

    /// Each run of bytes the answer writes, in the kernel's order: its guest address and its bytes.
    fn each(&self, mut f: impl FnMut(u64, &[u8])) {
        for r in &self.runs {
            // SAFETY: `accept` held the run's `n` bytes inside the store, which nothing writes since the kernel
            // returned.
            f(r.at, unsafe { core::slice::from_raw_parts(r.bytes, r.n as usize) });
        }
    }

    /// Store each run in order and mark its pages for the write watch.
    fn publish(&mut self) {
        let runs = &self.runs;
        #[cfg(any(test, feature = "fake"))]
        let wrote = |r: &PassRun| self.stored.push((r.at, u64::from(r.n)));
        #[cfg(not(any(test, feature = "fake")))]
        let wrote = |_: &PassRun| {};
        if let Some((lo, base)) = self.span {
            // Use the span pointer's provenance, with an offset that translates guest addresses in one addition.
            let guest_zero = base.wrapping_sub(lo as usize);
            let resolved = runs.iter().map(|r| (r, guest_zero.wrapping_add(r.at as usize)));
            Self::publish_runs(resolved, wrote);
        } else {
            Self::publish_runs(runs.iter().zip(self.dst.iter().copied()), wrote);
        }
    }

    fn publish_runs<'a>(runs: impl Iterator<Item = (&'a PassRun, *mut u8)>, mut wrote: impl FnMut(&PassRun)) {
        let mut page = u64::MAX;
        let (mut at, mut len) = (0, 0);
        for (r, p) in runs {
            let n = r.n as usize;
            // SAFETY: `p` is the host pointer of the run's n guest bytes and `r.bytes` its n bytes in the store
            // (`accept`), apart.
            unsafe { copy(p, r.bytes, n) };
            wrote(r);
            let first_page = r.at >> 12;
            if first_page == page && (r.at + u64::from(r.n) - 1) >> 12 == page {
                // This run falls on a page already covered by the pending mark.
                continue;
            }
            if len != 0 {
                mark(at, len);
            }
            (page, at, len) = (first_page, r.at, u64::from(r.n));
        }
        if len != 0 {
            mark(at, len);
        }
    }
}

/// Copy `n` bytes from `s` to `d`. Use fixed-size copies for frequent run lengths.
///
/// # Safety
///
/// `s` readable and `d` writable for `n` bytes, apart.
#[inline(always)]
unsafe fn copy(d: *mut u8, s: *const u8, n: usize) {
    use core::ptr::copy_nonoverlapping;
    // SAFETY: the caller supplies n bytes at s and at d. Each fixed-size copy is within those bytes.
    unsafe {
        match n {
            1 => copy_nonoverlapping(s, d, 1),
            2 => copy_nonoverlapping(s, d, 2),
            4 => copy_nonoverlapping(s, d, 4),
            8 => copy_nonoverlapping(s, d, 8),
            20 => copy_nonoverlapping(s, d, 20),
            84 => copy_nonoverlapping(s, d, 84),
            _ => copy_nonoverlapping(s, d, n),
        }
    }
}

// ---- the passes declined lately ----

/// A model, its bindings' source and its passes: a pass's call, as remembered.
type Key = (u64, u64, u32);

/// The models a thread remembers (a power of two).
const MEMO: usize = 64;
/// A model whose pass declined runs lifted without the kernel for this many calls, then is tried again.
const SKIP: u8 = 7;
/// The kernel's reasons that may pass with the call that met them (the lifted pass binds the layer again; the class
/// guard initialises once; a value outside the kernel's class is the frame's data), so the model is tried again at its
/// next call. The others (game code to call, a mode, a range, two roles over each other, room, the build) stay with
/// the model.
const TRANSIENT: [c_int; 3] = [8, 4, 6];

struct Declined {
    /// A bit for each slot with skips remaining. An empty table needs no hash or key lookup.
    active: Cell<u64>,
    entries: [Cell<(Key, u8)>; MEMO],
}

thread_local! {
    static DECLINED: Declined = const { Declined {
        active: Cell::new(0),
        entries: [const { Cell::new(((0, 0, 0), 0)) }; MEMO],
    } };
}

fn memo_slot(k: Key) -> usize {
    (k.0.wrapping_mul(0x9e37_79b9_7f4a_7c15) >> 58) as usize & (MEMO - 1)
}

/// Whether this call of a model whose last pass declined runs lifted at once (its kernel not run): every call but each
/// 8th, which tries the kernel again.
fn again(k: Key) -> bool {
    DECLINED.with(|m| {
        let active = m.active.get();
        if active == 0 {
            return false;
        }
        let slot = memo_slot(k);
        let bit = 1 << slot;
        if active & bit == 0 {
            return false;
        }
        let entry = &m.entries[slot];
        let (saved, left) = entry.get();
        if saved != k {
            return false;
        }
        if left == 1 {
            m.active.set(active & !bit);
        } else {
            entry.set((saved, left - 1));
        }
        true
    })
}

/// The kernel's outcome on a model: declined (not for a passing reason), it is skipped for its next calls; answered,
/// forgotten.
fn remember(k: Key, declined: bool) {
    // A matching active entry would have skipped the call. Only a persistent decline changes the table here.
    if declined {
        DECLINED.with(|m| {
            let slot = memo_slot(k);
            m.entries[slot].set((k, SKIP));
            m.active.set(m.active.get() | 1 << slot);
        });
    }
}

/// (the offline proof's and the tests') The models remembered as declined, forgotten.
#[cfg(any(test, feature = "fake"))]
pub(crate) fn forget_declined() {
    DECLINED.with(|m| m.active.set(0));
}

thread_local! {
    static ANSWER: RefCell<Answer> = RefCell::new(Answer::new());
    #[cfg(not(any(test, feature = "fake")))]
    static PLAIN_ANSWER: UnsafeCell<Answer> = UnsafeCell::new(Answer::new());
    static INSIDE: Cell<bool> = const { Cell::new(false) };
    /// Whether the kernel is running on this thread (its views are served only then).
    #[cfg(any(test, feature = "fake"))]
    static RUNNING: Cell<bool> = const { Cell::new(false) };
    /// The ranges the last call's kernel viewed (the proof's and the tests' look at the pages the hook read).
    #[cfg(any(test, feature = "fake"))]
    static VIEWED: RefCell<Vec<(u64, u64)>> = const { RefCell::new(Vec::new()) };
}

/// The kernel's `view`: the host pointer of the guest bytes `[a, a + n)` themselves, to read (in the window, outside
/// the routine's stack frames), or null (the kernel declines). The kernel's page-touch contract applies to each view.
extern "C" fn view(a: u64, n: u64) -> *const c_void {
    if n == 0 {
        return core::ptr::null();
    }
    #[cfg(any(test, feature = "fake"))]
    if !RUNNING.get() {
        return core::ptr::null();
    }
    let Some(p) = crate::guest(a, n) else { return core::ptr::null() };
    #[cfg(any(test, feature = "fake"))]
    VIEWED.with_borrow_mut(|v| v.push((a, n)));
    p.cast_const().cast()
}

/// `f_802c7420`.
struct Pass<const MEMOIZE: bool>;

impl<const MEMOIZE: bool> Whole for Pass<MEMOIZE> {
    const PIECE: Piece = Piece::Pass;
    const FN: u64 = PASS_FN;
    const RET: Ret = Ret::Dead;
    const FRAME: u64 = PASS_FRAME;
    fn frame_top(c: &Ctx) -> u64 {
        c.x[29].saturating_add(16).max(c.x[31].saturating_add(FRAME_PASSES + 4))
    }
    fn code() -> Option<&'static native_hook::Stock> {
        // The plain callback is only installed for stock code. Check mode still reports patched calls.
        (!MEMOIZE).then_some(&crate::layout::PASS_CODE)
    }
    type Staged = Answer;
    fn staged() -> &'static LocalKey<RefCell<Answer>> {
        &ANSWER
    }
    fn inside() -> &'static LocalKey<Cell<bool>> {
        &INSIDE
    }
    fn answer(c: &Ctx, s: &mut Answer) -> Result<(), Reason> {
        // (check mode runs the kernel on every call: it is what is compared)
        let key = (c.x[MODEL_X], c.x[BINDINGS_X], c.x[PASSES_X] as u32 & 1);
        // (the declined-model memory first: a call it skips costs no more than this)
        if MEMOIZE && again(key) {
            return Err(Reason::Again);
        }
        #[cfg(any(test, feature = "fake"))]
        {
            s.begin();
            VIEWED.with_borrow_mut(Vec::clear);
        }
        if !s.room() {
            return Err(Reason::PassScratch);
        }
        s.runs.clear();
        let call = PassCall {
            model: c.x[MODEL_X],
            bindings: c.x[BINDINGS_X],
            passes: key.2,
            fz: crate::fz(c.fpcr),
            library: &raw const PASS_LIBRARY,
            view,
            image: s.image.ptr,
            image_base: s.image.base,
            image_bytes: s.image.bytes,
            store: s.store.as_mut_ptr().cast(),
            runs: s.runs.as_mut_ptr(),
        };
        #[cfg(any(test, feature = "fake"))]
        RUNNING.set(true);
        let (mut listed, mut why): (u32, c_int) = (0, 0);
        // Use the proof's float controls and preserve the caller's flags even on at_default's fast path.
        let caller = native_hook::fp::mxcsr();
        let done = native_hook::fp::at_default(|| kernel()(&call, &mut listed, &mut why));
        if native_hook::fp::mxcsr() != caller {
            // SAFETY: the thread's original MXCSR, including flags.
            unsafe { native_hook::fp::set_mxcsr(caller) };
        }
        #[cfg(any(test, feature = "fake"))]
        RUNNING.set(false);
        // (the whole list checked here, while the routine's frame is set: nothing is stored yet)
        // SAFETY: a successful kernel initializes the reported prefix of the reserved run list.
        let accepted = done != 0 && unsafe { s.accept(listed) };
        if MEMOIZE {
            remember(key, if done == 0 { !TRANSIENT.contains(&why) } else { !accepted });
        }
        if done == 0 {
            return Err(Reason::Kernel(why));
        }
        if !accepted {
            return Err(Reason::Output);
        }
        Ok(())
    }
    fn writes(s: &Answer, f: &mut dyn FnMut(u64, &[u8])) {
        s.each(f);
    }
    fn outputs(_: &Answer, _: &mut dyn FnMut(u64, u64)) {
        // (every run was accepted in `answer`, by the same test as `crate::store`'s)
    }
    fn publish(s: &mut Answer) {
        s.publish();
    }
    fn destinations(entry: &Regs) -> Option<Vec<Region>> {
        comparison_regions(entry).map(|(destinations, _)| destinations)
    }
}

/// Follow the possible destinations independently of the answer. Track the live binding table as status stores
/// change it, while keeping the captured animation state. Bound both the walk and its snapshots: an incomplete
/// graph has no comparison. A clip may scatter to a binding index past the skeleton's count.
fn comparison_regions(entry: &Regs) -> Option<(Vec<Region>, Vec<Region>)> {
    let u64_at = |a| peek(a).map(u64::from_le_bytes);
    let u32_at = |a| peek(a).map(u32::from_le_bytes);
    let u16_at = |a| peek(a).map(u16::from_le_bytes);
    let mut regions = Vec::new();
    if entry.x[PASSES_X] & 1 == 0 {
        return Some((regions, Vec::new()));
    }
    let (model, bind) = (entry.x[MODEL_X], entry.x[BINDINGS_X]);
    let state = u64_at(model.checked_add(MODEL_STATE)?)?;
    if (u32_at(state.checked_add(STATE_DESCRIPTORS)?)? as i32) <= 0 {
        return Some((regions, Vec::new()));
    }
    let mut room = PASS_MAX_RUNS as u64;
    let mut follow = |count: u64| {
        room = room.checked_sub(count)?;
        Some(0..count)
    };
    let mut bytes_left = PASS_STORE_BYTES as u64;
    let mut add = |at: u64, n: u64, what| {
        if n == 0 {
            return Some(());
        }
        at.checked_add(n)?;
        bytes_left = bytes_left.checked_sub(n)?;
        if regions.len() == PASS_MAX_RUNS {
            return None;
        }
        regions.push(Region { at, n: n as usize, what, unit: 0 });
        Some(())
    };
    add(state.checked_add(STATE_SELECTED_OBJECT)?, 8, "the selected object")?;
    add(state.checked_add(STATE_SELECTED_GROUP)?, 2, "the selected group")?;
    add(state.checked_add(STATE_SELECTED_LAYER)?, 2, "the selected layer")?;
    let pose = state.checked_add(STATE_POSE)?;
    add(pose.checked_add(POSE_COUNT)?, 2, "the pose's count")?;
    add(pose.checked_add(POSE_FLAGS)?, 4, "the pose's flags")?;

    let mut indices = std::collections::BTreeSet::new();
    let mut clocks = std::collections::BTreeSet::new();
    let layers = u64_at(state.checked_add(STATE_LAYER_ARRAY)?)?;
    if layers != 0 {
        // Out-of-range layer IDs select element zero, including when the declared count is zero.
        let count = u64::from(u32_at(state.checked_add(STATE_LAYERS)?)?.max(1));
        let layer_end = layers.checked_add(LAYER * count)?;
        for i in follow(count)? {
            let layer = layers.checked_add(LAYER * i)?;
            let clip = layer.checked_add(LAYER_CLIP)?;
            add(layer.checked_add(LAYER_FLAGS)?, 2, "a layer's flags")?;
            add(clip.checked_add(CLIP_CLOCK)?, 4, "a clip's last sampled clock")?;
            // The current clock may live in any layer, and several clips can point at it. Snapshot its bytes
            // independently of clip +64, even when unchanged. Follow pointers wholly inside the array.
            let clock = u64_at(clip.checked_add(CLIP_CLOCK_PTR)?)?;
            if (layers..=layer_end - 4).contains(&clock) {
                clocks.insert(clock);
            }
            let n = u64::from(u16_at(clip.checked_add(CLIP_RESULT_COUNT)?)?);
            if n == 0 {
                continue;
            }
            let results = u64_at(clip.checked_add(CLIP_RESULTS)?)?;
            add(results, CLIP_RESULT * n, "a clip's results")?;
            let bindings = u64_at(clip.checked_add(CLIP_BINDINGS)?)?;
            let capacity = u32_at(clip.checked_add(CLIP_CACHE_CAPACITY)?)? as i32;
            let used = u32_at(clip.checked_add(CLIP_CACHE_USED)?)? as i32;
            let cache = if (1..=capacity).contains(&used) { u64_at(clip.checked_add(CLIP_CACHE)?)? } else { 0 };
            let heads = u64_at(clip.checked_add(CLIP_HEADERS)?)?;
            let mut curves = 0u64;
            for k in follow(n)? {
                let binding = u32_at(bindings.checked_add(4 * k)?)?;
                let index = binding & 0x7fff;
                if binding >> 31 == 0 && index != 0x7fff {
                    indices.insert(u64::from(index));
                }
                if cache != 0 {
                    curves += u64::from(peek::<1>(heads.checked_add(CLIP_HEADER * k + HEADER_CURVE_COUNT)?)?[0]);
                }
            }
            add(cache, curves * CACHE_BYTES, "a clip's curve cache records")?;
        }
    }
    let cells_at = bind.checked_add(BIND_CELLS)?;
    let mut cells = None;
    let groups = u32_at(state.checked_add(STATE_GROUPS)?)?;
    let group_array = if groups == 0 { 0 } else { u64_at(state.checked_add(STATE_GROUP_ARRAY)?)? };
    let mut bones = 0;
    for g in follow(u64::from(groups))? {
        let group = group_array.checked_add(GROUP * g)?;
        if u16_at(group.checked_add(GROUP_ACTIVE)?)? == 0 {
            continue;
        }
        let table = match cells {
            Some(table) => table,
            None => u64_at(cells_at)?,
        };
        let cell = u64_at(table.checked_add(8 * g)?)?;
        if cell == 0 {
            continue;
        }
        let obj = u64_at(cell)?;
        if obj == 0 {
            continue;
        }
        let status = obj.checked_add(OBJ_STATUS)?;
        // Snapshot the status even when it lands in either argument header. Only the table is reloaded by the
        // primary part; its next group sees bit 8 of this status word set.
        add(status, 2, "an object's status")?;
        cells = Some(if status == cells_at { table | OBJ_STATUS_SELECTED } else { table });
        let skel = u64_at(obj.checked_add(OBJ_SKELETON)?)?;
        if skel == 0 {
            continue;
        }
        let n = u64::from(u16_at(skel.checked_add(SKEL_BONES)?)?);
        bones = bones.max(n);
        let out = u64_at(skel.checked_add(SKEL_OUTPUT)?)?;
        for i in follow(n)?.chain(indices.range(n..).copied()) {
            let at = out.checked_add(OUTPUT * i)?;
            add(at, 4, "an output bone's header word")?;
            add(at.checked_add(OUTPUT_BODY)?, OUTPUT - OUTPUT_BODY, "an output bone's body")?;
        }
    }
    let recs = u64_at(pose.checked_add(POSE_RECORDS)?)?;
    if recs != 0 {
        add(recs, ACCUMULATOR * bones, "the pose's accumulators")?;
    }
    if clocks.len() + regions.len() > PASS_MAX_RUNS || clocks.len() as u64 * 4 > bytes_left {
        return None;
    }
    let observations = clocks.into_iter().map(|at| Region { at, n: 4, what: "a clip's current clock", unit: 0 });
    Some((regions, observations.collect()))
}

/// The guest ranges the last call on this thread viewed (the tests' and the offline proof's look at the pages the hook
/// read).
#[cfg(any(test, feature = "fake"))]
pub(crate) fn last_reads() -> Vec<(u64, u64)> {
    VIEWED.with_borrow(Clone::clone)
}

/// Whether this thread has allocated the pass's storage.
#[cfg(test)]
pub(crate) fn has_storage() -> bool {
    ANSWER.with_borrow(|s| !s.store.is_empty())
}

#[cfg(test)]
pub(crate) fn run_list_len() -> usize {
    ANSWER.with_borrow(|s| s.runs.len())
}

#[cfg(test)]
thread_local! {
    pub(crate) static FAIL_SCRATCH_RESERVE: Cell<bool> = const { Cell::new(false) };
}

/// The last call on this thread's requests and its list: views, runs listed (none when it declined).
#[cfg(any(test, feature = "fake"))]
pub(crate) fn last_requests() -> (usize, usize) {
    (VIEWED.with_borrow(Vec::len), ANSWER.with_borrow(|s| s.runs.len()))
}

/// The guest ranges the last call on this thread wrote (none when it declined).
#[cfg(any(test, feature = "fake"))]
pub(crate) fn last_writes() -> Vec<(u64, u64)> {
    ANSWER.with_borrow(|s| s.stored.clone())
}

/// The three saved arguments read again by the remainder (SP and FP are checked separately).
fn saved_inputs(r: &Regs) -> Option<([u8; 8], [u8; 4], [u8; 8])> {
    Some((
        peek(r.x[31].checked_add(FRAME_MODEL)?)?,
        peek(r.x[31].checked_add(FRAME_PASSES)?)?,
        peek(r.x[29].checked_sub(FRAME_BINDINGS_BELOW_FP)?)?,
    ))
}

/// The entry state and expected destinations waiting for this thread to reach the secondary part.
struct Pending {
    context: *const Ctx,
    regs: Regs,
    expected: whole::Expected,
    saved: ([u8; 8], [u8; 4], [u8; 8]),
}

thread_local! {
    static PENDING: RefCell<Option<Pending>> = const { RefCell::new(None) };
}

/// The current guest invocation is executing a primary reference on this worker. A fiber using a
/// different context, or a caller above an abandoned frame, is outside that reference.
pub(crate) fn in_reference(c: &Ctx) -> bool {
    PENDING
        .with_borrow(|pending| pending.as_ref().is_some_and(|p| core::ptr::eq(p.context, c) && c.x[31] <= p.regs.x[31]))
}

/// A nonzero answer skips the translated primary part.
pub(crate) fn on_pass(cx: &mut SiteCx<'_, '_>) -> i32 {
    // SAFETY: the lifted code lends the current context to the callback.
    unsafe { on_pass_direct(crate::ctx(cx)) }
}

/// The same plain callback in the lift's slot ABI, without the Rust site trampoline.
///
/// # Safety
/// `ctx` is the live guest context exclusively lent to this callback.
pub(crate) unsafe extern "C" fn on_pass_direct(ctx: *mut Ctx) -> i32 {
    #[cfg(any(test, feature = "fake"))]
    // SAFETY: the caller lends the current context for the duration of the callback.
    let result = ANSWER.with_borrow_mut(|answer| unsafe { whole::plain_into::<Pass<true>>(ctx, answer) });
    #[cfg(not(any(test, feature = "fake")))]
    let result = PLAIN_ANSWER.with(|answer| {
        // SAFETY: this worker exclusively owns its buffer. This callback never runs guest code or yields.
        // The kernel's only callback, view, reads the guest window and frame bounds without borrowing the buffer.
        unsafe { whole::plain_into::<Pass<true>>(ctx, &mut *answer.get()) }
    });
    plain_result(result)
}

/// Installed when the run's A/B plan can switch off this pass.
pub(crate) fn on_pass_ab(cx: &mut SiteCx<'_, '_>) -> i32 {
    if crate::pass_ab_off() {
        return plain_result(Err(Reason::Ab));
    }
    on_pass(cx)
}

fn plain_result(result: Result<(), Reason>) -> i32 {
    if result == Err(Reason::PassScratch) {
        crate::stats::pass_scratch_failure();
        return 0;
    }
    #[cfg(test)]
    return crate::stats::plain_done(Piece::Pass, result);
    #[cfg(not(test))]
    i32::from(result.is_ok())
}

/// Stage the answer and let the same invocation execute its translated primary part.
pub(crate) fn on_pass_check(cx: &mut SiteCx<'_, '_>) -> i32 {
    use crate::stats::{self, S};
    let k = Piece::Pass;
    let regs = Regs::of(cx);
    // SAFETY: the callback owns its context, read only while staging the answer.
    let c = unsafe { &*crate::ctx(cx) };
    let answer = ANSWER.with_borrow_mut(|s| {
        whole::answer::<Pass<false>>(c, s)?;
        Ok(comparison_regions(&regs).and_then(|(destinations, observations)| {
            whole::Expected::from_regions::<Pass<false>>(s, destinations, observations)
        }))
    });
    if matches!(answer, Err(Reason::PassScratch)) {
        // Scratch is kept after the first successful reservation, so this worker has no pending comparison yet.
        stats::pass_scratch_failure();
        return 0;
    }
    if PENDING.take().is_some() {
        stats::count(k, S::Pending, -1);
        stats::count(k, S::Unchecked, 1);
    }
    stats::count(k, S::Calls, 1);
    match answer {
        Ok(expected) => {
            stats::count(k, S::Native, 1);
            if let Some((expected, saved)) = expected.zip(saved_inputs(&regs)) {
                PENDING.set(Some(Pending { context: c, regs, expected, saved }));
                stats::count(k, S::Pending, 1);
            } else {
                stats::count(k, S::Unchecked, 1);
            }
        }
        Err(why) => stats::lifted(k, why),
    }
    stats::call_done();
    0
}

/// The check-only before site. The remainder sees the translated primary part's original result.
pub(crate) fn on_pass_end(cx: &mut SiteCx<'_, '_>) -> i32 {
    use crate::stats::{self, S};
    let context = crate::ctx(cx).cast_const();
    let want = PENDING
        .with_borrow_mut(|slot| if slot.as_ref().is_some_and(|p| p.context == context) { slot.take() } else { None });
    let Some(want) = want else { return 0 };
    let got = Regs::of(cx);
    let regs = &want.regs;
    let live = (1 << BINDINGS_X) | (1 << 12) | (1 << MODEL_X) | (1 << 29) | (1 << 31);
    let diff = want
        .expected
        .diff()
        .or_else(|| native_hook::check::kept_diff(regs, &got, live, 0))
        .or_else(|| (regs.x[PASSES_X] as u32 != got.x[PASSES_X] as u32).then(|| "pass mask changed".into()))
        .or_else(|| (saved_inputs(&got) != Some(want.saved)).then(|| "saved frame arguments changed".into()))
        .or_else(|| (regs.fpcr != got.fpcr).then(|| "FPCR changed".into()));
    stats::count(Piece::Pass, S::Pending, -1);
    stats::count(Piece::Pass, S::Checked, 1);
    if let Some(what) = diff {
        stats::mismatch(Piece::Pass, &what);
    }
    stats::commit();
    0
}
