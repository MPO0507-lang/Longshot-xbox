//! A texture of the game's read into RGBA8 on the player's PC: its first level, for what changes or shows one (a skin
//! that tints it, a model of the game's drawn by a mod). The formats the game's colour textures have: ASTC ([`super::astc`]), BC1, BC3, BC7 and
//! RGBA8. The values are as stored: an sRGB texture's are sRGB.
//!
//! The renderer has a decoder of its own (gpu/vk/texture_decode.cpp), which the game's start cannot wait for: the window's
//! thread loads the renderer after it. BC1, BC3 and BC7 here are that one's, the tables the BPTC specification's.

use super::{astc, bntx};

/// Why a texture is not read.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum DecodeError {
    /// Not a BNTX of one plain 2D texture (its BRTI's view 2D, of one layer, depth 1).
    #[error("it is not a plain 2D texture")]
    NotPlain,
    /// A format this does not read.
    #[error("its format, {format:#x}, is not one this reads (ASTC, BC1, BC3, BC7, RGBA8)")]
    Format {
        /// The format.
        format: u32,
    },
    /// A side over the limit.
    #[error("it is {width}x{height}: over {max} a side")]
    Side {
        /// Pixels across.
        width: u32,
        /// Pixels down.
        height: u32,
        /// The most.
        max: u32,
    },
    /// Its first level runs past the data its BRTI declares, or past the file's end.
    #[error("its first level runs past its declared data or its file's end")]
    PastEnd,
}

impl DecodeError {
    /// A stable code for the kind of error, which never changes meaning.
    #[must_use]
    pub fn code(&self) -> &'static str {
        match self {
            DecodeError::NotPlain => "decode.not_plain",
            DecodeError::Format { .. } => "decode.format",
            DecodeError::Side { .. } => "decode.side",
            DecodeError::PastEnd => "decode.past_end",
        }
    }
}

/// The first level of a BNTX's first texture: what the file says of it, and its pixels (RGBA8, rows top first), no side
/// over `max_side`.
pub fn texture(b: &[u8], max_side: u32) -> Result<(bntx::Info, Vec<u8>), DecodeError> {
    // (a view of 1 is plain 2D; a 2D array of one layer, a cube or a 3D texture is not, whatever its depth and layers)
    let i = bntx::header(b).filter(|i| i.view == 1 && i.depth <= 1 && i.layers <= 1).ok_or(DecodeError::NotPlain)?;
    if i.width == 0 || i.height == 0 || i.width > max_side || i.height > max_side {
        return Err(DecodeError::Side { width: i.width, height: i.height, max: max_side });
    }
    // (the level's own block height: lowered to its rows where the header's is taller, as NVN and the GPU lower every
    // level's, the first's too, and as the writer lays it out)
    block_of(i.format)?;
    let level = bntx::layout(i.format, i.width, i.height, 1, i.bh_log2).ok_or(DecodeError::NotPlain)?.levels[0];
    let out = pixels(b, &i, level, i.data, i.width, i.height)?;
    Ok((i, out))
}

/// The BNTX's first texture at the first of its levels with no side over `max_side` (one of its own mips, the size it
/// was made, not a shrunk copy): its pixels (RGBA8, rows top first), pixels across and down, **as the texture is
/// sampled**: each channel from the source its BRTI selects (a stored channel, zero or one), where [`texture`] gives the
/// stored channels. The level starts where the BRTI's table of levels says (checked against the data it declares and the
/// file). `Side` when even its last level is over.
pub fn texture_fit(b: &[u8], max_side: u32) -> Result<(Vec<u8>, u32, u32), DecodeError> {
    // (as `texture`: a view of 1 alone is plain 2D)
    let i = bntx::header(b).filter(|i| i.view == 1 && i.depth <= 1 && i.layers <= 1).ok_or(DecodeError::NotPlain)?;
    if i.width == 0 || i.height == 0 {
        return Err(DecodeError::NotPlain);
    }
    block_of(i.format)?;
    let levels = i.levels.clamp(1, bntx::MAX_LEVELS as u32);
    let layout = bntx::layout(i.format, i.width, i.height, levels, i.bh_log2).ok_or(DecodeError::NotPlain)?;
    // (the levels one after another from the first, each as its own block height lays it out: the file's own size
    //  says whether it holds them all; one that does not is read at its first level alone)
    let levels = if layout.total <= i.size { levels } else { 1 };
    for l in 0..levels {
        let (w, h) = ((i.width >> l).max(1), (i.height >> l).max(1));
        if w <= max_side && h <= max_side {
            // (the table's own entry for the level, not where the writer's layout would put it: a file may pad between)
            let at =
                i.mips.checked_add(8 * u64::from(l)).filter(|a| a.checked_add(8).is_some_and(|e| e <= b.len() as u64));
            let start = at.map_or(Err(DecodeError::PastEnd), |a| Ok(super::bfres::r64(b, a)))?;
            let mut out = pixels(b, &i, layout.levels[l as usize], start, w, h)?;
            select(&mut out, i.comp);
            return Ok((out, w, h));
        }
    }
    Err(DecodeError::Side { width: i.width, height: i.height, max: max_side })
}

/// The block of a format this reads (`bw`, `bh` pixels, `bytes`), else `Format`.
fn block_of(format: u32) -> Result<(u32, u32, u32), DecodeError> {
    let channels = format >> 8;
    let known = matches!(channels, 0x0B | 0x1A | 0x1C | 0x20 | 0x2D..=0x3A) && matches!(format & 0xFF, 1 | 6);
    bntx::format_block(format).filter(|_| known).ok_or(DecodeError::Format { format })
}

