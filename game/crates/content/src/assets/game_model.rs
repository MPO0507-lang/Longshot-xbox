//! The game's own models (BFRES 10, `Model/<project>.<fmdb>.bfres.zs`) read into the [`gltf::Model`] a mod's glTF is read
//! into, for the world layer to draw (`gfx.gameModel`): each shape's triangles at one level of detail, at rest (the
//! skeleton's bind pose: a character stands as it was modelled, its arms out), with its material's base colour texture
//! (`Tex/<name>.bntx`) at the first of its mips no side of which is over the limit. Lit and drawn as a mod's model is:
//! not the game's shading.
//!
//! What it reads of the format (checked against the player's files: a character, an enemy, a building; the layout is
//! phive-bfres-tools' docs/bfres.md's, where it was read from 1,145 of the game's models). Every offset is checked
//! before it is read; a pointer is an offset from the file's start.
//! - The header: `"FRES    "`, version 10, one model (FMDL at the u64 at 0x28); the GPU region starts at the u64 at
//!   +0x08 of the buffer info (the u64 at 0xB0).
//! - The FMDL (0x78 bytes): its skeleton (+0x18), vertex buffers (+0x20, 0x58 bytes each, their count the u16 at +0x68),
//!   shapes (+0x28, 0x60 each, +0x6A) and materials (+0x38, 0xB0 each, +0x6C).
//! - A vertex buffer (FVTX): its attributes (+0x08, 0x10 bytes each: name, u32 format at +0x08, u16 offset at +0x0C and
//!   buffer at +0x0E; their count the u8 at +0x4C), its buffers' sizes (+0x30) and strides (+0x38), 0x10 bytes a buffer
//!   (their count the u8 at +0x4D), one after another from the GPU region's start plus the u32 at +0x48, each aligned to
//!   the u16 at +0x56; its vertices (the u32 at +0x50). `_p0` the position, `_n0` the normal, `_u0` the first texture
//!   coordinate, `_i0` the skinning matrices. A buffer that is not `FVTX` is a meshlet model's placeholder.
//! - A shape (FSHP): flags (+0x04; 0x10: packed meshlets, not read here: left out), its meshes (+0x18, 0x38 bytes each,
//!   one a level of detail, their count the u8 at +0x5B), material (u16 +0x52), bone (+0x54), vertex buffer (+0x56) and
//!   the bones a vertex has (u8 +0x5A). A mesh: its indices at the GPU region's start plus the u32 at +0x20, primitive
//!   (+0x24, 3 triangles), index format (+0x28: u8, u16, u32), count (+0x2C) and first vertex (+0x30, added to each).
//! - Where a vertex is: a shape whose vertices have no bone (0) is in its own bone's space; one bone each (1), `_i0`
//!   names one of the skeleton's matrices (its matrix-to-bone table, +0x18 of the FSKL, smooth then rigid: the u16s at
//!   +0x3A and +0x3C), the vertex in that bone's space; two or more, it is in the model's space at rest. A bone's rest
//!   transform is its parent's times its own (translation, rotation, scale: [`bfres::skeleton`]).
//! - A material: its textures' names (+0x20, as many as the larger of the u8s at +0xA2 and +0xA3) in its samplers'
//!   order (the dictionary at +0x38): the base colour is the `_a0` sampler's (else the first name ending `_Alb`).
//!
//! Made from the player's game on their PC, held in memory for the mod that asked: never written anywhere.

use std::collections::HashMap;

use super::bfres::{self, Rotation};
use super::{decode, gltf, png};

/// Why a model of the game's cannot be read: what is wrong, in words for the mod's author.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
#[error("{0}")]
pub struct GameModelError(pub String);

fn err<T>(why: impl Into<String>) -> Result<T, GameModelError> {
    Err(GameModelError(why.into()))
}

/// The most a model read may hold.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Limits {
    /// Triangles: a lower level of detail is taken while the first is over.
    pub triangles: usize,
    /// A texture's side, pixels: the first of its mips within it is read.
    pub texture_side: u32,
    /// Textures: the ones past it are left out (their parts untextured). The renderer draws at most 64 a model.
    pub textures: usize,
    /// Its vertices', indices' and textures' bytes together: a texture past it is left out (the part untextured).
    pub bytes: usize,
}

impl Default for Limits {
    fn default() -> Self {
        Self { triangles: 200_000, texture_side: 512, textures: 64, bytes: 64 << 20 }
    }
}

