//! Guest sampler parameters are copied into a descriptor, never held by reference.

use core::ffi::c_void;
use core::mem::offset_of;
use core::ptr;

#[repr(C)]
#[derive(Clone, Copy)]
struct Pair(u8, u8);

#[repr(C)]
#[derive(Clone, Copy)]
struct Wrap(u8, u8, u8);

#[repr(C)]
#[derive(Clone, Copy)]
struct Modes {
    filters: Pair,
    wrap: Wrap,
    compare: Pair,
    reduction: u8,
}

#[repr(C)]
#[derive(Clone, Copy)]
struct Clamp(f32, f32);

#[repr(C)]
struct Parameters {
    modes: Modes,
    clamp: Clamp,
    bias: f32,
    anisotropy: f32,
    border: [f32; 4],
    snap: f32,
}

// The cache key is the entire descriptor, including NaN payloads and signed zeros.
type ParameterBytes = [u8; size_of::<Parameters>()];

#[repr(C)]
pub(crate) struct SamplerSlot {
    parameters: ParameterBytes,
    ok: u32,
}

impl SamplerSlot {
    pub(crate) const EMPTY: Self = Self { parameters: [0; size_of::<Parameters>()], ok: 0 };
}

#[allow(unsafe_code)]
#[unsafe(no_mangle)]
extern "C" fn hos_nvn_replay_sampler_store(slot: &mut SamplerSlot, src: &ParameterBytes) -> i32 {
    if slot.ok != 0 && slot.parameters == *src {
        return 0;
    }
    slot.parameters = *src;
    slot.ok = 1;
    1
}

#[repr(C)]
struct Builder {
    device: *mut c_void,
    p: Parameters,
    pad: u32,
}

#[repr(C)]
struct Sampler {
    magic: u32,
    p: Parameters,
}

// Pass the original parameter span, excluding the sampler's magic word.
#[allow(unsafe_code)]
#[unsafe(no_mangle)]
extern "C" fn hos_nvn_register_sampler(
    id: u64,
    sampler: *const Sampler,
    register: extern "C" fn(i32, *const Parameters),
) {
    register(id as i32, sampler.wrapping_byte_add(offset_of!(Sampler, p)).cast());
}

const _: () = {
    assert!(size_of::<Builder>() == 56 && offset_of!(Builder, p) == 8);
    assert!(size_of::<Sampler>() == 48 && offset_of!(Sampler, p) == 4);
    assert!(size_of::<Parameters>() == 44 && offset_of!(Parameters, border) == 24);
    assert!(size_of::<SamplerSlot>() == 48 && offset_of!(SamplerSlot, ok) == 44);
    assert!(size_of::<Modes>() == 8 && offset_of!(Modes, compare) == 5);
};

/// # Safety
/// Caller owns a checked builder. Preserve the device even if it is unset.
#[allow(unsafe_code)]
#[unsafe(no_mangle)]
unsafe extern "C" fn hos_nvn_sampler_defaults(dst: *mut Builder) {
    // SAFETY: assign only the bytes following the device, including trailing padding.
    unsafe {
        (*dst).p = Parameters {
            modes: Modes {
                filters: Pair(4, 1), // nearest mipmap linear, linear
                wrap: Wrap(1, 1, 1), // repeat
                compare: Pair(0, 2), // disabled, less
                reduction: 0,
            },
            clamp: Clamp(-1000.0, 1000.0),
            bias: 0.0,
            anisotropy: 1.0,
            border: [0.0; 4],
            snap: 0.0,
        };
        (*dst).pad = 0;
    }
}

setter!(hos_nvn_sampler_device, *mut c_void, device);
setter!(hos_nvn_sampler_filters, Pair, p.modes.filters);
setter!(hos_nvn_sampler_wrap, Wrap, p.modes.wrap);
setter!(hos_nvn_sampler_compare, Pair, p.modes.compare);
setter!(hos_nvn_sampler_reduction, u8, p.modes.reduction);
setter!(hos_nvn_sampler_clamp, Clamp, p.clamp);
setter!(hos_nvn_sampler_bias, f32, p.bias);
setter!(hos_nvn_sampler_anisotropy, f32, p.anisotropy);
setter!(hos_nvn_sampler_snap, f32, p.snap);
getter!(hos_nvn_sampler_get_modes, Parameters, modes, Modes);
getter!(hos_nvn_sampler_get_clamp, Parameters, clamp, Clamp);
getter!(hos_nvn_sampler_get_bias, Parameters, bias, f32);
getter!(hos_nvn_sampler_get_anisotropy, Parameters, anisotropy, f32);

/// # Safety
/// The caller checks the builder and all 16 source bytes. Integer colors
/// convert numerically. Float inputs preserve the original bits.
#[allow(unsafe_code)]
#[unsafe(no_mangle)]
unsafe extern "C" fn hos_nvn_sampler_border(dst: *mut Builder, src: *const u32, kind: u32) {
    // SAFETY: load before storing, allowing unaligned input or a self-copy.
    let words = unsafe { src.cast::<[u32; 4]>().read_unaligned() };
    let color = match kind {
        1 => words.map(|w| w as i32 as f32),
        2 => words.map(|w| w as f32),
        _ => words.map(f32::from_bits),
    };
    // SAFETY: only the selected field is written.
    unsafe { (*dst).p.border = color };
}

