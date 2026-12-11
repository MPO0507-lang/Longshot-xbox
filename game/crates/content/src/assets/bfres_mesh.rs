//! A mesh of the mod's own put in a copy of a game model (BFRES 10.4), on the player's PC: the copied model keeps
//! everything of its own (its materials and their shader assigns, its skeleton, its per-shape program data), and only its
//! shape's vertices and indices are the mod's, written in the vertex layout the shape already declares. So the game
//! draws the mod's mesh with its own shaders, lighting, fog and upscaler, as one of its own models.
//!
//! What is known of the layout, read from the game's own models (docs/dev/reference/assets.md):
//! - FMDL (the header's +0x28): +0x20 its FVTX array (0x58 bytes each), +0x28 its FSHP array (0x60 each), +0x68 the FVTX
//!   count (u16), +0x6A the FSHP count.
//! - FVTX: +0x08 its attributes (0x10 bytes each: name pointer, format u32, offset u16, buffer u16), +0x18 the memory
//!   pool's object, +0x30 its buffers' sizes (u32 each, 0x10 apart), +0x38 their strides, +0x48 the buffer's offset in
//!   the pool (u32), +0x4C the attribute count (u8), +0x4D the buffer count (u8), +0x50 the vertex count (u32).
//! - FSHP: +0x10 its FVTX, +0x18 its meshes (LODs, 0x38 bytes each), +0x38 its bounding boxes (centre and extent, 6
//!   floats each: one per submesh, then one per mesh), +0x40 its bounding spheres (centre and radius); +0x5B its mesh
//!   count (u8).
//! - A mesh: +0x00 its submeshes (offset and count, u32 each), +0x08 the pool's object, +0x18 its index buffer's size
//!   (a u32 there), +0x20 the index buffer's offset in the pool (u32), +0x24 the primitive (3: triangles), +0x28 the
//!   index format (1: u16, 2: u32), +0x2C the index count, +0x30 the first vertex, +0x34 the submesh count (u16).
//! - The memory pool: its info at the header's +0xB0 (+0x04 its size, +0x08 its offset), its data (the index buffers,
//!   then the vertex buffers) at that offset, its object (0x120 bytes the game fills) at the header's +0xA8, then the
//!   relocation table. The table's sections: 0 the file's structures, 1 the pool's index part, 2 its vertex part, 3 and
//!   4 the pool's object, 5 the table; each section's entries say which pointer fields point into it.

use super::bfres::{r16, r32, r64};
use crate::bin::{put_u16, put_u32, put_u64};

/// A mesh of the mod's: its vertices (each a position, a normal, a tangent with its handedness and a UV) and its
/// triangles' indices.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Mesh {
    /// Each vertex's position, in metres.
    pub positions: Vec<[f32; 3]>,
    /// Its normal, unit length.
    pub normals: Vec<[f32; 3]>,
    /// Its tangent and handedness (w).
    pub tangents: Vec<[f32; 4]>,
    /// Its UV (0, 0 the texture's top left).
    pub uvs: Vec<[f32; 2]>,
    /// The triangles, three indices each.
    pub indices: Vec<u32>,
    /// One colour every vertex's `_c0` is (RGBA, 0..1), where the shape has one (none: the shape's own most common
    /// `_c0`). What it does is the shape's material's: many ignore it, a two-layer one blends by it.
    pub color: Option<[f32; 4]>,
}

/// Why a mesh cannot be put in a copied model.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum MeshError {
    #[error("the copied model is not one this reads: {0}")]
    /// The copied model is not a model `bfres` reads.
    Model(String),
    #[error("the copied model has {fvtx} vertex buffers and {fshp} shapes: one of each is put in so far")]
    /// More than one shape or vertex buffer.
    Shapes {
        /// Its vertex buffers.
        fvtx: u32,
        /// Its shapes.
        fshp: u32,
    },
    #[error("the copied model's vertices are in {buffers} buffers: one is put in so far")]
    /// The vertices in more than one buffer.
    Buffers {
        /// How many.
        buffers: u32,
    },
    #[error("the copied model's attribute {name} has the format {format:#06x}, not one this writes")]
    /// An attribute in a format not written.
    Format {
        /// The attribute.
        name: String,
        /// Its format.
        format: u32,
    },
    #[error("the mesh is empty or its lists differ in length")]
    /// No triangles, or lists of differing lengths.
    Empty,
    #[error("an index of the mesh is past its vertices")]
    /// An index past the vertices.
    Index,
    #[error("a field of the copied model is past its end")]
    /// A field past the file's end.
    PastEnd,
    /// No shape's material names the texture asked for.
    #[error("no shape of the copied model has a material naming {texture}")]
    NoShape {
        /// The texture.
        texture: String,
    },
}

/// The converter's version, in a made model's key: a change to how a mesh is read or written makes every mesh again
/// (2: a glTF's UVs kept on a part with no texture; 3: 32-bit positions and UVs past 8; 4: any shape of the model, the pool added to; 5: an attribute the mesh does not
/// give is the shape's most common value; 6: a shape on one bone (skin count 1) taken; 7: a weighted shape taken, every
/// vertex on its most common bones and weights; 8: on the bone most of the shape's vertices are mainly on; 9: a mesh's
/// colour in `_c0`).
pub const VERSION: u32 = 9;

const POOL_OBJECT: usize = 0x120;
/// A position (metres) or UV past this makes the mesh's positions and UVs 32-bit floats (a half float's step there
/// is 1/256: 4 mm, a texel of a 1024 texture a tile).
const WIDE: f32 = 8.0;
const POOL_ALIGN: usize = 0x1000;
const INDEX_ALIGN: usize = 0x200;

fn align(n: usize, a: usize) -> usize {
    n.div_ceil(a) * a
}

