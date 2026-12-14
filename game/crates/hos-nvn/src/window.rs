//! Window state lives in guest memory. Texture entries remain guest addresses
//! and are translated afresh by the host at each use.

use core::ffi::c_void;
use core::mem::offset_of;
use core::ptr;
use core::sync::atomic::{AtomicU32, Ordering::Relaxed};

#[repr(C)]
struct Builder {
    device: *mut c_void,
    native: u64,
    count: i32,
    interval: i32,
    active: i32,
    textures: [u64; 4],
}

#[repr(C)]
struct Window {
    magic: u32,
    count: i32,
    interval: i32,
    next: i32,
    active: i32,
    crop: [i32; 4],
    textures: [u64; 4],
    presents: u64,
}

const _: () = {
    assert!(size_of::<Builder>() == 64 && offset_of!(Builder, native) == 8 && offset_of!(Builder, textures) == 32);
    assert!(size_of::<Window>() == 80 && offset_of!(Window, crop) == 20 && offset_of!(Window, textures) == 40);
};

/// # Safety
/// The caller checks the span and owns all fields following the device.
#[allow(unsafe_code)]
#[unsafe(no_mangle)]
unsafe extern "C" fn hos_nvn_window_defaults(dst: *mut Builder) {
    // SAFETY: clear all bytes after the device, including padding. The device may be unset.
    const START: usize = offset_of!(Builder, native);
    unsafe {
        dst.cast::<u8>().add(START).write_bytes(0, size_of::<Builder>() - START);
        (*dst).interval = 1;
    }
}

setter!(hos_nvn_window_device, *mut c_void, device);
setter!(hos_nvn_window_native, u64, native);
setter!(hos_nvn_window_builder_active, i32, active);
setter!(hos_nvn_window_builder_interval, i32, interval);

getter!(hos_nvn_window_get_native, Builder, native, u64);
getter!(hos_nvn_window_get_builder_interval, Builder, interval, i32);
getter!(hos_nvn_window_get_interval, Window, interval, i32);
getter!(hos_nvn_window_count, Window, count, i32);

/// # Safety
/// The caller owns the builder and validates the input span of up to four addresses.
#[allow(unsafe_code)]
#[unsafe(no_mangle)]
unsafe extern "C" fn hos_nvn_window_textures(dst: *mut Builder, n: u32, src: *const u8) {
    // SAFETY: the C boundary rejects n > 4 and null nonempty arrays.
    // Copy bytes to accept unaligned guest arrays. Preserve all unused entries.
    unsafe {
        (*dst).count = n as i32;
        if n != 0 {
            ptr::copy(src, (&raw mut (*dst).textures).cast(), n as usize * 8);
        }
    }
}

/// # Safety
/// Both spans are checked. The host owns the output and the builder's count,
/// interval, active count and selected texture addresses are readable.
#[allow(unsafe_code)]
#[unsafe(no_mangle)]
unsafe extern "C" fn hos_nvn_window_init(dst: *mut Window, src: *const Builder) -> i32 {
    // SAFETY: initialize the complete guest object even on rejection. Only
    // read texture addresses after the count has been checked.
    unsafe {
        dst.write_bytes(0, 1);
        (*dst).magic = u32::from_le_bytes(*b"WIND");
        let count = (*src).count;
        (*dst).count = count;
        (*dst).interval = (*src).interval;
        let active = if (*src).active == 0 { count } else { (*src).active };
        (*dst).active = active;
        if !(2..=4).contains(&count) || !(2..=count).contains(&active) {
            return 0;
        }
        for i in 0..count as usize {
            (*dst).textures[i] = (*src).textures[i];
        }
    }
    1
}

#[allow(unsafe_code)]
#[unsafe(no_mangle)]
extern "C" fn hos_nvn_window_set_active(dst: &mut i32, count: i32, active: i32) -> i32 {
    if !(2..=count).contains(&active) {
        return 0;
    }
    *dst = active;
    1
}

#[allow(unsafe_code)]
#[unsafe(no_mangle)]
extern "C" fn hos_nvn_window_active(active: i32, count: i32) -> i32 {
    if active != 0 { active } else { count }
}

/// # Safety
/// The caller owns the interval and supplies a synchronous host pacing callback
/// which borrows the context only for this call.
#[allow(unsafe_code)]
#[unsafe(no_mangle)]
unsafe extern "C" fn hos_nvn_window_interval(
    dst: *mut i32,
    requested: i32,
    ctx: *mut c_void,
    apply: unsafe extern "C" fn(*mut c_void, i32, i32, i32) -> i32,
) {
    static LOGGED: AtomicU32 = AtomicU32::new(0);
    // SAFETY: read and commit only this field, never borrow it across the host call.
    unsafe {
        let old = *dst;
        let log = old != requested && LOGGED.try_update(Relaxed, Relaxed, |n| (n < 6).then_some(n + 1)).is_ok();
        *dst = apply(ctx, old, requested, i32::from(log));
    }
}