/// A model read: the model, the level of detail taken (0 the finest), and what was left out, in words.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Read {
    /// The model.
    pub model: gltf::Model,
    /// The level of detail its shapes were read at (a shape with fewer: its last).
    pub lod: usize,
    /// What was left out and why (a meshlet shape, a texture the game has no file of or one not decoded).
    pub notes: Vec<String>,
}

/// What reads one of the game's textures by its name (`Tex/<name>.bntx`, decoded from `.zs`): `None` when the game has
/// none.
pub type Textures<'f> = dyn FnMut(&str) -> Option<Vec<u8>> + 'f;

const MAX_SHAPES: u64 = 4096;
const MAX_ATTRS: u64 = 64;
const MAX_KEYS: u64 = 4096;

/// A rest transform: three rows of four (rotation and scale, then translation).
type Mat = [[f32; 4]; 3];

const IDENTITY: Mat = [[1.0, 0.0, 0.0, 0.0], [0.0, 1.0, 0.0, 0.0], [0.0, 0.0, 1.0, 0.0]];

fn mul(a: &Mat, b: &Mat) -> Mat {
    let mut o = [[0.0f32; 4]; 3];
    for (i, row) in o.iter_mut().enumerate() {
        for (j, v) in row.iter_mut().enumerate() {
            *v = a[i][0] * b[0][j] + a[i][1] * b[1][j] + a[i][2] * b[2][j] + if j == 3 { a[i][3] } else { 0.0 };
        }
    }
    o
}

fn point(m: &Mat, p: [f32; 3]) -> [f32; 3] {
    [0, 1, 2].map(|i| m[i][0] * p[0] + m[i][1] * p[1] + m[i][2] * p[2] + m[i][3])
}

fn direction(m: &Mat, d: [f32; 3]) -> [f32; 3] {
    let v = [0, 1, 2].map(|i| m[i][0] * d[0] + m[i][1] * d[1] + m[i][2] * d[2]);
    unit(v)
}

/// The matrix a normal is turned by: the inverse transpose of `m`'s turn and scale, as its cofactors times the sign of
/// its determinant (its length does not matter: the normal is made a [`unit`]), so a bone scaled more along one axis than another leaves
/// the normals square to the surface, and a mirror mirrors them.
fn normal_matrix(m: &Mat) -> Mat {
    let c = |r0: usize, r1: usize, c0: usize, c1: usize| m[r0][c0] * m[r1][c1] - m[r0][c1] * m[r1][c0];
    let cof = [
        [c(1, 2, 1, 2), -c(1, 2, 0, 2), c(1, 2, 0, 1)],
        [-c(0, 2, 1, 2), c(0, 2, 0, 2), -c(0, 2, 0, 1)],
        [c(0, 1, 1, 2), -c(0, 1, 0, 2), c(0, 1, 0, 1)],
    ];
    let s = if det(m) < 0.0 { -1.0 } else { 1.0 };
    cof.map(|row| [row[0] * s, row[1] * s, row[2] * s, 0.0])
}

/// The determinant of `m`'s turn and scale: negative for a mirror (a negative scale), which winds triangles the other way.
fn det(m: &Mat) -> f32 {
    m[0][0] * (m[1][1] * m[2][2] - m[1][2] * m[2][1]) - m[0][1] * (m[1][0] * m[2][2] - m[1][2] * m[2][0])
        + m[0][2] * (m[1][0] * m[2][1] - m[1][1] * m[2][0])
}

/// Whether a texture name the model file gives is one to look up as `Tex/<name>.bntx.zs`: 1 to 127 letters, digits, `_`,
/// `-` and `.`, not starting with a dot (no folder, from a damaged file).
fn texture_name_ok(n: &str) -> bool {
    (1..=127).contains(&n.len())
        && !n.starts_with('.')
        && n.bytes().all(|c| c.is_ascii_alphanumeric() || b"_-.".contains(&c))
}

fn unit(v: [f32; 3]) -> [f32; 3] {
    let l = (v[0] * v[0] + v[1] * v[1] + v[2] * v[2]).sqrt();
    if l > 1e-8 && l.is_finite() { v.map(|c| c / l) } else { [0.0, 1.0, 0.0] }
}

