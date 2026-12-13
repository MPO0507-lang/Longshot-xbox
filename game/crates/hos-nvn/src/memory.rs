//! Guest pool objects borrow storage. Registration copies are owned separately.

use core::ffi::c_void;
use core::mem::offset_of;
use core::sync::atomic::{AtomicU32, Ordering::Relaxed};
use std::sync::Mutex;

mod vmap;

const POOL_MAGIC: u32 = u32::from_le_bytes(*b"POOL");
const CPU_NO_ACCESS: u32 = 1;

#[repr(C)]
struct Range {
    address: u64,
    size: u64,
}

#[repr(C)]
struct PoolBuilder {
    device: *mut c_void,
    storage: Range,
    flags: u32,
    pad: u32,
}

#[repr(C)]
struct PoolHost {
    track: extern "C" fn(u64, u64, i32),
    created: extern "C" fn(u64, u64),
    prompts: extern "C" fn(u64, u64),
    gone: extern "C" fn(u64),
}

#[repr(C)]
struct Pool {
    magic: u32,
    flags: u32,
    memory: u64,
    size: u64,
    gpu: u64,
    reserved: u64,
}

#[repr(C)]
#[derive(Clone, Copy, Default)]
struct Storage {
    pool: *const Pool,
    offset: i64,
    size: u64,
}

#[repr(C)]
struct Builder {
    device: *mut c_void,
    storage: Storage,
}

#[repr(C)]
struct Buffer {
    magic: u32,
    pad: u32,
    storage: Storage,
}

#[repr(C)]
struct DescriptorPool {
    memory: *const c_void,
    offset: i64,
    count: i32,
}

const _: () = {
    assert!(size_of::<PoolBuilder>() == 32 && offset_of!(PoolBuilder, flags) == 24);
    assert!(size_of::<Pool>() == 40 && offset_of!(Pool, gpu) == 24);
    assert!(size_of::<Storage>() == 24 && offset_of!(Storage, size) == 16);
    assert!(size_of::<Buffer>() == 32 && offset_of!(Buffer, storage) == 8);
    assert!(size_of::<Builder>() == 32 && offset_of!(Builder, storage) == 8);
    assert!(size_of::<DescriptorPool>() == 24 && offset_of!(DescriptorPool, offset) == 8);
    assert!(offset_of!(DescriptorPool, count) == 16);
};

setter!(hos_nvn_pool_device, PoolBuilder, *mut c_void, device);
setter!(hos_nvn_pool_storage, PoolBuilder, Range, storage);
setter!(hos_nvn_pool_flags, PoolBuilder, u32, flags);
getter!(hos_nvn_pool_get_flags, Pool, flags, u32);
getter!(hos_nvn_pool_size, Pool, size, u64);
getter!(hos_nvn_pool_gpu, Pool, gpu, u64);

/// # Safety
/// Caller owns the full builder. Pool defaults also clear the device.
#[allow(unsafe_code)]
#[unsafe(no_mangle)]
unsafe extern "C" fn hos_nvn_pool_defaults(dst: *mut PoolBuilder) {
    // SAFETY: all-zero is a valid builder, including its padding.
    unsafe { dst.write_bytes(0, 1) };
}

/// # Safety
/// Caller owns a checked pool and supplies a readable builder. The guest
/// sees the tag and size even on a subsequent storage validation failure.
#[allow(unsafe_code)]
#[unsafe(no_mangle)]
unsafe extern "C" fn hos_nvn_pool_begin(dst: *mut Pool, b: *const PoolBuilder) -> u64 {
    // SAFETY: initialize the full pool, then read the selected builder fields.
    unsafe {
        dst.write_bytes(0, 1);
        (*dst).magic = POOL_MAGIC;
        (*dst).flags = (*b).flags;
        (*dst).size = (*b).storage.size;
        (*b).storage.address
    }
}

/// # Safety
/// The physical span passed the host's window check. Detached previews
/// use no callbacks until their textures have been staged.
#[allow(unsafe_code)]
#[unsafe(no_mangle)]
unsafe extern "C" fn hos_nvn_pool_publish(dst: *mut Pool, memory: u64, host: Option<&PoolHost>) {
    // SAFETY: publish both addresses before the first observer runs.
    let size = unsafe {
        (*dst).memory = memory;
        (*dst).gpu = memory;
        (*dst).size
    };
    if let Some(host) = host {
        (host.track)(memory, size, 1);
        (host.created)(memory, size);
        (host.prompts)(memory, size);
    }
}

