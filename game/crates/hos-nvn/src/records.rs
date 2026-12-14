//! Command recording and submission for the stream in gpu/render/rx_nvn.h.

use core::ffi::c_void;
use core::mem::MaybeUninit;

mod bindings;
mod counts;
mod draw;
mod effects;
mod handles;
mod pool;
mod program;
mod recording;
mod renderer;
mod replay;
mod state;
mod textures;

// Multiplicative hash shared by the host's serial and handle tables.
const HASH: u64 = 0x9E37_79B9_7F4A_7C15;

// host/nvn_records.h asserts these against the shared C/C++ record ABI.
const END: u32 = 0;
const UPDATE_UB: u32 = 7;
const BIND_PROGRAM: u32 = 14;
const BIND_VATTR: u32 = 16;
const BIND_VSTREAM: u32 = 17;
const BIND_VBUF: u32 = 18;
const BIND_UBO: u32 = 19;
const BIND_SSBO: u32 = 20;
const BIND_TEX: u32 = 21;
const BIND_SAMP: u32 = 22;
const BIND_IMG: u32 = 35;
const BIND_BUFS: u32 = 44;
const PUSH_CONST: u32 = 49;
const OP_COUNT: u32 = 51;

#[repr(C)]
#[derive(Default, Clone, Copy)]
struct Header {
    op: u32,
    size: u32,
}

#[repr(C)]
struct Record<T> {
    header: Header,
    payload: T,
}

impl<T> Record<T> {
    fn new(op: u32, payload: T) -> Self {
        Self { header: Header { op, size: size_of::<Self>() as u32 }, payload }
    }
}

/// # Safety
/// The caller owns the slot and optional command counters. Growth makes
/// room or terminates. A null command leaves charging to the typed writer.
#[allow(unsafe_code)]
unsafe fn record<T>(
    slot: *mut pool::Slot,
    cmd: *mut recording::Command,
    grow: pool::Grow,
    write: impl FnOnce(&mut MaybeUninit<Record<T>>),
) {
    const { assert!(align_of::<Record<T>>() <= 8 && size_of::<Record<T>>().is_multiple_of(8)) };
    // SAFETY: the aligned reservation covers this exact record. No guest
    // object or register array overlaps the host recording.
    unsafe {
        let dst = recording::hos_nvn_cmd_space(slot, size_of::<Record<T>>(), cmd, grow);
        write(&mut *dst.cast());
    }
}

#[repr(C)]
struct Push {
    offset: u32,
    size: u32,
}

#[repr(C)]
#[derive(Default)]
struct Update {
    dst: u64,
    size: u64,
}

#[repr(C)]
struct BindProgram {
    program: *const c_void,
    stages: i32,
    pad: u32,
}

// nvn_p_bind_handles starts with stage, first, n, pad. For nvn_p_bind_bufs these are
// ssbo, stage, first, n. Both arrays start immediately after the guest address.
#[repr(C)]
#[derive(Clone, Copy)]
struct Bind {
    fields: [i32; 4],
    src: u64,
}

#[repr(C)]
struct ArrayHeader {
    header: Header,
    first: i32,
    count: i32,
}

#[repr(C)]
#[derive(Clone, Copy, PartialEq, Eq)]
struct Range {
    address: u64,
    size: u64,
}

#[repr(C)]
#[derive(Clone, Copy, PartialEq, Eq)]
struct Buffer {
    stage: i32,
    index: i32,
    range: Range,
}

#[repr(C)]
struct VertexBuffer {
    first: i32,
    count: i32,
    range: Range,
}

#[repr(C)]
struct Handle {
    bind: Bind,
    value: u64,
}

const _: () = {
    assert!(size_of::<Header>() == 8);
    assert!(size_of::<Push>() == 8 && size_of::<Record<Push>>() == 16);
    assert!(size_of::<Update>() == 16 && size_of::<Record<Update>>() == 24);
    assert!(size_of::<Record<BindProgram>>() == 24 && core::mem::offset_of!(BindProgram, stages) == 8);
    assert!(size_of::<Bind>() == 24 && core::mem::offset_of!(Bind, src) == 16);
    assert!(size_of::<ArrayHeader>() == 16 && size_of::<Record<Buffer>>() == 32);
    assert!(size_of::<Record<VertexBuffer>>() == 32 && core::mem::offset_of!(VertexBuffer, range) == 8);
    assert!(size_of::<Record<Handle>>() == 40 && core::mem::offset_of!(Handle, value) == 24);
    assert!(size_of::<Range>() == 16 && size_of::<Buffer>() == 24 && core::mem::offset_of!(Buffer, range) == 8);
};

