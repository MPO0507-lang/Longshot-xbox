//! NVN inputs to shader translation. The builder includes this module in
//! the shader stamp so independent replay changes can reuse cached programs.

use super::{Buffer, Byte, Range, STAGES, word};
use core::ffi::c_void;
use core::mem::{MaybeUninit, offset_of};

type Control = [u8; 0xd8];
const MAX_AREA: u32 = 16 << 20;

#[repr(C)]
struct VertexFormats {
    vk: [u8; 256],
    kind: [u8; 256],
}

const _: () = assert!(size_of::<VertexFormats>() == 512 && offset_of!(VertexFormats, kind) == 256);

// Keep the vertex and shader choices in the same stamped module. Image
// formats have different widening rules. Unset attributes read float zeros
// from binding 15, with the fourth component set to one.
static VERTEX_FORMATS: VertexFormats = {
    // VkFormat IDs in NVN order. Each row has four 8-bit, five 16-bit
    // and three 32-bit formats. The last two of each group are UINT, SINT.
    let rows = [
        [9, 10, 13, 14, 76, 70, 71, 74, 75, 100, 98, 99],    // R
        [16, 17, 20, 21, 83, 77, 78, 81, 82, 103, 101, 102], // RG
        [23, 24, 27, 28, 90, 84, 85, 88, 89, 106, 104, 105], // RGB
        [37, 38, 41, 42, 97, 91, 92, 95, 96, 109, 107, 108], // RGBA
    ];
    let mut vk = [0; 256]; // VK_FORMAT_UNDEFINED
    let mut kind = [0; 256]; // Shader::AttributeType::Float
    let mut i = 0;
    while i < 48 {
        vk[1 + i] = rows[i / 12][i % 12];
        i += 1;
    }
    vk[0x3d] = 64; // RGB10A2
    vk[0x3e] = 68; // RGB10A2UI
    vk[0x3f] = 122; // R11G11B10F
    vk[0x69] = 65; // RGB10A2SN
    vk[0x6a] = 69; // RGB10A2I
    vk[0x6d] = 37; // RGBX8
    vk[0x99] = 44; // BGRX8
    vk[0x9a] = 44; // BGRA8

    // UI2F / I2F keep integer fetches even for 32-bit inputs. The shader
    // does the conversion. Packed RGB10A2 has a non-adjacent signed code.
    i = 0;
    while i < 13 {
        let u = if i == 12 { 0x3e } else { 12 * (i / 3) + [3, 8, 11][i % 3] };
        let s = if i == 12 { 0x6a } else { u + 1 };
        let scaled = if i == 12 { 0x6b } else { 0x51 + 2 * i };
        kind[u] = 2; // UnsignedInt
        kind[s] = 1; // SignedInt
        vk[scaled] = vk[u];
        vk[scaled + 1] = vk[s];
        kind[scaled] = 4; // UnsignedScaled
        kind[scaled + 1] = 3; // SignedScaled
        i += 1;
    }
    VertexFormats { vk, kind }
};

#[allow(unsafe_code)]
#[unsafe(no_mangle)]
extern "C" fn hos_nvn_replay_vertex_formats() -> &'static VertexFormats {
    &VERTEX_FORMATS
}

fn control_word(ctl: &Control, at: usize) -> u32 {
    u32::from_le_bytes([ctl[at], ctl[at + 1], ctl[at + 2], ctl[at + 3]])
}

#[allow(unsafe_code)]
#[unsafe(no_mangle)]
extern "C" fn hos_nvn_replay_stage_end(ctl: &Control) -> u32 {
    let word = |at| control_word(ctl, at);
    let len = word(0x38);
    let end = word(0x44);
    let stage = u16::from_le_bytes([ctl[0x56], ctl[0x57]]);
    if word(0) != 0x9876_1234 || len == 0 || end > MAX_AREA || word(0x40) > end || len > end || stage > 7 {
        return 0;
    }
    end
}

