//! The 16-byte guest view is also copied verbatim into command records.
//! Keep byte alignment for command inputs, including reserved bits and bytes.

use core::mem::{MaybeUninit, offset_of};

const LEVELS: u8 = 1;
const LAYERS: u8 = 2;
const FORMAT: u8 = 4;
const TARGET: u8 = 8;
const SWIZZLE: u8 = 16;

#[derive(Clone, Copy)]
#[repr(C)]
struct SwizzleSource {
    channels: [u8; 4],
    bc5: u8,
    maintenance5: u8,
    swap_9e5: u8,
    pad: u8,
}

#[repr(C)]
struct Swizzle {
    sample: [u8; 4],
    pack: [u8; 4],
}

const _: () = assert!(size_of::<SwizzleSource>() == 8 && size_of::<Swizzle>() == 8);

// Keep the pack's RGBA channels before correcting the sampled image's
// physical storage. Invalid bytes pass through to Vulkan's identity fallback.
#[allow(unsafe_code)]
#[unsafe(no_mangle)]
extern "C" fn hos_nvn_replay_swizzle(id: i32, view: Option<&View>, src: SwizzleSource) -> Swizzle {
    const ONE: u8 = 1;
    const R: u8 = 2;
    const G: u8 = 3;
    const B: u8 = 4;
    const A: u8 = 5;
    let mut pack = view.filter(|v| v.flags & SWIZZLE != 0).map_or(src.channels, |v| v.swizzle);
    // RGBX, BGRX, BGR5 and RGB5 have no alpha.
    if matches!(id, 0x37 | 0x3a | 0x6d..=0x78 | 0x96 | 0x99 | 0x9b) {
        pack = pack.map(|c| if c == A { ONE } else { c });
    }
    let mut sample = pack;
    if src.bc5 != 0 {
        sample = sample.map(|c| match c {
            G | B => R,
            A => G,
            _ => c,
        });
    }
    if src.maintenance5 == 0 && matches!(id, 0x3a | 0x3b) {
        sample = sample.map(|c| match c {
            R => B,
            B => R,
            _ => c,
        });
    }
    if src.swap_9e5 != 0 && id == 0x40 {
        sample.swap(0, 2);
    }
    Swizzle { sample, pack }
}

#[repr(C)]
struct ViewImage {
    image_type: u32,
    view_type: u32,
    levels: u32,
    skip: u32,
    layers: u32,
    depth: u32,
    attachment: u8,
    storage: u8,
    cube: u8,
    sample_2d_of_3d: u8,
}

#[repr(C)]
struct ViewRange {
    kind: u32,
    level: u32,
    levels: u32,
    layer: u32,
    layers: u32,
}

const _: () = assert!(size_of::<ViewImage>() == 28 && size_of::<ViewRange>() == 20);

// VkImageType and VkImageViewType share the first three values.
#[allow(unsafe_code)]
#[unsafe(no_mangle)]
extern "C" fn hos_nvn_replay_view_range(
    image: &ViewImage,
    view: Option<&View>,
    out: &mut MaybeUninit<ViewRange>,
) -> i32 {
    const D1: u32 = 0;
    const D2: u32 = 1;
    const D3: u32 = 2;
    const CUBE: u32 = 3;
    const ARRAY_1D: u32 = 4;
    const ARRAY_2D: u32 = 5;
    const CUBE_ARRAY: u32 = 6;
    const INVALID: i32 = 1;
    const NO_CUBE: i32 = 2;

    let volume = image.image_type == D3;
    let total = if volume { 1 } else { image.layers };
    if image.levels == 0 || total == 0 {
        return INVALID;
    }
    let v = view.copied().unwrap_or_default();
    let first = v.level();
    let level = first.saturating_sub(image.skip).min(image.levels - 1);
    let first_layer = v.layer() as u32;
    // Attachments take exactly one mip and one layer. A 3D slice is
    // indexed within the retained mip's depth rather than its array.
    if image.attachment != 0 {
        let count = if volume { image.depth.checked_shr(level).unwrap_or(0).max(1) } else { total };
        let layer = first_layer.min(count - 1);
        let kind = if image.image_type == D1 { D1 } else { D2 };
        out.write(ViewRange { kind, level, levels: 1, layer, layers: 1 });
        return 0;
    }
    let storage = image.storage != 0;
    let mut kind = if storage && volume { D3 } else { image.view_type };
    let mut levels = if storage {
        1
    } else if v.flags & LEVELS != 0 && v.levels != 0 {
        let end = (first + u32::from(v.levels)).saturating_sub(image.skip);
        end.saturating_sub(level).clamp(1, image.levels - level)
    } else {
        image.levels - level
    };
    let layer = first_layer.min(total - 1);
    let mut layers = total - layer;
    if v.flags & LAYERS != 0 && v.layers != 0 {
        layers = layers.min(v.layers.into());
    }
    match kind {
        D1 | ARRAY_1D if image.image_type != D1 => return INVALID,
        D2 | ARRAY_2D if image.image_type == D1 => return INVALID,
        D2 | ARRAY_2D if volume => {
            if image.sample_2d_of_3d == 0 {
                return INVALID;
            }
            kind = D2;
            levels = 1;
        }
        D3 if !volume => return INVALID,
        D1 | D2 | D3 => layers = 1,
        CUBE | CUBE_ARRAY => {
            if image.cube == 0 {
                return NO_CUBE;
            }
            layers = if kind == CUBE { 6 } else { (layers / 6).max(1) * 6 };
            if layers > image.layers - layer {
                return INVALID;
            }
        }
        _ => {}
    }
    out.write(ViewRange { kind, level, levels, layer, layers });
    0
}

