//! A game model (BFRES 10.4) read back as plain meshes, for the asset catalog (`mod catalog`): each shape's first LOD
//! as positions, normals, UVs and triangles, in the model's space (a rigid shape moved by its bone's rest pose), and
//! each material's texture names. Read on the player's PC from their own game, for Blender only: never shipped.
//!
//! The layout is the one `bfres_mesh` writes into (docs/dev/reference/assets.md); this only reads it:
//! - FMDL (the header's +0x28): +0x18 FSKL, +0x20 FVTX array (0x58 each), +0x28 FSHP array (0x60 each), +0x38 FMAT array
//!   (0xB0 each); counts at +0x68 (FVTX), +0x6A (FSHP), +0x6C (FMAT).
//! - FVTX: +0x08 attributes (0x10 each: name pointer, format u32 at +8, offset u16 at +0xC, buffer u16 at +0xE), +0x30
//!   buffer sizes and +0x38 strides (0x10 apart), +0x48 the buffer's offset in the pool, +0x4C attribute count, +0x4D
//!   buffer count, +0x50 vertex count.
//! - FSHP: +0x08 name, +0x18 meshes (0x38 each), +0x52 material, +0x54 bone, +0x56 vertex buffer, +0x5A skin count, +0x5B
//!   mesh (LOD) count.
//! - Mesh: +0x20 index offset in the pool, +0x24 primitive (3), +0x28 index format (1 u16, 2 u32), +0x2C index count,
//!   +0x30 first vertex.
//! - FSKL (FMDL +0x18): +0x18 the matrix-to-bone list (u16 each), +0x3A smooth count, +0x3C rigid count.
//! - The pool's data at the offset in its info (the header's +0xB0, +0x08).
//! - Skinning: 0 rigid in the shape's bone's space; 1 rigid, each vertex on the bone the matrix-to-bone list gives for
//!   its `_i0`; 2 and more, already in the model's space.

use super::bfres::{Bone, Rotation, r16, r32, r64, skeleton};

const FSHP_SIZE: u64 = 0x60;
const FVTX_SIZE: u64 = 0x58;
const FMAT_SIZE: u64 = 0xB0;

/// A material of the model: its name and the textures it names, in their order.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Material {
    /// Its name.
    pub name: String,
    /// The texture names it uses.
    pub textures: Vec<String>,
}

impl Material {
    /// Its albedo: the first texture whose name ends `_Alb` (`None`: a material with none, as water or a fade shell).
    #[must_use]
    pub fn albedo(&self) -> Option<&str> {
        self.textures.iter().map(String::as_str).find(|t| t.ends_with("_Alb"))
    }
    /// Its normal map: the first texture whose name ends `_Nrm`.
    #[must_use]
    pub fn normal(&self) -> Option<&str> {
        self.textures.iter().map(String::as_str).find(|t| t.ends_with("_Nrm"))
    }
}

/// One shape's first LOD, in the model's space.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Primitive {
    /// The shape's name.
    pub name: String,
    /// Its material's index in [`Model::materials`].
    pub material: usize,
    /// Each vertex's position.
    pub positions: Vec<[f32; 3]>,
    /// Its normal (unit length; up when the shape has none).
    pub normals: Vec<[f32; 3]>,
    /// Its first UV (0, 0 the texture's top left, as glTF's).
    pub uvs: Vec<[f32; 2]>,
    /// The triangles, three vertex indices each.
    pub indices: Vec<u32>,
}

/// A game model read back: its materials and its shapes.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Model {
    /// Its materials.
    pub materials: Vec<Material>,
    /// Its shapes' first LODs.
    pub primitives: Vec<Primitive>,
}

/// Why a model could not be read.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum ReadError {
    /// Not a model `bfres` reads.
    #[error("not a model this reads: {0}")]
    Model(String),
    /// A part of it lies past the file's end.
    #[error("a part of the model lies past the file's end")]
    PastEnd,
}

