//! The 16-byte guest view is also copied verbatim into command records.
//! Keep byte alignment for command inputs, including reserved bits and bytes.

use core::mem::{MaybeUninit, offset_of};

const LEVELS: u8 = 1;
const LAYERS: u8 = 2;
const FORMAT: u8 = 4;
const TARGET: u8 = 8;
const SWIZZLE: u8 = 16;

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
