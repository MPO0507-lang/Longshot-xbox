//! ASTC's 2D LDR blocks decoded, by the Khronos Data Format Specification's rules: most of the game's colour textures are
//! of it, and what changes or shows one (a skin that tints it, a model of the game's drawn by a mod) has to read it on
//! the player's PC.
//!
//! The LDR profile: a block of a reserved mode, a void extent of floats or of a wrong extent, or one whose sizes do not
//! add up is [`ERROR`], the specification's error colour. A partition of an HDR endpoint mode is [`ERROR`] too, the
//! block's other partitions decoded, and the block counts as an error (as ARM's astcenc and the renderer's texdecode
//! have it).

/// The colour of what is not a block.
pub const ERROR: [u8; 4] = [255, 0, 255, 255];

/// A quantisation: values of `bits` bits, with a trit or a quint above them.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct Quant {
    trit: bool,
    quint: bool,
    bits: u32,
}

const fn q(trit: u8, quint: u8, bits: u32) -> Quant {
    Quant { trit: trit == 1, quint: quint == 1, bits }
}

/// The quantisations, the smallest first (2 values to 256).
const QUANTS: [Quant; 21] = [
    q(0, 0, 1),
    q(1, 0, 0),
    q(0, 0, 2),
    q(0, 1, 0),
    q(1, 0, 1),
    q(0, 0, 3),
    q(0, 1, 1),
    q(1, 0, 2),
    q(0, 0, 4),
    q(0, 1, 2),
    q(1, 0, 3),
    q(0, 0, 5),
    q(0, 1, 3),
    q(1, 0, 4),
    q(0, 0, 6),
    q(0, 1, 4),
    q(1, 0, 5),
    q(0, 0, 7),
    q(0, 1, 5),
    q(1, 0, 6),
    q(0, 0, 8),
];
/// The smallest quantisation endpoints may have (6 values).
const ENDPOINTS_FROM: usize = 4;
/// Values of one block's endpoints, at most.
const VALUES: usize = 18;
/// Weights of one block, at most.
const WEIGHTS: usize = 64;

impl Quant {
    /// The bits `n` values take.
    fn size(self, n: u32) -> u32 {
        let mut s = n * self.bits;
        if self.trit {
            s += (8 * n).div_ceil(5);
        }
        if self.quint {
            s += (7 * n).div_ceil(3);
        }
        s
    }
}

fn bits(v: u128, at: u32, n: u32) -> u32 {
    if n == 0 || at >= 128 { 0 } else { ((v >> at) & ((1u128 << n) - 1)) as u32 }
}

fn bit(v: u32, k: u32) -> u32 {
    (v >> k) & 1
}

/// Five trits of their 8 bits.
fn trits(t: u32) -> [u32; 5] {
    let (c, t4, t3) = if (t >> 2) & 7 == 7 {
        (((t >> 5) & 7) << 2 | (t & 3), 2, 2)
    } else if (t >> 5) & 3 == 3 {
        (t & 31, 2, bit(t, 7))
    } else {
        (t & 31, bit(t, 7), (t >> 5) & 3)
    };
    let (t2, t1, t0) = if c & 3 == 3 {
        (2, bit(c, 4), bit(c, 3) << 1 | (bit(c, 2) & (1 - bit(c, 3))))
    } else if (c >> 2) & 3 == 3 {
        (2, 2, c & 3)
    } else {
        (bit(c, 4), (c >> 2) & 3, bit(c, 1) << 1 | (bit(c, 0) & (1 - bit(c, 1))))
    };
    [t0, t1, t2, t3, t4]
}

/// Three quints of their 7 bits.
fn quints(v: u32) -> [u32; 3] {
    if (v >> 1) & 3 == 3 && (v >> 5) & 3 == 0 {
        let n0 = 1 - bit(v, 0);
        return [4, 4, bit(v, 0) << 2 | (bit(v, 4) & n0) << 1 | (bit(v, 3) & n0)];
    }
    let (q2, c) = if (v >> 1) & 3 == 3 {
        (4, ((v >> 3) & 3) << 3 | ((!v >> 5) & 3) << 1 | (v & 1))
    } else {
        ((v >> 5) & 3, v & 31)
    };
    if c & 7 == 5 { [(c >> 3) & 3, 4, q2] } else { [c & 7, (c >> 3) & 3, q2] }
}

