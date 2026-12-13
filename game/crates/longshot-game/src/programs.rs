//! The mods' program hooks the renderer applies (`game.h`'s `game_program_hooks`), as the API's `gfx.programs`
//! publishes them, and what the renderer reports back of the watched programs once a present
//! (`game_programs_seen`). The list is published whole; the renderer keeps the pointer until it sees a new
//! generation, so a list stays valid until the generation has changed twice (the one before is kept alongside).

use core::ffi::c_char;
use std::collections::BTreeMap;
use std::ffi::CString;
use std::sync::{Arc, Mutex, OnceLock, PoisonError};

use api::services::host::{PipelineMatch, ProgramHook, ProgramHookKind, ProgramSink};

use crate::sysmods::world_program;

/// A hook's kind (`GameProgramHook.kind`): its program's draws watched (`game_programs_seen`).
pub const GAME_HOOK_WATCH: u32 = 1;
/// The depth bias of the draws of a program, or of a shape of targets.
pub const GAME_HOOK_PIPELINE: u32 = 2;
/// A curve put in place of the one the fragment programs it finds write.
pub const GAME_HOOK_CURVE: u32 = 3;
/// A word of a program's uniform buffer scaled as it is uploaded.
pub const GAME_HOOK_CONSTANT: u32 = 4;
/// A program's first colour target blended with its own last result.
pub const GAME_HOOK_HISTORY: u32 = 5;
/// Which program is the world's lighting composite (`system/scene`'s), by which the renderer's ray tracing knows the
/// opaque world is lit.
pub const GAME_HOOK_WORLD: u32 = 6;
/// The signed scene producer's vertex stage key and the pipeline binding of its vertex uniform (buffer).
pub const GAME_HOOK_SIGNED_SCENE_VERTEX: u32 = 7;
/// The signed scene producer's fragment stage key.
pub const GAME_HOOK_SIGNED_SCENE_FRAGMENT: u32 = 8;
/// The signed scene AA program's key.
pub const GAME_HOOK_SIGNED_SCENE_AA: u32 = 9;
/// The signed scene upscale program's key.
pub const GAME_HOOK_SIGNED_SCENE_UPSCALE: u32 = 10;
/// Immediately after its CURVE, with the same id: stock operations followed by the operations for a second colour.
pub const GAME_HOOK_SIGNED_SCENE_CURVE: u32 = 11;
/// A `GameTargetShape` field that matches anything.
pub const GAME_HOOK_ANY: u32 = 0xFFFF_FFFF;

/// The curve's inputs (values 0 to 4: the scene's red, green and blue before the exposure, the exposure, the peak);
/// operation `i` of a CURVE hook is value `GAME_CURVE_INPUTS + i`.
pub const GAME_CURVE_INPUTS: u32 = 5;
/// A CURVE hook's operations (`curve_ops`, 4 words each: the operation, then its operands as values): a constant (its
/// first operand a float's bits).
pub const GAME_CURVE_IMM: u32 = 1;
/// a + b.
pub const GAME_CURVE_ADD: u32 = 2;
/// a - b.
pub const GAME_CURVE_SUB: u32 = 3;
/// a * b.
pub const GAME_CURVE_MUL: u32 = 4;
/// a * b + c.
pub const GAME_CURVE_FMA: u32 = 5;
/// a / b.
pub const GAME_CURVE_DIV: u32 = 6;
/// -a.
pub const GAME_CURVE_NEG: u32 = 7;
/// |a|.
pub const GAME_CURVE_ABS: u32 = 8;
/// The smaller.
pub const GAME_CURVE_MIN: u32 = 9;
/// The larger.
pub const GAME_CURVE_MAX: u32 = 10;
/// The square root.
pub const GAME_CURVE_SQRT: u32 = 11;
/// log2.
pub const GAME_CURVE_LOG2: u32 = 12;
/// exp2.
pub const GAME_CURVE_EXP2: u32 = 13;
/// The bool c ? a : b.
pub const GAME_CURVE_SELECT: u32 = 14;
/// a > b, a bool.
pub const GAME_CURVE_GT: u32 = 15;
/// a < b, a bool.
pub const GAME_CURVE_LT: u32 = 16;
/// a == b, a bool.
pub const GAME_CURVE_EQ: u32 = 17;
/// Both bools.
pub const GAME_CURVE_AND: u32 = 18;

/// `GameTargetShape` of `game.h`.
#[repr(C)]
#[derive(Debug, Clone, Copy)]
pub struct GameTargetShape {
    colors: u32,
    depth: u32,
    square: u32,
    min_side: u32,
    max_side: u32,
}

