//! State updates shared by Vulkan replay and its part planner. The renderer
//! lends only the affected fields and their generation counters for each call.

mod fences;
mod lifecycle;
mod shader;
mod signals;

use super::{
    BIND_BUFS, BIND_IMG, BIND_SAMP, BIND_SSBO, BIND_TEX, BIND_UBO, BIND_VATTR, BIND_VBUF, BIND_VSTREAM, Bind, Buffer,
    Header, Push, Range, Record, state, textures,
};
use core::mem::{MaybeUninit, offset_of};

type Byte = MaybeUninit<u8>;
const REPORT_COUNTER: u32 = 5;

// Shared by the CPU delivery queue and the replay event stream.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
#[repr(C)]
pub(super) struct CpuSignal {
    pub(super) gpu: u64,
    pub(super) value: u32,
    pub(super) reserved: u32,
}

const _: () = assert!(size_of::<CpuSignal>() == 16);

#[repr(C)]
struct DispatchMasks {
    fallback_state: u64,
    work: u64,
}

// One bit per rx_nvn.h opcode. An unset bit is conservative for an unknown
// command. It ends a fallback batch and does not advance the part's work count.
const fn opcode_mask(ops: &[u32]) -> u64 {
    let mut mask = 0;
    let mut i = 0;
    while i < ops.len() {
        assert!(ops[i] < super::OP_COUNT);
        mask |= 1_u64 << ops[i];
        i += 1;
    }
    mask
}

// A waiting mesh draw already has its own state. The CPU handles reports,
// resets and conditions in order. Mesh draws themselves still need a payload
// check for indirect/count addresses and a check for room in the batch.
#[allow(unsafe_code)]
#[unsafe(export_name = "hos_nvn_dispatch_v1")]
static DISPATCH_MASKS: DispatchMasks = {
    let fallback_state = opcode_mask(&[
        1, // jump
        2, // begin
        3, // call
        REPORT_COUNTER,
        37, // reset counter
        42, // render condition
        state::VIEWPORTS,
        state::SCISSOR,
        state::DEPTH_RANGE,
        super::BIND_PROGRAM,
        state::BIND_STATE,
        BIND_VATTR,
        BIND_VSTREAM,
        BIND_VBUF,
        BIND_BUFS,
        BIND_UBO,
        BIND_SSBO,
        BIND_TEX,
        BIND_SAMP,
        BIND_IMG,
        state::STENCIL,
        state::POLY_OFFSET,
        state::BLEND_COLOR,
        state::PRIMITIVE_RESTART,
        state::DEPTH_CLAMP,
        state::RASTER_DISCARD,
        state::RENDER_ENABLE,
        textures::COPY_STRIDE,
        super::PUSH_CONST,
    ]);
    // Draw, indexed draw, dispatch, indirect draw, indirect dispatch, mesh draw.
    let work = opcode_mask(&[25, 26, 27, 45, 46, 47]);
    assert!(size_of::<DispatchMasks>() == 16 && offset_of!(DispatchMasks, work) == 8);
    assert!(super::OP_COUNT <= 64 && fallback_state & work == 0);
    assert!(fallback_state.count_ones() == 29 && work.count_ones() == 6);
    DispatchMasks { fallback_state, work }
};

/// Walk the suffix held back by a stopped queue if its submit has no index.
/// A stop belongs to the first handle only. Each following handle starts at
/// its first header, including after a skipped null handle.
///
/// # Safety
/// For positive n, handles names n readable words. Each nonzero handle and
/// the optional stop point into stable, complete END-terminated recordings.
/// Header and counter fields are initialized. The synchronous visitor accepts
/// ctx, cannot unwind, and leaves all recordings and handles unchanged.
#[allow(unsafe_code)]
#[unsafe(no_mangle)]
unsafe extern "C" fn hos_nvn_report_walk(
    handles: *const u64,
    n: i32,
    first: i32,
    stop: *const u8,
    ctx: *mut core::ffi::c_void,
    report: extern "C" fn(*mut core::ffi::c_void, u64),
) {
    const SAMPLES_PASSED: u64 = 1;
    if first < 0 {
        return;
    }
    for cb in first..n {
        // SAFETY: cb is within the borrowed handle array.
        let base = unsafe { handles.add(cb as usize).read_unaligned() } as *const u8;
        if base.is_null() {
            continue;
        }
        let mut op = if cb == first && !stop.is_null() { stop } else { base };
        loop {
            // SAFETY: each current header is readable through END.
            let h = unsafe { op.cast::<Header>().read_unaligned() };
            if h.op == super::END || (h.size as usize) < size_of::<Header>() {
                break;
            }
            if h.op == REPORT_COUNTER {
                // SAFETY: read only the declared prefix of the two integer words.
                let [kind, addr] = unsafe { read_payload::<[u64; 2]>(op.add(8), h.size - 8) };
                // Compare all 64 bits. A report already written by the host has a high flag.
                if kind == SAMPLES_PASSED {
                    report(ctx, addr);
                }
            }
            // SAFETY: every complete non-END record is followed by another header.
            op = unsafe { op.add(h.size as usize) };
        }
    }
}

