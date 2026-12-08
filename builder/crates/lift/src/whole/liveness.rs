//! Whole-program register liveness over the discovered call graph, so that [`passes::simplify_with`] and
//! [`llvm::Module::add_with_liveness`] drop dead writes, dead context spills, and phantom entry reloads of registers
//! and flags nothing reads.
//!
//! For every discovered function `f`, three monotone fixed-point passes compute:
//!
//! 1. `may_preserve[f]`: locations that may reach a `RET` of `f` from its entry without being overwritten.
//! 2. `reads[f]`: locations `f` (or its transitive callees) may read before writing, together with `blr_reads` (what
//!    indirectly-callable functions may read).
//! 3. `ret_live[f]`: locations any caller of `f` (direct, indirect `BLR`/`BR`, or host) may read after `f` returns.
//!
//! Soundness invariants:
//! - Every instruction's `(may_read, must_write)` over-approximates reads and under-approximates writes relative to
//!   [`sem::lower`] (verified by unit tests across all instruction families).
//! - Any non-AAPCS64 outlined helper (`-moutline`) or hand-written assembly that reads/writes scratch registers or
//!   flags keeps those exact bits in `reads` / `ret_live` automatically.
//! - Callee-saved locations (`X19..X29`, `SP`) are always kept in `ret_live` so a callee that saves and restores them
//!   always flushes the restored values on `RET`, while callers skip spilling them across callees that never read them.
//! - System state (`TPIDR_EL0`, `TPIDRRO_EL0`, `FPCR`, `FPSR`) is always kept in `ret_live` and `HOST_ABI_READS`.
//! - Functions touched by `edits` or `switched` conservatively use [`mir::Liveness::all_with_kept`] when lifted, and
//!   their direct callees conservatively get `ret_live = ALL`.

use crate::whole::edits::Edits;
use crate::whole::switches::Switched;
use a64::{
    AcrossOp, Addr, AesOp, BitfieldOp, BranchAuth, CmpRhs, Cond, DataProc2Op, DataProc3Op, DiffForm, DiffOp, ElemOp,
    Flow, FmovPart, Fp1Op, FpType, Insn, LogicOp, LsKind, ModImmOp, MoveOp, PairKind, PairwiseOp, PostIndex, Reg,
    Sha2Op, Shape, ShiftOp, Simd2Op, Simd3Op, Size, Structure, SysReg, VReg,
};
use cfg::plan::Plan;
use image::Image;
use mir::{ALL_LOCS, CALLEE_SAVED_LOCS, CalleeLiveness, CalleeSummary, Liveness, Loc};
use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::fmt::Write as _;
use std::time::Instant;

const ALL: u128 = ALL_LOCS;
const KEPT: u128 = CALLEE_SAVED_LOCS;

const FLAG_N: u128 = 1u128 << 32;
const FLAG_Z: u128 = 1u128 << 33;
const FLAG_C: u128 = 1u128 << 34;
const FLAG_V: u128 = 1u128 << 35;
const NZCV: u128 = FLAG_N | FLAG_Z | FLAG_C | FLAG_V;

const TPIDR: u128 = 1u128 << 36;
const TPIDRRO: u128 = 1u128 << 37;
const FPCR: u128 = 1u128 << 38;
const FPSR: u128 = 1u128 << 39;
const SYS_STATE: u128 = TPIDR | TPIDRRO | FPCR | FPSR;

const X0_TO_X7: u128 = (1u128 << 8) - 1;
const X0_TO_X8: u128 = (1u128 << 9) - 1;
const X16: u128 = 1u128 << 16;
const X17: u128 = 1u128 << 17;
const X30: u128 = 1u128 << 30;
const SP: u128 = 1u128 << 31;
const V0_TO_V15: u128 = ((1u128 << 16) - 1) << 40;

/// Locations a host/HLE function or entry hook may read on entry (`host/*.c`, `builder/rt/*.c`, and AAPCS64 callee-saved
/// `D8..D15` which callers reload from `Ctx` after a call).
const HOST_ABI_READS: u128 = X0_TO_X8 | X30 | KEPT | V0_TO_V15 | SYS_STATE;

/// Locations a host caller (`game_call`, thread entry, exports) or AAPCS64 caller may read after a function returns.
const HOST_ABI_RET: u128 = X0_TO_X7 | KEPT | V0_TO_V15 | SYS_STATE;

/// Valid location bits (`Loc::all()` is 72 bits: 0..72).
const VALID_MASK: u128 = (1u128 << 72) - 1;

/// Whole-program liveness results for a lift session.
pub struct WholeLiveness {
    callee_saved: bool,
    /// Map from function entry address to dense index `0..n`.
    index: HashMap<u64, u32>,
    /// Per-function callee summary `(reads, may_preserve)` for direct callers.
    summaries: Vec<CalleeSummary>,
    /// Per-function `ret_live` mask (always includes `KEPT | SYS_STATE` when `callee_saved` is true).
    ret_live: Vec<u128>,
    /// Functions that conservatively lift with `Liveness::all_with_kept` (edited or mod-switched).
    conservative: BTreeSet<u64>,
    /// Host HLE hook addresses (not in `plan.functions`): read `HOST_ABI_READS`, may preserve anything.
    hooks: BTreeSet<u64>,
    /// Per-function direct callees/tails (sorted, deduplicated) and whether the function contains a `BLR`,
    /// for unit cache key hashing.
    deps: Vec<FnDeps>,
    /// Locations an indirect call (`BLR`) may read on entry (`HOST_ABI_READS` when `callee_saved` is on).
    pub blr_reads: u128,
    /// Diagnostic summary for the lift log.
    pub summary_line: String,
}

#[derive(Default)]
struct FnDeps {
    callees: Vec<u64>,
    has_blr: bool,
}

impl CalleeLiveness for WholeLiveness {
    fn callee(&self, target: u64) -> CalleeSummary {
        if let Some(&i) = self.index.get(&target) {
            self.summaries[i as usize]
        } else if self.hooks.contains(&target) {
            CalleeSummary { reads: HOST_ABI_READS, may_preserve: VALID_MASK }
        } else {
            CalleeSummary::ALL
        }
    }
}

impl WholeLiveness {
    /// Conservative disabled liveness (used when `callee_saved` is off).
    pub fn disabled(callee_saved: bool) -> WholeLiveness {
        WholeLiveness {
            callee_saved,
            index: HashMap::new(),
            summaries: Vec::new(),
            ret_live: Vec::new(),
            conservative: BTreeSet::new(),
            hooks: BTreeSet::new(),
            deps: Vec::new(),
            blr_reads: ALL,
            summary_line: String::new(),
        }
    }

