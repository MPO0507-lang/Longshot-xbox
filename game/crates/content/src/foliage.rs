//! The game's foliage on a made map: its **turf**, the short grass of Hyrule Field, which is no actor but the foliage
//! system's (`game::foliage`). A map names its foliage scene in its GameBancParam (`FoliageScene`:
//! `Work/Foliage/ResFoliageScene/<scene>.game__foliage__ResFoliageScene.gyml`, its switches and turf settings), and the
//! game loads the scene's placements by name, `Foliage/Placement/Scene/<folder>/<map>.<scene>.<kind>.flnt.zs`, one a
//! kind (Turf, Moss, Stone, Forest, Undergrowth4, Undergrowth8).
//!
//! **A Turf placement** (version 4), as read from the game's own (Ice Cavern's, Zora's Domain's, Hyrule Field's):
//!
//! - u32 4, u32 the tile count, six floats (the file's own: Hyrule Field's 0.01, 0.82, 0.08, 1.2, 0, 0.4);
//! - each tile, 4 bytes: its x, y and z in a grid of 8 m cells, then 0; sorted by z, then y, then x;
//! - the tiles' running record counts: the tile count plus one u32s, from 0;
//! - the records, 12 bytes each, at most 256 a tile (a jittered 16 by 16): bytes 0 to 2 the sample's x, y and z in its
//!   tile at 1/256 of a tile (a ground that crosses a tile's top goes on in the tile above), byte 5 0, byte 11 its turf
//!   kind (an index of `Foliage/ResTurfList/Default`: 0 Default, 4 Fresh, 5 FreshHalf in Hyrule Field). Bytes 3, 4 and 6
//!   to 10 are not read yet: a made sample takes them from one of the game scene's own of its kind.
//!
//! A world position is `(tile - 127 + byte / 256) * 8` on each axis: Link stands on Hyrule Field's samples' heights
//! (within 0.04 m where they are thickest), and a 2 m patch made at a point is seen there in the game (made with 128 on
//! x and z, it stood 8 m off on both).

use crate::bin::u32_at;

/// The version the game's placements have.
pub const VERSION: u32 = 4;
/// A tile's side, in metres.
pub const TILE: f64 = 8.0;
/// A record's bytes.
pub const RECORD: usize = 12;
/// The most records a tile holds (the game's fullest).
pub const PER_TILE: usize = 256;
/// The distance between two made samples (16 a tile side, as the game's fullest tiles).
pub const PITCH: f64 = TILE / 16.0;
/// The most samples a map's turf makes (Hyrule Field has 484,177).
pub const MAX_SAMPLES: usize = 1_000_000;
/// The grid's origin, in tiles, on each axis.
const ORIGIN: f64 = 127.0;

/// A Turf placement read.
#[derive(Debug, Clone, PartialEq)]
pub struct Turf {
    /// The file's six floats.
    pub floats: [f32; 6],
    /// Each tile (x, y, z) and its records.
    pub tiles: Vec<([u8; 3], Vec<[u8; RECORD]>)>,
}

impl Turf {
    /// A placement's bytes read (decompressed), `None` when they are not one.
    #[must_use]
    pub fn read(b: &[u8]) -> Option<Turf> {
        if u32_at(b, 0)? != VERSION {
            return None;
        }
        let n = u32_at(b, 4)? as usize;
        let mut floats = [0f32; 6];
        for (i, f) in floats.iter_mut().enumerate() {
            *f = f32::from_bits(u32_at(b, 8 + 4 * i)?);
        }
        let tiles_at = 32usize;
        let offs_at = tiles_at.checked_add(n.checked_mul(4)?)?;
        let recs_at = offs_at.checked_add(n.checked_add(1)?.checked_mul(4)?)?;
        let mut tiles = Vec::with_capacity(n.min(1 << 16));
        for i in 0..n {
            let t = b.get(tiles_at + 4 * i..tiles_at + 4 * i + 3)?;
            let (from, to) = (u32_at(b, offs_at + 4 * i)? as usize, u32_at(b, offs_at + 4 * i + 4)? as usize);
            if to < from || to - from > PER_TILE {
                return None;
            }
            let recs = b.get(recs_at.checked_add(from * RECORD)?..recs_at.checked_add(to * RECORD)?)?;
            let recs = recs.as_chunks::<RECORD>().0.to_vec();
            tiles.push(([t[0], t[1], t[2]], recs));
        }
        Some(Turf { floats, tiles })
    }

