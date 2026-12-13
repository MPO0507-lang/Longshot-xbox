//! CPU texture transfer bounds. The host checks the resulting guest span
//! before logging, dispatching to the renderer or marking a readback written.

use crate::layout::format;
use crate::view::View;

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
    let f = format(id);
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
        level: view.map_or(0, View::level),
        layer: view.map_or(0, View::layer) as u32,
        changes_format: i32::from(view.is_some_and(|v| v.changes_format(id))),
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