/// # Safety
/// The caller lends a complete control and the validated, readable area
/// until return. No pointers survive in the key or the translated stage.
#[allow(unsafe_code)]
#[unsafe(no_mangle)]
unsafe extern "C" fn hos_nvn_replay_code_key(ctl: &Control, area: *const u8, end: u32) -> u64 {
    if area.is_null() || end == 0 || end > MAX_AREA {
        return 0;
    }
    // SAFETY: the live read succeeded or the seed record bounded this span.
    let area = unsafe { core::slice::from_raw_parts(area, end as usize) };
    let mix = |h: u64, &byte: &u8| (h ^ u64::from(byte)).wrapping_mul(0x100_0000_01b3);
    let key = ctl.iter().fold(0xcbf2_9ce4_8422_2325, mix);
    area.iter().fold(key, mix)
}

#[derive(Default)]
#[repr(C)]
struct StageInfo {
    length: u32,
    c1: u32,
    local: [u32; 3],
    shared_memory: u32,
    local_memory: u32,
    rejected_local: u32,
    prim_at: u32,
    stage: u16,
    mesh_threads: u16,
    payload_bytes: u16,
    max_primitives: u16,
    max_vertices: u16,
    topology: u8,
    early: u8,
}

const _: () = {
    assert!(size_of::<StageInfo>() == 48);
    assert!(offset_of!(StageInfo, stage) == 36 && offset_of!(StageInfo, early) == 47);
};

/// # Safety
/// The caller lends a complete control and its initialized area of end
/// bytes. Only the mesh stage can name a per-primitive geometry header.
#[allow(unsafe_code)]
#[unsafe(no_mangle)]
unsafe extern "C" fn hos_nvn_replay_stage_info(ctl: &Control, area: *const u8, end: u32) -> StageInfo {
    let word = |at| control_word(ctl, at);
    let half = |at: usize| u16::from_le_bytes([ctl[at], ctl[at + 1]]);
    let mut info =
        StageInfo { length: word(0x38), c1: word(0x40), stage: half(0x56), prim_at: u32::MAX, ..StageInfo::default() };
    match info.stage {
        1 => info.early = u8::from(ctl[0x5b] != 0),
        5 => {
            info.local = [word(0x58), word(0x5c), word(0x60)];
            info.shared_memory = word(0x64);
            let local = word(0x68);
            // The console's per-warp size cross-checks its per-thread spill space.
            if local <= 64 << 10 && local * 32 == word(0x50) {
                info.local_memory = local;
            } else {
                info.rejected_local = local;
            }
        }
        6 | 7 => {
            info.mesh_threads = half(0x58);
            info.payload_bytes = half(0x5a);
            info.topology = ctl[0x5f];
            info.max_primitives = half(0x60);
            info.max_vertices = half(0x62);
            let at = word(0x64);
            let size = word(0x68);
            // The entire declared range must fit even though only 80 bytes are copied.
            if info.stage == 7 && !area.is_null() && end <= MAX_AREA && size >= 80 && at <= end && size <= end - at {
                // SAFETY: the first four bytes fit in the validated range. Seed offsets may be unaligned.
                let tag = unsafe { area.add(at as usize).cast::<u32>().read_unaligned() };
                let tag = u32::from_le(tag);
                if tag & 0x1f == 1 && (tag >> 10) & 0xf == 4 {
                    info.prim_at = at;
                }
            }
        }
        _ => {}
    }
    info
}

// NVN2 mesh control words use 1 for points and 3 for triangles. The two
// output limits can be reversed, so size both maps for the larger count.
// The task words are zero for a mesh stage without a task stage.
#[allow(unsafe_code)]
#[unsafe(no_mangle)]
extern "C" fn hos_nvn_mesh_registers(
    out: &mut [u32; 3],
    topology: u32,
    max_vertices: u32,
    max_primitives: u32,
    mesh_threads: u32,
    task_threads: u32,
    payload_bytes: u32,
) {
    let primitive = match topology {
        1 => 0,
        3 => 4,
        other => other & 0xf,
    };
    let limit = max_vertices.max(max_primitives).min(0x100);
    let lines = (payload_bytes.wrapping_add(127) / 128).min(0x1ff);
    *out = [
        primitive | (limit << 4) | (limit << 13),
        mesh_threads.min(0x3f) << 20,
        task_threads.min(0x3f) | (lines << 12) | (lines << 22),
    ];
}

