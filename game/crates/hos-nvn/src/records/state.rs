//! Fixed raster state. The host lends an aligned record and checks guest spans first.
//! Preserve the bits of float inputs, including signed zeros and NaN payloads.

use super::{ArrayHeader, Header, Record, pool, record, recording};
use core::ffi::c_void;
use core::mem::MaybeUninit;
use core::sync::atomic::{AtomicBool, Ordering::Relaxed};

pub(super) const CLEAR_COLOR: u32 = 9;
pub(super) const CLEAR_DS: u32 = 10;
pub(super) const VIEWPORTS: u32 = 11;
pub(super) const SCISSOR: u32 = 12;
pub(super) const DEPTH_RANGE: u32 = 13;
pub(super) const BIND_STATE: u32 = 15;
pub(super) const STENCIL: u32 = 23;
pub(super) const POLY_OFFSET: u32 = 24;
pub(super) const BARRIER: u32 = 28;
pub(super) const BLEND_COLOR: u32 = 33;
pub(super) const DEPTH_CLAMP: u32 = 39;
pub(super) const RENDER_ENABLE: u32 = 40;
pub(super) const RASTER_DISCARD: u32 = 41;
pub(super) const PRIMITIVE_RESTART: u32 = 43;

// Recording threads share only the right to log. No guest state is published.
fn first_warning(seen: &AtomicBool) -> bool {
    !seen.load(Relaxed) && !seen.swap(true, Relaxed)
}

#[test]
#[allow(unsafe_code)]
fn concurrent_recorders_warn_once_per_setting() {
    let start = std::sync::Barrier::new(8);
    std::thread::scope(|scope| {
        let workers: Vec<_> = (0..8)
            .map(|_| {
                scope.spawn(|| {
                    let values = [[0u8; 16], [0; 16], [1; 16]];
                    start.wait();
                    // SAFETY: all three scissors are initialized and local to this thread.
                    let diff = unsafe { hos_nvn_scissor_warning(values.as_ptr(), 3) };
                    [hos_nvn_line_warning(2.0), hos_nvn_bounds_warning(0.1, 1.0), hos_nvn_stride_warning(1), diff]
                })
            })
            .collect();
        let mut totals = [0; 4];
        for worker in workers {
            for (sum, n) in totals.iter_mut().zip(worker.join().unwrap()) {
                *sum += n;
            }
        }
        assert_eq!(totals, [1, 1, 1, 2]);
    });
}

#[allow(unsafe_code)]
#[unsafe(no_mangle)]
extern "C" fn hos_nvn_line_warning(width: f32) -> i32 {
    static SEEN: AtomicBool = AtomicBool::new(false);
    i32::from(width != 1.0 && first_warning(&SEEN))
}

#[allow(unsafe_code)]
#[unsafe(no_mangle)]
extern "C" fn hos_nvn_bounds_warning(low: f32, high: f32) -> i32 {
    static SEEN: AtomicBool = AtomicBool::new(false);
    i32::from((low > 0.0 || high < 1.0) && first_warning(&SEEN))
}

#[allow(unsafe_code)]
#[unsafe(no_mangle)]
extern "C" fn hos_nvn_stride_warning(stride: u64) -> i32 {
    static SEEN: AtomicBool = AtomicBool::new(false);
    i32::from(stride != 0 && first_warning(&SEEN))
}

/// # Safety
/// The host checked the whole array of 16-byte scissors before any comparison.
/// A zero result means no warning. Otherwise return the first differing offset.
#[allow(unsafe_code)]
#[unsafe(no_mangle)]
unsafe extern "C" fn hos_nvn_scissor_warning(src: *const [u8; 16], count: i32) -> i32 {
    static SEEN: AtomicBool = AtomicBool::new(false);
    if count < 2 || SEEN.load(Relaxed) {
        return 0;
    }
    // SAFETY: count is positive and the elements require only byte alignment.
    let values = unsafe { core::slice::from_raw_parts(src, count as usize) };
    match values[1..].iter().position(|v| v != &values[0]) {
        Some(i) if !SEEN.swap(true, Relaxed) => i as i32 + 1,
        _ => 0,
    }
}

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