// Only fragment ordering plus texture, descriptor or ZCULL invalidation may
// overlap geometry. Unknown bits always use the full barrier path.
#[allow(unsafe_code)]
#[unsafe(no_mangle)]
extern "C" fn hos_nvn_replay_game_barrier(
    bits: i32,
    enabled: i32,
    same_full_cmd: i32,
    other_work: i32,
    unchanged_since_full: i32,
    repeat_fragment: i32,
) -> i32 {
    const FRAGMENT_ORDER: i32 = 0x02 | 0x04;
    const ALLOWED: i32 = FRAGMENT_ORDER | 0x10 | 0x40 | 0x80;
    if enabled == 0
        || bits & FRAGMENT_ORDER == 0
        || bits & !ALLOWED != 0
        || same_full_cmd == 0
        || other_work != 0
        || unchanged_since_full != 0
    {
        return 0;
    }
    1 + i32::from(repeat_fragment != 0)
}

#[repr(C)]
struct UniformGap {
    lo: u64,
    hi: u64,
    first: u64,
    lim: u64,
}

#[repr(C)]
struct UniformGaps {
    epoch: u64,
    count: u32,
    next: u32,
    entries: [UniformGap; 8],
}

impl UniformGaps {
    fn covers(&self, epoch: u64, range: UniformGap) -> bool {
        if self.epoch != epoch {
            return false;
        }
        let Some(live) = self.entries.get(..self.count as usize) else { return false };
        live.iter().any(|c| c.first == range.first && c.lim == range.lim && range.lo >= c.lo && range.hi <= c.hi)
    }
}

#[repr(C)]
struct UniformWord {
    addr: u64,
    rec: u64,
    page: u64,
    v: u32,
    on: u32,
}

#[derive(Default)]
#[repr(C)]
struct UniformProbe {
    v: u32,
    slot: u16,
    gap: u8,
    hit: u8,
}

const _: () = {
    assert!(size_of::<UniformGap>() == 32);
    assert!(size_of::<UniformGaps>() == 272 && offset_of!(UniformGaps, entries) == 16);
    assert!(size_of::<UniformWord>() == 32 && offset_of!(UniformWord, v) == 24);
    assert!(size_of::<UniformProbe>() == 8 && offset_of!(UniformProbe, hit) == 7);
};

/// # Safety
/// Both caches are initialized by replay and borrowed read-only until return.
#[allow(unsafe_code)]
#[unsafe(no_mangle)]
unsafe extern "C" fn hos_nvn_replay_ub_word(
    gaps: *const UniformGaps,
    words: *const [UniformWord; 128],
    epoch: u64,
    lim: u64,
    addr: u64,
    rec: u64,
    page: u64,
) -> UniformProbe {
    // SAFETY: the recording thread owns both arrays for the entire lookup.
    let (Some(gaps), Some(words)) = (unsafe { (gaps.as_ref(), words.as_ref()) }) else {
        return UniformProbe::default();
    };
    // Fold in the 512-byte and 64-KiB strides without losing adjacent words.
    let word = addr >> 2;
    let slot = ((word + (word >> 7) + (word >> 14)) & 127) as u16;
    let w = &words[usize::from(slot)];
    let gap = addr.checked_add(4).is_some_and(|hi| gaps.covers(epoch, UniformGap { lo: addr, hi, first: 0, lim }));
    let hit = gap && w.on != 0 && w.addr == addr && w.rec == rec && w.page == page;
    UniformProbe { v: w.v, slot, gap: gap.into(), hit: hit.into() }
}

/// # Safety
/// Replay lends its initialized thread-local cache exclusively for this call.
/// A lookup uses capacity zero. After a miss, the same thread may insert the
/// enclosing gap with its fixed capacity (one or eight) if the epoch still matches.
#[allow(unsafe_code)]
#[unsafe(no_mangle)]
unsafe extern "C" fn hos_nvn_replay_ub_gap(
    cache: *mut UniformGaps,
    epoch: u64,
    range: UniformGap,
    capacity: u32,
) -> u32 {
    // SAFETY: the renderer owns the cache and passes no other reference to it.
    let Some(cache) = (unsafe { cache.as_mut() }) else { return 0 };
    if capacity == 0 {
        return cache.covers(epoch, range).into();
    }
    if !matches!(capacity, 1 | 8) {
        return 0;
    }
    if cache.epoch != epoch {
        cache.epoch = epoch;
        cache.count = 0;
        cache.next = 0;
    }
    // The failed lookup already ruled out an identical entry.
    let Some(slot) = cache.entries.get_mut(cache.next as usize) else { return 0 };
    *slot = range;
    cache.count += u32::from(cache.count < capacity);
    cache.next = (cache.next + 1) & (capacity - 1);
    1
}