// A prepared variant may ignore only differences that leave its translated
// image type and sampling instructions unchanged. The renderer supplies the
// instruction metadata. The table contains no bindings or program pointers.
#[repr(C)]
struct AnswerMaps {
    dim: [u8; 128],
    channels: [[u8; 2]; 2],
    force_uint: [[u8; 8]; 2],
    view_type: [u8; 9],
    image_format: [u8; 8],
}

#[allow(unsafe_code)]
#[unsafe(export_name = "hos_nvn_answer_maps")]
static ANSWER_MAPS: AnswerMaps = {
    assert!(size_of::<AnswerMaps>() == 165);
    assert!(offset_of!(AnswerMaps, channels) == 128 && offset_of!(AnswerMaps, force_uint) == 132);
    assert!(offset_of!(AnswerMaps, view_type) == 148 && offset_of!(AnswerMaps, image_format) == 157);
    // A fixed instruction type normally supplants the bound dimension. The
    // translator rewrites buffer fetches and rectangle samples separately.
    let mut dim = [1; 128];
    dim[7] = 0; // Buffer
    dim[8] = 0; // Color2DRect
    // A float depth sampler accepts either integer bit. All other combinations
    // retain it. Indexed by [is_depth][is_integer].
    let channels = [[0xff, 0xff], [0x7f, 0xff]];
    // TextureType -> VkImageViewType. Buffer and rectangle use the 2D default.
    let view_type = [0, 4, 1, 5, 2, 3, 6, 1, 1];
    // ImageFormat -> VkFormat: typeless, R8 U/S, R16 U/S, R32/RG32/RGBA32 U.
    // The renderer checks the shader enum indices at compile time.
    let image_format = [0, 13, 14, 74, 75, 98, 101, 107];
    // Only integer images with a UINT view force the translated answer.
    let mut force_uint = [[0; 8]; 2];
    let mut i = 0;
    while i < image_format.len() {
        if matches!(image_format[i], 13 | 74 | 98 | 101 | 107) {
            force_uint[1][i] = 0x80;
        }
        i += 1;
    }
    AnswerMaps { dim, channels, force_uint, view_type, image_format }
};

#[repr(C)]
struct Answer {
    stage: u16,
    desc: u16,
    kind: u8,
    image: u8,
}

const _: () = {
    assert!(size_of::<Answer>() == 6 && align_of::<Answer>() == 2);
    assert!(offset_of!(Answer, stage) == 0 && offset_of!(Answer, desc) == 2);
    assert!(offset_of!(Answer, kind) == 4 && offset_of!(Answer, image) == 5);
};

/// # Safety
/// The renderer lends count contiguous Program::Answer entries. If packed is
/// non-null, it lends count separate writable u32 slots for the same duration.
#[allow(unsafe_code)]
#[unsafe(no_mangle)]
unsafe extern "C" fn hos_nvn_portable_answers(
    answers: *const c_void,
    count: usize,
    generated_stage: usize,
    packed: *mut u32,
) -> u64 {
    if count == 0 {
        return 0;
    }
    // SAFETY: both sides check the entry layout. The vector stays immutable.
    let answers = unsafe { core::slice::from_raw_parts(answers.cast::<Answer>(), count) };
    let mut words = if packed.is_null() {
        None
    } else {
        // SAFETY: this optional output is disjoint from the vector and sized by the caller.
        Some(unsafe { core::slice::from_raw_parts_mut(packed.cast::<MaybeUninit<u32>>(), count) })
    };
    let mut hash = 0u64;
    for (i, a) in answers.iter().enumerate() {
        // The extra vertex stage in the mesh fallback asks no questions.
        // Only later stages move. Hash all stage bits before packing just four.
        let stage = a.stage - u16::from(usize::from(a.stage) > generated_stage);
        let image = u8::from(a.image != 0);
        let key = (u64::from(stage) << 32) | (u64::from(a.desc) << 16) | (u64::from(a.kind) << 1) | u64::from(image);
        hash = (hash ^ key).wrapping_mul(1_099_511_628_211);
        if let Some(words) = &mut words {
            let slot = (u32::from(stage) << 28) | (u32::from(a.desc) << 12);
            words[i].write(slot | (u32::from(image) << 8) | u32::from(a.kind));
        }
    }
    hash
}

