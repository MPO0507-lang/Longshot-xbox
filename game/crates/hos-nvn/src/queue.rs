//! Queue storage and builder fields in gpu/render/rx_nvn.h.

use core::ffi::c_void;
use core::mem::{MaybeUninit, offset_of};
use core::sync::atomic::{AtomicU64, Ordering};

#[repr(C)]
struct Builder {
    device: *mut c_void,
    settings: Settings,
}

#[repr(C)]
struct Settings {
    flags: u32,
    pad: u32,
    command: u64,
    compute: u64,
    control: u64,
    flush: u64,
    memory: u64,
    size: u64,
}

#[repr(C)]
struct Queue {
    magic: u32,
    submits: u64,
}

const _: () = {
    assert!(size_of::<Builder>() == 64 && offset_of!(Builder, settings) == 8);
    assert!(offset_of!(Settings, command) == 8 && offset_of!(Settings, memory) == 40);
    assert!(size_of::<Queue>() == 16 && offset_of!(Queue, submits) == 8);
};

/// # Safety
/// The caller checks the builder span and owns its settings. SetDefaults
/// preserves even an as-yet unset device without loading it.
#[allow(unsafe_code)]
#[unsafe(no_mangle)]
unsafe extern "C" fn hos_nvn_queue_defaults(dst: *mut Builder) {
    // SAFETY: settings covers all bytes after the device, including the flag padding.
    unsafe {
        (*dst).settings = Settings {
            flags: 0,
            pad: 0,
            command: 65536,
            compute: 262144,
            control: 16384,
            flush: 4096,
            memory: 0,
            size: 0,
        };
    }
}

setter!(hos_nvn_queue_device, *mut c_void, device);
setter!(hos_nvn_queue_flags, u32, settings.flags);
setter!(hos_nvn_queue_command_size, u64, settings.command);
setter!(hos_nvn_queue_compute_size, u64, settings.compute);
setter!(hos_nvn_queue_control_size, u64, settings.control);
setter!(hos_nvn_queue_threshold, u64, settings.flush);

/// # Safety
/// The caller owns both fields. The guest address is stored, never followed.
#[allow(unsafe_code)]
#[unsafe(no_mangle)]
unsafe extern "C" fn hos_nvn_queue_memory(dst: *mut Builder, address: u64, size: u64) {
    // SAFETY: both fields fit the validated builder.
    unsafe {
        (*dst).settings.memory = address;
        (*dst).settings.size = size;
    }
}

/// # Safety
/// The three size fields of the checked builder must be readable.
#[allow(unsafe_code)]
#[unsafe(no_mangle)]
unsafe extern "C" fn hos_nvn_queue_memory_size(src: *const Builder) -> u64 {
    // SAFETY: read only the fields included in the guest allocation.
    let bytes =
        unsafe { (*src).settings.command.wrapping_add((*src).settings.compute).wrapping_add((*src).settings.control) };
    bytes.wrapping_add(4095) & !4095
}

/// # Safety
/// The caller has exclusive access to the checked queue during initialization.
#[allow(unsafe_code)]
#[unsafe(no_mangle)]
unsafe extern "C" fn hos_nvn_queue_init(dst: *mut Queue) {
    // SAFETY: preserve the four bytes of padding between the two fields.
    unsafe {
        (*dst).magic = u32::from_le_bytes(*b"QUEU");
        (*dst).submits = 0;
    }
}

/// # Safety
/// The caller owns the queue's magic field.
#[allow(unsafe_code)]
#[unsafe(no_mangle)]
unsafe extern "C" fn hos_nvn_queue_finalize(dst: *mut Queue) {
    // SAFETY: finalization leaves the submission counter intact.
    unsafe { (*dst).magic = 0 };
}

#[allow(unsafe_code)]
#[unsafe(no_mangle)]
extern "C" fn hos_nvn_queue_error(info: Option<&mut MaybeUninit<u8>>) -> u64 {
    if let Some(byte) = info {
        byte.write(0);
    }
    0
}

// Shared by submitters. This diagnostic count does not publish queue contents.
#[allow(unsafe_code)]
#[unsafe(no_mangle)]
extern "C" fn hos_nvn_queue_submit(count: &AtomicU64) -> u64 {
    count.fetch_add(1, Ordering::Relaxed).wrapping_add(1)
}

#[repr(C)]
struct Sync {
    magic: u32,
    fenced: u32,
    fence: u64,
}

const _: () = {
    assert!(size_of::<Sync>() == 16 && offset_of!(Sync, fenced) == 4 && offset_of!(Sync, fence) == 8);
};

const QUEUED: u32 = 1;
const SIGNALED: u32 = 3;

#[allow(unsafe_code)]
#[unsafe(no_mangle)]
extern "C" fn hos_nvn_sync_init(dst: &mut MaybeUninit<Sync>, native: i32) {
    let fenced = if native != 0 { SIGNALED } else { 0 };
    dst.write(Sync { magic: u32::from_le_bytes(*b"SYNC"), fenced, fence: 0 });
}

/// # Safety
/// The caller owns the checked object's magic field.
#[allow(unsafe_code)]
#[unsafe(no_mangle)]
unsafe extern "C" fn hos_nvn_sync_finalize(dst: *mut Sync) {
    // SAFETY: finalization preserves the last fence.
    unsafe { (*dst).magic = 0 };
}

/// # Safety
/// The caller has acquired the window texture and owns the sync's fence fields.
#[allow(unsafe_code)]
#[unsafe(no_mangle)]
unsafe extern "C" fn hos_nvn_sync_acquired(dst: *mut Sync) {
    // SAFETY: preserve the object's magic. Acquisition does not initialize it.
    unsafe {
        (*dst).fenced = SIGNALED;
        (*dst).fence = 0;
    }
}