/// A bone's own rest transform: translation times rotation times scale.
fn local(b: &bfres::Bone) -> Mat {
    let r = match b.rotation {
        Rotation::Euler([x, y, z]) => {
            let (sx, cx, sy, cy, sz, cz) = (x.sin(), x.cos(), y.sin(), y.cos(), z.sin(), z.cos());
            // (x first, then y, then z)
            [
                [cy * cz, sx * sy * cz - cx * sz, cx * sy * cz + sx * sz],
                [cy * sz, sx * sy * sz + cx * cz, cx * sy * sz - sx * cz],
                [-sy, sx * cy, cx * cy],
            ]
        }
        Rotation::Quaternion([x, y, z, w]) => [
            [1.0 - 2.0 * (y * y + z * z), 2.0 * (x * y - z * w), 2.0 * (x * z + y * w)],
            [2.0 * (x * y + z * w), 1.0 - 2.0 * (x * x + z * z), 2.0 * (y * z - x * w)],
            [2.0 * (x * z - y * w), 2.0 * (y * z + x * w), 1.0 - 2.0 * (x * x + y * y)],
        ],
    };
    let s = b.scale;
    [0, 1, 2].map(|i| [r[i][0] * s[0], r[i][1] * s[1], r[i][2] * s[2], b.translation[i]])
}

/// Each bone's rest transform in the model's space (its parents' times its own; a chain past the skeleton's size is cut).
fn rest(bones: &[bfres::Bone]) -> Vec<Mat> {
    let own: Vec<Mat> = bones.iter().map(local).collect();
    (0..bones.len())
        .map(|i| {
            let mut m = own[i];
            let mut p = bones[i].parent;
            let mut steps = 0;
            while let Some(k) = p
                && steps < bones.len()
            {
                m = mul(&own[k], &m);
                p = bones[k].parent;
                steps += 1;
            }
            m
        })
        .collect()
}

/// A half float's value.
fn half(h: u16) -> f32 {
    let (s, e, m) = (u32::from(h >> 15), u32::from((h >> 10) & 0x1F), u32::from(h & 0x3FF));
    let v = match e {
        0 => (m as f32) * (1.0 / 16_777_216.0),
        31 => {
            if m == 0 {
                f32::INFINITY
            } else {
                f32::NAN
            }
        }
        _ => f32::from_bits(((e + 112) << 23) | (m << 13)),
    };
    if s == 1 { -v } else { v }
}

/// An attribute's value at `at` in its format: up to four components (the rest 0); `None` for a format this does not read.
fn attribute(b: &[u8], at: usize, format: u32) -> Option<[f32; 4]> {
    let (ty, layout) = (format & 0xFF, (format >> 8) & 0xFF);
    let mut out = [0.0f32; 4];
    if layout == 0x0E {
        // (10, 10, 10 and 2 bits: three components)
        let v = crate::bin::u32_at(b, at)?;
        for (k, o) in out.iter_mut().take(3).enumerate() {
            let c = (v >> (10 * k)) & 0x3FF;
            *o = match ty {
                2 => ((if c >= 512 { c as i32 - 1024 } else { c as i32 }) as f32 / 511.0).max(-1.0),
                1 => c as f32 / 1023.0,
                _ => return None,
            };
        }
        return Some(out);
    }
    let (n, size) = match layout {
        0x02 => (1, 1),
        0x09 => (2, 1),
        0x0B => (4, 1),
        0x0A => (1, 2),
        0x12 => (2, 2),
        0x15 => (4, 2),
        0x14 => (1, 4),
        0x17 => (2, 4),
        0x18 => (3, 4),
        0x19 => (4, 4),
        _ => return None,
    };
    let raw = b.get(at..at.checked_add(n * size)?)?;
    for (k, o) in out.iter_mut().take(n).enumerate() {
        let c = &raw[k * size..(k + 1) * size];
        let u = match size {
            1 => u32::from(c[0]),
            2 => u32::from(u16::from_le_bytes([c[0], c[1]])),
            _ => u32::from_le_bytes([c[0], c[1], c[2], c[3]]),
        };
        let bits = 8 * size as u32;
        let signed = |u: u32| -> i64 {
            let v = i64::from(u);
            if v >= 1 << (bits - 1) { v - (1 << bits) } else { v }
        };
        *o = match ty {
            1 => (f64::from(u) / ((1u64 << bits) - 1) as f64) as f32,
            2 => ((signed(u) as f64 / ((1i64 << (bits - 1)) - 1) as f64) as f32).max(-1.0),
            3 | 6 => u as f32,
            4 | 7 => signed(u) as f32,
            5 => match size {
                2 => half(u as u16),
                4 => f32::from_bits(u),
                _ => return None,
            },
            _ => return None,
        };
    }
    Some(out)
}

/// The file with its reads checked.
struct F<'a> {
    b: &'a [u8],
}

