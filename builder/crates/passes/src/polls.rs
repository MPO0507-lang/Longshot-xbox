//! Acyclic backward-edge poll pruning: an [`Edge`] with `poll = true` only needs to poll if it lies inside a cycle
//! (both endpoints in the same strongly connected component of the function's CFG). A backward branch across SCCs
//! (e.g. a cold block at a higher PC jumping back to a shared join or epilogue at a lower PC) can execute at most once
//! per call and cannot form an unbounded loop.

use mir::{BlockId, Dest, Edge, Function, Term};

/// Visit every intra-function block target of `term`.
fn block_targets(term: &Term, mut visit: impl FnMut(usize)) {
    let mut edge = |e: &Edge| {
        if let Dest::Block(b) = e.to {
            visit(b.0 as usize);
        }
    };
    match term {
        Term::Jump(e) => edge(e),
        Term::Branch { then, otherwise, .. } => {
            edge(then);
            edge(otherwise);
        }
        Term::Switch { cases, .. } => {
            for (_, e) in cases {
                edge(e);
            }
        }
        Term::Return | Term::IndirectJump(_) | Term::Trap { .. } => {}
    }
}

/// Visit every outgoing edge of `term` mutably.
fn edges_mut(term: &mut Term, mut visit: impl FnMut(&mut Edge)) {
    match term {
        Term::Jump(e) => visit(e),
        Term::Branch { then, otherwise, .. } => {
            visit(then);
            visit(otherwise);
        }
        Term::Switch { cases, .. } => {
            for (_, e) in cases {
                visit(e);
            }
        }
        Term::Return | Term::IndirectJump(_) | Term::Trap { .. } => {}
    }
}

/// Compute strongly connected component ids for `0..n` using iterative Tarjan's algorithm (no recursion depth limit).
fn scc_ids(f: &Function) -> Vec<u32> {
    let n = f.block_count();
    let mut adj: Vec<Vec<usize>> = vec![Vec::new(); n];
    for (id, blk) in f.blocks() {
        if let Some(term) = &blk.term {
            let u = id.0 as usize;
            block_targets(term, |v| adj[u].push(v));
        }
    }

    const UNVISITED: u32 = u32::MAX;
    let mut index = vec![UNVISITED; n];
    let mut lowlink = vec![0u32; n];
    let mut on_stack = vec![false; n];
    let mut scc = vec![UNVISITED; n];
    let mut tarjan_stack: Vec<usize> = Vec::new();
    let mut dfs_stack: Vec<(usize, usize)> = Vec::new();
    let mut next_index = 0u32;
    let mut next_scc = 0u32;

    for start in 0..n {
        if index[start] != UNVISITED {
            continue;
        }
        index[start] = next_index;
        lowlink[start] = next_index;
        next_index += 1;
        tarjan_stack.push(start);
        on_stack[start] = true;
        dfs_stack.push((start, 0));

        while let Some((u, edge_i)) = dfs_stack.last_mut() {
            let u = *u;
            if *edge_i < adj[u].len() {
                let v = adj[u][*edge_i];
                *edge_i += 1;
                if index[v] == UNVISITED {
                    index[v] = next_index;
                    lowlink[v] = next_index;
                    next_index += 1;
                    tarjan_stack.push(v);
                    on_stack[v] = true;
                    dfs_stack.push((v, 0));
                } else if on_stack[v] && index[v] < lowlink[u] {
                    lowlink[u] = index[v];
                }
            } else {
                dfs_stack.pop();
                if let Some(&(parent, _)) = dfs_stack.last()
                    && lowlink[u] < lowlink[parent]
                {
                    lowlink[parent] = lowlink[u];
                }
                if lowlink[u] == index[u] {
                    let id = next_scc;
                    next_scc += 1;
                    while let Some(w) = tarjan_stack.pop() {
                        on_stack[w] = false;
                        scc[w] = id;
                        if w == u {
                            break;
                        }
                    }
                }
            }
        }
    }
    scc
}

/// Clear `poll` on every intra-function edge whose endpoints are in different strongly connected components (so the
/// edge is not part of any cycle). Returns how many polls were removed.
pub fn prune_polls(f: &mut Function) -> usize {
    let has_poll = f.blocks().any(|(_, b)| {
        let mut found = false;
        if let Some(t) = &b.term {
            match t {
                Term::Jump(e) => found = e.poll && matches!(e.to, Dest::Block(_)),
                Term::Branch { then, otherwise, .. } => {
                    found = (then.poll && matches!(then.to, Dest::Block(_)))
                        || (otherwise.poll && matches!(otherwise.to, Dest::Block(_)));
                }
                Term::Switch { cases, .. } => {
                    found = cases.iter().any(|(_, e)| e.poll && matches!(e.to, Dest::Block(_)));
                }
                Term::Return | Term::IndirectJump(_) | Term::Trap { .. } => {}
            }
        }
        found
    });
    if !has_poll {
        return 0;
    }

    let scc = scc_ids(f);
    let mut removed = 0usize;
    for i in 0..f.block_count() {
        let u_scc = scc[i];
        if let Some(term) = f.term_mut(BlockId(i as u32)) {
            edges_mut(term, |e| {
                if e.poll
                    && let Dest::Block(v) = e.to
                    && scc[v.0 as usize] != u_scc
                {
                    e.poll = false;
                    removed += 1;
                }
            });
        }
    }
    removed
}