    /// The placement's bytes (to be compressed as the game's `.flnt.zs`), its tiles sorted as the game's are.
    #[must_use]
    pub fn write(&self) -> Vec<u8> {
        let mut tiles: Vec<&([u8; 3], Vec<[u8; RECORD]>)> = self.tiles.iter().filter(|t| !t.1.is_empty()).collect();
        tiles.sort_by_key(|(t, _)| (t[2], t[1], t[0]));
        let mut out = Vec::new();
        out.extend_from_slice(&VERSION.to_le_bytes());
        out.extend_from_slice(&(tiles.len() as u32).to_le_bytes());
        for f in self.floats {
            out.extend_from_slice(&f.to_le_bytes());
        }
        for (t, _) in &tiles {
            out.extend_from_slice(&[t[0], t[1], t[2], 0]);
        }
        let mut at = 0u32;
        out.extend_from_slice(&at.to_le_bytes());
        for (_, r) in &tiles {
            at += r.len() as u32;
            out.extend_from_slice(&at.to_le_bytes());
        }
        for (_, r) in &tiles {
            for rec in r {
                out.extend_from_slice(rec);
            }
        }
        out
    }

    /// Every record of a kind (byte 11).
    fn of_kind(&self, kind: u8) -> Vec<[u8; RECORD]> {
        self.tiles.iter().flat_map(|(_, r)| r.iter().filter(|r| r[11] == kind).copied()).collect()
    }
}

/// A patch of turf: a rectangle about its centre, turned about the up axis.
#[derive(Debug, Clone, PartialEq)]
pub struct Area {
    /// Its centre; its y is near the ground it covers (the ground looked for is the highest within 2 m above it and 8 m
    /// below).
    pub centre: [f64; 3],
    /// Its width (x) and depth (z), in metres.
    pub size: [f64; 2],
    /// Radians about the up axis.
    pub turn: f64,
    /// Its turf kind: the index in the game's turf list.
    pub kind: u8,
}

/// Why no turf was made.
#[derive(Debug, Clone, PartialEq, thiserror::Error)]
pub enum TurfError {
    /// The game scene has no turf of a kind an area asks for.
    #[error("the game's turf there has none of kind {0}")]
    NoKind(u8),
    /// Too many samples.
    #[error("over {MAX_SAMPLES} samples of turf: smaller areas")]
    TooMany,
    /// A sample outside the grid the game reads (about 1 km from the origin).
    #[error("turf at {0:?} is outside the grid the game reads")]
    Outside([f64; 3]),
}

/// A sample's place in the grid: its tile and its bytes in it, `None` outside.
fn cell(p: [f64; 3]) -> Option<([u8; 3], [u8; 3])> {
    let mut tile = [0u8; 3];
    let mut at = [0u8; 3];
    for (i, origin) in [ORIGIN; 3].into_iter().enumerate() {
        let g = p[i] / TILE + origin;
        let t = g.floor();
        if !(0.0..=255.0).contains(&t) {
            return None;
        }
        tile[i] = t as u8;
        at[i] = ((g - t) * 256.0).floor().clamp(0.0, 255.0) as u8;
    }
    Some((tile, at))
}

/// A sample's world position from its tile and bytes.
#[must_use]
pub fn position(tile: [u8; 3], rec: &[u8; RECORD]) -> [f64; 3] {
    let w = |t: u8, b: u8, o: f64| (f64::from(t) - o + f64::from(b) / 256.0) * TILE;
    [w(tile[0], rec[0], ORIGIN), w(tile[1], rec[1], ORIGIN), w(tile[2], rec[2], ORIGIN)]
}

/// A number from a seed and an index (splitmix64), the same on every PC.
fn mix(seed: u64, i: u64) -> u64 {
    let mut z = seed.wrapping_add(i.wrapping_mul(0x9E37_79B9_7F4A_7C15));
    z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
    z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
    z ^ (z >> 31)
}

/// A map's turf: `areas` sampled every [`PITCH`] metres, jittered within each cell as the game's are, each sample on
/// the ground `ground(x, z, near_y)` finds (none there: no sample), its unread bytes one of `game`'s own samples of its
/// kind, and the file's floats `game`'s.
///
/// # Errors
/// A kind `game` has none of, too many samples, or a sample outside the grid.
pub fn make(
    game: &Turf,
    areas: &[Area],
    ground: impl Fn(f64, f64, f64) -> Option<f64>,
    seed: u64,
) -> Result<Turf, TurfError> {
    let mut tiles: std::collections::BTreeMap<[u8; 3], Vec<[u8; RECORD]>> = std::collections::BTreeMap::new();
    let mut count = 0usize;
    let mut n = 0u64;
    for a in areas {
        let donors = game.of_kind(a.kind);
        if donors.is_empty() {
            return Err(TurfError::NoKind(a.kind));
        }
        let (sin, cos) = a.turn.sin_cos();
        let cols = (a.size[0] / PITCH).ceil().max(1.0) as u64;
        let rows = (a.size[1] / PITCH).ceil().max(1.0) as u64;
        if cols.saturating_mul(rows) > MAX_SAMPLES as u64 {
            return Err(TurfError::TooMany);
        }
        for r in 0..rows {
            for c in 0..cols {
                n += 1;
                let h = mix(seed, n);
                let jx = (h & 0xFFFF) as f64 / 65536.0;
                let jz = ((h >> 16) & 0xFFFF) as f64 / 65536.0;
                let lx = -a.size[0] / 2.0 + (c as f64 + jx) * PITCH;
                let lz = -a.size[1] / 2.0 + (r as f64 + jz) * PITCH;
                if lx > a.size[0] / 2.0 || lz > a.size[1] / 2.0 {
                    continue;
                }
                // (the game's turn: x' = x cos + z sin, z' = -x sin + z cos)
                let x = a.centre[0] + lx * cos + lz * sin;
                let z = a.centre[2] - lx * sin + lz * cos;
                let Some(y) = ground(x, z, a.centre[1]) else { continue };
                let p = [x, y, z];
                let (tile, at) = cell(p).ok_or(TurfError::Outside(p))?;
                let list = tiles.entry(tile).or_default();
                if list.len() >= PER_TILE {
                    continue;
                }
                let mut rec = donors[(h >> 32) as usize % donors.len()];
                rec[..3].copy_from_slice(&at);
                rec[11] = a.kind;
                list.push(rec);
                count += 1;
                if count > MAX_SAMPLES {
                    return Err(TurfError::TooMany);
                }
            }
        }
    }
    Ok(Turf { floats: game.floats, tiles: tiles.into_iter().collect() })
}