/// Each channel of `rgba` from the source its BRTI selects (`comp`: 2 red to 5 alpha of the stored, 0 zero, 1 one). A
/// source outside those leaves its channel as it is.
fn select(rgba: &mut [u8], comp: [u8; 4]) {
    if comp == [2, 3, 4, 5] {
        return;
    }
    for px in rgba.as_chunks_mut::<4>().0 {
        let stored = *px;
        for (j, c) in comp.iter().enumerate() {
            match *c {
                0 => px[j] = 0,
                1 => px[j] = 255,
                2..=5 => px[j] = stored[usize::from(*c - 2)],
                _ => {}
            }
        }
    }
}

/// One level's pixels, `width` x `height`, decoded from `start` (from the file's start), where the layout says its bytes
/// are.
fn pixels(
    b: &[u8],
    i: &bntx::Info,
    level: bntx::Level,
    start: u64,
    width: u32,
    height: u32,
) -> Result<Vec<u8>, DecodeError> {
    let channels = i.format >> 8;
    let (bw, bh, bytes) = block_of(i.format)?;
    // (the level within the data the BRTI declares, so nothing after it is read as pixels, and that within the file)
    let rel = start.checked_sub(i.data).ok_or(DecodeError::PastEnd)?;
    let within = rel.checked_add(level.size).is_some_and(|n| n <= i.size);
    let end = start.checked_add(level.size).filter(|e| within && *e <= b.len() as u64).ok_or(DecodeError::PastEnd)?;
    let tiled = &b[start as usize..end as usize];
    let (cols, rows) = (width.div_ceil(bw), height.div_ceil(bh));
    let linear = bntx::unswizzle(tiled, cols, rows, bytes, level.bh).ok_or(DecodeError::NotPlain)?;
    if channels == 0x0B {
        return Ok(linear);
    }
    let mut out = vec![0u8; width as usize * height as usize * 4];
    let mut px = vec![[0u8; 4]; (bw * bh) as usize];
    let srgb = i.format & 0xFF == 6;
    for (k, raw) in linear.chunks_exact(bytes as usize).enumerate() {
        match channels {
            0x1A => bc1(raw, false, &mut px),
            0x1C => {
                bc1(&raw[8..], true, &mut px);
                bc4_alpha(raw, &mut px);
            }
            0x20 => bc7(raw, &mut px),
            _ => {
                let mut block = [0u8; 16];
                block.copy_from_slice(raw);
                astc::block(&block, bw, bh, srgb, &mut px);
            }
        }
        let (x0, y0) = (k as u32 % cols * bw, k as u32 / cols * bh);
        for (n, p) in px.iter().enumerate() {
            let (x, y) = (x0 + n as u32 % bw, y0 + n as u32 / bw);
            if x < width && y < height {
                let at = (y as usize * width as usize + x as usize) * 4;
                out[at..at + 4].copy_from_slice(p);
            }
        }
    }
    Ok(out)
}

fn u16_at(b: &[u8], at: usize) -> u32 {
    u32::from(b[at]) | u32::from(b[at + 1]) << 8
}

/// A BC1 colour block; `opaque`: BC3's, always of four colours.
fn bc1(b: &[u8], opaque: bool, out: &mut [[u8; 4]]) {
    let (c0, c1) = (u16_at(b, 0), u16_at(b, 2));
    let wide = |c: u32| {
        let (r, g, bl) = ((c >> 11) & 31, (c >> 5) & 63, c & 31);
        [r << 3 | r >> 2, g << 2 | g >> 4, bl << 3 | bl >> 2]
    };
    let (p0, p1) = (wide(c0), wide(c1));
    let four = opaque || c0 > c1;
    let mix = |a: u32, b: u32| -> [u8; 4] {
        let c = |k: usize| ((a * p0[k] + b * p1[k] + (a + b) / 2) / (a + b)) as u8;
        [c(0), c(1), c(2), 255]
    };
    let palette =
        [mix(1, 0), mix(0, 1), if four { mix(2, 1) } else { mix(1, 1) }, if four { mix(1, 2) } else { [0; 4] }];
    let index = u16_at(b, 4) | u16_at(b, 6) << 16;
    for (k, o) in out.iter_mut().take(16).enumerate() {
        *o = palette[((index >> (2 * k)) & 3) as usize];
    }
}

/// A BC4 block's values, into the texels' alpha.
fn bc4_alpha(b: &[u8], out: &mut [[u8; 4]]) {
    let (a0, a1) = (u32::from(b[0]), u32::from(b[1]));
    let palette: [u8; 8] = core::array::from_fn(|k| {
        let k = k as u32;
        (match k {
            0 => a0,
            1 => a1,
            _ if a0 > a1 => (a0 * (8 - k) + a1 * (k - 1) + 3) / 7,
            6 => 0,
            7 => 255,
            _ => (a0 * (6 - k) + a1 * (k - 1) + 2) / 5,
        }) as u8
    });
    let index = (0..6).fold(0u64, |v, k| v | u64::from(b[2 + k]) << (8 * k));
    for (k, o) in out.iter_mut().take(16).enumerate() {
        o[3] = palette[((index >> (3 * k)) & 7) as usize];
    }
}