/// # Safety
/// The caller lends the command counters and an aligned, uncharged reservation.
/// For snapshots the full guest program is readable and disjoint from the record.
#[allow(unsafe_code)]
#[unsafe(no_mangle)]
unsafe extern "C" fn hos_nvn_emit_program(
    dst: *mut u8,
    cmd: *mut recording::Command,
    program: *const u8,
    stages: i32,
    snapshot: i32,
) {
    const PREFIX: usize = size_of::<Record<BindProgram>>();
    let bytes = if snapshot != 0 { size_of::<program::Program>() } else { 0 };
    let mut record = Record::new(BIND_PROGRAM, BindProgram { program: program.cast(), stages, pad: 0 });
    record.header.size += bytes as u32;
    // SAFETY: the checked snapshot may overlap the command. Only the prefix
    // counts against the game's command memory, even with a snapshot.
    unsafe {
        dst.cast::<Record<BindProgram>>().write(record);
        recording::copy_array(cmd, PREFIX + bytes, PREFIX as u64, dst.add(PREFIX), program, bytes);
    }
}

/// # Safety
/// The caller checks the full live program before acquiring this slot.
/// A null program unbinds it. Growth makes room or terminates.
#[allow(unsafe_code)]
#[unsafe(no_mangle)]
unsafe extern "C" fn hos_nvn_record_live_program(
    slot: *mut pool::Slot,
    cmd: *mut recording::Command,
    live: *const u8,
    stages: i32,
    grow: pool::Grow,
) {
    // SAFETY: the uncharged reservation fits the complete pointer record.
    unsafe {
        record::<BindProgram>(slot, core::ptr::null_mut(), grow, |dst| {
            hos_nvn_emit_program(dst.as_mut_ptr().cast(), cmd, live, stages, 0);
        });
    }
}

/// # Safety
/// The caller owns the slot and counters, lends registers for a non-null
/// snapshot and receives its serial on success. Growth makes room or
/// terminates. The translator returns a readable program disjoint from
/// the slot or null, without throwing or jumping across this call.
#[allow(unsafe_code)]
#[unsafe(no_mangle)]
unsafe extern "C" fn hos_nvn_record_program_snapshot(
    slot: *mut pool::Slot,
    cmd: *mut recording::Command,
    x: &[u64; 3],
    guest: extern "C" fn(u64, u64) -> *mut c_void,
    grow: pool::Grow,
    serial: &mut MaybeUninit<u64>,
) -> i32 {
    const SIZE: usize = size_of::<Record<BindProgram>>() + size_of::<program::Program>();
    // SAFETY: advance the owned slot first. A failed translation leaves
    // the reservation in place with all command counters unchanged.
    let dst = unsafe { recording::hos_nvn_cmd_space(slot, SIZE, core::ptr::null_mut(), grow) };
    let source = guest(x[1], size_of::<program::Program>() as u64);
    if source.is_null() {
        return 0;
    }
    // SAFETY: the writer charges the physical size before reading the
    // guest snapshot and retains the serial actually copied into dst.
    serial.write(unsafe { hos_nvn_emit_program_snapshot(dst, cmd, source.cast(), x[2] as i32) });
    1
}

/// Return the serial to retain from the recorded snapshot. The live object may
/// already differ, even on this thread if its serial aliases a command counter.
///
/// # Safety
/// The host owns the uncharged, aligned snapshot reservation and the command
/// counters. The checked guest program is readable and disjoint from the record.
#[allow(unsafe_code)]
#[unsafe(no_mangle)]
unsafe extern "C" fn hos_nvn_emit_program_snapshot(
    dst: *mut u8,
    cmd: *mut recording::Command,
    program: *const u8,
    stages: i32,
) -> u64 {
    const SERIAL: usize = size_of::<Record<BindProgram>>() + program::SERIAL_OFFSET;
    // SAFETY: the snapshot writer initializes the entire payload before this
    // load. A zero serial never enters the recording's retention list.
    unsafe {
        hos_nvn_emit_program(dst, cmd, program, stages, 1);
        dst.add(SERIAL).cast::<u64>().read_unaligned()
    }
}