    /// Compute whole-program register liveness across every function in `plan`.
    pub fn compute(
        image: &Image,
        plan: &Plan,
        edits: &Edits,
        switched: &BTreeMap<u64, Switched>,
        callee_saved: bool,
        jobs: usize,
    ) -> WholeLiveness {
        if !callee_saved || plan.functions.is_empty() {
            return WholeLiveness::disabled(callee_saved);
        }
        let t0 = Instant::now();
        let entries: Vec<u64> = plan.functions.keys().copied().collect();
        let n = entries.len();
        let index: HashMap<u64, u32> = entries.iter().enumerate().map(|(i, &e)| (e, i as u32)).collect();

        // Functions with edits or mod switches are lifted conservatively; their direct callees also keep full ret_live
        // in case an edit after a BL reads an arbitrary register.
        let mut conservative: BTreeSet<u64> = edits.functions.keys().copied().collect();
        conservative.extend(switched.keys().copied());

        // Phase 1: build compact per-function CFG summaries in parallel.
        let per = n.div_ceil(jobs.max(1)).max(1);
        let built: Vec<(FnSummary, FnDeps)> = std::thread::scope(|sc| {
            let parts: Vec<_> = entries
                .chunks(per)
                .map(|chunk| {
                    sc.spawn(|| {
                        chunk.iter().map(|&entry| build_fn_summary(image, plan, &index, entry)).collect::<Vec<_>>()
                    })
                })
                .collect();
            parts.into_iter().flat_map(|h| h.join().expect("a liveness summary worker panicked")).collect()
        });
        let mut fns = Vec::with_capacity(n);
        let mut deps = Vec::with_capacity(n);
        for (s, d) in built {
            fns.push(s);
            deps.push(d);
        }

        // Phase 2: Fixed-point 1 — may_preserve[f] (forward MAY-not-written from entry to Return).
        let mut may_preserve = vec![0u128; n];
        for (i, &e) in entries.iter().enumerate() {
            if conservative.contains(&e) || plan.hooks.contains_key(&e) || plan.setjmp_owners.contains_key(&e) {
                may_preserve[i] = ALL;
            }
        }
        let mut preserve_iters = 0usize;
        loop {
            preserve_iters += 1;
            let next: Vec<u128> = std::thread::scope(|sc| {
                let parts: Vec<_> = (0..n)
                    .collect::<Vec<_>>()
                    .chunks(per)
                    .map(|chunk| {
                        let chunk = chunk.to_vec();
                        let mp = &may_preserve;
                        let fns = &fns;
                        sc.spawn(move || {
                            chunk
                                .into_iter()
                                .map(|i| if mp[i] == ALL { ALL } else { mp[i] | eval_may_preserve(&fns[i], mp) })
                                .collect::<Vec<_>>()
                        })
                    })
                    .collect();
                parts.into_iter().flat_map(|h| h.join().expect("a may_preserve worker panicked")).collect()
            });
            if next == may_preserve {
                break;
            }
            may_preserve = next;
            if preserve_iters >= 64 {
                break;
            }
        }

        // Phase 3: Fixed-point 2 — reads[f] across direct calls/tails (indirect BLR/BR follow AAPCS64 HOST_ABI_READS,
        // matching `Options::callee_saved`, while direct BL/B calls still track exact non-AAPCS64 outlined helpers).
        let blr_reads = HOST_ABI_READS;
        let mut reads = vec![0u128; n];
        for (i, &e) in entries.iter().enumerate() {
            if plan.hooks.contains_key(&e) || plan.setjmp_owners.contains_key(&e) || conservative.contains(&e) {
                reads[i] = HOST_ABI_READS;
            }
        }
        let mut reads_iters = 0usize;
        loop {
            reads_iters += 1;
            let next_reads: Vec<u128> = std::thread::scope(|sc| {
                let parts: Vec<_> = (0..n)
                    .collect::<Vec<_>>()
                    .chunks(per)
                    .map(|chunk| {
                        let chunk = chunk.to_vec();
                        let r = &reads;
                        let mp = &may_preserve;
                        let fns = &fns;
                        let entries = &entries;
                        sc.spawn(move || {
                            chunk
                                .into_iter()
                                .map(|i| {
                                    if plan.hooks.contains_key(&entries[i]) {
                                        HOST_ABI_READS
                                    } else {
                                        r[i] | eval_reads(&fns[i], r, mp, blr_reads)
                                    }
                                })
                                .collect::<Vec<_>>()
                        })
                    })
                    .collect();
                parts.into_iter().flat_map(|h| h.join().expect("a reads worker panicked")).collect()
            });
            if next_reads == reads {
                break;
            }
            reads = next_reads;
            if reads_iters >= 64 {
                break;
            }
        }

        // Phase 4: Fixed-point 3 — ret_live[f] across direct callers and tail calls.
        // Every function starts with HOST_ABI_RET (AAPCS64 return + callee-saved registers, sound for indirect BLR/BR
        // and host callers), and direct callers propagate any additional live-after bits (e.g. outlined helpers
        // returning condition flags or scratch registers). Conservative `ALL` overrides for edited/switched functions
        // and their direct callees are applied after convergence.
        let mut ret_live = vec![HOST_ABI_RET; n];
        let mut ret_iters = 0usize;
        loop {
            ret_iters += 1;
            let updates: Vec<Vec<(u32, u128)>> = std::thread::scope(|sc| {
                let parts: Vec<_> = (0..n)
                    .collect::<Vec<_>>()
                    .chunks(per)
                    .map(|chunk| {
                        let chunk = chunk.to_vec();
                        let r = &reads;
                        let mp = &may_preserve;
                        let rl = &ret_live;
                        let fns = &fns;
                        let entries = &entries;
                        sc.spawn(move || {
                            let mut callee_updates: Vec<(u32, u128)> = Vec::new();
                            for i in chunk {
                                if plan.hooks.contains_key(&entries[i]) {
                                    continue;
                                }
                                eval_ret_live(&fns[i], rl[i], r, mp, blr_reads, &mut callee_updates);
                            }
                            callee_updates
                        })
                    })
                    .collect();
                parts.into_iter().map(|h| h.join().expect("a ret_live worker panicked")).collect()
            });
            let mut changed = false;
            for callee_updates in updates {
                for (ci, bits) in callee_updates {
                    let old = ret_live[ci as usize];
                    let new = old | bits;
                    if new != old {
                        ret_live[ci as usize] = new;
                        changed = true;
                    }
                }
            }
            if !changed || ret_iters >= 64 {
                break;
            }
        }

        // Apply conservative ret_live overrides for edited/switched/hook/setjmp functions and direct callees of
        // edited/switched functions (in case an edit placed after a BL reads an arbitrary register).
        for (i, &e) in entries.iter().enumerate() {
            if conservative.contains(&e) || plan.hooks.contains_key(&e) || plan.setjmp_owners.contains_key(&e) {
                ret_live[i] = ALL;
            }
            if conservative.contains(&e) {
                for &callee in &deps[i].callees {
                    if let Some(&ci) = index.get(&callee) {
                        ret_live[ci as usize] = ALL;
                    }
                }
            }
        }

        // Build final direct-callee summaries: conservative/hook/setjmp functions expose ALL to direct callers.
        let mut summaries = Vec::with_capacity(n);
        for (i, &e) in entries.iter().enumerate() {
            if conservative.contains(&e) || plan.hooks.contains_key(&e) || plan.setjmp_owners.contains_key(&e) {
                summaries.push(CalleeSummary::ALL);
            } else {
                summaries
                    .push(CalleeSummary { reads: reads[i] & VALID_MASK, may_preserve: may_preserve[i] & VALID_MASK });
            }
        }
        for r in &mut ret_live {
            *r = (*r & VALID_MASK) | KEPT | SYS_STATE;
        }

        let avg_reads = summaries.iter().map(|s| s.reads.count_ones() as f64).sum::<f64>() / n as f64;
        let avg_ret = ret_live.iter().map(|r| r.count_ones() as f64).sum::<f64>() / n as f64;
        let abi_ret_count = ret_live.iter().filter(|&&r| r == HOST_ABI_RET).count();
        let summary_line = format!(
            "lift: whole-program liveness for {n} functions ({} conservative): \
             avg reads {avg_reads:.1}/72, avg ret_live {avg_ret:.1}/72 ({abi_ret_count} at ABI ret), \
             blr_reads {}/72 [iters {preserve_iters}/{reads_iters}/{ret_iters}] ({:.2} s)",
            conservative.len(),
            blr_reads.count_ones(),
            t0.elapsed().as_secs_f64()
        );
        let hooks: BTreeSet<u64> = plan.hooks.keys().copied().collect();

        WholeLiveness { callee_saved, index, summaries, ret_live, conservative, hooks, deps, blr_reads, summary_line }
    }

    /// Liveness view for simplifying and syncing `entry`.
    pub fn for_function(&self, entry: u64) -> Liveness<'_> {
        if !self.callee_saved || self.conservative.contains(&entry) {
            return Liveness::all_with_kept(self.callee_saved);
        }
        let Some(&i) = self.index.get(&entry) else {
            return Liveness::all_with_kept(self.callee_saved);
        };
        Liveness { ret_live: self.ret_live[i as usize], blr_reads: self.blr_reads, kept: KEPT, callee: self }
    }

    /// Append the liveness inputs that shape `entry`'s IR into `out`, for unit cache key hashing.
    pub fn key_text(&self, entry: u64, out: &mut String) {
        if !self.callee_saved || self.conservative.contains(&entry) {
            return;
        }
        let Some(&i) = self.index.get(&entry) else {
            return;
        };
        let i = i as usize;
        let _ = write!(out, "\nlive {:x}", self.ret_live[i]);
        let d = &self.deps[i];
        if d.has_blr {
            let _ = write!(out, " blr={:x}", self.blr_reads);
        }
        for &t in &d.callees {
            let s = self.callee(t);
            let _ = write!(out, " {t:x}:{:x}:{:x}", s.reads, s.may_preserve);
        }
    }
}