/// The guest sees the old counter modulo the active count, before the host
/// gives up its virtual core. An unset count leaves the counter alone.
#[allow(unsafe_code)]
#[unsafe(no_mangle)]
extern "C" fn hos_nvn_window_next(counter: &mut i32, active: i32) -> i32 {
    if active == 0 {
        return 0;
    }
    let next = *counter;
    *counter = next.wrapping_add(1);
    next.wrapping_rem(active)
}

/// # Safety
/// The checked window's crop is readable and writable. The new crop lives
/// separately on the host stack. The logger borrows it for the call only.
#[allow(unsafe_code)]
#[unsafe(no_mangle)]
unsafe extern "C" fn hos_nvn_window_crop(win: *mut Window, crop: &[i32; 4], log: extern "C" fn(&[i32; 4])) {
    // SAFETY: keep no references into guest memory across the log call.
    unsafe {
        if (*win).crop != *crop {
            log(crop);
            (*win).crop = *crop;
        }
    }
}

/// # Safety
/// The window is readable and the output holds four writable integers.
#[allow(unsafe_code)]
#[unsafe(no_mangle)]
unsafe extern "C" fn hos_nvn_window_get_crop(win: *const Window, out: *mut [i32; 4]) -> i32 {
    // SAFETY: read before writing, including if the caller points into the window.
    unsafe {
        let crop = (*win).crop;
        if crop[2] == 0 && crop[3] == 0 && (*win).count != 0 {
            return 0; // the host resolves texture zero for its current dimensions
        }
        out.write(crop);
    }
    1
}

#[repr(C)]
struct PresentHost {
    now: extern "C" fn() -> i64,
    flush: extern "C" fn(),
    away: extern "C" fn() -> i32,
    back: extern "C" fn(),
    texture: unsafe extern "C" fn(*const Window, *const u64, *mut u64) -> *const c_void,
    present: unsafe extern "C" fn(*const c_void, *const i32),
    trial: unsafe extern "C" fn(*const c_void, *const i32, u64),
    completed: extern "C" fn(&[i64; 4]),
}

/// # Safety
/// The caller checks the stable guest window and its declared count, owns the
/// presentation counter and supplies a disjoint diagnostic output. The host
/// translates a slot at use, consumes the crop synchronously and retains no
/// pointers. No reference into guest memory spans a callback.
#[allow(unsafe_code)]
#[unsafe(no_mangle)]
unsafe extern "C" fn hos_nvn_present(
    win: *mut Window,
    index: i32,
    trace: i32,
    host: &PresentHost,
    rejected: &mut core::mem::MaybeUninit<u64>,
) -> i32 {
    // SAFETY: both paths use the checked window and the same synchronous callbacks.
    let result =
        unsafe { if trace != 0 { present::<true>(win, index, host) } else { present::<false>(win, index, host) } };
    match result {
        Ok(()) => 1,
        Err(address) => {
            rejected.write(address);
            0
        }
    }
}

/// # Safety
/// Same checked window, index and synchronous callbacks as hos_nvn_present.
#[allow(unsafe_code)]
unsafe fn present<const TRACE: bool>(win: *mut Window, index: i32, host: &PresentHost) -> Result<(), u64> {
    let stamp = || if TRACE { (host.now)() } else { 0 };
    let start = stamp();
    (host.flush)();
    let away = (host.away)();
    let before = stamp();
    let mut generation = 0;
    // SAFETY: a corrupted guest count cannot enlarge the four slots. Form
    // only a checked raw pointer into the stable window. The host acquires
    // the preview generation before it reads that slot, then checks the
    // texture range. Both renderer calls consume their inputs immediately.
    unsafe {
        let slot = if (0..4).contains(&index) { &raw const (*win).textures[index as usize] } else { ptr::null() };
        let texture = (host.texture)(win, slot, &raw mut generation);
        if texture.is_null() {
            // On failure the host returned the rejected address instead.
            if away != 0 {
                (host.back)();
            }
            return Err(generation);
        }
        let crop = (&raw const (*win).crop).cast();
        if generation == 0 {
            (host.present)(texture, crop);
        } else {
            (host.trial)(texture, crop, generation);
        }
    }
    let rendered = stamp();
    if away != 0 {
        (host.back)();
    }
    let resumed = stamp();
    // SAFETY: update only the caller's counter, before the global host count.
    unsafe { (*win).presents = (*win).presents.wrapping_add(1) };
    if TRACE {
        (host.completed)(&[start, before, rendered, resumed]);
    } else {
        (host.completed)(&[0; 4]);
    }
    Ok(())
}