/// # Safety
/// Caller checks the pool. Only CPU maps require CPU access.
#[allow(unsafe_code)]
#[unsafe(no_mangle)]
unsafe extern "C" fn hos_nvn_pool_live(pool: *const Pool, cpu: i32) -> i32 {
    // SAFETY: the first two fields are readable even for a retired pool.
    unsafe { i32::from((*pool).magic == POOL_MAGIC && (cpu == 0 || (*pool).flags & CPU_NO_ACCESS == 0)) }
}

/// # Safety
/// Caller owns the live pool. An already retired virtual map passes no
/// callbacks. Duplicate finalization must not untrack a live peer.
#[allow(unsafe_code)]
#[unsafe(no_mangle)]
unsafe extern "C" fn hos_nvn_pool_end(dst: *mut Pool, host: Option<&PoolHost>) {
    if let Some(host) = host {
        // SAFETY: snapshot the range, keeping the tag live through both callbacks.
        let (memory, gpu, size) = unsafe { ((*dst).memory, (*dst).gpu, (*dst).size) };
        if memory != 0 {
            (host.track)(gpu, size, 0);
            (host.gone)(memory);
        }
    }
    // SAFETY: invalidate the tag, leaving the range available to queries.
    unsafe { (*dst).magic = 0 };
}

#[allow(unsafe_code)]
#[unsafe(no_mangle)]
extern "C" fn hos_nvn_pool_warning(stale: i32) -> i32 {
    static MISSING: AtomicU32 = AtomicU32::new(0);
    static STALE: AtomicU32 = AtomicU32::new(0);
    let counter = if stale == 0 { &MISSING } else { &STALE };
    i32::from(counter.try_update(Relaxed, Relaxed, |n| (n < 4).then_some(n + 1)).is_ok())
}

/// # Safety
/// Caller owns the validated guest pool. Store the identity without dereferencing it.
#[allow(unsafe_code)]
#[unsafe(no_mangle)]
unsafe extern "C" fn hos_nvn_descriptor_init(dst: *mut DescriptorPool, memory: *const c_void, offset: i64, count: i32) {
    // SAFETY: field writes preserve the four trailing guest bytes.
    unsafe {
        (*dst).memory = memory;
        (*dst).offset = offset;
        (*dst).count = count;
    }
}

getter!(hos_nvn_descriptor_memory, DescriptorPool, memory, *const c_void);
getter!(hos_nvn_descriptor_offset, DescriptorPool, offset, i64);
getter!(hos_nvn_descriptor_count, DescriptorPool, count, i32);

setter!(hos_nvn_buffer_device, *mut c_void, device);
setter!(hos_nvn_buffer_storage, Storage, storage);
getter!(hos_nvn_bb_pool, Builder, storage.pool, *const Pool);
getter!(hos_nvn_bb_offset, Builder, storage.offset, i64);
getter!(hos_nvn_bb_size, Builder, storage.size, u64);
getter!(hos_nvn_buffer_pool, Buffer, storage.pool, *const Pool);
getter!(hos_nvn_buffer_offset, Buffer, storage.offset, i64);
getter!(hos_nvn_buffer_size, Buffer, storage.size, u64);

/// # Safety
/// Caller owns the builder. The device may still be unset.
#[allow(unsafe_code)]
#[unsafe(no_mangle)]
unsafe extern "C" fn hos_nvn_buffer_defaults(dst: *mut Builder) {
    // SAFETY: initialize only the storage portion.
    unsafe { (*dst).storage = Storage::default() };
}

/// # Safety
/// The host checked the pool embedded in this storage snapshot. Validate
/// before asking the host to translate a possibly absent destination.
#[allow(unsafe_code)]
#[unsafe(no_mangle)]
unsafe extern "C" fn hos_nvn_buffer_valid(s: Storage) -> i32 {
    if s.pool.is_null() || s.offset < 0 {
        return 0;
    }
    // SAFETY: only the pool tag and capacity are required for admission.
    unsafe {
        i32::from(
            (*s.pool).magic == POOL_MAGIC
                && (*s.pool).size.checked_sub(s.offset as u64).is_some_and(|left| s.size <= left),
        )
    }
}

