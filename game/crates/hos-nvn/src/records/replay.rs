//! State updates shared by Vulkan replay and its part planner. The renderer
//! lends only the affected fields and their generation counters for one command.

use super::{
    BIND_BUFS, BIND_IMG, BIND_SAMP, BIND_SSBO, BIND_TEX, BIND_UBO, BIND_VATTR, BIND_VBUF, BIND_VSTREAM, Bind, Buffer,
    Push, Range, state, textures,
};
use core::mem::{MaybeUninit, offset_of};

type Byte = MaybeUninit<u8>;

/// # Safety
/// dst and used are exclusive. payload is disjoint and readable for len bytes.
/// The prefix and its declared data, when present, are initialized by the producer.
#[allow(unsafe_code)]
#[unsafe(no_mangle)]
unsafe extern "C" fn hos_nvn_replay_push(dst: &mut [u8; 1024], used: &mut u32, payload: *const u8, len: u32) -> u32 {
    let Some(available) = len.checked_sub(size_of::<Push>() as u32) else { return 0 };
    // SAFETY: the complete prefix fits, even for an unaligned payload.
    let Push { offset, size } = unsafe { payload.cast::<Push>().read_unaligned() };
    if size == 0 || size > available {
        return 0;
    }
    let Some(end) = offset.checked_add(size) else { return 0 };
    let Some(range) = dst.get_mut(offset as usize..end as usize) else { return 0 };
    // SAFETY: size fits after the prefix. Do not read the record's alignment padding.
    let src = unsafe { core::slice::from_raw_parts(payload.add(size_of::<Push>()), size as usize) };
    // Even a zero write that extends the initialized range changes the c0 bank.
    if end <= *used && range == src {
        return 0;
    }
    range.copy_from_slice(src);
    *used = (*used).max(end);
    size
}

#[repr(C)]
struct Inputs {
    blend: [[Byte; 8]; 8],
    color: [Byte; 4],
    channels: [Byte; 4],
    samples: [Byte; 10],
    padding: [Byte; 2],
    polygon: [Byte; 4],
    depth: [Byte; 8],
    attributes: [[Byte; 4]; 16],
    count: i32,
    streams: [[Byte; 8]; 16],
    buffer_padding: [Byte; 4],
    buffers: [[Byte; 16]; 16],
}

const _: () = {
    assert!(offset_of!(Inputs, polygon) == 84 && offset_of!(Inputs, attributes) == 96);
    assert!(offset_of!(Inputs, count) == 160 && offset_of!(Inputs, streams) == 164);
    assert!(offset_of!(Inputs, buffers) == 296 && size_of::<Inputs>() == 552);
};

// payload<T> pads a short record with zeros. Write just the bytes the
// consumer uses, directly to the destination. Never inspect state padding.
#[cold]
#[inline(never)]
fn short(dst: &mut [Byte], src: &[Byte]) {
    dst[..src.len()].copy_from_slice(src);
    dst[src.len()..].fill(Byte::new(0));
}

fn copy<const N: usize>(dst: &mut [Byte; N], src: &[Byte]) {
    match src.first_chunk() {
        Some(full) => *dst = *full,
        None => short(dst, src),
    }
}

/// # Safety
/// The two state fields are exclusive. The disjoint payload is readable for
/// len bytes. Preserve opaque snapshot pointers and padding without inspecting them.
#[allow(unsafe_code)]
#[unsafe(no_mangle)]
unsafe extern "C" fn hos_nvn_replay_targets(
    dst: &mut [Byte; size_of::<textures::Targets>()],
    serial: &mut u64,
    payload: *const Byte,
    len: u32,
) {
    // SAFETY: the command header supplies the available span.
    copy(dst, unsafe { core::slice::from_raw_parts(payload, len as usize) });
    // The draw cache resolves targets once per command, even for equal bytes.
    *serial = serial.wrapping_add(1);
}

