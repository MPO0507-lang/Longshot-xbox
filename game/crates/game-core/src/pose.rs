//! Posing an actor's bones and holding an actor still: the mod API's `actors.pose`, `actors.poseBone`,
//! `actors.clearPose` and `actors.freeze`. What was read of the game and how sure it is:
//! docs/dev/reference/actors.md#posing; the layout: [`crate::layout::pose`].
//!
//! **Where it runs.** Nothing is written from the main thread. The main thread keeps each posed or held actor's ask
//! and publishes two tables once a frame, when they change: `actors.poses` (by skeleton: the bones to set) and
//! `actors.holds` (the held actors). Inline table rules read them on the game's job threads: `actors.pose` and its four siblings (one per
//! method of the skeleton step), as a skeleton is about to make its world matrices from its local transforms, writes the posed bones' local transforms
//! ([`site_pose`]); `actors.hold`, right after an actor's frame flags are rebuilt, sets the flag that skips the rest of
//! its update ([`site_hold`]). With nothing posed, held or read, no table is published and each site is one relaxed
//! load.
//!
//! **Which skeleton is whose.** A skeleton names its world matrices; so does its actor's model. The main thread reads
//! the model's pointer each frame and keys the poses table by it; the site reads the skeleton's and looks it up. The
//! skeleton found that way is noted for the main thread, which reads the bones' names and transforms from it.
//!
//! **Standing overrides.** A pose is written every frame until it is cleared. `add` puts it on top of the game's own
//! transform for the frame: when the game did not write a bone again since the site last did (a bone no animation
//! moves), the site starts from the transform it found before its own write, so an added turn never adds up frame
//! after frame. A bone no longer posed is put back as it was found, while the game has not written it since.

use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex};

use game_sites::{MainCell, MainThread};

use crate::actors::{is_game_actor, ptr, publish_rule};
use crate::layout::actors as actor_layout;
use crate::layout::pose as layout;
use crate::mem;

/// Actors posed, held or read at once, every user's together.
pub const ACTORS: usize = 64;
/// Bones one actor's pose sets.
pub const BONES: usize = 64;
/// A bone's name holds 1 to this many bytes less one (printable ASCII, no space).
pub const NAME_MAX: usize = 64;
/// An actor only read stays watched this many frames after its last read.
pub const READ_FRAMES: u64 = 60;
const POSES: &str = "actors.poses";
const HOLDS: &str = "actors.holds";

/// Link's main bones by stable names of the API's own, each to its name in his model (read in a game run), so a mod
/// need not know the game's: `head` is `Head`. Only Link's model: another's bones keep only their own names.
pub const LINK_ALIASES: [(&str, &str); 20] = [
    ("head", "Head"),
    ("neck", "Neck"),
    ("spine", "Spine_2"),
    ("hips", "Skl_Root"),
    ("armL", "Arm_1_L"),
    ("armR", "Arm_1_R"),
    ("forearmL", "Arm_2_L"),
    ("forearmR", "Arm_2_R"),
    ("handL", "Wrist_L"),
    ("handR", "Wrist_R"),
    ("weaponL", "Weapon_L"),
    ("weapon", "Weapon_R"),
    ("thighL", "Leg_1_L"),
    ("thighR", "Leg_1_R"),
    ("shinL", "Leg_2_L"),
    ("shinR", "Leg_2_R"),
    ("footL", "Ankle_L"),
    ("footR", "Ankle_R"),
    ("toeL", "Toe_L"),
    ("toeR", "Toe_R"),
];

/// The model's name of one of Link's aliases ([`LINK_ALIASES`]), `None` for no such alias.
#[must_use]
pub fn link_bone(alias: &str) -> Option<&'static str> {
    LINK_ALIASES.iter().find(|(a, _)| *a == alias).map(|(_, n)| *n)
}

/// The alias of one of Link's bones by its model's name, `None` when it has none.
#[must_use]
pub fn link_alias(name: &str) -> Option<&'static str> {
    LINK_ALIASES.iter().find(|(_, n)| *n == name).map(|(a, _)| *a)
}

/// What this build offers: the pose site and the hold site, on the build whose layout this is.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Features {
    /// Bones read and posed.
    pub pose: bool,
    /// Actors held still.
    pub hold: bool,
}

/// What this build offers (`game_pose_features`). Any thread.
#[must_use]
pub fn features() -> Features {
    let build = host_sys::info::build_id() == layout::BUILD;
    Features { pose: build && game_sites::placed("actors.pose"), hold: build && game_sites::placed("actors.hold") }
}

/// How a bone's pose meets the game's own transform for the frame.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub enum PoseMode {
    /// On top of it: turned by the rotation (in the bone's own axes), moved by the translation, scaled by the scale.
    #[default]
    Add,
    /// In its place: the rotation, translation and scale given (each one left out stays the game's).
    Set,
}

/// A bone, by name or by index.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub enum BoneRef {
    /// Its index in the skeleton.
    Index(u16),
    /// Its name, as the model names it.
    Name(String),
}

/// One bone's pose.
#[derive(Debug, Clone, PartialEq)]
pub struct BonePose {
    /// Which bone.
    pub bone: BoneRef,
    /// How it meets the game's transform.
    pub mode: PoseMode,
    /// A rotation: the game's 3x3 by rows, its axes the columns ([`crate::actors::rotation_from_angles`]).
    pub rotation: Option<[f32; 9]>,
    /// A translation, in the parent bone's space.
    pub translation: Option<[f32; 3]>,
    /// A scale along the bone's own axes.
    pub scale: Option<[f32; 3]>,
    /// Planted: the bone stays where the game's own transforms put it this frame, its parent and grandparent turned
    /// so it reaches there ([`plant`]); its rotation, if given, turns it from the game's in its own axes.
    pub plant: bool,
}

/// One bone of a skeleton as the main thread read it.
#[derive(Debug, Clone, PartialEq)]
pub struct BoneState {
    /// Its name ("" when the model's record could not be read).
    pub name: String,
    /// Its index.
    pub index: u16,
    /// Its parent's index, `None` for a root.
    pub parent: Option<u16>,
    /// Its rotation in its parent's space: the game's 3x3 by rows, its axes the columns.
    pub rotation: [f32; 9],
    /// Its translation in its parent's space.
    pub translation: [f32; 3],
    /// Its scale.
    pub scale: [f32; 3],
}

/// Whether a bone's name is one the API takes: 1 to 63 bytes of printable ASCII, no space.
#[must_use]
pub fn name_ok(s: &str) -> bool {
    !s.is_empty() && s.len() < NAME_MAX && s.bytes().all(|b| (0x21..=0x7e).contains(&b))
}

// ---- a local transform's arithmetic (no memory) ----

/// A bone's local transform, as the skeleton keeps it.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Local {
    /// Its flags word.
    pub flags: u32,
    /// Its scale.
    pub scale: [f32; 3],
    /// Its axes in its parent's space, by rows (row i the bone's axis i).
    pub rows: [f32; 9],
    /// Its translation.
    pub translation: [f32; 3],
}

const IDENTITY: [f32; 9] = [1.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 1.0];

fn f32_at(b: &[u8], at: usize) -> f32 {
    f32::from_le_bytes([b[at], b[at + 1], b[at + 2], b[at + 3]])
}

fn put_f32(b: &mut [u8], at: usize, v: f32) {
    b[at..at + 4].copy_from_slice(&v.to_le_bytes());
}

impl Local {
    /// Read from a record's bytes; the flags say when the rows or the scale stand for none.
    #[must_use]
    pub fn read(b: &[u8; layout::LOCAL_SIZE]) -> Self {
        let flags = u32::from_le_bytes([b[0], b[1], b[2], b[3]]);
        let mut l = Self { flags, scale: [1.0; 3], rows: IDENTITY, translation: [0.0; 3] };
        if flags & layout::FLAGS_SCALE_ONE != layout::FLAGS_SCALE_ONE {
            l.scale = core::array::from_fn(|i| f32_at(b, layout::LOCAL_SCALE + 4 * i));
        }
        if flags & layout::FLAGS_IDENTITY != layout::FLAGS_IDENTITY {
            l.rows = core::array::from_fn(|k| f32_at(b, layout::LOCAL_ROWS + 16 * (k / 3) + 4 * (k % 3)));
            l.translation = core::array::from_fn(|i| f32_at(b, layout::LOCAL_ROWS + 48 + 4 * i));
        }
        l
    }

    /// Its rotation in the game's form: a 3x3 by rows whose columns are the axes (the rows' transpose).
    #[must_use]
    pub fn rotation(&self) -> [f32; 9] {
        transpose(&self.rows)
    }

    /// The record with this transform written over `b` (the flags of what it sets cleared, so the game reads it).
    pub fn write(&self, b: &mut [u8; layout::LOCAL_SIZE], rotation: bool, scale: bool) {
        let mut flags = self.flags;
        if rotation {
            flags &= !layout::FLAGS_IDENTITY;
            for k in 0..9 {
                put_f32(b, layout::LOCAL_ROWS + 16 * (k / 3) + 4 * (k % 3), self.rows[k]);
            }
            for i in 0..3 {
                put_f32(b, layout::LOCAL_ROWS + 48 + 4 * i, self.translation[i]);
            }
        }
        if scale {
            flags &= !layout::FLAGS_SCALE_ONE;
            for i in 0..3 {
                put_f32(b, layout::LOCAL_SCALE + 4 * i, self.scale[i]);
            }
        }
        b[..4].copy_from_slice(&flags.to_le_bytes());
    }
}

