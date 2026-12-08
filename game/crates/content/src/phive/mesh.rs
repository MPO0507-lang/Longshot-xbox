//! Solid boxes made into `hknpMeshShape`s of one geometry section each, as the game's meshes are stored: vertices
//! as three u16s at 1/512 m over the section's origin (an i32 each), quads `(a, b, c, d)` counter-clockwise seen from
//! outside, and an 8-bit tree over the primitives (`hknpAabb8TreeNode`: four boxes a node, `(q + offset) * scale` in
//! the mesh's metres; a leaf when its third index is above its fourth, a lane empty when its low is above its high).

use super::Solid;

/// The vertices a section takes at most (indices are bytes), and the primitives.
const SECTION_VERTICES: usize = 255;
/// A piece of a box is 50 m at most, and a mesh holds the pieces whose centres share a 50 m cell: within 128 m, the
/// span of a u16 at 1/512 m, even turned.
const PIECE: f64 = 50.0;
/// Boxes a mesh holds at most: 8 vertices and 6 quads each.
const MESH_BOXES: usize = 31;
/// Quads a mesh of bodies holds at most: its tree's nodes (a leaf four quads) stay under 256.
const MESH_PRIMS: usize = 240;

/// A box of the 8-bit tree: its low and high steps on each axis.
type Steps = ([u32; 3], [u32; 3]);

/// A node of a section's tree: the six packed lane bytes (low x, high x, low y, high y, low z, high z; lane `c` in
/// byte `c`), and the four indices (primitives in a leaf, nodes in an inner node).
pub(super) struct Aabb8 {
    pub boxes: [u32; 6],
    pub data: [u8; 4],
}

/// One mesh shape: its vertices, primitives and tree, its box about its centre, where its centre is.
pub(super) struct Mesh {
    pub verts: Vec<[u16; 3]>,
    pub origin: [i32; 3],
    pub prims: Vec<[u8; 4]>,
    pub bvh: Vec<Aabb8>,
    pub scale8: [f32; 3],
    pub offset8: [i16; 3],
    pub lo: [f32; 3],
    pub hi: [f32; 3],
    pub centre: [f32; 3],
}

impl Mesh {
    /// The vertex buffer's length: six bytes a vertex, and two more after the last (as the game's).
    pub fn vertex_bytes(&self) -> usize {
        6 * self.verts.len() + 2
    }
    /// Two interior bits a primitive.
    pub fn interior_bytes(&self) -> usize {
        (2 * self.prims.len()).div_ceil(8)
    }
    /// A shape key's bits: one section, a byte for the primitive and one for its triangle.
    pub fn key_bits(&self) -> u8 {
        9
    }
}

/// A box's eight corners (turned about the up axis, as `Solid::turn` says) and six faces.
pub(super) fn corners(c: [f64; 3], size: [f64; 3], turn: f64) -> [[f64; 3]; 8] {
    let (s, co) = turn.sin_cos();
    let h = size.map(|v| v / 2.0);
    let mut out = [[0.0; 3]; 8];
    for (i, o) in out.iter_mut().enumerate() {
        let x = if i & 1 == 0 { -h[0] } else { h[0] };
        let y = if i & 2 == 0 { -h[1] } else { h[1] };
        let z = if i & 4 == 0 { -h[2] } else { h[2] };
        *o = [c[0] + co * x + s * z, c[1] + y, c[2] - s * x + co * z];
    }
    out
}
/// The faces of `corners`' box (corner `i`: x high when bit 0, y bit 1, z bit 2), counter-clockwise from outside:
/// top, bottom, +z, -z, +x, -x.
pub(super) const FACES: [[u8; 4]; 6] =
    [[2, 6, 7, 3], [0, 1, 5, 4], [4, 5, 7, 6], [0, 2, 3, 1], [1, 3, 7, 5], [0, 4, 6, 2]];

/// A solid cut into pieces of [`PIECE`] metres at most along its own axes: (centre, size).
pub(super) fn pieces(b: &Solid) -> Vec<([f64; 3], [f64; 3])> {
    let n = b.size.map(|s| (s / PIECE).ceil().max(1.0) as usize);
    let part = [0, 1, 2].map(|k| b.size[k] / n[k] as f64);
    let (s, co) = b.turn.sin_cos();
    let mut out = Vec::new();
    for i in 0..n[0] {
        for j in 0..n[1] {
            for l in 0..n[2] {
                let local = [
                    -b.size[0] / 2.0 + part[0] * (i as f64 + 0.5),
                    -b.size[1] / 2.0 + part[1] * (j as f64 + 0.5),
                    -b.size[2] / 2.0 + part[2] * (l as f64 + 0.5),
                ];
                let c = [
                    b.centre[0] + co * local[0] + s * local[2],
                    b.centre[1] + local[1],
                    b.centre[2] - s * local[0] + co * local[2],
                ];
                out.push((c, part));
            }
        }
    }
    out
}