const ANY_SHAPE: GameTargetShape =
    GameTargetShape { colors: GAME_HOOK_ANY, depth: GAME_HOOK_ANY, square: GAME_HOOK_ANY, min_side: 0, max_side: 0 };

/// `GameProgramHook` of `game.h`.
#[repr(C)]
#[derive(Debug, Clone, Copy)]
pub struct GameProgramHook {
    id: u64,
    kind: u32,
    by_shape: u32,
    program: u64,
    shape: GameTargetShape,
    bias_constant: f32,
    bias_slope: f32,
    bias_clamp: f32,
    bias_replace: u32,
    curve_find: *const f32,
    curve_find_count: u32,
    curve_weights: [f32; 3],
    curve_ops: *const u32,
    curve_op_count: u32,
    buffer: u32,
    word: u32,
    factor: f32,
    power: i32,
    history_weight: f32,
    history_radius: u32,
    history_channels: u32,
    owner: *const c_char,
}

/// `GameProgramHookList` of `game.h`.
#[repr(C)]
#[derive(Debug)]
pub struct GameProgramHookList {
    generation: u64,
    count: u32,
    hooks: *const GameProgramHook,
}

struct Published {
    list: GameProgramHookList,
    _hooks: Vec<GameProgramHook>,
    _held: Vec<ProgramHook>,
    _texts: Vec<CString>,
    _signed_scene_ops: Vec<u32>,
}

// SAFETY: a published list is never written again; its pointers point into its own Vecs (and the Arcs its hooks
// hold), which live as long as it.
unsafe impl Send for Published {}
// SAFETY: as Send: read-only once made.
unsafe impl Sync for Published {}

struct Lists {
    current: Arc<Published>,
    _before: Option<Arc<Published>>,
}

fn entry(h: &ProgramHook, owner: *const c_char) -> GameProgramHook {
    let mut e = GameProgramHook {
        id: h.id,
        kind: 0,
        by_shape: 0,
        program: 0,
        shape: ANY_SHAPE,
        bias_constant: 0.0,
        bias_slope: 0.0,
        bias_clamp: 0.0,
        bias_replace: 0,
        curve_find: core::ptr::null(),
        curve_find_count: 0,
        curve_weights: [0.0; 3],
        curve_ops: core::ptr::null(),
        curve_op_count: 0,
        buffer: 0,
        word: 0,
        factor: 1.0,
        power: 1,
        history_weight: 0.0,
        history_radius: 0,
        history_channels: 0,
        owner,
    };
    match &h.kind {
        ProgramHookKind::Watch { program } => (e.kind, e.program) = (GAME_HOOK_WATCH, *program),
        ProgramHookKind::Pipeline { draws, constant, slope, clamp, replace } => {
            e.kind = GAME_HOOK_PIPELINE;
            match draws {
                PipelineMatch::Program(p) => e.program = *p,
                PipelineMatch::Shape(s) => {
                    e.by_shape = 1;
                    e.shape = GameTargetShape {
                        colors: s.colors.unwrap_or(GAME_HOOK_ANY),
                        depth: s.depth.map_or(GAME_HOOK_ANY, u32::from),
                        square: s.square.map_or(GAME_HOOK_ANY, u32::from),
                        min_side: s.min_side,
                        max_side: s.max_side,
                    };
                }
            }
            (e.bias_constant, e.bias_slope, e.bias_clamp, e.bias_replace) =
                (*constant, *slope, *clamp, u32::from(*replace));
        }
        ProgramHookKind::Curve { find, weights, ops } => {
            e.kind = GAME_HOOK_CURVE;
            e.curve_find = find.as_ptr();
            e.curve_find_count = u32::try_from(find.len()).unwrap_or(0);
            e.curve_weights = *weights;
            e.curve_ops = ops.as_ptr();
            // (4 words an operation; a count the list cannot hold is no curve, which the renderer refuses)
            e.curve_op_count = u32::try_from(ops.len() / 4).unwrap_or(0);
        }
        ProgramHookKind::Constant { program, buffer, word, factor, power } => {
            (e.kind, e.program, e.buffer, e.word, e.factor, e.power) =
                (GAME_HOOK_CONSTANT, *program, *buffer, *word, *factor, *power);
        }
        ProgramHookKind::History { program, weight, radius, channels } => {
            (e.kind, e.program, e.history_weight, e.history_radius, e.history_channels) =
                (GAME_HOOK_HISTORY, *program, *weight, *radius, *channels);
        }
    }
    e
}