/// # Safety
/// Caller owns the checked buffer and passes the same validated snapshot.
#[allow(unsafe_code)]
#[unsafe(no_mangle)]
unsafe extern "C" fn hos_nvn_buffer_init(dst: *mut Buffer, storage: Storage) {
    // SAFETY: preserve the four bytes between the tag and pool pointer.
    unsafe {
        (*dst).magic = u32::from_le_bytes(*b"BUF\0");
        (*dst).storage = storage;
    }
}

/// # Safety
/// Caller owns the complete checked buffer, including padding.
#[allow(unsafe_code)]
#[unsafe(no_mangle)]
unsafe extern "C" fn hos_nvn_buffer_finalize(dst: *mut Buffer) {
    // SAFETY: all-zero is a valid empty buffer and leaves the pool untouched.
    unsafe { dst.write_bytes(0, 1) };
}

/// # Safety
/// Caller validates the optional pool before use. GPU addresses wrap, even
/// when a virtual pool has no CPU mapping.
#[allow(unsafe_code)]
#[unsafe(no_mangle)]
unsafe extern "C" fn hos_nvn_buffer_address(pool: *const Pool, offset: i64, cpu: i32) -> u64 {
    if pool.is_null() {
        return 0;
    }
    // SAFETY: the selected base is readable in this checked pool.
    let base = unsafe { if cpu != 0 { (*pool).memory } else { (*pool).gpu } };
    if cpu != 0 && base == 0 {
        return 0;
    }
    base.wrapping_add(offset as u64)
}

/// # Safety
/// Caller validates the pool for this call. The host owns the GPU readback
/// and may block. Do not retain any borrow or lock across the callback.
#[allow(unsafe_code)]
#[unsafe(no_mangle)]
unsafe extern "C" fn hos_nvn_invalidate(
    pool: *const Pool,
    offset: i64,
    delta: u64,
    size: u64,
    readback: extern "C" fn(u64, u64),
) {
    // SAFETY: the checked pool is non-null and the host filtered empty or negative ranges.
    let gpu = unsafe {
        if (*pool).flags & CPU_NO_ACCESS != 0 || (*pool).memory == 0 {
            return;
        }
        (*pool).gpu
    };
    readback(gpu.wrapping_add(offset as u64).wrapping_add(delta), size);
}

// Old guest mappings stay valid after growth. Only the host allocator owns
// those bytes, which it clears and marks written when first allocated.
struct Scratch {
    address: u64,
    capacity: u64,
    logged: u8,
}

#[allow(unsafe_code)]
#[unsafe(no_mangle)]
extern "C" fn hos_nvn_scratch_map(
    size: u64,
    lr: u64,
    allocate: extern "C" fn(u64, u64) -> u64,
    note: extern "C" fn(u64, u64),
) -> u64 {
    static SCRATCH: Mutex<Scratch> = Mutex::new(Scratch { address: 0, capacity: 0, logged: 0 });
    let size = if size == 0 { 0x1000 } else { size };
    let mut scratch = SCRATCH.lock().unwrap_or_else(|e| e.into_inner());
    if size > scratch.capacity {
        let Some(capacity) = size.checked_next_multiple_of(0x10000) else { return 0 };
        let address = allocate(capacity, 0x1000);
        if address == 0 {
            return 0;
        }
        scratch.address = address;
        scratch.capacity = capacity;
    }
    if scratch.logged < 4 {
        scratch.logged += 1;
        note(lr, size);
    }
    scratch.address
}

#[test]
fn scratch_growth_failure_preserves_the_previous_mapping() {
    extern "C" fn allocate(size: u64, align: u64) -> u64 {
        if size == 0x10000 && align == 0x1000 { 0x20000 } else { 0 }
    }
    extern "C" fn note(_: u64, _: u64) {}
    let map = |size| hos_nvn_scratch_map(size, 0, allocate, note);
    assert_eq!(map(0), 0x20000);
    assert_eq!(map(0x10001), 0);
    assert_eq!(map(u64::MAX), 0);
    assert_eq!(map(0x10000), 0x20000);
}