fn slots<const N: usize>(dst: &mut [[Byte; N]], src: &[Byte]) {
    let (items, _) = src.as_chunks::<N>();
    match dst {
        [] => {}
        [one] => copy(one, src),
        many => {
            if let (Some(out), Some(full)) = (many.first_chunk_mut::<16>(), items.first_chunk::<16>()) {
                *out = *full;
            } else if let Some(prefix) = items.get(..many.len()) {
                many.copy_from_slice(prefix);
            } else {
                short(many.as_flattened_mut(), src);
            }
        }
    }
}

/// # Safety
/// The first min(4, src.len()) bytes of this integer field must be initialized.
#[allow(unsafe_code)]
unsafe fn word(src: &[Byte]) -> i32 {
    let mut bytes = [Byte::uninit(); 4];
    copy(&mut bytes, src);
    // SAFETY: the source field is initialized and copy supplies any missing bytes.
    i32::from_le_bytes(bytes.map(|b| unsafe { b.assume_init() }))
}

/// # Safety
/// dst is exclusive for the call. The disjoint payload is readable through
/// len bytes. The kind, first slot, vertex count and blend target byte, if present,
/// are initialized. All other data can be copied without interpreting it.
#[allow(unsafe_code)]
#[unsafe(no_mangle)]
unsafe extern "C" fn hos_nvn_replay_inputs(dst: &mut Inputs, op: u32, payload: *const Byte, len: u32) {
    // SAFETY: the command header supplies the available span after its 8-byte prefix.
    let src = unsafe { core::slice::from_raw_parts(payload, len as usize) };
    if op == state::BIND_STATE {
        let data = src.get(4..).unwrap_or_default();
        // SAFETY: the first field is kind. A short field is zero-extended.
        match unsafe { word(src) } {
            0 => {
                // SAFETY: the low three bits of the first byte select the blend target.
                let first = data.first().map_or(0, |b| unsafe { b.assume_init() });
                copy(&mut dst.blend[usize::from(first & 7)], data);
            }
            1 => copy(&mut dst.color, data),
            2 => copy(&mut dst.channels, data),
            3 => copy(&mut dst.samples, data),
            4 => copy(&mut dst.polygon, data),
            5 => copy(&mut dst.depth, data),
            _ => {}
        }
        return;
    }
    // Attributes and streams ignore first. Preserve a negative nvattr from a
    // malformed record but never convert it to an unsigned copy length.
    // SAFETY: the second field is the initialized signed count.
    let count = unsafe { word(src.get(4..).unwrap_or_default()) }.min(16);
    let n = count.max(0) as usize;
    let data = src.get(8..).unwrap_or_default();
    match op {
        BIND_VATTR => {
            if n < 16 {
                dst.attributes.fill([Byte::new(0); 4]);
            }
            slots(&mut dst.attributes[..n], data);
            dst.count = count;
        }
        BIND_VSTREAM => slots(&mut dst.streams[..n], data),
        BIND_VBUF => {
            // SAFETY: the first field is the initialized signed slot index.
            let first = unsafe { word(src) };
            update_range(&mut dst.buffers, first, n, data);
        }
        _ => {}
    }
}

// Both vertex buffers and viewports have 16 slots of four words each.
fn update_range(dst: &mut [[Byte; 16]; 16], first: i32, count: usize, data: &[Byte]) {
    if let Some(tail) = dst.get_mut(first as usize..) {
        let n = count.min(tail.len());
        slots(&mut tail[..n], data);
    }
}

// NvnState.viewport through copy_stride. Preserve float bits and leave padding
// alone. Only canonical 0/1 bytes are written to the renderer's bool fields.
#[repr(C)]
struct Raster {
    viewport: [[Byte; 16]; 16],
    depth: [Byte; 8],
    scissor: [Byte; 16],
    value_mask: [u32; 2],
    write_mask: [u32; 2],
    reference: [u32; 2],
    poly_offset: [Byte; 12],
    blend_color: [Byte; 16],
    restart: u8,
    restart_index: u32,
    clamp: u8,
    discard: u8,
    enabled: u8,
    padding: Byte,
    stride: [Byte; 8],
}