fn transpose(m: &[f32; 9]) -> [f32; 9] {
    [m[0], m[3], m[6], m[1], m[4], m[7], m[2], m[5], m[8]]
}

/// `a * b`, 3x3 by rows.
fn mul(a: &[f32; 9], b: &[f32; 9]) -> [f32; 9] {
    core::array::from_fn(|k| {
        let (i, j) = (k / 3, k % 3);
        a[3 * i] * b[j] + a[3 * i + 1] * b[3 + j] + a[3 * i + 2] * b[6 + j]
    })
}

/// A bone's pose as the site applies it: its index resolved, its rotation in the record's form.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Applied {
    /// The bone's index.
    pub index: u16,
    /// How it meets the game's transform.
    pub mode: PoseMode,
    /// The rotation, as rows (the game form's transpose).
    pub rows: Option<[f32; 9]>,
    /// The translation.
    pub translation: Option<[f32; 3]>,
    /// The scale.
    pub scale: Option<[f32; 3]>,
    /// Planted ([`BonePose::plant`]).
    pub plant: bool,
}

impl Applied {
    /// From a pose whose bone is `index`.
    #[must_use]
    pub fn new(index: u16, p: &BonePose) -> Self {
        Self {
            index,
            mode: p.mode,
            rows: p.rotation.map(|r| transpose(&r)),
            translation: p.translation,
            scale: p.scale,
            plant: p.plant,
        }
    }

    /// The pose the site writes before the plants: a planted bone's `set` rotation is never used (the bone keeps the
    /// game's turn: in the model when its chain is solved, as the game left it when it cannot be).
    #[must_use]
    pub fn direct(&self) -> Self {
        let mut d = *self;
        if d.plant && d.mode == PoseMode::Set {
            d.rows = None;
        }
        d
    }

    /// The record `base` with this pose put on it.
    #[must_use]
    pub fn apply(&self, base: &[u8; layout::LOCAL_SIZE]) -> [u8; layout::LOCAL_SIZE] {
        let mut l = Local::read(base);
        let moved = self.rows.is_some() || self.translation.is_some();
        match self.mode {
            PoseMode::Add => {
                // (turned in the bone's own axes: the game form's M R, as rows R^T L)
                if let Some(r) = &self.rows {
                    l.rows = mul(r, &l.rows);
                }
                if let Some(t) = self.translation {
                    l.translation = core::array::from_fn(|i| l.translation[i] + t[i]);
                }
                if let Some(s) = self.scale {
                    l.scale = core::array::from_fn(|i| l.scale[i] * s[i]);
                }
            }
            PoseMode::Set => {
                if let Some(r) = self.rows {
                    l.rows = r;
                }
                if let Some(t) = self.translation {
                    l.translation = t;
                }
                if let Some(s) = self.scale {
                    l.scale = s;
                }
            }
        }
        let mut out = *base;
        l.write(&mut out, moved, self.scale.is_some());
        out
    }
}

// ---- the tables, shared with the game's job threads ----

/// One bone the site wrote: what it wrote, and what it found there before.
#[derive(Debug, Clone, Copy)]
struct Memo {
    index: u16,
    written: [u8; layout::LOCAL_SIZE],
    found: [u8; layout::LOCAL_SIZE],
}

/// What an actor's pose shares with the sites across tables: the skeleton found, and the bones written.
#[derive(Debug, Default)]
pub struct Shared {
    skeleton: AtomicU64,
    memo: Mutex<Vec<Memo>>,
}

impl Shared {
    fn memo(&self) -> std::sync::MutexGuard<'_, Vec<Memo>> {
        self.memo.lock().unwrap_or_else(std::sync::PoisonError::into_inner)
    }
}

/// One posed (or read) actor's entry of the poses table.
#[derive(Debug, Clone)]
pub struct PoseEntry {
    /// Its skeleton's world matrices (the model's pointer): the key.
    pub key: u64,
    /// The actor.
    pub actor: u64,
    shared: Arc<Shared>,
    /// The bones to set (none: only read, or a cleared pose put back).
    pub bones: Vec<Applied>,
}

impl PartialEq for PoseEntry {
    fn eq(&self, o: &Self) -> bool {
        self.key == o.key && self.actor == o.actor && Arc::ptr_eq(&self.shared, &o.shared) && self.bones == o.bones
    }
}

/// The table the site `actors.pose` reads: its entries by key.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct PoseTable {
    /// Sorted by key.
    pub e: Vec<PoseEntry>,
}

/// The table the site `actors.hold` reads: the held actors, sorted.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct HoldTable {
    /// Sorted.
    pub actors: Vec<u64>,
}

// ---- the game's job threads ----

/// The site `actors.hold`'s work (`hos_actor_hold`, the inline C's call): a held actor's skip flag set for the frame,
/// on the thread about to update it, right after the game rebuilt its flags. Whether it was held.
pub fn site_hold(table: &HoldTable, actor: u64) -> bool {
    if table.actors.binary_search(&actor).is_err() {
        return false;
    }
    let Some(flags) = layout::FRAME_FLAGS.read(actor) else { return false };
    flags & layout::FRAME_SKIP != 0 || layout::FRAME_FLAGS.write(actor, flags | layout::FRAME_SKIP)
}

/// A skeleton's bone count, `None` when it is not readable as one.
fn bone_count(skeleton: u64) -> Option<u16> {
    let resource = ptr(skeleton, layout::SKELETON_RESOURCE)?;
    layout::RESOURCE_COUNT.read(resource).filter(|&n| n != 0 && n <= layout::BONES_MAX)
}

fn read_local(local: u64, index: u16) -> Option<[u8; layout::LOCAL_SIZE]> {
    let mut b = [0u8; layout::LOCAL_SIZE];
    mem::read_bytes(local, u64::from(index) * layout::LOCAL_SIZE as u64, &mut b).then_some(b)
}

fn write_local(local: u64, index: u16, b: &[u8; layout::LOCAL_SIZE]) -> bool {
    mem::write_bytes(local, u64::from(index) * layout::LOCAL_SIZE as u64, b)
}

// ---- a planted bone: its parent and grandparent turned so it stays where the game put it ----

type V3 = [f32; 3];

/// `m v`, `m` a 3x3 by rows.
fn mv(m: &[f32; 9], v: V3) -> V3 {
    core::array::from_fn(|i| m[3 * i] * v[0] + m[3 * i + 1] * v[1] + m[3 * i + 2] * v[2])
}
fn add3(a: V3, b: V3) -> V3 {
    [a[0] + b[0], a[1] + b[1], a[2] + b[2]]
}
fn sub3(a: V3, b: V3) -> V3 {
    [a[0] - b[0], a[1] - b[1], a[2] - b[2]]
}
fn scaled(a: V3, k: f32) -> V3 {
    [a[0] * k, a[1] * k, a[2] * k]
}
fn dot3(a: V3, b: V3) -> f32 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}
fn cross3(a: V3, b: V3) -> V3 {
    [a[1] * b[2] - a[2] * b[1], a[2] * b[0] - a[0] * b[2], a[0] * b[1] - a[1] * b[0]]
}
fn len3(a: V3) -> f32 {
    dot3(a, a).sqrt()
}

/// The turn by `angle` (radians) about the unit axis `ax`, a 3x3 by rows (game form: it turns column vectors).
fn axis_angle(ax: V3, angle: f32) -> [f32; 9] {
    let (s, c) = angle.sin_cos();
    let k = 1.0 - c;
    let [x, y, z] = ax;
    [
        c + x * x * k,
        x * y * k - z * s,
        x * z * k + y * s,
        y * x * k + z * s,
        c + y * y * k,
        y * z * k - x * s,
        z * x * k - y * s,
        z * y * k + x * s,
        c + z * z * k,
    ]
}

/// `a` made one long, `None` when it has no length.
fn unit(a: V3) -> Option<V3> {
    let l = len3(a);
    (l > 1e-9).then(|| scaled(a, 1.0 / l))
}

/// A unit direction square to the unit `a`: `a` crossed with the axis it is least along.
fn square_to(a: V3) -> V3 {
    let (x, y, z) = (a[0].abs(), a[1].abs(), a[2].abs());
    let k = if x <= y && x <= z {
        [1.0, 0.0, 0.0]
    } else if y <= z {
        [0.0, 1.0, 0.0]
    } else {
        [0.0, 0.0, 1.0]
    };
    let c = cross3(a, k);
    scaled(c, 1.0 / len3(c))
}

/// The least turn taking direction `a` to direction `b`; for opposite directions, half a turn about an axis square to
/// them.
fn between(a: V3, b: V3) -> [f32; 9] {
    let (Some(a), Some(b)) = (unit(a), unit(b)) else { return IDENTITY };
    let ax = cross3(a, b);
    let s = len3(ax);
    let c = dot3(a, b);
    if s < 1e-7 {
        return if c > 0.0 { IDENTITY } else { axis_angle(square_to(a), core::f32::consts::PI) };
    }
    axis_angle(scaled(ax, 1.0 / s), s.atan2(c))
}