// ---- compact per-function CFG summary ----

#[derive(Clone, Copy)]
enum Event {
    /// A straight-line run of instructions compressed into `(may_read_before_write, must_write)`.
    Step { uses: u128, kill: u128 },
    /// Direct `BL` to known function index.
    Call(u32),
    /// `BLR` (with optional devirtualised direct target index).
    Blr(Option<u32>),
    /// Host HLE hook, `SVC`, or `SetjmpCall`: reads `HOST_ABI_READS` and may preserve any location.
    HostCall,
    /// Direct call to an unknown entry neither in `plan.functions` nor in `plan.hooks`.
    AllCall,
}

#[derive(Default)]
struct BlockSummary {
    events: Vec<Event>,
    succs: Vec<u32>,
    tails: Vec<u32>,
    has_hook_tail: bool,
    has_return: bool,
    has_indirect_jump: bool,
}

struct FnSummary {
    blocks: Vec<BlockSummary>,
}

/// Build the compact block-level summary for function `entry`, mirroring `lift::Builder`.
fn build_fn_summary(image: &Image, plan: &Plan, index: &HashMap<u64, u32>, entry: u64) -> (FnSummary, FnDeps) {
    // PLT stub: sets X16, X17 and tail-calls its target.
    if let Some(stub) = plan.plt.get(&entry) {
        let target = plan.callee(stub.target);
        let mut b = BlockSummary::default();
        b.events.push(Event::Step { uses: 0, kill: X16 | X17 });
        let mut deps = FnDeps::default();
        if let Some(&ti) = index.get(&target) {
            b.tails.push(ti);
            deps.callees.push(target);
        } else if plan.hooks.contains_key(&target) {
            b.has_hook_tail = true;
        }
        return (FnSummary { blocks: vec![b] }, deps);
    }

    let Some(func) = plan.functions.get(&entry) else {
        return (FnSummary { blocks: Vec::new() }, FnDeps::default());
    };
    let pcs: Vec<u64> = func.pcs().collect();
    let body: BTreeSet<u64> = pcs.iter().copied().collect();

    // Find block starts (identical to lift::Builder::starts).
    let mut starts = BTreeSet::from([entry]);
    let mut falls = true;
    for &pc in &pcs {
        if !falls || !body.contains(&pc.wrapping_sub(4)) {
            starts.insert(pc);
        }
        let w = image.insn(pc).unwrap_or(0);
        let flow = a64::decode(w).map_or(Flow::Trap, |i| i.flow());
        falls = !matches!(flow, Flow::Jump { .. } | Flow::JumpReg | Flow::Return | Flow::Trap);
        match flow {
            Flow::Jump { offset } => {
                starts.insert(pc.wrapping_add(offset as u64));
            }
            Flow::CondJump { offset } => {
                starts.insert(pc.wrapping_add(offset as u64));
                starts.insert(pc + 4);
            }
            Flow::JumpReg => {
                if let Some(targets) = plan.jump_tables.get(&pc) {
                    starts.extend(targets.iter().copied());
                }
            }
            _ => {}
        }
    }
    starts.retain(|pc| body.contains(pc));

    // Entry block is always index 0.
    let mut block_idx: HashMap<u64, u32> = HashMap::with_capacity(starts.len());
    block_idx.insert(entry, 0);
    let mut next_id = 1u32;
    for &pc in &starts {
        if pc != entry {
            block_idx.insert(pc, next_id);
            next_id += 1;
        }
    }
    let mut blocks: Vec<BlockSummary> = (0..next_id).map(|_| BlockSummary::default()).collect();
    let mut callee_set: BTreeSet<u64> = BTreeSet::new();
    let mut has_blr = false;

    let add_edge = |b: &mut BlockSummary, t: u64, callee_set: &mut BTreeSet<u64>| {
        if body.contains(&t) && (!plan.entries.contains(&t) || t == entry) {
            let s = block_idx[&t];
            if !b.succs.contains(&s) {
                b.succs.push(s);
            }
        } else if plan.entries.contains(&t) {
            let c = plan.callee(t);
            if let Some(&ti) = index.get(&c) {
                if !b.tails.contains(&ti) {
                    b.tails.push(ti);
                }
                callee_set.insert(c);
            } else if plan.hooks.contains_key(&c) {
                b.has_hook_tail = true;
            }
        }
    };

    let mut cur: Option<usize> = None;
    let mut terminated = false;
    let mut cur_gen = 0u128;
    let mut cur_kill = 0u128;

    let flush = |b: &mut BlockSummary, g: &mut u128, k: &mut u128| {
        if *g != 0 || *k != 0 {
            b.events.push(Event::Step { uses: *g, kill: *k });
            *g = 0;
            *k = 0;
        }
    };

    for i in 0..pcs.len() {
        let pc = pcs[i];
        if let Some(&bid) = block_idx.get(&pc) {
            if let Some(prev) = cur
                && !terminated
            {
                flush(&mut blocks[prev], &mut cur_gen, &mut cur_kill);
                add_edge(&mut blocks[prev], pc, &mut callee_set);
            }
            cur = Some(bid as usize);
            terminated = false;
            cur_gen = 0;
            cur_kill = 0;
        }
        let Some(bi) = cur else {
            continue;
        };
        if terminated {
            continue;
        }

        let w = image.insn(pc).unwrap_or(0);
        let Some(insn) = a64::decode(w) else {
            flush(&mut blocks[bi], &mut cur_gen, &mut cur_kill);
            terminated = true;
            continue;
        };

        match insn.flow() {
            Flow::Next => {
                let (r, kill) = a64_locs(&insn);
                if r == ALL && kill == 0 {
                    // Undefined or unsupported instruction lowers to Term::Trap.
                    flush(&mut blocks[bi], &mut cur_gen, &mut cur_kill);
                    terminated = true;
                } else {
                    cur_gen |= r & !cur_kill;
                    cur_kill |= kill;
                }
            }
            Flow::Jump { offset } => {
                flush(&mut blocks[bi], &mut cur_gen, &mut cur_kill);
                add_edge(&mut blocks[bi], pc.wrapping_add(offset as u64), &mut callee_set);
                terminated = true;
            }
            Flow::CondJump { offset } => {
                let r = cond_jump_reads(&insn);
                cur_gen |= r & !cur_kill;
                flush(&mut blocks[bi], &mut cur_gen, &mut cur_kill);
                add_edge(&mut blocks[bi], pc.wrapping_add(offset as u64), &mut callee_set);
                add_edge(&mut blocks[bi], pc + 4, &mut callee_set);
                terminated = true;
            }
            Flow::Call { offset } => {
                let t = plan.callee(pc.wrapping_add(offset as u64));
                if plan.entries.contains(&t) {
                    // BL writes X30 = pc + 4 right before calling.
                    cur_kill |= X30;
                    flush(&mut blocks[bi], &mut cur_gen, &mut cur_kill);
                    if plan.setjmp_owners.contains_key(&t) || plan.hooks.contains_key(&t) {
                        blocks[bi].events.push(Event::HostCall);
                    } else if let Some(&ci) = index.get(&t) {
                        blocks[bi].events.push(Event::Call(ci));
                        callee_set.insert(t);
                    } else {
                        blocks[bi].events.push(Event::AllCall);
                    }
                } else {
                    flush(&mut blocks[bi], &mut cur_gen, &mut cur_kill);
                    terminated = true;
                }
            }
            Flow::CallReg => {
                // BLR reads rn first, then sets X30 = pc + 4, then calls indirectly.
                let r = branch_reg_reads(&insn);
                cur_gen |= r & !cur_kill;
                cur_kill |= X30;
                flush(&mut blocks[bi], &mut cur_gen, &mut cur_kill);
                let usual = plan.devirt.get(&pc).copied().and_then(|addr| {
                    let c = plan.callee(addr);
                    if plan.entries.contains(&c) {
                        callee_set.insert(c);
                        index.get(&c).copied()
                    } else {
                        None
                    }
                });
                blocks[bi].events.push(Event::Blr(usual));
                has_blr = true;
            }
            Flow::JumpReg => {
                let r = branch_reg_reads(&insn);
                cur_gen |= r & !cur_kill;
                flush(&mut blocks[bi], &mut cur_gen, &mut cur_kill);
                if let Some(targets) = plan.jump_tables.get(&pc) {
                    let distinct: BTreeSet<u64> = targets.iter().copied().collect();
                    for t in distinct {
                        add_edge(&mut blocks[bi], t, &mut callee_set);
                    }
                } else {
                    blocks[bi].has_indirect_jump = true;
                }
                terminated = true;
            }
            Flow::Return => {
                flush(&mut blocks[bi], &mut cur_gen, &mut cur_kill);
                blocks[bi].has_return = true;
                terminated = true;
            }
            Flow::Svc => {
                flush(&mut blocks[bi], &mut cur_gen, &mut cur_kill);
                blocks[bi].events.push(Event::HostCall);
            }
            Flow::Trap => {
                flush(&mut blocks[bi], &mut cur_gen, &mut cur_kill);
                terminated = true;
            }
        }

        if !terminated && pcs.get(i + 1) != Some(&(pc + 4)) {
            flush(&mut blocks[bi], &mut cur_gen, &mut cur_kill);
            add_edge(&mut blocks[bi], pc + 4, &mut callee_set);
            terminated = true;
        }
    }

    if let Some(bi) = cur
        && !terminated
        && let Some(&last) = pcs.last()
    {
        flush(&mut blocks[bi], &mut cur_gen, &mut cur_kill);
        add_edge(&mut blocks[bi], last + 4, &mut callee_set);
    }

    (FnSummary { blocks }, FnDeps { callees: callee_set.into_iter().collect(), has_blr })
}

