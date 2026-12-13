//! Guest state objects from rx_nvn.h, copied by value into bind records.
//! All bit positions count from the low bit of the little-endian word.
//! Use bytes so a guest object need not be aligned like a host u64.

fn set<const N: usize>(dst: &mut [u8; N], shift: u32, width: u32, value: u64) {
    let mut bytes = [0; 8];
    bytes[..N].copy_from_slice(dst);
    let old = u64::from_le_bytes(bytes);
    let mask = ((1 << width) - 1) << shift;
    let new = (old & !mask) | ((value << shift) & mask);
    dst.copy_from_slice(&new.to_le_bytes()[..N]);
}

fn enabled(arg: u64) -> u8 {
    u8::from(arg as u8 != 0) // guest NVNboolean leaves the upper bytes unspecified
}

// Each entry borrows one checked guest object and the argument registers for
// this call. No reference survives the call. Only defaults reset unused bits.
macro_rules! state {
    ($name:ident, $size:literal, |$d:ident, $x:ident| $body:expr) => {
        #[allow(unsafe_code)]
        #[unsafe(no_mangle)]
        extern "C" fn $name($d: &mut [u8; $size], $x: &[u64; 8]) {
            $body
        }
    };
}

state!(hos_nvn_state_blend_defaults, 8, |d, _x| {
    // Source ONE (2), destination ZERO (1) and ADD (1), for both RGB and alpha.
    *d = (2u64 << 3 | 1 << 10 | 2 << 17 | 1 << 24 | 1 << 31 | 1 << 34).to_le_bytes();
});
state!(hos_nvn_state_blend_target, 8, |d, x| set(d, 0, 3, x[1]));
state!(hos_nvn_state_blend_func, 8, |d, x| {
    set(d, 3, 7, x[1]);
    set(d, 10, 7, x[2]);
    set(d, 17, 7, x[3]);
    set(d, 24, 7, x[4]);
});
state!(hos_nvn_state_blend_equation, 8, |d, x| {
    set(d, 31, 3, x[1]);
    set(d, 34, 3, x[2]);
});

state!(hos_nvn_state_color_defaults, 4, |d, _x| *d = [0, 0x83, 0, 0]); // ALWAYS, COPY
state!(hos_nvn_state_color_blend, 4, |d, x| {
    let target = x[1] as u32;
    if target < 8 {
        set(d, target, 1, enabled(x[2]).into());
    }
});
state!(hos_nvn_state_color_logic, 4, |d, x| set(d, 8, 4, x[1]));
state!(hos_nvn_state_color_alpha, 4, |d, x| set(d, 12, 4, x[1]));

state!(hos_nvn_state_channel_defaults, 4, |d, _x| d.fill(0xff));
state!(hos_nvn_state_channel_mask, 4, |d, x| {
    // The host ignores out-of-range targets before resolving the guest address.
    let mask = enabled(x[2]) | enabled(x[3]) << 1 | enabled(x[4]) << 2 | enabled(x[5]) << 3;
    set(d, (x[1] as u32 & 7) * 4, 4, mask.into());
});

// Only the first 10 of the guest's 24 reserved bytes are state.
state!(hos_nvn_state_ms_defaults, 10, |d, _x| {
    d.fill(0);
    d[0] = 1;
});
state!(hos_nvn_state_ms_enable, 10, |d, x| d[0] = enabled(x[1]));
state!(hos_nvn_state_ms_samples, 10, |d, x| d[1] = x[1] as u8);
state!(hos_nvn_state_ms_coverage, 10, |d, x| d[2] = enabled(x[1]));
state!(hos_nvn_state_ms_dither, 10, |d, x| d[3] = enabled(x[1]));
state!(hos_nvn_state_ms_raster, 10, |d, x| d[4] = x[1] as u8);
state!(hos_nvn_state_ms_locations, 10, |d, x| d[8] = enabled(x[1]));

state!(hos_nvn_state_polygon_defaults, 4, |d, _x| *d = [1 << 2 | 2 << 3, 0, 0, 0]); // CCW, FILL
state!(hos_nvn_state_polygon_cull, 4, |d, x| set(d, 0, 2, x[1]));
state!(hos_nvn_state_polygon_front, 4, |d, x| set(d, 2, 1, x[1]));
state!(hos_nvn_state_polygon_mode, 4, |d, x| set(d, 3, 2, x[1]));
state!(hos_nvn_state_polygon_offset, 4, |d, x| set(d, 5, 3, x[1]));

state!(hos_nvn_state_ds_defaults, 8, |d, _x| {
    // Depth write, LESS, ALWAYS on both faces, KEEP on all six outcomes.
    *d = (1u64 << 1 | 2 << 2 | 8 << 7 | 8 << 11 | 0x111111 << 15).to_le_bytes();
});
state!(hos_nvn_state_ds_test, 8, |d, x| set(d, 0, 1, enabled(x[1]).into()));
state!(hos_nvn_state_ds_write, 8, |d, x| set(d, 1, 1, enabled(x[1]).into()));
state!(hos_nvn_state_ds_depth, 8, |d, x| set(d, 2, 4, x[1]));
state!(hos_nvn_state_ds_stencil, 8, |d, x| set(d, 6, 1, enabled(x[1]).into()));
state!(hos_nvn_state_stencil_func, 8, |d, x| {
    if x[1] & 1 != 0 {
        set(d, 7, 4, x[2]);
    }
    if x[1] & 2 != 0 {
        set(d, 11, 4, x[2]);
    }
});
state!(hos_nvn_state_stencil_op, 8, |d, x| {
    let ops = (x[2] & 15) | (x[3] & 15) << 4 | (x[4] & 15) << 8;
    if x[1] & 1 != 0 {
        set(d, 15, 12, ops);
    }
    if x[1] & 2 != 0 {
        set(d, 27, 12, ops);
    }
});

state!(hos_nvn_state_attrib_defaults, 4, |d, _x| d.fill(0));
state!(hos_nvn_state_attrib_format, 4, |d, x| {
    set(d, 0, 8, x[1]);
    set(d, 8, 19, x[2]);
});
state!(hos_nvn_state_attrib_stream, 4, |d, x| set(d, 27, 5, x[1]));
state!(hos_nvn_state_stream_defaults, 8, |d, _x| d.fill(0));
state!(hos_nvn_state_stream_stride, 8, |d, x| d[..4].copy_from_slice(&(x[1] as u32).to_le_bytes()));
state!(hos_nvn_state_stream_divisor, 8, |d, x| d[4..].copy_from_slice(&(x[1] as u32).to_le_bytes()));