/// The list of the mods' `hooks`, and after them the world's lighting composite (`world`; 0 none).
fn make(generation: u64, hooks: &[ProgramHook], world: u64, signed_scene: bool) -> Arc<Published> {
    let held = hooks.to_vec();
    let mut texts = Vec::with_capacity(held.len());
    let mut out = Vec::with_capacity(held.len() + 1);
    let mut hdr_curve = None;
    let mut signed_scene_ops = Vec::new();
    for h in &held {
        // (a CString's buffer does not move when the CString is moved into the Vec: the pointer stays valid)
        let owner = CString::new(h.owner.replace('\0', "")).unwrap_or_default();
        let e = entry(h, owner.as_ptr());
        out.push(e);
        if signed_scene && h.owner == sysmod_hdr::ID && e.kind == GAME_HOOK_CURVE && hdr_curve.is_none() {
            signed_scene_ops = api::services::curve::encode(&sysmod_hdr::psychov35::signed_scene_curve());
            let mut extra = e;
            extra.kind = GAME_HOOK_SIGNED_SCENE_CURVE;
            extra.curve_ops = signed_scene_ops.as_ptr();
            extra.curve_op_count = u32::try_from(signed_scene_ops.len() / 4).unwrap_or(0);
            out.push(extra);
            hdr_curve = Some(e.owner);
        }
        texts.push(owner);
    }
    if let Some(owner) = hdr_curve {
        out.reserve(4);
        let kinds = [
            GAME_HOOK_SIGNED_SCENE_VERTEX,
            GAME_HOOK_SIGNED_SCENE_FRAGMENT,
            GAME_HOOK_SIGNED_SCENE_AA,
            GAME_HOOK_SIGNED_SCENE_UPSCALE,
        ];
        for (kind, program) in kinds.into_iter().zip(sysmod_hdr::psychov35::signed_scene_programs()) {
            let h = ProgramHook { id: 0, owner: String::new(), kind: ProgramHookKind::Watch { program } };
            let mut e = entry(&h, owner);
            e.kind = kind;
            if kind == GAME_HOOK_SIGNED_SCENE_VERTEX {
                e.buffer = sysmod_hdr::psychov35::SIGNED_SCENE_VERTEX_UNIFORM;
            }
            out.push(e);
        }
    }
    if world != 0 {
        let h = ProgramHook { id: 0, owner: String::new(), kind: ProgramHookKind::Watch { program: world } };
        let mut e = entry(&h, world_program().1.as_ptr());
        e.kind = GAME_HOOK_WORLD;
        out.push(e);
    }
    let list = GameProgramHookList { generation, count: u32::try_from(out.len()).unwrap_or(0), hooks: out.as_ptr() };
    Arc::new(Published { list, _hooks: out, _held: held, _texts: texts, _signed_scene_ops: signed_scene_ops })
}

static LISTS: Mutex<Option<Lists>> = Mutex::new(None);

fn signed_scene_requested() -> bool {
    static REQUESTED: OnceLock<bool> = OnceLock::new();
    *REQUESTED.get_or_init(|| {
        host_sys::paths::switch(sysmod_hdr::psychov35::WIDE_DLSS_SWITCH).as_deref().is_some_and(switch_is_on)
    })
}

// Match env_value_off's spelling and whitespace rules for the existing opt-in.
fn switch_is_on(value: &str) -> bool {
    let text = value.trim_start_matches([' ', '\t']).trim_end_matches([' ', '\t', '\r', '\n']);
    !text.is_empty() && !["0", "false", "off", "no"].iter().any(|word| text.eq_ignore_ascii_case(word))
}
/// The watched programs' presents since their last draw, as the renderer last reported them.
static SEEN: Mutex<BTreeMap<u64, u64>> = Mutex::new(BTreeMap::new());

/// Publishes the hooks to apply from the next draw on, in place of the last list (the gfx service, main thread).
pub fn publish(hooks: &[ProgramHook]) {
    let mut g = LISTS.lock().unwrap_or_else(PoisonError::into_inner);
    let generation = g.as_ref().map_or(1, |l| l.current.list.generation + 1);
    let new = make(generation, hooks, world_program().0, signed_scene_requested());
    let before = g.take().map(|l| l.current);
    *g = Some(Lists { current: new, _before: before });
}