/// An attribute's value for one vertex, from its bytes in `format` (up to 4 components; `None`: a format not read).
fn decode(format: u32, b: &[u8]) -> Option<[f32; 4]> {
    let h = |k: usize| half_to_f32(u16::from_le_bytes([b[2 * k], b[2 * k + 1]]));
    let f = |k: usize| f32::from_le_bytes([b[4 * k], b[4 * k + 1], b[4 * k + 2], b[4 * k + 3]]);
    let sn = |v: u32, bits: u32| -> f32 {
        let sh = 32 - bits;
        let s = ((v << sh) as i32) >> sh;
        let max = ((1u32 << (bits - 1)) - 1) as f32;
        (s as f32 / max).max(-1.0)
    };
    let need = match format {
        0x1505 => 8,
        0x1805 => 12,
        0x1705 | 0x1205 | 0x1201 | 0x1202 | 0x0E02 | 0x0B01 | 0x0B02 | 0x0B03 => 4,
        0x0901 | 0x0903 => 2,
        0x0201 | 0x0203 => 1,
        _ => return None,
    };
    if b.len() < need {
        return None;
    }
    Some(match format {
        0x1505 => [h(0), h(1), h(2), h(3)],
        0x1805 => [f(0), f(1), f(2), 1.0],
        0x1705 => [f(0), f(1), 0.0, 0.0],
        0x1205 => [h(0), h(1), 0.0, 0.0],
        0x1201 => {
            let u = |k: usize| f32::from(u16::from_le_bytes([b[2 * k], b[2 * k + 1]])) / 65535.0;
            [u(0), u(1), 0.0, 0.0]
        }
        0x1202 => {
            let s = |k: usize| sn(u32::from(u16::from_le_bytes([b[2 * k], b[2 * k + 1]])), 16);
            [s(0), s(1), 0.0, 0.0]
        }
        0x0E02 => {
            let w = u32::from_le_bytes([b[0], b[1], b[2], b[3]]);
            [sn(w & 0x3FF, 10), sn((w >> 10) & 0x3FF, 10), sn((w >> 20) & 0x3FF, 10), sn(w >> 30, 2)]
        }
        0x0B01 => [0, 1, 2, 3].map(|k| f32::from(b[k]) / 255.0),
        0x0B02 => [0, 1, 2, 3].map(|k| sn(u32::from(b[k]), 8)),
        0x0B03 => [0, 1, 2, 3].map(|k| f32::from(b[k])),
        0x0901 => [f32::from(b[0]) / 255.0, f32::from(b[1]) / 255.0, 0.0, 0.0],
        0x0903 => [f32::from(b[0]), f32::from(b[1]), 0.0, 0.0],
        0x0201 => [f32::from(b[0]) / 255.0, 0.0, 0.0, 0.0],
        _ => [f32::from(b[0]), 0.0, 0.0, 0.0],
    })
}

/// An IEEE half as an f32.
fn half_to_f32(h: u16) -> f32 {
    let sign = u32::from(h >> 15) << 31;
    let exp = u32::from((h >> 10) & 0x1F);
    let man = u32::from(h & 0x3FF);
    let bits = match (exp, man) {
        (0, 0) => sign,
        (0, m) => {
            // subnormal: normalise it
            let mut e: i32 = -14;
            let mut m = m;
            while m & 0x400 == 0 {
                m <<= 1;
                e -= 1;
            }
            sign | (((e + 127) as u32) << 23) | ((m & 0x3FF) << 13)
        }
        (0x1F, m) => sign | 0x7F80_0000 | (m << 13),
        (e, m) => sign | ((e + 127 - 15) << 23) | (m << 13),
    };
    f32::from_bits(bits)
}

/// A 4x4 matrix, column-major (as glTF's), `m[col][row]`.
type Mat = [[f32; 4]; 4];

const IDENTITY: Mat = [[1.0, 0.0, 0.0, 0.0], [0.0, 1.0, 0.0, 0.0], [0.0, 0.0, 1.0, 0.0], [0.0, 0.0, 0.0, 1.0]];

fn mul(a: &Mat, b: &Mat) -> Mat {
    let mut o = [[0.0f32; 4]; 4];
    for c in 0..4 {
        for r in 0..4 {
            o[c][r] = (0..4).map(|k| a[k][r] * b[c][k]).sum();
        }
    }
    o
}

