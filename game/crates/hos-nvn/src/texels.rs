//! CPU and replay texture transfer bounds. The host checks the resulting guest span
//! before logging, dispatching to the renderer or marking a readback written.

mod access;
mod formats;

use crate::layout::{Format, format};
use crate::view::View;
use core::mem::{MaybeUninit, offset_of};

#[repr(C)]
struct CopyDims {
    stride: i64,
    w: u32,
    h: u32,
    d: u32,
    layers: u32,
    bw: u32,
    bh: u32,
    bpb: u32,
    pad: u32,
}

#[repr(C)]
struct CopyLayout {
    size: u64,
    row_length: u32,
    image_height: u32,
}

#[repr(C)]
struct CopyImage {
    width: u32,
    height: u32,
    depth: u32,
    layers: u32,
    levels: u32,
    skip: u32,
    volume: u32,
    can_scale: u32,
}

#[repr(C)]
struct CopyBox {
    level: u32,
    layer: u32,
    layers: u32,
    x: i32,
    y: i32,
    z: i32,
    w: u32,
    h: u32,
    d: u32,
    down: u32,
}

const _: () = {
    assert!(size_of::<CopyDims>() == 40 && offset_of!(CopyDims, bpb) == 32);
    assert!(size_of::<CopyLayout>() == 16 && offset_of!(CopyLayout, row_length) == 8);
    assert!(size_of::<CopyImage>() == 32 && size_of::<CopyBox>() == 40);
    assert!(offset_of!(CopyBox, x) == 12 && offset_of!(CopyBox, down) == 36);
};

// A nonpositive extent means the rest of the level. Positive extents
// scaled into a retained level must still cover at least one texel.
fn clip_axis(origin: i32, length: i32, size: u32, level: u32, down: u32) -> (i32, u32) {
    let start = origin >> down;
    let remaining = (size >> level).max(1).saturating_sub(start.max(0) as u32);
    let count = if length > 0 {
        remaining.min((length as u32 >> down).max(1))
    } else if start >= 0 {
        remaining
    } else {
        0
    };
    (start, count)
}

// The renderer checks the format and the resulting range before making
// sparse blocks resident. An omitted level must skip both operations.
#[allow(unsafe_code)]
#[unsafe(no_mangle)]
extern "C" fn hos_nvn_replay_copy_region(
    image: &CopyImage,
    view: Option<&View>,
    r: &Region,
    out: &mut MaybeUninit<CopyBox>,
) -> i32 {
    let logical = view.map_or(0, View::level);
    let down = image.skip.saturating_sub(logical);
    if down != 0 && (image.can_scale == 0 || down >= u32::BITS) {
        return 1; // NVN_REGION_TOP_OMITTED
    }
    let level = logical.saturating_sub(image.skip);
    if level >= u32::BITS || (down == 0 && level >= image.levels) {
        return 2; // NVN_REGION_TAIL_OMITTED
    }
    let (x, w) = clip_axis(r.x, r.width, image.width, level, down);
    let (y, h) = clip_axis(r.y, r.height, image.height, level, down);
    let start = r.z.max(0);
    let count = r.depth.max(1) as u32;
    let (layer, layers, z, d) = if image.volume != 0 {
        let depth = (image.depth >> level).max(1);
        (0, 1, start, count.min(depth.saturating_sub(start as u32)))
    } else {
        let first = view.map_or(0, View::layer) + start as u64;
        if first < u64::from(image.layers) {
            (first as u32, count.min(image.layers - first as u32), 0, 1)
        } else {
            (0, 0, 0, 1)
        }
    };
    out.write(CopyBox { level, layer, layers, x, y, z, w, h, d, down });
    0
}

#[repr(C)]
struct ClearArea {
    aw: u32,
    ah: u32,
    x: i32,
    y: i32,
    w: u32,
    h: u32,
    first: u32,
    slices: u32,
    view: View,
}

const _: () = assert!(size_of::<ClearArea>() == 48 && offset_of!(ClearArea, view) == 32);

// A raw BC attachment addresses one texel per 4x4 block. Round the end
// independently of the origin so partial blocks on both sides are included.
fn clear_axis(size: u32, start: i32, len: u32, raw: bool) -> (u32, i32, u32) {
    let (area, at, count) = if raw {
        let at = start / 4;
        let end = (start as u32).wrapping_add(len).wrapping_add(3) / 4;
        (size.wrapping_add(3) / 4, at, end.wrapping_sub(at as u32))
    } else {
        (size, start, len)
    };
    (area, at, count.min(area.saturating_sub(at as u32)))
}

#[allow(unsafe_code)]
#[unsafe(no_mangle)]
extern "C" fn hos_nvn_replay_clear_area(
    b: &CopyBox,
    view: Option<&View>,
    width: u32,
    height: u32,
    skip: u32,
    volume: i32,
    raw: i32,
    out: &mut MaybeUninit<ClearArea>,
) -> i32 {
    if volume == 0 && raw == 0 && b.x == 0 && b.y == 0 && b.w == width && b.h == height {
        return 1;
    }
    let (first, slices) = if volume != 0 { (b.z as u32, b.d) } else { (b.layer, b.layers) };
    let (aw, x, w) = clear_axis(width, b.x, b.w, raw != 0);
    let (ah, y, h) = clear_axis(height, b.y, b.h, raw != 0);
    // texture_view subtracts the skipped levels itself.
    let view = view.copied().unwrap_or_default().single_slice(b.level.wrapping_add(skip) as u8, first as u16);
    out.write(ClearArea { aw, ah, x, y, w, h, first, slices, view });
    0
}

