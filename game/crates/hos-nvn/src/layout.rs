//! Altered Rust version of host/nvn_layout.c. Layout from deko3d (zlib, Copyright (C) 2018–2020
//! fincs), via d2r-mobile / MacNativeGames (jhaizhou, MIT). See host/NOTICE.TOTKPort.md.
//!
//! The C bridge passes the initialized prefix of nvn_texdesc by reference for the duration of
//! the call and unpacks the signed bitfield itself. No guest storage or pointer is retained.

#[repr(C)]
#[derive(Clone, Copy, Default)]
pub(crate) struct Desc {
    pub(crate) target: i32,
    pub(crate) format: i32,
    pub(crate) flags: i32,
    pub(crate) samples: i32,
    pub(crate) width: u32,
    pub(crate) height: u32,
    pub(crate) depth: u32,
    pub(crate) levels: u32,
    pub(crate) stride: u32,
}

impl Desc {
    /// # Safety
    /// The caller lends a writable guest layout. Match nvn_tex_layout's
    /// initialized prefix, including tile_d but excluding the tail padding.
    #[allow(unsafe_code)]
    pub(crate) unsafe fn write_layout(&self, package: i32, dst: *mut Layout) {
        const BYTES: usize = core::mem::offset_of!(Layout, tile_d) + size_of::<u32>();
        let value = ffi::hos_nvn_layout(self, package);
        // SAFETY: the first 36 bytes are contiguous initialized fields. The
        // disjoint guest span includes them all, with no trailing store.
        unsafe { core::ptr::copy_nonoverlapping((&raw const value).cast::<u8>(), dst.cast::<u8>(), BYTES) };
    }

    pub(crate) fn apply_scene_format(&mut self, enabled: bool, packaged: bool) {
        const R11G11B10F: i32 = 0x3f;
        const RGBX16F: i32 = 0x71;
        if enabled
            && self.format == R11G11B10F
            && self.target == 1
            && self.flags == 8
            && self.samples <= 1
            && self.levels == 1
            && self.depth <= 1
            && !packaged
        {
            self.format = RGBX16F;
        }
    }
}

#[derive(Default)]
#[repr(C)]
pub(crate) struct Layout {
    pub(crate) size: u64,
    layer_size: u64,
    align: u32,
    layers: u32,
    bpb: u32,
    tile_h: u32,
    tile_d: u32,
}

#[derive(Clone, Copy)]
#[repr(C)]
pub(crate) struct Format {
    pub(crate) bytes: u32,
    pub(crate) width: u32,
    pub(crate) height: u32,
}

#[derive(Clone, Copy, Default, PartialEq)]
#[repr(C)]
struct Tiles {
    h: u32,
    d: u32,
}

#[repr(C)]
struct SparseLayout {
    levels: u32,
    width: u32,
    height: u32,
    depth: u32,
    reserved: [u32; 4],
}

const _: () = {
    assert!(size_of::<Desc>() == 36 && core::mem::offset_of!(Desc, stride) == 32);
    assert!(size_of::<Layout>() == 40 && core::mem::offset_of!(Layout, tile_d) == 32);
    assert!(size_of::<Format>() == 12 && size_of::<Tiles>() == 8);
    assert!(size_of::<SparseLayout>() == 32);
};

pub(crate) fn astc(id: i32) -> Option<Format> {
    const ASTC: [(u32, u32); 14] = [
        (4, 4),
        (5, 4),
        (5, 5),
        (6, 5),
        (6, 6),
        (8, 5),
        (8, 6),
        (8, 8),
        (10, 5),
        (10, 6),
        (10, 8),
        (10, 10),
        (12, 10),
        (12, 12),
    ];
    if !(0x79..=0x94).contains(&id) {
        return None;
    }
    let (width, height) = ASTC[(id - 0x79) as usize % 14];
    Some(Format { bytes: 16, width, height })
}