/// A bone's local transform as the game left it this frame: what the site found under its own write while the game
/// has not written the bone since, else what is there now.
fn game_record(local: u64, memo: &[Memo], index: u16) -> Option<[u8; layout::LOCAL_SIZE]> {
    let now = read_local(local, index)?;
    Some(match memo.iter().find(|m| m.index == index) {
        Some(m) if m.written == now => m.found,
        _ => now,
    })
}

/// A bone's world turn (game form) and place in the model, from the root down, each bone's local transform as `local_of`
/// gives it (scales taken as one).
fn world_of(
    parents: &[Option<u16>],
    index: u16,
    local_of: &mut dyn FnMut(u16) -> Option<Local>,
) -> Option<([f32; 9], V3)> {
    let mut path = vec![index];
    let mut at = index;
    while let Some(p) = parents.get(usize::from(at)).copied().flatten() {
        if path.len() > parents.len() {
            return None; // (a loop: not a skeleton)
        }
        path.push(p);
        at = p;
    }
    let (mut r, mut pos) = (IDENTITY, [0.0; 3]);
    for &i in path.iter().rev() {
        let l = local_of(i)?;
        pos = add3(pos, mv(&r, l.translation));
        r = mul(&r, &l.rotation());
    }
    Some((r, pos))
}

/// The bones a planted bone turns: its parent and grandparent, `None` when it has not both.
fn plant_chain(parents: &[Option<u16>], bone: u16) -> Option<(u16, u16)> {
    let shin = parents.get(usize::from(bone)).copied().flatten()?;
    let thigh = parents.get(usize::from(shin)).copied().flatten()?;
    Some((thigh, shin))
}

/// A skeleton's bones' parents (`None` for a root). `None` when a record cannot be read or names a parent the skeleton
/// has not (out of range, or itself): no chain is solved on an ancestry not read whole.
fn read_parents(skeleton: u64, count: u16) -> Option<Vec<Option<u16>>> {
    let records = ptr(ptr(skeleton, layout::SKELETON_RESOURCE)?, layout::RESOURCE_BONES)?;
    (0..count)
        .map(|i| match layout::BONE_PARENT.read(records + u64::from(i) * layout::BONE_SIZE)? {
            p if p == layout::NO_PARENT => Some(None),
            p if p < count && p != i => Some(Some(p)),
            _ => None,
        })
        .collect()
}

/// The planted bones solved, as (their entry in `bones`, the bone, its grandparent, its parent), from the root down: a
/// plant whose bone, parent or grandparent an earlier one (nearer the root, then first in the pose) turns or keeps is
/// left out, so each bone is turned by one solve, and a chain below another reads it as solved.
fn plant_order(bones: &[Applied], parents: &[Option<u16>]) -> Vec<(usize, u16, u16, u16)> {
    let depth = |mut i: u16| {
        let mut d = 0usize;
        while let Some(p) = parents.get(usize::from(i)).copied().flatten() {
            d += 1;
            i = p;
            if d > parents.len() {
                break; // (a loop: world_of refuses it)
            }
        }
        d
    };
    let mut planted: Vec<(usize, usize)> =
        bones.iter().enumerate().filter(|(_, b)| b.plant).map(|(k, b)| (depth(b.index), k)).collect();
    planted.sort_unstable();
    let mut taken: Vec<u16> = Vec::new();
    let mut out = Vec::new();
    for (_, k) in planted {
        let bone = bones[k].index;
        let Some((thigh, shin)) = plant_chain(parents, bone) else { continue };
        if [thigh, shin, bone].iter().any(|i| taken.contains(i)) {
            continue;
        }
        taken.extend([thigh, shin, bone]);
        out.push((k, bone, thigh, shin));
    }
    out
}

/// The model's front and up: the side a chain straight as posed and as the game has it bends to (a knee forward).
const BEND_FALLBACK: [V3; 2] = [[0.0, 0.0, 1.0], [0.0, 1.0, 0.0]];

/// The new local turns (game form) of a planted bone's grandparent (`thigh`), parent (`shin`) and own (`bone`), given
/// each bone's local transform as posed (`posed`) and as the game left it (`game`): the bone reaches where the game put
/// it (or, out of reach, as near as the chain reaches along the line to it), the shin bent on the side the pose bends it,
/// else the game's, else the model's front or up, the bone turned as the game turned it in the model, then by the pose's
/// own `turn` of it. `None` when the chain cannot be solved (a segment of no length, or an ancestry not read).
#[allow(clippy::many_single_char_names, reason = "a two-bone solve's usual names")]
fn solve_plant(
    parents: &[Option<u16>],
    bone: u16,
    turn: Option<[f32; 9]>,
    posed: &mut dyn FnMut(u16) -> Option<Local>,
    game: &mut dyn FnMut(u16) -> Option<Local>,
) -> Option<[(u16, [f32; 9]); 3]> {
    let (thigh, shin) = plant_chain(parents, bone)?;
    let (game_turn, target) = world_of(parents, bone, game)?;
    let above = parents.get(usize::from(thigh)).copied().flatten();
    let (parent_turn, _) = match above {
        Some(p) => world_of(parents, p, posed)?,
        None => (IDENTITY, [0.0; 3]),
    };
    let (_, hip) = world_of(parents, thigh, posed)?;
    let (lt, ls, lb) = (posed(thigh)?, posed(shin)?, posed(bone)?);
    let (l1, l2) = (len3(ls.translation), len3(lb.translation));
    // (a segment of no length has no direction to turn; a length not a number is none)
    if !(l1.is_finite() && l2.is_finite()) || l1 <= 1e-9 || l2 <= 1e-9 {
        return None;
    }
    // (the chain as posed)
    let wt0 = mul(&parent_turn, &lt.rotation());
    let knee0 = add3(hip, mv(&wt0, ls.translation));
    let end0 = add3(knee0, mv(&mul(&wt0, &ls.rotation()), lb.translation));
    // (the line the solve reaches along: to the target; a target at the hip itself has none, so the chain folds back
    // along its line as posed)
    let to = sub3(target, hip);
    let d = len3(to);
    let u = if d > 1e-6 * (l1 + l2) { unit(to) } else { None }
        .or_else(|| unit(sub3(end0, hip)))
        .or_else(|| unit(sub3(knee0, hip)))?;
    // (what the two segments reach: from the difference of their lengths to their sum, a hair inside both ends so the
    // knee's angle is defined; bounds that cross (a segment next to nothing beside the other) solve nothing)
    let eps = 1e-4 * (l1 + l2);
    let (lo, hi) = ((l1 - l2).abs() + eps, l1 + l2 - eps);
    if lo >= hi {
        return None;
    }
    let reach = d.max(lo).min(hi);
    // (the side the knee bends to, each hint squared to the reach line before the next is tried: the posed knee off
    // the line from the hip to the posed bone, the game's knee off its own line, then the model's front and up)
    let off_line = |hip: V3, knee: V3, end: V3| {
        let k = sub3(knee, hip);
        match unit(sub3(end, hip)) {
            Some(w) => sub3(k, scaled(w, dot3(k, w))),
            None => [0.0; 3],
        }
    };
    let square = |v: V3| {
        let s = sub3(v, scaled(u, dot3(v, u)));
        (len3(s) > 1e-4 * l1).then(|| scaled(s, 1.0 / len3(s)))
    };
    let (_, game_hip) = world_of(parents, thigh, game)?;
    let (_, game_knee) = world_of(parents, shin, game)?;
    let side = square(off_line(hip, knee0, end0))
        .or_else(|| square(off_line(game_hip, game_knee, target)))
        .or_else(|| BEND_FALLBACK.iter().find_map(|&v| square(v)))?;
    let along = (l1 * l1 - l2 * l2 + reach * reach) / (2.0 * reach);
    let up = (l1 * l1 - along * along).max(0.0).sqrt();
    let knee = add3(hip, add3(scaled(u, along), scaled(side, up)));
    // (both segments aim at the one point the chain reaches: the target, or the nearest along the line to it)
    let end = add3(hip, scaled(u, reach));
    let wt = mul(&between(mv(&wt0, ls.translation), sub3(knee, hip)), &wt0);
    let ws0 = mul(&wt, &ls.rotation());
    let ws = mul(&between(mv(&ws0, lb.translation), sub3(end, knee)), &ws0);
    let wb = match turn {
        Some(t) => mul(&game_turn, &t),
        None => game_turn,
    };
    Some([
        (thigh, mul(&transpose(&parent_turn), &wt)),
        (shin, mul(&transpose(&wt), &ws)),
        (bone, mul(&transpose(&ws), &wb)),
    ])
}

