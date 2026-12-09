//! Acyclic backward-edge poll pruning. An [`Edge`] with `poll = true` (the lifter's mark on a branch back to an address
//! at or below its own) is the virtual core's checkpoint on a guest loop. It needs to poll only if it can be on a loop
//! that runs at a constant stack depth:
//!
//! - a loop inside the function: both of its ends in one strongly connected component (SCC) of the function's blocks;
//! - a loop through other functions: its target reaches a way out of the function that may come back into it with no
//!   deeper stack (a tail call to another function, version or piece, an indirect jump, or a recovered switch, whose
//!   default is an indirect jump). Tail calls never poll, so the edge can be such a loop's only checkpoint: A jumps
//!   forward to a high block, that block back to a lower one, which tail-calls B, and B tail-calls A.
//!
//! Every other polled edge (e.g. a cold block at a higher PC jumping back to a shared join or epilogue that returns)
//! runs at most once per call of the function, and its poll is cleared. A return goes back to the caller, a trap or a
//! bad target stops the guest, and a call grows the stack, so none of them is a way back in at the same depth.

use mir::{BlockId, Dest, Edge, Function, Term};

/// What [`prune_polls`] did.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct PollStats {
    /// Polled edges to a block of the function.
    pub polled: usize,
    /// Those on no loop of the function and no way out of it that may come back in: their polls cleared.
    pub pruned: usize,
    /// Those on no loop of the function whose target reaches a way out that may come back in: kept.
    pub kept_for_exits: usize,
}

impl std::ops::AddAssign for PollStats {
    fn add_assign(&mut self, o: PollStats) {
        self.polled += o.polled;
        self.pruned += o.pruned;
        self.kept_for_exits += o.kept_for_exits;
    }
}

/// The `i`th edge `term` leaves by, in [`Term::edges`]' order, read in place (none past the last).
fn nth_edge(term: &Term, i: usize) -> Option<&Edge> {
    match term {
        Term::Jump(e) => (i == 0).then_some(e),
        Term::Branch { then, otherwise, .. } => match i {
            0 => Some(then),
            1 => Some(otherwise),
            _ => None,
        },
        Term::Switch { cases, .. } => cases.get(i).map(|(_, e)| e),
        Term::Return | Term::IndirectJump(_) | Term::Trap { .. } => None,
    }
}

/// Every edge `term` leaves by, mutably.
fn edges_mut(term: &mut Term, mut visit: impl FnMut(&mut Edge)) {
    match term {
        Term::Jump(e) => visit(e),
        Term::Branch { then, otherwise, .. } => {
            visit(then);
            visit(otherwise);
        }
        Term::Switch { cases, .. } => cases.iter_mut().for_each(|(_, e)| visit(e)),
        Term::Return | Term::IndirectJump(_) | Term::Trap { .. } => {}
    }
}

/// Block `b`'s terminator (a pass runs on finished functions: every block has one).
fn term(f: &Function, b: usize) -> &Term {
    f.block(BlockId(b as u32)).term.as_ref().expect("a finished function")
}

/// Whether `term` may leave the function for code that can come back into it at the same stack depth: a tail call
/// (another function, another version, another piece), an indirect jump, or a recovered switch (a value its table does
/// not hold is an indirect jump, and its cases may be tail calls).
fn may_reenter(term: &Term) -> bool {
    match term {
        Term::IndirectJump(_) | Term::Switch { .. } => true,
        Term::Return | Term::Trap { .. } => false,
        Term::Jump(_) | Term::Branch { .. } => (0..)
            .map_while(|i| nth_edge(term, i))
            .any(|e| matches!(e.to, Dest::Tail(_) | Dest::Version { .. } | Dest::Piece { .. })),
    }
}

/// Each block's strongly connected component, by an iterative Tarjan walk over the blocks' own terminators (no
/// recursion, no graph of its own), and for each component whether it reaches a block that [`may_reenter`]. Tarjan
/// numbers a component only after every component it reaches, so those are all known when it is numbered.
fn components(f: &Function) -> (Vec<u32>, Vec<bool>) {
    const UNVISITED: u32 = u32::MAX;
    let n = f.block_count();
    let mut index = vec![UNVISITED; n];
    let mut lowlink = vec![0u32; n];
    let mut on_stack = vec![false; n];
    let mut scc = vec![UNVISITED; n];
    let mut reaches_exit: Vec<bool> = Vec::new();
    let mut stack: Vec<usize> = Vec::new();
    // (a block being walked, and the index of its next edge)
    let mut walk: Vec<(usize, usize)> = Vec::new();
    let mut next_index = 0u32;

    for start in 0..n {
        if index[start] != UNVISITED {
            continue;
        }
        index[start] = next_index;
        lowlink[start] = next_index;
        next_index += 1;
        stack.push(start);
        on_stack[start] = true;
        walk.push((start, 0));

        while let Some((u, edge_i)) = walk.last_mut() {
            let u = *u;
            if let Some(e) = nth_edge(term(f, u), *edge_i) {
                *edge_i += 1;
                let Dest::Block(v) = e.to else { continue };
                let v = v.0 as usize;
                if index[v] == UNVISITED {
                    index[v] = next_index;
                    lowlink[v] = next_index;
                    next_index += 1;
                    stack.push(v);
                    on_stack[v] = true;
                    walk.push((v, 0));
                } else if on_stack[v] && index[v] < lowlink[u] {
                    lowlink[u] = index[v];
                }
                continue;
            }
            walk.pop();
            if let Some(&(parent, _)) = walk.last()
                && lowlink[u] < lowlink[parent]
            {
                lowlink[parent] = lowlink[u];
            }
            if lowlink[u] != index[u] {
                continue;
            }
            let id = reaches_exit.len() as u32;
            let mut exits = false;
            while let Some(w) = stack.pop() {
                on_stack[w] = false;
                scc[w] = id;
                let t = term(f, w);
                exits |= may_reenter(t);
                // (an edge out of the component goes to one numbered before it; one into it is still unnumbered or `id`)
                exits |= (0..).map_while(|i| nth_edge(t, i)).any(|e| match e.to {
                    Dest::Block(x) => {
                        let s = scc[x.0 as usize];
                        s != UNVISITED && s != id && reaches_exit[s as usize]
                    }
                    _ => false,
                });
                if w == u {
                    break;
                }
            }
            reaches_exit.push(exits);
        }
    }
    (scc, reaches_exit)
}

/// Clear `poll` on every edge to a block of the function that is on no loop of it and whose target reaches no way out
/// that may come back in (the module docs). What it did.
pub fn prune_polls(f: &mut Function) -> PollStats {
    let polled_edge = |e: &Edge| e.poll && matches!(e.to, Dest::Block(_));
    let any = (0..f.block_count()).any(|b| (0..).map_while(|i| nth_edge(term(f, b), i)).any(polled_edge));
    let mut stats = PollStats::default();
    if !any {
        return stats;
    }
    let (scc, reaches_exit) = components(f);
    for (i, &u) in scc.iter().enumerate() {
        let Some(t) = f.term_mut(BlockId(i as u32)) else { continue };
        edges_mut(t, |e| {
            let Dest::Block(v) = e.to else { return };
            if !e.poll {
                return;
            }
            stats.polled += 1;
            let s = scc[v.0 as usize];
            if s == u {
                return;
            }
            if reaches_exit[s as usize] {
                stats.kept_for_exits += 1;
            } else {
                e.poll = false;
                stats.pruned += 1;
            }
        });
    }
    stats
}
