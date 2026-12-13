//! CPU events. Queued wait and signal commands are written by records::effects.

use crate::{Read, Write};
use core::cell::Cell;
use core::ffi::c_void;
use core::mem::{MaybeUninit, offset_of};
use core::sync::atomic::{AtomicI32, Ordering::Relaxed};

pub(crate) const ADD: u32 = 1;

#[repr(C)]
struct Builder {
    pool: *const c_void,
    offset: i64,
}

#[repr(C)]
struct Event {
    magic: u32,
    gpu: u64,
}

const _: () = {
    assert!(size_of::<Builder>() == 16 && offset_of!(Builder, offset) == 8);
    assert!(size_of::<Event>() == 16 && offset_of!(Event, gpu) == 8);
};

#[allow(unsafe_code)]
#[unsafe(no_mangle)]
extern "C" fn hos_nvn_event_storage(dst: &mut MaybeUninit<Builder>, pool: *const c_void, offset: i64) {
    dst.write(Builder { pool, offset });
}

/// # Safety
/// The caller checks the span and owns the event during initialization.
#[allow(unsafe_code)]
#[unsafe(no_mangle)]
unsafe extern "C" fn hos_nvn_event_init(dst: *mut Event, base: u64, offset: i64) {
    // SAFETY: field stores preserve the guest's padding.
    unsafe {
        (*dst).magic = u32::from_le_bytes(*b"EVNT");
        (*dst).gpu = base.wrapping_add_signed(offset);
    }
}

/// # Safety
/// The caller owns the magic field of the checked event.
#[allow(unsafe_code)]
#[unsafe(no_mangle)]
unsafe extern "C" fn hos_nvn_event_finalize(dst: *mut Event) {
    // SAFETY: finalization leaves the storage address intact.
    unsafe { (*dst).magic = 0 };
}

/// # Safety
/// The synchronous callback writes at most four bytes without retaining the pointer.
#[allow(unsafe_code)]
#[unsafe(no_mangle)]
pub(crate) unsafe extern "C" fn hos_nvn_event_value(gpu: u64, read: Read) -> u32 {
    let mut value = 0u32;
    // SAFETY: even a failed read may fill a prefix. All remaining bytes stay zero.
    unsafe { read(gpu, (&raw mut value).cast(), 4) };
    value
}

/// # Safety
/// The event's address field stays readable across the synchronous callbacks.
/// Read and write may access up to four bytes and must not retain pointers.
#[allow(unsafe_code)]
#[unsafe(no_mangle)]
unsafe extern "C" fn hos_nvn_event_signal(
    event: *const Event,
    mode: u32,
    mut value: u32,
    read: Read,
    write: Write,
    notify: extern "C" fn(u64, u32),
) {
    // SAFETY: the live local supplies four bytes. Do not borrow the event across
    // a guest write. The renderer gets the signal even if storage ran short.
    unsafe {
        if mode == ADD {
            value = value.wrapping_add(hos_nvn_event_value((*event).gpu, read));
        }
        write((*event).gpu, (&raw const value).cast(), 4);
        notify((*event).gpu, value);
    }
}

#[allow(unsafe_code)]
#[unsafe(no_mangle)]
extern "C" fn hos_nvn_present_nowait(env: i32, option: i32) -> i32 {
    match (env, option) {
        (0 | 1, _) => env,
        (_, ..0) => -1,
        _ => i32::from(option != 0),
    }
}

/// Keep the first definite answer. Only this integer is shared, no renderer data.
#[allow(unsafe_code)]
#[unsafe(no_mangle)]
extern "C" fn hos_nvn_present_poll(query: extern "C" fn() -> i32) -> i32 {
    static ANSWER: AtomicI32 = AtomicI32::new(-1);
    let cached = ANSWER.load(Relaxed);
    if cached >= 0 {
        return cached;
    }
    let answer = query();
    if answer < 0 {
        return -1;
    }
    ANSWER.compare_exchange(-1, answer, Relaxed, Relaxed).err().unwrap_or(answer)
}

thread_local! {
    static WATCH_NEXT_RECEIVE: Cell<bool> = const { Cell::new(false) };
}

#[allow(unsafe_code)]
#[unsafe(no_mangle)]
extern "C" fn hos_nvn_present_mark(watch: i32) {
    WATCH_NEXT_RECEIVE.set(watch != 0);
}

#[allow(unsafe_code)]
#[unsafe(no_mangle)]
extern "C" fn hos_nvn_present_take() -> i32 {
    i32::from(WATCH_NEXT_RECEIVE.replace(false))
}

#[test]
fn queue_wait_mark_stays_on_the_presenting_thread() {
    hos_nvn_present_mark(1);
    assert_eq!(std::thread::spawn(|| hos_nvn_present_take()).join().unwrap(), 0);
    assert_eq!(hos_nvn_present_take(), 1);
    assert_eq!(hos_nvn_present_take(), 0);
}