// ---- per-function fixed-point evaluators ----

/// Forward MAY-not-written from block 0 to any Return / Tail / IndirectJump of `f`.
fn eval_may_preserve(f: &FnSummary, may_preserve: &[u128]) -> u128 {
    let nb = f.blocks.len();
    if nb == 0 {
        return 0;
    }
    let mut pres_in = vec![0u128; nb];
    let mut pres_out = vec![0u128; nb];
    pres_in[0] = VALID_MASK;

    let mut changed = true;
    while changed {
        changed = false;
        for b in 0..nb {
            let mut p = pres_in[b];
            if p == 0 {
                continue;
            }
            for ev in &f.blocks[b].events {
                match *ev {
                    Event::Step { kill, .. } => p &= !kill,
                    Event::Call(ci) => p &= may_preserve[ci as usize],
                    Event::Blr(_) | Event::HostCall | Event::AllCall => {} // may preserve any location
                }
            }
            if p != pres_out[b] {
                pres_out[b] = p;
                for &s in &f.blocks[b].succs {
                    let s = s as usize;
                    let next = pres_in[s] | p;
                    if next != pres_in[s] {
                        pres_in[s] = next;
                        changed = true;
                    }
                }
            }
        }
    }

    let mut out = 0u128;
    for (b, blk) in f.blocks.iter().enumerate() {
        let p = pres_out[b];
        if p == 0 {
            continue;
        }
        if blk.has_return || blk.has_indirect_jump || blk.has_hook_tail {
            out |= p;
        }
        for &ti in &blk.tails {
            out |= p & may_preserve[ti as usize];
        }
    }
    out
}

/// Backward MAY-read before write from block 0 (starting from 0 at `Return`).
fn eval_reads(f: &FnSummary, reads: &[u128], may_preserve: &[u128], blr_reads: u128) -> u128 {
    let nb = f.blocks.len();
    if nb == 0 {
        return 0;
    }
    let mut live_in = vec![0u128; nb];
    let mut changed = true;
    while changed {
        changed = false;
        for b in (0..nb).rev() {
            let blk = &f.blocks[b];
            let mut live = 0u128;
            if blk.has_indirect_jump {
                live |= blr_reads;
            }
            if blk.has_hook_tail {
                live |= HOST_ABI_READS;
            }
            for &s in &blk.succs {
                live |= live_in[s as usize];
            }
            for &ti in &blk.tails {
                live |= reads[ti as usize];
            }
            for ev in blk.events.iter().rev() {
                match *ev {
                    Event::Step { uses, kill } => live = uses | (live & !kill),
                    Event::Call(ci) => {
                        let ci = ci as usize;
                        live = (live & KEPT) | reads[ci] | ((live & !KEPT) & may_preserve[ci]);
                    }
                    Event::Blr(usual) => {
                        let extra = usual.map_or(0, |u| reads[u as usize]);
                        live = (live & KEPT) | blr_reads | extra | (live & !KEPT);
                    }
                    Event::HostCall => live |= HOST_ABI_READS,
                    Event::AllCall => live = ALL,
                }
            }
            if live != live_in[b] {
                live_in[b] = live;
                changed = true;
            }
        }
    }
    live_in[0] & VALID_MASK
}

/// Backward liveness starting from `ret_live` at `Return` to propagate caller live-after sets to direct callees and
/// tail calls.
fn eval_ret_live(
    f: &FnSummary,
    ret_live: u128,
    reads: &[u128],
    may_preserve: &[u128],
    blr_reads: u128,
    callee_updates: &mut Vec<(u32, u128)>,
) {
    let nb = f.blocks.len();
    if nb == 0 {
        return;
    }
    let ret_non_kept = ret_live & !KEPT;
    let mut live_in = vec![0u128; nb];
    let mut changed = true;
    while changed {
        changed = false;
        for b in (0..nb).rev() {
            let blk = &f.blocks[b];
            let mut live = 0u128;
            if blk.has_return {
                live |= ret_non_kept;
            }
            if blk.has_indirect_jump {
                live |= blr_reads | ret_non_kept;
            }
            if blk.has_hook_tail {
                live |= HOST_ABI_READS | ret_non_kept;
            }
            for &s in &blk.succs {
                live |= live_in[s as usize];
            }
            for &ti in &blk.tails {
                let ti = ti as usize;
                live |= reads[ti] | (ret_non_kept & may_preserve[ti]);
            }
            for ev in blk.events.iter().rev() {
                match *ev {
                    Event::Step { uses, kill } => live = uses | (live & !kill),
                    Event::Call(ci) => {
                        let ci = ci as usize;
                        live = (live & KEPT) | reads[ci] | ((live & !KEPT) & may_preserve[ci]);
                    }
                    Event::Blr(usual) => {
                        let extra = usual.map_or(0, |u| reads[u as usize]);
                        live = (live & KEPT) | blr_reads | extra | (live & !KEPT);
                    }
                    Event::HostCall => live |= HOST_ABI_READS,
                    Event::AllCall => live = ALL,
                }
            }
            if live != live_in[b] {
                live_in[b] = live;
                changed = true;
            }
        }
    }

    // Collect updates at all direct call and tail-call sites.
    for blk in &f.blocks {
        for &ti in &blk.tails {
            callee_updates.push((ti, ret_live & VALID_MASK));
        }
        let mut live = 0u128;
        if blk.has_return {
            live |= ret_non_kept;
        }
        if blk.has_indirect_jump {
            live |= blr_reads | ret_non_kept;
        }
        if blk.has_hook_tail {
            live |= HOST_ABI_READS | ret_non_kept;
        }
        for &s in &blk.succs {
            live |= live_in[s as usize];
        }
        for &ti in &blk.tails {
            let ti = ti as usize;
            live |= reads[ti] | (ret_non_kept & may_preserve[ti]);
        }
        for ev in blk.events.iter().rev() {
            match *ev {
                Event::Step { uses, kill } => live = uses | (live & !kill),
                Event::Call(ci) => {
                    let after = live & !KEPT & VALID_MASK;
                    if after != 0 {
                        callee_updates.push((ci, after));
                    }
                    let ci = ci as usize;
                    live = (live & KEPT) | reads[ci] | ((live & !KEPT) & may_preserve[ci]);
                }
                Event::Blr(usual) => {
                    let extra = usual.map_or(0, |u| reads[u as usize]);
                    live = (live & KEPT) | blr_reads | extra | (live & !KEPT);
                }
                Event::HostCall => live |= HOST_ABI_READS,
                Event::AllCall => live = ALL,
            }
        }
    }
}