/// Values by integer sequence encoding, from bit `at` of `v`: each its trit or quint (0 for none) and its bits.
fn sequence(v: u128, at: u32, quant: Quant, out: &mut [(u32, u32)]) {
    let end = at + quant.size(out.len() as u32);
    let mut at = at;
    let mut take = |n: u32| {
        // (a sequence that ends inside a group: its missing bits are 0)
        let r = bits(v, at, n.min(end.saturating_sub(at)));
        at += n;
        r
    };
    if quant.trit {
        for group in out.chunks_mut(5) {
            let (mut t, mut low) = (0, [0u32; 5]);
            for (k, (n, shift)) in [(2, 0), (2, 2), (1, 4), (2, 5), (1, 7)].into_iter().enumerate() {
                low[k] = take(quant.bits);
                t |= take(n) << shift;
            }
            let d = trits(t);
            for (k, o) in group.iter_mut().enumerate() {
                *o = (d[k], low[k]);
            }
        }
    } else if quant.quint {
        for group in out.chunks_mut(3) {
            let (mut t, mut low) = (0, [0u32; 3]);
            for (k, (n, shift)) in [(3, 0), (2, 3), (2, 5)].into_iter().enumerate() {
                low[k] = take(quant.bits);
                t |= take(n) << shift;
            }
            let d = quints(t);
            for (k, o) in group.iter_mut().enumerate() {
                *o = (d[k], low[k]);
            }
        }
    } else {
        for o in out {
            *o = (0, take(quant.bits));
        }
    }
}

/// A value's bits repeated down to `to` bits.
fn repeated(m: u32, n: u32, to: u32) -> u32 {
    let v = m << (to - n);
    let (mut r, mut k) = (v, n);
    while k < to {
        r |= v >> k;
        k += n;
    }
    r & ((1 << to) - 1)
}

/// A specification's bit pattern (`b000b0bb0`: a letter the value's bit, a the lowest) for the value's bits.
fn pattern(s: &[u8], m: u32) -> u32 {
    s.iter().fold(0, |r, &c| r << 1 | if c == b'0' { 0 } else { bit(m, u32::from(c - b'a')) })
}

/// An endpoint value, 0 to 255.
fn endpoint(quant: Quant, d: u32, m: u32) -> i32 {
    if !quant.trit && !quant.quint {
        return repeated(m, quant.bits, 8) as i32;
    }
    let (b, c): (&[u8], u32) = match (quant.trit, quant.bits) {
        (true, 1) => (b"000000000", 204),
        (true, 2) => (b"b000b0bb0", 93),
        (true, 3) => (b"cb000cbcb", 44),
        (true, 4) => (b"dcb000dcb", 22),
        (true, 5) => (b"edcb000ed", 11),
        (true, _) => (b"fedcb000f", 5),
        (false, 1) => (b"000000000", 113),
        (false, 2) => (b"b0000bb00", 54),
        (false, 3) => (b"cb0000cbc", 26),
        (false, 4) => (b"dcb0000dc", 13),
        (false, _) => (b"edcb0000e", 6),
    };
    let a = if m & 1 == 1 { 511 } else { 0 };
    let t = (d * c + pattern(b, m)) ^ a;
    ((a & 0x80) | (t >> 2)) as i32
}

/// A weight, 0 to 64.
fn weight(quant: Quant, d: u32, m: u32) -> u32 {
    let r = match (quant.trit, quant.quint, quant.bits) {
        (false, false, n) => repeated(m, n, 6),
        (true, _, 0) => [0, 32, 63][d.min(2) as usize],
        (_, true, 0) => [0, 16, 32, 47, 63][d.min(4) as usize],
        (trit, _, n) => {
            let (b, c): (&[u8], u32) = match (trit, n) {
                (true, 1) => (b"0000000", 50),
                (true, 2) => (b"b000b0b", 23),
                (true, _) => (b"cb000cb", 11),
                (false, 1) => (b"0000000", 28),
                (false, _) => (b"b0000b0", 13),
            };
            let a = if m & 1 == 1 { 127 } else { 0 };
            let t = (d * c + pattern(b, m)) ^ a;
            (a & 0x20) | (t >> 2)
        }
    };
    if r > 32 { r + 1 } else { r }
}