/// Which subset each texel is in: two subsets, a bit a texel.
#[rustfmt::skip]
const PART2: [u16; 64] = [
    0xcccc, 0x8888, 0xeeee, 0xecc8, 0xc880, 0xfeec, 0xfec8, 0xec80,
    0xc800, 0xffec, 0xfe80, 0xe800, 0xffe8, 0xff00, 0xfff0, 0xf000,
    0xf710, 0x008e, 0x7100, 0x08ce, 0x008c, 0x7310, 0x3100, 0x8cce,
    0x088c, 0x3110, 0x6666, 0x366c, 0x17e8, 0x0ff0, 0x718e, 0x399c,
    0xaaaa, 0xf0f0, 0x5a5a, 0x33cc, 0x3c3c, 0x55aa, 0x9696, 0xa55a,
    0x73ce, 0x13c8, 0x324c, 0x3bdc, 0x6996, 0xc33c, 0x9966, 0x0660,
    0x0272, 0x04e4, 0x4e40, 0x2720, 0xc936, 0x936c, 0x39c6, 0x639c,
    0x9336, 0x9cc6, 0x817e, 0xe718, 0xccf0, 0x0fcc, 0x7744, 0xee22,
];
/// Three subsets, two bits a texel.
#[rustfmt::skip]
const PART3: [u32; 64] = [
    0xaa68_5050, 0x6a5a_5040, 0x5a5a_4200, 0x5450_a0a8, 0xa5a5_0000, 0xa0a0_5050, 0x5555_a0a0, 0x5a5a_5050,
    0xaa55_0000, 0xaa55_5500, 0xaaaa_5500, 0x9090_9090, 0x9494_9494, 0xa4a4_a4a4, 0xa9a5_9450, 0x2a0a_4250,
    0xa594_5040, 0x0a42_5054, 0xa5a5_a500, 0x55a0_a0a0, 0xa8a8_5454, 0x6a6a_4040, 0xa4a4_5000, 0x1a1a_0500,
    0x0050_a4a4, 0xaaa5_9090, 0x1469_6914, 0x6969_1400, 0xa085_85a0, 0xaa82_1414, 0x50a4_a450, 0x6a5a_0200,
    0xa9a5_8000, 0x5090_a0a8, 0xa8a0_9050, 0x2424_2424, 0x00aa_5500, 0x2492_4924, 0x2449_9224, 0x50a5_0a50,
    0x500a_a550, 0xaaaa_4444, 0x6666_0000, 0xa5a0_a5a0, 0x50a0_50a0, 0x6928_6928, 0x44aa_aa44, 0x6666_6600,
    0xaa44_4444, 0x54a8_54a8, 0x9580_9580, 0x9696_9600, 0xa854_54a8, 0x8095_9580, 0xaa14_1414, 0x9696_0000,
    0xaaaa_1414, 0xa050_50a0, 0xa0a5_a5a0, 0x9600_0000, 0x4080_4080, 0xa9a8_a9a8, 0xaaaa_aa44, 0x2a4a_5254,
];
/// The second subset's anchor, of two.
#[rustfmt::skip]
const ANCHOR2: [u8; 64] = [
    15, 15, 15, 15, 15, 15, 15, 15, 15, 15, 15, 15, 15, 15, 15, 15,
    15, 2, 8, 2, 2, 8, 8, 15, 2, 8, 2, 2, 8, 8, 2, 2,
    15, 15, 6, 8, 2, 8, 15, 15, 2, 8, 2, 2, 2, 15, 15, 6,
    6, 2, 6, 8, 15, 15, 2, 2, 15, 15, 15, 15, 15, 2, 2, 15,
];
/// The second and the third subset's, of three.
#[rustfmt::skip]
const ANCHOR3: [[u8; 64]; 2] = [[
    3, 3, 15, 15, 8, 3, 15, 15, 8, 8, 6, 6, 6, 5, 3, 3,
    3, 3, 8, 15, 3, 3, 6, 10, 5, 8, 8, 6, 8, 5, 15, 15,
    8, 15, 3, 5, 6, 10, 8, 15, 15, 3, 15, 5, 15, 15, 15, 15,
    3, 15, 5, 5, 5, 8, 5, 10, 5, 10, 8, 13, 15, 12, 3, 3,
], [
    15, 8, 8, 3, 15, 15, 3, 8, 15, 15, 15, 15, 15, 15, 15, 8,
    15, 8, 15, 3, 15, 8, 15, 8, 3, 15, 6, 10, 15, 15, 10, 8,
    15, 3, 15, 10, 10, 8, 9, 10, 6, 15, 8, 15, 3, 6, 6, 8,
    15, 3, 15, 15, 15, 15, 15, 15, 15, 15, 15, 15, 3, 15, 15, 8,
]];
const WEIGHT2: [u32; 4] = [0, 21, 43, 64];
const WEIGHT3: [u32; 8] = [0, 9, 18, 27, 37, 46, 55, 64];
const WEIGHT4: [u32; 16] = [0, 4, 9, 13, 17, 21, 26, 30, 34, 38, 43, 47, 51, 55, 60, 64];

/// A BC7 mode: its subsets, and the bits of each of its parts.
struct Mode {
    subsets: usize,
    partition: u32,
    rotation: u32,
    selection: u32,
    colour: u32,
    alpha: u32,
    /// A low bit each endpoint.
    each: bool,
    /// A low bit each subset.
    shared: bool,
    index: u32,
    index2: u32,
}

const fn mode(n: [u32; 10]) -> Mode {
    Mode {
        subsets: n[0] as usize,
        partition: n[1],
        rotation: n[2],
        selection: n[3],
        colour: n[4],
        alpha: n[5],
        each: n[6] == 1,
        shared: n[7] == 1,
        index: n[8],
        index2: n[9],
    }
}