// ---- A64 instruction (may_read, must_write) ----

#[inline]
fn x(r: Reg) -> u128 {
    if r.is_31() { 0 } else { Loc::X(r.0).bit() }
}

#[inline]
fn xsp(r: Reg) -> u128 {
    if r.is_31() { SP } else { Loc::X(r.0).bit() }
}

#[inline]
fn v(r: VReg) -> u128 {
    Loc::V(r.0).bit()
}

#[inline]
fn cond_flags(c: Cond) -> u128 {
    match c.0 >> 1 {
        0 => FLAG_Z,                   // EQ, NE
        1 => FLAG_C,                   // CS, CC
        2 => FLAG_N,                   // MI, PL
        3 => FLAG_V,                   // VS, VC
        4 => FLAG_C | FLAG_Z,          // HI, LS
        5 => FLAG_N | FLAG_V,          // GE, LT
        6 => FLAG_N | FLAG_Z | FLAG_V, // GT, LE
        _ => 0,                        // AL, NV
    }
}

#[inline]
fn addr_locs(a: &Addr) -> (u128, u128) {
    match *a {
        Addr::Offset { rn, .. } => (xsp(rn), 0),
        Addr::PreIndex { rn, .. } | Addr::PostIndex { rn, .. } => (xsp(rn), xsp(rn)),
        Addr::RegOffset { rn, rm, .. } => (xsp(rn) | x(rm), 0),
        Addr::Literal { .. } => (0, 0),
    }
}

#[inline]
fn cond_jump_reads(insn: &Insn) -> u128 {
    match *insn {
        Insn::BCond { cond, .. } => cond_flags(cond),
        Insn::Cbz { rt, .. } | Insn::Tbz { rt, .. } => x(rt),
        _ => 0,
    }
}

#[inline]
fn branch_reg_reads(insn: &Insn) -> u128 {
    match *insn {
        Insn::BranchReg { rn, auth, .. } => {
            let a = match auth {
                BranchAuth::None | BranchAuth::Zero { .. } => 0,
                BranchAuth::Reg { rm, .. } => xsp(rm),
                BranchAuth::Sp { .. } => SP,
            };
            x(rn) | a
        }
        _ => 0,
    }
}

