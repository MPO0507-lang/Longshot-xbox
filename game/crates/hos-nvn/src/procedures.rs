//! NVN procedure lookup. The C table owns the handlers. The shared HLE
//! allocator still chooses each guest address, in first-request order.

use core::ffi::{CStr, c_char, c_void};
use core::mem::MaybeUninit;
use core::sync::atomic::{AtomicPtr, Ordering};
use std::collections::HashMap;
use std::sync::{LazyLock, Mutex, OnceLock};

type NameAt = extern "C" fn(usize) -> *const c_char;
type Register = extern "C" fn(usize, *const c_char) -> u64;

// Host calls receive a GuestContext followed by opaque user data. Its
// first word is x0. Ignored calls and the sampler debug ID preserve x0.
#[allow(unsafe_code)]
#[unsafe(no_mangle)]
extern "C" fn hos_nvn_guest_preserve(_: *mut c_void, _: *mut c_void) {}

#[allow(unsafe_code)]
#[unsafe(no_mangle)]
extern "C" fn hos_nvn_guest_zero(x0: &mut MaybeUninit<u64>, _: *mut c_void) {
    x0.write(0);
}

#[allow(unsafe_code)]
#[unsafe(no_mangle)]
extern "C" fn hos_nvn_guest_one(x0: &mut MaybeUninit<u64>, _: *mut c_void) {
    x0.write(1);
}

// Texture depth selection and ordinary blending only support mode zero.
// The guest need not extend the signed 32-bit argument into the upper word.
#[allow(unsafe_code)]
#[unsafe(no_mangle)]
extern "C" fn hos_nvn_default_mode(x1: u64, reject: extern "C" fn(i32)) {
    let mode = x1 as i32;
    if mode != 0 {
        reject(mode);
    }
}

struct Procedure {
    index: usize,
    address: OnceLock<u64>,
}

static KNOWN: OnceLock<HashMap<&'static CStr, Procedure>> = OnceLock::new();

struct Stub {
    address: u64,
    answer: i32,
    reported: bool,
}

#[derive(Default)]
struct Unknown {
    by_name: HashMap<&'static CStr, Stub>,
    reports: usize,
}

static UNKNOWN: LazyLock<Mutex<Unknown>> = LazyLock::new(Mutex::default);

/// # Safety
/// The host provides the same static table on every call. Each name_at(i)
/// for i < count is a permanent C string. name is readable until return.
/// Registration returns a nonzero host-call address and cannot reenter lookup.
#[allow(unsafe_code)]
#[unsafe(no_mangle)]
unsafe extern "C" fn hos_nvn_proc(name: *const c_char, count: usize, name_at: NameAt, register: Register) -> u64 {
    let known = KNOWN.get_or_init(|| {
        (0..count)
            .map(|index| {
                // SAFETY: this entry names a string literal in the host table.
                let key = unsafe { CStr::from_ptr(name_at(index)) };
                (key, Procedure { index, address: OnceLock::new() })
            })
            .collect()
    });
    // SAFETY: the name is either a host literal or the bounded guest copy.
    let key = unsafe { CStr::from_ptr(name) };
    if let Some((literal, proc)) = known.get_key_value(key) {
        return *proc.address.get_or_init(|| register(proc.index, literal.as_ptr()));
    }
    let mut unknown = UNKNOWN.lock().unwrap_or_else(|e| e.into_inner());
    if let Some(stub) = unknown.by_name.get(key) {
        return stub.address;
    }
    // hos_hostcall retains this exact pointer as user data. Like the host-call
    // slot, the immutable name lives for the process, including across rehashes.
    let owned: &'static CStr = Box::leak(key.to_owned().into_boxed_c_str());
    let address = register(count, owned.as_ptr());
    const INITIALIZE: &[u8] = b"Initialize";
    let answer = i32::from(owned.to_bytes().windows(INITIALIZE.len()).any(|s| s == INITIALIZE));
    unknown.by_name.insert(owned, Stub { address, answer, reported: false });
    address
}

#[repr(C)]
struct Answer {
    value: i32,
    log: i32,
}