/// The meshes of `solids`: pieces grouped by the 50 m cell of their centre, [`MESH_BOXES`] a mesh.
pub(super) fn meshes(solids: &[Solid]) -> Result<Vec<Mesh>, String> {
    let mut cells: std::collections::BTreeMap<[i64; 3], Vec<[[f64; 3]; 8]>> = Default::default();
    for b in solids {
        for (c, size) in pieces(b) {
            let key = c.map(|v| (v / PIECE).floor() as i64);
            cells.entry(key).or_default().push(corners(c, size, b.turn));
        }
    }
    let mut out = Vec::new();
    for boxes in cells.values() {
        for group in boxes.chunks(MESH_BOXES) {
            out.push(mesh(group)?);
        }
    }
    Ok(out)
}

/// Quads (an actor's bodies, [`super::shapes`]) made into meshes: grouped by the 50 m cell of their centre, a mesh
/// taking a cell's quads until it has [`SECTION_VERTICES`] vertices (one a corner shared) or [`MESH_PRIMS`] quads.
pub(super) fn quad_meshes(quads: &[super::shapes::Quad]) -> Result<Vec<Mesh>, String> {
    let mut cells: std::collections::BTreeMap<[i64; 3], Vec<&super::shapes::Quad>> = Default::default();
    for q in quads {
        let c = [0, 1, 2].map(|k| q.iter().map(|p| p[k]).sum::<f64>() / 4.0);
        if c.iter().any(|v| !v.is_finite()) {
            return Err("a body's corner is not a number".to_owned());
        }
        cells.entry(c.map(|v| (v / PIECE).floor() as i64)).or_default().push(q);
    }
    let mut out = Vec::new();
    for qs in cells.values() {
        let (mut points, mut prims): (Vec<[f64; 3]>, Vec<[u8; 4]>) = (Vec::new(), Vec::new());
        let mut keys: std::collections::HashMap<[i64; 3], u8> = Default::default();
        for q in qs {
            let key = |p: &[f64; 3]| p.map(|v| (v * 512.0).round() as i64);
            let new = q.iter().map(key).collect::<std::collections::HashSet<_>>();
            let fresh = new.iter().filter(|k| !keys.contains_key(*k)).count();
            if points.len() + fresh > SECTION_VERTICES || prims.len() == MESH_PRIMS {
                out.push(build(std::mem::take(&mut points), std::mem::take(&mut prims))?);
                keys.clear();
            }
            let prim = q.map(|p| {
                *keys.entry(key(&p)).or_insert_with(|| {
                    points.push(p);
                    (points.len() - 1) as u8
                })
            });
            prims.push(prim);
        }
        if !prims.is_empty() {
            out.push(build(points, prims)?);
        }
    }
    Ok(out)
}

/// Quads, each with its property, made into the sections of one mesh shape of its own file (a `.bphsh`): grouped as
/// [`quad_meshes`] groups them, but in the shape's own space (no centre: each section's vertices over its origin
/// there, as the game's mesh files have them), each section with its primitives' properties.
pub(super) fn sections(quads: &[(usize, super::shapes::Quad)]) -> Result<Vec<(Mesh, Vec<usize>)>, String> {
    let mut cells: std::collections::BTreeMap<[i64; 3], Vec<&(usize, super::shapes::Quad)>> = Default::default();
    for e in quads {
        let c = [0, 1, 2].map(|k| e.1.iter().map(|p| p[k]).sum::<f64>() / 4.0);
        if c.iter().any(|v| !v.is_finite()) {
            return Err("a quad's corner is not a number".to_owned());
        }
        cells.entry(c.map(|v| (v / PIECE).floor() as i64)).or_default().push(e);
    }
    let mut out = Vec::new();
    for qs in cells.values() {
        let (mut points, mut prims, mut props): (Vec<[f64; 3]>, Vec<[u8; 4]>, Vec<usize>) = Default::default();
        let mut keys: std::collections::HashMap<[i64; 3], u8> = Default::default();
        for (prop, q) in qs.iter().map(|e| (e.0, &e.1)) {
            let key = |p: &[f64; 3]| p.map(|v| (v * 512.0).round() as i64);
            let new = q.iter().map(key).collect::<std::collections::HashSet<_>>();
            let fresh = new.iter().filter(|k| !keys.contains_key(*k)).count();
            if points.len() + fresh > SECTION_VERTICES || prims.len() == MESH_PRIMS {
                out.push((
                    build_in(std::mem::take(&mut points), std::mem::take(&mut prims), true)?,
                    std::mem::take(&mut props),
                ));
                keys.clear();
            }
            let prim = q.map(|p| {
                *keys.entry(key(&p)).or_insert_with(|| {
                    points.push(p);
                    (points.len() - 1) as u8
                })
            });
            prims.push(prim);
            props.push(prop);
        }
        if !prims.is_empty() {
            out.push((build_in(points, prims, true)?, props));
        }
    }
    Ok(out)
}