/// # Safety
/// The caller checks the vertex count (0..=16), command and uncharged 8-aligned reservation.
/// The source is disjoint from the destination and may be null only for zero elements.
#[allow(unsafe_code)]
#[unsafe(no_mangle)]
unsafe extern "C" fn hos_nvn_emit_vertices(
    dst: *mut u8,
    cmd: *mut recording::Command,
    src: *const u8,
    op: u32,
    first: i32,
    count: i32,
) {
    let n = count as u64;
    let charge = match op {
        BIND_VATTR => 68, // All 16 attribute formats plus the method word.
        BIND_VSTREAM => 4 * (16 + n),
        _ => 24 * n, // NOP_BIND_VBUF
    };
    let bytes = bindings::vertex_bytes(op, count);
    let end = size_of::<ArrayHeader>() + bytes;
    let size = end.next_multiple_of(8) as u32;
    let prefix = ArrayHeader { header: Header { op, size }, first, count };
    // SAFETY: write the checked record, including the zero word after an odd attribute count.
    unsafe {
        dst.cast::<ArrayHeader>().write_unaligned(prefix);
        recording::copy_array(cmd, size as usize, charge, dst.add(size_of::<ArrayHeader>()), src, bytes);
        if end != size as usize {
            dst.add(end).cast::<u32>().write_unaligned(0);
        }
    }
}

/// # Safety
/// The host lends the checked command counters and one disjoint, uncharged buffer record.
#[allow(unsafe_code)]
#[unsafe(no_mangle)]
unsafe extern "C" fn hos_nvn_bind_buffer(
    dst: &mut MaybeUninit<Record<Buffer>>,
    cmd: *mut recording::Command,
    x: &[u64; 5],
    op: u32,
) {
    let range = Range { address: x[3], size: x[4] };
    let buffer = Buffer { stage: x[1] as i32, index: x[2] as i32, range };
    // SAFETY: cmd_space reserved a single record. The driver uses 20 bytes for either binding.
    unsafe { Record::new(op, buffer).emit(dst, cmd, 20) };
}

/// # Safety
/// The caller checks the vertex slot and lends the counters and a disjoint, uncharged record.
#[allow(unsafe_code)]
#[unsafe(no_mangle)]
unsafe extern "C" fn hos_nvn_bind_vertex_buffer(
    dst: &mut MaybeUninit<Record<VertexBuffer>>,
    cmd: *mut recording::Command,
    x: &[u64; 4],
) {
    let range = Range { address: x[2], size: x[3] };
    let vertex = VertexBuffer { first: x[1] as i32, count: 1, range };
    // SAFETY: cmd_space reserved one vertex buffer after the slot check.
    unsafe { Record::new(BIND_VBUF, vertex).emit(dst, cmd, 24) };
}

fn handle_record(op: u32, x: &[u64; 4]) -> Record<Handle> {
    let bind = Bind { fields: [x[1] as i32, x[2] as i32, 1, 0], src: 0 };
    Record::new(op, Handle { bind, value: x[3] })
}

/// # Safety
/// The caller lends the checked counters and one disjoint, uncharged handle record.
#[allow(unsafe_code)]
#[unsafe(no_mangle)]
unsafe extern "C" fn hos_nvn_bind_combined(
    dst: &mut MaybeUninit<Record<Handle>>,
    cmd: *mut recording::Command,
    x: &[u64; 4],
) {
    // SAFETY: cmd_space reserved the full 40 bytes. A combined texture costs 20 on the device.
    unsafe { handle_record(BIND_TEX, x).emit(dst, cmd, 20) };
}

/// # Safety
/// The caller lends the checked counters and one disjoint, uncharged handle record.
#[allow(unsafe_code)]
#[unsafe(no_mangle)]
unsafe extern "C" fn hos_nvn_bind_separate(
    dst: &mut MaybeUninit<Record<Handle>>,
    cmd: *mut recording::Command,
    x: &[u64; 4],
    op: u32,
) {
    // SAFETY: the same reservation costs 24 for a separate texture, image or sampler.
    unsafe { handle_record(op, x).emit(dst, cmd, 24) };
}