/// The planted bones of a skeleton's pose, after its posed bones were written ([`site_pose`]), in [`plant_order`]: each
/// chain's three local turns written, noted in `memo` as the site's own writes (what the game left there kept as
/// found). The bones it turned this frame.
fn plant(bones: &[Applied], parents: &[Option<u16>], local: u64, memo: &mut Vec<Memo>) -> Vec<u16> {
    // (the bones whose record this frame is the site's: the posed ones, then each chain as it is solved)
    let mut ours: Vec<u16> = bones.iter().map(|x| x.index).collect();
    let mut turned = Vec::new();
    for (k, ..) in plant_order(bones, parents) {
        let b = &bones[k];
        // (the bone's own turn, for `add`: on top of the game's turn of it in the model)
        let turn = match b.mode {
            PoseMode::Add => b.rows.map(|r| transpose(&r)),
            PoseMode::Set => None,
        };
        let solved = {
            let found: &[Memo] = memo;
            let mut game = |i: u16| game_record(local, found, i).map(|r| Local::read(&r));
            let mut posed = |i: u16| {
                // (a bone the site wrote this frame reads as written; any other as the game left it)
                let rec = if ours.contains(&i) { read_local(local, i) } else { game_record(local, found, i) };
                rec.map(|r| Local::read(&r))
            };
            solve_plant(parents, b.index, turn, &mut posed, &mut game)
        };
        let Some(solved) = solved else { continue };
        for (i, r) in solved {
            let (Some(base), Some(game_rec)) = (
                if ours.contains(&i) { read_local(local, i) } else { game_record(local, memo, i) },
                game_record(local, memo, i),
            ) else {
                continue;
            };
            let mut l = Local::read(&base);
            l.rows = transpose(&r);
            let mut written = base;
            l.write(&mut written, true, false);
            if !write_local(local, i, &written) {
                continue;
            }
            let m = Memo { index: i, written, found: game_rec };
            match memo.iter().position(|x| x.index == i) {
                Some(k) => memo[k] = m,
                None => memo.push(m),
            }
            if !ours.contains(&i) {
                ours.push(i);
            }
            turned.push(i);
        }
    }
    turned
}

/// The work of the site `actors.pose` and its four siblings, one at the entry of each skeleton step method (`hos_actor_pose`, the inline C's call): the posed bones of the skeleton's actor
/// written in its local transforms, before the skeleton makes its world matrices from them, on the thread making them.
pub fn site_pose(table: &PoseTable, skeleton: u64) {
    let Some(key) = ptr(skeleton, layout::SKELETON_WORLD) else { return };
    let Ok(i) = table.e.binary_search_by_key(&key, |e| e.key) else { return };
    let e = &table.e[i];
    e.shared.skeleton.store(skeleton, Ordering::Release);
    let (Some(count), Some(local)) = (bone_count(skeleton), ptr(skeleton, layout::SKELETON_LOCAL)) else { return };
    let mut memo = e.shared.memo();
    // (a planted bone's chain: its parent and grandparent are the site's to write too)
    let parents = if e.bones.iter().any(|b| b.plant) { read_parents(skeleton, count) } else { None };
    let chains: Vec<u16> = parents
        .as_deref()
        .map(|p| plant_order(&e.bones, p).into_iter().flat_map(|(_, _, t, s)| [t, s]).collect())
        .unwrap_or_default();
    // (a bone no longer posed: put back as found, while the game has not written it since)
    memo.retain(|m| {
        if e.bones.iter().any(|b| b.index == m.index) || chains.contains(&m.index) {
            return true;
        }
        if m.index < count && read_local(local, m.index) == Some(m.written) {
            let _ = write_local(local, m.index, &m.found);
        }
        false
    });
    for b in &e.bones {
        if b.index >= count {
            continue;
        }
        let Some(now) = read_local(local, b.index) else { continue };
        let at = memo.iter().position(|m| m.index == b.index);
        // (the game did not write it since the last frame's pose: start from what it held then)
        let found = match at {
            Some(k) if memo[k].written == now => memo[k].found,
            _ => now,
        };
        let written = b.direct().apply(&found);
        if !write_local(local, b.index, &written) {
            continue;
        }
        let m = Memo { index: b.index, written, found };
        match at {
            Some(k) => memo[k] = m,
            None => memo.push(m),
        }
    }
    // (no planted bone: nothing to solve, and the clean-up above left only the posed bones in the memo)
    let Some(parents) = parents.as_deref() else { return };
    let turned = plant(&e.bones, parents, local, &mut memo);
    // (a chain bone its plant did not turn this frame (the solve failed): put back as the game left it, not left as an
    // earlier frame's solve)
    memo.retain(|m| {
        if e.bones.iter().any(|b| b.index == m.index) || turned.contains(&m.index) {
            return true;
        }
        if m.index < count && read_local(local, m.index) == Some(m.written) {
            let _ = write_local(local, m.index, &m.found);
        }
        false
    });
}

// ---- the main thread's side ----

/// One actor posed, held or read.
struct Posed {
    actor: u64,
    components: u64,
    held: bool,
    pose: Vec<BonePose>,
    /// Read until this frame.
    read_until: u64,
    shared: Arc<Shared>,
    /// The skeleton the names were read from, and the names.
    names: Option<(u64, Vec<String>)>,
    told_unknown: bool,
}

impl Posed {
    fn new(actor: u64, components: u64) -> Self {
        Self {
            actor,
            components,
            held: false,
            pose: Vec::new(),
            read_until: 0,
            shared: Arc::new(Shared::default()),
            names: None,
            told_unknown: false,
        }
    }

    /// Bones the site wrote and has not put back yet: the entry stays until it has (however many frames the
    /// skeleton skips, held or not drawn).
    fn restoring(&self) -> bool {
        !self.shared.memo().is_empty()
    }

    fn idle(&self, frame: u64) -> bool {
        !self.held && self.pose.is_empty() && !self.restoring() && self.read_until < frame
    }
}

/// The main thread's own: every posed, held or read actor.
pub(crate) struct Poser {
    posed: Vec<Posed>,
    /// The skeleton last found for an actor no longer posed, held or read (at most [`ACTORS`]): a new entry of it
    /// starts from it, so a read after a while finds it at once.
    known: Vec<(u64, u64)>,
    frame: u64,
    poses: Option<PoseTable>,
    holds: Option<HoldTable>,
}

/// An actor's model's skeleton key: its world matrices' pointer.
fn model_key(actor: u64) -> Option<u64> {
    let components = ptr(actor, actor_layout::COMPONENTS)?;
    let model = ptr(ptr(components, layout::COMPONENTS_MODEL)?, layout::MODEL_OBJECT)?;
    ptr(model, layout::MODEL_WORLD)
}

/// A bone's name: a pointer to its length (u16) and its bytes; `None` when it is not 1 to 63 printable bytes.
fn bone_name(record: u64) -> Option<String> {
    let at = ptr(record, layout::BONE_NAME).or_else(|| mem::read_ptr(record, layout::BONE_NAME.offset()))?;
    let len = usize::from(mem::read::<u16>(at, 0)?);
    let mut b = [0u8; NAME_MAX];
    if (1..NAME_MAX).contains(&len) && mem::read_bytes(at, 2, &mut b[..len]) {
        let s = String::from_utf8_lossy(&b[..len]).into_owned();
        if name_ok(&s) {
            return Some(s);
        }
    }
    // (or a plain NUL-ended text)
    if !mem::read_bytes(at, 0, &mut b) {
        return None;
    }
    let n = b.iter().position(|&c| c == 0)?;
    let s = String::from_utf8_lossy(&b[..n]).into_owned();
    name_ok(&s).then_some(s)
}

/// The bones' names of a skeleton, in its order ("" for one unreadable).
fn read_names(skeleton: u64) -> Option<Vec<String>> {
    let count = bone_count(skeleton)?;
    let bones = ptr(ptr(skeleton, layout::SKELETON_RESOURCE)?, layout::RESOURCE_BONES)?;
    Some((0..count).map(|i| bone_name(bones + u64::from(i) * layout::BONE_SIZE).unwrap_or_default()).collect())
}

/// Every bone of a skeleton, its local transform as it is now.
fn read_bones(skeleton: u64, names: &[String]) -> Option<Vec<BoneState>> {
    let count = bone_count(skeleton)?;
    let records = ptr(ptr(skeleton, layout::SKELETON_RESOURCE)?, layout::RESOURCE_BONES)?;
    let local = ptr(skeleton, layout::SKELETON_LOCAL)?;
    let mut out = Vec::with_capacity(usize::from(count));
    for i in 0..count {
        let l = Local::read(&read_local(local, i)?);
        let parent = layout::BONE_PARENT
            .read(records + u64::from(i) * layout::BONE_SIZE)
            .filter(|&p| p != layout::NO_PARENT && p < count);
        out.push(BoneState {
            name: names.get(usize::from(i)).cloned().unwrap_or_default(),
            index: i,
            parent,
            rotation: l.rotation(),
            translation: l.translation,
            scale: l.scale,
        });
    }
    Some(out)
}

impl Poser {
    pub(crate) const fn new() -> Self {
        Self { posed: Vec::new(), known: Vec::new(), frame: 0, poses: None, holds: None }
    }