/// The folder the game keeps a scene's placements in: the scene's name without its age (`HyruleField_Child`:
/// `HyruleField`).
#[must_use]
pub fn folder_of(scene: &str) -> &str {
    scene.strip_suffix("_Child").or_else(|| scene.strip_suffix("_Adult")).unwrap_or(scene)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn game() -> Turf {
        let mut a = [0u8; RECORD];
        a[3..11].copy_from_slice(&[7, 38, 0, 3, 255, 0, 141, 43]);
        a[11] = 4;
        let mut b = a;
        b[11] = 0;
        b[9] = 99;
        Turf { floats: [0.01, 0.82, 0.08, 1.2, 0.0, 0.4], tiles: vec![([130, 140, 120], vec![a, b])] }
    }

    #[test]
    fn a_placement_reads_and_writes_as_it_was() {
        let g = game();
        let bytes = g.write();
        assert_eq!(u32_at(&bytes, 0), Some(VERSION));
        assert_eq!(bytes.len(), 32 + 4 + 8 + 2 * RECORD);
        assert_eq!(Turf::read(&bytes), Some(g.clone()));
        assert_eq!(Turf::read(&bytes).unwrap().write(), bytes);
        assert_eq!(Turf::read(&bytes[..40]), None, "cut short");
    }

    #[test]
    fn the_grid_places_a_sample_where_the_game_reads_it() {
        let p = [-74.3, 144.6, 250.2];
        let (tile, at) = cell(p).unwrap();
        let mut rec = [0u8; RECORD];
        rec[..3].copy_from_slice(&at);
        let back = position(tile, &rec);
        for i in 0..3 {
            assert!((back[i] - p[i]).abs() < TILE / 256.0, "{back:?} {p:?}");
        }
        assert_eq!(tile, [117, 145, 158], "the origin is 127 on each axis");
        assert!(cell([5000.0, 0.0, 0.0]).is_none());
    }

    #[test]
    fn an_area_is_sampled_on_its_ground_with_the_games_bytes_of_its_kind() {
        let g = game();
        let area = Area { centre: [10.0, 100.0, -6.0], size: [8.0, 4.0], turn: 0.5, kind: 4 };
        let t = make(&g, std::slice::from_ref(&area), |_, _, near| Some(near - 0.25), 7).unwrap();
        let all: Vec<_> = t.tiles.iter().flat_map(|(tile, r)| r.iter().map(move |r| (*tile, *r))).collect();
        assert!((100..=128).contains(&all.len()), "about 16 x 8 samples: {}", all.len());
        for (tile, r) in &all {
            assert_eq!(&r[3..12], &[7, 38, 0, 3, 255, 0, 141, 43, 4], "the game's Fresh sample's bytes");
            let p = position(*tile, r);
            assert!((p[1] - 99.75).abs() < 0.04, "on the ground: {p:?}");
            // (inside the turned rectangle)
            let (dx, dz) = (p[0] - 10.0, p[2] + 6.0);
            let (lx, lz) = (dx * area.turn.cos() - dz * area.turn.sin(), dx * area.turn.sin() + dz * area.turn.cos());
            assert!(lx.abs() <= 4.05 && lz.abs() <= 2.05, "{lx} {lz}");
        }
        assert_eq!(t.floats, g.floats);
        // (no ground: no sample; a kind the game's turf there lacks: refused; the same seed, the same file)
        assert!(make(&g, std::slice::from_ref(&area), |_, _, _| None, 7).unwrap().tiles.is_empty());
        let other = Area { kind: 6, ..area.clone() };
        assert_eq!(make(&g, &[other], |_, _, n| Some(n), 7), Err(TurfError::NoKind(6)));
        assert_eq!(
            make(&g, std::slice::from_ref(&area), |_, _, n| Some(n), 7),
            make(&g, &[area], |_, _, n| Some(n), 7)
        );
        assert_eq!(folder_of("HyruleField_Child"), "HyruleField");
    }
}