pub(crate) fn format(id: i32) -> Format {
    if let Some(block) = astc(id) {
        return block;
    }
    let bytes = match id {
        0x41..=0x50 => {
            let small = matches!(id, 0x41 | 0x42 | 0x45 | 0x46 | 0x49 | 0x4a);
            return Format { bytes: if small { 8 } else { 16 }, width: 4, height: 4 };
        }
        0x01..=0x04 | 0x31 | 0x51..=0x52 => 1,
        0x05..=0x09 | 0x0d..=0x10 | 0x32 | 0x39..=0x3c | 0x53..=0x54 | 0x57..=0x58 | 0x95..=0x98 => 2,
        0x19..=0x1c | 0x5d..=0x5e => 3,
        0x0a..=0x0c
        | 0x11..=0x15
        | 0x25..=0x28
        | 0x33..=0x35
        | 0x37..=0x38
        | 0x3d..=0x40
        | 0x55..=0x56
        | 0x59..=0x5a
        | 0x63..=0x64
        | 0x69..=0x70
        | 0x99..=0x9c => 4,
        0x1d..=0x21 | 0x5f..=0x60 => 6,
        0x16..=0x18 | 0x29..=0x2d | 0x36 | 0x5b..=0x5c | 0x65..=0x66 | 0x71..=0x75 => 8,
        0x22..=0x24 | 0x61..=0x62 => 12,
        0x2e..=0x30 | 0x67..=0x68 | 0x76..=0x78 => 16,
        _ => 0,
    };
    Format { bytes, width: 1, height: 1 }
}

impl Desc {
    fn pitch_alignment(&self) -> u32 {
        if self.flags & 0x40 != 0 { 128 } else { 32 }
    }

    // A shadow slot changes only the dimensions. They never affect alignment.
    fn alignment(&self, bytes: impl FnOnce() -> u32) -> u32 {
        if self.tiled() {
            return 512;
        }
        let bytes = bytes();
        if bytes == 0 {
            512
        } else if self.target == 10 {
            if bytes == 12 { 4 } else { bytes }
        } else {
            self.pitch_alignment()
        }
    }

    fn shadow_slot(&self, step: u32) -> Option<Self> {
        if step == 0
            || self.target != 1
            || self.format != 0x34
            || self.levels != 1
            || self.depth > 1
            || self.width != self.height
            || !(385..=1920).contains(&self.width)
        {
            return None;
        }
        let side = self.width.div_ceil(step).saturating_mul(step).min(1920);
        (side != self.width).then_some(Self { width: side, height: side, ..*self })
    }

    pub(crate) fn pitch(&self, f: Format) -> u32 {
        if self.stride != 0 {
            return self.stride;
        }
        let bytes = u64::from(self.width.div_ceil(f.width)) * u64::from(f.bytes);
        let align = self.pitch_alignment();
        bytes.next_multiple_of(u64::from(align)).min(u64::from(!(align - 1))) as u32
    }

    fn tiled(&self) -> bool {
        self.target != 10 && self.flags & 0x50 == 0
    }

    // A CPU transfer needs both the mip offset and its tile shifts. Select
    // MINIMAL_LAYOUT once, including when a packaged shape overrides it.
    pub(crate) fn texel_level(&self, package: i32, level: u32, f: Format) -> (u64, u32, u32) {
        if !self.tiled() {
            return (0, 0, 0);
        }
        let mut tiled = Tiled::new(self, package, f);
        tiled.select(self, package, false);
        let tiles = tiled.level_tiles(level);
        (tiled.offset(level), tiles.h, tiles.d)
    }

    pub(crate) fn shape(&self) -> (u32, u32, bool) {
        let (height, depth, layered) = match self.target {
            0 => (1, 1, false),
            3 => (1, self.height, true),
            2 => (self.height, self.depth, false),
            4 | 6 | 9 => (self.height, self.depth, true), // Cube arrays already count faces.
            8 => (self.height, 6, true),
            _ => (self.height, 1, false),
        };
        (height, depth.max(1), layered)
    }
}

fn pick(gobs: u64) -> u32 {
    gobs.clamp(1, 16).ilog2()
}

fn reduce(shift: u32, unit: u64, extent: u64) -> u32 {
    // The highest occupied unit gives the bits needed to address this mip within a tile.
    let last = extent.saturating_sub(1) / unit;
    shift.min(u64::BITS - last.leading_zeros())
}

fn mip(size: u64, level: u32) -> u64 {
    size.checked_shr(level).unwrap_or(0).max(1)
}

#[cfg(test)]
thread_local! {
    static MIP_CHAINS: core::cell::Cell<u32> = const { core::cell::Cell::new(0) };
}