// These numbers are part of the persisted shader answer. vk_shader.cpp
// checks the renderer's texture type enum against the same encoding.
#[allow(unsafe_code)]
#[unsafe(no_mangle)]
extern "C" fn hos_nvn_replay_texture_answer(target: i32, vk: u32) -> u8 {
    let kind = match target {
        0 => 0,     // 1D
        3 => 1,     // 1D array
        4 | 6 => 3, // 2D array, including multisample
        2 => 4,     // 3D
        8 => 5,     // cube
        9 => 6,     // cube array
        10 => 7,    // buffer
        7 => 8,     // rectangle
        _ => 2,     // 2D
    };
    // The existing shader rule includes S8 and packed RGB10A2_UINT. It
    // excludes three-channel integer formats and combined depth/stencil.
    let integer = matches!(
        vk,
        13 | 14 | 20 | 21 | 41 | 42 | 68 | 74 | 75 | 81 | 82 | 95 | 96 | 98 | 99 | 101 | 102 | 107 | 108 | 127
    );
    kind | (u8::from(integer) << 7)
}

#[repr(C)]
struct PoolBounds {
    lo: u64,
    hi: u64,
}

#[repr(C)]
struct PointerTable {
    entries: [Range; 3],
}

// Keep the first 32 distinct unbound pointers in binding order, then sort.
// Submitted reads update capture tracking even when the candidate array is full.
#[allow(unsafe_code)]
#[unsafe(no_mangle)]
extern "C" fn hos_nvn_replay_pointer_table(
    storage: &[Buffer; 16],
    stage: i32,
    limit: u32,
    read: extern "C" fn(u64, *mut core::ffi::c_void, u64) -> i32,
    guest: extern "C" fn(u64) -> u64,
    pool: extern "C" fn(u64) -> PoolBounds,
) -> PointerTable {
    let mut found = [0; 32];
    let mut count = 0;
    for binding in storage {
        let Range { address, size } = binding.range;
        if address == 0 || !(1..=256).contains(&size) {
            continue;
        }
        let mut words = [0_u64; 32];
        if read(address, words.as_mut_ptr().cast(), size & !7) == 0 || count == found.len() {
            continue;
        }
        for &v in &words[..size as usize / 8] {
            if v & 3 != 0 || !(1 << 32..1 << 40).contains(&v) || guest(v) == 0 {
                continue;
            }
            let bound = storage.iter().any(|b| {
                let Range { address, size } = b.range;
                address != 0 && address <= v && v < address.wrapping_add(size)
            });
            if !bound && !found[..count].contains(&v) {
                found[count] = v;
                count += 1;
                if count == found.len() {
                    break;
                }
            }
        }
    }
    let found = &mut found[..count];
    found.sort_unstable();
    let mut entries = [Range { address: 0, size: 0 }; 3];
    let mut regions = 0;
    let mut remaining = found.iter().copied().peekable();
    while let Some(first) = remaining.next() {
        let PoolBounds { lo, hi } = pool(first);
        if hi == 0 {
            continue;
        }
        entries[regions] = if matches!(stage, 5..=7) {
            // Compute, task and mesh follow nested pointers far past the first record.
            if hi <= lo || entries[..regions].iter().any(|r| r.address == lo) {
                continue;
            }
            Range { address: lo, size: (hi - lo).min(u64::from(limit & !255)) }
        } else {
            let mut last = first;
            while let Some(next) = remaining.next_if(|&v| v < hi && v - first < (64 << 20)) {
                last = next;
            }
            Range { address: first, size: (last + (1 << 20)).min(hi).wrapping_sub(first) }
        };
        regions += 1;
        if regions == entries.len() {
            break;
        }
    }
    PointerTable { entries }
}

