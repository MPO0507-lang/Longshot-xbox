//! The actor distance walk on a host kernel written from the behavioural spec in
//! `docs/dev/reference/native-spatial/`. The C adapter implements the lift's direct-call ABI behind the area's switch byte.
//! Check mode runs the read-only kernel and compares its result with the lifted body, whose result is kept.

#![allow(unsafe_code)]

mod layout;
mod stats;

use core::sync::atomic::{AtomicU8, Ordering::Relaxed};
use host_sys::ctx::Ctx;
use native_hook::{Mode, Regs};

const SWITCH: &str = "HOS_NATIVE_SPATIAL";
type Body = unsafe extern "C" fn(*mut Ctx);

/// 0 runs the lift, 1 tries the native adapter, and 2 compares it with the lift.
#[unsafe(no_mangle)]
#[allow(non_upper_case_globals)]
pub static hos_native_spatial: AtomicU8 = AtomicU8::new(0);

/// Sets the area's byte before the guest starts. A native run can bind it to HOS_AB.
pub fn start() {
    let mode = native_hook::read_mode(SWITCH);
    hos_native_spatial.store(mode as u8, Relaxed);
    if mode == Mode::On {
        host_sys::paths::ab_bind(c"HOS_NATIVE_SPATIAL", &hos_native_spatial);
    }
}

/// Logs the final check-mode totals.
pub fn end() {
    if hos_native_spatial.load(Relaxed) == Mode::Check as u8 {
        stats::end();
    }
}

/// The C check entry's comparison. The kernel reads guest memory and returns one integer, so it needs no shadow
/// writes. Take the preserved state before the lifted call and always keep the lifted context.
///
/// # Safety
///
/// `c` is the running thread's context and `body` is the same call's lifted function.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn spatial_compare(c: *mut Ctx, body: Body, path: i32, result: u32, reason: i32) {
    // SAFETY: the C entry gets the same context and body the lift would call.
    let expected = (path != 0).then(|| unsafe { Regs::load(c) });
    unsafe { body(c) };
    let difference = expected.and_then(|mut expected| {
        expected.x[layout::RESULT_X] = u64::from(result);
        // SAFETY: same thread, at the return from the body.
        native_hook::check::kept_diff(&expected, &unsafe { Regs::load(c) }, 1 << layout::RESULT_X, 0)
    });
    stats::record(path, reason, difference.as_deref());
}

/// Exposes the fake host's image span to the same C adapter used in the game.
///
/// # Safety
///
/// Both pointers are writable for one word.
#[cfg(any(test, feature = "fake"))]
#[unsafe(no_mangle)]
pub unsafe extern "C" fn spatial_fake_image_span(base: *mut u64, end: *mut u64) {
    let (lo, hi) = host_sys::info::image_span();
    // SAFETY: the C fake adapter passed two output words.
    unsafe {
        *base = lo;
        *end = hi;
    }
}

#[cfg(test)]
mod tests;