/// An f32 as an IEEE half (round to nearest, inf past its range).
#[must_use]
pub fn half(f: f32) -> u16 {
    let x = f.to_bits();
    let sign = ((x >> 16) & 0x8000) as u16;
    let exp = ((x >> 23) & 0xFF) as i32;
    let man = x & 0x7F_FFFF;
    if exp == 0xFF {
        return sign | 0x7C00 | if man != 0 { 0x200 } else { 0 };
    }
    let e = exp - 127 + 15;
    if e >= 0x1F {
        return sign | 0x7C00;
    }
    if e <= 0 {
        if e < -10 {
            return sign;
        }
        let m = (man | 0x80_0000) >> (1 - e);
        let round = (m >> 12) & 1;
        return sign | ((m >> 13) + round) as u16;
    }
    let round = (man >> 12) & 1;
    let v = ((e as u32) << 10) | (man >> 13);
    sign | (v + round) as u16
}

/// A value of -1..1 as a signed normalised field of `bits` bits.
fn snorm(v: f32, bits: u32) -> u32 {
    let max = ((1u32 << (bits - 1)) - 1) as f32;
    let q = (v.clamp(-1.0, 1.0) * max).round() as i32;
    (q as u32) & ((1u32 << bits) - 1)
}

/// One attribute's bytes for one vertex, in the attribute's format: `v` its value (up to 4 components, the rest 0, w 1).
fn encode(format: u32, v: [f32; 4], out: &mut [u8]) -> bool {
    match format {
        // 16_16_16_16 float
        0x1505 => {
            for (k, c) in v.iter().enumerate() {
                out[2 * k..2 * k + 2].copy_from_slice(&half(*c).to_le_bytes());
            }
        }
        // 16_16 float
        0x1205 => {
            for k in 0..2 {
                out[2 * k..2 * k + 2].copy_from_slice(&half(v[k]).to_le_bytes());
            }
        }
        // 16_16 unorm
        0x1201 => {
            for k in 0..2 {
                let q = (v[k].clamp(0.0, 1.0) * 65535.0).round() as u16;
                out[2 * k..2 * k + 2].copy_from_slice(&q.to_le_bytes());
            }
        }
        // 16_16 snorm
        0x1202 => {
            for k in 0..2 {
                out[2 * k..2 * k + 2].copy_from_slice(&(snorm(v[k], 16) as u16).to_le_bytes());
            }
        }
        // 10_10_10_2 snorm
        0x0E02 => {
            let w = snorm(v[0], 10) | (snorm(v[1], 10) << 10) | (snorm(v[2], 10) << 20) | (snorm(v[3], 2) << 30);
            out[..4].copy_from_slice(&w.to_le_bytes());
        }
        // 8_8_8_8 unorm
        0x0B01 => {
            for k in 0..4 {
                out[k] = (v[k].clamp(0.0, 1.0) * 255.0).round() as u8;
            }
        }
        // 8 unorm, 8_8 unorm (a weighted shape's bone weights, `_w0`)
        0x0201 | 0x0901 => {
            for k in 0..if format == 0x0201 { 1 } else { 2 } {
                out[k] = (v[k].clamp(0.0, 1.0) * 255.0).round() as u8;
            }
        }
        // 8_8_8_8 snorm
        0x0B02 => {
            for k in 0..4 {
                out[k] = snorm(v[k], 8) as u8;
            }
        }
        // 32_32_32 float, 32_32 float
        0x1805 | 0x1705 => {
            let n = if format == 0x1805 { 3 } else { 2 };
            for k in 0..n {
                out[4 * k..4 * k + 4].copy_from_slice(&v[k].to_le_bytes());
            }
        }
        // integers (a bone index, `_i0`): each component its value, rounded
        f if is_int(f) => {
            let (n, w) = match f >> 8 {
                0x02 => (1, 1),
                0x09 => (2, 1),
                0x0A => (1, 2),
                0x0B => (4, 1),
                0x12 => (2, 2),
                _ => (1, 4),
            };
            for k in 0..n {
                let q = (v[k].round() as i64).to_le_bytes();
                out[w * k..w * k + w].copy_from_slice(&q[..w]);
            }
        }
        _ => return false,
    }
    true
}

/// An unsigned or signed integer format (a bone index, `_i0`): 8, 8_8, 16, 8_8_8_8, 16_16 or 32.
fn is_int(format: u32) -> bool {
    matches!(format & 0xFF, 0x03 | 0x04) && matches!(format >> 8, 0x02 | 0x09 | 0x0A | 0x0B | 0x12 | 0x14)
}

/// The bytes one attribute of `format` takes.
fn size_of(format: u32) -> usize {
    match format {
        0x0201 => 1,
        0x0901 => 2,
        0x1505 => 8,
        0x1805 => 12,
        0x1705 => 8,
        f if is_int(f) => match f >> 8 {
            0x02 => 1,
            0x09 | 0x0A => 2,
            _ => 4,
        },
        _ => 4,
    }
}

/// What an attribute of the copied model's is given from the mesh, by its name: the position, normal, tangent, the
/// first UV (`_u0`). Any other (a vertex colour `_c0`, a second UV `_u1`, the bake's) is the donor shape's own most
/// common value ([`most_common`]); these constants only where the shape has no vertex to read it from: `_c0` white,
/// any other 0.
fn value(name: &str, m: &Mesh, i: usize) -> [f32; 4] {
    match name {
        "_p0" => {
            let p = m.positions[i];
            [p[0], p[1], p[2], 1.0]
        }
        "_n0" => {
            let n = m.normals[i];
            [n[0], n[1], n[2], 0.0]
        }
        "_t0" => m.tangents[i],
        "_u0" => [m.uvs[i][0], m.uvs[i][1], 0.0, 0.0],
        "_c0" => m.color.unwrap_or([1.0; 4]),
        _ => [0.0; 4],
    }
}

/// One shape of a game model, as a mesh put in it sees it: the textures its material names, its vertex count, and its
/// skin count (0: rigid in its bone's space; 1: rigid, each vertex on one bone; 2 and more: weighted. [`replace_mesh_for`]
/// takes each: a weighted one's mesh wholly on the bone most of its vertices are mainly on).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ShapeInfo {
    /// The textures its material names.
    pub textures: Vec<String>,
    /// Its vertices.
    pub vertices: u32,
    /// Its skin count.
    pub skin: u8,
}

