//! The host's float control (x86's MXCSR) around a kernel.
//!
//! Since `LONGSHOT_FP_NATIVE` (#2235, on by default) a game thread's MXCSR follows the guest's FPCR.FZ: FTZ and DAZ set
//! while FZ is 1 (`a64_fpn_mxcsr`, host/hos_thread.c), so a hook is entered at `0x9FC0` while the game runs with FZ.
//! An area's kernels were proven exact against the game's routine entered at the default word, `0x1F80`, and a kernel
//! that leaves MXCSR's control bits as it finds them computes under the caller's: a flush the proof never saw, or a
//! flag DAZ keeps from being raised. [`at_default`] enters a kernel at the word it was proven at and puts the caller's
//! back, so the proof holds on the game's threads as written. A kernel proven at the game's own float control (entered
//! at `0x1F80`, or `0x9FC0` while the call runs with FZ) is run by [`at_game_fz`], which on the game's threads finds
//! that word already there and writes nothing. A kernel that sets every control bit it depends on itself needs no
//! guard.

//! The restore discards new host exception flags. The lift leaves the guest's cumulative FPSR flags unchanged.
//! Kernels decline inputs outside their proven float contract, and check mode compares guest FPSR with the lift.
//! The closures call non-unwinding C kernels and return normally to the restore.

/// MXCSR's default: round to nearest, every exception masked, FTZ and DAZ clear, no flag.
pub const DEFAULT: u32 = 0x1F80;
/// MXCSR while the guest runs with FPCR.FZ: [`DEFAULT`] with FTZ (bit 15) and DAZ (bit 6).
pub const FLUSH: u32 = DEFAULT | 0x8000 | 0x40;
/// The six exception flags (sticky), which the kernel is entered with as the caller had them.
const FLAGS: u32 = 0x3F;

/// The calling thread's MXCSR (x86-64); [`DEFAULT`] elsewhere.
#[inline(always)]
pub fn mxcsr() -> u32 {
    #[cfg(target_arch = "x86_64")]
    {
        let mut word: u32 = 0;
        // SAFETY: stores the calling thread's MXCSR into a local; reads no other memory.
        unsafe { std::arch::asm!("stmxcsr [{}]", in(reg) &mut word, options(nostack, preserves_flags)) };
        word
    }
    #[cfg(not(target_arch = "x86_64"))]
    DEFAULT
}

/// Sets the calling thread's MXCSR (x86-64; nothing elsewhere).
///
/// # Safety
/// `word` must be a valid MXCSR (no reserved bit set), and every float operation of the caller after it runs under it
/// until it is put back.
#[inline(always)]
pub unsafe fn set_mxcsr(word: u32) {
    #[cfg(target_arch = "x86_64")]
    // SAFETY: the caller's contract: a valid word, and the caller puts its own back.
    unsafe {
        std::arch::asm!("ldmxcsr [{}]", in(reg) &word, options(nostack, preserves_flags, readonly))
    };
    #[cfg(not(target_arch = "x86_64"))]
    let _ = word;
}

/// Runs `kernel` with MXCSR at [`DEFAULT`] (the caller's six flags kept), the word the area's offline proofs entered
/// their kernels at, and puts the caller's whole word back after; on a thread already there, no write at all. Two
/// `ldmxcsr` a call on the game's threads (FZ set); none off x86-64.
#[inline(always)]
pub fn at_default<R>(kernel: impl FnOnce() -> R) -> R {
    let caller = mxcsr();
    let entry = DEFAULT | (caller & FLAGS);
    if caller == entry {
        return kernel();
    }
    // SAFETY: `entry` is the default control word with the caller's flags; the caller's word is put back below.
    unsafe { set_mxcsr(entry) };
    let out = kernel();
    // SAFETY: the word this thread had on entry.
    unsafe { set_mxcsr(caller) };
    out
}

/// Runs `kernel` with MXCSR at [`FLUSH`] when `fz` is set, else at [`DEFAULT`] (the caller's six flags kept): the game's
/// own float control for a call under FPCR.FZ or not, the word a kernel written to that contract was proven at; and
/// puts the caller's whole word back after. On a thread already there (the game's threads since #2235, whose MXCSR
/// follows FZ) it writes MXCSR not at all: one `stmxcsr` and a compare a call. None off x86-64.
#[inline(always)]
pub fn at_game_fz<R>(fz: bool, kernel: impl FnOnce() -> R) -> R {
    let caller = mxcsr();
    let entry = if fz { FLUSH } else { DEFAULT } | (caller & FLAGS);
    if caller == entry {
        return kernel();
    }
    // SAFETY: `entry` is a valid control word (FLUSH or DEFAULT) with the caller's flags; the caller's word is put
    // back below.
    unsafe { set_mxcsr(entry) };
    let out = kernel();
    // SAFETY: the word this thread had on entry.
    unsafe { set_mxcsr(caller) };
    out
}