#[derive(Clone, Copy)]
#[repr(C)]
struct ComputeLayout {
    ubo: u32,
    ssbo: u32,
    tex: u32,
    img: u32,
    push: u32,
}

#[repr(C)]
struct ComputePointers {
    ubo_begin: u32,
    ubo_end: u32,
    ssbo_begin: u32,
    ssbo_end: u32,
}

// The control window starts at 0x58. The declared UBO count positions the
// SSBO table even when the renderer can bind only its first sixteen slots.
#[allow(unsafe_code)]
#[unsafe(no_mangle)]
extern "C" fn hos_nvn_replay_control_layout(c: &[u8; 0x60], pointers: Option<&mut ComputePointers>) -> ComputeLayout {
    let layout = ComputeLayout {
        ubo: c[0xb1 - 0x58].into(),
        ssbo: c[0xb2 - 0x58].into(),
        tex: c[0xb3 - 0x58].into(),
        img: c[0xb6 - 0x58].into(),
        push: (u32::from(c[0xa9 - 0x58]) * 4).next_multiple_of(16),
    };
    if let Some(out) = pointers {
        let ubo_begin = 0x10 + layout.push;
        let ssbo_begin = ubo_begin + 16 * layout.ubo;
        *out = ComputePointers {
            ubo_begin,
            ubo_end: ubo_begin + 16 * layout.ubo.min(16),
            ssbo_begin,
            ssbo_end: ssbo_begin + 16 * layout.ssbo.min(16),
        };
    }
    layout
}

#[repr(C)]
struct BankSource<'a> {
    uniform: &'a [Buffer; 16],
    storage: &'a [Buffer; 16],
    textures: &'a [u64; 128],
    images: &'a [u64; 32],
    grid: &'a [u32; 3],
    push: &'a [Byte; 1024],
    pointers: Option<&'a [Range; 3]>,
    push_n: u32,
    layout: ComputeLayout,
}

const _: () = {
    assert!(size_of::<PoolBounds>() == 16 && size_of::<PointerTable>() == 48);
    assert!(size_of::<ComputeLayout>() == 20 && size_of::<ComputePointers>() == 16);
    assert!(size_of::<BankSource>() == 80 && offset_of!(BankSource, layout) == 60);
};

// Only the prefix used by the shader is uploaded. Consume consecutive
// regions once, including any padding, without clearing the entire bank.
fn bank_span<'a>(rest: &mut &'a mut [Byte], bytes: usize) -> &'a mut [Byte] {
    let remaining = core::mem::take(rest);
    let (span, next) = remaining.split_at_mut(remaining.len().min(bytes));
    *rest = next;
    span
}

fn bank_slots<const N: usize>(dst: &mut [Byte], mut values: impl Iterator<Item = [u8; N]>) {
    let (slots, tail) = dst.as_chunks_mut::<N>();
    for slot in slots {
        *slot = values.next().unwrap_or([0; N]).map(Byte::new);
    }
    if !tail.is_empty() {
        let last = values.next().unwrap_or([0; N]).map(Byte::new);
        tail.copy_from_slice(&last[..tail.len()]);
    }
}

fn bank_range(range: Range) -> [u8; 16] {
    // Two address words, the low size word, then a reserved zero word.
    (u128::from(range.address) | (u128::from(range.size as u32) << 64)).to_le_bytes()
}