/// # Safety
/// The sampler must be readable and the destination must allow 16 bytes.
#[allow(unsafe_code)]
#[unsafe(no_mangle)]
unsafe extern "C" fn hos_nvn_sampler_get_border(src: *const Sampler, dst: *mut u8) {
    // SAFETY: byte copy supports unaligned and overlapping output.
    unsafe { ptr::copy((&raw const (*src).p.border).cast(), dst, 16) };
}

/// # Safety
/// Caller supplies a readable builder and owns the checked sampler.
#[allow(unsafe_code)]
#[unsafe(no_mangle)]
unsafe extern "C" fn hos_nvn_sampler_init(dst: *mut Sampler, src: *const Builder) {
    // SAFETY: copy exactly the parameter block, without device or builder padding.
    unsafe {
        (*dst).magic = u32::from_le_bytes(*b"SMP\0");
        ptr::copy(&raw const (*src).p, &raw mut (*dst).p, 1);
    }
}

/// # Safety
/// Caller owns the sampler tag. Existing descriptor copies are independent.
#[allow(unsafe_code)]
#[unsafe(no_mangle)]
unsafe extern "C" fn hos_nvn_sampler_finalize(dst: *mut Sampler) {
    // SAFETY: invalidate the tag without disturbing any other field.
    unsafe { (*dst).magic = 0 };
}

#[repr(C)]
struct SamplerCaps {
    bias_limit: f32,
    aniso_limit: f32,
    up_bias: f32,
    row_aniso: u32,
    compare: u8,
    force_linear: u8,
    anisotropy: u8,
    custom_border: u8,
}

#[repr(C)]
struct SamplerChoice {
    bias: f32,
    aniso: f32,
    min_lod: f32,
    max_lod: f32,
    border: u32,
    mag_filter: u8,
    min_filter: u8,
    mip: u8,
    u: u8,
    v: u8,
    w: u8,
    aniso_on: u8,
    op: u8,
    reduction: u8,
    nearest: u8,
    pad: [u8; 2],
}

const _: () = {
    assert!(size_of::<SamplerCaps>() == 20 && offset_of!(SamplerCaps, compare) == 16);
    assert!(size_of::<SamplerChoice>() == 32 && offset_of!(SamplerChoice, nearest) == 29);
};

fn address_mode(wrap: u8) -> u8 {
    match wrap {
        1 => 0,     // repeat
        6 => 1,     // mirrored repeat
        4 | 5 => 3, // clamp to border
        2 | 3 => 4, // mirror clamp to edge
        _ => 2,     // clamp to edge
    }
}

// Keep std::max's first operand on ties and unordered inputs. Signed zero
// and NaN bits matter to the renderer's bytewise sampler key.
fn maximum(a: f32, b: f32) -> f32 {
    if a < b { b } else { a }
}

// Keep the same ordered comparisons as std::clamp. Avoid a panic at the
// FFI boundary if the renderer supplies zeroed device limits.
fn limited(value: f32, low: f32, high: f32) -> f32 {
    let value = maximum(value, low);
    if high < value { high } else { value }
}

#[allow(unsafe_code)]
#[unsafe(no_mangle)]
extern "C" fn hos_nvn_replay_sampler(p: &Parameters, caps: &SamplerCaps) -> SamplerChoice {
    let Pair(min, mag) = p.modes.filters;
    let Wrap(u, v, w) = p.modes.wrap;
    let Pair(mode, func) = p.modes.compare;
    let nearest_min = matches!(min, 0 | 2 | 4);
    let linear = !nearest_min || caps.force_linear != 0;
    // The row is zero for a one-level image. Apply it before the shadow
    // filter override, which only changes filtering during comparison.
    let mut aniso = p.anisotropy;
    if caps.row_aniso != 0 && linear && min != 1 {
        aniso = maximum(aniso, caps.row_aniso as f32);
    }
    let min_lod = maximum(0.0, p.clamp.0);
    let max_lod = if min <= 1 { min_lod + 0.25 } else { maximum(min_lod, p.clamp.1) };
    let border = match p.border {
        [0.0, 0.0, 0.0, 0.0] => 0,
        [0.0, 0.0, 0.0, 1.0] => 2,
        [1.0, 1.0, 1.0, 1.0] => 4,
        _ if caps.custom_border != 0 => 1_000_287_003, // FLOAT_CUSTOM_EXT
        _ => 0,
    };
    let op = match func {
        1..=8 => func - 1,
        _ if caps.compare != 0 && mode == 0 => 3, // implicit depth comparison uses LEQUAL
        _ => 7,                                   // ALWAYS
    };
    SamplerChoice {
        bias: limited(p.bias + caps.up_bias, -caps.bias_limit, caps.bias_limit),
        aniso: limited(aniso, 1.0, caps.aniso_limit),
        min_lod,
        max_lod,
        border,
        mag_filter: u8::from(mag != 0 || caps.force_linear != 0),
        min_filter: u8::from(linear),
        mip: u8::from(matches!(min, 4 | 5)),
        u: address_mode(u),
        v: address_mode(v),
        w: address_mode(w),
        aniso_on: u8::from(aniso > 1.0 && caps.anisotropy != 0),
        op,
        reduction: if caps.compare != 0 { 0 } else { p.modes.reduction.min(2) },
        nearest: u8::from(nearest_min || mag == 0),
        pad: [0; 2],
    }
}