impl<'a> F<'a> {
    fn fits(&self, at: u64, k: u64) -> bool {
        let n = self.b.len() as u64;
        at <= n && n - at >= k
    }
    fn need(&self, at: u64, k: u64, what: &str) -> Result<(), GameModelError> {
        if self.fits(at, k) { Ok(()) } else { err(format!("{what} at {at:#x} is past the file's end")) }
    }
    fn u8(&self, at: u64) -> u32 {
        usize::try_from(at).ok().and_then(|a| self.b.get(a)).map_or(0, |&v| u32::from(v))
    }
    fn u16(&self, at: u64) -> u32 {
        bfres::r16(self.b, at)
    }
    fn u32(&self, at: u64) -> u32 {
        bfres::r32(self.b, at)
    }
    fn u64(&self, at: u64) -> u64 {
        bfres::r64(self.b, at)
    }
    /// A string by its pointer: its u16 length, then its bytes.
    fn str_at(&self, p: u64) -> Option<String> {
        if p == 0 || !self.fits(p, 2) {
            return None;
        }
        let len = u64::from(self.u16(p));
        if len > 1024 || !self.fits(p + 2, len) {
            return None;
        }
        Some(crate::bin::lossy(&self.b[(p + 2) as usize..(p + 2 + len) as usize]))
    }
    /// A dictionary's keys, in its order.
    fn dict_keys(&self, at: u64) -> Vec<String> {
        if at == 0 || !self.fits(at, 8) {
            return Vec::new();
        }
        let n = u64::from(self.u32(at + 4)).min(MAX_KEYS);
        (1..=n).filter_map(|i| self.str_at(self.u64(at + 8 + 16 * i + 8))).collect()
    }
}

/// A vertex buffer's attributes (name, format, offset, buffer), its buffers (start, size, stride) and vertex count.
struct Vb {
    attrs: Vec<(String, u32, u32, u32)>,
    bufs: Vec<(u64, u64, u64)>,
    count: u32,
}

impl Vb {
    fn read(f: &F<'_>, v: u64, gpu: u64) -> Result<Option<Vb>, GameModelError> {
        f.need(v, 0x58, "a vertex buffer")?;
        if &f.b[v as usize..v as usize + 4] != b"FVTX" {
            return Ok(None);
        }
        if gpu == 0 {
            return err("a vertex buffer, and no GPU region");
        }
        let (na, nb) = (u64::from(f.u8(v + 0x4C)), u64::from(f.u8(v + 0x4D)));
        if na > MAX_ATTRS {
            return err("a vertex buffer with too many attributes");
        }
        let aa = f.u64(v + 8);
        f.need(aa, 0x10 * na, "a vertex buffer's attributes")?;
        let mut attrs = Vec::new();
        for j in 0..na {
            let a = aa + 0x10 * j;
            let name = f.str_at(f.u64(a)).unwrap_or_default();
            attrs.push((name, f.u32(a + 8), f.u16(a + 0xC), f.u16(a + 0xE)));
        }
        let (sizes, strides) = (f.u64(v + 0x30), f.u64(v + 0x38));
        f.need(sizes, 0x10 * nb, "a vertex buffer's sizes")?;
        f.need(strides, 0x10 * nb, "a vertex buffer's strides")?;
        let align = u64::from(f.u16(v + 0x56)).max(1);
        let mut at = u64::from(f.u32(v + 0x48));
        let mut bufs = Vec::new();
        for j in 0..nb {
            let size = u64::from(f.u32(sizes + 0x10 * j));
            at = at.div_ceil(align) * align;
            let start = gpu.checked_add(at).ok_or_else(|| GameModelError("a vertex buffer past the end".into()))?;
            f.need(start, size, "a vertex buffer's data")?;
            bufs.push((start, size, u64::from(f.u32(strides + 0x10 * j))));
            at += size;
        }
        Ok(Some(Vb { attrs, bufs, count: f.u32(v + 0x50) }))
    }

    /// Attribute `name` of vertex `i`, `None` when it has none (or it is past its buffer).
    fn get(&self, f: &F<'_>, name: &str, i: u32) -> Option<[f32; 4]> {
        let &(_, format, offset, buffer) = self.attrs.iter().find(|a| a.0 == name)?;
        let &(start, size, stride) = self.bufs.get(buffer as usize)?;
        let rel = stride.checked_mul(u64::from(i))?.checked_add(u64::from(offset))?;
        // (the widest attribute is 16 bytes)
        if rel >= size {
            return None;
        }
        let at = usize::try_from(start + rel).ok()?;
        let end = usize::try_from(start + size).ok()?;
        attribute(&f.b[..end.min(f.b.len())], at, format)
    }
}

/// One level of detail of a shape: its primitive, index format, count, first vertex and where its indices are.
#[derive(Clone, Copy)]
struct Lod {
    primitive: u32,
    format: u32,
    count: u32,
    first: u32,
    at: u64,
}