// Task and mesh do not follow the graphics table stride.
const STORAGE_BASES: [usize; STAGES] = [0x110, 0x510, 0x410, 0x210, 0x310, 0, 0x670, 0x770];

fn range_word(range: Range, offset: usize) -> u32 {
    match offset & 15 {
        0 => range.address as u32,
        4 => (range.address >> 32) as u32,
        8 => range.size as u32,
        _ => 0,
    }
}

const fn handle_word(textures: &[u64; 128], images: &[u64; 32], samplers: &[u64; 128], off: usize) -> u32 {
    if off & 7 != 0 {
        return 0;
    }
    match off {
        0x020..0x120 => textures[(off - 0x020) / 8] as u32,
        0x120..0x168 => images[(off - 0x120) / 8] as u32,
        0x168..0x568 => textures[(off - 0x168) / 8] as u32,
        0x568..0x968 => samplers[(off - 0x568) / 8] as u32,
        _ => 0,
    }
}

#[repr(C)]
struct MemoMaps {
    ssbo_base: [u32; STAGES],
    handles: [u16; 0xa00 / 8],
}

// Evaluate the actual c2 decoder on tagged slots at compile time. The
// descriptor memo reads the current bindings, never cached handle values.
#[allow(unsafe_code)]
#[unsafe(export_name = "hos_nvn_memo_maps")]
static MEMO_MAPS: MemoMaps = {
    const fn tagged<const N: usize>(source: u64) -> [u64; N] {
        let mut slots = [0; N];
        let mut i = 0;
        while i < N {
            slots[i] = (source << 8) | i as u64;
            i += 1;
        }
        slots
    }

    assert!(size_of::<MemoMaps>() == 672);
    assert!(offset_of!(MemoMaps, ssbo_base) == 0 && offset_of!(MemoMaps, handles) == 32);
    let mut ssbo_base = [0; STAGES];
    let mut stage = 0;
    while stage < STAGES {
        ssbo_base[stage] = STORAGE_BASES[stage] as u32;
        stage += 1;
    }
    let textures = tagged(1);
    let images = tagged(2);
    let samplers = tagged(3);
    let mut handles = [0; 0xa00 / 8];
    let mut slot = 0;
    while slot < handles.len() {
        handles[slot] = handle_word(&textures, &images, &samplers, slot * 8) as u16;
        slot += 1;
    }
    MemoMaps { ssbo_base, handles }
};

#[allow(unsafe_code)]
#[unsafe(no_mangle)]
extern "C" fn hos_nvn_replay_handle_pair(
    textures: &[u64; 128],
    images: &[u64; 32],
    samplers: &[u64; 128],
    first: u32,
    second: u32,
    left: u32,
    right: u32,
) -> u32 {
    if left >= 32 || right >= 32 {
        return 0;
    }
    let word = |off: u32| handle_word(textures, images, samplers, off as usize);
    (word(first) << left) | (word(second) << right)
}

/// # Safety
/// The renderer lends the same stage arrays as the bulk uploads. The
/// first min(push_n, 1024) push bytes must be initialized.
#[allow(unsafe_code)]
#[unsafe(no_mangle)]
unsafe extern "C" fn hos_nvn_replay_bank_word(
    bank: i32,
    stage: i32,
    offset: u32,
    src: &BankSource<'_>,
    samplers: &[u64; 128],
) -> u32 {
    let Some(&base) = STORAGE_BASES.get(stage as usize) else { return 0 };
    let off = offset as usize;
    if off >= 0xa00 || off & 3 != 0 {
        return 0;
    }
    if bank == 2 {
        return handle_word(src.textures, src.images, samplers, off);
    }
    if bank != 0 {
        return 0;
    }
    if let Some(binding) = constant_binding(stage, base, off, src) {
        return range_word(binding, off);
    }
    // SAFETY: the renderer supplies the initialized push prefix.
    unsafe { constant_data(stage, off, src) }
}

