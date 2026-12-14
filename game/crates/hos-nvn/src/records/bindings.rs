//! Validate counts before the host translates guest spans. Reserve and encode
//! together after the command slot is acquired, keeping guest errors outside Rust.

use super::pool::{Grow, Slot};
use super::recording::{Command, hos_nvn_bind_ranges, hos_nvn_cmd_space};
use super::{ArrayHeader, Bind, Buffer, Range, Record, record};
use super::{BIND_BUFS, BIND_IMG, BIND_SAMP, BIND_TEX, BIND_VATTR, BIND_VBUF, BIND_VSTREAM};
use super::{hos_nvn_bind_buffer, hos_nvn_bind_combined, hos_nvn_bind_separate, hos_nvn_bind_vertex_buffer};
use super::{hos_nvn_emit_array, hos_nvn_emit_vertices};
use core::mem::MaybeUninit;
use core::ptr;

// Only vertex-buffer slots constrain first. Immediate uniform/storage arrays
// have no such limit and emit one independent record per positive count.
#[allow(unsafe_code)]
#[unsafe(no_mangle)]
extern "C" fn hos_nvn_array_count(op: u32, first: i32, count: i32) -> i32 {
    let ok = match op {
        BIND_VBUF => (0..=16).contains(&first) && (0..=16 - first).contains(&count),
        BIND_VATTR | BIND_VSTREAM | BIND_BUFS => (0..=16).contains(&count),
        BIND_TEX | BIND_IMG | BIND_SAMP => (0..=32).contains(&count),
        _ => false,
    };
    i32::from(ok)
}

pub(super) fn vertex_bytes(op: u32, count: i32) -> usize {
    let stride = match op {
        BIND_VATTR => 4,
        BIND_VSTREAM => 8,
        _ => size_of::<Range>(),
    };
    count as usize * stride
}

pub(super) fn array_bytes(op: u32, count: i32) -> usize {
    let stride = if op == BIND_BUFS { size_of::<Range>() } else { size_of::<u64>() };
    count as usize * stride
}

/// # Safety
/// The caller checked the vertex index and owns the slot and counters.
/// Growth must leave room for a record or terminate.
#[allow(unsafe_code)]
#[unsafe(no_mangle)]
unsafe extern "C" fn hos_nvn_record_vertex_buffer(slot: *mut Slot, cmd: *mut Command, x: &[u64; 4], grow: Grow) {
    // SAFETY: the writer applies the vertex buffer charge.
    unsafe { record(slot, ptr::null_mut(), grow, |dst| hos_nvn_bind_vertex_buffer(dst, cmd, x)) };
}

/// # Safety
/// The caller owns the slot and counters, and lends five initialized
/// registers. Growth leaves room for a record or terminates.
#[allow(unsafe_code)]
#[unsafe(no_mangle)]
unsafe extern "C" fn hos_nvn_record_buffer(slot: *mut Slot, cmd: *mut Command, x: &[u64; 5], op: u32, grow: Grow) {
    // SAFETY: the writer charges 20 bytes for either buffer type.
    unsafe { record(slot, ptr::null_mut(), grow, |dst| hos_nvn_bind_buffer(dst, cmd, x, op)) };
}

/// # Safety
/// The caller owns the slot and counters, runs any texture watch first and
/// lends four registers. Growth leaves room for a record or terminates.
#[allow(unsafe_code)]
#[unsafe(no_mangle)]
unsafe extern "C" fn hos_nvn_record_handle(
    slot: *mut Slot,
    cmd: *mut Command,
    x: &[u64; 4],
    op: u32,
    separate: i32,
    grow: Grow,
) {
    // SAFETY: both writers fill a single disjoint 40-byte record. Their
    // hardware charges differ even for identical texture bytes.
    unsafe {
        record(slot, ptr::null_mut(), grow, |dst| {
            if separate == 0 {
                hos_nvn_bind_combined(dst, cmd, x);
            } else {
                hos_nvn_bind_separate(dst, cmd, x, op);
            }
        });
    }
}