/// The specification's `hash52`.
fn hash52(mut p: u32) -> u32 {
    p ^= p >> 15;
    p = p.wrapping_sub(p << 17);
    p = p.wrapping_add(p << 7);
    p = p.wrapping_add(p << 4);
    p ^= p >> 5;
    p = p.wrapping_add(p << 16);
    p ^= p >> 7;
    p ^= p >> 3;
    p ^= p << 6;
    p ^ (p >> 17)
}

/// The partition of a texel (the specification's `select_partition`, of a 2D block).
fn partition(seed: u32, x: u32, y: u32, n: u32, small: bool) -> usize {
    let (x, y) = if small { (x << 1, y << 1) } else { (x, y) };
    let seed = seed + (n - 1) * 1024;
    let r = hash52(seed);
    let three = if n == 3 { 6 } else { 5 };
    let two = if seed & 2 != 0 { 4 } else { 5 };
    let (even, odd) = if seed & 1 != 0 { (two, three) } else { (three, two) };
    let s: [u32; 8] = core::array::from_fn(|k| {
        let v = (r >> (4 * k)) & 15;
        (v * v) >> if k % 2 == 0 { even } else { odd }
    });
    let a = (s[0] * x + s[1] * y + (r >> 14)) & 63;
    let b = (s[2] * x + s[3] * y + (r >> 10)) & 63;
    let c = if n < 3 { 0 } else { (s[4] * x + s[5] * y + (r >> 6)) & 63 };
    let d = if n < 4 { 0 } else { (s[6] * x + s[7] * y + (r >> 2)) & 63 };
    if a >= b && a >= c && a >= d {
        0
    } else if b >= c && b >= d {
        1
    } else if c >= d {
        2
    } else {
        3
    }
}

type Colour = [i32; 4];

fn blue(c: Colour) -> Colour {
    [(c[0] + c[2]) >> 1, (c[1] + c[2]) >> 1, c[2], c[3]]
}

/// The specification's `bit_transfer_signed`: the offset (signed), then the base.
fn transfer(a: i32, b: i32) -> (i32, i32) {
    let base = (b >> 1) | (a & 0x80);
    let off = (a >> 1) & 0x3F;
    (if off & 0x20 != 0 { off - 0x40 } else { off }, base)
}

/// A partition's two endpoints of their values by their mode; `None` for an HDR mode.
fn endpoints(mode: u32, v: &[i32]) -> Option<(Colour, Colour)> {
    let grey = |l: i32, a: i32| [l, l, l, a];
    Some(match mode {
        0 => (grey(v[0], 255), grey(v[1], 255)),
        1 => {
            let l0 = (v[0] >> 2) | (v[1] & 0xC0);
            (grey(l0, 255), grey((l0 + (v[1] & 0x3F)).min(255), 255))
        }
        4 => (grey(v[0], v[2]), grey(v[1], v[3])),
        5 => {
            let ((o1, b0), (o3, b2)) = (transfer(v[1], v[0]), transfer(v[3], v[2]));
            (grey(b0, b2), grey((b0 + o1).clamp(0, 255), (b2 + o3).clamp(0, 255)))
        }
        6 | 10 => {
            let s = |k: usize| (v[k] * v[3]) >> 8;
            let (a0, a1) = if mode == 10 { (v[4], v[5]) } else { (255, 255) };
            ([s(0), s(1), s(2), a0], [v[0], v[1], v[2], a1])
        }
        8 | 12 => {
            let (a0, a1) = if mode == 12 { (v[6], v[7]) } else { (255, 255) };
            let (c0, c1) = ([v[0], v[2], v[4], a0], [v[1], v[3], v[5], a1]);
            if v[1] + v[3] + v[5] >= v[0] + v[2] + v[4] { (c0, c1) } else { (blue(c1), blue(c0)) }
        }
        9 | 13 => {
            let n = if mode == 13 { 4 } else { 3 };
            let (mut base, mut sum, mut turn) = ([255; 4], [255; 4], 0);
            for k in 0..n {
                let (o, b) = transfer(v[2 * k + 1], v[2 * k]);
                base[k] = b;
                sum[k] = b + o;
                if k < 3 {
                    turn += o;
                }
            }
            // (the sums are kept signed through the swap and blue contraction; the specification clamps at the end)
            let (e0, e1) = if turn >= 0 { (base, sum) } else { (blue(sum), blue(base)) };
            (e0.map(|c| c.clamp(0, 255)), e1.map(|c| c.clamp(0, 255)))
        }
        _ => return None,
    })
}