struct Shape {
    material: u32,
    bone: u32,
    vb: u32,
    skin: u32,
    lods: Vec<Lod>,
}

/// The model of a game model file's bytes (decoded, not `.zs`). `textures` reads a texture by its name.
///
/// # Errors
/// What is wrong with the file, or a cap it is over even at its coarsest level of detail.
pub fn read(b: &[u8], textures: &mut Textures<'_>, limits: &Limits) -> Result<Read, GameModelError> {
    let f = F { b };
    if b.len() < 0x100 || &b[..8] != b"FRES    " {
        return err("not a model of the game's (no FRES header)");
    }
    if (f.u32(8) >> 16) & 0xFF != 10 {
        return err(format!("a model of version {}, not 10", (f.u32(8) >> 16) & 0xFF));
    }
    if f.u16(0xDC) != 1 {
        return err(format!("{} models in the file, not one", f.u16(0xDC)));
    }
    let fmdl = f.u64(0x28);
    f.need(fmdl, 0x78, "the model")?;
    if &b[fmdl as usize..fmdl as usize + 4] != b"FMDL" {
        return err("no FMDL where the header says");
    }
    let bi = f.u64(0xB0);
    let gpu = if bi != 0 && f.fits(bi, 0x10) { f.u64(bi + 8) } else { 0 };
    // the skeleton at rest, and its matrices' bones
    let bones = bfres::skeleton(b).map_err(|e| GameModelError(format!("its skeleton: {e}")))?;
    let world = rest(&bones);
    let fskl = f.u64(fmdl + 0x18);
    f.need(fskl, 0x40, "the skeleton")?;
    let n_mat = u64::from(f.u16(fskl + 0x3A)) + u64::from(f.u16(fskl + 0x3C));
    let mtb = f.u64(fskl + 0x18);
    let matrix_bone: Vec<u32> =
        if n_mat > 0 && f.fits(mtb, 2 * n_mat) { (0..n_mat).map(|i| f.u16(mtb + 2 * i)).collect() } else { Vec::new() };
    // the materials: each one's base colour texture's name
    let (mat_at, nmat) = (f.u64(fmdl + 0x38), u64::from(f.u16(fmdl + 0x6C)));
    f.need(mat_at, 0xB0 * nmat, "the materials")?;
    let mut base: Vec<Option<String>> = Vec::new();
    for k in 0..nmat {
        let m = mat_at + 0xB0 * k;
        let (arr, n) = (f.u64(m + 0x20), u64::from(f.u8(m + 0xA2).max(f.u8(m + 0xA3))));
        let names: Vec<String> = if arr != 0 && f.fits(arr, 8 * n) {
            (0..n).map(|t| f.str_at(f.u64(arr + 8 * t)).unwrap_or_default()).collect()
        } else {
            Vec::new()
        };
        let samplers = f.dict_keys(f.u64(m + 0x38));
        let by_sampler = samplers.iter().position(|s| s == "_a0").and_then(|i| names.get(i)).filter(|s| !s.is_empty());
        let by_name = || names.iter().find(|s| s.ends_with("_Alb"));
        base.push(by_sampler.or_else(by_name).cloned());
    }
    // the shapes and their levels of detail
    let (sh_at, ns) = (f.u64(fmdl + 0x28), u64::from(f.u16(fmdl + 0x6A)));
    if ns > MAX_SHAPES {
        return err("too many shapes");
    }
    f.need(sh_at, 0x60 * ns, "the shapes")?;
    let (va, nv) = (f.u64(fmdl + 0x20), u64::from(f.u16(fmdl + 0x68)));
    f.need(va, 0x58 * nv, "the vertex buffers")?;
    let mut out = Read::default();
    let mut shapes = Vec::new();
    let mut meshlets = 0;
    for k in 0..ns {
        let s = sh_at + 0x60 * k;
        if f.u32(s + 4) & 0x10 != 0 {
            meshlets += 1;
            continue;
        }
        let (meshes, nmesh) = (f.u64(s + 0x18), u64::from(f.u8(s + 0x5B)));
        f.need(meshes, 0x38 * nmesh, "a shape's meshes")?;
        let lods = (0..nmesh)
            .map(|l| {
                let e = meshes + 0x38 * l;
                Lod {
                    at: u64::from(f.u32(e + 0x20)),
                    primitive: f.u32(e + 0x24),
                    format: f.u32(e + 0x28),
                    count: f.u32(e + 0x2C),
                    first: f.u32(e + 0x30),
                }
            })
            .collect::<Vec<_>>();
        if lods.is_empty() {
            continue;
        }
        shapes.push(Shape {
            material: f.u16(s + 0x52),
            bone: f.u16(s + 0x54),
            vb: f.u16(s + 0x56),
            skin: f.u8(s + 0x5A),
            lods,
        });
    }
    if meshlets > 0 {
        out.notes.push(format!("{meshlets} of its shapes are packed meshlets, which this does not read: left out"));
        out.model.skipped += meshlets;
    }
    // (the finest level of detail within the triangles' limit)
    let most = shapes.iter().map(|s| s.lods.len()).max().unwrap_or(1);
    let tris_at =
        |l: usize| -> usize { shapes.iter().map(|s| s.lods[l.min(s.lods.len() - 1)].count as usize / 3).sum() };
    let lod = (0..most).find(|&l| tris_at(l) <= limits.triangles).ok_or_else(|| {
        GameModelError(format!(
            "{} triangles even at its coarsest level of detail: over {}",
            tris_at(most - 1),
            limits.triangles
        ))
    })?;
    out.lod = lod;
    // each shape's triangles, its vertices placed at rest
    let mut vbs: HashMap<u32, Option<Vb>> = HashMap::new();
    let mut tex_of: HashMap<String, Option<u32>> = HashMap::new();
    let mut tex_bytes = 0usize;
    let m = &mut out.model;
    for s in &shapes {
        let l = s.lods[lod.min(s.lods.len() - 1)];
        if l.primitive != 3 {
            m.skipped += 1;
            continue;
        }
        if let std::collections::hash_map::Entry::Vacant(e) = vbs.entry(s.vb) {
            e.insert(if u64::from(s.vb) < nv { Vb::read(&f, va + 0x58 * u64::from(s.vb), gpu)? } else { None });
        }
        let Some(Some(vb)) = vbs.get(&s.vb) else {
            m.skipped += 1;
            continue;
        };
        if !vb.attrs.iter().any(|a| a.0 == "_p0") {
            m.skipped += 1;
            continue;
        }
        let isz: u64 = match l.format {
            0 => 1,
            1 => 2,
            2 => 4,
            _ => return err(format!("an index format {} this does not know", l.format)),
        };
        let ia = gpu.checked_add(l.at).ok_or_else(|| GameModelError("indices past the end".into()))?;
        f.need(ia, isz * u64::from(l.count), "a shape's indices")?;
        let fixed = if s.skin == 0 { world.get(s.bone as usize).copied() } else { None };
        let first = m.indices.len() as u32;
        let mut remap: HashMap<u32, u32> = HashMap::new();
        let mut mirrored: std::collections::HashSet<u32> = std::collections::HashSet::new();
        for t in 0..u64::from(l.count) {
            let at = (ia + isz * t) as usize;
            let raw = match isz {
                1 => u32::from(b[at]),
                2 => u32::from(u16::from_le_bytes([b[at], b[at + 1]])),
                _ => u32::from_le_bytes([b[at], b[at + 1], b[at + 2], b[at + 3]]),
            };
            let v = raw.checked_add(l.first).filter(|&v| v < vb.count);
            let Some(v) = v else { return err("an index past its vertex buffer") };
            if let Some(&n) = remap.get(&v) {
                m.indices.push(n);
                continue;
            }
            let p = vb.get(&f, "_p0", v).ok_or_else(|| GameModelError("a position past its buffer".into()))?;
            let n = vb.get(&f, "_n0", v).unwrap_or([0.0, 1.0, 0.0, 0.0]);
            let u = vb.get(&f, "_u0", v).unwrap_or([0.0; 4]);
            let mtx = match s.skin {
                0 => fixed,
                1 => vb
                    .get(&f, "_i0", v)
                    .and_then(|i| matrix_bone.get(i[0] as usize))
                    .and_then(|&bone| world.get(bone as usize).copied()),
                _ => None,
            }
            .unwrap_or(IDENTITY);
            let position = point(&mtx, [p[0], p[1], p[2]]);
            if !position.iter().all(|c| c.is_finite()) {
                return err("a vertex that is not a number");
            }
            let id = m.vertices.len() as u32;
            let normal = direction(&normal_matrix(&mtx), [n[0], n[1], n[2]]);
            m.vertices.push(gltf::Vertex { position, normal, uv: [u[0], u[1]] });
            if det(&mtx) < 0.0 {
                mirrored.insert(id);
            }
            remap.insert(v, id);
            m.indices.push(id);
        }
        // (a triangle placed by a mirroring bone is wound the other way: turned back, so its front stays its front)
        if !mirrored.is_empty() {
            for t in m.indices[first as usize..].as_chunks_mut::<3>().0 {
                if mirrored.contains(&t[0]) {
                    t.swap(1, 2);
                }
            }
        }
        // its base colour texture, read once for every part that has it
        let name = base.get(s.material as usize).cloned().flatten();
        let texture = match &name {
            None => None,
            Some(name) => {
                if let Some(t) = tex_of.get(name) {
                    *t
                } else {
                    let got = if !texture_name_ok(name) {
                        let shown: String = name.chars().take(60).collect();
                        out.notes.push(format!("the texture name {shown:?} the file gives is no texture's: left out"));
                        Err(())
                    } else if m.textures.len() >= limits.textures {
                        out.notes.push(format!("{name}: past {} textures, left out", limits.textures));
                        Err(())
                    } else {
                        Ok(textures(name))
                    };
                    let t = match got {
                        Err(()) => None,
                        Ok(None) => {
                            out.notes.push(format!("the game has no texture {name}"));
                            None
                        }
                        Ok(Some(bytes)) => match decode::texture_fit(&bytes, limits.texture_side) {
                            Ok((rgba, width, height)) if tex_bytes + rgba.len() <= limits.bytes / 2 => {
                                tex_bytes += rgba.len();
                                m.textures.push(png::Image { width, height, rgba });
                                Some(m.textures.len() as u32 - 1)
                            }
                            Ok(_) => {
                                out.notes.push(format!("{name}: over the textures' share of the bytes, left out"));
                                None
                            }
                            Err(e) => {
                                out.notes.push(format!("{name}: {e}"));
                                None
                            }
                        },
                    };
                    tex_of.insert(name.clone(), t);
                    t
                }
            }
        };
        // (alpha cut at a half where its texture has any: leaves, hair, fringes)
        let cut = texture
            .and_then(|t| m.textures.get(t as usize))
            .is_some_and(|img| img.rgba.as_chunks::<4>().0.iter().any(|p| p[3] < 250));
        m.parts.push(gltf::Part {
            first,
            count: m.indices.len() as u32 - first,
            color: if texture.is_some() { [1.0; 4] } else { [0.7, 0.7, 0.7, 1.0] },
            texture,
            alpha: if cut { gltf::AlphaMode::Mask } else { gltf::AlphaMode::Opaque },
            cutoff: 0.5,
        });
    }
    if m.vertices.is_empty() {
        return err("no triangles this reads (its shapes are packed meshlets, or none)");
    }
    if m.bytes() > limits.bytes {
        return err(format!("{} bytes once read: over {}", m.bytes(), limits.bytes));
    }
    let (mut lo, mut hi) = ([f32::MAX; 3], [f32::MIN; 3]);
    for v in &m.vertices {
        for k in 0..3 {
            lo[k] = lo[k].min(v.position[k]);
            hi[k] = hi[k].max(v.position[k]);
        }
    }
    m.min = lo;
    m.max = hi;
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn normals_turn_by_the_inverse_transpose_and_a_mirror_is_known() {
        // (a bone twice as wide: a face at 45 degrees leans its normal toward y, as the face itself is flatter)
        let wide: Mat = [[2.0, 0.0, 0.0, 0.0], [0.0, 1.0, 0.0, 0.0], [0.0, 0.0, 1.0, 0.0]];
        let n = direction(&normal_matrix(&wide), [1.0, 1.0, 0.0]);
        let want = unit([0.5, 1.0, 0.0]);
        assert!(n.iter().zip(want).all(|(a, b)| (a - b).abs() < 1e-6), "{n:?}");
        assert!(det(&wide) > 0.0);
        // (a mirror: the normal mirrors with the surface, and the triangles are to be turned back)
        let mirror: Mat = [[-1.0, 0.0, 0.0, 0.0], [0.0, 1.0, 0.0, 0.0], [0.0, 0.0, 1.0, 0.0]];
        assert!(det(&mirror) < 0.0);
        assert_eq!(direction(&normal_matrix(&mirror), [1.0, 0.0, 0.0]), [-1.0, 0.0, 0.0]);
        // (a turn alone: the normal turns with it)
        let turn: Mat = [[0.0, -1.0, 0.0, 5.0], [1.0, 0.0, 0.0, 0.0], [0.0, 0.0, 1.0, 0.0]];
        assert_eq!(direction(&normal_matrix(&turn), [1.0, 0.0, 0.0]), direction(&turn, [1.0, 0.0, 0.0]));
    }

    #[test]
    fn a_texture_name_from_the_file_is_a_plain_name() {
        assert!(texture_name_ok("Octorok_Body_Alb"));
        assert!(texture_name_ok("Rock.01-a"));
        for bad in ["", "../Model/x", "a/b", "a\\b", ".hidden", "a:b", "\u{e9}"] {
            assert!(!texture_name_ok(bad), "{bad:?}");
        }
        assert!(!texture_name_ok(&"a".repeat(128)));
    }

    #[test]
    fn halves() {
        assert_eq!(half(0x3C00), 1.0);
        assert_eq!(half(0xC000), -2.0);
        assert_eq!(half(0x3800), 0.5);
        assert_eq!(half(0), 0.0);
    }

    #[test]
    fn attributes() {
        // f32x3
        let mut b = Vec::new();
        for v in [1.5f32, -2.0, 0.25] {
            b.extend_from_slice(&v.to_le_bytes());
        }
        assert_eq!(attribute(&b, 0, 0x1805), Some([1.5, -2.0, 0.25, 0.0]));
        // snorm 10_10_10_2: +511, -511, 0
        let v: u32 = 511 | ((1024 - 511) << 10);
        assert_eq!(attribute(&v.to_le_bytes(), 0, 0x0E02), Some([1.0, -1.0, 0.0, 0.0]));
        // unorm16x2
        let b = [0xFF, 0xFF, 0, 0];
        assert_eq!(attribute(&b, 0, 0x1201), Some([1.0, 0.0, 0.0, 0.0]));
        // snorm16x2: -32767, 32767
        let b = [0x01, 0x80, 0xFF, 0x7F];
        assert_eq!(attribute(&b, 0, 0x1202), Some([-1.0, 1.0, 0.0, 0.0]));
        // uint8x4
        assert_eq!(attribute(&[1, 2, 3, 4], 0, 0x0B03), Some([1.0, 2.0, 3.0, 4.0]));
        // f16x2
        assert_eq!(attribute(&[0x00, 0x3C, 0x00, 0x38], 0, 0x1205), Some([1.0, 0.5, 0.0, 0.0]));
        // past the end
        assert_eq!(attribute(&[0, 0], 0, 0x1805), None);
    }

    #[test]
    fn not_a_model() {
        let mut none = |_: &str| None;
        assert!(read(&[0u8; 0x200], &mut none, &Limits::default()).is_err());
        assert!(read(b"FRES    ", &mut none, &Limits::default()).is_err());
    }

    #[test]
    fn a_rest_pose() {
        let bone = |parent, t: [f32; 3]| bfres::Bone {
            name: String::new(),
            parent,
            scale: [1.0; 3],
            rotation: Rotation::Quaternion([0.0, 0.0, 0.0, 1.0]),
            translation: t,
        };
        let w = rest(&[bone(None, [0.0, 1.0, 0.0]), bone(Some(0), [0.5, 0.0, 0.0])]);
        assert_eq!(point(&w[1], [0.0; 3]), [0.5, 1.0, 0.0]);
    }

    /// The player's own models, decompressed at their RomFS paths under `LONGSHOT_GAME_MODELS` (`Model/*.bfres`, and
    /// `Tex/*.bntx` for their textures): each read whole, its size printed. Nothing of the game is in the repository.
    #[test]
    fn the_players_models() {
        let Ok(dir) = std::env::var("LONGSHOT_GAME_MODELS") else {
            eprintln!("LONGSHOT_GAME_MODELS is not set: the player's models are not read");
            return;
        };
        let dir = std::path::PathBuf::from(dir);
        let mut read_any = false;
        for e in std::fs::read_dir(dir.join("Model")).expect("its Model folder") {
            let p = e.expect("an entry").path();
            if p.extension().and_then(|x| x.to_str()) != Some("bfres") {
                continue;
            }
            let b = std::fs::read(&p).expect("the file");
            let mut tex = |name: &str| std::fs::read(dir.join("Tex").join(format!("{name}.bntx"))).ok();
            let r = read(&b, &mut tex, &Limits::default()).unwrap_or_else(|e| panic!("{}: {e}", p.display()));
            let m = &r.model;
            eprintln!(
                "{}: {} triangles, {} vertices, {} parts, {} textures ({} bytes), lod {}, {:?}..{:?}; {:?}",
                p.file_name().unwrap().to_string_lossy(),
                m.triangles(),
                m.vertices.len(),
                m.parts.len(),
                m.textures.len(),
                m.bytes(),
                r.lod,
                m.min,
                m.max,
                r.notes
            );
            assert!(m.triangles() > 0);
            read_any = true;
        }
        assert!(read_any, "no model in {}", dir.display());
    }
}
