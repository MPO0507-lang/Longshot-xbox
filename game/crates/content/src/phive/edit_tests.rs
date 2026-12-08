//! A compound written by [`super::super::static_compound`], edited, and read back: the moved actor's bodies where its
//! new placement puts them and its tree holding them there, the removed one's gone from its place, nothing else
//! changed.

use super::super::{Placed, Solid, shapes, static_compound};
use super::{AWAY, Change, Compound, Edit, Srt, Xf, edit};

const TORCH: u64 = 0x39456d57b9e75cc7;

fn cube(h: f64, at: [f64; 3]) -> Vec<shapes::Quad> {
    let c: Vec<[f64; 3]> = (0..8).map(|i| [0, 1, 2].map(|k| at[k] + if i >> k & 1 == 1 { h } else { -h })).collect();
    shapes::hull(&c)
}

fn wood() -> shapes::Surface {
    shapes::Surface { material: 14, sub: 0, tags: 0, layers: 0x39_afff, sublayers: 0x07ff_ffff_eeff_ffff }
}

/// The torch's bodies in its own space: its post and its bowl (each `(quads, centred)`).
fn torch_parts(centred: bool) -> Vec<Vec<shapes::Quad>> {
    if centred { vec![cube(0.4, [0.0; 3])] } else { vec![cube(0.2, [0.0, 0.6, 0.0]), cube(0.45, [0.0, 1.4, 0.1])] }
}

/// A village: a floor, nine crates (a tree of more than one node) and the torch where `srt` puts it, all on layer 2.
fn village(srt: Srt, centred: bool) -> Vec<u8> {
    let floor = [Solid::ground([0.0, 97.5, 0.0], [60.0, 1.0, 60.0], 0.0)];
    let mut placed: Vec<Placed> = (0u32..9)
        .map(|k: u32| {
            let at = [-20.0 + 5.0 * f64::from(k), 98.5, if k.is_multiple_of(2) { 12.0 } else { -12.0 }];
            let body = shapes::Body { quads: cube(0.5, at), surface: wood(), layer: 2, persistence: 1 };
            Placed { hash: 0x100 + u64::from(k), bodies: vec![body] }
        })
        .collect();
    let bodies = torch_parts(centred)
        .into_iter()
        .map(|q| shapes::Body {
            quads: shapes::placed(&q, srt.at, srt.rotate, srt.scale),
            surface: wood(),
            layer: 2,
            persistence: 1,
        })
        .collect();
    placed.push(Placed { hash: TORCH, bodies });
    static_compound("Mc1_Village", 2, &floor, &placed, &[]).unwrap()
}

const A: Srt = Srt { at: [3.0, 98.0, 3.0], rotate: [0.0, 0.4, 0.0], scale: [1.0; 3] };
const B: Srt = Srt { at: [-12.0, 99.0, 8.0], rotate: [0.1, 1.3, -0.05], scale: [1.0; 3] };

fn near(a: [f64; 3], b: [f64; 3], eps: f64) -> bool {
    (0..3).all(|k| (a[k] - b[k]).abs() < eps)
}

/// Each of the torch's bodies: its points at `from` taken through its old instance and its new one land where `to`
/// puts them; its new box is held by every box of its tree above it.
fn follows(before: &[u8], after: &[u8], from: Srt, to: Srt, centred: bool) {
    let (c0, c1) = (Compound::read(before).unwrap(), Compound::read(after).unwrap());
    let at = c1.instances_of(after, TORCH).unwrap();
    assert_eq!(at, c0.instances_of(before, TORCH).unwrap(), "the same instances");
    assert_eq!(at.len(), torch_parts(centred).len(), "an instance a body");
    for ((g, k), part) in at.into_iter().zip(torch_parts(centred)) {
        let (old, new) = (Xf::of(&c0.instance(before, g, k).unwrap()), Xf::of(&c1.instance(after, g, k).unwrap()));
        let was = shapes::placed(&part, from.at, from.rotate, from.scale);
        let now = shapes::placed(&part, to.at, to.rotate, to.scale);
        let mut lo = [f32::MAX; 3];
        let mut hi = [f32::MIN; 3];
        for (q0, q1) in was.iter().zip(&now) {
            for (p0, p1) in q0.iter().zip(q1) {
                let p = new.put(old.back(*p0));
                assert!(near(p, *p1, 1e-3), "a point of body {k}: {p:?}, not {p1:?}");
                for a in 0..3 {
                    lo[a] = lo[a].min(p1[a] as f32);
                    hi[a] = hi[a].max(p1[a] as f32);
                }
            }
        }
        let mine = super::Aabb { lo, hi };
        let path = c1.path_boxes(after, g, k).unwrap();
        assert!(path.len() >= 3, "a leaf, an inner node and the compound's box: {}", path.len());
        for bx in path {
            assert!(bx.holds(&mine, 1e-3), "{bx:?} does not hold body {k} at its new place {mine:?}");
        }
    }
}

