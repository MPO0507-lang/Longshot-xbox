//! Native pieces (a site row's `native = "<area>"`, docs/dev/reference/hooks.md#native-pieces): a whole function an
//! area's host code answers, called directly from a thin wrapper of the function ([`crate::Wrap::Native`]). Whether a
//! function gets that wrapper is decided here, when the lift runs, so the game's run asks nothing of it per call:
//!
//! - the code the piece stands in for is the game's own: no ExeFS patch of the build writes a byte of the function or
//!   of any function it reaches by a direct call or a tail call (its kernel does their work too), by the image's
//!   `patch_ranges` (every patch file taken, switched ones whatever their switch); a function that calls or jumps
//!   through a register, whose callees are not known, and an image that does not say which bytes its patches write,
//!   keep the translated code;
//! - nothing else edits the function or those it reaches (a mod's site there runs as the mod wrote it, which a native
//!   answer would skip).
//!
//! A function left out has no edit of the piece at all: its lift is exactly the one it would have without the row.

use crate::{Edits, FunctionEdits};
use cfg::plan::Plan;
use image::Image;
use std::collections::BTreeSet;

/// The functions the piece at `entry` stands in for: its own and every one it reaches by a direct call or a tail call
/// (past PLT stubs), or why that is not known (a call or a jump through a register that is no jump table).
pub fn reached(image: &Image, plan: &Plan, entry: u64) -> Result<BTreeSet<u64>, String> {
    let mut seen = BTreeSet::from([entry]);
    let mut todo = vec![entry];
    while let Some(at) = todo.pop() {
        let Some(f) = plan.functions.get(&at) else { continue };
        for pc in f.pcs() {
            let Some(insn) = image.insn(pc).and_then(a64::decode) else { continue };
            use a64::Flow;
            let mut visit = |target, tail| {
                // (like lift's transfer: a branch is a tail call only at another entry)
                if tail && (target == at || !plan.entries.contains(&target)) {
                    return;
                }
                let callee = plan.callee(target);
                if plan.functions.contains_key(&callee) && seen.insert(callee) {
                    todo.push(callee);
                }
            };
            match insn.flow() {
                Flow::Call { offset } => {
                    visit(pc.wrapping_add_signed(offset), false);
                    visit(pc + 4, true);
                }
                Flow::Jump { offset } => visit(pc.wrapping_add_signed(offset), true),
                Flow::CondJump { offset } => {
                    visit(pc.wrapping_add_signed(offset), true);
                    visit(pc + 4, true);
                }
                Flow::CallReg => {
                    return Err(format!(
                        "f_{at:08x} calls through a register at {pc:#x}: what its kernel stands in for is not known"
                    ));
                }
                Flow::JumpReg => {
                    let Some(targets) = plan.jump_tables.get(&pc) else {
                        return Err(format!(
                            "f_{at:08x} jumps through a register at {pc:#x}: what its kernel stands in for is not known"
                        ));
                    };
                    for &target in targets {
                        visit(target, true);
                    }
                }
                Flow::Next | Flow::Svc => visit(pc + 4, true),
                Flow::Return | Flow::Trap => {}
            }
        }
    }
    Ok(seen)
}

/// The guest spans `[lo, hi)` of the build's ExeFS patches (the image's `patch_ranges`, offsets in main), or `None`
/// when the image does not say.
fn patched(image: &Image) -> Option<Vec<(u64, u64)>> {
    let base = image.module("main")?.base;
    Some(image.patch_ranges()?.iter().map(|&(lo, hi)| (base + lo, base + hi)).collect())
}

/// Why the native piece at `entry` keeps its translated code alone, or `None` when its wrapper goes in. `edits`: every
/// function's other edits (the piece's own site's why line aside).
pub fn left_out(image: &Image, plan: &Plan, edits: &Edits, entry: u64) -> Option<String> {
    let functions = match reached(image, plan, entry) {
        Ok(f) => f,
        Err(why) => return Some(why),
    };
    let Some(writes) = patched(image) else {
        return Some("the image does not say which bytes the build's ExeFS patches write".into());
    };
    for &f in &functions {
        let Some(func) = plan.functions.get(&f) else { continue };
        if let Some(pc) = func.pcs().find(|&pc| writes.iter().any(|&(lo, hi)| pc < hi && lo < pc + 4)) {
            return Some(format!("an ExeFS patch of the build writes f_{f:08x} at {pc:#x}"));
        }
        let other = edits.get(&f).is_some_and(|e| if f == entry { has_other(e) } else { !e.is_empty() });
        if other {
            return Some(format!("f_{f:08x} has other edits ({})", edits[&f].why.join("; ")));
        }
    }
    None
}

/// Whether a native piece's function has edits beside the piece's own site (its one why line).
fn has_other(e: &FunctionEdits) -> bool {
    e.why.len() > 1
        || !(e.entry.is_empty()
            && e.before.is_empty()
            && e.after.is_empty()
            && e.replace.is_empty()
            && e.branch.is_empty()
            && e.allow.is_empty()
            && e.labels.is_empty()
            && e.wrap.is_none())
}