const _: () = {
    assert!(offset_of!(Raster, value_mask) == 280 && offset_of!(Raster, poly_offset) == 304);
    assert!(offset_of!(Raster, restart) == 332 && offset_of!(Raster, restart_index) == 336);
    assert!(offset_of!(Raster, clamp) == 340 && offset_of!(Raster, stride) == 344 && size_of::<Raster>() == 352);
};

/// # Safety
/// dst is exclusive. The disjoint payload is readable for len bytes. The
/// producer initializes the integer fields up to the available length.
#[allow(unsafe_code)]
#[unsafe(no_mangle)]
unsafe extern "C" fn hos_nvn_replay_raster(dst: &mut Raster, op: u32, payload: *const Byte, len: u32) {
    // SAFETY: the command header supplies the available span. Read only the
    // integer fields for this op, zero-extending any that are incomplete.
    let src = unsafe { core::slice::from_raw_parts(payload, len as usize) };
    let field = |at: usize| unsafe { word(src.get(at..).unwrap_or_default()) };
    match op {
        state::VIEWPORTS => {
            let count = field(4).max(0) as usize;
            update_range(&mut dst.viewport, field(0), count, src.get(8..).unwrap_or_default());
        }
        state::SCISSOR => copy(&mut dst.scissor, src),
        state::DEPTH_RANGE => copy(&mut dst.depth, src),
        state::STENCIL => {
            let (faces, value) = match field(16) {
                0 => (&mut dst.value_mask, field(4)),
                1 => (&mut dst.write_mask, field(8)),
                _ => (&mut dst.reference, field(12)),
            };
            let mask = field(0);
            for (i, face) in faces.iter_mut().enumerate() {
                if mask & (1 << i) != 0 {
                    *face = value as u32;
                }
            }
        }
        state::POLY_OFFSET => copy(&mut dst.poly_offset, src),
        state::BLEND_COLOR => copy(&mut dst.blend_color, src),
        state::PRIMITIVE_RESTART => {
            dst.restart = u8::from(field(0) != 0);
            dst.restart_index = field(4) as u32;
        }
        state::DEPTH_CLAMP => dst.clamp = u8::from(field(0) != 0),
        state::RASTER_DISCARD => dst.discard = u8::from(field(0) != 0),
        state::RENDER_ENABLE => dst.enabled = u8::from(field(0) != 0),
        textures::COPY_STRIDE => copy(&mut dst.stride, src),
        _ => {}
    }
}

const SET_TEX_POOL: u32 = 29;
const SET_SAMP_POOL: u32 = 30;
const STAGES: usize = 8;

#[repr(C)]
struct Handles {
    textures: [[u64; 128]; STAGES],
    samplers: [[u64; 128]; STAGES],
    images: [[u64; 32]; STAGES],
}

const _: () = {
    assert!(offset_of!(Handles, samplers) == 8192 && offset_of!(Handles, images) == 16384);
    assert!(size_of::<Handles>() == 18432);
};

// Host submission has already resolved the array. Only these bytes belong to
// this submission, even when the record retains a nonzero guest address.
fn set_handles(dst: &mut [u64], src: &[u8]) -> usize {
    let (full, tail) = src.as_chunks::<8>();
    let mut written = 0;
    for (slot, bytes) in dst.iter_mut().zip(full) {
        let next = u64::from_le_bytes(*bytes);
        if *slot != next {
            *slot = next;
            written += 1;
        }
    }
    if let Some(rest) = dst.get_mut(full.len()..).filter(|r| !r.is_empty()) {
        // A truncated handle is zero-extended, and the rest of the declared
        // range reads as zeros, just like the C++ zero-initialized payload.
        let mut last = [0; 8];
        last[..tail.len()].copy_from_slice(tail);
        let mut next = u64::from_le_bytes(last);
        for slot in rest {
            if *slot != next {
                *slot = next;
                written += 1;
            }
            next = 0;
        }
    }
    written
}