#[test]
fn a_moved_actor_s_bodies_follow_its_placement_and_its_tree_holds_them_there() {
    let f = village(A, false);
    let e = edit(&f, &[Edit { hash: TORCH, change: Change::Move { from: A, to: B } }]).unwrap().unwrap();
    assert_eq!(e.file.len(), f.len(), "the file keeps its size");
    assert_eq!((e.actors.as_slice(), e.instances), (&[TORCH][..], 2));
    follows(&f, &e.file, A, B, false);
    // (each crate's instance as it was)
    let (c0, c1) = (Compound::read(&f).unwrap(), Compound::read(&e.file).unwrap());
    for h in 0x100..0x109 {
        for (g, k) in c0.instances_of(&f, h).unwrap() {
            assert_eq!(c0.instance(&f, g, k).unwrap(), c1.instance(&e.file, g, k).unwrap(), "crate {h:#x}");
        }
    }
    // (its flags: a rotation now, a translation still, no scale)
    let (g, k) = c1.instances_of(&e.file, TORCH).unwrap()[0];
    assert_eq!(c1.instance(&e.file, g, k).unwrap().flags & 0xe, 0x6);
    // (moved back, where it was)
    let back = edit(&e.file, &[Edit { hash: TORCH, change: Change::Move { from: B, to: A } }]).unwrap().unwrap();
    follows(&f, &back.file, A, A, false);
}

#[test]
fn a_removed_actor_s_bodies_go_away_below_and_nothing_else_changes() {
    let f = village(A, false);
    let e = edit(&f, &[Edit { hash: TORCH, change: Change::Remove }]).unwrap().unwrap();
    let (c0, c1) = (Compound::read(&f).unwrap(), Compound::read(&e.file).unwrap());
    let at = c0.instances_of(&f, TORCH).unwrap();
    let mut changed: Vec<usize> = (0..f.len()).filter(|&i| f[i] != e.file[i]).collect();
    for &(g, k) in &at {
        let (i0, i1) = (c0.instance(&f, g, k).unwrap(), c1.instance(&e.file, g, k).unwrap());
        assert!((f64::from(i0.translation[1]) - AWAY - f64::from(i1.translation[1])).abs() < 0.01);
        assert_eq!(
            (i0.rotation, i0.scale, i0.translation[0], i0.translation[2]),
            (i1.rotation, i1.scale, i1.translation[0], i1.translation[2])
        );
        // (only its translation's y: 4 bytes of its instance)
        let y = c0.groups[g].insts + 64 * k + 20;
        changed.retain(|i| !(y..y + 4).contains(i));
    }
    assert!(changed.is_empty(), "bytes changed besides the instances' height: {changed:?}");
}

#[test]
fn an_actor_the_compound_does_not_hold_leaves_it_alone() {
    let f = village(A, false);
    assert!(edit(&f, &[Edit { hash: 0xdead, change: Change::Remove }]).unwrap().is_none());
    assert!(edit(&f, &[]).unwrap().is_none());
    assert!(edit(b"Phive", &[]).is_err(), "a file too short");
    assert!(edit(&f[..20_000], &[]).is_err(), "a file cut short");
}

#[test]
fn a_scale_follows_a_body_laid_as_its_placement_and_is_refused_on_another() {
    let big = Srt { at: [-12.0, 99.0, 8.0], rotate: [0.0, 0.7, 0.0], scale: [2.0, 1.0, 0.5] };
    // (the writer lays each body at its mesh's centre, unturned: the post and bowl off the placement's origin)
    let f = village(A, false);
    let err = edit(&f, &[Edit { hash: TORCH, change: Change::Move { from: A, to: big } }]).unwrap_err();
    assert!(err.contains("scale"), "{err}");
    // (a body centred on its placement, unturned, is laid as the game lays its: at the placement, as it)
    let from = Srt { rotate: [0.0; 3], ..A };
    let f = village(from, true);
    let e = edit(&f, &[Edit { hash: TORCH, change: Change::Move { from, to: big } }]).unwrap().unwrap();
    follows(&f, &e.file, from, big, true);
    let c = Compound::read(&e.file).unwrap();
    let (g, k) = c.instances_of(&e.file, TORCH).unwrap()[0];
    assert_eq!(c.instance(&e.file, g, k).unwrap().flags & 0xe, 0xe, "a translation, a rotation and a scale");
}