/// # Safety
/// The caller checks the command, reserves the entire uncharged record and validates
/// a disjoint source of 0..=16 ranges or 0..=32 handles. Deferred binds keep the guest address.
#[allow(unsafe_code)]
#[unsafe(no_mangle)]
unsafe extern "C" fn hos_nvn_emit_array(
    dst: *mut u8,
    cmd: *mut recording::Command,
    src: *const u8,
    op: u32,
    stage: i32,
    first: i32,
    count: i32,
    guest: u64,
    ssbo_or_separate: i32,
) {
    let (fields, guest_stride) = if op == BIND_BUFS {
        ([ssbo_or_separate, stage, first, count], 16)
    } else {
        ([stage, first, count, 0], if ssbo_or_separate != 0 { 8 } else { 4 })
    };
    let bind = Bind { fields, src: guest };
    let bytes = bindings::array_bytes(op, count);
    let len = size_of::<Header>() + size_of::<Bind>();
    let header = Header { op, size: (len + bytes) as u32 };
    // SAFETY: the prefix is fully initialized, including the handle pad. Empty arrays can be null.
    unsafe {
        dst.cast::<Header>().write_unaligned(header);
        dst.add(size_of::<Header>()).cast::<Bind>().write_unaligned(bind);
        let charge = 16 + guest_stride * count as u64;
        recording::copy_array(cmd, len + bytes, charge, dst.add(len), src, bytes);
    }
}

#[repr(C)]
struct Payload {
    target: u64,
    bytes: i32,
    op: u32,
}

const _: () = assert!(size_of::<Payload>() == 16 && core::mem::offset_of!(Payload, bytes) == 8);

#[test]
fn payload_limits_preserve_the_two_size_conventions() {
    let push = hos_nvn_push_payload(&[0, 0, 1024, (1 << 32) + 1024]);
    assert_eq!((push.target, push.bytes), (1024, 1024));
    assert_eq!(hos_nvn_push_payload(&[0, 0, 1025, 1]).bytes, 0);
    let update = hos_nvn_update_payload(&[0, u64::MAX, 0, 7, 65536, 1]);
    assert_eq!((update.target, update.bytes), (6, 65536));
    assert_eq!(hos_nvn_update_payload(&[0, 0, 0, 0, 1 << 32, 0]).bytes, -1);
    assert_eq!(hos_nvn_update_payload(&[0, 0, 0, 0, 1, 0]).bytes, -2);
}

// Only the low word supplies the push size. The driver accepts the offset
// and length independently, even when their sum exceeds the constant bank.
#[allow(unsafe_code)]
#[unsafe(no_mangle)]
extern "C" fn hos_nvn_push_payload(x: &[u64; 4]) -> Payload {
    let len = x[3] as u32;
    let bytes = if x[2] <= 1024 && len <= 1024 { len as i32 } else { 0 };
    Payload { target: x[2], bytes, op: PUSH_CONST }
}

// A zero-length uniform update still emits a record. Report an oversized
// request before checking the source, preserving the guest diagnostic.
#[allow(unsafe_code)]
#[unsafe(no_mangle)]
extern "C" fn hos_nvn_update_payload(x: &[u64; 6]) -> Payload {
    let bytes = match x[4] {
        0 => 0,
        1..=65536 if x[5] == 0 => -2,
        1..=65536 => x[4] as i32,
        _ => -1,
    };
    Payload { target: x[1].wrapping_add(x[3]), bytes, op: UPDATE_UB }
}