/// Read an integer record with the same zero extension as C++ `payload<T>`.
///
/// # Safety
/// T must be an integer-only record for which every bit pattern is valid.
#[allow(unsafe_code)]
pub(super) unsafe fn read_padded<T: Copy>(src: &[u8]) -> T {
    if src.len() >= size_of::<T>() {
        // SAFETY: a full record fits, with no alignment requirement.
        return unsafe { src.as_ptr().cast::<T>().read_unaligned() };
    }
    // SAFETY: src is shorter than the integer record.
    unsafe { short_payload(src) }
}

// Keep the variable copy out of complete records (as in vk_replay.cpp payload_short).
/// # Safety
/// src is shorter than T, which must accept every bit pattern.
#[cold]
#[inline(never)]
#[allow(unsafe_code)]
unsafe fn short_payload<T: Copy>(src: &[u8]) -> T {
    let mut out = MaybeUninit::<T>::zeroed();
    // SAFETY: the prefix fits, and the zero suffix completes a valid T.
    unsafe {
        out.as_mut_ptr().cast::<u8>().copy_from_nonoverlapping(src.as_ptr(), src.len());
        out.assume_init()
    }
}

#[allow(unsafe_code)]
fn array_bind(src: &[u8]) -> (Bind, &[u8]) {
    // SAFETY: Bind contains only the four i32 fields and u64 guest address.
    (unsafe { read_padded(src) }, src.get(size_of::<Bind>()..).unwrap_or_default())
}

/// # Safety
/// The three mutable regions are exclusive. The disjoint payload is readable
/// and initialized for len bytes. Pool commands do not inspect their payload.
#[allow(unsafe_code)]
#[unsafe(no_mangle)]
unsafe extern "C" fn hos_nvn_replay_handles(
    dst: &mut Handles,
    generation: &mut u64,
    stages: &mut [u64; STAGES],
    op: u32,
    payload: *const u8,
    len: u32,
) -> i32 {
    if matches!(op, SET_TEX_POOL | SET_SAMP_POOL) {
        *generation = generation.wrapping_add(1);
        stages.fill(*generation);
        return -1;
    }
    // SAFETY: the record holds initialized integers and inline handle data.
    let (bind, data) = array_bind(unsafe { core::slice::from_raw_parts(payload, len as usize) });
    let [stage, first, count, _] = bind.fields;
    let Some(stamp) = stages.get_mut(stage as usize) else { return stage };
    let row: &mut [u64] = match op {
        BIND_TEX => &mut dst.textures[stage as usize],
        BIND_SAMP => &mut dst.samplers[stage as usize],
        BIND_IMG => &mut dst.images[stage as usize],
        _ => return stage,
    };
    if let Some(slots) = row.get_mut(first as usize..) {
        let n = (count.clamp(0, 32) as usize).min(slots.len());
        if set_handles(&mut slots[..n], data) != 0 {
            *generation = generation.wrapping_add(1);
            *stamp = *generation;
        }
    }
    stage
}

#[repr(C)]
struct Buffers {
    uniform: [[Buffer; 16]; STAGES],
    storage: [[Buffer; 16]; STAGES],
}

const _: () = {
    assert!(offset_of!(Buffers, storage) == 3072 && size_of::<Buffers>() == 6144);
};