/// # Safety
/// The caller checks all 16 bytes of color before acquiring the slot and
/// lends eight registers. The color may overlap the command counters.
#[allow(unsafe_code)]
#[unsafe(no_mangle)]
unsafe extern "C" fn hos_nvn_record_color(
    slot: *mut pool::Slot,
    cmd: *mut recording::Command,
    op: u32,
    color: *const [u8; 16],
    x: &[u64; 8],
    grow: pool::Grow,
) {
    // SAFETY: each closure reads its checked, byte-aligned source after
    // charging the command. No source aliases the recording or registers.
    unsafe {
        if op == CLEAR_COLOR {
            record(slot, cmd, grow, |dst| hos_nvn_clear_color(dst, &*color, x[1] as i32, x[3] as i32));
        } else {
            record(slot, cmd, grow, |dst| hos_nvn_state4(dst, op, &*color));
        }
    }
}

/// # Safety
/// The caller owns the slot and command counters and lends the register
/// arrays. Growth makes room or terminates. Float payloads keep all bits.
#[allow(unsafe_code)]
#[unsafe(no_mangle)]
unsafe extern "C" fn hos_nvn_record_vector(
    slot: *mut pool::Slot,
    cmd: *mut recording::Command,
    op: u32,
    x: &[u64; 8],
    v: &[[u64; 2]; 3],
    grow: pool::Grow,
) {
    // SAFETY: the register arrays do not alias command storage.
    unsafe {
        match op {
            CLEAR_DS => record(slot, cmd, grow, |dst| hos_nvn_clear_ds(dst, x, v[0][0] as u32)),
            DEPTH_RANGE => {
                let values = [v[0][0] as u32, v[1][0] as u32];
                record(slot, cmd, grow, |dst| {
                    dst.write(Record::new(op, values));
                });
            }
            _ => record(slot, cmd, grow, |dst| hos_nvn_polygon_offset(dst, v)),
        }
    }
}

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

#[repr(C)]
struct RasterArray {
    read: i32,
    emit: i32,
}

// Scissors are compared even when the update omits slot zero. Depth only
// consumes the first pair. An empty viewport update still emits a record.
#[allow(unsafe_code)]
#[unsafe(no_mangle)]
extern "C" fn hos_nvn_raster_array(op: u32, first: i32, count: i32) -> RasterArray {
    let zero = first == 0 && count > 0;
    match op {
        VIEWPORTS if (0..=16).contains(&first) && (0..=16 - first).contains(&count) => {
            RasterArray { read: count, emit: 1 }
        }
        SCISSOR => RasterArray { read: if count > 1 || zero { count } else { 0 }, emit: i32::from(zero) },
        DEPTH_RANGE => RasterArray { read: i32::from(zero), emit: i32::from(zero) },
        _ => RasterArray { read: -1, emit: 0 },
    }
}

#[test]
fn raster_arrays_distinguish_checked_spans_from_recorded_slots() {
    let plan = |op, first, n| {
        let p = hos_nvn_raster_array(op, first, n);
        (p.read, p.emit)
    };
    assert_eq!(plan(VIEWPORTS, 16, 0), (0, 1));
    assert_eq!(plan(VIEWPORTS, i32::MIN, i32::MAX), (-1, 0));
    assert_eq!(plan(VIEWPORTS, 15, 2), (-1, 0));
    assert_eq!(plan(SCISSOR, 1, 1), (0, 0));
    assert_eq!(plan(SCISSOR, 1, 2), (2, 0));
    assert_eq!(plan(SCISSOR, 0, -1), (0, 0));
    assert_eq!(plan(DEPTH_RANGE, 0, i32::MAX), (1, 1));
    assert_eq!(plan(DEPTH_RANGE, 1, 2), (0, 0));
}

const VIEWPORT_BYTES: usize = size_of::<ArrayHeader>() + 16 * 16;

/// # Safety
/// The host owns the recording slot and command counters. The matching
/// array plan allows emission and its checked source is disjoint from the
/// recording but may overlap the command. Growth makes room or terminates.
#[allow(unsafe_code)]
#[unsafe(no_mangle)]
unsafe extern "C" fn hos_nvn_record_raster(
    slot: *mut pool::Slot,
    cmd: *mut recording::Command,
    src: *const u8,
    op: u32,
    first: i32,
    count: i32,
    grow: pool::Grow,
) {
    let size = match op {
        VIEWPORTS => VIEWPORT_BYTES,
        SCISSOR => size_of::<Record<[u8; 16]>>(),
        _ => size_of::<Record<[u8; 8]>>(),
    };
    // SAFETY: charge before borrowing any guest field. The slot is aligned,
    // and both fixed inputs use byte arrays without an alignment requirement.
    unsafe {
        let dst = recording::hos_nvn_cmd_space(slot, size, cmd, grow);
        match op {
            VIEWPORTS => hos_nvn_viewports(dst, src, first, count),
            SCISSOR => hos_nvn_state4(&mut *dst.cast(), op, &*src.cast()),
            _ => hos_nvn_depth_range(&mut *dst.cast(), &*src.cast()),
        }
    }
}

