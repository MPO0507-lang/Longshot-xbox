//! Fixed raster state. The host lends an aligned record and checks guest spans first.
//! Preserve the bits of float inputs, including signed zeros and NaN payloads.

use super::{ArrayHeader, Header, Record};
use core::ffi::c_void;
use core::mem::MaybeUninit;

const CLEAR_COLOR: u32 = 9;
const CLEAR_DS: u32 = 10;
pub(super) const VIEWPORTS: u32 = 11;
pub(super) const SCISSOR: u32 = 12;
pub(super) const DEPTH_RANGE: u32 = 13;
pub(super) const BIND_STATE: u32 = 15;
pub(super) const STENCIL: u32 = 23;
pub(super) const POLY_OFFSET: u32 = 24;
const BARRIER: u32 = 28;
pub(super) const BLEND_COLOR: u32 = 33;
pub(super) const DEPTH_CLAMP: u32 = 39;
pub(super) const RENDER_ENABLE: u32 = 40;
pub(super) const RASTER_DISCARD: u32 = 41;
pub(super) const PRIMITIVE_RESTART: u32 = 43;

#[repr(C)]
struct ClearColor {
    index: i32,
    mask: i32,
    rgba: [u8; 16],
}

const _: () = {
    assert!(size_of::<Record<ClearColor>>() == 32);
    assert!(size_of::<Record<[u32; 4]>>() == 24);
    assert!(size_of::<Record<[u8; 16]>>() == 24);
    assert!(size_of::<Record<[u8; 8]>>() == 16);
    assert!(size_of::<Record<*const c_void>>() == 16);
    assert!(size_of::<Record<[i32; 6]>>() == 32);
};

#[allow(unsafe_code)]
#[unsafe(no_mangle)]
extern "C" fn hos_nvn_clear_color(dst: &mut MaybeUninit<Record<ClearColor>>, rgba: &[u8; 16], index: i32, mask: i32) {
    dst.write(Record::new(CLEAR_COLOR, ClearColor { index, mask, rgba: *rgba }));
}

#[allow(unsafe_code)]
#[unsafe(no_mangle)]
extern "C" fn hos_nvn_clear_ds(dst: &mut MaybeUninit<Record<[u32; 4]>>, x: &[u64; 8], depth: u32) {
    dst.write(Record::new(CLEAR_DS, [depth, x[1] as u8 as u32, x[2] as u32, x[3] as u32]));
}

/// # Safety
/// The host reserves the full 16 slots and checks 0 <= count <= 16. The disjoint source
/// contains count four-float viewports and may be null for an empty update.
#[allow(unsafe_code)]
#[unsafe(no_mangle)]
unsafe extern "C" fn hos_nvn_viewports(dst: *mut u8, src: *const u8, first: i32, count: i32) {
    const SLOTS: usize = 16 * 16;
    let size = (size_of::<ArrayHeader>() + SLOTS) as u32;
    let prefix = ArrayHeader { header: Header { op: VIEWPORTS, size }, first, count };
    let bytes = count as usize * 16;
    // SAFETY: the two disjoint spans cover exactly the reserved array. Only unused slots need clearing.
    unsafe {
        dst.cast::<ArrayHeader>().write_unaligned(prefix);
        let slots = dst.add(size_of::<ArrayHeader>());
        if bytes != 0 {
            slots.copy_from_nonoverlapping(src, bytes);
        }
        slots.add(bytes).write_bytes(0, SLOTS - bytes);
    }
}

// Scissors (four integers) and blend colors (four floats) both carry four raw words.
#[allow(unsafe_code)]
#[unsafe(no_mangle)]
extern "C" fn hos_nvn_state4(dst: &mut MaybeUninit<Record<[u8; 16]>>, op: u32, src: &[u8; 16]) {
    dst.write(Record::new(op, *src));
}

#[allow(unsafe_code)]
#[unsafe(no_mangle)]
extern "C" fn hos_nvn_depth_range(dst: &mut MaybeUninit<Record<[u8; 8]>>, src: &[u8; 8]) {
    dst.write(Record::new(DEPTH_RANGE, *src));
}

/// # Safety
/// The caller checks the disjoint state object (at most 24 bytes) and reserves 40 bytes.
/// The source is opaque. Never interpret padding or depend on the C compiler's bitfields.
#[allow(unsafe_code)]
#[unsafe(no_mangle)]
unsafe extern "C" fn hos_nvn_bind_state(dst: *mut u8, src: *const u8, kind: i32, len: usize) {
    let header = Header { op: BIND_STATE, size: 40 };
    // SAFETY: the 12-byte prefix, packed state, unused bytes and 4-byte alignment pad fill the record.
    unsafe {
        dst.cast::<Header>().write_unaligned(header);
        dst.add(8).cast::<i32>().write_unaligned(kind);
        // All six packed states have one of three widths. Fixed copies avoid two library
        // calls per bind. Keep the general path for compilers with different bitfield layouts.
        let copy = |n: usize| {
            dst.add(12).copy_from_nonoverlapping(src, n);
            dst.add(12 + n).write_bytes(0, 28 - n);
        };
        match len {
            4 => copy(4),
            8 => copy(8),
            10 => copy(10),
            _ => copy(len),
        }
    }
}

#[allow(unsafe_code)]
#[unsafe(no_mangle)]
extern "C" fn hos_nvn_flags(dst: &mut MaybeUninit<Record<[u32; 2]>>, op: u32, x: &[u64; 8]) {
    let words = match op {
        BARRIER => [x[1] as u32, 0],
        PRIMITIVE_RESTART => [x[1] as u8 as u32, x[2] as u32],
        _ => [u32::from(x[1] as u8 != 0), 0], // depth clamp, render enable and rasterizer discard
    };
    dst.write(Record::new(op, words));
}

#[allow(unsafe_code)]
#[unsafe(no_mangle)]
extern "C" fn hos_nvn_stencil(dst: &mut MaybeUninit<Record<[i32; 6]>>, x: &[u64; 8], which: i32) {
    let face = x[1] as i32;
    let value = x[2] as i32;
    let words = match which {
        0 => [face, value, 0, 0, which, 0],
        1 => [face, 0, value, 0, which, 0],
        _ => [face, 0, 0, value, which, 0],
    };
    dst.write(Record::new(STENCIL, words));
}

#[allow(unsafe_code)]
#[unsafe(no_mangle)]
extern "C" fn hos_nvn_polygon_offset(dst: &mut MaybeUninit<Record<[u32; 4]>>, v: &[[u64; 2]; 3]) {
    dst.write(Record::new(POLY_OFFSET, [v[0][0] as u32, v[1][0] as u32, v[2][0] as u32, 0]));
}

#[allow(unsafe_code)]
#[unsafe(no_mangle)]
extern "C" fn hos_nvn_set_pool(dst: &mut MaybeUninit<Record<*const c_void>>, op: u32, pool: *const c_void) {
    // Preserve identity, including null. Pool lifetime and descriptor invalidation stay with the host.
    dst.write(Record::new(op, pool));
}