/// The weights' grid of a block's mode: across, down, its quantisation, whether of two planes; `None` for one reserved.
fn grid(m: u32) -> Option<(u32, u32, usize, bool)> {
    let (a, b) = ((m >> 5) & 3, (m >> 7) & 3);
    let (mut high, mut dual) = (bit(m, 9), bit(m, 10) == 1);
    let (r, w, h) = if m & 3 != 0 {
        let r = bit(m, 4) | (m & 3) << 1;
        let (w, h) = match (m >> 2) & 3 {
            0 => (b + 4, a + 2),
            1 => (b + 8, a + 2),
            2 => (a + 2, b + 8),
            _ if b & 2 != 0 => ((b & 1) + 2, a + 2),
            _ => (a + 2, (b & 1) + 6),
        };
        (r, w, h)
    } else {
        if (m >> 2) & 3 == 0 {
            return None;
        }
        let r = bit(m, 4) | ((m >> 2) & 3) << 1;
        let (w, h) = match (b, a) {
            (0, _) => (12, a + 2),
            (1, _) => (a + 2, 12),
            (2, _) => {
                (high, dual) = (0, false);
                (a + 6, ((m >> 9) & 3) + 6)
            }
            (_, 0) => (6, 10),
            (_, 1) => (10, 6),
            _ => return None,
        };
        (r, w, h)
    };
    (r >= 2).then(|| (w, h, (r - 2 + 6 * high) as usize, dual))
}

/// One block of `bw` x `bh` texels (4 to 12 a side), row by row into `out` (at least that many): `srgb` how its endpoints
/// are widened. Whether it is one: `false` for an error block, then `out` is [`ERROR`], but for a block with a partition
/// of an HDR endpoint mode, whose other partitions are decoded.
pub fn block(raw: &[u8; 16], bw: u32, bh: u32, srgb: bool, out: &mut [[u8; 4]]) -> bool {
    out.fill(ERROR);
    decode(raw, bw, bh, srgb, out) == Some(true)
}