/// # Safety
/// Replay lends count initialized, disjoint destination ranges sorted by offset.
/// The returned index is used only after this borrow ends.
#[allow(unsafe_code)]
#[unsafe(no_mangle)]
unsafe extern "C" fn hos_nvn_replay_ub_slot(held: *const Range, count: usize, at: u64, size: u64) -> usize {
    if count == 0 {
        return 0;
    }
    if held.is_null() || count > isize::MAX as usize / size_of::<Range>() {
        return usize::MAX;
    }
    // SAFETY: the renderer keeps the vector alive and unchanged through this call.
    let held = unsafe { core::slice::from_raw_parts(held, count) };
    let slot = held.partition_point(|r| r.address < at);
    let (before, after) = held.split_at(slot);
    if before.last().is_some_and(|r| r.address.wrapping_add(r.size) > at)
        || after.first().is_some_and(|r| r.address < at.wrapping_add(size))
    {
        return usize::MAX;
    }
    slot
}

/// # Safety
/// The stage lends size initialized bytes of c1 until return. Empty c1 may be null.
#[allow(unsafe_code)]
#[unsafe(no_mangle)]
unsafe extern "C" fn hos_nvn_replay_inline_range(c1: *const u8, size: u64, offset: u32) -> Range {
    if c1.is_null() || size == 0 || size > isize::MAX as u64 {
        return Range { address: 0, size: 0 };
    }
    // SAFETY: the stage owns this many inline bytes for the call.
    let bytes = unsafe { core::slice::from_raw_parts(c1, size as usize) };
    let [lo, hi, len] = if offset <= u32::MAX - 8
        && let Some(tail) = bytes.get(offset as usize..)
        && let ([lo, hi, len, ..], _) = tail.as_chunks::<4>()
    {
        [*lo, *hi, *len].map(u32::from_le_bytes)
    } else {
        [offset, offset.wrapping_add(4), offset.wrapping_add(8)].map(|at| {
            bytes.get(at as usize..).and_then(|tail| tail.first_chunk::<4>()).copied().map_or(0, u32::from_le_bytes)
        })
    };
    Range { address: u64::from(lo) | (u64::from(hi) << 32), size: u64::from(len) }
}

// Each word offset wraps at 32 bits before the 64-bit bounds check.
// Leave the three ordered reads with the renderer's submitted-word cache.
#[allow(unsafe_code)]
#[unsafe(no_mangle)]
extern "C" fn hos_nvn_replay_user_words(address: u64, size: u64, offset: u32) -> u32 {
    if address == 0 {
        return 0;
    }
    if size == 0 || u64::from(offset) + 12 <= size {
        return 7;
    }
    let fits = |at: u32| u32::from(u64::from(at) + 4 <= size);
    fits(offset) | (fits(offset.wrapping_add(4)) << 1) | (fits(offset.wrapping_add(8)) << 2)
}

// A light-table header describes whole records after byte 16. Stale
// records beyond the active count may now name unrelated render targets.
#[allow(unsafe_code)]
#[unsafe(no_mangle)]
extern "C" fn hos_nvn_replay_handle_table(
    count: u32,
    first: u32,
    second: u32,
    bytes: u64,
    active: u32,
    capacity: u32,
) -> u32 {
    let stride = second.saturating_sub(first);
    if stride < 4 || first < 16 || first - 16 >= stride || capacity == 0 || active > capacity || bytes < 16 {
        return count;
    }
    // Exactly capacity records must fit, including a possible partial
    // record of padding. (capacity + 1) * stride fits in u64 for u32 inputs.
    let stride = u64::from(stride);
    let used = u64::from(capacity) * stride;
    if (used..used + stride).contains(&(bytes - 16)) { count.min(active) } else { count }
}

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

/// A clear opens a planned pass only if it writes a channel or an aspect.
/// The planner needs only masks. Replay also needs the original bits, even
/// for a zero mask, because the backend still resolves depth targets.
///
/// # Safety
/// The command lends its payload through len with initialized mask fields.
/// Non-null dst is exclusive, disjoint, and holds the matching C clear type.
#[allow(unsafe_code)]
#[unsafe(no_mangle)]
unsafe extern "C" fn hos_nvn_replay_clear(dst: *mut Byte, op: u32, payload: *const Byte, len: u32) -> i32 {
    let bytes = match op {
        state::CLEAR_COLOR => 24,
        state::CLEAR_DS => 16,
        _ => return 0,
    };
    // SAFETY: never borrow the following command or implicit alignment bytes.
    let src = if len == 0 { &[] } else { unsafe { core::slice::from_raw_parts(payload, bytes.min(len as usize)) } };
    let mask = |offset| {
        // SAFETY: both mask fields are initialized integers when present.
        src.get(offset..).map_or(0, |field| unsafe { word(field) })
    };
    if op == state::CLEAR_COLOR {
        // SAFETY: a color output has two words and four RGBA components.
        if let Some(out) = unsafe { dst.cast::<[Byte; 24]>().as_mut() } {
            copy(out, src);
        }
        i32::from(mask(4) & 0xf != 0)
    } else {
        // SAFETY: depth, depth mask, stencil and stencil mask are four words.
        if let Some(out) = unsafe { dst.cast::<[Byte; 16]>().as_mut() } {
            copy(out, src);
        }
        i32::from(mask(4) != 0 || mask(12) != 0)
    }
}

