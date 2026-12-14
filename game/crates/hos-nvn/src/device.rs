//! Device state and clock conversions. Guest object state and the mode used
//! by shader preparation have different lifetimes.

use core::ffi::c_void;
use core::mem::offset_of;
use core::sync::atomic::{AtomicBool, Ordering};

#[repr(C)]
struct Builder {
    flags: u32,
}

#[repr(C)]
struct Device {
    magic: u32,
    flags: u32,
    origin: u32,
    depth_mode: u32,
}

const _: () = {
    assert!(size_of::<Builder>() == 4);
    assert!(size_of::<Device>() == 16 && offset_of!(Device, depth_mode) == 12);
};

setter!(hos_nvn_device_flags, u32, flags);
setter!(hos_nvn_device_set_origin, Device, u32, origin);
getter!(hos_nvn_device_origin, Device, origin, u32);
getter!(hos_nvn_device_depth, Device, depth_mode, u32);

/// # Safety
/// The caller checks both spans and owns the device through initialization.
#[allow(unsafe_code)]
#[unsafe(no_mangle)]
unsafe extern "C" fn hos_nvn_device_init(dst: *mut Device, builder: *const Builder) -> u32 {
    // SAFETY: publish the tag and defaults before reading flags, even for overlapping storage.
    unsafe {
        dst.write(Device { magic: u32::from_le_bytes(*b"DEV\0"), flags: 0, origin: 0, depth_mode: 0 });
        let flags = (*builder).flags;
        (*dst).flags = flags;
        flags
    }
}

/// # Safety
/// The caller owns the checked tag. Other fields survive finalization.
#[allow(unsafe_code)]
#[unsafe(no_mangle)]
unsafe extern "C" fn hos_nvn_device_finalize(dst: *mut Device) {
    // SAFETY: only the tag is written.
    unsafe { (*dst).magic = 0 };
}

// Shaders can be prepared before the first device exists (Longshot PR 54).
static MINUS_W: AtomicBool = AtomicBool::new(true);

#[allow(unsafe_code)]
#[unsafe(no_mangle)]
extern "C" fn hos_nvn_depth_minus_w() -> i32 {
    MINUS_W.load(Ordering::Acquire).into()
}

/// # Safety
/// The caller owns the checked device field. Return the previous global mode
/// for the host's diagnostic after logging the new setting.
#[allow(unsafe_code)]
#[unsafe(no_mangle)]
unsafe extern "C" fn hos_nvn_device_set_depth(dst: *mut Device, mode: u32) -> i32 {
    // SAFETY: only the device's depth field is written.
    unsafe { (*dst).depth_mode = mode };
    MINUS_W.swap(mode == 0, Ordering::SeqCst).into()
}

// Longshot's NVN2 compatibility answers (host/nvn_native.c at 547c7f25d).
// These are guest-visible values, independent of host Vulkan limits.
#[rustfmt::skip]
const LIMITS: [i32; 192] = [
    /* 0x00 */ 231, 40, 14, 65536, 256, 8, 32, 4,
    /* 0x08 */ 16, 32, 16, 4, 4, 4, 32, 32,
    /* 0x10 */ 32, 256, 256, 4, 8, 512, 256, 2,
    /* 0x18 */ 256, 4096, 16384, 16, 1024, 1024, 64, 1024,
    /* 0x20 */ 2147483647, 65535, 65535, 8, 1048576, 4096, 16, 4096,
    /* 0x28 */ 1, 1, 1, 262144, 16, 2048, 201, 201,
    /* 0x30 */ 20, 5, 1, 8, 8, 4, 32, 128,
    /* 0x38 */ 32, 128, 65536, 1, 4, 16384, 134217728, 2048,
    /* 0x40 */ 16384, 16384, 1, 1, 1, 1, 5, 1,
    /* 0x48 */ 1, 1, 1, 1, 1, 16, 2048, 32,
    /* 0x50 */ 4096, 65536, 65536, 256, 16384, 262144, 4096, 1,
    /* 0x58 */ 4, 2, 0, 4096, 16384, 4096, 128, 32,
    /* 0x60 */ 65535, 1, 0, 256, 16, 65535, 65535, 256,
    /* 0x68 */ 1, 16, 16, 16, 1, 1, 1, 256,
    /* 0x70 */ 0, 16, 8, 16, 32, 31, 536870912, 16777216,
    /* 0x78 */ 16777216, 1073741824, 32, 1, 64, 0, 1, 2147483647,
    /* 0x80 */ 32, 32, 4194303, 512, 256, 32, 16383, 0,
    /* 0x88 */ 8, 0, 0, 4, 256, 16, 0, 1,
    /* 0x90 */ 31, 0, 64, 1, 58368, 24576, 0, 256,
    /* 0x98 */ 262144, 0, 0, 0, 201, 14, 201, 20,
    /* 0xa0 */ 163840, 8, 4, 256, 256, 4, 65536, 201,
    /* 0xa8 */ 5, 1, 0, 63, 1, 0, 1, 0,
    /* 0xb0 */ 4096, 32768, 0, 0, 0, 0, 0, 0,
    /* 0xb8 */ 0, 0, 0, 0, 0, 0, 0, 0,
];

#[allow(unsafe_code)]
#[unsafe(no_mangle)]
extern "C" fn hos_nvn_device_property(index: u32) -> i32 {
    LIMITS.get(index as usize).copied().unwrap_or(-1)
}

// Borrow just the argument registers. The device in x0 is replaced by the
// result. All IDs are signed 32-bit, including the missing-texture sentinel -1.
#[allow(unsafe_code)]
#[unsafe(no_mangle)]
extern "C" fn hos_nvn_guest_image_handle(x: &mut [u64; 2], _: *mut c_void) {
    x[0] = x[1] as i32 as u64;
}

#[allow(unsafe_code)]
#[unsafe(no_mangle)]
extern "C" fn hos_nvn_guest_sampler_handle(x: &mut [u64; 2], _: *mut c_void) {
    x[0] = (x[1] as i32 as u64) << 20;
}

#[allow(unsafe_code)]
#[unsafe(no_mangle)]
extern "C" fn hos_nvn_guest_texture_handle(x: &mut [u64; 3], _: *mut c_void) {
    let texture = x[1] as i32;
    x[0] = if texture == 0 { 0 } else { texture as u64 | (x[2] as i32 as u64) << 20 };
}

#[allow(unsafe_code)]
#[unsafe(no_mangle)]
extern "C" fn hos_nvn_current_ns(guest_ticks: u64) -> u64 {
    guest_ticks.wrapping_mul(32) // 31.25 MHz, same epoch as GetSystemTick
}

#[allow(unsafe_code)]
#[unsafe(no_mangle)]
extern "C" fn hos_nvn_counter_ns(ticks: u64) -> u64 {
    // 19.2 MHz. 625/12 = 52 + 1/12, so no intermediate 625*ticks overflow.
    ticks.wrapping_mul(52).wrapping_add(ticks / 12)
}