/// Euler angles (x, y, z) as a quaternion, `R = Rz Ry Rx` (`mod skeleton`'s order).
fn euler_quat([x, y, z]: [f32; 3]) -> [f32; 4] {
    let (sx, cx) = (x / 2.0).sin_cos();
    let (sy, cy) = (y / 2.0).sin_cos();
    let (sz, cz) = (z / 2.0).sin_cos();
    [sx * cy * cz - cx * sy * sz, cx * sy * cz + sx * cy * sz, cx * cy * sz - sx * sy * cz, cx * cy * cz + sx * sy * sz]
}

/// A bone's rest pose as a matrix: translation, rotation, scale.
fn local(b: &Bone) -> Mat {
    let q = match b.rotation {
        Rotation::Euler(e) => euler_quat(e),
        Rotation::Quaternion(q) => q,
    };
    let n = (q.iter().map(|v| v * v).sum::<f32>()).sqrt().max(1e-12);
    let [x, y, z, w] = q.map(|v| v / n);
    let r = [
        [1.0 - 2.0 * (y * y + z * z), 2.0 * (x * y + z * w), 2.0 * (x * z - y * w)],
        [2.0 * (x * y - z * w), 1.0 - 2.0 * (x * x + z * z), 2.0 * (y * z + x * w)],
        [2.0 * (x * z + y * w), 2.0 * (y * z - x * w), 1.0 - 2.0 * (x * x + y * y)],
    ];
    let s = b.scale;
    let t = b.translation;
    [
        [r[0][0] * s[0], r[0][1] * s[0], r[0][2] * s[0], 0.0],
        [r[1][0] * s[1], r[1][1] * s[1], r[1][2] * s[1], 0.0],
        [r[2][0] * s[2], r[2][1] * s[2], r[2][2] * s[2], 0.0],
        [t[0], t[1], t[2], 1.0],
    ]
}

/// Each bone's world rest matrix (its parents' poses applied).
fn worlds(bones: &[Bone]) -> Vec<Mat> {
    let mut out: Vec<Option<Mat>> = vec![None; bones.len()];
    fn get(i: usize, bones: &[Bone], out: &mut Vec<Option<Mat>>, depth: usize) -> Mat {
        if let Some(m) = out[i] {
            return m;
        }
        let l = local(&bones[i]);
        let m = match bones[i].parent {
            Some(p) if p != i && depth < 512 => mul(&get(p, bones, out, depth + 1), &l),
            _ => l,
        };
        out[i] = Some(m);
        m
    }
    (0..bones.len()).map(|i| get(i, bones, &mut out, 0)).collect()
}

fn apply(m: &Mat, p: [f32; 3], w: f32) -> [f32; 3] {
    [0, 1, 2].map(|r| m[0][r] * p[0] + m[1][r] * p[1] + m[2][r] * p[2] + m[3][r] * w)
}

fn unit(v: [f32; 3]) -> [f32; 3] {
    let n = (v[0] * v[0] + v[1] * v[1] + v[2] * v[2]).sqrt();
    if n > 1e-12 { v.map(|c| c / n) } else { [0.0, 1.0, 0.0] }
}