/// # Safety
/// Same borrowed arrays and initialized push prefix as the scalar reader.
#[allow(unsafe_code)]
#[unsafe(no_mangle)]
unsafe extern "C" fn hos_nvn_replay_bank_range(stage: i32, offset: u32, src: &BankSource<'_>) -> Range {
    let empty = Range { address: 0, size: 0 };
    let Some(&base) = STORAGE_BASES.get(stage as usize) else { return empty };
    if offset >= 0xa00 || offset & 15 != 0 {
        return empty;
    }
    let off = offset as usize;
    if let Some(binding) = constant_binding(stage, base, off, src) {
        return Range { address: binding.address, size: u64::from(binding.size as u32) };
    }
    // SAFETY: all three words lie in one slot. The push prefix is initialized.
    let read = |delta| u64::from(unsafe { constant_data(stage, off + delta, src) });
    Range { address: read(0) | (read(4) << 32), size: read(8) }
}

// Buffer tables start at a 16-byte boundary even when the push area is partial.
fn constant_binding(stage: i32, base: usize, off: usize, src: &BankSource<'_>) -> Option<Range> {
    if let Some(entries) = src.pointers
        && (0x880..0x8b0).contains(&off)
    {
        return Some(entries[(off - 0x880) / 16]);
    }
    if stage != 5 {
        return src.storage.get(off.wrapping_sub(base) / 16).map(|b| b.range);
    }
    let l = src.layout;
    let slot = off.checked_sub(16 + l.push as usize)? / 16;
    let ubo = l.ubo as usize;
    if slot < ubo {
        src.uniform.get(slot).map(|b| b.range)
    } else if slot - ubo < l.ssbo as usize {
        src.storage.get(slot - ubo).map(|b| b.range)
    } else {
        None
    }
}

// SAFETY: off is a word in c0 and min(push_n, 1024) push bytes are initialized.
#[allow(unsafe_code)]
unsafe fn constant_data(stage: i32, off: usize, src: &BankSource<'_>) -> u32 {
    if stage != 5 {
        return if stage == 0 && off == 0x610 { 2047.9375_f32.to_bits() } else { 0 };
    }
    if off < 16 {
        return src.grid.get(off / 4).copied().unwrap_or(0);
    }
    let l = src.layout;
    let at = off - 16;
    if at < l.push as usize {
        if at + 4 > src.push_n as usize || at + 4 > src.push.len() {
            return 0;
        }
        // SAFETY: this full word lies inside the initialized push prefix.
        return unsafe { word(&src.push[at..at + 4]) as u32 };
    }
    let handles = l.push as usize + (l.ubo as usize + l.ssbo as usize) * 16;
    if at < handles || at & 7 != 0 {
        return 0;
    }
    let slot = (at - handles) / 8;
    if slot < l.tex as usize {
        src.textures[slot.min(127)] as u32
    } else if slot - (l.tex as usize) < l.img as usize {
        src.images[(slot - l.tex as usize).min(31)] as u32
    } else {
        0
    }
}

fn compute_bank(mut rest: &mut [Byte], src: &BankSource<'_>) {
    let l = src.layout;
    bank_slots(bank_span(&mut rest, 16), src.grid.iter().map(|v| v.to_le_bytes()));
    let push = bank_span(&mut rest, l.push as usize);
    // Both the layout and the writable prefix end on full words.
    let used = push.len().min(src.push.len()).min(src.push_n as usize & !3);
    push[..used].copy_from_slice(&src.push[..used]);
    push[used..].fill(Byte::new(0));
    // Oversized buffer tables leave unbound entries zero. Handle tables
    // instead repeat their last slot. Both retain the declared span.
    for (count, buffers) in [(l.ubo, src.uniform), (l.ssbo, src.storage)] {
        bank_slots(bank_span(&mut rest, count as usize * 16), buffers.iter().map(|b| bank_range(b.range)));
    }
    for (count, handles) in [(l.tex, &src.textures[..]), (l.img, &src.images[..])] {
        let values = handles.iter().chain(core::iter::repeat(&handles[handles.len() - 1]));
        bank_slots(bank_span(&mut rest, count as usize * 8), values.map(|h| (h & 0xffff_ffff).to_le_bytes()));
    }
    rest.fill(Byte::new(0));
}