/// # Safety
/// The caller owns the slot and command counters and passes a successful
/// plan (nonempty for pushes) with its original guest address. Growth makes
/// room or terminates. The non-throwing translator returns readable bytes
/// disjoint from the recording, or null for a range error.
#[allow(unsafe_code)]
#[unsafe(no_mangle)]
unsafe extern "C" fn hos_nvn_record_payload(
    slot: *mut pool::Slot,
    cmd: *mut recording::Command,
    payload: &Payload,
    address: u64,
    guest: extern "C" fn(u64, u64) -> *mut c_void,
    grow: pool::Grow,
) -> i32 {
    let push = payload.op == PUSH_CONST;
    let len = payload.bytes as u32;
    let prefix = if push { size_of::<Record<Push>>() } else { size_of::<Record<Update>>() };
    let size = (prefix + len as usize).next_multiple_of(8);
    // SAFETY: charge the command before checking the complete guest span.
    // A source overlapping the counters must observe the aligned size.
    let dst = unsafe { recording::hos_nvn_cmd_space(slot, size, cmd, grow) };
    let src = if address == 0 {
        core::ptr::null_mut()
    } else {
        let p = guest(address, u64::from(len));
        if p.is_null() {
            return 0;
        }
        p.cast::<u8>()
    };
    // SAFETY: only an empty update can have a null address. The existing
    // writers leave any bytes between the data and the aligned end alone.
    unsafe {
        if push {
            hos_nvn_push_const(dst, src, len, payload.target as u32);
        } else {
            hos_nvn_update_ub(dst, src, len, payload.target);
        }
    }
    1
}

/// # Safety
/// The host reserves the prefix and `n` bytes in a private recording, with a disjoint
/// source validated for the entire push (1..=1024 bytes). Leave alignment padding untouched.
#[allow(unsafe_code)]
#[unsafe(no_mangle)]
unsafe extern "C" fn hos_nvn_push_const(p: *mut u8, src: *const u8, n: u32, offset: u32) {
    let mut prefix = Record::new(PUSH_CONST, Push { offset, size: n });
    prefix.header.size = (prefix.header.size + n).next_multiple_of(8);
    // SAFETY: the two disjoint writes fit cmd_alloc's reservation. The guest can reuse src on return.
    unsafe {
        p.cast::<Record<Push>>().write_unaligned(prefix);
        p.add(size_of::<Record<Push>>()).copy_from_nonoverlapping(src, n as usize);
    }
}

/// # Safety
/// The host reserves the prefix and `n` bytes in a private recording. For a nonempty
/// update, src names a disjoint, checked guest range of at most 64 KiB.
#[allow(unsafe_code)]
#[unsafe(no_mangle)]
unsafe extern "C" fn hos_nvn_update_ub(p: *mut u8, src: *const u8, n: u32, dst: u64) {
    let mut prefix = Record::new(UPDATE_UB, Update { dst, size: u64::from(n) });
    prefix.header.size = (prefix.header.size + n).next_multiple_of(8);
    // SAFETY: the prefix fits even for an empty update, which may have a null source.
    unsafe {
        p.cast::<Record<Update>>().write_unaligned(prefix);
        if n != 0 {
            p.add(size_of::<Record<Update>>()).copy_from_nonoverlapping(src, n as usize);
        }
    }
}

/// Empty or incomplete updates do not advance the replay or planner generations.
///
/// # Safety
/// The payload has `bytes` readable bytes, with a fully initialized header if it
/// fits. The caller retains the data and copies it before releasing the stream.
#[allow(unsafe_code)]
#[unsafe(no_mangle)]
unsafe extern "C" fn hos_nvn_replay_update(payload: *const u8, bytes: u32) -> Update {
    let Some(available) = bytes.checked_sub(size_of::<Update>() as u32) else {
        return Update::default();
    };
    // SAFETY: the two integer fields fit. The trailing alignment padding is never read.
    let update = unsafe { payload.cast::<Update>().read_unaligned() };
    if update.size <= u64::from(available) { update } else { Update::default() }
}

/// Copy the interior of a called recording. The guest budgets a pointer bind even when
/// the host recorded the entire program to survive a later change or release.
///
/// # Safety
/// The caller owns `len` writable bytes at dst, disjoint from the live recording at src.
/// The source contains whole records with initialized headers, excluding BEGIN and END.
#[allow(unsafe_code)]
#[unsafe(no_mangle)]
unsafe extern "C" fn hos_nvn_inline(dst: *mut u8, src: *const u8, len: usize) -> usize {
    // SAFETY: the raw format has no minimum snapshot size. Inspect every header.
    unsafe { copy_inline(dst, src, len, size_of::<Header>()) }
}

const PROGRAM_SNAPSHOT: usize = size_of::<Record<BindProgram>>() + size_of::<program::Program>();