struct Tiled {
    format: Format,
    width: u64,
    height: u64,
    depth: u64,
    layer_alignment: u64,
    tiles: Tiles,
}

impl Tiled {
    fn new(desc: &Desc, package: i32, f: Format) -> Self {
        let (height, z, layered) = desc.shape();
        let (sx, sy) = match desc.samples {
            2 => (2, 1),
            4 => (2, 2),
            8 => (4, 2),
            _ => (1, 1),
        };
        let one_d = matches!(desc.target, 0 | 3);
        let volume = desc.target == 2;
        let h = if one_d { 1 } else { u64::from(height) * sy };
        let mut tiles = Tiles::default();
        if package != 0 {
            let byte = (package as u8).wrapping_sub(1);
            if !one_d {
                tiles.h = u32::from(byte & 15).min(5);
            }
            if volume {
                tiles.d = u32::from(byte >> 4).min(5);
            }
        } else if volume {
            tiles.d = pick(u64::from(z.wrapping_add(z / 2)));
        } else if !one_d {
            // Truncate before selecting a power of two. Rounding up changes the texels at 40 BC rows.
            let rows = h.div_ceil(u64::from(f.height));
            tiles.h = pick((rows + rows / 2) / 8);
        }
        // Array layers align to the base level's tile height before MSAA expansion.
        let layer_alignment = if layered { 512 << reduce(tiles.h, 8, u64::from(height.div_ceil(f.height))) } else { 1 };
        Self {
            format: f,
            width: u64::from(desc.width) * sx,
            height: h,
            depth: if volume { u64::from(z) } else { 1 },
            layer_alignment,
            tiles,
        }
    }

    fn rows(&self, level: u32) -> u64 {
        mip(self.height, level).div_ceil(u64::from(self.format.height))
    }

    fn level_tiles(&self, level: u32) -> Tiles {
        Tiles { h: reduce(self.tiles.h, 8, self.rows(level)), d: reduce(self.tiles.d, 1, mip(self.depth, level)) }
    }

    fn offset(&self, level: u32) -> u64 {
        let mut offset = 0u64;
        for i in 0..level.min(32) {
            let tile = self.level_tiles(i);
            let blocks = mip(self.width, i).div_ceil(u64::from(self.format.width));
            let x = (blocks * u64::from(self.format.bytes)).div_ceil(64);
            let y = self.rows(i).div_ceil(8 << tile.h);
            let z = mip(self.depth, i).div_ceil(1 << tile.d);
            // Match unsigned C sums even for dimensions beyond any device's limits.
            offset = offset.wrapping_add(x.wrapping_mul(y).wrapping_mul(z) << (9 + tile.h + tile.d));
        }
        offset
    }

    fn bytes(&self, levels: u32) -> u64 {
        #[cfg(test)]
        MIP_CHAINS.set(MIP_CHAINS.get() + 1);
        let mask = self.layer_alignment - 1;
        self.offset(levels.max(1)).wrapping_add(mask) & !mask
    }

    // A level query only needs the full mip chain when MINIMAL_LAYOUT can change the tile shape.
    fn select(&mut self, desc: &Desc, package: i32, need_size: bool) -> u64 {
        let compare = desc.flags & 0x200 != 0 && package == 0 && self.tiles != Tiles::default();
        if !compare && !need_size {
            return 0;
        }
        let bytes = self.bytes(desc.levels);
        if compare {
            let minimal = Self { tiles: Tiles::default(), layer_alignment: 1, ..*self };
            let minimal_bytes = minimal.bytes(desc.levels);
            if minimal_bytes != bytes {
                *self = minimal;
                return minimal_bytes;
            }
        }
        bytes
    }
}

// Made textures supply their own layer size. Builders use the original
// description, without scene promotion or a shadow storage reservation.
// Specialize the renderer's level-only callback so it drops the layer branches
// and the fifth argument (a separate stack call on Windows x64).
#[inline(always)]
fn view_offset(d: &Desc, package: i32, level: u32, layer: u64, stored: Option<&u64>) -> u64 {
    let known = if layer == 0 { Some(0) } else { stored.copied() };
    if level == 0 || !d.tiled() {
        return layer.wrapping_mul(known.unwrap_or_else(|| ffi::hos_nvn_layout(d, package).layer_size));
    }
    let f = format(d.format);
    if f.bytes == 0 {
        return layer.wrapping_mul(known.unwrap_or_default());
    }
    // Select MINIMAL_LAYOUT once for both the stride and the level offset.
    let mut tiled = Tiled::new(d, package, f);
    let size = tiled.select(d, package, known.is_none());
    layer.wrapping_mul(known.unwrap_or(size)).wrapping_add(tiled.offset(level))
}