    /// The actor's entry, made when there is room and it is a GameActor.
    fn entry(&mut self, actor: u64) -> Option<&mut Posed> {
        if let Some(i) = self.posed.iter().position(|p| p.actor == actor) {
            return Some(&mut self.posed[i]);
        }
        if self.posed.len() >= ACTORS || !is_game_actor(actor) {
            return None;
        }
        let components = ptr(actor, actor_layout::COMPONENTS)?;
        let p = Posed::new(actor, components);
        if let Some(&(_, skeleton)) = self.known.iter().find(|k| k.0 == actor) {
            p.shared.skeleton.store(skeleton, Ordering::Relaxed);
        }
        self.posed.push(p);
        self.posed.last_mut()
    }

    pub(crate) fn pose_bone(&mut self, actor: u64, pose: &BonePose) -> bool {
        if !features().pose {
            return false;
        }
        let Some(p) = self.entry(actor) else { return false };
        match p.pose.iter().position(|b| b.bone == pose.bone) {
            Some(i) => p.pose[i] = pose.clone(),
            None if p.pose.len() < BONES => p.pose.push(pose.clone()),
            None => return false,
        }
        p.told_unknown = false;
        true
    }

    pub(crate) fn set_pose(&mut self, actor: u64, pose: &[BonePose]) -> bool {
        if !features().pose || pose.len() > BONES {
            return false;
        }
        let Some(p) = self.entry(actor) else { return false };
        p.pose.clear();
        for b in pose {
            match p.pose.iter().position(|x| x.bone == b.bone) {
                Some(i) => p.pose[i] = b.clone(),
                None => p.pose.push(b.clone()),
            }
        }
        p.told_unknown = false;
        true
    }

    pub(crate) fn clear_pose(&mut self, actor: u64) {
        if let Some(p) = self.posed.iter_mut().find(|p| p.actor == actor) {
            p.pose.clear();
        }
    }

    pub(crate) fn hold(&mut self, actor: u64, held: bool) -> bool {
        if !features().hold {
            return false;
        }
        if !held {
            if let Some(p) = self.posed.iter_mut().find(|p| p.actor == actor) {
                p.held = false;
            }
            return true;
        }
        let Some(p) = self.entry(actor) else { return false };
        p.held = true;
        true
    }

    pub(crate) fn bones(&mut self, actor: u64) -> Option<Vec<BoneState>> {
        if !features().pose {
            return None;
        }
        let frame = self.frame;
        let p = self.entry(actor)?;
        p.read_until = frame + READ_FRAMES;
        let skeleton = p.shared.skeleton.load(Ordering::Acquire);
        if skeleton == 0 || model_key(p.actor) != ptr(skeleton, layout::SKELETON_WORLD) {
            return None; // (not seen yet: its next frame finds it)
        }
        if p.names.as_ref().is_none_or(|(s, _)| *s != skeleton) {
            p.names = read_names(skeleton).map(|n| (skeleton, n));
        }
        let names = p.names.as_ref().map_or(&[][..], |(_, n)| n.as_slice());
        read_bones(skeleton, names)
    }

    pub(crate) fn forget(&mut self, actor: u64) {
        self.posed.retain(|p| p.actor != actor);
        self.known.retain(|k| k.0 != actor);
    }

    /// The pose's bones resolved by the names read from the skeleton found (a name not found is left out, said once).
    fn resolve(p: &mut Posed) -> Vec<Applied> {
        let skeleton = p.shared.skeleton.load(Ordering::Acquire);
        if skeleton != 0 && p.names.as_ref().is_none_or(|(s, _)| *s != skeleton) {
            p.names = read_names(skeleton).map(|n| (skeleton, n));
        }
        let mut out = Vec::new();
        let mut unknown = Vec::new();
        for b in &p.pose {
            let index = match &b.bone {
                BoneRef::Index(i) => Some(*i),
                BoneRef::Name(n) => p
                    .names
                    .as_ref()
                    .and_then(|(_, names)| names.iter().position(|x| x == n))
                    .and_then(|i| u16::try_from(i).ok()),
            };
            match index {
                Some(i) => {
                    out.retain(|a: &Applied| a.index != i);
                    out.push(Applied::new(i, b));
                }
                None if p.names.is_some() => {
                    if let BoneRef::Name(n) = &b.bone {
                        unknown.push(n.clone());
                    }
                }
                None => {}
            }
        }
        if !unknown.is_empty() && !p.told_unknown {
            p.told_unknown = true;
            host_sys::log::info(&format!("pose: the actor's model has no bone named {}: left out", unknown.join(", ")));
        }
        out
    }

    /// Once a frame: see [`frame`]. `publish` puts a table up (`None`: takes it back) and says whether it did.
    pub(crate) fn frame(
        &mut self,
        poses_out: &mut dyn FnMut(Option<Box<PoseTable>>) -> bool,
        holds_out: &mut dyn FnMut(Option<Box<HoldTable>>) -> bool,
    ) {
        self.frame += 1;
        let frame = self.frame;
        // (an actor gone, or another actor in its memory: nothing of it is written again; one idle is let go, its
        // skeleton kept)
        let known = &mut self.known;
        self.posed.retain(|p| {
            let live = is_game_actor(p.actor) && ptr(p.actor, actor_layout::COMPONENTS) == Some(p.components);
            let skeleton = p.shared.skeleton.load(Ordering::Acquire);
            if live && p.idle(frame) && skeleton != 0 {
                known.retain(|k| k.0 != p.actor);
                if known.len() >= ACTORS {
                    known.remove(0);
                }
                known.push((p.actor, skeleton));
            }
            live && !p.idle(frame)
        });
        let mut poses = PoseTable::default();
        let mut holds = HoldTable::default();
        for p in &mut self.posed {
            if p.held {
                holds.actors.push(p.actor);
            }
            if p.pose.is_empty() && p.read_until < frame && !p.restoring() {
                continue;
            }
            let Some(key) = model_key(p.actor) else { continue };
            let bones = Self::resolve(p);
            poses.e.push(PoseEntry { key, actor: p.actor, shared: Arc::clone(&p.shared), bones });
        }
        poses.e.sort_by_key(|e| e.key);
        poses.e.dedup_by_key(|e| e.key);
        holds.actors.sort_unstable();
        Self::publish(&mut self.poses, poses, poses_out, |t| t.e.is_empty());
        Self::publish(&mut self.holds, holds, holds_out, |t| t.actors.is_empty());
    }

    /// The table published when it differs from the one up, taken back when empty.
    fn publish<T: PartialEq + Clone>(
        up: &mut Option<T>,
        next: T,
        out: &mut dyn FnMut(Option<Box<T>>) -> bool,
        empty: impl Fn(&T) -> bool,
    ) {
        if empty(&next) {
            if up.is_some() && out(None) {
                *up = None;
            }
            return;
        }
        if up.as_ref() == Some(&next) {
            return;
        }
        if out(Some(Box::new(next.clone()))) {
            *up = Some(next);
        }
    }

    fn held(&self, actor: u64) -> bool {
        self.posed.iter().any(|p| p.actor == actor && p.held)
    }
}

static POSER: MainCell<Poser> = MainCell::new(Poser::new());

/// Why posing that bone of the actor (or holding it, `bone` `None`) is past a limit now, `None` when it is not: every
/// actor posed, held or read together has [`ACTORS`] entries, and an actor [`BONES`] posed bones.
#[must_use]
pub fn limit(main: &MainThread, actor: u64, bone: Option<&BoneRef>) -> Option<String> {
    let p = POSER.borrow(main);
    match p.posed.iter().find(|x| x.actor == actor) {
        Some(x) => bone
            .filter(|b| x.pose.len() >= BONES && !x.pose.iter().any(|y| &y.bone == *b))
            .map(|_| format!("an actor has at most {BONES} bones posed (clearPose first)")),
        None => (p.posed.len() >= ACTORS)
            .then(|| format!("the mods together pose, hold or read {ACTORS} actors, the most there may be")),
    }
}

/// Poses one of the actor's bones from its next frame on, until [`clear_pose`] (`game_pose_bone`): in place of that
/// bone's pose before, the others' kept. False when this build cannot, the actor is no GameActor, too many actors are
/// posed, or the actor has [`BONES`] bones posed already.
pub fn pose_bone(main: &MainThread, actor: u64, pose: &BonePose) -> bool {
    POSER.borrow(main).pose_bone(actor, pose)
}

/// The actor's whole pose from its next frame on, in place of every bone posed before, published in one table so no
/// frame has half of it (`game_pose_set`). False as [`pose_bone`]'s, or past [`BONES`] bones.
pub fn set_pose(main: &MainThread, actor: u64, pose: &[BonePose]) -> bool {
    POSER.borrow(main).set_pose(actor, pose)
}

/// The actor's pose cleared: its bones put back as the game had them (`game_pose_clear`).
pub fn clear_pose(main: &MainThread, actor: u64) {
    POSER.borrow(main).clear_pose(actor);
}

/// The actor held still from its next frame (its update skipped; it keeps its last pose), or let go
/// (`game_pose_hold`). False when this build cannot, or too many actors are posed or held.
pub fn hold(main: &MainThread, actor: u64, held: bool) -> bool {
    POSER.borrow(main).hold(actor, held)
}