/// # Safety
/// The host checked the command and owns the slot's recording segment.
/// Growth must make room for the entire body and reserve or terminate.
/// The disjoint source is a live recording without BEGIN and END. Its program
/// binds are either pointers or complete snapshots from hos_nvn_emit_program.
#[allow(unsafe_code)]
#[unsafe(no_mangle)]
unsafe extern "C" fn hos_nvn_inline_recording(
    cmd: *mut recording::Command,
    slot: *mut pool::Slot,
    src: *const u8,
    len: usize,
    grow: pool::Grow,
) {
    // SAFETY: the slot and guest counters have one writer. No list to publish.
    unsafe {
        let charge = inline_body(slot, src, len, grow);
        recording::finish_inline(cmd, slot, len, charge);
    }
}

/// # Safety
/// Same segment and source as hos_nvn_inline_recording. The cursor must
/// stay at the start of the body until any program serials are published.
#[allow(unsafe_code)]
unsafe fn inline_body(slot: *mut pool::Slot, src: *const u8, len: usize, grow: pool::Grow) -> usize {
    // SAFETY: this writer owns the segment. Growth can replace all three pointers.
    if !unsafe { (*slot).fits(len) } {
        grow(slot, len);
    }
    // SAFETY: the live source is disjoint from the newly reserved bytes.
    unsafe { copy_inline((*slot).cursor(), src, len, PROGRAM_SNAPSHOT) }
}

/// # Safety
/// Same copy contract as hos_nvn_inline. The size bound includes the header.
#[allow(unsafe_code)]
unsafe fn copy_inline(dst: *mut u8, src: *const u8, len: usize, snapshot_size: usize) -> usize {
    // SAFETY: the source and reservation are disjoint. The raw copy preserves any padding.
    unsafe { dst.copy_from_nonoverlapping(src, len) };
    inline_charge(len, snapshot_size, |at| {
        // SAFETY: inline_charge requests only complete headers in the copied span.
        unsafe { dst.add(at).cast::<Header>().read_unaligned() }
    })
}

// Pointer binds already have their guest size. Once no snapshot can fit,
// the rest of the recording costs exactly its byte length.
fn inline_charge(len: usize, snapshot_size: usize, mut header_at: impl FnMut(usize) -> Header) -> usize {
    let mut charged = len;
    let mut at = 0;
    while len - at >= snapshot_size.max(size_of::<Header>()) {
        let header = header_at(at);
        let size = header.size as usize;
        if size < size_of::<Header>() || size > len - at {
            break;
        }
        if header.op == BIND_PROGRAM {
            charged = charged.wrapping_sub(size).wrapping_add(size_of::<Record<BindProgram>>());
        }
        at += size;
    }
    charged
}

impl Bind {
    fn bytes(&self, op: u32) -> usize {
        match op {
            BIND_BUFS if (1..=16).contains(&self.fields[3]) => 16 * self.fields[3] as usize,
            BIND_TEX | BIND_SAMP | BIND_IMG if (1..=32).contains(&self.fields[2]) => 8 * self.fields[2] as usize,
            _ => 0,
        }
    }
}

