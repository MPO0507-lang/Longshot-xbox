//! Program objects shared with the host's shader lifetime and replay callbacks.

use super::BindProgram;
use core::ffi::c_void;
use core::mem::{MaybeUninit, offset_of};

#[repr(C)]
#[derive(Default)]
pub(super) struct Program {
    magic: u32,
    stage_count: u32,
    stages: [[u64; 2]; 6],
    serial: u64,
}

#[repr(C)]
#[derive(Default)]
struct Builder {
    device: *mut c_void,
    count: i32,
    pad: i32,
    data: u64,
}

const _: () = {
    assert!(size_of::<Program>() == 112 && offset_of!(Program, stages) == 8 && offset_of!(Program, serial) == 104);
    assert!(offset_of!(Program, stage_count) == 4);
    assert!(size_of::<Builder>() == 24 && offset_of!(Builder, count) == 8 && offset_of!(Builder, data) == 16);
};

// An embedded program can be unaligned. Compare its entire representation,
// including inactive stages, without first copying it to an aligned local.
type ProgramBytes = [u8; size_of::<Program>()];

#[repr(C)]
struct Applied {
    bound: u32,
    snapshot: u32,
}

fn set_program(dst: &mut ProgramBytes, was_bound: bool, next: &ProgramBytes) -> bool {
    if was_bound && dst == next {
        return false;
    }
    *dst = *next;
    true
}

/// # Safety
/// dst and generation are exclusive. payload contains len readable bytes.
/// A pointer-only bind must keep its disjoint program readable and stable
/// through replay. A full snapshot never dereferences the original pointer.
#[allow(unsafe_code)]
#[unsafe(no_mangle)]
unsafe extern "C" fn hos_nvn_replay_program(
    dst: &mut ProgramBytes,
    generation: &mut u64,
    was_bound: u32,
    payload: *const u8,
    len: u32,
) -> Applied {
    let len = len as usize;
    let live = if len >= size_of::<*const ProgramBytes>() {
        // SAFETY: the first field is a complete, possibly unaligned pointer.
        unsafe { payload.cast::<*const ProgramBytes>().read_unaligned() }
    } else {
        core::ptr::null()
    };
    if live.is_null() {
        // Leave the previous bytes in place, as the C++ unbind does.
        *generation = generation.wrapping_add(u64::from(was_bound != 0));
        return Applied { bound: 0, snapshot: 0 };
    }
    let snapshot = len >= size_of::<BindProgram>() + size_of::<Program>();
    // SAFETY: the snapshot fits entirely or the caller lends the live object.
    // Both are byte arrays with alignment one. Neither address is retained.
    let next =
        unsafe { if snapshot { &*payload.add(size_of::<BindProgram>()).cast::<ProgramBytes>() } else { &*live } };
    if set_program(dst, was_bound != 0, next) {
        *generation = generation.wrapping_add(1);
    }
    // A non-null zero-stage program was copied but is not bound. Binding it
    // again still changes the generation.
    let bound = dst[4..8] != [0; 4];
    Applied { bound: bound.into(), snapshot: snapshot.into() }
}

#[allow(unsafe_code)]
#[unsafe(no_mangle)]
extern "C" fn hos_nvn_program_init(dst: &mut MaybeUninit<Program>) {
    dst.write(Program { magic: u32::from_le_bytes(*b"PROG"), ..Program::default() });
}

/// # Safety
/// The caller has released the program and can write its magic.
#[allow(unsafe_code)]
#[unsafe(no_mangle)]
unsafe extern "C" fn hos_nvn_program_finalize(dst: *mut Program) {
    // SAFETY: only the checked object's magic changes. Its serial remains available.
    unsafe { (*dst).magic = 0 };
}

/// # Safety
/// The caller owns the program and has released the previous stages. The guest array
/// covers count (0..=6) entries of stride 16 or 24, possibly unaligned. Callbacks
/// are synchronous and must return normally. The host assigns the new serial last.
#[allow(unsafe_code)]
#[unsafe(no_mangle)]
unsafe extern "C" fn hos_nvn_program_stages(
    dst: *mut Program,
    src: *const u8,
    count: u32,
    stride: u32,
    dump: Option<extern "C" fn(u64, u64)>,
    reserved: extern "C" fn(i32, u64),
) {
    // SAFETY: the checked lengths cover these fields. Keep C's word order for
    // overlapping guest ranges and leave previously used trailing stages intact.
    unsafe {
        (*dst).stage_count = count;
        for i in 0..count as usize {
            let at = src.add(i * stride as usize);
            let code = at.cast::<u64>().read_unaligned();
            (*dst).stages[i][0] = code;
            let control = at.add(8).cast::<u64>().read_unaligned();
            (*dst).stages[i][1] = control;
            if let Some(dump) = dump {
                dump(code, control);
            }
            if stride == 24 {
                let extra = at.add(16).cast::<u64>().read_unaligned();
                if extra != 0 {
                    reserved(i as i32, extra);
                }
            }
        }
    }
}

#[allow(unsafe_code)]
#[unsafe(no_mangle)]
extern "C" fn hos_nvn_builder_init(dst: &mut MaybeUninit<Builder>) {
    dst.write(Builder::default());
}

/// # Safety
/// The caller has checked the builder and owns its device field.
#[allow(unsafe_code)]
#[unsafe(no_mangle)]
unsafe extern "C" fn hos_nvn_builder_device(dst: *mut Builder, device: *mut c_void) {
    // SAFETY: the device pointer is opaque and stored only.
    unsafe { (*dst).device = device };
}

/// # Safety
/// The caller has checked the builder and owns its shader fields.
#[allow(unsafe_code)]
#[unsafe(no_mangle)]
unsafe extern "C" fn hos_nvn_builder_shaders(dst: *mut Builder, count: i32, data: u64) {
    // SAFETY: store only. InitializeFromBuilder checks the array when it is consumed.
    unsafe {
        (*dst).count = count;
        (*dst).data = data;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn matching_bound_program_only_copies_once() {
        let mut stored = [0; 112];
        let next = [3; 112];
        let copies = (0..128).filter(|&i| set_program(&mut stored, i != 0, &next)).count();
        assert_eq!(copies, 1);
        assert!(set_program(&mut stored, false, &next));
    }
}