const MODES: [Mode; 8] = [
    mode([3, 4, 0, 0, 4, 0, 1, 0, 3, 0]),
    mode([2, 6, 0, 0, 6, 0, 0, 1, 3, 0]),
    mode([3, 6, 0, 0, 5, 0, 0, 0, 2, 0]),
    mode([2, 6, 0, 0, 7, 0, 1, 0, 2, 0]),
    mode([1, 0, 2, 1, 5, 6, 0, 0, 2, 3]),
    mode([1, 0, 2, 0, 7, 8, 0, 0, 2, 2]),
    mode([1, 0, 0, 0, 7, 7, 1, 0, 4, 0]),
    mode([2, 6, 0, 0, 5, 5, 1, 0, 2, 0]),
];

fn weight(bits: u32, k: u32) -> u32 {
    match bits {
        2 => WEIGHT2[(k & 3) as usize],
        3 => WEIGHT3[(k & 7) as usize],
        _ => WEIGHT4[(k & 15) as usize],
    }
}

/// A BC7 block; one of no mode is transparent black.
fn bc7(raw: &[u8], out: &mut [[u8; 4]]) {
    let mut block = [0u8; 16];
    block.copy_from_slice(&raw[..16]);
    let v = u128::from_le_bytes(block);
    let kind = v.trailing_zeros();
    let Some(m) = MODES.get(kind as usize) else {
        out.fill([0; 4]);
        return;
    };
    let mut at = kind + 1;
    let mut take = |n: u32| {
        let r = if n == 0 { 0 } else { ((v >> at) & ((1u128 << n) - 1)) as u32 };
        at += n;
        r
    };
    let (partition, rotation, selection) =
        (take(m.partition) as usize, take(m.rotation) as usize, take(m.selection) == 1);
    let ends = 2 * m.subsets;
    let mut e = [[0u32; 4]; 6];
    for c in 0..3 {
        for end in &mut e[..ends] {
            end[c] = take(m.colour);
        }
    }
    if m.alpha > 0 {
        for end in &mut e[..ends] {
            end[3] = take(m.alpha);
        }
    }
    let (mut colour, mut alpha) = (m.colour, m.alpha);
    if m.each || m.shared {
        let mut low = [0u32; 6];
        for l in &mut low[..if m.each { ends } else { m.subsets }] {
            *l = take(1);
        }
        for (k, end) in e[..ends].iter_mut().enumerate() {
            let p = low[if m.each { k } else { k / 2 }];
            for c in end.iter_mut() {
                *c = *c << 1 | p;
            }
        }
        colour += 1;
        alpha += u32::from(alpha > 0);
    }
    let wide = |x: u32, n: u32| (x << (8 - n) | x >> (2 * n - 8)) & 255;
    for end in &mut e[..ends] {
        for c in &mut end[..3] {
            *c = wide(*c, colour);
        }
        end[3] = if alpha > 0 { wide(end[3], alpha) } else { 255 };
    }
    let subset = |k: usize| match m.subsets {
        2 => usize::from((PART2[partition] >> k) & 1),
        3 => ((PART3[partition] >> (2 * k)) & 3) as usize,
        _ => 0,
    };
    let anchor = |k: usize| {
        k == 0
            || (m.subsets == 2 && k == usize::from(ANCHOR2[partition]))
            || (m.subsets == 3 && ANCHOR3.iter().any(|a| k == usize::from(a[partition])))
    };
    let first: [u32; 16] = core::array::from_fn(|k| take(m.index - u32::from(anchor(k))));
    let second: [u32; 16] =
        if m.index2 > 0 { core::array::from_fn(|k| take(m.index2 - u32::from(k == 0))) } else { first };
    for (k, o) in out.iter_mut().take(16).enumerate() {
        let (e0, e1) = (e[2 * subset(k)], e[2 * subset(k) + 1]);
        let one = weight(m.index, first[k]);
        let two = if m.index2 > 0 { weight(m.index2, second[k]) } else { one };
        let (wc, wa) = if selection { (two, one) } else { (one, two) };
        *o = core::array::from_fn(|c| {
            let w = if c == 3 { wa } else { wc };
            (((64 - w) * e0[c] + w * e1[c] + 32) >> 6) as u8
        });
        if rotation > 0 {
            o.swap(3, rotation - 1);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::assets::bc7 as encoder;

    #[test]
    fn a_texture_written_reads_back() {
        let px: Vec<u8> = (0..24 * 20 * 4).map(|i| (i * 7 % 251) as u8).collect();
        let file = bntx::from_rgba("T", bntx::format::RGBA8_SRGB, [2, 3, 4, 5], &px, 24, 20).unwrap();
        let (i, back) = texture(&file, 64).unwrap();
        assert_eq!((i.width, i.height), (24, 20));
        assert_eq!(back, px);
        assert_eq!(texture(&file, 16).unwrap_err().code(), "decode.side");
        assert_eq!(texture(b"nope", 16).unwrap_err().code(), "decode.not_plain");
    }

    #[test]
    fn texture_fit_applies_the_channel_selectors_and_texture_keeps_the_stored_channels() {
        let px: Vec<u8> = (0..8 * 8).flat_map(|k| [10 + k as u8, 100, 200, 30]).collect();
        // (alpha selects one; red and blue are swapped; green selects zero)
        let file = bntx::from_rgba("T", bntx::format::RGBA8_UNORM, [4, 0, 2, 1], &px, 8, 8).unwrap();
        let (got, w, h) = texture_fit(&file, 8).unwrap();
        assert_eq!((w, h), (8, 8));
        for (g, p) in got.as_chunks::<4>().0.iter().zip(px.as_chunks::<4>().0) {
            assert_eq!(*g, [p[2], 0, p[0], 255]);
        }
        assert_eq!(texture(&file, 8).unwrap().1, px, "the stored channels as they are");
    }

    #[test]
    fn texture_fit_reads_a_level_where_the_table_says_it_is() {
        let px: Vec<u8> = (0..16 * 16 * 4).map(|i| (i * 13 % 251) as u8).collect();
        let file = bntx::from_rgba("T", bntx::format::RGBA8_UNORM, [2, 3, 4, 5], &px, 16, 16).unwrap();
        let want = texture_fit(&file, 8).unwrap();
        assert_eq!((want.1, want.2), (8, 8));
        // (levels 1 and 2 swap places in the data and in the table: the writer's layout would read the wrong one)
        let i = bntx::header(&file).unwrap();
        let lay = bntx::layout(i.format, i.width, i.height, i.levels, i.bh_log2).unwrap();
        let (a, b) = (lay.levels[1], lay.levels[2]);
        assert_eq!(a.size, b.size);
        let mut moved = file.clone();
        let (pa, pb) = ((i.data + a.offset) as usize, (i.data + b.offset) as usize);
        let n = a.size as usize;
        let (first, second) = (file[pa..pa + n].to_vec(), file[pb..pb + n].to_vec());
        moved[pa..pa + n].copy_from_slice(&second);
        moved[pb..pb + n].copy_from_slice(&first);
        let t = i.mips as usize;
        moved[t + 8..t + 16].copy_from_slice(&(pb as u64).to_le_bytes());
        moved[t + 16..t + 24].copy_from_slice(&(pa as u64).to_le_bytes());
        assert_eq!(texture_fit(&moved, 8).unwrap(), want);
        // (a table entry past the file's end is refused, not read)
        let past = moved.len() as u64 + 4096;
        moved[t + 8..t + 16].copy_from_slice(&past.to_le_bytes());
        assert_eq!(texture_fit(&moved, 8).unwrap_err(), DecodeError::PastEnd);
    }

    #[test]
    fn a_format_the_decoder_does_not_read_is_a_format_error_whatever_its_layout() {
        let mut file = bntx::from_rgba("T", bntx::format::RGBA8_UNORM, [2, 3, 4, 5], &[0; 4 * 4 * 4], 4, 4).unwrap();
        // (the BRTI's format, 0x1D01: BC4, a format with a layout but none this reads)
        let brti = file.windows(4).position(|w| w == b"BRTI").unwrap();
        file[brti + 0x1C..brti + 0x20].copy_from_slice(&0x1D01u32.to_le_bytes());
        assert_eq!(texture(&file, 8).unwrap_err().code(), "decode.format");
        assert_eq!(texture_fit(&file, 8).unwrap_err().code(), "decode.format");
    }

    #[test]
    fn bc7_reads_what_the_encoder_wrote() {
        let at = |k: u32| [(k % 32 * 8) as u8, (k / 32 * 8) as u8, 90, if k % 64 < 32 { 255 } else { 200 }];
        let smooth: Vec<u8> = (0..32 * 32).flat_map(at).collect();
        let file = bntx::from_rgba("T", bntx::format::BC7_UNORM, [2, 3, 4, 5], &smooth, 32, 32).unwrap();
        let (_, back) = texture(&file, 64).unwrap();
        let worst = smooth.iter().zip(&back).map(|(a, b)| a.abs_diff(*b)).max().unwrap();
        assert!(worst <= 24, "{worst}");
        let one: [u8; 64] = core::array::from_fn(|k| [200, 100, 50, 255][k % 4]);
        let mut px = [[0u8; 4]; 16];
        bc7(&encoder::block(&one, false), &mut px);
        // (an opaque block in mode 6 keeps 7 bits of alpha and a low bit the colour chose: 254 or 255, as the GPU reads it)
        assert!(px.iter().all(|p| p[0].abs_diff(200) < 3 && p[1].abs_diff(100) < 3 && p[3] >= 254), "{px:?}");
    }

    /// A block of these fields, each `(bits, value)`, the lowest bit first (128 bits in all).
    fn fields(f: &[(u32, u32)]) -> [u8; 16] {
        let (mut v, mut at) = (0u128, 0);
        for &(n, x) in f {
            assert!(n == 32 || x < 1 << n, "{x} in {n} bits");
            v |= u128::from(x) << at;
            at += n;
        }
        assert_eq!(at, 128);
        v.to_le_bytes()
    }

    /// A BC7 mode's first fields: the mode, `mode` 0 bits then a 1.
    fn mode_bits(mode: u32) -> (u32, u32) {
        (mode + 1, 1 << mode)
    }

    /// The indices of a block: `bits` each, one less for the anchors (the index's top bit, 0, left out).
    fn indices(idx: &[u32; 16], bits: u32, anchors: &[usize]) -> Vec<(u32, u32)> {
        (0..16).map(|k| (bits - u32::from(anchors.contains(&k)), idx[k])).collect()
    }

    /// The specification's interpolation: `((64 - w) * e0 + w * e1 + 32) >> 6`.
    fn mix(e0: u8, e1: u8, w: u32) -> u8 {
        (((64 - w) * u32::from(e0) + w * u32::from(e1) + 32) >> 6) as u8
    }

    const W2: [u32; 4] = [0, 21, 43, 64];
    const W3: [u32; 8] = [0, 9, 18, 27, 37, 46, 55, 64];

    /// A partitioned block's texels: each its subset's endpoints `e[subset]` (8-bit, alpha 255 where none) mixed by its
    /// index's weight in `w`.
    fn partitioned(e: &[[[u8; 4]; 2]], sub: &[usize; 16], idx: &[u32; 16], w: &[u32]) -> Vec<[u8; 4]> {
        (0..16).map(|k| core::array::from_fn(|c| mix(e[sub[k]][0][c], e[sub[k]][1][c], w[idx[k] as usize]))).collect()
    }

    fn decoded(raw: &[u8; 16]) -> Vec<[u8; 4]> {
        let mut px = [[0u8; 4]; 16];
        bc7(raw, &mut px);
        px.to_vec()
    }

    /// The fields of a block's endpoints, channel by channel (each channel: every endpoint in turn).
    fn channels(raw: &[&[u32]], bits: u32) -> Vec<(u32, u32)> {
        raw.iter().flat_map(|c| c.iter().map(move |v| (bits, *v))).collect()
    }

    // The BC7 blocks below are built field by field in the BPTC specification's order for their mode; each subset's
    // texels and anchors are written out from the specification's partition tables (not this file's), the endpoints
    // widened by hand: (value << 1 | p-bit) where the mode has p-bits, then its bits repeated to 8 (5 bits: x << 3 | x
    // >> 2; 6: x << 2 | x >> 4; 7: x << 1 | x >> 6).

    /// Mode 0: three subsets (partition 0: 0011 0011 0211 2222, anchors 0, 3, 15), 4-bit RGB, a p-bit each endpoint,
    /// 3-bit indices. Endpoints (R, G, B, p): (1, 2, 0, 1) (14, 13, 15, 0) | (3, 4, 7, 0) (12, 11, 8, 1) | (5, 6, 9, 1)
    /// (10, 9, 6, 0): e.g. red 1 with p 1 is 00011, 24.
    #[test]
    fn bc7_mode_0_by_hand() {
        let idx = [3, 7, 0, 3, 5, 7, 1, 7, 0, 7, 2, 6, 4, 7, 0, 3];
        let mut f = vec![mode_bits(0), (4, 0)];
        f.extend(channels(
            &[&[1, 14, 3, 12, 5, 10], &[2, 13, 4, 11, 6, 9], &[0, 15, 7, 8, 9, 6], &[1, 0, 0, 1, 1, 0]],
            4,
        ));
        let n = f.len();
        f[n - 6..].iter_mut().for_each(|p| p.0 = 1); // (the p-bits are 1 bit each)
        f.extend(indices(&idx, 3, &[0, 3, 15]));
        let e = [
            [[24, 41, 8, 255], [231, 214, 247, 255]],
            [[49, 66, 115, 255], [206, 189, 140, 255]],
            [[90, 107, 156, 255], [165, 148, 99, 255]],
        ];
        let sub = [0, 0, 1, 1, 0, 0, 1, 1, 0, 2, 2, 1, 2, 2, 2, 2];
        assert_eq!(decoded(&fields(&f)), partitioned(&e, &sub, &idx, &W3));
    }

    /// Mode 1: two subsets (partition 17: 0111 0001 0000 0000, anchors 0, 2), 6-bit RGB, a p-bit each subset, 3-bit
    /// indices. Endpoints (R, G, B): (3, 20, 63) (60, 50, 0), p 1 | (40, 5, 17) (10, 33, 44), p 0.
    #[test]
    fn bc7_mode_1_by_hand() {
        let idx = [2, 7, 1, 7, 0, 6, 7, 3, 5, 7, 0, 4, 7, 1, 7, 2];
        let mut f = vec![mode_bits(1), (6, 17)];
        f.extend(channels(&[&[3, 60, 40, 10], &[20, 50, 5, 33], &[63, 0, 17, 44]], 6));
        f.extend([(1, 1), (1, 0)]);
        f.extend(indices(&idx, 3, &[0, 2]));
        let e = [[[14, 82, 255, 255], [243, 203, 2, 255]], [[161, 20, 68, 255], [40, 133, 177, 255]]];
        let sub = [0, 1, 1, 1, 0, 0, 0, 1, 0, 0, 0, 0, 0, 0, 0, 0];
        assert_eq!(decoded(&fields(&f)), partitioned(&e, &sub, &idx, &W3));
    }

    /// Mode 2: three subsets (partition 1: 0001 0011 2211 2221, anchors 0, 3, 8), 5-bit RGB, no p-bits, 2-bit indices.
    #[test]
    fn bc7_mode_2_by_hand() {
        let idx = [1, 3, 2, 0, 3, 0, 1, 3, 1, 2, 3, 0, 1, 3, 2, 3];
        let mut f = vec![mode_bits(2), (6, 1)];
        f.extend(channels(&[&[1, 30, 8, 20, 31, 0], &[2, 29, 16, 12, 0, 31], &[3, 28, 24, 4, 15, 16]], 5));
        f.extend(indices(&idx, 2, &[0, 3, 8]));
        let e = [
            [[8, 16, 24, 255], [247, 239, 231, 255]],
            [[66, 132, 198, 255], [165, 99, 33, 255]],
            [[255, 0, 123, 255], [0, 255, 132, 255]],
        ];
        let sub = [0, 0, 0, 1, 0, 0, 1, 1, 2, 2, 1, 1, 2, 2, 2, 1];
        assert_eq!(decoded(&fields(&f)), partitioned(&e, &sub, &idx, &W2));
    }

    /// Mode 3: two subsets (partition 34: 0101 1010 0101 1010, anchors 0, 6), 7-bit RGB, a p-bit each endpoint, 2-bit
    /// indices: each endpoint is its value << 1 | p, 8 bits with nothing to repeat.
    #[test]
    fn bc7_mode_3_by_hand() {
        let idx = [1, 3, 0, 2, 3, 1, 1, 3, 2, 0, 3, 1, 2, 3, 0, 3];
        let mut f = vec![mode_bits(3), (6, 34)];
        f.extend(channels(&[&[10, 120, 64, 3], &[20, 110, 1, 127], &[30, 100, 90, 50]], 7));
        f.extend([(1, 0), (1, 1), (1, 1), (1, 0)]);
        f.extend(indices(&idx, 2, &[0, 6]));
        let e = [[[20, 40, 60, 255], [241, 221, 201, 255]], [[129, 3, 181, 255], [6, 254, 100, 255]]];
        let sub = [0, 1, 0, 1, 1, 0, 1, 0, 0, 1, 0, 1, 1, 0, 1, 0];
        assert_eq!(decoded(&fields(&f)), partitioned(&e, &sub, &idx, &W2));
    }

    /// Mode 4: one subset, rotation 1 (alpha and red swapped after the mix), index selection 1 (colour by the 3-bit
    /// indices, alpha by the 2-bit ones), 5-bit RGB, 6-bit alpha: (4, 9, 31, 5) (27, 18, 0, 60).
    #[test]
    fn bc7_mode_4_by_hand() {
        let two = [1, 3, 0, 2, 3, 1, 2, 0, 3, 3, 1, 0, 2, 1, 3, 0];
        let three = [3, 7, 0, 5, 1, 6, 2, 7, 4, 0, 7, 3, 6, 1, 5, 2];
        let mut f = vec![mode_bits(4), (2, 1), (1, 1)];
        f.extend(channels(&[&[4, 27], &[9, 18], &[31, 0]], 5));
        f.extend(channels(&[&[5, 60]], 6));
        f.extend(indices(&two, 2, &[0]));
        f.extend(indices(&three, 3, &[0]));
        let (e0, e1) = ([33, 74, 255, 20], [222, 148, 0, 243]);
        let want: Vec<[u8; 4]> = (0..16)
            .map(|k| {
                let p: [u8; 4] = core::array::from_fn(|c| {
                    mix(e0[c], e1[c], if c == 3 { W2[two[k] as usize] } else { W3[three[k] as usize] })
                });
                [p[3], p[1], p[2], p[0]]
            })
            .collect();
        assert_eq!(decoded(&fields(&f)), want);
    }

    /// Mode 5: one subset, rotation 3 (alpha and blue swapped), 7-bit RGB, 8-bit alpha: (100, 50, 0, 16) (7, 77, 127,
    /// 240); colour and alpha each by their own 2-bit indices.
    #[test]
    fn bc7_mode_5_by_hand() {
        let colour = [1, 3, 0, 2, 3, 1, 2, 0, 3, 3, 1, 0, 2, 1, 3, 0];
        let alpha = [0, 1, 2, 3, 3, 2, 1, 0, 1, 1, 2, 2, 3, 0, 0, 3];
        let mut f = vec![mode_bits(5), (2, 3)];
        f.extend(channels(&[&[100, 7], &[50, 77], &[0, 127]], 7));
        f.extend(channels(&[&[16, 240]], 8));
        f.extend(indices(&colour, 2, &[0]));
        f.extend(indices(&alpha, 2, &[0]));
        let (e0, e1) = ([201, 100, 0, 16], [14, 155, 255, 240]);
        let want: Vec<[u8; 4]> = (0..16)
            .map(|k| {
                let p: [u8; 4] =
                    core::array::from_fn(|c| mix(e0[c], e1[c], W2[if c == 3 { alpha[k] } else { colour[k] } as usize]));
                [p[0], p[1], p[3], p[2]]
            })
            .collect();
        assert_eq!(decoded(&fields(&f)), want);
    }

    /// Mode 7: two subsets (partition 21: 0000 1000 1100 1110, anchors 0, 8), 5-bit RGBA, a p-bit each endpoint, 2-bit
    /// indices. Endpoints (R, G, B, A, p): (1, 31, 16, 0, 1) (30, 0, 8, 31, 0) | (12, 7, 24, 10, 0) (19, 25, 2, 21, 1).
    #[test]
    fn bc7_mode_7_by_hand() {
        let idx = [0, 3, 1, 2, 3, 0, 2, 1, 1, 3, 0, 2, 3, 1, 2, 3];
        let mut f = vec![mode_bits(7), (6, 21)];
        f.extend(channels(&[&[1, 30, 12, 19], &[31, 0, 7, 25], &[16, 8, 24, 2], &[0, 31, 10, 21]], 5));
        f.extend([(1, 1), (1, 0), (1, 0), (1, 1)]);
        f.extend(indices(&idx, 2, &[0, 8]));
        let e = [[[12, 255, 134, 4], [243, 0, 65, 251]], [[97, 56, 195, 81], [158, 207, 20, 174]]];
        let sub = [0, 0, 0, 0, 1, 0, 0, 0, 1, 1, 0, 0, 1, 1, 1, 0];
        assert_eq!(decoded(&fields(&f)), partitioned(&e, &sub, &idx, &W2));
    }

    /// The first texture's BRTI, from the file's info pointer.
    fn brti(file: &[u8]) -> usize {
        let at = |o: usize| u64::from_le_bytes(file[o..o + 8].try_into().unwrap()) as usize;
        at(at(0x28))
    }

    #[test]
    fn only_a_plain_2d_view_is_read() {
        let px = vec![7u8; 8 * 8 * 4];
        let mut file = bntx::from_rgba("T", bntx::format::RGBA8_UNORM, [2, 3, 4, 5], &px, 8, 8).unwrap();
        assert!(texture(&file, 64).is_ok());
        let p = brti(&file);
        for view in [0, 2, 3, 4, 5, 8] {
            // (a 2D array of one layer, a cube, a 3D texture: the BRTI's view says so even where depth and layers are 1)
            file[p + 0x5C] = view;
            assert_eq!(texture(&file, 64).unwrap_err().code(), "decode.not_plain", "view {view}");
        }
    }

    #[test]
    fn the_first_level_is_within_the_declared_data_and_the_file() {
        let px: Vec<u8> = (0..16 * 16 * 4).map(|i| i as u8).collect();
        let file = bntx::from_rgba("T", bntx::format::RGBA8_UNORM, [2, 3, 4, 5], &px, 16, 16).unwrap();
        let (i, _) = texture(&file, 64).unwrap();
        let level = bntx::layout(i.format, 16, 16, 1, i.bh_log2).unwrap().levels[0];
        // the BRTI declares less data than its first level takes: what follows would be read as pixels
        let mut short = file.clone();
        let p = brti(&short);
        short[p + 0x50..p + 0x54].copy_from_slice(&(level.size as u32 - 1).to_le_bytes());
        assert_eq!(texture(&short, 64).unwrap_err().code(), "decode.past_end");
        // the file ends inside the first level
        let cut = &file[..i.data as usize + level.size as usize / 2];
        assert_eq!(texture(cut, 64).unwrap_err().code(), "decode.past_end");
    }

    /// A header's block height taller than its first level's rows: the level is laid out with it lowered to them, as
    /// NVN and the GPU lower every level's (`bntx::layout`; level 0 too), and as the BNTX writer lays it out.
    #[test]
    fn a_first_level_shorter_than_its_block_height_reads_lowered() {
        let px: Vec<u8> = (0..32 * 8 * 4).map(|i| (i * 13 % 251) as u8).collect();
        let lay = bntx::layout(bntx::format::RGBA8_UNORM, 32, 8, 1, 1).unwrap();
        assert_eq!(lay.levels[0].bh, 0, "8 rows: one GOB high");
        let mut tiled = vec![0u8; lay.total as usize];
        bntx::swizzle(&px, 32, 8, 4, lay.levels[0].bh, &mut tiled);
        let file = bntx::write_tiled("T", bntx::format::RGBA8_UNORM, 32, 8, 1, 1, [2, 3, 4, 5], &tiled).unwrap();
        assert_eq!(texture(&file, 64).unwrap().1, px);
    }

    /// An ASTC 5x4 texture of 13x10 (3x3 blocks, the last column and row cut), each block a void extent of its own
    /// colour, tiled and written as the BNTX writer does: every pixel is its block's colour.
    #[test]
    fn astc_reads_through_the_bntx() {
        const ASTC_5X4_UNORM: u32 = 0x2E01;
        let colour = |k: u32| [(k * 25) as u8, (250 - k * 20) as u8, (k * 7 + 3) as u8, (200 + k) as u8];
        let mut linear = Vec::new();
        for k in 0..9 {
            linear.extend_from_slice(&0xFFFF_FFFF_FFFF_FDFCu64.to_le_bytes());
            for c in colour(k) {
                linear.extend_from_slice(&(u16::from(c) << 8 | 0x55).to_le_bytes());
            }
        }
        let bh = bntx::auto_block_height(ASTC_5X4_UNORM, 10);
        let lay = bntx::layout(ASTC_5X4_UNORM, 13, 10, 1, bh).unwrap();
        let mut tiled = vec![0u8; lay.total as usize];
        bntx::swizzle(&linear, 3, 3, 16, lay.levels[0].bh, &mut tiled);
        let file = bntx::write_tiled("T", ASTC_5X4_UNORM, 13, 10, 1, bh, [2, 3, 4, 5], &tiled).unwrap();
        let (i, px) = texture(&file, 64).unwrap();
        assert_eq!((i.width, i.height), (13, 10));
        let want: Vec<u8> = (0..10).flat_map(|y| (0..13).flat_map(move |x| colour(y / 4 * 3 + x / 5))).collect();
        assert_eq!(px, want);
    }

    #[test]
    fn bc1_and_bc3_by_hand() {
        // red and blue, four colours, the first row one of each
        let block = [0x00, 0xF8, 0x1F, 0x00, 0b1110_0100, 0, 0, 0];
        let mut px = [[0u8; 4]; 16];
        bc1(&block, false, &mut px);
        let row = [[255, 0, 0, 255], [0, 0, 255, 255], [170, 0, 85, 255], [85, 0, 170, 255], [255, 0, 0, 255]];
        assert_eq!(px[..5], row);
        // the other way about: three colours and none
        let block = [0x1F, 0x00, 0x00, 0xF8, 0b1110_0100, 0, 0, 0];
        bc1(&block, false, &mut px);
        assert_eq!(px[2..4], [[128, 0, 128, 255], [0, 0, 0, 0]]);
        bc4_alpha(&[255, 0, 0b0001_0000, 0, 0, 0, 0, 0], &mut px);
        assert_eq!((px[0][3], px[1][3]), (255, 219), "the second's index is 2: six sevenths");
    }
}