/// # Safety
/// The caller owns the slot and counters and lends five registers.
/// Growth leaves room for a viewport or scissor record or terminates.
#[allow(unsafe_code)]
#[unsafe(no_mangle)]
unsafe extern "C" fn hos_nvn_record_rectangle(
    slot: *mut pool::Slot,
    cmd: *mut recording::Command,
    op: u32,
    x: &[u64; 5],
    grow: pool::Grow,
) {
    // SAFETY: reserve all 16 viewport slots even for one rectangle.
    unsafe {
        if op == VIEWPORTS {
            let dst = recording::hos_nvn_cmd_space(slot, VIEWPORT_BYTES, cmd, grow);
            hos_nvn_viewport(dst, x);
        } else {
            record(slot, cmd, grow, |dst| hos_nvn_scissor(dst, x));
        }
    }
}

fn rectangle(x: &[u64; 5]) -> [i32; 4] {
    [x[1] as i32, x[2] as i32, x[3] as i32, x[4] as i32]
}

/// # Safety
/// The caller checks the five registers and reserves a full viewport record.
#[allow(unsafe_code)]
#[unsafe(no_mangle)]
unsafe extern "C" fn hos_nvn_viewport(dst: *mut u8, x: &[u64; 5]) {
    let viewport = rectangle(x).map(|v| v as f32);
    // SAFETY: the four floats stay live until the writer has copied them.
    unsafe { hos_nvn_viewports(dst, viewport.as_ptr().cast(), 0, 1) };
}

#[allow(unsafe_code)]
#[unsafe(no_mangle)]
extern "C" fn hos_nvn_scissor(dst: &mut MaybeUninit<Record<[i32; 4]>>, x: &[u64; 5]) {
    dst.write(Record::new(SCISSOR, rectangle(x)));
}

/// # Safety
/// The host reserves the full 16 slots and checks 0 <= count <= 16. The disjoint source
/// contains count four-float viewports and may be null for an empty update.
#[allow(unsafe_code)]
#[unsafe(no_mangle)]
unsafe extern "C" fn hos_nvn_viewports(dst: *mut u8, src: *const u8, first: i32, count: i32) {
    const SLOTS: usize = VIEWPORT_BYTES - size_of::<ArrayHeader>();
    let size = VIEWPORT_BYTES as u32;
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
/// The caller owns the slot and counters and checks the packed state
/// span of at most 24 bytes. Growth makes room or terminates.
#[allow(unsafe_code)]
#[unsafe(no_mangle)]
unsafe extern "C" fn hos_nvn_record_bind_state(
    slot: *mut pool::Slot,
    cmd: *mut recording::Command,
    src: *const u8,
    kind: i32,
    len: usize,
    grow: pool::Grow,
) {
    // SAFETY: charge the full 40-byte record before reading the guest
    // state, which may overlap the command counters but never the recording.
    unsafe {
        record::<[u8; 32]>(slot, cmd, grow, |dst| hos_nvn_bind_state(dst.as_mut_ptr().cast(), src, kind, len));
    }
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

/// # Safety
/// The caller owns the slot and counters and lends eight registers.
/// Growth leaves room for the record or terminates.
#[allow(unsafe_code)]
#[unsafe(no_mangle)]
unsafe extern "C" fn hos_nvn_record_flags(
    slot: *mut pool::Slot,
    cmd: *mut recording::Command,
    op: u32,
    x: &[u64; 8],
    grow: pool::Grow,
) {
    // SAFETY: the writer fills one disjoint flags or restart record.
    unsafe { record(slot, cmd, grow, |dst| hos_nvn_flags(dst, op, x)) };
}

/// # Safety
/// The caller owns the slot and counters and lends eight registers.
/// Growth leaves room for the record or terminates.
#[allow(unsafe_code)]
#[unsafe(no_mangle)]
unsafe extern "C" fn hos_nvn_record_stencil(
    slot: *mut pool::Slot,
    cmd: *mut recording::Command,
    x: &[u64; 8],
    which: i32,
    grow: pool::Grow,
) {
    // SAFETY: the writer fills all six payload words of the stencil record.
    unsafe { record(slot, cmd, grow, |dst| hos_nvn_stencil(dst, x, which)) };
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