/// `None` for an error block, `out` untouched; `Some(false)` for one with a partition of an HDR endpoint mode.
fn decode(raw: &[u8; 16], bw: u32, bh: u32, srgb: bool, out: &mut [[u8; 4]]) -> Option<bool> {
    let v = u128::from_le_bytes(*raw);
    if !(4..=12).contains(&bw) || !(4..=12).contains(&bh) || out.len() < (bw * bh) as usize {
        return None;
    }
    if bits(v, 0, 9) == 0x1FC {
        // (one colour, 16 bits a channel; bit 9 says they are floats, bits 10 and 11 are reserved and 1; the extent's
        // low coordinates below its high ones, or all four all ones)
        if bits(v, 9, 1) == 1 || bits(v, 10, 2) != 3 {
            return None;
        }
        let [s0, s1, t0, t1] = [12, 25, 38, 51].map(|at| bits(v, at, 13));
        if (s0 >= s1 || t0 >= t1) && [s0, s1, t0, t1] != [0x1FFF; 4] {
            return None;
        }
        out.fill(core::array::from_fn(|k| bits(v, 72 + 16 * k as u32, 8) as u8));
        return Some(true);
    }
    let (w, h, wq, dual) = grid(bits(v, 0, 11))?;
    let planes = if dual { 2 } else { 1 };
    let count = w * h * planes;
    if count as usize > WEIGHTS || w > bw || h > bh {
        return None;
    }
    let wquant = QUANTS[wq];
    let wbits = wquant.size(count);
    if !(24..=96).contains(&wbits) {
        return None;
    }
    let parts = bits(v, 11, 2) + 1;
    if parts == 4 && dual {
        return None;
    }
    // the endpoints' modes, and where their values are
    let mut below = 128 - wbits;
    let mut modes = [0u32; 4];
    let (seed, start) = if parts == 1 {
        modes[0] = bits(v, 13, 4);
        (0, 17)
    } else {
        let mut e = bits(v, 23, 6);
        if e & 3 == 0 {
            modes.fill(e >> 2);
        } else {
            let extra = 3 * parts - 4;
            below -= extra;
            e |= bits(v, below, extra) << 6;
            let base = (e & 3) - 1;
            for k in 0..parts {
                modes[k as usize] = (bit(e, 2 + k) + base) << 2 | (e >> (2 + parts + 2 * k)) & 3;
            }
        }
        (bits(v, 13, 10), 29)
    };
    let modes = &modes[..parts as usize];
    let plane = if dual {
        below -= 2;
        bits(v, below, 2) as usize
    } else {
        4
    };
    let sized = |m: u32| 2 * ((m >> 2) as usize + 1);
    let n: usize = modes.iter().map(|&m| sized(m)).sum();
    let room = below.checked_sub(start)?;
    if n > VALUES {
        return None;
    }
    let quant = *QUANTS[ENDPOINTS_FROM..].iter().rev().find(|q| q.size(n as u32) <= room)?;
    let mut coded = [(0u32, 0u32); VALUES];
    sequence(v, start, quant, &mut coded[..n]);
    let mut values = [0i32; VALUES];
    for (o, (d, m)) in values.iter_mut().zip(&coded[..n]) {
        *o = endpoint(quant, *d, *m);
    }
    let mut ends: [Option<(Colour, Colour)>; 4] = [None; 4];
    let mut at = 0;
    for (e, &m) in ends.iter_mut().zip(modes) {
        *e = endpoints(m, &values[at..at + sized(m)]);
        at += sized(m);
    }
    let ldr = ends[..modes.len()].iter().all(Option::is_some);
    // the weights, from the block's end, their bits turned about
    let mut coded = [(0u32, 0u32); WEIGHTS];
    sequence(v.reverse_bits(), 0, wquant, &mut coded[..count as usize]);
    let mut weights = [0u32; WEIGHTS];
    for (o, (d, m)) in weights.iter_mut().zip(&coded[..count as usize]) {
        *o = weight(wquant, *d, *m);
    }
    let (ds, dt) = ((1024 + bw / 2) / (bw - 1), (1024 + bh / 2) / (bh - 1));
    for t in 0..bh {
        for s in 0..bw {
            let (gs, gt) = ((ds * s * (w - 1) + 32) >> 6, (dt * t * (h - 1) + 32) >> 6);
            let (js, fs, jt, ft) = (gs >> 4, gs & 15, gt >> 4, gt & 15);
            let w11 = (fs * ft + 8) >> 4;
            let (w10, w01) = (ft - w11, fs - w11);
            let w00 = 16 + w11 - fs - ft;
            let at = |p: u32| {
                let g = |x: u32, y: u32| if x < w && y < h { weights[((y * w + x) * planes + p) as usize] } else { 0 };
                (g(js, jt) * w00 + g(js + 1, jt) * w01 + g(js, jt + 1) * w10 + g(js + 1, jt + 1) * w11 + 8) >> 4
            };
            let one = at(0);
            let other = if dual { at(1) } else { one };
            let p = if parts > 1 { partition(seed, s, t, parts, bw * bh < 31) } else { 0 };
            // (a partition of an HDR mode stays [`ERROR`])
            let Some((e0, e1)) = ends[p] else { continue };
            out[(t * bw + s) as usize] = core::array::from_fn(|c| {
                let k = if c == plane { other } else { one };
                let wide = |x: i32| (x as u32) << 8 | if srgb { 0x80 } else { x as u32 };
                (((wide(e0[c]) * (64 - k) + wide(e1[c]) * k + 32) >> 6) >> 8) as u8
            });
        }
    }
    Some(ldr)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// `n` bits of `v` into the block at bit `at`, the lowest first.
    fn put(b: &mut [u8; 16], at: u32, n: u32, v: u32) {
        for k in 0..n {
            let (i, s) = (((at + k) / 8) as usize, (at + k) % 8);
            b[i] = b[i] & !(1 << s) | (((v >> k) & 1) as u8) << s;
        }
    }

    /// A void extent of that colour (16 bits a channel), its low 64 bits as given.
    fn void_extent(low: u64, rgba: [u16; 4]) -> [u8; 16] {
        let mut raw = [0u8; 16];
        raw[..8].copy_from_slice(&low.to_le_bytes());
        for (k, c) in rgba.into_iter().enumerate() {
            raw[8 + 2 * k..10 + 2 * k].copy_from_slice(&c.to_le_bytes());
        }
        raw
    }

    #[test]
    fn one_colour() {
        // bits 0-8 0x1FC, bit 9 (floats) 0, bits 10 and 11 (reserved) 1, the extent's four 13-bit coordinates all ones
        let ok = 0xFFFF_FFFF_FFFF_FDFCu64;
        let mut raw = void_extent(ok, [0x1200, 0x3400, 0x5600, 0xFF00]);
        let mut out = [[0u8; 4]; 36];
        assert!(block(&raw, 6, 6, true, &mut out));
        assert!(out.iter().all(|p| *p == [0x12, 0x34, 0x56, 0xFF]));
        raw[1] |= 2; // (a colour of floats)
        assert!(!block(&raw, 6, 6, true, &mut out));
        assert_eq!(out[0], ERROR);
        assert!(!block(&[0; 16], 4, 4, true, &mut out), "a reserved mode");
    }

    /// The specification's void extent: bits 10 and 11 reserved and 1, and an extent whose low coordinates are below
    /// its high ones (or all four all ones). Any other is an error block, the error colour.
    #[test]
    fn a_void_extent_out_of_the_rules_is_an_error() {
        let colour = [0x1200, 0x3400, 0x5600, 0xFF00];
        let mut out = [[0u8; 4]; 16];
        let extent = |s0: u64, s1: u64, t0: u64, t1: u64| 0xDFC | s0 << 12 | s1 << 25 | t0 << 38 | t1 << 51;
        assert!(block(&void_extent(extent(1, 5, 2, 9), colour), 4, 4, false, &mut out), "an extent that grows");
        assert_eq!(out[0], [0x12, 0x34, 0x56, 0xFF]);
        for (what, low) in [
            ("bit 10 clear", 0xFFFF_FFFF_FFFF_F9FC),
            ("bit 11 clear", 0xFFFF_FFFF_FFFF_F5FC),
            ("low s above high s", extent(5, 1, 2, 9)),
            ("low t above high t", extent(1, 5, 9, 2)),
            ("low s equal to high s", extent(5, 5, 2, 9)),
            ("one coordinate short of all ones", extent(0x1FFF, 0x1FFF, 0x1FFF, 0x1FFE)),
        ] {
            assert!(!block(&void_extent(low, colour), 4, 4, false, &mut out), "{what}");
            assert!(out.iter().all(|p| *p == ERROR), "{what}");
        }
    }

    /// A 4x4 block of one partition, its 16 weights of 2 bits in a 4x4 grid (block mode 0x042: the specification's
    /// R = 100b, a 4x4 grid of weights of 4 values), all of `w` (0 or 3), endpoint mode `cem`, and its endpoint values: with
    /// 32 weight bits, 79 bits are left to at most 6 values, so they are 8 bits each (QUANT_256), stored as they are.
    fn one_partition(cem: u32, values: &[u32], w: u32) -> [u8; 16] {
        let mut b = [0u8; 16];
        put(&mut b, 0, 11, 0x042);
        put(&mut b, 13, 4, cem);
        for (k, v) in values.iter().enumerate() {
            put(&mut b, 17 + 8 * k as u32, 8, *v);
        }
        // (the weights from bit 127 down, each weight's bits turned about: 0 or 3 read the same either way)
        put(&mut b, 96, 32, if w == 3 { u32::MAX } else { 0 });
        b
    }

    /// Endpoint mode 9 (RGB, base and offset) with an offset that takes a sum below 0. By the specification: each
    /// pair by `bit_transfer_signed` (v1 = 0x40, v0 = 0: offset -32, base 0; v3 = v2 = 0: 0, 0; v5 = 0, v4 = 200:
    /// offset 0, base 100), so base (0, 0, 100), sums (-32, 0, 100). The offsets add to -32, below 0, so the endpoints
    /// are swapped and blue-contracted, signed: e0 = blue_contract(-32, 0, 100) = ((-32 + 100) >> 1, (0 + 100) >> 1,
    /// 100) = (34, 50, 100), e1 = blue_contract(0, 0, 100) = (50, 50, 100); then clamped to 0-255. (Clamping the sum
    /// first gives e0 (50, 50, 100).) A weight of 0 is e0 exactly (`(e * 257 * 64 + 32) >> 6 >> 8 = e`), 64 e1.
    #[test]
    fn rgb_offsets_are_clamped_after_the_blue_contraction() {
        let mut out = [[0u8; 4]; 16];
        let values = [0, 0x40, 0, 0, 200, 0];
        assert!(block(&one_partition(9, &values, 0), 4, 4, false, &mut out));
        assert!(out.iter().all(|p| *p == [34, 50, 100, 255]), "{:?}", out[0]);
        assert!(block(&one_partition(9, &values, 3), 4, 4, false, &mut out));
        assert!(out.iter().all(|p| *p == [50, 50, 100, 255]), "{:?}", out[0]);
    }

    /// An HDR endpoint mode (2, HDR luminance) in the LDR profile: the error colour, and an error block.
    #[test]
    fn an_hdr_endpoint_mode_is_an_error() {
        let mut out = [[0u8; 4]; 16];
        assert!(!block(&one_partition(2, &[10, 20], 0), 4, 4, false, &mut out));
        assert!(out.iter().all(|p| *p == ERROR));
    }

    /// ARM's astcenc, through the renderer's ASTC vectors (`texdecode_astc_vectors.vec`: random and hand-built blocks
    /// of the 14 footprints, made by `scripts/gen_texdecode_astc_vectors.py` from astcenc, no game data; each with
    /// whether astcenc calls it an error block and the FNV-1a 64 of its 8-bit decode, linear and sRGB). Every block,
    /// in both modes, is an error block exactly where astcenc says so and decodes to what astcenc gives, the error
    /// colour included. In sRGB, astcenc widens each endpoint as `(c << 8) | 0x80`, alpha included; so does this.
    #[test]
    fn blocks_decode_as_astcenc_does() {
        let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../..");
        // (#3754 moved it from tests/ to gpu/vk/tests/texture/)
        let v = ["gpu/vk/tests/texture/texdecode_astc_vectors.vec", "tests/texdecode_astc_vectors.vec"]
            .iter()
            .find_map(|p| std::fs::read(root.join(p)).ok())
            .expect("the renderer's ASTC vectors (texdecode_astc_vectors.vec)");
        assert_eq!(&v[..8], b"ASTCVEC1");
        let count = u32::from_le_bytes([v[8], v[9], v[10], v[11]]) as usize;
        assert_eq!(v.len(), 12 + count * 36);
        let fnv = |out: &[[u8; 4]]| {
            out.iter()
                .flatten()
                .fold(0xcbf2_9ce4_8422_2325u64, |h, c| (h ^ u64::from(*c)).wrapping_mul(0x100_0000_01b3))
        };
        let (mut errors, mut bad) = (0, Vec::new());
        for (i, r) in v[12..].as_chunks::<36>().0.iter().enumerate() {
            let (bw, bh) = (u32::from(r[0]), u32::from(r[1]));
            let raw: [u8; 16] = r[4..20].try_into().unwrap();
            for mode in 0..2 {
                let mut out = vec![[0xA5u8; 4]; (bw * bh) as usize];
                let ok = block(&raw, bw, bh, mode == 1, &mut out);
                let error = r[2] >> mode & 1 == 1;
                let want = u64::from_le_bytes(r[20 + 8 * mode..28 + 8 * mode].try_into().unwrap());
                errors += usize::from(error);
                if ok == error || fnv(&out) != want {
                    bad.push((i, mode, bw, bh, r[3]));
                }
            }
        }
        assert!(count > 4000 && errors > 2000, "{count} blocks, {errors} decodes astcenc calls errors");
        assert!(
            bad.is_empty(),
            "{} of {} decodes differ from astcenc's (block, sRGB, footprint, kind), the first {:?}",
            bad.len(),
            2 * count,
            &bad[..bad.len().min(8)]
        );
    }
}
