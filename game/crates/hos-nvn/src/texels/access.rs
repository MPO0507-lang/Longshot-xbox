//! CPU texture copies. Keep each guest access in order, even after an
//! unmapped run. The renderer publishes a completed write once, at the end.

use super::{Region, format, transfer};
use crate::{Read, Write, layout::Desc};

#[repr(C)]
struct Access {
    gpu: u64,
    layer_size: u64,
    row: u64,
    image: u64,
    available: u64,
    level: u32,
    layer: u32,
    package: i32,
    write: i32,
}

const _: () = assert!(size_of::<Access>() == 56 && core::mem::offset_of!(Access, level) == 40);

/// # Safety
/// The descriptor prefix and region are readable on entry. The caller maps
/// the checked span for the transfer direction, or supplies its actual limit.
/// The callbacks are synchronous and retain no pointer. No borrow of guest
/// memory may cross a callback, since the transfer can target guest objects.
#[allow(unsafe_code)]
#[unsafe(no_mangle)]
unsafe extern "C" fn hos_nvn_replay_texels(
    desc: *const Desc,
    region: *const Region,
    a: &Access,
    data: *mut u8,
    read: Read,
    write: Write,
) -> i32 {
    const SHORT: i32 = 0;
    const SKIP: i32 = 1;
    const DONE: i32 = 2;
    // SAFETY: snapshot the initialized fields before invoking either callback.
    let (d, r) = unsafe { (desc.read_unaligned(), region.read_unaligned()) };
    let f = format(d.format);
    if f.bytes == 0 || a.level >= 32 {
        return SKIP;
    }
    let span = transfer(f, &r, a.row, a.image);
    if span.width_bytes == 0 || span.rows == 0 {
        return DONE;
    }
    let Ok(bytes) = u32::try_from(span.width_bytes) else { return SHORT };
    if span.extent == 0 || span.extent > a.available || data.is_null() {
        return SHORT;
    }
    let width = (d.width >> a.level).max(1).div_ceil(f.width);
    let height = if matches!(d.target, 0 | 3) { 1 } else { (d.height >> a.level).max(1).div_ceil(f.height) };
    let x = (r.x.max(0) as u32 / f.width).wrapping_mul(f.bytes);
    let y = r.y.max(0) as u32 / f.height;
    let rows = (span.rows as u32).min(height.saturating_sub(y));
    if rows == 0 {
        return DONE;
    }
    let (offset, th, td) = d.texel_level(a.package, a.level, f);
    let base = a.gpu.wrapping_add(offset);
    let linear = d.flags & 0x50 != 0;
    let stride = if linear { u64::from(d.pitch(f)) } else { 0 };
    let block = 512u64 << (th + td);
    let band = (u64::from(width) * u64::from(f.bytes)).div_ceil(64) * block;
    let slice = band.wrapping_mul(u64::from(height.div_ceil(8 << th)));
    for k in 0..r.depth.max(1) as u32 {
        let z = r.z.max(0) as u32 + k;
        let layer = if d.target != 2 {
            u64::from(a.layer.wrapping_add(z)).wrapping_mul(a.layer_size)
        } else if linear {
            // Linear volumes advance the caller's image, but reuse the same guest rows.
            0
        } else {
            let outer = u64::from(z >> td).wrapping_mul(slice);
            outer.wrapping_add(u64::from(z & ((1 << td) - 1)) << (9 + th))
        };
        let start = base.wrapping_add(layer);
        for i in 0..rows {
            let line = u64::from(k) * span.image + u64::from(i) * span.row;
            let copy = |gpu, xb: u32, n: u32| {
                let p = data.wrapping_add((line + u64::from(xb)) as usize);
                // SAFETY: extent covers the last byte of every run, including
                // overlapping strides. Only a read into data may modify it.
                if a.write != 0 {
                    unsafe { write(gpu, p.cast(), n.into()) };
                } else {
                    unsafe { read(gpu, p.cast(), n.into()) };
                }
            };
            let yy = u64::from(y + i);
            if linear {
                copy(start.wrapping_add(yy * stride).wrapping_add(x.into()), 0, bytes);
                continue;
            }
            // In a 64 by 8 GOB, the row selects bits 7, 5 and 4. Only
            // the column bits and block index change between 16-byte runs.
            let gob_y = ((yy & 4) << 5) | ((yy & 3) << 4);
            let tile_y = ((yy >> 3) & ((1 << th) - 1)) << 9;
            let row = start.wrapping_add((yy >> (3 + th)).wrapping_mul(band)).wrapping_add(tile_y + gob_y);
            let mut xb = 0;
            while xb < bytes {
                let xx = u64::from(x.wrapping_add(xb));
                let gob_x = ((xx & 32) << 3) | ((xx & 16) << 2) | (xx & 15);
                let n = (16 - (xx as u32 & 15)).min(bytes - xb);
                copy(row.wrapping_add((xx >> 6) * block + gob_x), xb, n);
                xb += n;
            }
        }
    }
    DONE
}