/// # Safety
/// dst is exclusive for n bytes, disjoint from all borrowed stage arrays.
/// The renderer retains the submitted pointer table for this call only.
#[allow(unsafe_code)]
#[unsafe(no_mangle)]
unsafe extern "C" fn hos_nvn_replay_constant_bank(dst: *mut Byte, n: u32, stage: i32, src: &BankSource<'_>) {
    if n == 0 {
        return;
    }
    // SAFETY: the upload prefix is writable, with no alignment requirement.
    let dst = unsafe { core::slice::from_raw_parts_mut(dst, n as usize) };
    let (mut body, tail) = dst.split_at_mut(dst.len() & !3);
    tail.fill(Byte::new(0));
    // c0 has room here only when the compute layout ends before the
    // pointer table, or for task/mesh shaders. C++ resolves it lazily.
    if let Some(regions) = src.pointers {
        let (prefix, table) = body.split_at_mut(body.len().min(0x880));
        body = prefix;
        let (entries, padding) = table.split_at_mut(table.len().min(core::mem::size_of_val(regions)));
        bank_slots(entries, regions.iter().copied().map(bank_range));
        padding.fill(Byte::new(0));
    }
    if stage == 5 {
        return compute_bank(body, src);
    }
    if let Some(&base) = STORAGE_BASES.get(stage as usize) {
        bank_span(&mut body, base).fill(Byte::new(0));
        bank_slots(bank_span(&mut body, 16 * 16), src.storage.iter().map(|b| bank_range(b.range)));
        if stage == 0 {
            bank_span(&mut body, 0x610 - base - 16 * 16).fill(Byte::new(0));
            bank_slots(bank_span(&mut body, 4), core::iter::once(2047.9375_f32.to_le_bytes()));
        }
    }
    body.fill(Byte::new(0));
}

/// # Safety
/// The renderer lends an exclusive, possibly unaligned output of n bytes
/// disjoint from the stage arrays. No access to another stage is needed.
#[allow(unsafe_code)]
#[unsafe(no_mangle)]
unsafe extern "C" fn hos_nvn_replay_handle_bank(
    dst: *mut Byte,
    n: u32,
    textures: &[u64; 128],
    images: &[u64; 32],
    samplers: &[u64; 128],
) {
    if n == 0 {
        return;
    }
    // SAFETY: the caller owns this prefix. Byte allows unwritten storage.
    let dst = unsafe { core::slice::from_raw_parts_mut(dst, n as usize) };
    let (header, mut rest) = dst.split_at_mut(dst.len().min(0x20));
    header.fill(Byte::new(0));
    // c2 repeats texture slots 0..31 before the nine image slots. Each
    // entry stores only a complete low word and zeros its upper half.
    for handles in [&textures[..32], &images[..9], textures, samplers] {
        if rest.is_empty() {
            return;
        }
        let (region, next) = rest.split_at_mut(rest.len().min(core::mem::size_of_val(handles)));
        let (slots, tail) = region.as_chunks_mut::<8>();
        for (slot, &handle) in slots.iter_mut().zip(handles) {
            *slot = (handle & 0xffff_ffff).to_le_bytes().map(Byte::new);
        }
        if !tail.is_empty() {
            let low = match handles.get(slots.len()) {
                Some(&handle) if tail.len() >= 4 => handle as u32,
                _ => 0,
            };
            let bytes = u64::from(low).to_le_bytes().map(Byte::new);
            tail.copy_from_slice(&bytes[..tail.len()]);
        }
        rest = next;
    }
    rest.fill(Byte::new(0));
}