pub(crate) fn checked_swizzle(channels: [u32; 4]) -> Result<[u8; 4], u32> {
    if let Some(bad) = channels.into_iter().find(|&c| c > 5) {
        return Err(bad);
    }
    Ok(channels.map(|c| c as u8))
}

#[repr(C, packed)]
#[derive(Clone, Copy, Default)]
pub(crate) struct View {
    flags: u8,
    base_level: u8,
    levels: u8,
    target: u8,
    min_layer: u16,
    layers: u16,
    format: u16,
    swizzle: [u8; 4],
    reserved: [u8; 2],
}

const _: () = {
    assert!(size_of::<View>() == 16 && align_of::<View>() == 1);
    assert!(offset_of!(View, min_layer) == 4 && offset_of!(View, swizzle) == 10);
};

impl View {
    pub(crate) fn single_slice(self, level: u8, layer: u16) -> Self {
        Self { flags: self.flags | LEVELS | LAYERS, base_level: level, levels: 1, min_layer: layer, layers: 1, ..self }
    }

    pub(crate) fn changes_format(&self, format: i32) -> bool {
        self.flags & FORMAT != 0 && i32::from(self.format) != format
    }

    pub(crate) fn level(&self) -> u32 {
        if self.flags & LEVELS != 0 { self.base_level.into() } else { 0 }
    }

    pub(crate) fn layer(&self) -> u64 {
        if self.flags & LAYERS != 0 { self.min_layer.into() } else { 0 }
    }
}

// Getters always write their values, even if the corresponding bit is clear.
// The host copies them to the two guest addresses in argument order.
#[repr(C)]
struct Selection {
    first: u16,
    count: u16,
    set: u32,
}

#[allow(unsafe_code)]
mod ffi {
    use super::*;

    #[unsafe(no_mangle)]
    extern "C" fn hos_nvn_view_defaults(dst: &mut MaybeUninit<View>) {
        dst.write(View::default());
    }

    #[unsafe(no_mangle)]
    extern "C" fn hos_nvn_view_levels(v: &mut View, first: u8, count: u8) {
        v.flags |= LEVELS;
        v.base_level = first;
        v.levels = count;
    }

    #[unsafe(no_mangle)]
    extern "C" fn hos_nvn_view_layers(v: &mut View, first: u16, count: u16) {
        v.flags |= LAYERS;
        v.min_layer = first;
        v.layers = count;
    }

    #[unsafe(no_mangle)]
    extern "C" fn hos_nvn_view_format(v: &mut View, format: u32) {
        v.flags |= FORMAT;
        v.format = format as u16;
    }

    #[unsafe(no_mangle)]
    extern "C" fn hos_nvn_view_target(v: &mut View, target: u32) {
        v.flags |= TARGET;
        v.target = target as u8;
    }

    #[unsafe(no_mangle)]
    extern "C" fn hos_nvn_view_swizzle(v: &mut View, r: u32, g: u32, b: u32, a: u32) -> u32 {
        v.swizzle = match checked_swizzle([r, g, b, a]) {
            Ok(value) => value,
            Err(bad) => return bad,
        };
        v.flags |= SWIZZLE;
        0
    }

    #[unsafe(no_mangle)]
    extern "C" fn hos_nvn_view_get_levels(v: &View) -> Selection {
        Selection { first: v.base_level.into(), count: v.levels.into(), set: u32::from(v.flags & LEVELS != 0) }
    }

    #[unsafe(no_mangle)]
    extern "C" fn hos_nvn_view_get_layers(v: &View) -> Selection {
        Selection { first: v.min_layer, count: v.layers, set: u32::from(v.flags & LAYERS != 0) }
    }

    #[unsafe(no_mangle)]
    extern "C" fn hos_nvn_view_get_format(v: &View) -> Selection {
        Selection { first: v.format, count: 0, set: u32::from(v.flags & FORMAT != 0) }
    }

    #[unsafe(no_mangle)]
    extern "C" fn hos_nvn_view_get_target(v: &View) -> Selection {
        Selection { first: v.target.into(), count: 0, set: u32::from(v.flags & TARGET != 0) }
    }
}