/// # Safety
/// The caller keeps the sync live and writable across the callbacks. Queue
/// addresses are guest values. Only the host callback may translate them.
#[allow(unsafe_code)]
#[unsafe(no_mangle)]
unsafe extern "C" fn hos_nvn_sync_fence(
    dst: *mut Sync,
    queue: u64,
    held: extern "C" fn() -> u64,
    latest: extern "C" fn() -> u64,
    queue_fence: extern "C" fn(u64) -> u64,
) {
    // SAFETY: the two stores bracket the callbacks as in nvnQueueFenceSync.
    unsafe { (*dst).fenced = QUEUED };
    let fence = if held() == 0 {
        queue_fence(queue)
    } else {
        // A flush may reduce the held count while the backend returns its position.
        latest().wrapping_add(held())
    };
    // SAFETY: the caller retains ownership through publication.
    unsafe { (*dst).fence = fence };
}

#[repr(C)]
struct WaitHost {
    latest: extern "C" fn() -> u64,
    flush: extern "C" fn(),
    wait: extern "C" fn(u64, u64) -> i32,
    tail: extern "C" fn(u64, u64) -> i32,
    finish: extern "C" fn(),
    away: extern "C" fn() -> i32,
    back: extern "C" fn(),
    now: extern "C" fn() -> i64,
    note: extern "C" fn(i32, i64),
}

const ALREADY_SIGNALED: i32 = 0;
const SATISFIED: i32 = 1;
const EXPIRED: i32 = 2;
const FALLBACK: i32 = -1;

impl WaitHost {
    fn note_result(&self, result: i32, start: i64) -> i32 {
        (self.note)(i32::from(result == 0), start);
        if result == 0 { EXPIRED } else { SATISFIED }
    }
}

/// Return an NVN wait result or -1 when the caller must take the timed path.
///
/// # Safety
/// The checked sync stays readable across a possible flush. Access only
/// initialized fields, including when a guest has yet to fence the object.
#[allow(unsafe_code)]
#[unsafe(no_mangle)]
unsafe extern "C" fn hos_nvn_sync_poll(src: *const Sync, host: &WaitHost) -> i32 {
    // SAFETY: fenced is initialized even before the first queue operation.
    let kind = unsafe { (*src).fenced };
    if kind == 0 {
        return EXPIRED;
    }
    if kind == QUEUED {
        // SAFETY: a queued sync holds a valid fence. Zero is never ahead.
        let fence = unsafe { (*src).fence };
        if fence != 0 && fence > (host.latest)() {
            (host.flush)();
        }
    }
    // SAFETY: read the fence again after callbacks, without retaining a borrow.
    if (host.wait)(unsafe { (*src).fence }, 0) != 0 { ALREADY_SIGNALED } else { FALLBACK }
}

/// # Safety
/// The pending sync stays readable while the timed path gives up its virtual core.
#[allow(unsafe_code)]
#[unsafe(no_mangle)]
unsafe extern "C" fn hos_nvn_sync_timed(src: *const Sync, timeout: u64, block: i32, host: &WaitHost) -> i32 {
    let away = (host.away)();
    let start = (host.now)();
    let limit = if block != 0 { i64::MAX as u64 } else { timeout };
    // SAFETY: the pending sync's fence remains initialized across the handoff.
    let result = (host.wait)(unsafe { (*src).fence }, limit);
    let status = host.note_result(result, start);
    if away != 0 {
        (host.back)();
    }
    status
}

/// # Safety
/// Same sync contract as hos_nvn_sync_poll. The timeout register belongs to
/// this caller and is disjoint from the sync and host callbacks. The C wrapper
/// resumes the guest indirect call only after Rust returns FALLBACK.
#[allow(unsafe_code)]
#[unsafe(no_mangle)]
unsafe extern "C" fn hos_nvn_limiter(src: *const Sync, timeout: &mut u64, host: &WaitHost) -> i32 {
    // SAFETY: the caller keeps the sync live. The original guest call handles
    // both unfenced and already-signaled syncs.
    if unsafe { hos_nvn_sync_poll(src, host) } != FALLBACK {
        return FALLBACK;
    }
    // SAFETY: only a fenced sync can reach either tail wait.
    match (host.tail)(unsafe { (*src).fence }, 0) {
        1 => return SATISFIED,
        0 => {}
        _ => return FALLBACK,
    }
    let away = (host.away)();
    let start = (host.now)();
    // SAFETY: reload the fence after callbacks, as for the normal timed wait.
    let result = (host.tail)(unsafe { (*src).fence }, *timeout);
    if away != 0 {
        (host.back)();
    }
    // The limiter includes time spent reacquiring the core, unlike SyncWait.
    if result >= 0 {
        return host.note_result(result, start);
    }
    if *timeout != 0 && *timeout != u64::MAX {
        let spent = (host.now)().wrapping_sub(start) as u64;
        *timeout = timeout.saturating_sub(spent);
    }
    FALLBACK
}

#[allow(unsafe_code)]
#[unsafe(no_mangle)]
extern "C" fn hos_nvn_queue_finish(host: &WaitHost) {
    (host.flush)();
    let away = (host.away)();
    let start = (host.now)();
    (host.finish)();
    (host.note)(2, start);
    if away != 0 {
        (host.back)();
    }
}

#[test]
fn shared_queue_counts_each_submission_across_wraparound() {
    let count = AtomicU64::new(u64::MAX - 99);
    std::thread::scope(|scope| {
        for _ in 0..4 {
            scope.spawn(|| {
                for _ in 0..1000 {
                    hos_nvn_queue_submit(&count);
                }
            });
        }
    });
    assert_eq!(count.into_inner(), 3900);
}