/// The hooks to apply. Any thread; valid until the generation changes twice.
#[unsafe(no_mangle)]
pub extern "C" fn game_program_hooks() -> *const GameProgramHookList {
    let mut g = LISTS.lock().unwrap_or_else(PoisonError::into_inner);
    // (generation 1 before any mod's hooks: the world's composite is told whether or not one ever publishes)
    let l = g.get_or_insert_with(|| Lists { current: make(1, &[], world_program().0, false), _before: None });
    &raw const l.current.list
}

/// The renderer's report, once a present: `ago[i]` the presents since `programs[i]` was last drawn (-1 never). The
/// thread that presents.
///
/// # Safety
///
/// `programs` and `ago` null or readable for `n` values each.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn game_programs_seen(programs: *const u64, ago: *const i64, n: u32) {
    let mut seen = SEEN.lock().unwrap_or_else(PoisonError::into_inner);
    seen.clear();
    if programs.is_null() || ago.is_null() || n == 0 {
        return;
    }
    // SAFETY: the caller's contract.
    let (keys, ago) =
        unsafe { (core::slice::from_raw_parts(programs, n as usize), core::slice::from_raw_parts(ago, n as usize)) };
    for (k, a) in keys.iter().zip(ago) {
        if let Ok(a) = u64::try_from(*a) {
            seen.insert(*k, a);
        }
    }
}

/// The gfx service's sink of program hooks.
#[derive(Debug, Default, Clone, Copy)]
pub struct Sink;

impl ProgramSink for Sink {
    fn publish(&self, hooks: &[ProgramHook]) {
        publish(hooks);
    }