/// The shapes of `model` (a game model, decompressed), in their order: which one a mesh can be put in.
pub fn shapes(model: &[u8]) -> Result<Vec<ShapeInfo>, MeshError> {
    super::bfres::info(model).map_err(|e| MeshError::Model(e.to_string()))?;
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
        return Err(MeshError::PastEnd);
    }
    let mut out = Vec::with_capacity(nshp as usize);
    for k in 0..u64::from(nshp) {
        let fshp = shps + FSHP_SIZE * k;
        let m = r16(b, fshp + 0x52);
        let mut textures = Vec::new();
        if m < nmat {
            let at = mats + FMAT_SIZE * u64::from(m);
            let (arr, c) = (r64(b, at + 0x20), u64::from(b[(at + 0xA2) as usize]));
            if fits(arr, 8 * c) {
                textures = (0..c).map(|i| name_at(r64(b, arr + 8 * i))).collect();
            }
        }
        let vi = r16(b, fshp + 0x56);
        let vertices = if vi < nvtx { r32(b, vtxs + FVTX_SIZE * u64::from(vi) + 0x50) } else { 0 };
        out.push(ShapeInfo { textures, vertices, skin: b[(fshp + 0x5A) as usize] });
    }
    Ok(out)
}

/// The copy of `model` (a game model, decompressed) with `mesh` in place of its one shape's vertices and indices: see
/// [`replace_mesh_for`].
pub fn replace_mesh(model: &[u8], mesh: &Mesh) -> Result<Vec<u8>, MeshError> {
    replace_mesh_for(model, mesh, None)
}

/// The value most of a vertex buffer's `n` vertices give an attribute (`size` bytes at `at`, the next vertex `stride`
/// on), as it is written; a tie the lowest bytes. `None` when it has no vertex or the buffer ends before them.
///
/// The game's materials read a shape's vertex colours and second UVs as data, not as a colour: a two-layer ground's
/// blend (a cliff's `_c0` black throughout: its first layer), a roof's tint, a gate's moss. A mesh put in that shape has
/// none of its own, so each vertex takes the shape's usual value: the material draws it as it draws most of the shape.
fn most_common(b: &[u8], at: usize, stride: usize, n: usize, size: usize) -> Option<Vec<u8>> {
    if n == 0 || size == 0 || stride < size {
        return None;
    }
    let end = at.checked_add((n - 1).checked_mul(stride)?)?.checked_add(size)?;
    if end > b.len() {
        return None;
    }
    let mut count: std::collections::HashMap<&[u8], usize> = std::collections::HashMap::new();
    for i in 0..n {
        *count.entry(&b[at + i * stride..at + i * stride + size]).or_default() += 1;
    }
    count.into_iter().max_by(|x, y| x.1.cmp(&y.1).then(y.0.cmp(x.0))).map(|(v, _)| v.to_vec())
}

/// The bone most of a weighted shape's vertices are mainly on: the most common first component of their `_i0` (`size`
/// bytes each, `width` a component, at `at`, the next vertex `stride` on); a tie the lowest. A letter's body, not the
/// flap that folds: the pair of bones a vertex names varies along a fold, its main one does not.
fn main_bone(b: &[u8], at: usize, stride: usize, n: usize, width: usize) -> Option<u32> {
    if n == 0 || width == 0 || stride < width {
        return None;
    }
    let end = at.checked_add((n - 1).checked_mul(stride)?)?.checked_add(width)?;
    if end > b.len() {
        return None;
    }
    let mut count: std::collections::HashMap<u32, usize> = std::collections::HashMap::new();
    for i in 0..n {
        let mut v = [0u8; 4];
        v[..width].copy_from_slice(&b[at + i * stride..at + i * stride + width]);
        *count.entry(u32::from_le_bytes(v)).or_default() += 1;
    }
    count.into_iter().max_by(|x, y| x.1.cmp(&y.1).then(y.0.cmp(&x.0))).map(|(v, _)| v)
}

/// A component's bytes in an integer format (`is_int`): 1 for 8, 8_8 and 8_8_8_8, 2 for 16 and 16_16, 4 for 32.
fn int_width(format: u32) -> usize {
    match format >> 8 {
        0x02 | 0x09 | 0x0B => 1,
        0x0A | 0x12 => 2,
        _ => 4,
    }
}

/// A mesh of one shape (0x60 bytes): its name, FVTX, meshes, boxes and spheres; +0x52 its material, +0x56 its vertex
/// buffer, +0x5A its vertices' bone count (0: rigid), +0x5B its meshes (LODs).
const FSHP_SIZE: u64 = 0x60;
const FVTX_SIZE: u64 = 0x58;
const FMAT_SIZE: u64 = 0xB0;
const MESH_SIZE: u64 = 0x38;