// These names are private to the C bridge. All outputs return by value, including the two
// optional dimensions which C copies only if the caller supplied a destination.
#[allow(unsafe_code)]
mod ffi {
    use super::*;

    #[unsafe(no_mangle)]
    pub(super) extern "C" fn hos_nvn_format(id: i32) -> Format {
        format(id)
    }

    #[unsafe(no_mangle)]
    pub(super) extern "C" fn hos_nvn_sparse_layout(d: &Desc) -> SparseLayout {
        let f = format(d.format);
        let (x, y) = match f.bytes {
            1 => (256, 256),
            2 => (256, 128),
            8 => (128, 64),
            16 => (64, 64),
            _ => (128, 128), // Also used for unknown and three-channel formats.
        };
        let (width, height) = (x * f.width, y * f.height);
        let (mut w, mut h) = (d.width, d.height);
        let mut levels = 0;
        // Once either extent is smaller than a tile, every remaining mip is in the tail.
        while levels < d.levels && w >= width && h >= height {
            levels += 1;
            w >>= 1;
            h >>= 1;
        }
        SparseLayout { levels, width, height, depth: 1, reserved: [0; 4] }
    }

    #[unsafe(no_mangle)]
    pub(super) extern "C" fn hos_nvn_pitch(d: &Desc) -> u32 {
        d.pitch(format(d.format))
    }

    #[unsafe(no_mangle)]
    pub(super) extern "C" fn hos_nvn_storage_alignment(d: &Desc) -> u32 {
        d.alignment(|| format(d.format).bytes)
    }

    #[unsafe(no_mangle)]
    pub(super) extern "C" fn hos_nvn_storage_size(d: &Desc, package: i32, step: u32) -> u64 {
        let size = hos_nvn_layout(d, package).size;
        match d.shadow_slot(step) {
            Some(slot) => size.max(hos_nvn_layout(&slot, package).size),
            None => size,
        }
    }

    #[unsafe(no_mangle)]
    pub(super) extern "C" fn hos_nvn_layout(d: &Desc, package: i32) -> Layout {
        let f = format(d.format);
        let (height, z, layered) = d.shape();
        let layers = if layered { z } else { 1 };
        let mut out = Layout { align: d.alignment(|| f.bytes), layers, bpb: f.bytes, ..Layout::default() };
        if f.bytes == 0 {
            return out;
        }
        if d.target == 10 {
            out.size = u64::from(f.bytes) * u64::from(d.width);
            out.layer_size = out.size;
        } else if !d.tiled() {
            out.size = u64::from(d.pitch(f)) * u64::from(height);
            out.layer_size = out.size;
        } else {
            let mut tiled = Tiled::new(d, package, f);
            out.layer_size = tiled.select(d, package, true);
            out.size = out.layer_size.wrapping_mul(u64::from(layers));
            out.tile_h = tiled.tiles.h;
            out.tile_d = tiled.tiles.d;
        }
        out
    }

    #[unsafe(no_mangle)]
    pub(super) extern "C" fn hos_nvn_offset(d: &Desc, package: i32, level: u32) -> u64 {
        view_offset(d, package, level, 0, None)
    }

    #[unsafe(no_mangle)]
    pub(super) extern "C" fn hos_nvn_view_offset(
        d: &Desc,
        package: i32,
        view: &crate::view::View,
        stored: Option<&u64>,
    ) -> u64 {
        view_offset(d, package, view.level(), view.layer(), stored)
    }

    #[unsafe(no_mangle)]
    pub(super) extern "C" fn hos_nvn_tiles(d: &Desc, package: i32, level: u32) -> Tiles {
        let f = format(d.format);
        if f.bytes == 0 || !d.tiled() {
            return Tiles::default();
        }
        let mut tiled = Tiled::new(d, package, f);
        tiled.select(d, package, false);
        tiled.level_tiles(level)
    }
}