/// Whether the actor is held.
#[must_use]
pub fn held(main: &MainThread, actor: u64) -> bool {
    POSER.borrow(main).held(actor)
}

/// The actor's bones and their local transforms now (`game_pose_bones`), `None` until its skeleton was found: the
/// call watches the actor for [`READ_FRAMES`] frames, so its next frame finds it.
pub fn bones(main: &MainThread, actor: u64) -> Option<Vec<BoneState>> {
    POSER.borrow(main).bones(actor)
}

/// The actor is gone: nothing of it is posed, held or read again (`game_pose_forget`).
pub fn forget(main: &MainThread, actor: u64) {
    POSER.borrow(main).forget(actor);
}

/// Once a frame after the mods' update (`game_pose_frame`): the poses and holds published for the game's threads,
/// each table only when it changed, taken back when empty. One load with nothing posed, held or read.
pub fn frame(main: &MainThread) {
    let mut p = POSER.borrow(main);
    if p.posed.is_empty() && p.poses.is_none() && p.holds.is_none() {
        return;
    }
    p.frame(&mut |t| publish_rule(POSES, t), &mut |t| publish_rule(HOLDS, t));
}

/// Nothing posed or held, for a fake game's new world (the feature `fake`).
#[cfg(feature = "fake")]
pub fn fake_reset(main: &MainThread) {
    *POSER.borrow(main) = Poser::new();
}

/// The site `actors.hold` as a fake game reaches it (the feature `fake`): whether the actor skips its update.
#[cfg(feature = "fake")]
pub fn fake_hold(actor: u64) -> bool {
    let Some(id) = game_sites::TableId::by_name(HOLDS) else { return false };
    game_sites::rules::with_published::<HoldTable, _>(id, |t| t.is_some_and(|t| site_hold(t, actor)))
}