/// One mesh of boxes (their corners), centred on its own box.
fn mesh(boxes: &[[[f64; 3]; 8]]) -> Result<Mesh, String> {
    let prims: Vec<[u8; 4]> =
        (0..boxes.len()).flat_map(|b| FACES.iter().map(move |f| f.map(|i| (8 * b) as u8 + i))).collect();
    build(boxes.iter().flatten().copied().collect(), prims)
}

/// One mesh of `points` and quads of their indices, centred on its own box.
fn build(points: Vec<[f64; 3]>, prims: Vec<[u8; 4]>) -> Result<Mesh, String> {
    build_in(points, prims, false)
}

/// One mesh of `points` and quads of their indices: centred on its own box, or (`own_space`) where they are, its
/// centre the space's origin (a section of a mesh shape's own file).
fn build_in(points: Vec<[f64; 3]>, prims: Vec<[u8; 4]>, own_space: bool) -> Result<Mesh, String> {
    let all = || points.iter();
    let lo = [0, 1, 2].map(|k| all().map(|p| p[k]).fold(f64::MAX, f64::min));
    let hi = [0, 1, 2].map(|k| all().map(|p| p[k]).fold(f64::MIN, f64::max));
    let centre = if own_space { [0.0; 3] } else { [0, 1, 2].map(|k| (lo[k] + hi[k]) / 2.0) };
    let q: Vec<[i64; 3]> = all().map(|p| [0, 1, 2].map(|k| ((p[k] - centre[k]) * 512.0).round() as i64)).collect();
    let origin = [0, 1, 2].map(|k| q.iter().map(|v| v[k]).min().unwrap_or(0));
    let mut verts = Vec::with_capacity(q.len());
    for v in &q {
        let u = [0, 1, 2].map(|k| v[k] - origin[k]);
        if u.iter().any(|&c| c > i64::from(u16::MAX)) {
            return Err("a mesh spans more than 128 m".to_owned());
        }
        verts.push(u.map(|c| c as u16));
    }
    if verts.len() > SECTION_VERTICES {
        return Err(format!("a mesh has {} vertices, more than {SECTION_VERTICES}", verts.len()));
    }
    // (where each vertex is, as the game reads it back: the tree's boxes hold these)
    let real: Vec<[f64; 3]> =
        verts.iter().map(|v| [0, 1, 2].map(|k| (i64::from(v[k]) + origin[k]) as f64 / 512.0)).collect();
    let mlo = [0, 1, 2].map(|k| real.iter().map(|p| p[k]).fold(f64::MAX, f64::min));
    let mhi = [0, 1, 2].map(|k| real.iter().map(|p| p[k]).fold(f64::MIN, f64::max));
    // (the tree's offset is an i16 of steps: far from the space's origin, its steps are longer)
    let scale = [0, 1, 2].map(|k| {
        ((mhi[k] - mlo[k]) / 250.0).max(1.0 / 512.0).max(if own_space {
            mlo[k].abs().max(mhi[k].abs()) / 30000.0
        } else {
            0.0
        }) as f32
    });
    let offset = [0, 1, 2].map(|k| ((mlo[k] / f64::from(scale[k])).floor() as i64 - 2) as i16);
    let bvh = tree8(&prims, &real, scale, offset);
    if bvh.len() > 255 {
        return Err("a mesh's tree has more than 255 nodes".to_owned());
    }
    Ok(Mesh {
        verts,
        origin: origin.map(|o| o as i32),
        prims,
        bvh,
        scale8: scale,
        offset8: offset,
        lo: mlo.map(|v| v as f32),
        hi: mhi.map(|v| v as f32),
        centre: centre.map(|v| v as f32),
    })
}