/// Read `model` (a game model, decompressed): its materials and each shape's first LOD, in the model's space.
pub fn read(model: &[u8]) -> Result<Model, ReadError> {
    super::bfres::info(model).map_err(|e| ReadError::Model(e.to_string()))?;
    let b = model;
    let len = b.len() as u64;
    let fits = |at: u64, k: u64| at <= len && len - at >= k;
    let name_at = |p: u64| -> String {
        if !fits(p, 2) {
            return String::new();
        }
        let l = u64::from(r16(b, p));
        if fits(p + 2, l) {
            String::from_utf8_lossy(&b[(p + 2) as usize..(p + 2 + l) as usize]).into_owned()
        } else {
            String::new()
        }
    };
    let fmdl = r64(b, 0x28);
    let (nvtx, nshp, nmat) = (r16(b, fmdl + 0x68), r16(b, fmdl + 0x6A), r16(b, fmdl + 0x6C));
    let (vtxs, shps, mats) = (r64(b, fmdl + 0x20), r64(b, fmdl + 0x28), r64(b, fmdl + 0x38));
    if !fits(vtxs, FVTX_SIZE * u64::from(nvtx))
        || !fits(shps, FSHP_SIZE * u64::from(nshp))
        || !fits(mats, FMAT_SIZE * u64::from(nmat))
    {
        return Err(ReadError::PastEnd);
    }
    let pool = r64(b, r64(b, 0xB0) + 0x08);

    let mut materials = Vec::with_capacity(nmat as usize);
    for k in 0..u64::from(nmat) {
        let at = mats + FMAT_SIZE * k;
        let (arr, c) = (r64(b, at + 0x20), u64::from(b[(at + 0xA2) as usize]));
        let textures = if fits(arr, 8 * c) { (0..c).map(|i| name_at(r64(b, arr + 8 * i))).collect() } else { vec![] };
        materials.push(Material { name: name_at(r64(b, at + 0x08)), textures });
    }

    // the skeleton: each bone's world rest pose, and the matrix-to-bone list
    let bones = skeleton(b).unwrap_or_default();
    let world = worlds(&bones);
    let fskl = r64(b, fmdl + 0x18);
    let m2b_at = r64(b, fskl + 0x18);
    let m2b_n = u64::from(r16(b, fskl + 0x3A)) + u64::from(r16(b, fskl + 0x3C));
    let m2b: Vec<usize> =
        if fits(m2b_at, 2 * m2b_n) { (0..m2b_n).map(|i| r16(b, m2b_at + 2 * i) as usize).collect() } else { vec![] };
    let bone_world = |i: usize| world.get(i).copied().unwrap_or(IDENTITY);

    let mut primitives = Vec::with_capacity(nshp as usize);
    for k in 0..u64::from(nshp) {
        let fshp = shps + FSHP_SIZE * k;
        let name = name_at(r64(b, fshp + 0x08));
        let material = r16(b, fshp + 0x52) as usize;
        let shape_bone = r16(b, fshp + 0x54) as usize;
        let vi = r16(b, fshp + 0x56);
        let skin = b[(fshp + 0x5A) as usize];
        let lods = b[(fshp + 0x5B) as usize];
        if vi >= nvtx || lods == 0 {
            continue;
        }
        let fvtx = vtxs + FVTX_SIZE * u64::from(vi);
        let (attrs, nattr, nbuf, nvert) = (
            r64(b, fvtx + 0x08),
            u64::from(b[(fvtx + 0x4C) as usize]),
            u64::from(b[(fvtx + 0x4D) as usize]),
            r32(b, fvtx + 0x50),
        );
        let (sizes, strides) = (r64(b, fvtx + 0x30), r64(b, fvtx + 0x38));
        let buf0 = pool + u64::from(r32(b, fvtx + 0x48));
        if !fits(attrs, 0x10 * nattr) || !fits(sizes, 0x10 * nbuf) || !fits(strides, 0x10 * nbuf) {
            return Err(ReadError::PastEnd);
        }
        // each buffer's start (they follow each other in the pool, each its size)
        let mut starts = Vec::with_capacity(nbuf as usize);
        let mut at = buf0;
        for j in 0..nbuf {
            starts.push(at);
            at += u64::from(r32(b, sizes + 0x10 * j));
            // (buffers are 8-aligned in the pool)
            at = at.div_ceil(8) * 8;
        }
        let stride = |j: usize| u64::from(r32(b, strides + 0x10 * j as u64));
        let attr = |want: &str| -> Option<(u32, u64, usize)> {
            (0..nattr).find_map(|i| {
                let a = attrs + 0x10 * i;
                (name_at(r64(b, a)) == want)
                    .then(|| (r32(b, a + 8), u64::from(r16(b, a + 0xC)), r16(b, a + 0xE) as usize))
            })
        };
        let read_attr = |want: &str| -> Option<Vec<[f32; 4]>> {
            let (fmt, off, buf) = attr(want)?;
            let (start, st) = (*starts.get(buf)?, stride(buf));
            let mut v = Vec::with_capacity(nvert as usize);
            for i in 0..u64::from(nvert) {
                let p = start + st * i + off;
                if !fits(p, 4) {
                    return None;
                }
                let end = (p as usize + 16).min(b.len());
                v.push(decode(fmt, &b[p as usize..end])?);
            }
            Some(v)
        };
        let Some(pos) = read_attr("_p0") else { continue };
        let nrm = read_attr("_n0");
        let uv = read_attr("_u0");
        let idx = if skin == 1 { read_attr("_i0") } else { None };

        let mut positions = Vec::with_capacity(pos.len());
        let mut normals = Vec::with_capacity(pos.len());
        for (i, p) in pos.iter().enumerate() {
            let m = match skin {
                0 => bone_world(shape_bone),
                1 => {
                    let j = idx.as_ref().and_then(|v| v.get(i)).map_or(0, |v| v[0] as usize);
                    bone_world(m2b.get(j).copied().unwrap_or(shape_bone))
                }
                _ => IDENTITY,
            };
            positions.push(apply(&m, [p[0], p[1], p[2]], 1.0));
            let n = nrm.as_ref().and_then(|v| v.get(i)).map_or([0.0, 1.0, 0.0], |n| [n[0], n[1], n[2]]);
            normals.push(unit(apply(&m, n, 0.0)));
        }
        let uvs = match uv {
            Some(u) => u.iter().map(|u| [u[0], u[1]]).collect(),
            None => vec![[0.0, 0.0]; positions.len()],
        };

        // the first LOD's triangles
        let mesh = r64(b, fshp + 0x18);
        let (ioff, prim, ifmt, icount, first) =
            (r32(b, mesh + 0x20), r32(b, mesh + 0x24), r32(b, mesh + 0x28), r32(b, mesh + 0x2C), r32(b, mesh + 0x30));
        if prim != 3 {
            continue;
        }
        let w = if ifmt == 2 { 4 } else { 2 };
        let istart = pool + u64::from(ioff);
        if !fits(istart, w * u64::from(icount)) {
            return Err(ReadError::PastEnd);
        }
        let indices: Vec<u32> = (0..u64::from(icount))
            .map(|i| {
                let p = istart + w * i;
                (if w == 4 { r32(b, p) } else { r16(b, p) }) + first
            })
            .filter(|&i| (i as usize) < positions.len())
            .collect();
        let indices = indices[..indices.len() / 3 * 3].to_vec();
        primitives.push(Primitive { name, material, positions, normals, uvs, indices });
    }
    Ok(Model { materials, primitives })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn halves_read_back() {
        for f in [0.0f32, 1.0, -2.5, 0.000_061_035_156, 65504.0, 0.333_251_95] {
            assert_eq!(half_to_f32(super::super::bfres_mesh::half(f)), f);
        }
    }

    #[test]
    fn the_formats_read_back() {
        assert_eq!(decode(0x1805, &[0, 0, 128, 63, 0, 0, 0, 64, 0, 0, 64, 64]), Some([1.0, 2.0, 3.0, 1.0]));
        let w: u32 = 511 | (0x3FF & (-511i32 as u32)) << 10;
        let v = decode(0x0E02, &w.to_le_bytes()).unwrap();
        assert!((v[0] - 1.0).abs() < 1e-6 && (v[1] + 1.0).abs() < 1e-6 && v[2] == 0.0);
        assert_eq!(decode(0x1201, &[0xFF, 0xFF, 0, 0]), Some([1.0, 0.0, 0.0, 0.0]));
        assert_eq!(decode(0x0B03, &[1, 2, 3, 4]), Some([1.0, 2.0, 3.0, 4.0]));
        assert_eq!(decode(0x9999, &[0; 16]), None);
    }

    #[test]
    fn a_bone_chain_s_world_pose() {
        let bone =
            |parent, t: [f32; 3], r| Bone { name: String::new(), parent, scale: [1.0; 3], rotation: r, translation: t };
        let quarter = Rotation::Euler([0.0, std::f32::consts::FRAC_PI_2, 0.0]);
        let bones = vec![
            bone(None, [0.0, 1.0, 0.0], quarter),
            bone(Some(0), [1.0, 0.0, 0.0], Rotation::Quaternion([0.0, 0.0, 0.0, 1.0])),
        ];
        let w = worlds(&bones);
        let p = apply(&w[1], [0.0; 3], 1.0);
        // (the child's +x turned a quarter about y is -z)
        assert!((p[0]).abs() < 1e-5 && (p[1] - 1.0).abs() < 1e-5 && (p[2] + 1.0).abs() < 1e-5, "{p:?}");
    }
}