/// Return 1 for changed binds, 0 for identical ones, or -1 and the offending header on corruption.
///
/// # Safety
/// The host holds resolve_lock. The recording lives for this call and contains `len` bytes of
/// flattened records, excluding program serials. Only headers and binding fields need be initialized.
/// Comparisons can coexist with replay readers. A writer must own the binding slots exclusively.
/// The guest callback validates the entire requested range and returns readable, initialized bytes
/// disjoint from this recording, or stops the host. No pointer is retained across calls.
#[allow(unsafe_code)]
#[unsafe(no_mangle)]
unsafe extern "C" fn hos_nvn_resolve_deferred(
    mut record: *mut u8,
    mut len: usize,
    write: i32,
    guest: unsafe extern "C" fn(u64, u64) -> *mut c_void,
    bad: &mut Header,
) -> i32 {
    const DATA: usize = size_of::<Header>() + size_of::<Bind>();
    let mut changed = 0;
    while len >= size_of::<Header>() {
        // SAFETY: the length check covers this header. Unrelated records can contain
        // uninitialized tail padding, so never form a byte slice over the whole recording.
        let header = unsafe { record.cast::<Header>().read_unaligned() };
        let size = header.size as usize;
        if size < 8 || size & 7 != 0 || size > len || header.op >= OP_COUNT {
            *bad = header;
            return -1;
        }
        if header.op == END {
            return changed;
        }
        if matches!(header.op, BIND_TEX | BIND_SAMP | BIND_IMG | BIND_BUFS) {
            if size < DATA {
                *bad = header;
                return -1;
            }
            // SAFETY: the whole prefix is present and initialized even for an empty bind.
            let bind = unsafe { record.add(size_of::<Header>()).cast::<Bind>().read_unaligned() };
            let n = bind.bytes(header.op);
            if bind.src != 0 && n != 0 {
                if n > size - DATA {
                    *bad = header;
                    return -1;
                }
                // SAFETY: gw checks the guest range. Take one snapshot for both comparison and
                // writeback. The binding holds at most 32 handles or 16 ranges, both 256 bytes.
                let src = unsafe { guest(bind.src, n as u64) };
                if src.is_null() {
                    *bad = header;
                    return -1;
                }
                let dst = record.wrapping_add(DATA);
                let apply = |now: &[u8]| {
                    // SAFETY: the snapshot covers exactly the checked slots. A compare
                    // can coexist with readers. Only the owner requests a write.
                    let differs = unsafe { core::slice::from_raw_parts(dst, now.len()) != now };
                    if differs && write != 0 {
                        unsafe { dst.copy_from_nonoverlapping(now.as_ptr(), now.len()) };
                    }
                    differs
                };
                // SAFETY: the callback validated n initialized bytes. Byte arrays
                // have alignment one. Volatile keeps the compiler from reloading
                // guest bytes for writeback. It does not synchronize guest writes.
                let differs = unsafe {
                    match n {
                        8 => apply(&src.cast::<[u8; 8]>().read_volatile()),
                        16 => apply(&src.cast::<[u8; 16]>().read_volatile()),
                        _ => {
                            let mut snapshot = core::mem::MaybeUninit::<[u8; 256]>::uninit();
                            let now = snapshot.as_mut_ptr().cast::<u8>();
                            src.cast::<u8>().copy_to_nonoverlapping(now, n);
                            apply(core::slice::from_raw_parts(now, n))
                        }
                    }
                };
                if differs {
                    if write == 0 {
                        return 1;
                    }
                    changed = 1;
                }
            }
        }
        len -= size;
        record = record.wrapping_add(size);
    }
    *bad = Header::default(); // Missing END.
    -1
}

#[cfg(test)]
#[allow(unsafe_code)]
mod tests {
    use super::*;

    static GUEST: [u8; 256] = [0x73; 256];

    extern "C" fn guest(address: u64, size: u64) -> *mut core::ffi::c_void {
        if address == 7 && size <= 256 { GUEST.as_ptr().cast_mut().cast() } else { core::ptr::null_mut() }
    }

    fn resolve(words: &mut [u64], write: bool) -> i32 {
        let mut bad = Header::default();
        // SAFETY: the words are initialized and exclusively ours, and guest returns disjoint static bytes.
        unsafe {
            hos_nvn_resolve_deferred(words.as_mut_ptr().cast(), size_of_val(words), i32::from(write), guest, &mut bad)
        }
    }

    #[test]
    fn empty_uniform_update_has_a_header_and_does_not_read_null() {
        let mut bytes = [0x5a_u8; 32];
        // SAFETY: the empty update needs only its 24-byte prefix, with no source bytes.
        unsafe { hos_nvn_update_ub(bytes.as_mut_ptr(), core::ptr::null(), 0, u64::MAX) };
        assert_eq!(&bytes[..4], &7u32.to_ne_bytes());
        assert_eq!(&bytes[4..8], &24u32.to_ne_bytes());
        assert_eq!(&bytes[8..16], &u64::MAX.to_ne_bytes());
        assert_eq!(&bytes[16..24], &[0; 8]);
        assert_eq!(&bytes[24..], &[0x5a; 8]);
    }

    #[test]
    fn inline_keeps_snapshot_bytes_but_charges_pointer_size() {
        let stream = [
            14 | (24 << 32),
            0x1234,
            3,
            14 | (40 << 32),
            0x5678,
            4,
            u64::MAX,
            0,
            7 | (32 << 32),
            0x123,
            5,
            0xa5a5a5a500000000,
        ];
        let mut copy = [0u64; 13];
        copy[12] = 0x55;
        // SAFETY: disjoint arrays covering the complete record span, excluding the canary.
        let charged = unsafe { hos_nvn_inline(copy.as_mut_ptr().cast(), stream.as_ptr().cast(), size_of_val(&stream)) };
        assert_eq!(charged, 24 + 24 + 32);
        assert_eq!(copy[..12], stream);
        assert_eq!(copy[12], 0x55);
    }