/// # Safety
/// dst is exclusive for the call. The disjoint payload is readable through
/// len bytes. The kind, first slot, vertex count and blend target byte, if present,
/// are initialized. All other data can be copied without interpreting it.
#[allow(unsafe_code)]
#[unsafe(no_mangle)]
unsafe extern "C" fn hos_nvn_replay_inputs(dst: &mut Inputs, op: u32, payload: *const Byte, len: u32) {
    // SAFETY: the caller supplies the initialized fields and available payload span.
    unsafe { apply_inputs(dst, op, core::slice::from_raw_parts(payload, len as usize)) }
}

/// # Safety
/// The input fields used for indexing are initialized as in hos_nvn_replay_inputs.
#[allow(unsafe_code)]
unsafe fn apply_inputs(dst: &mut Inputs, op: u32, src: &[Byte]) {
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

// C++ keeps the first thirteen floats and the following 35 words in two
// arrays. Compare floats numerically: opposite zeros match, identical NaNs miss.
#[repr(C)]
struct DynamicKey {
    viewport: [f32; 4],
    depth: [f32; 2],
    blend: [f32; 4],
    bias: [f32; 3],
    scissor: [u32; 4],
    reference: [u32; 2],
    value_mask: [u32; 2],
    write_mask: [u32; 2],
    target: [u32; 9],
    flags: [u32; 3],
    polygon: [u32; 5],
    formats: [u32; 8],
}

#[repr(C)]
struct DynamicArgs {
    target: [u32; 9],
    polygon: [u32; 5],
}

const _: () = {
    assert!(size_of::<DynamicKey>() == 192 && offset_of!(DynamicKey, scissor) == 52);
    assert!(offset_of!(DynamicKey, target) == 92 && offset_of!(DynamicKey, formats) == 160);
    assert!(size_of::<DynamicArgs>() == 56 && offset_of!(DynamicArgs, polygon) == 36);
};

// All lanes are live. Comparing a whole field lets the compiler use vector
// float equality without short-circuit branches between components.
#[inline]
fn same_floats<const N: usize>(a: &[f32; N], b: &[f32; N]) -> bool {
    a.iter().zip(b).fold(true, |same, (x, y)| same & (x == y))
}

/// # Safety
/// Replay lends the initialized fields of the current raster state, eight
/// native format words and an optional complete prior key. The output is
/// exclusive and disjoint. Never read unused viewports or state padding.
#[allow(unsafe_code)]
#[unsafe(no_mangle)]
unsafe extern "C" fn hos_nvn_replay_dynamic(
    next: &mut MaybeUninit<DynamicKey>,
    previous: Option<&DynamicKey>,
    raster: &Raster,
    args: &DynamicArgs,
    formats: &[u32; 8],
) -> i32 {
    // SAFETY: the four float fields and scissor contain initialized scalars
    // in the renderer's native byte order, even before the first state op.
    let (viewport, depth, blend, bias, scissor) = unsafe {
        (
            raster.viewport[0].as_ptr().cast::<[f32; 4]>().read_unaligned(),
            raster.depth.as_ptr().cast::<[f32; 2]>().read_unaligned(),
            raster.blend_color.as_ptr().cast::<[f32; 4]>().read_unaligned(),
            raster.poly_offset.as_ptr().cast::<[f32; 3]>().read_unaligned(),
            raster.scissor.as_ptr().cast::<[u32; 4]>().read_unaligned(),
        )
    };
    let flags = [raster.restart, raster.discard, raster.clamp].map(u32::from);
    // Constructing even a temporary key here made the compiler fill a
    // 192-byte stack slot on hits. Compare directly against the live fields.
    if let Some(old) = previous
        && same_floats(&old.viewport, &viewport)
        && same_floats(&old.depth, &depth)
        && same_floats(&old.blend, &blend)
        && same_floats(&old.bias, &bias)
        && old.scissor == scissor
        && old.reference == raster.reference
        && old.value_mask == raster.value_mask
        && old.write_mask == raster.write_mask
        && old.target[..8] == args.target[..8]
        && old.target[8] == args.target[8]
        && old.flags == flags
        && old.polygon == args.polygon
        && old.formats == *formats
    {
        return 1;
    }
    next.write(DynamicKey {
        viewport,
        depth,
        blend,
        bias,
        scissor,
        reference: raster.reference,
        value_mask: raster.value_mask,
        write_mask: raster.write_mask,
        target: args.target,
        flags,
        polygon: args.polygon,
        formats: *formats,
    });
    0
}

// The renderer supplies actual Vulkan image extents. Only clears clamp an
// out-of-bounds origin to the far edge. Empty scissor inputs mean full target.
#[repr(C)]
struct Rect {
    offset: [i32; 2],
    extent: [u32; 2],
}

fn scissor<const CLEAR: bool>([x, y, w, h]: [i32; 4], width: u32, height: u32) -> Rect {
    if w <= 0 || h <= 0 {
        return Rect { offset: [0; 2], extent: [width, height] };
    }
    let axis = |position: i32, length: i32, limit: u32| {
        let start = position.max(0) as u32;
        let end = (i64::from(position) + i64::from(length)).max(0) as u32;
        (if CLEAR { start.min(limit) } else { start }, end.min(limit).saturating_sub(start))
    };
    let (left, w) = axis(x, w, width);
    let (top, h) = axis(y, h, height);
    Rect { offset: [left as i32, top as i32], extent: [w, h] }
}

#[allow(unsafe_code)]
#[unsafe(no_mangle)]
extern "C" fn hos_nvn_replay_clear_rect(out: &mut MaybeUninit<Rect>, clip: &[i32; 4], width: u32, height: u32) {
    out.write(scissor::<true>(*clip, width, height));
}

// Match DynState through bias_en. Vulkan enum fields and device policy
// follow this prefix and stay with the renderer.
#[repr(C)]
struct RasterValues {
    viewport: [f32; 6],
    clip: Rect,
    blend: [f32; 4],
    reference: [u32; 2],
    value_mask: [u32; 2],
    write_mask: [u32; 2],
    bias: [f32; 3],
    enabled: u32,
}

const _: () = {
    assert!(size_of::<Rect>() == 16 && offset_of!(Rect, extent) == 8);
    assert!(size_of::<RasterValues>() == 96 && offset_of!(RasterValues, clip) == 24);
    assert!(offset_of!(RasterValues, blend) == 40 && offset_of!(RasterValues, reference) == 56);
    assert!(offset_of!(RasterValues, value_mask) == 64 && offset_of!(RasterValues, write_mask) == 72);
    assert!(offset_of!(RasterValues, bias) == 80 && offset_of!(RasterValues, enabled) == 92);
};

#[allow(unsafe_code)]
#[unsafe(no_mangle)]
extern "C" fn hos_nvn_replay_raster_values(out: &mut MaybeUninit<RasterValues>, key: &DynamicKey) {
    let [width, height, ..] = key.target;
    let [x, y, w, h] = match key.viewport {
        [_, _, w, h] if w == 0.0 && h == 0.0 => [0.0, 0.0, width as f32, height as f32],
        viewport => viewport,
    };
    let [near, far] = key.depth.map(|z| z.clamp(0.0, 1.0));
    let [slope, constant, clamp] = key.bias;
    // Negative height flips NVN's upward Y. Keep winding unchanged.
    out.write(RasterValues {
        viewport: [x, y + h, w, -h, near, far],
        clip: scissor::<false>(key.scissor.map(|v| v as i32), width, height),
        blend: key.blend,
        reference: key.reference.map(|v| v & 0xff),
        value_mask: key.value_mask.map(|v| v & 0xff),
        write_mask: key.write_mask.map(|v| v & 0xff),
        bias: [constant, clamp, slope],
        enabled: u32::from(key.polygon[4] != 0),
    });
}

/// # Safety
/// dst is exclusive. The disjoint payload is readable for len bytes. The
/// producer initializes the integer fields up to the available length.
#[allow(unsafe_code)]
#[unsafe(no_mangle)]
unsafe extern "C" fn hos_nvn_replay_raster(dst: &mut Raster, op: u32, payload: *const Byte, len: u32) {
    // SAFETY: the caller supplies the initialized fields and available payload span.
    unsafe { apply_raster(dst, op, core::slice::from_raw_parts(payload, len as usize)) }
}

/// # Safety
/// Integer fields for this op are initialized up to the available length.
#[allow(unsafe_code)]
unsafe fn apply_raster(dst: &mut Raster, op: u32, src: &[Byte]) {
    // SAFETY: read only these fields, zero-extending any that are incomplete.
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

/// # Safety
/// The two state windows are exclusive and disjoint from the recording. It is
/// readable through limit or the retained END header. Each command follows
/// the same initialization rules as its scalar decoder.
#[allow(unsafe_code)]
#[unsafe(no_mangle)]
unsafe extern "C" fn hos_nvn_replay_state_run(
    inputs: &mut Inputs,
    raster: &mut Raster,
    stream: *const u8,
    limit: usize,
) -> usize {
    const PREFIX: usize = size_of::<Header>();
    let mut offset = 0;
    while limit - offset >= PREFIX {
        // SAFETY: the next header fits, even if it is the final END sentinel.
        let p = unsafe { stream.add(offset) };
        let h = unsafe { p.cast::<Header>().read_unaligned() };
        let size = h.size as usize;
        if size < PREFIX || size > limit - offset {
            break;
        }
        // SAFETY: pass only the bytes of this record. The scalar decoders
        // handle short payloads and copy padding without interpreting it.
        let payload = || unsafe { core::slice::from_raw_parts(p.add(PREFIX).cast(), size - PREFIX) };
        match h.op {
            state::BIND_STATE | BIND_VATTR | BIND_VSTREAM | BIND_VBUF => unsafe {
                apply_inputs(inputs, h.op, payload())
            },
            state::VIEWPORTS
            | state::SCISSOR
            | state::DEPTH_RANGE
            | state::STENCIL
            | state::POLY_OFFSET
            | state::BLEND_COLOR
            | state::PRIMITIVE_RESTART
            | state::DEPTH_CLAMP
            | state::RASTER_DISCARD
            | state::RENDER_ENABLE
            | textures::COPY_STRIDE => unsafe { apply_raster(raster, h.op, payload()) },
            _ => break,
        }
        offset += size;
    }
    offset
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

/// # Safety
/// T is an integer record. Its first min(len, sizeof T) bytes are readable.
#[allow(unsafe_code)]
pub(super) unsafe fn read_payload<T: Copy>(payload: *const u8, len: u32) -> T {
    let n = size_of::<T>().min(len as usize);
    // SAFETY: exclude alignment bytes even if the header counts them.
    let src = if n == 0 { &[] } else { unsafe { core::slice::from_raw_parts(payload, n) } };
    // SAFETY: every bit pattern is a valid integer record.
    unsafe { read_padded(src) }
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

fn invalidate_handles(generation: &mut u64, stages: &mut [u64; STAGES]) {
    *generation = generation.wrapping_add(1);
    stages.fill(*generation);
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
        invalidate_handles(generation, stages);
        return -1;
    }
    // SAFETY: the record holds initialized integers and inline handle data.
    let (bind, data) = array_bind(unsafe { core::slice::from_raw_parts(payload, len as usize) });
    bind_handles(dst, generation, stages, op, bind, data);
    bind.fields[0]
}

#[inline]
fn bind_handles(dst: &mut Handles, generation: &mut u64, stages: &mut [u64; STAGES], op: u32, bind: Bind, data: &[u8]) {
    let [stage, first, count, _] = bind.fields;
    let Some(stamp) = stages.get_mut(stage as usize) else { return };
    let row: &mut [u64] = match op {
        BIND_TEX => &mut dst.textures[stage as usize],
        BIND_SAMP => &mut dst.samplers[stage as usize],
        BIND_IMG => &mut dst.images[stage as usize],
        _ => return,
    };
    if let Some(slots) = row.get_mut(first as usize..) {
        let n = (count.clamp(0, 32) as usize).min(slots.len());
        if set_handles(&mut slots[..n], data) != 0 {
            *generation = generation.wrapping_add(1);
            *stamp = *generation;
        }
    }
}

// Both kinds of run stop before a stage diagnostic or a truncated handle.
// SAFETY: p points to a complete handle record of size bytes.
#[allow(unsafe_code)]
#[inline]
unsafe fn run_handle(
    dst: &mut Handles,
    generation: &mut u64,
    stages: &mut [u64; STAGES],
    op: u32,
    p: *const u8,
    size: usize,
) -> bool {
    const PREFIX: usize = size_of::<Record<Bind>>();
    if size < PREFIX {
        return false;
    }
    // SAFETY: the prefix fits. Only submitted data is borrowed, never bind.src.
    let bind = unsafe { p.add(size_of::<Header>()).cast::<Bind>().read_unaligned() };
    let [stage, _, count, _] = bind.fields;
    let bytes = count.clamp(0, 32) as usize * size_of::<u64>();
    if stage >= STAGES as i32 || bytes > size - PREFIX {
        return false;
    }
    let data = unsafe { core::slice::from_raw_parts(p.add(PREFIX), bytes) };
    bind_handles(dst, generation, stages, op, bind, data);
    true
}

/// # Safety
/// The queue's three exclusive state regions are disjoint from one another
/// and the recording. Records are readable up to limit or through the END
/// header of a retained handle. Handle records have initialized inline data.
/// A pool start means the caller has flushed any pending mesh batch.
#[allow(unsafe_code)]
#[unsafe(no_mangle)]
unsafe extern "C" fn hos_nvn_replay_handle_run(
    dst: &mut Handles,
    generation: &mut u64,
    stages: &mut [u64; STAGES],
    stream: *const u8,
    limit: usize,
) -> usize {
    let mut pool_start = false;
    let mut offset = 0;
    while limit - offset >= size_of::<Header>() {
        // SAFETY: even with an unbounded limit only the header is read at END.
        let p = unsafe { stream.add(offset) };
        let h = unsafe { p.cast::<Header>().read_unaligned() };
        let size = h.size as usize;
        if size > limit - offset {
            break;
        }
        if !matches!(h.op, BIND_TEX | BIND_SAMP | BIND_IMG) {
            // A bind start can still have pending draws. Stop before the
            // first pool so replay can flush them. No bind queues new draws.
            if !matches!(h.op, SET_TEX_POOL | SET_SAMP_POOL)
                || (offset != 0 && !pool_start)
                || size != size_of::<Record<*const ()>>()
            {
                break;
            }
            pool_start = true;
            invalidate_handles(generation, stages);
            offset += size;
            continue;
        }
        // SAFETY: size fits the remaining stream and this is a handle op.
        if !unsafe { run_handle(dst, generation, stages, h.op, p, size) } {
            break;
        }
        offset += size;
    }
    offset
}

#[repr(C)]
struct Buffers {
    uniform: [[Buffer; 16]; STAGES],
    storage: [[Buffer; 16]; STAGES],
}

const _: () = {
    assert!(offset_of!(Buffers, storage) == 3072 && size_of::<Buffers>() == 6144);
};

impl Buffers {
    fn row(&mut self, storage: bool, stage: i32) -> Option<&mut [Buffer; 16]> {
        let table = if storage { &mut self.storage } else { &mut self.uniform };
        table.get_mut(stage as usize)
    }

    fn bind(&mut self, storage: bool, next: Buffer) -> bool {
        let Some(row) = self.row(storage, next.stage) else { return false };
        let Some(slot) = row.get_mut(next.index as usize) else { return false };
        if *slot == next {
            return false;
        }
        *slot = next;
        true
    }
}

/// # Safety
/// The queue lends disjoint, exclusive tables and generation counters. The
/// separate recording is readable to limit, or through END for an unbounded
/// handle. Immediate binds and the submitted ranges of array binds are
/// initialized. The guest address is never followed.
#[allow(unsafe_code)]
#[unsafe(no_mangle)]
unsafe extern "C" fn hos_nvn_replay_buffer_run(
    dst: &mut Buffers,
    generation: &mut u64,
    storage_gen: &mut [u64; STAGES],
    uniform_gen: &mut [u64; STAGES],
    stream: *const u8,
    limit: usize,
) -> usize {
    if limit < size_of::<Record<Buffer>>() {
        return 0;
    }
    // Earlier renderers enter on immediate binds only. Keep their stop
    // before deferred diagnostics. An array start opts into mixed runs.
    // SAFETY: the first opcode fits, including at a retained END sentinel.
    unsafe {
        if stream.cast::<u32>().read_unaligned() == BIND_BUFS {
            buffer_run::<true>(dst, generation, storage_gen, uniform_gen, stream, limit)
        } else {
            buffer_run::<false>(dst, generation, storage_gen, uniform_gen, stream, limit)
        }
    }
}

/// A submitted array can be followed by handles and more buffer binds.
/// Pools require the renderer to flush pending draws, even in a mixed run.
///
/// # Safety
/// The caller lends both sets of disjoint slots and stamps exclusively.
/// The separate recording meets the buffer_run and handle_run contracts.
#[allow(unsafe_code)]
#[unsafe(no_mangle)]
unsafe extern "C" fn hos_nvn_replay_descriptor_run(
    buffers: &mut Buffers,
    handles: &mut Handles,
    generation: &mut u64,
    storage_gen: &mut [u64; STAGES],
    uniform_gen: &mut [u64; STAGES],
    tex_gen: &mut [u64; STAGES],
    stream: *const u8,
    limit: usize,
) -> usize {
    // SAFETY: all six regions are disjoint and the stream is retained.
    unsafe {
        walk_buffers::<true>(buffers, generation, storage_gen, uniform_gen, stream, limit, Some((handles, tex_gen)))
    }
}

// Keep the immediate-only loop free of the array decoder's stack frame.
// The same calling convention lets either specialization be a tail call.
#[allow(unsafe_code)]
#[inline(never)]
unsafe extern "C" fn buffer_run<const ARRAYS: bool>(
    dst: &mut Buffers,
    generation: &mut u64,
    storage_gen: &mut [u64; STAGES],
    uniform_gen: &mut [u64; STAGES],
    stream: *const u8,
    limit: usize,
) -> usize {
    // SAFETY: same stream and slots. Older callers never lend handle slots.
    unsafe { walk_buffers::<ARRAYS>(dst, generation, storage_gen, uniform_gen, stream, limit, None) }
}

#[allow(unsafe_code)]
#[inline(always)]
unsafe fn walk_buffers<const ARRAYS: bool>(
    dst: &mut Buffers,
    generation: &mut u64,
    storage_gen: &mut [u64; STAGES],
    uniform_gen: &mut [u64; STAGES],
    stream: *const u8,
    limit: usize,
    mut handles: Option<(&mut Handles, &mut [u64; STAGES])>,
) -> usize {
    const SIZE: usize = size_of::<Record<Buffer>>();
    const PREFIX: usize = size_of::<Record<Bind>>();
    const _: () = assert!(SIZE == PREFIX);
    let mut offset = 0;
    while limit - offset >= SIZE {
        // SAFETY: check the header first. An END can have only eight bytes.
        let p = unsafe { stream.add(offset) };
        let h = unsafe { p.cast::<Header>().read_unaligned() };
        let size = h.size as usize;
        let (storage, stage, changed) = if size == SIZE && matches!(h.op, BIND_UBO | BIND_SSBO) {
            // SAFETY: a full record fits. Buffer contains only integers.
            let next = unsafe { p.add(size_of::<Header>()).cast::<Buffer>().read_unaligned() };
            if next.stage >= STAGES as i32 {
                break; // Let the scalar path log this stage in stream order.
            }
            let storage = h.op == BIND_SSBO;
            (storage, next.stage, u64::from(dst.bind(storage, next)))
        } else if ARRAYS && h.op == BIND_BUFS {
            if size < PREFIX || size > limit - offset {
                break;
            }
            // SAFETY: the complete prefix fits. Bind contains only integers.
            let bind = unsafe { p.add(size_of::<Header>()).cast::<Bind>().read_unaligned() };
            let [ssbo, stage, first, count] = bind.fields;
            if !(0..=16).contains(&count) || stage >= STAGES as i32 || size != PREFIX + bind.bytes(BIND_BUFS) {
                break;
            }
            // SAFETY: the exact number of submitted ranges fits this record.
            let data = unsafe { core::slice::from_raw_parts(p.add(PREFIX), size - PREFIX) };
            let changed =
                dst.row(ssbo != 0, stage).map_or(0, |row| set_buffers(row, stage, first, data.as_chunks::<16>().0));
            (ssbo != 0, stage, changed)
        } else if matches!(h.op, BIND_TEX | BIND_SAMP | BIND_IMG) {
            let Some((slots, stamps)) = handles.as_mut() else { break };
            // SAFETY: bound the entire handle record before reading its prefix.
            if size > limit - offset || !unsafe { run_handle(slots, generation, stamps, h.op, p, size) } {
                break;
            }
            offset += size;
            continue;
        } else {
            break;
        };
        if changed != 0 {
            *generation = generation.wrapping_add(changed);
            let stamps = if storage { &mut *storage_gen } else { &mut *uniform_gen };
            stamps[stage as usize] = *generation;
        }
        offset += size;
    }
    offset
}

// Only scalar replay accepts short records. Zero-fill a partial range and
// all remaining ranges as the C++ payload copy does.
#[cold]
#[inline(never)]
fn short_ranges(row: &mut [Buffer; 16], stage: i32, first: i32, count: usize, data: &[u8]) -> u64 {
    let mut padded = [[0; 16]; 16];
    padded.as_flattened_mut()[..data.len()].copy_from_slice(data);
    set_buffers(row, stage, first, &padded[..count])
}

fn set_buffers(row: &mut [Buffer; 16], stage: i32, first: i32, ranges: &[[u8; 16]]) -> u64 {
    // Negative starts skip source ranges. Zip clips at the last valid slot.
    let skip = first.saturating_neg().max(0) as usize;
    let base = first.max(0) as usize;
    let Some(slots) = row.get_mut(base..) else { return 0 };
    let Some(ranges) = ranges.get(skip..) else { return 0 };
    let mut changed = 0;
    for (i, (slot, bytes)) in slots.iter_mut().zip(ranges).enumerate() {
        let index = (base + i) as i32;
        let bits = u128::from_le_bytes(*bytes);
        let range = Range { address: bits as u64, size: (bits >> 64) as u64 };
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
    let (storage, stage, changed) = match op {
        BIND_BUFS => {
            let (bind, data) = array_bind(src);
            let [ssbo, stage, first, count] = bind.fields;
            let Some(row) = dst.row(ssbo != 0, stage) else { return -1 };
            let count = count.clamp(0, 16) as usize;
            let changed = match data.as_chunks::<16>().0.get(..count) {
                Some(ranges) => set_buffers(row, stage, first, ranges),
                None => short_ranges(row, stage, first, count, data),
            };
            (ssbo != 0, stage, changed)
        }
        BIND_UBO | BIND_SSBO => {
            // SAFETY: every bit pattern of the integer-only payload is valid.
            let next: Buffer = unsafe { read_padded(src) };
            let storage = op == BIND_SSBO;
            (storage, next.stage, u64::from(dst.bind(storage, next)))
        }
        _ => return -1,
    };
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
        let mut src = [[0; 16]; 16];
        for (i, bytes) in src.iter_mut().enumerate() {
            bytes[..8].copy_from_slice(&(u64::MAX - i as u64 * 0x100).to_le_bytes());
            bytes[8..].copy_from_slice(&(i as u64 + 1).to_le_bytes());
        }
        let writes: u64 = (0..128).map(|_| set_buffers(&mut row, 5, 0, &src)).sum();
        assert_eq!(writes, 16);
        src[15][15] ^= 0x80;
        assert_eq!(set_buffers(&mut row, 5, 0, &src), 1);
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