/// The 8-bit tree over `prims`: node 0 the root; a leaf holds up to four primitives, an inner node up to four
/// children, split along the longest axis of their centres. Each box is widened a step each side (the game reads it
/// back in f32).
fn tree8(prims: &[[u8; 4]], real: &[[f64; 3]], scale: [f32; 3], offset: [i16; 3]) -> Vec<Aabb8> {
    let bound = |ids: &[usize]| -> Steps {
        let mut a = [255u32; 3];
        let mut b = [0u32; 3];
        for &p in ids {
            for &v in &prims[p] {
                for k in 0..3 {
                    let x = real[v as usize][k] / f64::from(scale[k]) - f64::from(offset[k]);
                    a[k] = a[k].min((x.floor() - 1.0).clamp(0.0, 255.0) as u32);
                    b[k] = b[k].max((x.ceil() + 1.0).clamp(0.0, 255.0) as u32);
                }
            }
        }
        (a, b)
    };
    let centre = |p: usize, k: usize| prims[p].iter().map(|&v| real[v as usize][k]).sum::<f64>() / 4.0;
    fn build(
        ids: Vec<usize>,
        nodes: &mut Vec<Option<Aabb8>>,
        bound: &dyn Fn(&[usize]) -> Steps,
        centre: &dyn Fn(usize, usize) -> f64,
    ) -> u8 {
        let i = nodes.len();
        nodes.push(None);
        let pack = |lanes: &[Option<Steps>]| {
            let mut w = [0u32; 6];
            for (c, l) in lanes.iter().enumerate() {
                let (a, b) = l.unwrap_or(([255; 3], [0; 3]));
                for k in 0..3 {
                    w[2 * k] |= a[k] << (8 * c);
                    w[2 * k + 1] |= b[k] << (8 * c);
                }
            }
            w
        };
        if ids.len() <= 4 {
            // (a leaf: its third index above its fourth; an empty lane's index 0)
            let mut lanes: Vec<Option<usize>> = {
                let mut s = ids.clone();
                s.sort_unstable();
                s.into_iter().map(Some).collect()
            };
            match lanes.len() {
                4 => lanes.swap(2, 3),
                3 => lanes.push(None),
                _ => lanes.resize(4, None),
            }
            let mut data = [0, 1, 2, 3].map(|c| lanes[c].map_or(0, |p| p as u8));
            if ids.len() <= 2 {
                data[2] = 1;
                data[3] = 0;
            }
            let boxes: Vec<_> = lanes.iter().map(|l| l.map(|p| bound(&[p]))).collect();
            nodes[i] = Some(Aabb8 { boxes: pack(&boxes), data });
            return i as u8;
        }
        let spread = |k: usize| {
            let (lo, hi) =
                ids.iter().fold((f64::MAX, f64::MIN), |(a, b), &p| (a.min(centre(p, k)), b.max(centre(p, k))));
            hi - lo
        };
        let axis = (0..3).max_by(|&a, &b| spread(a).total_cmp(&spread(b))).unwrap_or(0);
        let mut s = ids;
        s.sort_by(|&a, &b| centre(a, axis).total_cmp(&centre(b, axis)));
        let per = s.len().div_ceil(4);
        let groups: Vec<Vec<usize>> = s.chunks(per).map(<[usize]>::to_vec).collect();
        let mut lanes: Vec<Option<(u8, Steps)>> =
            groups.into_iter().map(|g| Some((build(g.clone(), nodes, bound, centre), bound(&g)))).collect();
        // (an inner node: its third index not above its fourth)
        match lanes.len() {
            3 => lanes.insert(2, None),
            _ => lanes.resize(4, None),
        }
        let data = [0, 1, 2, 3].map(|c| lanes[c].map_or(0, |l| l.0));
        let boxes: Vec<_> = lanes.iter().map(|l| l.map(|l| l.1)).collect();
        nodes[i] = Some(Aabb8 { boxes: pack(&boxes), data });
        i as u8
    }
    let mut nodes = Vec::new();
    build((0..prims.len()).collect(), &mut nodes, &bound, &centre);
    nodes.into_iter().flatten().collect()
}