    #[test]
    fn inline_charge_stops_at_the_last_possible_snapshot() {
        const POINTER: usize = size_of::<Record<BindProgram>>();
        const SNAPSHOT: usize = PROGRAM_SNAPSHOT;
        assert_eq!(SNAPSHOT, 136);
        for leading in 0..=16 {
            for trailing in 0..=16 {
                let mut stream = [u64::from(BIND_PROGRAM) | (24 << 32), 0, 0].repeat(leading);
                stream.push(u64::from(BIND_PROGRAM) | ((SNAPSHOT as u64) << 32));
                stream.resize(stream.len() + SNAPSHOT / 8 - 1, 0);
                stream.extend([u64::from(state::DEPTH_RANGE) | (16 << 32), 0].repeat(trailing));
                let len = size_of_val(stream.as_slice());
                let mut copy = vec![0u64; stream.len()];
                let scan = |minimum| {
                    let mut reads = 0;
                    let charge = inline_charge(len, minimum, |at| {
                        reads += 1;
                        let word = stream[at / 8];
                        Header { op: word as u32, size: (word >> 32) as u32 }
                    });
                    (charge, reads)
                };
                let charge = (leading + 1) * POINTER + trailing * 16;
                assert_eq!(scan(8), (charge, leading + 1 + trailing));
                assert_eq!(scan(SNAPSHOT), (charge, leading + 1 + trailing.saturating_sub(8)));
                for minimum in [size_of::<Header>(), PROGRAM_SNAPSHOT] {
                    copy.fill(0);
                    // SAFETY: complete, disjoint records of the current producer's sizes.
                    let got = unsafe { copy_inline(copy.as_mut_ptr().cast(), stream.as_ptr().cast(), len, minimum) };
                    assert_eq!(got, charge);
                    assert_eq!(copy, stream);
                }
            }
        }
        assert_eq!(inline_charge(128, SNAPSHOT, |_| panic!("no snapshot fits")), 128);
    }

    #[test]
    fn compares_without_writing_then_snapshots_trimmed_binds() {
        for (op, count, words) in [(21, 1, 1), (22, 2, 2), (22, 32, 32), (35, 3, 3), (44, 1, 2), (44, 16, 32)] {
            let mut record = vec![0u64; 5 + words];
            record[0] = op | (((4 + words as u64) * 8) << 32);
            record[2] = if op == 44 { count << 32 } else { count };
            record[3] = 7;
            record[4 + words] = 8 << 32;
            let original = record.clone();
            assert_eq!(resolve(&mut record, false), 1);
            assert_eq!(record, original);
            assert_eq!(resolve(&mut record, true), 1);
            assert_eq!(&record[4..4 + words], vec![0x7373737373737373; words]);
            assert_eq!(resolve(&mut record, true), 0);
            record[3 + words] ^= 1 << 63;
            assert_eq!(resolve(&mut record, false), 1);
            assert_eq!(resolve(&mut record, true), 1);
            assert_eq!(resolve(&mut record, false), 0);
        }
    }

    #[test]
    fn skips_immediate_and_empty_binds_and_stops_at_end() {
        let mut words = [21 | (40 << 32), 0, 1, 0, 0x1234, 44 | (32 << 32), 0, 0, 99, 8 << 32, u64::MAX];
        let before = words;
        assert_eq!(resolve(&mut words, true), 0);
        assert_eq!(words, before);
    }

    #[test]
    fn rejects_missing_end_and_truncated_binds() {
        assert_eq!(resolve(&mut [2 | (8 << 32)], false), -1);
        assert_eq!(resolve(&mut [21 | (32 << 32), 0, 1, 7, 8 << 32], true), -1);
        assert_eq!(resolve(&mut [44 | (16 << 32), 0, 8 << 32], false), -1);
        assert_eq!(resolve(&mut [51 | (8 << 32)], false), -1);
        assert_eq!(resolve(&mut [15 << 32, 0], false), -1);
    }
}