#[allow(unsafe_code)]
fn set_buffers(row: &mut [Buffer; 16], stage: i32, first: i32, count: i32, data: &[u8]) -> u64 {
    // Negative starts skip the corresponding source ranges. Clamp once, before
    // iterating, so the common case walks only consecutive valid destinations.
    let skip = first.saturating_neg().max(0) as usize;
    let n = (count.clamp(0, 16) as usize).saturating_sub(skip);
    let base = first.max(0) as usize;
    let Some(slots) = row.get_mut(base..) else { return 0 };
    let mut changed = 0;
    for (i, slot) in slots.iter_mut().take(n).enumerate() {
        let index = (base + i) as i32;
        let bytes = data.get((skip + i) * size_of::<Range>()..).unwrap_or_default();
        // SAFETY: Range is two u64s. A short last range is zero-extended.
        let range = unsafe { read_padded(bytes) };
        let next = Buffer { stage, index, range };
        if *slot != next {
            *slot = next;
            changed += 1;
        }
    }
    changed
}

/// # Safety
/// All state regions are disjoint and exclusive. The disjoint payload contains
/// len initialized bytes. Deferred ranges are read from this submission alone.
#[allow(unsafe_code)]
#[unsafe(no_mangle)]
unsafe extern "C" fn hos_nvn_replay_buffers(
    dst: &mut Buffers,
    generation: &mut u64,
    storage_gen: &mut [u64; STAGES],
    op: u32,
    payload: *const u8,
    len: u32,
) -> i32 {
    // SAFETY: the record holds initialized integers and inline ranges.
    let src = unsafe { core::slice::from_raw_parts(payload, len as usize) };
    let (storage, stage, first, count, ranges) = match op {
        BIND_BUFS => {
            let (bind, data) = array_bind(src);
            let [ssbo, stage, first, count] = bind.fields;
            (ssbo != 0, stage, first, count, data)
        }
        BIND_UBO | BIND_SSBO => {
            // SAFETY: the first two fields of Buffer are signed integers.
            let [stage, index] = unsafe { read_padded::<[i32; 2]>(src) };
            (op == BIND_SSBO, stage, index, 1, src.get(offset_of!(Buffer, range)..).unwrap_or_default())
        }
        _ => return -1,
    };
    let table = if storage { &mut dst.storage } else { &mut dst.uniform };
    let Some(row) = table.get_mut(stage as usize) else { return -1 };
    let changed = set_buffers(row, stage, first, count, ranges);
    if changed == 0 {
        return -1;
    }
    // One generation per changed slot. Only the final stamp can be observed
    // between commands. The queue keeps its uniform stamps outside NvnState.
    *generation = generation.wrapping_add(changed);
    if storage {
        storage_gen[stage as usize] = *generation;
        -1
    } else {
        stage
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn repeated_buffer_ranges_only_store_the_changed_slots() {
        let mut row = [Buffer { stage: 0, index: 0, range: Range { address: 0, size: 0 } }; 16];
        let mut src = [0; 256];
        for (i, bytes) in src.as_chunks_mut::<16>().0.iter_mut().enumerate() {
            bytes[..8].copy_from_slice(&(u64::MAX - i as u64 * 0x100).to_le_bytes());
            bytes[8..].copy_from_slice(&(i as u64 + 1).to_le_bytes());
        }
        let writes: u64 = (0..128).map(|_| set_buffers(&mut row, 5, 0, 16, &src)).sum();
        assert_eq!(writes, 16);
        src[255] ^= 0x80;
        assert_eq!(set_buffers(&mut row, 5, 0, 16, &src), 1);
    }

    #[test]
    fn repeated_handle_ranges_only_store_the_changed_slots() {
        let handles: [[u8; 8]; 32] = core::array::from_fn(|i| (u64::MAX - i as u64).to_le_bytes());
        let src = handles.as_flattened();
        let mut total = 0;
        for _ in 0..3 {
            let mut row = [0; 32];
            for _ in 0..128 {
                total += set_handles(&mut row, src);
            }
            row[31] = 0;
            assert_eq!(set_handles(&mut row, src), 1);
        }
        assert_eq!(total, 96);
    }
}