#[cfg(test)]
mod tests {
    use super::ffi::hos_nvn_layout;
    use super::*;

    #[test]
    fn sparse_tail_is_bounded_by_extents() {
        let d = Desc { format: 0x2e, width: u32::MAX, height: u32::MAX, levels: u32::MAX, ..Desc::default() };
        let tile = ffi::hos_nvn_sparse_layout(&d);
        assert_eq!((tile.width, tile.height, tile.levels), (64, 64, 26));
        assert_eq!(ffi::hos_nvn_sparse_layout(&Desc { height: 63, ..d }).levels, 0);
    }

    #[test]
    fn level_and_layer_share_the_tile_choice() {
        let mut d = Desc { target: 4, format: 0x41, width: 131, height: 160, levels: 9, depth: 4, ..Desc::default() };
        for (flags, layer, stored, walks) in
            [(0, 0, None, 0), (0, 2, Some(99), 0), (0, 2, None, 1), (0x200, 2, None, 2)]
        {
            d.flags = flags;
            let size = stored.unwrap_or_else(|| hos_nvn_layout(&d, 0).layer_size);
            let expected = ffi::hos_nvn_offset(&d, 0, 3) + layer * size;
            MIP_CHAINS.set(0);
            assert_eq!(view_offset(&d, 0, 3, layer, stored.as_ref()), expected);
            assert_eq!(MIP_CHAINS.get(), walks);
        }
    }

    #[test]
    fn texel_access_selects_minimal_layout_once() {
        let d = Desc { target: 4, format: 0x41, width: 131, height: 160, levels: 9, flags: 0x200, ..Desc::default() };
        MIP_CHAINS.set(0);
        let offset = ffi::hos_nvn_offset(&d, 0, 3);
        let tiles = ffi::hos_nvn_tiles(&d, 0, 3);
        assert_eq!(MIP_CHAINS.get(), 4);
        MIP_CHAINS.set(0);
        assert_eq!(d.texel_level(0, 3, format(d.format)), (offset, tiles.h, tiles.d));
        assert_eq!(MIP_CHAINS.get(), 2);
    }

    #[test]
    fn shadow_slots_only_enlarge_single_level_square_depth_maps() {
        let desc = Desc { target: 1, format: 0x34, width: 513, height: 513, levels: 1, depth: 1, ..Desc::default() };
        assert_eq!(desc.shadow_slot(128).map(|d| d.width), Some(640));
        assert_eq!(desc.shadow_slot(2048).map(|d| d.height), Some(1920));
        assert!(desc.shadow_slot(0).is_none());
        for other in [Desc { levels: 2, ..desc }, Desc { depth: 2, ..desc }, Desc { height: 512, ..desc }] {
            assert!(other.shadow_slot(384).is_none());
        }
    }

    #[test]
    fn compressed_rows_truncate_before_picking_tile_height() {
        let desc = Desc { target: 1, format: 0x41, width: 128, height: 160, ..Desc::default() };
        let layout = hos_nvn_layout(&desc, 0);
        assert_eq!((layout.tile_h, layout.layer_size), (2, 16384));
    }

    #[test]
    #[allow(unsafe_code)]
    fn guest_layout_preserves_tail_padding() {
        let desc = Desc { target: 2, format: 0x25, flags: 0x200, depth: 33, ..Desc::default() };
        let mut bytes = [0xa5; size_of::<Layout>()];
        // SAFETY: the complete byte buffer is exclusive. write_layout copies bytes.
        unsafe { desc.write_layout(-127, bytes.as_mut_ptr().cast()) };
        assert_eq!(&bytes[..8], &32768_u64.to_ne_bytes());
        assert_eq!(&bytes[32..36], &5_u32.to_ne_bytes());
        assert_eq!(&bytes[36..], &[0xa5; 4]);
    }

    #[test]
    fn packaged_depth_survives_signed_byte_and_minimal_layout() {
        let desc = Desc { target: 2, format: 0x25, flags: 0x200, depth: 33, ..Desc::default() };
        let layout = hos_nvn_layout(&desc, -127);
        assert_eq!((layout.tile_h, layout.tile_d, layout.size), (0, 5, 32768));
    }
}
