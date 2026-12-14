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

pub(super) const SERIAL_OFFSET: usize = offset_of!(Program, serial);

#[repr(C)]
#[derive(Default)]
struct Builder {
    device: *mut c_void,
    count: i32,
    pad: i32,
    data: u64,
}

const _: () = {
    assert!(size_of::<Program>() == 112 && offset_of!(Program, stages) == 8 && SERIAL_OFFSET == 104);
    assert!(offset_of!(Program, stage_count) == 4);
    assert!(size_of::<Builder>() == 24 && offset_of!(Builder, count) == 8 && offset_of!(Builder, data) == 16);
};

// An embedded program can be unaligned. Compare its entire representation,
// including inactive stages, without first copying it to an aligned local.
type ProgramBytes = [u8; size_of::<Program>()];

// Preserve the renderer's six bits per target. A stored output with no
// component information permits all four channels. Explicit masks, even
// ones with only high bits set, must still restrict the NVN channel mask.
#[allow(unsafe_code)]
#[unsafe(no_mangle)]
extern "C" fn hos_nvn_replay_fragment_mask(stores: &[u8; 8], components: &[u8; 8]) -> u64 {
    let mut signature = 0;
    for (i, (&stored, &written)) in stores.iter().zip(components).enumerate() {
        if stored != 0 {
            let slot = if written == 0 { 1 } else { 3 | (written & 15) << 2 };
            signature |= u64::from(slot) << (6 * i);
        }
    }
    signature
}

// Pick keys include even inactive attributes. Compute ignores all vertex and colour inputs.
#[allow(unsafe_code)]
#[unsafe(no_mangle)]
extern "C" fn hos_nvn_replay_pick_key(
    serial: u64,
    count: i32,
    attributes: &[u32; 16],
    colors: Option<&[u8; 8]>,
) -> u64 {
    let mix = |hash: u64, value| hash.wrapping_mul(1_099_511_628_211) ^ value;
    let inputs = match colors {
        None => 0x5eed,
        Some(colors) => {
            let h = attributes.iter().fold(0x9e37, |h, &word| mix(h, u64::from(word)));
            mix(mix(h, count as u64), u64::from_le_bytes(*colors))
        }
    };
    mix(inputs, serial)
}

#[repr(C)]
struct PickInputs {
    program: Program,
    attributes: [u32; 16],
    colors: [u8; 8],
    textures: [u64; 8],
    stage_mask: u32,
    attribute_count: i32,
}

const _: () = {
    assert!(size_of::<PickInputs>() == 256 && offset_of!(PickInputs, attributes) == 112);
    assert!(offset_of!(PickInputs, colors) == 176 && offset_of!(PickInputs, textures) == 184);
    assert!(offset_of!(PickInputs, stage_mask) == 248 && offset_of!(PickInputs, attribute_count) == 252);
};

fn stage_signature(program: &Program) -> u64 {
    let mut hash = (u64::from(program.stage_count) << 32) | u64::from(program.magic);
    for [data, control] in program.stages {
        hash = hash.wrapping_mul(1_099_511_628_211) ^ data ^ (control << 1);
    }
    hash ^ program.serial
}

// Different bytes under one serial can still have the same legacy signature.
// Keep both hashes off the common path, including the call frame on Win64.
#[cold]
#[inline(never)]
extern "C" fn same_stage_signature(a: &Program, b: &Program) -> i32 {
    i32::from(stage_signature(a) == stage_signature(b))
}

// The renderer has matched serial, kind, input count and registration and
// uniform epochs. A rebind may still match the stages named by direct answers.
#[allow(unsafe_code)]
#[unsafe(no_mangle)]
extern "C" fn hos_nvn_replay_match_pick(
    saved: &PickInputs,
    program: &Program,
    attributes: &[u32; 16],
    colors: &[u8; 8],
    textures: Option<&[u64; 8]>,
) -> i32 {
    if let Some(textures) = textures {
        let mut mask = saved.stage_mask as u8;
        while mask != 0 {
            let stage = mask.trailing_zeros() as usize;
            if saved.textures[stage] != textures[stage] {
                return 0;
            }
            mask &= mask - 1;
        }
    }
    if colors != &saved.colors {
        return 0;
    }
    // Fixed reductions vectorize without two out-of-line comparisons on Windows.
    let mut attrs = 0;
    for (a, b) in attributes.iter().zip(&saved.attributes) {
        attrs |= a ^ b;
    }
    if attrs != 0 {
        return 0;
    }
    let old = &saved.program;
    let mut diff = u64::from((program.magic ^ old.magic) | (program.stage_count ^ old.stage_count));
    for (a, b) in program.stages.iter().zip(&old.stages) {
        diff |= (a[0] ^ b[0]) | (a[1] ^ b[1]);
    }
    if diff == 0 { 1 } else { same_stage_signature(program, old) }
}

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

fn empty_program() -> Program {
    Program { magic: u32::from_le_bytes(*b"PROG"), ..Program::default() }
}

#[allow(unsafe_code)]
#[unsafe(no_mangle)]
extern "C" fn hos_nvn_program_init(dst: &mut MaybeUninit<Program>) {
    dst.write(empty_program());
}

#[repr(C)]
struct StageSpan {
    address: u64,
    bytes: u32,
    count: u32,
}

#[repr(i32)]
enum StageAction {
    Apply,
    Initialized,
    InvalidCount,
    Missing,
}

/// # Safety
/// Stride is 16 or 24. The program is writable and a non-null builder readable, possibly
/// overlapping it. The separate host output is always initialized. The host
/// checks the returned span before acting on the status or releasing stages.
#[allow(unsafe_code)]
#[unsafe(no_mangle)]
unsafe extern "C" fn hos_nvn_program_request(
    dst: *mut Program,
    builder: *const Builder,
    mut count: i32,
    mut address: u64,
    stride: u32,
    span: &mut MaybeUninit<StageSpan>,
) -> StageAction {
    if !builder.is_null() {
        // SAFETY: initialization precedes both reads, including when the
        // program overwrites its own builder. No references span that write.
        unsafe {
            dst.write(empty_program());
            address = (*builder).data;
            if address == 0 {
                span.write(StageSpan { address, bytes: 0, count: 0 });
                return StageAction::Initialized;
            }
            count = (*builder).count;
        }
    }
    // A non-null pointer is probed even for a rejected or empty array.
    let valid = (0..=6).contains(&count);
    let count = if valid { count as u32 } else { 0 };
    let bytes = if address == 0 { 0 } else { (stride * count).max(1) };
    span.write(StageSpan { address, bytes, count });
    if !valid {
        StageAction::InvalidCount
    } else if count != 0 && address == 0 {
        StageAction::Missing
    } else {
        StageAction::Apply
    }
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