    fn seen(&self, program: u64) -> Option<u64> {
        SEEN.lock().unwrap_or_else(PoisonError::into_inner).get(&program).copied()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use api::services::host::TargetShape;

    fn hook(id: u64, kind: ProgramHookKind) -> ProgramHook {
        ProgramHook { id, owner: "m".into(), kind }
    }

    /// game.h's curve operations are the API's (`curve::NAMES`, in their order from 1), and its inputs too.
    #[test]
    fn the_curve_constants_are_the_apis() {
        use api::services::curve::{INPUTS, NAMES};
        let ops = [
            (GAME_CURVE_IMM, "imm"),
            (GAME_CURVE_ADD, "add"),
            (GAME_CURVE_SUB, "sub"),
            (GAME_CURVE_MUL, "mul"),
            (GAME_CURVE_FMA, "fma"),
            (GAME_CURVE_DIV, "div"),
            (GAME_CURVE_NEG, "neg"),
            (GAME_CURVE_ABS, "abs"),
            (GAME_CURVE_MIN, "min"),
            (GAME_CURVE_MAX, "max"),
            (GAME_CURVE_SQRT, "sqrt"),
            (GAME_CURVE_LOG2, "log2"),
            (GAME_CURVE_EXP2, "exp2"),
            (GAME_CURVE_SELECT, "select"),
            (GAME_CURVE_GT, "gt"),
            (GAME_CURVE_LT, "lt"),
            (GAME_CURVE_EQ, "eq"),
            (GAME_CURVE_AND, "and"),
        ];
        assert_eq!(ops.len(), NAMES.len());
        for (code, name) in ops {
            assert_eq!(NAMES[code as usize - 1], name);
        }
        assert_eq!(GAME_CURVE_INPUTS, INPUTS);
    }

    #[test]
    fn each_kind_is_its_entry() {
        let find: Arc<[f32]> = vec![2.5, 0.5].into();
        let ops: Arc<[u32]> = vec![1, 0, 0, 0, 1, 0, 0, 0, 1, 0, 0, 0].into();
        let p = make(
            3,
            &[
                hook(1, ProgramHookKind::Watch { program: 7 }),
                hook(
                    2,
                    ProgramHookKind::Pipeline {
                        draws: PipelineMatch::Shape(TargetShape {
                            colors: Some(0),
                            depth: Some(true),
                            square: None,
                            min_side: 0,
                            max_side: 768,
                        }),
                        constant: 5.0,
                        slope: 1.0,
                        clamp: 0.0,
                        replace: true,
                    },
                ),
                hook(
                    3,
                    ProgramHookKind::Curve { find: Arc::clone(&find), weights: [0.3, 0.6, 0.1], ops: Arc::clone(&ops) },
                ),
                hook(4, ProgramHookKind::Constant { program: 9, buffer: 3, word: 46, factor: 2.0, power: -1 }),
            ],
            0,
            false,
        );
        assert_eq!(p.list.generation, 3);
        assert_eq!(p.list.count, 4);
        // SAFETY: four entries, as made.
        let e = unsafe { core::slice::from_raw_parts(p.list.hooks, 4) };
        assert_eq!((e[0].kind, e[0].program), (GAME_HOOK_WATCH, 7));
        assert_eq!(
            (e[1].kind, e[1].by_shape, e[1].shape.colors, e[1].shape.depth, e[1].shape.square),
            (GAME_HOOK_PIPELINE, 1, 0, 1, GAME_HOOK_ANY)
        );
        assert_eq!((e[1].shape.max_side, e[1].bias_constant, e[1].bias_replace), (768, 5.0, 1));
        assert_eq!((e[2].kind, e[2].curve_find, e[2].curve_find_count), (GAME_HOOK_CURVE, find.as_ptr(), 2));
        assert_eq!((e[2].curve_weights, e[2].curve_ops, e[2].curve_op_count), ([0.3, 0.6, 0.1], ops.as_ptr(), 3));
        assert_eq!((e[3].kind, e[3].buffer, e[3].word, e[3].factor, e[3].power), (GAME_HOOK_CONSTANT, 3, 46, 2.0, -1));
    }

    #[test]
    fn only_the_hdr_system_curve_publishes_signed_scene_roles() {
        let patch = sysmod_hdr::psychov35::patch();
        let mut curve = hook(
            21,
            ProgramHookKind::Curve {
                find: patch.find.into(),
                weights: patch.weights,
                ops: api::services::curve::encode(&patch.ops).into(),
            },
        );
        assert_eq!(make(1, &[curve.clone()], 0, true).list.count, 1);
        assert_eq!(make(2, &[], 0, true).list.count, 0);

        curve.owner = sysmod_hdr::ID.into();
        assert_eq!(make(3, &[curve.clone()], 0, false).list.count, 1);
        let published = make(4, &[curve], 0, true);
        assert_eq!(published._hooks.len(), 6);
        let stock = published._hooks[0];
        let companion = published._hooks[1];
        assert_eq!((companion.kind, companion.id), (GAME_HOOK_SIGNED_SCENE_CURVE, stock.id));
        assert_eq!(companion.curve_ops, published._signed_scene_ops.as_ptr());
        assert!(companion.curve_op_count > stock.curve_op_count);
        let roles = &published._hooks[2..];
        assert_eq!(
            roles.iter().map(|h| h.kind).collect::<Vec<_>>(),
            [
                GAME_HOOK_SIGNED_SCENE_VERTEX,
                GAME_HOOK_SIGNED_SCENE_FRAGMENT,
                GAME_HOOK_SIGNED_SCENE_AA,
                GAME_HOOK_SIGNED_SCENE_UPSCALE,
            ]
        );
        assert_eq!(roles.iter().map(|h| h.program).collect::<Vec<_>>(), sysmod_hdr::psychov35::signed_scene_programs(),);
        assert_eq!(roles[0].buffer, sysmod_hdr::psychov35::SIGNED_SCENE_VERTEX_UNIFORM);
        assert!(roles.iter().all(|h| h.owner == published._hooks[0].owner));
    }

    #[test]
    fn signed_scene_preserves_the_switchs_on_and_off_values() {
        for off in ["", "0", "nO", " FaLSe ", "\toff\r\n"] {
            assert!(!switch_is_on(off), "{off:?}");
        }
        for on in ["1", "on", "yes", "true"] {
            assert!(switch_is_on(on), "{on:?}");
        }
    }

    #[test]
    fn the_list_ends_with_the_worlds_composite() {
        let p = make(2, &[hook(1, ProgramHookKind::Watch { program: 7 })], world_program().0, false);
        assert_eq!(p.list.count, 2);
        // SAFETY: two entries, as made.
        let e = unsafe { core::slice::from_raw_parts(p.list.hooks, 2) };
        assert_eq!((e[1].kind, e[1].program), (GAME_HOOK_WORLD, 0x1a74_82c0_ec99_91ea));
    }

    #[test]
    fn the_report_is_read_back_by_program() {
        let keys = [10u64, 20, 30];
        let ago = [0i64, 5, -1];
        // SAFETY: three each.
        unsafe { game_programs_seen(keys.as_ptr(), ago.as_ptr(), 3) };
        assert_eq!(Sink.seen(10), Some(0));
        assert_eq!(Sink.seen(20), Some(5));
        assert_eq!(Sink.seen(30), None);
        assert_eq!(Sink.seen(40), None);
    }
}