/// # Safety
/// The caller owns the slot and command counters. The checked array has
/// 0..=16 entries and may overlap the command, but never the recording.
/// Growth must leave room for the reservation or terminate.
#[allow(unsafe_code)]
#[unsafe(no_mangle)]
unsafe extern "C" fn hos_nvn_record_vertices(
    slot: *mut Slot,
    cmd: *mut Command,
    src: *const u8,
    op: u32,
    first: i32,
    count: i32,
    grow: Grow,
) {
    let size = (size_of::<ArrayHeader>() + vertex_bytes(op, count)).next_multiple_of(8);
    // SAFETY: the aligned reservation includes any odd attribute's padding.
    unsafe {
        let dst = hos_nvn_cmd_space(slot, size, ptr::null_mut(), grow);
        hos_nvn_emit_vertices(dst, cmd, src, op, first, count);
    }
}

/// # Safety
/// The caller owns the slot and command counters and checked the full source
/// span of 0..=16 ranges or 0..=32 handles, disjoint from the recording.
/// Growth must leave room for the reservation or terminate.
#[allow(unsafe_code)]
#[unsafe(no_mangle)]
unsafe extern "C" fn hos_nvn_record_array(
    slot: *mut Slot,
    cmd: *mut Command,
    src: *const u8,
    op: u32,
    stage: i32,
    first: i32,
    count: i32,
    guest: u64,
    ssbo_or_separate: i32,
    grow: Grow,
) {
    let size = size_of::<Record<Bind>>() + array_bytes(op, count);
    // SAFETY: the writer owns the entire reservation and handles command aliases.
    unsafe {
        let dst = hos_nvn_cmd_space(slot, size, ptr::null_mut(), grow);
        hos_nvn_emit_array(dst, cmd, src, op, stage, first, count, guest, ssbo_or_separate);
    }
}

/// Capture the first range before slot adoption can change a guest command
/// that is itself the source array. Later elements observe each prior charge.
///
/// # Safety
/// The command and positive-length array are checked guest spans. The first
/// element is initialized but can be unaligned. Output storage is disjoint.
#[allow(unsafe_code)]
#[unsafe(no_mangle)]
unsafe extern "C" fn hos_nvn_capture_ranges(
    cmd: *const Command,
    src: *const Range,
    count: u32,
    first: &mut MaybeUninit<Range>,
) -> i32 {
    let len = count as usize * size_of::<Range>();
    if src.addr() >= cmd.addr() + size_of::<Command>() || cmd.addr() >= src.addr() + len {
        return 0;
    }
    // SAFETY: the host checked a positive count before command lookup.
    first.write(unsafe { src.read_unaligned() });
    1
}

/// # Safety
/// The host owns the slot and command counters. The checked, nonempty array
/// is disjoint from the recording. Only an overlapping array requires a saved
/// first element. Growth must leave room for the reservation or terminate.
#[allow(unsafe_code)]
#[unsafe(no_mangle)]
unsafe extern "C" fn hos_nvn_record_ranges(
    slot: *mut Slot,
    cmd: *mut Command,
    src: *const Range,
    x: &[u64; 3],
    op: u32,
    count: u32,
    first: Option<&Range>,
    grow: Grow,
) {
    let size = size_of::<Record<Buffer>>() * count as usize;
    // SAFETY: one aligned record per range. Keep all counters uncharged until
    // the writer has read the saved element or selected its disjoint fast path.
    unsafe {
        let dst = hos_nvn_cmd_space(slot, size, ptr::null_mut(), grow);
        hos_nvn_bind_ranges(dst.cast(), cmd, src, x, op, count, first);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn count_limits_are_checked_before_adding_vertex_slots() {
        for first in [i32::MIN, -1, 0, 1, 15, 16, 17, i32::MAX] {
            for n in [i32::MIN, -1, 0, 1, 15, 16, 17, 31, 32, 33, i32::MAX] {
                let fits = first >= 0 && n >= 0 && i64::from(first) + i64::from(n) <= 16;
                assert_eq!(hos_nvn_array_count(BIND_VBUF, first, n) != 0, fits);
                for op in [BIND_VATTR, BIND_VSTREAM, BIND_BUFS] {
                    assert_eq!(hos_nvn_array_count(op, first, n) != 0, (0..=16).contains(&n));
                }
                for op in [BIND_TEX, BIND_IMG, BIND_SAMP] {
                    assert_eq!(hos_nvn_array_count(op, first, n) != 0, (0..=32).contains(&n));
                }
            }
        }
    }
}