/// # Safety
/// name must be the permanent user pointer passed to register for a stub.
/// Strict mode fails in the host before reaching this function.
#[allow(unsafe_code)]
#[unsafe(no_mangle)]
unsafe extern "C" fn hos_nvn_unimplemented(name: *const c_char) -> Answer {
    // SAFETY: registration used a permanent NUL-terminated name.
    let key = unsafe { CStr::from_ptr(name) };
    let mut unknown = UNKNOWN.lock().unwrap_or_else(|e| e.into_inner());
    let Unknown { by_name, reports } = &mut *unknown;
    let stub = by_name.get_mut(key).expect("registered NVN stub");
    let log = !stub.reported && *reports < 512;
    if log {
        *reports += 1;
        stub.reported = true;
    }
    Answer { value: stub.answer, log: log.into() }
}

/// # Safety
/// src covers the checked guest span and dst is disjoint with that much
/// writable space (at least one byte). Null input denotes an invalid name.
#[allow(unsafe_code)]
#[unsafe(no_mangle)]
unsafe extern "C" fn hos_nvn_guest_name(src: *const u8, len: usize, dst: *mut u8) {
    // SAFETY: the caller limits len to the smaller of guest room and output capacity.
    unsafe {
        if !src.is_null() {
            let bytes = core::slice::from_raw_parts(src, len);
            if let Ok(name) = CStr::from_bytes_until_nul(bytes) {
                dst.copy_from_nonoverlapping(src, name.to_bytes_with_nul().len());
                return;
            }
        }
        dst.write(0);
    }
}

/// Publish the two slots from the generated NVN2 import. A reader that sees
/// the handler with acquire ordering also sees the matching user pointer.
///
/// # Safety
/// The cache starts zeroed and is dedicated to this name. The caller accesses
/// both slots atomically. lookup resolves a permanent host target and cannot
/// reenter this function. The actual guest call happens after Rust returns.
#[allow(unsafe_code)]
#[unsafe(no_mangle)]
unsafe extern "C" fn hos_nvn_export(
    cache: &[AtomicPtr<c_void>; 2],
    name: *const c_char,
    lookup: unsafe extern "C" fn(*const c_char, *mut *mut c_void) -> *mut c_void,
) -> *mut c_void {
    // ponytail: serialize first calls only. Split by export if cold contention matters.
    static FIRST_CALL: Mutex<()> = Mutex::new(());
    let _guard = FIRST_CALL.lock().unwrap_or_else(|e| e.into_inner());
    let current = cache[0].load(Ordering::Acquire);
    if !current.is_null() {
        return current;
    }
    let mut user = core::ptr::null_mut();
    // SAFETY: name is a literal from the generated import. lookup writes only user.
    let handler = unsafe { lookup(name, &mut user) };
    if !handler.is_null() {
        cache[1].store(user, Ordering::Relaxed);
        cache[0].store(handler, Ordering::Release);
    }
    handler
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::Barrier;
    use std::sync::atomic::{AtomicPtr, AtomicUsize, Ordering};

    #[test]
    #[allow(unsafe_code)]
    fn simultaneous_requests_publish_one_address_and_one_diagnostic() {
        static REGISTRATIONS: AtomicUsize = AtomicUsize::new(0);
        static USER: AtomicPtr<c_char> = AtomicPtr::new(core::ptr::null_mut());
        extern "C" fn name_at(_: usize) -> *const c_char {
            c"nvnKnown".as_ptr()
        }
        extern "C" fn register(index: usize, name: *const c_char) -> u64 {
            REGISTRATIONS.fetch_add(1, Ordering::Relaxed);
            if index == 1 {
                USER.store(name.cast_mut(), Ordering::Release);
            }
            16 + index as u64
        }
        let start = Barrier::new(4);
        let reports = AtomicUsize::new(0);
        std::thread::scope(|scope| {
            for _ in 0..4 {
                scope.spawn(|| {
                    start.wait();
                    // SAFETY: the single table entry and both query literals are static.
                    // register retains the user pointer from the unknown-name registration.
                    unsafe {
                        assert_eq!(hos_nvn_proc(c"nvnKnown".as_ptr(), 1, name_at, register), 16);
                        assert_eq!(hos_nvn_proc(c"nvnInitializeX".as_ptr(), 1, name_at, register), 17);
                        let reply = hos_nvn_unimplemented(USER.load(Ordering::Acquire));
                        assert_eq!(reply.value, 1);
                        reports.fetch_add(reply.log as usize, Ordering::Relaxed);
                    }
                });
            }
        });
        assert_eq!(REGISTRATIONS.load(Ordering::Relaxed), 2);
        assert_eq!(reports.load(Ordering::Relaxed), 1);
    }
}