/// The site `actors.pose` as a fake game reaches it (the feature `fake`), for a skeleton about to make its matrices.
#[cfg(feature = "fake")]
pub fn fake_pose(skeleton: u64) {
    let Some(id) = game_sites::TableId::by_name(POSES) else { return };
    game_sites::rules::with_published::<PoseTable, _>(id, |t| {
        if let Some(t) = t {
            site_pose(t, skeleton);
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::actors::rotation_from_angles;

    fn record(flags: u32, rows: [f32; 9], t: [f32; 3], s: [f32; 3]) -> [u8; layout::LOCAL_SIZE] {
        let mut b = [0u8; layout::LOCAL_SIZE];
        let l = Local { flags, scale: s, rows, translation: t };
        l.write(&mut b, true, true);
        b[..4].copy_from_slice(&flags.to_le_bytes());
        b
    }

    fn close(a: &[f32], b: &[f32]) -> bool {
        a.iter().zip(b).all(|(x, y)| (x - y).abs() < 1e-5)
    }

    #[test]
    fn identity_flags_read_as_no_rotation_and_a_scale_of_one() {
        let b = record(layout::FLAGS_IDENTITY | layout::FLAGS_SCALE_ONE, [9.0; 9], [9.0; 3], [9.0; 3]);
        let l = Local::read(&b);
        assert_eq!((l.rows, l.translation, l.scale), (IDENTITY, [0.0; 3], [1.0; 3]));
    }

    #[test]
    fn an_added_turn_is_in_the_bones_own_axes_and_clears_the_identity_flags() {
        let base = record(layout::FLAGS_IDENTITY | layout::FLAGS_SCALE_ONE | 1 << 23, IDENTITY, [0.0; 3], [1.0; 3]);
        let r = rotation_from_angles(90.0, 0.0, 0.0);
        let p = BonePose {
            bone: BoneRef::Index(1),
            mode: PoseMode::Add,
            rotation: Some(r),
            translation: Some([0.0, 0.5, 0.0]),
            scale: None,
            plant: false,
        };
        let out = Local::read(&Applied::new(1, &p).apply(&base));
        assert_eq!(out.flags & layout::FLAGS_IDENTITY, 0, "the rows are read");
        assert_eq!(out.flags & layout::FLAGS_SCALE_ONE, layout::FLAGS_SCALE_ONE, "the scale untouched");
        assert_eq!(out.flags & 1 << 23, 1 << 23, "the other flags kept");
        assert!(close(&out.rotation(), &r), "{:?}", out.rotation());
        assert!(close(&out.translation, &[0.0, 0.5, 0.0]));
        // (twice: turned by 180, the rows are R^T R^T L)
        let twice = Local::read(&Applied::new(1, &p).apply(&record(out.flags, out.rows, [0.0; 3], [1.0; 3])));
        assert!(close(&twice.rotation(), &rotation_from_angles(180.0, 0.0, 0.0)));
    }

    #[test]
    fn a_set_replaces_only_what_it_gives() {
        let rows = transpose(&rotation_from_angles(30.0, 10.0, 0.0));
        let base = record(0, rows, [1.0, 2.0, 3.0], [2.0, 2.0, 2.0]);
        let p = BonePose {
            bone: BoneRef::Index(0),
            mode: PoseMode::Set,
            rotation: None,
            translation: None,
            scale: Some([0.5, 1.0, 1.0]),
            plant: false,
        };
        let out = Local::read(&Applied::new(0, &p).apply(&base));
        assert!(close(&out.rows, &rows) && close(&out.translation, &[1.0, 2.0, 3.0]));
        assert_eq!(out.scale, [0.5, 1.0, 1.0]);
        let add = BonePose { mode: PoseMode::Add, ..p };
        assert_eq!(Local::read(&Applied::new(0, &add).apply(&base)).scale, [1.0, 2.0, 2.0]);
    }

    use crate::actors::testing::{MISC, actor, components, put_actor, world};
    use host_sys::fake;

    /// The `k`-th actor's model and skeleton (bones Root, Spine, Head), as layout::pose has them: its skeleton.
    fn put_skeleton(k: u64) -> u64 {
        let b = MISC + 0x4_0000 + k * 0x1000;
        let (part, model, world, local) = (b, b + 0x100, b + 0x500, b + 0x600);
        let (resource, records, skeleton, names) = (b + 0x780, b + 0x800, b + 0x940, b + 0xa00);
        fake::write_u64(components(k) + layout::COMPONENTS_MODEL.offset(), part);
        fake::write_u64(part + layout::MODEL_OBJECT.offset(), model);
        fake::write_u64(model + layout::MODEL_WORLD.offset(), world);
        fake::write_u64(skeleton + layout::SKELETON_RESOURCE.offset(), resource);
        fake::write_u64(skeleton + layout::SKELETON_LOCAL.offset(), local);
        fake::write_u64(skeleton + layout::SKELETON_WORLD.offset(), world);
        fake::write_u64(resource + layout::RESOURCE_BONES.offset(), records);
        fake::write(resource + layout::RESOURCE_COUNT.offset(), &3u16.to_le_bytes());
        for (i, (name, parent)) in [("Root", layout::NO_PARENT), ("Spine", 0), ("Head", 1)].iter().enumerate() {
            let i = i as u64;
            let text = names + 0x20 * i;
            fake::write(text, &(name.len() as u16).to_le_bytes());
            fake::write(text + 2, name.as_bytes());
            fake::write_u64(records + layout::BONE_SIZE * i + layout::BONE_NAME.offset(), text);
            fake::write(records + layout::BONE_SIZE * i + layout::BONE_PARENT.offset(), &parent.to_le_bytes());
            let flags = layout::FLAGS_IDENTITY | layout::FLAGS_SCALE_ONE;
            fake::write(local + layout::LOCAL_SIZE as u64 * i, &flags.to_le_bytes());
        }
        skeleton
    }

    fn pose_world() -> u64 {
        world();
        fake::set_build("test", layout::BUILD);
        put_actor(0, 100);
        put_skeleton(0)
    }

    fn local_of(skeleton: u64, i: u16) -> Local {
        Local::read(&read_local(ptr(skeleton, layout::SKELETON_LOCAL).unwrap(), i).unwrap())
    }

    /// A frame: the tables the poser publishes, then the actor's update (the hold site, then the pose site unless
    /// held). Whether it was held.
    fn frame_of(p: &mut Poser, skeleton: u64) -> bool {
        let mut poses = None;
        let mut holds = None;
        p.frame(
            &mut |t| {
                poses = Some(t);
                true
            },
            &mut |t| {
                holds = Some(t);
                true
            },
        );
        let held = p.holds.as_ref().is_some_and(|t| site_hold(t, actor(0)));
        if !held && let Some(t) = &p.poses {
            site_pose(t, skeleton);
        }
        held
    }

    #[test]
    fn a_bone_posed_by_name_is_written_each_frame_and_put_back_when_cleared() {
        let skeleton = pose_world();
        let mut p = Poser::new();
        let turn = rotation_from_angles(0.0, 0.0, 40.0);
        let pose = BonePose {
            bone: BoneRef::Name("Head".into()),
            mode: PoseMode::Add,
            rotation: Some(turn),
            translation: None,
            scale: None,
            plant: false,
        };
        assert!(p.pose_bone(actor(0), &pose));
        // (the first frame finds the skeleton; the next resolves the name and writes the bone)
        frame_of(&mut p, skeleton);
        frame_of(&mut p, skeleton);
        assert!(close(&local_of(skeleton, 2).rotation(), &turn), "{:?}", local_of(skeleton, 2));
        assert_eq!(local_of(skeleton, 1).rows, IDENTITY, "only that bone");
        // (no animation writes it again: an added turn does not add up)
        for _ in 0..3 {
            frame_of(&mut p, skeleton);
        }
        assert!(close(&local_of(skeleton, 2).rotation(), &turn));
        let names: Vec<String> = p.bones(actor(0)).unwrap().into_iter().map(|b| b.name).collect();
        assert_eq!(names, ["Root", "Spine", "Head"]);
        assert_eq!(p.bones(actor(0)).unwrap()[2].parent, Some(1));
        p.clear_pose(actor(0));
        frame_of(&mut p, skeleton);
        assert_eq!(local_of(skeleton, 2).rows, IDENTITY, "put back as found");
        assert_eq!(local_of(skeleton, 2).flags & layout::FLAGS_IDENTITY, layout::FLAGS_IDENTITY);
        // (let go once idle, its skeleton kept: a read later finds it at once)
        for _ in 0..=READ_FRAMES {
            frame_of(&mut p, skeleton);
        }
        assert!(p.posed.is_empty() && p.poses.is_none(), "nothing posed or read: no table");
        assert_eq!(p.bones(actor(0)).map(|b| b.len()), Some(3));
    }

    #[test]
    fn a_pose_cleared_while_held_is_put_back_once_let_go() {
        let skeleton = pose_world();
        let mut p = Poser::new();
        let pose = BonePose {
            bone: BoneRef::Index(2),
            mode: PoseMode::Add,
            rotation: Some(rotation_from_angles(0.0, 0.0, 40.0)),
            translation: None,
            scale: None,
            plant: false,
        };
        assert!(p.pose_bone(actor(0), &pose));
        frame_of(&mut p, skeleton);
        assert_ne!(local_of(skeleton, 2).rows, IDENTITY);
        assert!(p.hold(actor(0), true));
        p.clear_pose(actor(0));
        for _ in 0..30 {
            fake::write_u32(actor(0) + layout::FRAME_FLAGS.offset(), 0);
            assert!(frame_of(&mut p, skeleton), "held: no step");
        }
        assert!(p.hold(actor(0), false));
        fake::write_u32(actor(0) + layout::FRAME_FLAGS.offset(), 0);
        frame_of(&mut p, skeleton);
        assert_eq!(local_of(skeleton, 2).rows, IDENTITY, "put back at its first step");
    }

    #[test]
    fn a_whole_pose_is_taken_in_one_frame_in_place_of_the_last() {
        let skeleton = pose_world();
        let mut p = Poser::new();
        let turn = |i: u16, deg: f64| BonePose {
            bone: BoneRef::Index(i),
            mode: PoseMode::Set,
            rotation: Some(rotation_from_angles(deg, 0.0, 0.0)),
            translation: None,
            scale: None,
            plant: false,
        };
        assert!(p.pose_bone(actor(0), &turn(0, 10.0)));
        frame_of(&mut p, skeleton);
        assert!(p.set_pose(actor(0), &[turn(1, 20.0), turn(2, 30.0), turn(2, 40.0)]));
        frame_of(&mut p, skeleton);
        assert_eq!(local_of(skeleton, 0).rows, IDENTITY, "the bone before put back");
        assert!(close(&local_of(skeleton, 1).rotation(), &rotation_from_angles(20.0, 0.0, 0.0)), "both in one frame");
        assert!(close(&local_of(skeleton, 2).rotation(), &rotation_from_angles(40.0, 0.0, 0.0)), "the last entry");
        assert!(p.set_pose(actor(0), &[]));
        frame_of(&mut p, skeleton);
        assert_eq!(local_of(skeleton, 2).rows, IDENTITY, "an empty pose clears");
        assert_eq!(link_bone("head"), Some("Head"));
        assert_eq!(link_alias("Weapon_R"), Some("weapon"));
    }

    #[test]
    fn a_planted_bone_stays_where_the_game_put_it_with_its_chain_bent_the_poses_way() {
        // (a leg: Root the hip 1 up, Spine the knee 0.5 below it, Head the foot 0.5 below that: on the ground)
        let skeleton = pose_world();
        let local = ptr(skeleton, layout::SKELETON_LOCAL).unwrap();
        let flags = layout::FLAGS_SCALE_ONE;
        for (i, t) in [[0.0, 1.0, 0.0], [0.0, -0.5, 0.0], [0.0, -0.5, 0.0]].into_iter().enumerate() {
            fake::write(local + (layout::LOCAL_SIZE * i) as u64, &record(flags, IDENTITY, t, [1.0; 3]));
        }
        // (the foot turned by the game, so a solve that loses its turn shows)
        let foot_game = rotation_from_angles(30.0, 0.0, 0.0);
        let game_records: Vec<[u8; layout::LOCAL_SIZE]> =
            [(IDENTITY, [0.0, 1.0, 0.0]), (IDENTITY, [0.0, -0.5, 0.0]), (transpose(&foot_game), [0.0, -0.5, 0.0])]
                .into_iter()
                .map(|(rows, t)| record(flags, rows, t, [1.0; 3]))
                .collect();
        let put_game = || {
            for (i, r) in game_records.iter().enumerate() {
                fake::write(local + (layout::LOCAL_SIZE * i) as u64, r);
            }
        };
        put_game();
        let parents = [None, Some(0), Some(1)];
        let place = |skeleton: u64| {
            let mut of = |i: u16| Some(local_of(skeleton, i));
            (world_of(&parents, 2, &mut of).unwrap(), world_of(&parents, 1, &mut of).unwrap().1)
        };
        let pose = |i: u16, rotation: Option<[f32; 9]>, translation: Option<[f32; 3]>, plant: bool| BonePose {
            bone: BoneRef::Index(i),
            mode: PoseMode::Add,
            rotation,
            translation,
            scale: None,
            plant,
        };
        let mut p = Poser::new();
        // (the hips 0.2 down, the knee posed a little forward, the foot planted)
        assert!(p.set_pose(
            actor(0),
            &[
                pose(0, None, Some([0.0, -0.2, 0.0]), false),
                pose(1, Some(rotation_from_angles(0.0, 10.0, 0.0)), None, false),
                pose(2, None, None, true),
            ]
        ));
        for _ in 0..3 {
            frame_of(&mut p, skeleton);
        }
        let ((foot_turn, foot), knee) = place(skeleton);
        assert!(close(&foot, &[0.0, 0.0, 0.0]), "the foot where the game put it: {foot:?}");
        assert!(close(&foot_turn, &foot_game), "turned as the game turned it: {foot_turn:?}");
        assert!((len3(sub3(knee, [0.0, 0.8, 0.0])) - 0.5).abs() < 1e-5, "the thigh keeps its length");
        // (the knee's pose swings the shin's end to +z, so the posed knee is off the hip-to-foot line on the -z side:
        // the solve bends it there)
        assert!(knee[2] < -0.1, "the knee bent the pose's way, to -z: {knee:?}");
        // (the game writes the bones again each frame, as an animation does: the same solve, nothing added up)
        put_game();
        frame_of(&mut p, skeleton);
        let ((_, again), knee_again) = place(skeleton);
        assert!(close(&again, &[0.0, 0.0, 0.0]) && close(&knee_again, &knee), "{again:?} {knee_again:?}");
        // (cleared: every bone's record put back as the game left it, the turned foot's too)
        p.clear_pose(actor(0));
        frame_of(&mut p, skeleton);
        for (i, r) in game_records.iter().enumerate() {
            assert_eq!(read_local(local, i as u16).as_ref(), Some(r), "bone {i} put back");
        }
    }

    /// The leg of [`a_planted_bone_stays_where_the_game_put_it_with_its_chain_bent_the_poses_way`], straight, with
    /// `rest` its records each frame; `poses` posed on it for three frames. The foot's place, the knee's, and the
    /// records.
    fn planted_leg(poses: &[BonePose]) -> (V3, V3, Vec<Option<[u8; layout::LOCAL_SIZE]>>) {
        let skeleton = pose_world();
        let local = ptr(skeleton, layout::SKELETON_LOCAL).unwrap();
        let flags = layout::FLAGS_SCALE_ONE;
        for (i, t) in [[0.0, 1.0, 0.0], [0.0, -0.5, 0.0], [0.0, -0.5, 0.0]].into_iter().enumerate() {
            fake::write(local + (layout::LOCAL_SIZE * i) as u64, &record(flags, IDENTITY, t, [1.0; 3]));
        }
        let mut p = Poser::new();
        assert!(p.set_pose(actor(0), poses));
        for _ in 0..3 {
            frame_of(&mut p, skeleton);
        }
        let parents = [None, Some(0), Some(1)];
        let mut of = |i: u16| Some(local_of(skeleton, i));
        let foot = world_of(&parents, 2, &mut of).unwrap().1;
        let knee = world_of(&parents, 1, &mut of).unwrap().1;
        (foot, knee, (0..3).map(|i| read_local(local, i)).collect())
    }

    fn leg_pose(
        i: u16,
        mode: PoseMode,
        rotation: Option<[f32; 9]>,
        translation: Option<[f32; 3]>,
        plant: bool,
    ) -> BonePose {
        BonePose { bone: BoneRef::Index(i), mode, rotation, translation, scale: None, plant }
    }

    #[test]
    fn a_straight_leg_with_the_hips_lowered_bends_its_knee_to_the_models_front() {
        let (foot, knee, _) = planted_leg(&[
            leg_pose(0, PoseMode::Add, None, Some([0.0, -0.2, 0.0]), false),
            leg_pose(2, PoseMode::Add, None, None, true),
        ]);
        assert!(len3(foot) < 1e-4, "the foot stays on the ground: {foot:?}");
        assert!(knee[2] > 0.1, "the knee forward, to +z: {knee:?}");
        assert!((len3(sub3(knee, [0.0, 0.8, 0.0])) - 0.5).abs() < 1e-4, "the thigh keeps its length");
    }

    #[test]
    fn a_target_at_the_hip_folds_the_leg_and_one_out_of_reach_is_reached_toward() {
        // (the hips down onto the foot: equal segments fold back on themselves, the foot at the hip)
        let (foot, knee, _) = planted_leg(&[
            leg_pose(0, PoseMode::Add, None, Some([0.0, -1.0, 0.0]), false),
            leg_pose(2, PoseMode::Add, None, None, true),
        ]);
        assert!(len3(foot) < 1e-3, "the foot at the hip, where the game put it: {foot:?}");
        assert!((len3(knee) - 0.5).abs() < 1e-3, "the knee a thigh away: {knee:?}");
        // (the hips 0.5 up: the foot is 1.5 away and the leg 1 long: straight toward it, its end on the line)
        let (foot, _, _) = planted_leg(&[
            leg_pose(0, PoseMode::Add, None, Some([0.0, 0.5, 0.0]), false),
            leg_pose(2, PoseMode::Add, None, None, true),
        ]);
        assert!(len3(sub3(foot, [0.0, 0.5, 0.0])) < 1e-3, "as near as the leg reaches, below the hip: {foot:?}");
    }

    #[test]
    fn segments_the_api_takes_however_short_never_stop_the_game() {
        // (each segment 0.000002 long: the solve may refuse, but must not panic at the hook's boundary)
        for t in [2e-6, 1e-8, 0.0] {
            let (_, _, records) = planted_leg(&[
                leg_pose(1, PoseMode::Set, None, Some([0.0, -t, 0.0]), false),
                leg_pose(2, PoseMode::Set, None, Some([0.0, -t, 0.0]), true),
            ]);
            assert!(records.iter().all(Option::is_some));
        }
    }

    #[test]
    fn a_planted_bones_set_rotation_is_not_used_even_when_its_chain_cannot_be_solved() {
        // (bone 1 has a parent but no grandparent: no chain; its set rotation is left out all the same)
        let (_, _, records) =
            planted_leg(&[leg_pose(1, PoseMode::Set, Some(rotation_from_angles(45.0, 0.0, 0.0)), None, true)]);
        assert_eq!(Local::read(&records[1].unwrap()).rows, IDENTITY);
    }

    #[test]
    fn a_failed_solve_puts_back_what_the_last_one_turned() {
        let skeleton = pose_world();
        let local = ptr(skeleton, layout::SKELETON_LOCAL).unwrap();
        let flags = layout::FLAGS_SCALE_ONE;
        // (the game writes the hip and foot each frame but leaves the knee: what the site wrote there stays)
        for (i, t) in [[0.0, 1.0, 0.0], [0.0, -0.5, 0.0], [0.0, -0.5, 0.0]].into_iter().enumerate() {
            fake::write(local + (layout::LOCAL_SIZE * i) as u64, &record(flags, IDENTITY, t, [1.0; 3]));
        }
        let knee_game = read_local(local, 1);
        let mut p = Poser::new();
        let hips = || leg_pose(0, PoseMode::Add, None, Some([0.0, -0.2, 0.0]), false);
        assert!(p.set_pose(actor(0), &[hips(), leg_pose(2, PoseMode::Add, None, None, true)]));
        frame_of(&mut p, skeleton);
        assert_ne!(read_local(local, 1), knee_game, "the solve turned the knee");
        // (the foot's segment made of no length: nothing to solve, and the knee is the game's again)
        assert!(p.set_pose(actor(0), &[hips(), leg_pose(2, PoseMode::Set, None, Some([0.0; 3]), true)]));
        frame_of(&mut p, skeleton);
        assert_eq!(read_local(local, 1), knee_game, "the knee put back");
    }

    #[test]
    fn plants_are_solved_from_the_root_and_one_whose_chain_another_turns_is_left_out() {
        // (an arm: 0 shoulder, 1 upper arm, 2 forearm, 3 hand, 4 finger)
        let parents = [None, Some(0), Some(1), Some(2), Some(3)];
        // (two legs from one pelvis: 0 pelvis, 1 2 3 the left hip, knee and foot, 4 5 6 the right's)
        let legs = [None, Some(0), Some(1), Some(2), Some(0), Some(4), Some(5)];
        let planted =
            |i: u16| Applied { index: i, mode: PoseMode::Add, rows: None, translation: None, scale: None, plant: true };
        // (the finger first in the pose: the hand is nearer the root and wins, the finger's chain is the hand's)
        assert_eq!(plant_order(&[planted(4), planted(3)], &parents), vec![(1, 3, 1, 2)]);
        // (the forearm and the finger: the finger's solve would turn the planted forearm, so the forearm alone)
        assert_eq!(plant_order(&[planted(4), planted(2)], &parents), vec![(1, 2, 0, 1)]);
        // (two feet: apart, both solved, in the pose's order at the same depth)
        assert_eq!(plant_order(&[planted(6), planted(3)], &legs), vec![(0, 6, 4, 5), (1, 3, 1, 2)]);
        // (a bone without a grandparent: no chain)
        assert_eq!(plant_order(&[planted(1)], &parents), vec![]);
    }

    #[test]
    fn a_parent_record_naming_no_bone_reads_as_no_skeleton() {
        let skeleton = pose_world();
        assert_eq!(read_parents(skeleton, 3), Some(vec![None, Some(0), Some(1)]));
        let records = ptr(ptr(skeleton, layout::SKELETON_RESOURCE).unwrap(), layout::RESOURCE_BONES).unwrap();
        fake::write(records + layout::BONE_SIZE + layout::BONE_PARENT.offset(), &7u16.to_le_bytes());
        assert_eq!(read_parents(skeleton, 3), None, "a parent out of range");
        fake::write(records + layout::BONE_SIZE + layout::BONE_PARENT.offset(), &1u16.to_le_bytes());
        assert_eq!(read_parents(skeleton, 3), None, "a bone its own parent");
    }

    #[test]
    fn between_turns_half_a_turn_for_opposite_directions() {
        for a in [[0.0, 1.0, 0.0], [1.0, 0.0, 0.0], [0.3, -0.4, 0.866]] {
            let b = scaled(a, -2.0);
            let turned = mv(&between(a, b), a);
            assert!(close(&turned, &scaled(a, -1.0)), "{a:?} turned to {turned:?}");
        }
        assert_eq!(between([0.0, 1.0, 0.0], [0.0, 3.0, 0.0]), IDENTITY);
    }

    #[test]
    fn a_held_actor_skips_its_update_until_let_go() {
        let skeleton = pose_world();
        let mut p = Poser::new();
        assert!(p.hold(actor(0), true));
        assert!(frame_of(&mut p, skeleton));
        assert_eq!(layout::FRAME_FLAGS.read(actor(0)).unwrap() & layout::FRAME_SKIP, layout::FRAME_SKIP);
        assert!(p.hold(actor(0), false));
        fake::write_u32(actor(0) + layout::FRAME_FLAGS.offset(), 0);
        assert!(!frame_of(&mut p, skeleton));
        assert!(p.holds.is_none(), "nothing held: the table taken back");
    }

    #[test]
    fn another_build_poses_nothing() {
        let _ = pose_world();
        fake::set_build("test", "another build");
        let mut p = Poser::new();
        assert!(!p.hold(actor(0), true) && p.bones(actor(0)).is_none());
    }

    #[test]
    fn bone_names_are_checked() {
        assert!(name_ok("Head") && name_ok("Weapon_R") && !name_ok("") && !name_ok("a b") && !name_ok(&"x".repeat(64)));
    }

    #[test]
    fn a_table_is_published_only_when_it_changes() {
        let mut up = None;
        let mut sent = 0;
        let t = HoldTable { actors: vec![8] };
        for _ in 0..3 {
            Poser::publish(
                &mut up,
                t.clone(),
                &mut |_| {
                    sent += 1;
                    true
                },
                |t: &HoldTable| t.actors.is_empty(),
            );
        }
        assert_eq!(sent, 1);
        Poser::publish(
            &mut up,
            HoldTable::default(),
            &mut |t| {
                assert!(t.is_none());
                sent += 1;
                true
            },
            |t: &HoldTable| t.actors.is_empty(),
        );
        assert_eq!((sent, up), (2, None));
    }
}