/// The copy of `model` (a game model, decompressed) with `mesh` in place of one shape's vertices and indices: the shape
/// whose material names `texture` (`None`: the model's one shape), its bounds the mesh's; every other shape of the
/// model drawn as nothing (one degenerate triangle). The mesh is added to the memory pool, which grows; what was in it
/// stays (the other shapes' buffers). Its vertices are written in the shape's own layout: a UV past 0..1 makes a 16_16
/// unorm UV a 16_16 float one, a position or UV past 8 makes both 32-bit floats (the buffer laid out again).
pub fn replace_mesh_for(model: &[u8], mesh: &Mesh, texture: Option<&str>) -> Result<Vec<u8>, MeshError> {
    let n = mesh.positions.len();
    if n == 0
        || mesh.normals.len() != n
        || mesh.tangents.len() != n
        || mesh.uvs.len() != n
        || mesh.indices.is_empty()
        || !mesh.indices.len().is_multiple_of(3)
    {
        return Err(MeshError::Empty);
    }
    if mesh.indices.iter().any(|&i| i as usize >= n) {
        return Err(MeshError::Index);
    }
    super::bfres::info(model).map_err(|e| MeshError::Model(e.to_string()))?;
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
        return Err(MeshError::PastEnd);
    }
    // (the shape: the one whose material names the texture, else the model's only one)
    let wears = |k: u32| -> bool {
        let Some(t) = texture else { return false };
        let m = r16(b, shps + FSHP_SIZE * u64::from(k) + 0x52);
        if m >= nmat {
            return false;
        }
        let at = mats + FMAT_SIZE * u64::from(m);
        let (arr, c) = (r64(b, at + 0x20), u64::from(b[(at + 0xA2) as usize]));
        fits(arr, 8 * c) && (0..c).any(|i| name_at(r64(b, arr + 8 * i)) == t)
    };
    let target = match texture {
        Some(t) => (0..nshp).find(|&k| wears(k)).ok_or_else(|| MeshError::NoShape { texture: t.to_owned() })?,
        None if nshp == 1 => 0,
        None => return Err(MeshError::Shapes { fvtx: nvtx, fshp: nshp }),
    };
    let fshp = shps + FSHP_SIZE * u64::from(target);
    // (0: rigid in the shape's bone's space; 1: rigid, each vertex on the bone its `_i0` names, the shape's most common;
    // 2 and more: weighted, its bones `_i0` and weights `_w0`: each vertex wholly on the bone most of the shape's are
    // mainly on (the letter item's body, not its folding flaps), the whole mesh moving with it)
    let vi = r16(b, fshp + 0x56);
    if vi >= nvtx {
        return Err(MeshError::PastEnd);
    }
    let fvtx = vtxs + FVTX_SIZE * u64::from(vi);
    if &b[fvtx as usize..fvtx as usize + 4] != b"FVTX" {
        return Err(MeshError::PastEnd);
    }
    let nbuf = u32::from(b[fvtx as usize + 0x4D]);
    if nbuf != 1 {
        return Err(MeshError::Buffers { buffers: nbuf });
    }
    let nattr = usize::from(b[fvtx as usize + 0x4C]);
    let attrs = r64(b, fvtx + 0x08);
    let stride_at = r64(b, fvtx + 0x38);
    let size_at = r64(b, fvtx + 0x30);
    if !fits(attrs, 0x10 * nattr as u64) || !fits(stride_at, 4) || !fits(size_at, 4) {
        return Err(MeshError::PastEnd);
    }
    let mut stride = r32(b, stride_at) as usize;
    // (the shape's own vertices, where an attribute the mesh does not give is read: the pool's start, the buffer in it)
    let own_at = {
        let info = r64(b, 0xB0);
        if fits(info, 0x10) { (r64(b, info + 8) + u64::from(r32(b, fvtx + 0x48))) as usize } else { usize::MAX }
    };
    let (own_n, own_stride) = (r32(b, fvtx + 0x50) as usize, stride);
    let mut out = b.to_vec();
    // (the attributes: a UV past 0..1 in a 16_16 unorm one makes it 16_16 float; a position or UV past WIDE makes
    // both 32-bit floats, the buffer laid out again, each attribute after the last: half floats are centimetres there)
    let wide_uv = mesh.uvs.iter().any(|u| u.iter().any(|c| !(0.0..=1.0).contains(c)));
    let wide = mesh.positions.iter().any(|p| p.iter().any(|c| c.abs() > WIDE))
        || mesh.uvs.iter().any(|u| u.iter().any(|c| c.abs() > WIDE));
    let mut layout = Vec::with_capacity(nattr);
    let mut next = 0usize;
    // (a weighted shape: every vertex of the mesh wholly on the bone most of the shape's are mainly on, its `_i0`'s
    // first component; the bones and weights are not each attribute's most common value, which may be a fold's pair)
    let weighted = b[(fshp + 0x5A) as usize] >= 2;
    let main = (0..nattr)
        .map(|k| attrs + 0x10 * k as u64)
        .find(|&a| name_at(r64(b, a)) == "_i0")
        .filter(|_| weighted && own_at != usize::MAX)
        .and_then(|a| {
            let format = r32(b, a + 8);
            is_int(format).then_some(())?;
            main_bone(b, own_at + r16(b, a + 0xC) as usize, own_stride, own_n, int_width(format))
        });
    for k in 0..nattr {
        let a = attrs + 0x10 * k as u64;
        let name = name_at(r64(b, a));
        let mut format = r32(b, a + 8);
        let mut offset = r16(b, a + 0xC) as usize;
        let own_offset = offset;
        if r16(b, a + 0xE) != 0 {
            return Err(MeshError::Buffers { buffers: r16(b, a + 0xE) + 1 });
        }
        if name == "_u0" && format == 0x1201 && wide_uv {
            format = 0x1205;
        }
        if wide {
            match name.as_str() {
                "_p0" => format = 0x1805,
                "_u0" => format = 0x1705,
                _ => {}
            }
            offset = next;
            next += size_of(format);
            put_u16(&mut out, (a + 0xC) as usize, offset as u16);
        }
        put_u32(&mut out, (a + 8) as usize, format);
        if (!wide && offset + size_of(format) > stride) || !encode(format, [0.0; 4], &mut [0u8; 16]) {
            return Err(MeshError::Format { name, format });
        }
        // (an attribute the mesh does not give keeps its format: the shape's most common value, as written)
        let own = match name.as_str() {
            "_p0" | "_n0" | "_t0" | "_u0" => None,
            "_c0" if mesh.color.is_some() => None,
            _ if own_at == usize::MAX => None,
            i if main.is_some() && i.starts_with("_i") => {
                let mut v = vec![0u8; size_of(format)];
                let bone = main.unwrap_or(0) as f32;
                encode(format, [bone; 4], &mut v).then_some(v)
            }
            w if main.is_some() && w.starts_with("_w") => {
                let mut v = vec![0u8; size_of(format)];
                encode(format, if w == "_w0" { [1.0, 0.0, 0.0, 0.0] } else { [0.0; 4] }, &mut v).then_some(v)
            }
            _ => most_common(b, own_at + own_offset, own_stride, own_n, size_of(format)),
        };
        layout.push((name, format, offset, own));
    }
    if wide {
        stride = next;
        put_u32(&mut out, stride_at as usize, stride as u32);
    }
    // (the vertices, in the shape's layout)
    let mut verts = vec![0u8; n * stride];
    for i in 0..n {
        for (name, format, offset, own) in &layout {
            let at = i * stride + offset;
            match own {
                Some(v) => verts[at..at + v.len()].copy_from_slice(v),
                None => {
                    encode(*format, value(name, mesh, i), &mut verts[at..at + size_of(*format)]);
                }
            }
        }
    }
    // (the indices: u16 while every vertex fits, else u32)
    let wide_idx = n > 0xFFFF;
    let mut idx = Vec::with_capacity(mesh.indices.len() * if wide_idx { 4 } else { 2 });
    for &i in &mesh.indices {
        if wide_idx {
            idx.extend_from_slice(&i.to_le_bytes());
        } else {
            idx.extend_from_slice(&(i as u16).to_le_bytes());
        }
    }
    // (the pool: its info, data and object, and the relocation table after them)
    let info = r64(b, 0xB0);
    let pool_obj = r64(b, 0xA8);
    let rlt = u64::from(r32(b, 0x18));
    if !fits(info, 0x10)
        || !fits(pool_obj, POOL_OBJECT as u64)
        || !fits(rlt, 0x10)
        || &b[rlt as usize..rlt as usize + 4] != b"_RLT"
    {
        return Err(MeshError::PastEnd);
    }
    let pool = r64(b, info + 8) as usize;
    let old_size = r32(b, info + 4) as usize;
    let nsec = r32(b, rlt + 8) as usize;
    if nsec != 6 || pool + old_size > pool_obj as usize || rlt < pool_obj + POOL_OBJECT as u64 {
        return Err(MeshError::Model(format!("its relocation table has {nsec} sections, not the 6 of a model")));
    }
    // (added after what the pool holds: a degenerate triangle the other shapes draw, the indices, the vertices)
    let none_at = align(old_size, INDEX_ALIGN);
    let idx_at = none_at + INDEX_ALIGN;
    let vtx_at = align(idx_at + idx.len().max(1), INDEX_ALIGN);
    let pool_size = align(vtx_at + verts.len(), POOL_ALIGN);
    // (everything from the pool's object on, the table among it, moved as one)
    let new_obj = pool + pool_size;
    let new_rlt = new_obj + (rlt - pool_obj) as usize;
    let mut f = out[..pool + old_size].to_vec();
    f.resize(new_obj, 0);
    f[pool + idx_at..pool + idx_at + idx.len()].copy_from_slice(&idx);
    f[pool + vtx_at..pool + vtx_at + verts.len()].copy_from_slice(&verts);
    f.extend_from_slice(&b[pool_obj as usize..]);
    // (the table's sections: the pool's two parts (the vertex part grown), the ones from the pool's object on moved with
    // it, and every pointer into the pool's object set to its new place)
    let sec = |k: usize| new_rlt + 0x10 + 0x18 * k;
    let entries = new_rlt + 0x10 + 0x18 * nsec;
    let delta = new_obj as i64 - pool_obj as i64;
    let idx_part = (r32(&f, sec(1) as u64 + 0xC) as usize).min(pool_size);
    put_u32(&mut f, sec(2) + 8, (pool + idx_part) as u32);
    put_u32(&mut f, sec(2) + 0xC, (pool_size - idx_part) as u32);
    for k in 3..nsec {
        let at = sec(k) + 8;
        let pos = r32(&f, at as u64) as i64 + delta;
        put_u32(&mut f, at, pos as u32);
    }
    {
        let first = r32(&f, sec(4) as u64 + 0x10) as usize;
        let count = r32(&f, sec(4) as u64 + 0x14) as usize;
        for e in first..first + count {
            let at = entries + 8 * e;
            if at + 8 > f.len() {
                return Err(MeshError::PastEnd);
            }
            let (pos, structs, offsets, pad) =
                (r32(&f, at as u64) as usize, r16(&f, at as u64 + 4) as usize, f[at + 6] as usize, f[at + 7] as usize);
            for s in 0..structs {
                for o in 0..offsets {
                    let p = pos + 8 * (s * (offsets + pad) + o);
                    if p + 8 > pool {
                        return Err(MeshError::PastEnd);
                    }
                    let v = r64(&f, p as u64) as i64 + delta;
                    put_u64(&mut f, p, v as u64);
                }
            }
        }
    }
    // (the string pool's block says where the next block, the table, is)
    let str_at = r64(&f, 0xD0).wrapping_sub(0x14);
    if str_at + 0x10 <= pool as u64
        && &f[str_at as usize..str_at as usize + 4] == b"_STR"
        && r64(&f, str_at + 8) == rlt - str_at
    {
        put_u64(&mut f, str_at as usize + 8, new_rlt as u64 - str_at);
    }
    put_u32(&mut f, new_rlt + 4, new_rlt as u32);
    put_u32(&mut f, 0x18, new_rlt as u32);
    let total = f.len();
    put_u32(&mut f, 0x1C, total as u32);
    put_u32(&mut f, info as usize + 4, pool_size as u32);
    // (the vertex buffer: its offset in the pool, size and count)
    put_u32(&mut f, fvtx as usize + 0x48, vtx_at as u32);
    put_u32(&mut f, size_at as usize, verts.len() as u32);
    put_u32(&mut f, fvtx as usize + 0x50, n as u32);
    // (each shape's meshes: the target's every LOD the mesh, all its triangles one submesh; the others' the degenerate
    // triangle)
    for k in 0..nshp {
        let s = shps + FSHP_SIZE * u64::from(k);
        let meshes = r64(&f, s + 0x18);
        let nmesh = u64::from(f[s as usize + 0x5B]).max(1);
        let mine = k == target;
        for l in 0..nmesh {
            let m = meshes + MESH_SIZE * l;
            if !fits(m, MESH_SIZE) {
                return Err(MeshError::PastEnd);
            }
            let subs = r64(&f, m);
            let size_p = r64(&f, m + 0x18);
            if !fits(subs, 8) || !fits(size_p, 4) {
                return Err(MeshError::PastEnd);
            }
            let (at, count, bytes, format) = if mine {
                (idx_at, mesh.indices.len(), idx.len(), if wide_idx { 2 } else { 1 })
            } else {
                (none_at, 3, 6, 1)
            };
            put_u32(&mut f, subs as usize, 0);
            put_u32(&mut f, subs as usize + 4, count as u32);
            put_u32(&mut f, size_p as usize, bytes as u32);
            put_u32(&mut f, m as usize + 0x20, at as u32);
            put_u32(&mut f, m as usize + 0x28, format);
            put_u32(&mut f, m as usize + 0x2C, count as u32);
            put_u32(&mut f, m as usize + 0x30, 0);
            put_u16(&mut f, m as usize + 0x34, 1);
        }
    }
    let nmesh = usize::from(f[fshp as usize + 0x5B]).max(1);
    // (its bounds: every box the mesh's, every sphere round it)
    let (mut lo, mut hi) = ([f32::MAX; 3], [f32::MIN; 3]);
    for p in &mesh.positions {
        for k in 0..3 {
            lo[k] = lo[k].min(p[k]);
            hi[k] = hi[k].max(p[k]);
        }
    }
    let c = [(lo[0] + hi[0]) / 2.0, (lo[1] + hi[1]) / 2.0, (lo[2] + hi[2]) / 2.0];
    let e = [(hi[0] - lo[0]) / 2.0, (hi[1] - lo[1]) / 2.0, (hi[2] - lo[2]) / 2.0];
    let r = mesh
        .positions
        .iter()
        .map(|p| ((p[0] - c[0]).powi(2) + (p[1] - c[1]).powi(2) + (p[2] - c[2]).powi(2)).sqrt())
        .fold(0.0f32, f32::max);
    let boxes = r64(&f, fshp + 0x38);
    let spheres = r64(&f, fshp + 0x40);
    // (one box a submesh and one a mesh: here one submesh, so two a mesh)
    for k in 0..2 * nmesh {
        let at = boxes + 24 * k as u64;
        if boxes == 0 || !fits(at, 24) {
            break;
        }
        for (j, v) in c.iter().chain(e.iter()).enumerate() {
            f[at as usize + 4 * j..at as usize + 4 * j + 4].copy_from_slice(&v.to_le_bytes());
        }
    }
    for k in 0..nmesh {
        let at = spheres + 16 * k as u64;
        if spheres == 0 || !fits(at, 16) {
            break;
        }
        for (j, v) in c.iter().chain(std::iter::once(&r)).enumerate() {
            f[at as usize + 4 * j..at as usize + 4 * j + 4].copy_from_slice(&v.to_le_bytes());
        }
    }
    Ok(f)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn half_rounds_as_ieee() {
        assert_eq!(half(1.0), 0x3C00);
        assert_eq!(half(-2.0), 0xC000);
        assert_eq!(half(0.5), 0x3800);
        assert_eq!(half(65504.0), 0x7BFF);
        assert_eq!(half(1e6), 0x7C00);
        assert_eq!(half(0.0), 0);
    }

    #[test]
    fn a_bone_index_in_the_integer_formats() {
        for (format, size) in
            [(0x0203, 1), (0x0903, 2), (0x0A03, 2), (0x0B03, 4), (0x1203, 4), (0x1403, 4), (0x0B04, 4)]
        {
            assert_eq!(size_of(format), size, "{format:#06x}");
            let mut o = [0xAAu8; 8];
            assert!(encode(format, [0.0; 4], &mut o), "{format:#06x}");
            assert!(o[..size].iter().all(|&x| x == 0), "{format:#06x}: {o:?}");
            assert_eq!(o[size], 0xAA, "{format:#06x}: past its size");
        }
        let mut o = [0u8; 4];
        assert!(encode(0x0B03, [1.0, 2.0, 3.0, 4.0], &mut o));
        assert_eq!(o, [1, 2, 3, 4]);
        assert!(!encode(0x0B05, [0.0; 4], &mut o), "8_8_8_8 float is no format of a model's");
    }

    #[test]
    fn the_most_common_value_of_an_attribute() {
        // (three vertices of 8 bytes, the attribute the 4 bytes at 4: two black, one white)
        let mut b = vec![0u8; 24];
        b[4..8].copy_from_slice(&[0, 0, 0, 255]);
        b[12..16].copy_from_slice(&[255; 4]);
        b[20..24].copy_from_slice(&[0, 0, 0, 255]);
        assert_eq!(most_common(&b, 4, 8, 3, 4), Some(vec![0, 0, 0, 255]));
        // (a tie: the lowest bytes)
        assert_eq!(most_common(&b, 4, 8, 2, 4), Some(vec![0, 0, 0, 255]));
        // (no vertex, a buffer ending before the last, a stride shorter than the value)
        assert_eq!(most_common(&b, 4, 8, 0, 4), None);
        assert_eq!(most_common(&b, 4, 8, 4, 4), None);
        assert_eq!(most_common(&b, 4, 2, 3, 4), None);
    }

    #[test]
    fn a_normal_in_10_10_10_2_snorm() {
        let mut o = [0u8; 4];
        assert!(encode(0x0E02, [1.0, -1.0, 0.0, 1.0], &mut o));
        let w = u32::from_le_bytes(o);
        assert_eq!(w & 0x3FF, 511);
        assert_eq!((w >> 10) & 0x3FF, (-511i32 as u32) & 0x3FF);
        assert_eq!((w >> 20) & 0x3FF, 0);
        assert_eq!(w >> 30, 1);
    }

    /// A cube of side 1 standing on y 0: 24 vertices (4 a face, each face its normal and tangent), 36 indices.
    pub(crate) fn cube() -> Mesh {
        let mut m = Mesh::default();
        let faces: [([f32; 3], [f32; 3], [f32; 3]); 6] = [
            ([1., 0., 0.], [0., 0., -1.], [0., 1., 0.]),
            ([-1., 0., 0.], [0., 0., 1.], [0., 1., 0.]),
            ([0., 1., 0.], [1., 0., 0.], [0., 0., -1.]),
            ([0., -1., 0.], [1., 0., 0.], [0., 0., 1.]),
            ([0., 0., 1.], [1., 0., 0.], [0., 1., 0.]),
            ([0., 0., -1.], [-1., 0., 0.], [0., 1., 0.]),
        ];
        for (n, t, u) in faces {
            let base = m.positions.len() as u32;
            for (a, b) in [(-0.5f32, -0.5f32), (0.5, -0.5), (0.5, 0.5), (-0.5, 0.5)] {
                let p = [
                    0.5 * n[0] + a * t[0] + b * u[0],
                    0.5 + 0.5 * n[1] + a * t[1] + b * u[1],
                    0.5 * n[2] + a * t[2] + b * u[2],
                ];
                m.positions.push(p);
                m.normals.push(n);
                m.tangents.push([t[0], t[1], t[2], 1.0]);
                m.uvs.push([a + 0.5, 0.5 - b]);
            }
            m.indices.extend_from_slice(&[base, base + 1, base + 2, base, base + 2, base + 3]);
        }
        m
    }

    /// The cube put in a game model the developer names (`LONGSHOT_DONOR_MODEL`, a decompressed `.bfres` of their own
    /// game; never a file of this repository), written to `LONGSHOT_DONOR_OUT` and read back.
    #[test]
    fn a_cube_in_a_donor_model_of_the_developer_s_game() {
        let (Ok(src), Ok(dst)) = (std::env::var("LONGSHOT_DONOR_MODEL"), std::env::var("LONGSHOT_DONOR_OUT")) else {
            return;
        };
        let donor = std::fs::read(src).unwrap();
        let out = replace_mesh(&donor, &cube()).unwrap();
        let info = crate::assets::bfres::info(&out).unwrap();
        assert_eq!(info.models, 1);
        std::fs::write(dst, out).unwrap();
    }

    /// The cube put in the shape of a game model the developer names (`LONGSHOT_DONOR_MODEL`) that wears a texture
    /// (`LONGSHOT_DONOR_WEARS`), written to `LONGSHOT_DONOR_OUT`: read back, every attribute the cube does not give
    /// (a vertex colour, a second UV) the shape's own most common value.
    #[test]
    fn a_cube_in_the_shape_wearing_a_texture_takes_its_own_vertex_colours() {
        let (Ok(src), Ok(wears), Ok(dst)) = (
            std::env::var("LONGSHOT_DONOR_MODEL"),
            std::env::var("LONGSHOT_DONOR_WEARS"),
            std::env::var("LONGSHOT_DONOR_OUT"),
        ) else {
            return;
        };
        let donor = std::fs::read(src).unwrap();
        let out = replace_mesh_for(&donor, &cube(), Some(&wears)).unwrap();
        crate::assets::bfres::info(&out).unwrap();
        std::fs::write(dst, out).unwrap();
    }

    /// The cube put in a game model of one shape rigid on one bone (skin count 1: an item's, `LONGSHOT_DONOR_ONE_BONE`,
    /// a decompressed `.bfres` of the developer's own game): taken, the shape still on its bone, with the cube's
    /// vertices (its bone index the shape's own, as any attribute the cube does not give).
    #[test]
    fn a_bone_weight_in_the_unorm_formats() {
        let mut out = [0u8; 4];
        assert!(encode(0x0901, [1.0, 0.0, 0.0, 0.0], &mut out));
        assert_eq!(&out[..2], &[0xFF, 0x00]);
        assert_eq!((size_of(0x0901), size_of(0x0201)), (2, 1));
    }

    /// The cube put in a weighted shape (skin count 2: the letter item's, `LONGSHOT_DONOR_WEIGHTED`, a decompressed
    /// `.bfres` of the developer's own game): taken, still weighted, every vertex on the shape's most common bones and
    /// weights.
    #[test]
    fn a_cube_in_a_weighted_shape() {
        let Ok(src) = std::env::var("LONGSHOT_DONOR_WEIGHTED") else { return };
        let donor = std::fs::read(src).unwrap();
        let before = shapes(&donor).unwrap();
        let w = before.iter().find(|s| s.skin >= 2 && !s.textures.is_empty()).unwrap_or_else(|| panic!("{before:?}"));
        let out = replace_mesh_for(&donor, &cube(), Some(&w.textures[0])).unwrap();
        let after = shapes(&out).unwrap();
        assert!(after.iter().any(|s| s.skin == w.skin && s.vertices == cube().positions.len() as u32), "{after:?}");
    }

    #[test]
    fn the_main_bone_of_a_weighted_shape() {
        // (three vertices of 4 bytes: bones (3, 0), (0, 1), (0, 2): the pair (0, x) varies, its main bone 0 does not)
        let b = [3, 0, 0xFF, 0, 0, 1, 0x80, 0x7F, 0, 2, 0x80, 0x7F];
        assert_eq!(main_bone(&b, 0, 4, 3, 1), Some(0));
        assert_eq!(main_bone(&b, 0, 4, 1, 1), Some(3));
        assert_eq!(main_bone(&b, 0, 4, 4, 1), None);
        assert_eq!((int_width(0x0903), int_width(0x1203), int_width(0x1403)), (1, 2, 4));
    }

    #[test]
    fn a_cube_in_a_shape_on_one_bone() {
        let Ok(src) = std::env::var("LONGSHOT_DONOR_ONE_BONE") else { return };
        let donor = std::fs::read(src).unwrap();
        let before = shapes(&donor).unwrap();
        let one = before.iter().find(|s| s.skin == 1 && !s.textures.is_empty()).unwrap_or_else(|| panic!("{before:?}"));
        let out = replace_mesh_for(&donor, &cube(), Some(&one.textures[0])).unwrap();
        let after = shapes(&out).unwrap();
        assert!(after.iter().any(|s| s.skin == 1 && s.vertices == cube().positions.len() as u32), "{after:?}");
    }

    #[test]
    fn a_mesh_s_colour_is_its_vertex_colour() {
        let m = Mesh { color: Some([0.5, 0.25, 1.0, 1.0]), ..cube() };
        assert_eq!(value("_c0", &m, 0), [0.5, 0.25, 1.0, 1.0]);
        assert_eq!(value("_c0", &cube(), 0), [1.0; 4], "no colour: white");
        let mut o = [0u8; 4];
        assert!(encode(0x0B01, value("_c0", &m, 3), &mut o));
        assert_eq!(o, [128, 64, 255, 255]);
    }

    /// The cube in a one-shape model the developer names whose shape has a vertex colour (`LONGSHOT_DONOR_TINTED`: the
    /// game's Land_LakeHrl_Rock_B_01, decompressed), with a colour: every vertex's `_c0` that colour, not the shape's own.
    #[test]
    fn a_cube_tinted_in_a_shape_with_a_vertex_colour() {
        let Ok(src) = std::env::var("LONGSHOT_DONOR_TINTED") else { return };
        let donor = std::fs::read(src).unwrap();
        let out = replace_mesh_for(&donor, &Mesh { color: Some([0.8, 0.4, 0.2, 1.0]), ..cube() }, None).unwrap();
        let fmdl = r64(&out, 0x28);
        let fvtx = r64(&out, fmdl + 0x20);
        let (attrs, nattr) = (r64(&out, fvtx + 0x08), u64::from(out[fvtx as usize + 0x4C]));
        let stride = r32(&out, r64(&out, fvtx + 0x38)) as usize;
        let base = r64(&out, r64(&out, 0xB0) + 8) as usize + r32(&out, fvtx + 0x48) as usize;
        let name = |p: u64| {
            let l = r16(&out, p) as usize;
            String::from_utf8_lossy(&out[p as usize + 2..p as usize + 2 + l]).into_owned()
        };
        let c0 = (0..nattr).map(|k| attrs + 0x10 * k).find(|&a| name(r64(&out, a)) == "_c0").expect("no _c0");
        assert_eq!(r32(&out, c0 + 8), 0x0B01);
        let off = r16(&out, c0 + 0xC) as usize;
        for v in 0..cube().positions.len() {
            assert_eq!(&out[base + v * stride + off..base + v * stride + off + 4], &[204, 102, 51, 255], "vertex {v}");
        }
    }

    /// The shapes of a game model the developer names (`LONGSHOT_DONOR_MODEL`): one at least, each with its vertices.
    #[test]
    fn the_shapes_of_a_donor_model_of_the_developer_s_game() {
        let Ok(src) = std::env::var("LONGSHOT_DONOR_MODEL") else { return };
        let shapes = shapes(&std::fs::read(src).unwrap()).unwrap();
        assert!(!shapes.is_empty() && shapes.iter().all(|s| s.vertices > 0), "{shapes:?}");
    }

    /// A grid of `n` x `n` quads, 1 m each, its UVs 0..n (past 0..1: a float UV).
    pub(crate) fn grid(n: u32) -> Mesh {
        let mut m = Mesh::default();
        for z in 0..=n {
            for x in 0..=n {
                m.positions.push([x as f32, 0.0, z as f32]);
                m.normals.push([0.0, 1.0, 0.0]);
                m.tangents.push([1.0, 0.0, 0.0, 1.0]);
                m.uvs.push([x as f32, z as f32]);
            }
        }
        for z in 0..n {
            for x in 0..n {
                let a = z * (n + 1) + x;
                m.indices.extend_from_slice(&[a, a + n + 1, a + 1, a + 1, a + n + 1, a + n + 2]);
            }
        }
        m
    }

    /// A grid that outgrows the donor's pool, then renamed as a skin's copy is: both read back.
    #[test]
    fn a_grid_outgrowing_the_pool_then_renamed() {
        let (Ok(src), Ok(dst)) = (std::env::var("LONGSHOT_DONOR_MODEL"), std::env::var("LONGSHOT_DONOR_OUT")) else {
            return;
        };
        let donor = std::fs::read(src).unwrap();
        let out = replace_mesh(&donor, &grid(40)).unwrap();
        assert!(out.len() > donor.len() + 0x4000);
        crate::assets::bfres::info(&out).unwrap();
        let t = crate::assets::bfres::textures(&out).unwrap();
        let renamed = crate::assets::bfres::rename_textures(
            &out,
            &[(t[0].as_str(), "M00000000_Grid_0")],
            Some("M00000000_Grid.X"),
        )
        .unwrap();
        let info = crate::assets::bfres::info(&renamed).unwrap();
        assert_eq!(info.file, "M00000000_Grid.X");
        std::fs::write(format!("{dst}.grid"), renamed).unwrap();
    }

    /// A skin with a mesh of the developer's (`LONGSHOT_TEST_GLB`, its texture `LONGSHOT_TEST_PNG`) on the donor:
    /// every file made, the model read back with the mesh's vertex count.
    #[test]
    fn a_glb_skin_on_a_donor_model_of_the_developer_s_game() {
        let (Ok(src), Ok(glb), Ok(png)) = (
            std::env::var("LONGSHOT_DONOR_MODEL"),
            std::env::var("LONGSHOT_TEST_GLB"),
            std::env::var("LONGSHOT_TEST_PNG"),
        ) else {
            return;
        };
        let donor = std::fs::read(src).unwrap();
        let tex = crate::assets::bfres::textures(&donor).unwrap()[0].clone();
        let t =
            crate::assets::SkinTexture { texture: tex, format: crate::assets::SkinFormat::Rgba8, file: "t.png".into() };
        let made = crate::assets::skin_mesh(
            &donor,
            "M00000000_Box",
            "Fm",
            &[t],
            &crate::assets::Reshape { mesh: Some("m.glb"), ..Default::default() },
            |f| match f {
                "m.glb" => std::fs::read(&glb).ok(),
                "t.png" => std::fs::read(&png).ok(),
                _ => None,
            },
        )
        .unwrap();
        let model = &made.last().unwrap().data;
        let m = crate::assets::gltf_mesh(&std::fs::read(&glb).unwrap()).unwrap();
        let fmdl = r64(model, 0x28);
        let fvtx = r64(model, fmdl + 0x20);
        assert_eq!(r32(model, fvtx + 0x50) as usize, m.positions.len());
        eprintln!(
            "mesh: {} vertices, {} triangles; made {:?}",
            m.positions.len(),
            m.indices.len() / 3,
            made.iter().map(|x| (&x.path, x.data.len())).collect::<Vec<_>>()
        );
    }
}