// resolve() clips the region and excludes empty levels before this call.
// For tightly packed, uncompressed images the dimensions are already in texels.
#[allow(unsafe_code)]
#[unsafe(no_mangle)]
extern "C" fn hos_nvn_replay_copy_layout(s: &CopyDims, out: &mut MaybeUninit<CopyLayout>) -> i32 {
    const STRIDE: i32 = 1;
    const OVERFLOW: i32 = 2;
    if s.bw == 0 || s.bh == 0 || s.bpb == 0 {
        return STRIDE;
    }
    // Keep the original unsigned rounding, including wrap at the upper edge.
    let (wb, hb) = match (s.bw, s.bh) {
        (1, 1) => (s.w, s.h),
        (4, 4) => (s.w.wrapping_add(3) / 4, s.h.wrapping_add(3) / 4),
        _ => (s.w.wrapping_add(s.bw - 1) / s.bw, s.h.wrapping_add(s.bh - 1) / s.bh),
    };
    let tight = u64::from(wb) * u64::from(s.bpb);
    let (row, blocks) = if s.stride <= 0 || s.stride as u64 == tight {
        (tight, u64::from(wb))
    } else {
        let row = s.stride as u64;
        if row < tight || !row.is_multiple_of(u64::from(s.bpb)) {
            return STRIDE;
        }
        (row, row / u64::from(s.bpb))
    };
    let Ok(row_length) = u32::try_from(blocks.wrapping_mul(u64::from(s.bw))) else { return STRIDE };
    // Vulkan touches only the blocks of the final row, including when
    // preceding slices or layers had padding after each row.
    let Some(size) = (u64::from(hb) * u64::from(s.layers))
        .checked_mul(u64::from(s.d))
        .and_then(|rows| row.checked_mul(rows.wrapping_sub(1)))
        .and_then(|body| body.checked_add(tight))
    else {
        return OVERFLOW;
    };
    out.write(CopyLayout { size, row_length, image_height: hb.wrapping_mul(s.bh) });
    0
}

// Also embedded in commands. Their input can be byte-aligned.
#[derive(Clone, Copy)]
#[repr(C, packed)]
pub(crate) struct Region {
    x: i32,
    y: i32,
    z: i32,
    width: i32,
    height: i32,
    depth: i32,
}

#[repr(C)]
struct Transfer {
    width_bytes: u64,
    rows: u64,
    row: u64,
    image: u64,
    extent: u64,
    level: u32,
    layer: u32,
    changes_format: i32,
}

const _: () = {
    assert!(size_of::<Region>() == 24 && core::mem::offset_of!(Region, width) == 12);
    assert!(size_of::<Transfer>() == 56 && core::mem::offset_of!(Transfer, level) == 40);
};

fn extent(width: u64, rows: u64, depth: u64, row: u64, image: u64) -> Option<u64> {
    if width == 0 || rows == 0 {
        return Some(1); // The host checks the starting address even for an empty region.
    }
    if row == width && image == 0 {
        return row.checked_mul(rows)?.checked_mul(depth);
    }
    let slice = if image == 0 { row.checked_mul(rows)? } else { image };
    let last = (depth - 1).checked_mul(slice)?;
    last.checked_add((rows - 1).checked_mul(row)?)?.checked_add(width)
}

#[allow(unsafe_code)]
#[unsafe(no_mangle)]
extern "C" fn hos_nvn_texels(id: i32, view: Option<&View>, region: &Region, row: u64, image: u64) -> Transfer {
    let mut span = transfer(format(id), region, row, image);
    if let Some(view) = view {
        span.level = view.level();
        span.layer = view.layer() as u32;
        span.changes_format = i32::from(view.changes_format(id));
    }
    span
}

fn transfer(f: Format, region: &Region, row: u64, image: u64) -> Transfer {
    let (mut width, mut height) = (region.width.max(0) as u32, region.height.max(0) as u32);
    if f.width != 1 || f.height != 1 {
        width = width.div_ceil(f.width);
        height = height.div_ceil(f.height);
    }
    let width_bytes = u64::from(width) * u64::from(f.bytes);
    let rows = u64::from(height);
    let row = if row == 0 { width_bytes } else { row };
    let extent = extent(width_bytes, rows, region.depth.max(1) as u64, row, image).unwrap_or(0);
    Transfer {
        width_bytes,
        rows,
        row,
        // Keep the original unsigned pitch for empty regions. A zero extent
        // rejects any overflow on a nonempty transfer before the pitch is used.
        image: if image == 0 { row.wrapping_mul(rows) } else { image },
        extent,
        level: 0,
        layer: 0,
        changes_format: 0,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn last_row_ends_the_span_without_trailing_padding() {
        assert_eq!(extent(64, 4, 2, 128, 1024), Some(1472));
        assert_eq!(extent(64, 4, 2, 64, 0), Some(512));
        assert_eq!(extent(64, 1, 3, 64, 1 << 63), None);
        assert_eq!(extent(1, 2, 2, 1 << 63, 0), None);
        assert_eq!(extent(0, 2, 2, 1 << 63, 0), Some(1));
    }
}