/// Conservative `(may_read, must_write)` location bitsets for a `Flow::Next` AArch64 instruction.
/// Returns `(ALL, 0)` for any instruction that [`sem::lower`] turns into a trap (`Undefined` or `Unsupported`).
pub(crate) fn a64_locs(insn: &Insn) -> (u128, u128) {
    const CNTPCT_EL0: SysReg = SysReg::new(3, 3, 14, 0, 1);
    const CTR_EL0: SysReg = SysReg::new(3, 3, 0, 0, 1);
    const DCZID_EL0: SysReg = SysReg::new(3, 3, 0, 0, 7);

    match *insn {
        // ---- data processing, immediate
        Insn::Adr { rd, .. } => (0, x(rd)),
        Insn::AddSubImm { setflags, rd, rn, .. } => (xsp(rn), if setflags { x(rd) | NZCV } else { xsp(rd) }),
        Insn::LogicalImm { op, rd, rn, .. } => (x(rn), if op == LogicOp::Ands { x(rd) | NZCV } else { xsp(rd) }),
        Insn::MoveWide { op, rd, .. } => (if op == MoveOp::Movk { x(rd) } else { 0 }, x(rd)),
        Insn::Bitfield { op, rd, rn, .. } => (x(rn) | if op == BitfieldOp::Bfm { x(rd) } else { 0 }, x(rd)),
        Insn::Extr { rd, rn, rm, .. } => (x(rn) | x(rm), x(rd)),

        // ---- system
        Insn::Hint { .. } | Insn::Clrex { .. } | Insn::Barrier { .. } => (0, 0),
        Insn::Pstate { op1: 0, op2: 0, .. } => (FLAG_C, FLAG_C),
        Insn::Pstate { op1: 3, op2: 1, .. } => (0, 0),
        Insn::Pstate { .. } => (ALL, 0),
        Insn::Sys { l: false, op1: 3, crn: 7, crm: 4, op2: 1, rt } => (x(rt), 0),
        Insn::Sys { l: false, op1: 3, crn: 7, crm: 5 | 10 | 11 | 12 | 13 | 14, op2: 1, .. } => (0, 0),
        Insn::Sys { .. } => (ALL, 0),
        Insn::Mrs { reg, rt } => {
            let r = match reg {
                SysReg::NZCV => NZCV,
                SysReg::FPCR => FPCR,
                SysReg::FPSR => FPSR,
                SysReg::TPIDR_EL0 => TPIDR,
                SysReg::TPIDRRO_EL0 => TPIDRRO,
                SysReg::CNTVCT_EL0 | CNTPCT_EL0 | SysReg::CNTFRQ_EL0 | CTR_EL0 | DCZID_EL0 => 0,
                _ => return (ALL, 0),
            };
            (r, x(rt))
        }
        Insn::Msr { reg, rt } => {
            let w = match reg {
                SysReg::NZCV => NZCV,
                SysReg::FPCR => FPCR,
                SysReg::FPSR => FPSR,
                SysReg::TPIDR_EL0 => TPIDR,
                _ => return (ALL, 0),
            };
            (x(rt), w)
        }

        // ---- loads and stores
        Insn::LoadStore { kind, rt, addr, .. } => {
            let (ar, aw) = addr_locs(&addr);
            match kind {
                LsKind::Store => (ar | x(rt), aw),
                LsKind::Load | LsKind::LoadSigned { .. } => (ar, aw | x(rt)),
                LsKind::StoreFp => (ar | v(VReg(rt.0)), aw),
                LsKind::LoadFp => (ar, aw | v(VReg(rt.0))),
                LsKind::Prefetch => (ar, aw),
            }
        }
        Insn::Pair { kind, rt, rt2, addr, .. } => {
            let (ar, aw) = addr_locs(&addr);
            match kind {
                PairKind::Store => (ar | x(rt) | x(rt2), aw),
                PairKind::Load | PairKind::LoadSignedWord => (ar, aw | x(rt) | x(rt2)),
                PairKind::StoreFp => (ar | v(VReg(rt.0)) | v(VReg(rt2.0)), aw),
                PairKind::LoadFp => (ar, aw | v(VReg(rt.0)) | v(VReg(rt2.0))),
            }
        }
        Insn::Exclusive { load, rs, rt, rt2, rn, .. } => {
            if load {
                (xsp(rn), x(rt) | rt2.map_or(0, x))
            } else {
                (xsp(rn) | x(rt) | rt2.map_or(0, x), x(rs))
            }
        }
        Insn::Ordered { load, rt, rn, .. } => {
            if load {
                (xsp(rn), x(rt))
            } else {
                (xsp(rn) | x(rt), 0)
            }
        }
        Insn::Ldapr { rt, rn, .. } => (xsp(rn), x(rt)),
        Insn::Cas { pair, rs, rt, rn, .. } => {
            let r_rs = x(rs) | if pair && rs.0 < 30 { x(Reg(rs.0 + 1)) } else { 0 };
            let r_rt = x(rt) | if pair && rt.0 < 30 { x(Reg(rt.0 + 1)) } else { 0 };
            (xsp(rn) | r_rs | r_rt, r_rs)
        }
        Insn::Atomic { rs, rt, rn, .. } => (xsp(rn) | x(rs), x(rt)),
        Insn::LdrPac { writeback, rt, rn, .. } => (xsp(rn), x(rt) | if writeback { xsp(rn) } else { 0 }),

        // ---- data processing, register
        Insn::LogicalReg { op, rd, rn, rm, .. } => {
            let flags = if matches!(op, LogicOp::Ands | LogicOp::Bics) { NZCV } else { 0 };
            (x(rn) | x(rm), x(rd) | flags)
        }
        Insn::AddSubReg { setflags, rd, rn, rm, .. } => (x(rn) | x(rm), x(rd) | if setflags { NZCV } else { 0 }),
        Insn::AddSubExt { setflags, rd, rn, rm, .. } => {
            (xsp(rn) | x(rm), if setflags { x(rd) | NZCV } else { xsp(rd) })
        }
        Insn::AddSubCarry { setflags, rd, rn, rm, .. } => {
            (x(rn) | x(rm) | FLAG_C, x(rd) | if setflags { NZCV } else { 0 })
        }
        Insn::Rmif { rn, mask, .. } => {
            let mut w = 0u128;
            if mask & 8 != 0 {
                w |= FLAG_N;
            }
            if mask & 4 != 0 {
                w |= FLAG_Z;
            }
            if mask & 2 != 0 {
                w |= FLAG_C;
            }
            if mask & 1 != 0 {
                w |= FLAG_V;
            }
            (x(rn), w)
        }
        Insn::Setf { rn, .. } => (x(rn), FLAG_N | FLAG_Z | FLAG_V),
        Insn::CondCompare { rn, rhs, cond, .. } => {
            let r2 = match rhs {
                CmpRhs::Reg(rm) => x(rm),
                CmpRhs::Imm(_) => 0,
            };
            (x(rn) | r2 | cond_flags(cond), NZCV)
        }
        Insn::CondSelect { rd, rn, rm, cond, .. } => (x(rn) | x(rm) | cond_flags(cond), x(rd)),
        Insn::DataProc1 { rd, rn, .. } => (x(rn), x(rd)),
        Insn::DataProc2 { op, rd, rn, rm, .. } => {
            let r2 = if op == DataProc2Op::Pacga { xsp(rm) } else { x(rm) };
            (x(rn) | r2, x(rd))
        }
        Insn::Crc32 { rd, rn, rm, .. } => (x(rn) | x(rm), x(rd)),
        Insn::Pac { rd, rn, .. } => (x(rd) | rn.map_or(0, xsp), x(rd)),
        Insn::Xpac { rd, .. } => (x(rd), x(rd)),
        Insn::DataProc3 { op, rd, rn, rm, ra, .. } => {
            let r3 = if matches!(op, DataProc3Op::Smulh | DataProc3Op::Umulh) { 0 } else { x(ra) };
            (x(rn) | x(rm) | r3, x(rd))
        }

        // ---- scalar floating point
        Insn::Fp1 { op, rd, rn, .. } => {
            let fpcr = if matches!(op, Fp1Op::Mov | Fp1Op::Abs | Fp1Op::Neg) { 0 } else { FPCR };
            (v(rn) | fpcr, v(rd))
        }
        Insn::FpCvt { rd, rn, .. } => (v(rn) | FPCR, v(rd)),
        Insn::Fp2 { rd, rn, rm, .. } => (v(rn) | v(rm) | FPCR, v(rd)),
        Insn::Fp3 { ty, rd, rn, rm, ra, .. } => {
            if ty == FpType::H {
                (ALL, 0)
            } else {
                (v(rn) | v(rm) | v(ra) | FPCR, v(rd))
            }
        }
        Insn::FpCmp { rn, rm, .. } => (v(rn) | rm.map_or(0, v) | FPCR, NZCV),
        Insn::FpCondCmp { rn, rm, cond, .. } => (v(rn) | v(rm) | cond_flags(cond) | FPCR, NZCV),
        Insn::FpCsel { rd, rn, rm, cond, .. } => (v(rn) | v(rm) | cond_flags(cond), v(rd)),
        Insn::FpImm { rd, .. } => (0, v(rd)),
        Insn::FpToInt { ty, fbits, rd, rn, .. } => {
            if ty == FpType::H && fbits != 0 {
                (ALL, 0)
            } else {
                (v(rn) | FPCR, x(rd))
            }
        }
        Insn::IntToFp { ty, fbits, rd, rn, .. } => {
            if ty == FpType::H && fbits != 0 {
                (ALL, 0)
            } else {
                (x(rn) | FPCR, v(rd))
            }
        }
        Insn::FmovGen { part, to_general, gpr, fpr } => {
            if to_general {
                (v(fpr), x(gpr))
            } else {
                (x(gpr) | if part == FmovPart::XTop { v(fpr) } else { 0 }, v(fpr))
            }
        }

        // ---- Advanced SIMD data processing
        Insn::Simd3 { op, shape, rd, rn, rm } => {
            if shape.size() == Size(1)
                && matches!(op, Simd3Op::Fmla | Simd3Op::Fmls | Simd3Op::Frecps | Simd3Op::Frsqrts)
            {
                return (ALL, 0);
            }
            let acc = matches!(
                op,
                Simd3Op::Bsl
                    | Simd3Op::Bit
                    | Simd3Op::Bif
                    | Simd3Op::Saba
                    | Simd3Op::Uaba
                    | Simd3Op::Mla
                    | Simd3Op::Mls
                    | Simd3Op::Sqrdmlah
                    | Simd3Op::Sqrdmlsh
                    | Simd3Op::Sdot
                    | Simd3Op::Udot
                    | Simd3Op::Fmla
                    | Simd3Op::Fmls
            );
            let sat = matches!(
                op,
                Simd3Op::Sqadd
                    | Simd3Op::Uqadd
                    | Simd3Op::Sqsub
                    | Simd3Op::Uqsub
                    | Simd3Op::Sqshl
                    | Simd3Op::Uqshl
                    | Simd3Op::Sqrshl
                    | Simd3Op::Uqrshl
                    | Simd3Op::Sqdmulh
                    | Simd3Op::Sqrdmulh
                    | Simd3Op::Sqrdmlah
                    | Simd3Op::Sqrdmlsh
            );
            let mut r = v(rn) | v(rm);
            if acc {
                r |= v(rd);
            }
            if op.is_fp() {
                r |= FPCR;
            }
            if sat {
                r |= FPSR;
            }
            (r, v(rd))
        }
        Insn::SimdDiff { op, shape, rd, rn, rm } => {
            let acc = matches!(
                op,
                DiffOp::Sabal
                    | DiffOp::Uabal
                    | DiffOp::Smlal
                    | DiffOp::Umlal
                    | DiffOp::Sqdmlal
                    | DiffOp::Smlsl
                    | DiffOp::Umlsl
                    | DiffOp::Sqdmlsl
            );
            let narrow2 = op.form() == DiffForm::Narrow && matches!(shape, Shape::Vector(a) if a.q);
            let sat = matches!(op, DiffOp::Sqdmlal | DiffOp::Sqdmlsl | DiffOp::Sqdmull);
            let mut r = v(rn) | v(rm);
            if acc || narrow2 {
                r |= v(rd);
            }
            if sat {
                r |= FPSR;
            }
            (r, v(rd))
        }
        Insn::Simd2 { op, shape, rd, rn } => {
            if shape.size() == Size(1) && matches!(op, Simd2Op::Frecpe | Simd2Op::Frsqrte | Simd2Op::Frecpx) {
                return (ALL, 0);
            }
            let acc = matches!(op, Simd2Op::Suqadd | Simd2Op::Usqadd | Simd2Op::Sadalp | Simd2Op::Uadalp);
            let narrow2 = matches!(
                op,
                Simd2Op::Xtn | Simd2Op::Sqxtn | Simd2Op::Uqxtn | Simd2Op::Sqxtun | Simd2Op::Fcvtn | Simd2Op::Fcvtxn
            ) && matches!(shape, Shape::Vector(a) if a.q);
            let fp = matches!(
                op,
                Simd2Op::Fcvtn
                    | Simd2Op::Fcvtxn
                    | Simd2Op::Fcvtl
                    | Simd2Op::Frint(_)
                    | Simd2Op::FcvtInt { .. }
                    | Simd2Op::Scvtf
                    | Simd2Op::Ucvtf
                    | Simd2Op::Frecpe
                    | Simd2Op::Frsqrte
                    | Simd2Op::Frecpx
                    | Simd2Op::Fcmp0(_)
                    | Simd2Op::Fsqrt
            );
            let sat = matches!(
                op,
                Simd2Op::Suqadd
                    | Simd2Op::Usqadd
                    | Simd2Op::Sqabs
                    | Simd2Op::Sqneg
                    | Simd2Op::Sqxtn
                    | Simd2Op::Uqxtn
                    | Simd2Op::Sqxtun
            );
            let mut r = v(rn);
            if acc || narrow2 {
                r |= v(rd);
            }
            if fp {
                r |= FPCR;
            }
            if sat {
                r |= FPSR;
            }
            (r, v(rd))
        }
        Insn::SimdAcross { op, rd, rn, .. } => {
            let fp = matches!(op, AcrossOp::Fmaxnmv | AcrossOp::Fminnmv | AcrossOp::Fmaxv | AcrossOp::Fminv);
            (v(rn) | if fp { FPCR } else { 0 }, v(rd))
        }
        Insn::SimdPairwise { op, rd, rn, .. } => {
            let fp = !matches!(op, PairwiseOp::Addp);
            (v(rn) | if fp { FPCR } else { 0 }, v(rd))
        }
        Insn::SimdShift { op, shape, rd, rn, .. } => {
            let fp = matches!(op, ShiftOp::Scvtf | ShiftOp::Ucvtf | ShiftOp::Fcvtzs | ShiftOp::Fcvtzu);
            if fp && shape.size() == Size(1) {
                return (ALL, 0);
            }
            let acc = matches!(
                op,
                ShiftOp::Ssra | ShiftOp::Usra | ShiftOp::Srsra | ShiftOp::Ursra | ShiftOp::Sri | ShiftOp::Sli
            );
            let narrow2 = op.narrows() && matches!(shape, Shape::Vector(a) if a.q);
            let sat = matches!(
                op,
                ShiftOp::Sqshlu
                    | ShiftOp::Sqshl
                    | ShiftOp::Uqshl
                    | ShiftOp::Sqshrun
                    | ShiftOp::Sqrshrun
                    | ShiftOp::Sqshrn
                    | ShiftOp::Uqshrn
                    | ShiftOp::Sqrshrn
                    | ShiftOp::Uqrshrn
            );
            let mut r = v(rn);
            if acc || narrow2 {
                r |= v(rd);
            }
            if fp {
                r |= FPCR;
            }
            if sat {
                r |= FPSR;
            }
            (r, v(rd))
        }
        Insn::SimdElem { op, shape, rd, rn, rm, .. } => {
            if shape.size() == Size(1) && matches!(op, ElemOp::Fmla | ElemOp::Fmls) {
                return (ALL, 0);
            }
            let acc = matches!(
                op,
                ElemOp::Fmla
                    | ElemOp::Fmls
                    | ElemOp::Mla
                    | ElemOp::Mls
                    | ElemOp::Smlal
                    | ElemOp::Umlal
                    | ElemOp::Smlsl
                    | ElemOp::Umlsl
                    | ElemOp::Sqdmlal
                    | ElemOp::Sqdmlsl
                    | ElemOp::Sqrdmlah
                    | ElemOp::Sqrdmlsh
                    | ElemOp::Sdot
                    | ElemOp::Udot
            );
            let fp = matches!(op, ElemOp::Fmla | ElemOp::Fmls | ElemOp::Fmul | ElemOp::Fmulx);
            let sat = matches!(
                op,
                ElemOp::Sqdmlal
                    | ElemOp::Sqdmlsl
                    | ElemOp::Sqdmull
                    | ElemOp::Sqdmulh
                    | ElemOp::Sqrdmulh
                    | ElemOp::Sqrdmlah
                    | ElemOp::Sqrdmlsh
            );
            let mut r = v(rn) | v(rm);
            if acc {
                r |= v(rd);
            }
            if fp {
                r |= FPCR;
            }
            if sat {
                r |= FPSR;
            }
            (r, v(rd))
        }
        Insn::SimdPermute { rd, rn, rm, .. } | Insn::SimdExt { rd, rn, rm, .. } => (v(rn) | v(rm), v(rd)),
        Insn::SimdTable { tbx, regs, rd, rn, rm, .. } => {
            let mut r = v(rm) | if tbx { v(rd) } else { 0 };
            for k in 0..regs {
                r |= v(rn.plus(k));
            }
            (r, v(rd))
        }
        Insn::SimdDupElem { rd, rn, .. } => (v(rn), v(rd)),
        Insn::SimdDupGen { rd, rn, .. } => (x(rn), v(rd)),
        Insn::SimdInsElem { rd, rn, .. } => (v(rd) | v(rn), v(rd)),
        Insn::SimdInsGen { rd, rn, .. } => (v(rd) | x(rn), v(rd)),
        Insn::SimdMovToGen { rd, rn, .. } => (v(rn), x(rd)),
        Insn::SimdModImm { imm, rd } => {
            (if matches!(imm.op, ModImmOp::Orr | ModImmOp::Bic) { v(rd) } else { 0 }, v(rd))
        }
        Insn::Aes { op, rd, rn } => (v(rn) | if matches!(op, AesOp::Aese | AesOp::Aesd) { v(rd) } else { 0 }, v(rd)),
        Insn::Sha3 { rd, rn, rm, .. } => (v(rd) | v(rn) | v(rm), v(rd)),
        Insn::Sha2 { op, rd, rn } => (v(rn) | if !matches!(op, Sha2Op::Sha1h) { v(rd) } else { 0 }, v(rd)),

        // ---- Advanced SIMD loads and stores
        Insn::SimdLdSt { load, what, rt, rn, post } => {
            let base_r = xsp(rn)
                | match post {
                    Some(PostIndex::Reg(rm)) => x(rm),
                    _ => 0,
                };
            let base_w = if post.is_some() { xsp(rn) } else { 0 };
            let mut vs = 0u128;
            for k in 0..what.regs() {
                vs |= v(rt.plus(k));
            }
            if load {
                let lane_r = if matches!(what, Structure::Lane { .. }) { vs } else { 0 };
                (base_r | lane_r, base_w | vs)
            } else {
                (base_r | vs, base_w)
            }
        }

        // ---- control-flow instructions handled by build_fn_summary directly
        Insn::B { .. }
        | Insn::BCond { .. }
        | Insn::Cbz { .. }
        | Insn::Tbz { .. }
        | Insn::BranchReg { .. }
        | Insn::Svc { .. }
        | Insn::Hvc { .. }
        | Insn::Smc { .. }
        | Insn::Brk { .. }
        | Insn::Hlt { .. }
        | Insn::Dcps { .. }
        | Insn::Udf { .. } => (ALL, 0),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use mir::{Function, Op, Term};

    /// Compare `a64_locs(&insn)` against the exact `Op::Get` / `Op::Set` emitted by `sem::lower(&insn)` across
    /// thousands of decoded A64 instructions (pseudorandom + targeted families), verifying the soundness contract:
    ///   - every `Op::Get(loc)` before a `Set(loc)` in `sem::lower` is in `may_read`
    ///   - every bit in `must_write` is unconditionally written by `Op::Set(loc, _)` in `sem::lower`
    ///   - any `sem::lower` error (`Undefined` / `Unsupported`) is treated as trapping `(ALL, 0)` by `a64_locs`
    #[test]
    fn a64_locs_is_sound_against_sem_lower() {
        let mut tested = 0usize;
        let mut state = 0x9E37_79B9_7F4A_7C15u64;
        let mut next = || -> u32 {
            state ^= state << 13;
            state ^= state >> 7;
            state ^= state << 17;
            state as u32
        };

        // Sweep 200,000 random 32-bit words covering every A64 encoding group, plus targeted tricky instructions.
        let targeted: &[u32] = &[
            0x9100_03FF, // add sp, sp, #0
            0xB100_03FF, // adds xzr, sp, #0
            0x9240_003F, // and sp, x1, #1
            0xF240_003F, // ands xzr, x1, #1
            0xF280_0020, // movk x0, #1
            0xB340_0020, // bfm x0, x1, #0, #0
            0x1A82_0020, // csel w0, w1, w2, eq
            0xBA42_0020, // ccmp w1, w2, #0, eq
            0xD500_401F, // cfinv
            0xD50B_7420, // dc zva, x0
            0xD53B_4200, // mrs x0, nzcv
            0xD51B_4200, // msr nzcv, x0
            0xD53B_4400, // mrs x0, fpcr
            0xD51B_4400, // msr fpcr, x0
            0xD53B_4420, // mrs x0, fpsr
            0xD51B_4420, // msr fpsr, x0
            0xD53B_D040, // mrs x0, tpidr_el0
            0xD51B_D040, // msr tpidr_el0, x0
            0xD53B_D060, // mrs x0, tpidrro_el0
            0x9E67_0020, // fmov d0, x1
            0x9EAF_0020, // fmov v0.d[1], x1
            0x9EAE_0001, // fmov x1, v0.d[1]
            0x4E22_1C20, // bsl v0.16b, v1.16b, v2.16b
            0x4E22_0C20, // sqadd v0.16b, v1.16b, v2.16b
            0x4E04_1C20, // ins v0.s[0], w1
            0x6E04_0420, // ins v0.s[0], v1.s[0]
            0x4D40_8420, // ld1 {v0.s}[0], [x1]
            0x4C40_7020, // ld1 {v0.4s}, [x1]
            0x0F00_1400, // orr v0.2s, #0
            0x4E28_4820, // aese v0.16b, v1.16b
            0x5E02_0020, // sha1c q0, s1, v2.4s
            0x5E28_0820, // sha1h s0, s1
            0x5E28_2820, // sha256su0 v0.4s, v1.4s
            0xBA00_0400, // rmif x0, #0, #0
            0x3A00_082D, // setf8 w1
        ];

        for word in targeted.iter().copied().chain((0..200_000).map(|_| next())) {
            let Some(insn) = a64::decode(word) else {
                continue;
            };
            if insn.flow() != Flow::Next {
                continue;
            }
            let (may_read, must_write) = a64_locs(&insn);
            let mut f = Function::new(0x1000);
            let b = f.start;
            match sem::lower(&mut f, b, 0x1000, &insn) {
                Ok(()) => {
                    f.terminate(b, Term::Return);
                    let mut sem_reads = 0u128;
                    let mut sem_writes = 0u128;
                    for &v in &f.block(b).insts {
                        match f.inst(v).op {
                            Op::Get(loc) => {
                                if sem_writes & loc.bit() == 0 {
                                    sem_reads |= loc.bit();
                                }
                            }
                            Op::Set(loc, _) => sem_writes |= loc.bit(),
                            _ => {}
                        }
                    }
                    assert_eq!(
                        sem_reads & !may_read,
                        0,
                        "a64_locs missed reads for {insn} (word {word:#010x}): sem={:?} may_read={:?}",
                        Loc::from_bits(sem_reads),
                        Loc::from_bits(may_read)
                    );
                    assert_eq!(
                        must_write & !sem_writes,
                        0,
                        "a64_locs over-claimed must_write for {insn} (word {word:#010x}): must_write={:?} sem={:?}",
                        Loc::from_bits(must_write),
                        Loc::from_bits(sem_writes)
                    );
                    tested += 1;
                }
                Err(_) => {
                    assert_eq!(
                        (may_read, must_write),
                        (ALL, 0),
                        "a64_locs did not mark trapping/unsupported {insn} (word {word:#010x}) as (ALL, 0)"
                    );
                }
            }
        }
        assert!(tested > 10_000, "expected >10k decoded Flow::Next instructions, got {tested}");
    }

    #[test]
    fn whole_liveness_tracks_outlined_helper_and_leaf_calls() {
        // Synthetic image with three functions:
        //   0x1000 (caller): sets X9 = 5, calls outlined helper 0x1020, branches on Z flag, sets X0, calls leaf 0x1040, returns.
        //   0x1020 (outlined helper): subs xzr, x9, #5 (reads X9, writes NZCV), ret.
        //   0x1040 (leaf): add x0, x0, #1 (reads X0, writes X0), ret.
        let base = 0x1000u64;
        let mut mem = vec![0u8; 0x100];
        let put = |mem: &mut [u8], pc: u64, words: &[u32]| {
            for (k, &w) in words.iter().enumerate() {
                let off = (pc - base) as usize + 4 * k;
                mem[off..off + 4].copy_from_slice(&w.to_le_bytes());
            }
        };
        put(
            &mut mem,
            0x1000,
            &[
                0xD280_00A9, // movz x9, #5
                0x9400_0007, // bl 0x1020
                0x5400_0040, // b.eq +8 (0x1010)
                0xD280_0020, // movz x0, #1
                0x9400_000C, // bl 0x1040
                0xD65F_03C0, // ret
            ],
        );
        put(
            &mut mem,
            0x1020,
            &[
                0xF100_153F, // subs xzr, x9, #5
                0xD65F_03C0, // ret
            ],
        );
        put(
            &mut mem,
            0x1040,
            &[
                0x9100_0400, // add x0, x0, #1
                0xD65F_03C0, // ret
            ],
        );
        let img = Image::new(
            base,
            mem,
            vec![image::Module {
                name: "main".into(),
                base,
                size: 0x100,
                build_id: String::new(),
                segments: vec![image::Segment { name: ".text".into(), addr: base, size: 0x100 }],
            }],
        )
        .unwrap();
        let mut plan = Plan { base, code: std::iter::once(base..base + 0x100).collect(), ..Plan::default() };
        for &(entry, pcs) in &[
            (0x1000u64, &[0x1000u64, 0x1004, 0x1008, 0x100C, 0x1010, 0x1014][..]),
            (0x1020u64, &[0x1020, 0x1024][..]),
            (0x1040u64, &[0x1040, 0x1044][..]),
        ] {
            plan.entries.insert(entry);
            plan.functions.insert(entry, cfg::plan::Function::from_pcs(pcs.iter().copied(), BTreeSet::new()));
        }
        let wl = WholeLiveness::compute(&img, &plan, &Edits::default(), &BTreeMap::new(), true, 1);
        // Outlined helper 0x1020: reads X9, does not read X30; ret_live includes Flag::Z (from caller's b.eq)!
        let helper = wl.callee(0x1020);
        assert_ne!(helper.reads & Loc::X(9).bit(), 0, "outlined helper reads X9");
        assert_eq!(helper.reads & Loc::X(30).bit(), 0, "outlined helper does not read X30");
        assert_ne!(wl.for_function(0x1020).ret_live & FLAG_Z, 0, "outlined helper returns Z flag for caller");
        // Leaf 0x1040: reads ONLY X0; overwrites X0; does not read X30 or X9; ret_live drops X9, X30, NZCV!
        let leaf = wl.callee(0x1040);
        assert_eq!(leaf.reads, Loc::X(0).bit(), "leaf reads only X0: {:?}", Loc::from_bits(leaf.reads));
        assert_eq!(leaf.may_preserve & Loc::X(0).bit(), 0, "leaf overwrites X0");
        let leaf_ret = wl.for_function(0x1040).ret_live;
        assert_eq!(leaf_ret & (Loc::X(9).bit() | Loc::X(30).bit() | NZCV), 0, "leaf drops dead scratch/flags on RET");
        // Caller 0x1000's cache key includes both direct callees.
        let mut k = String::new();
        wl.key_text(0x1000, &mut k);
        assert!(k.contains("1020:") && k.contains("1040:"), "cache key holds direct callees: {k}");
    }
}
