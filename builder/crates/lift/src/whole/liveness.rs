//! Whole-program register liveness over the discovered call graph, so that [`passes::simplify_with`] and
//! [`llvm::Module::add_with_liveness`] drop dead writes, dead context spills, and phantom entry reloads of registers
//! and flags nothing reads.
//!
//! For every discovered function `f`, three monotone analyses compute:
//!
//! 1. `may_preserve[f]`: locations that may reach a return of `f` from its entry without being overwritten.
//! 2. `reads[f]`: locations `f` (or its transitive callees) may read before writing.
//! 3. `ret_live[f]`: locations a caller of `f` may read after `f` returns.
//!
//! Each runs to its least fixed point on a worklist ([`solve`]): a function is evaluated again only when a value it
//! reads has grown, on the lift's workers, with no cap on the rounds (a value only grows, within 72 bits, so it ends).
//! The callee summaries code generation uses ([`WholeLiveness::callee`]) are the solved values, and the functions whose
//! callers see every location read and kept ([`CalleeSummary::ALL`]: edited and mod-switched functions, setjmp owners,
//! host hooks that are discovered functions) have that value in the fixed points too: no caller is solved against a
//! narrower contract than the one its code is generated with.
//!
//! What crosses each boundary:
//! - **Direct calls and tail calls** (a BL, a B or a jump table's case into another entry, a PLT stub's jump, a
//!   devirtualised BLR's usual target on a hit, a setjmp owner's resume entries for its caller): exact, both ways. A
//!   caller's live-after set reaches the callee's `ret_live`, and the callee's `reads` and `may_preserve` reach the
//!   caller, so `-moutline` helpers and hand-written code that pass scratch registers or flags keep them.
//! - **Edited and mod-switched functions** are lifted with every location live ([`Liveness::all_with_kept`]). Their
//!   callers see them read and keep everything, and every function their lifted code may call or tail call (in each of
//!   their versions, and through their edits' gotos and labels: [`emitted_targets`]) gives back every location, seeded
//!   before solving so that the demand reaches those functions' own calls and tail calls too.
//! - **Indirect boundaries** (a BLR's target on a miss or with no usual one, a BR that is no table, a jump table's
//!   runtime fallback for a target outside its cases, the host's calls into guest code): the AAPCS64 contract. The
//!   target reads [`HOST_ABI_READS`] and gives back [`HOST_ABI_RET`]; the caller keeps whatever the target may leave
//!   untouched. The game's compiler never reaches a non-AAPCS64 helper through a register, and `Options::callee_saved`
//!   already assumes the convention's callee-saved registers at every call; an edit at the entry of a function reached
//!   only that way, or after such a call, sees the locations the convention defines there.
//! - **SVCs and host functions at guest addresses** read [`HOST_ABI_READS`]: the host reads the arguments, X30, SP and
//!   the callee-saved registers, never X9 to X18, a flag or V16 to V31. A trap reads nothing more: what the crash path
//!   records of a caller's scratch register that the faulting code never reads may be stale, as a register held in a
//!   host register already is at a host fault. `--sync-all-at-calls` turns the analysis off, for exact registers there.
//!
//! Soundness invariants:
//! - Every instruction's `(may_read, must_write)` over-approximates reads and under-approximates writes relative to
//!   [`sem::lower`] (verified by unit tests across all instruction families).
//! - Callee-saved locations (`X19..X29`, `SP`) are always kept in `ret_live` so a callee that saves and restores them
//!   always flushes the restored values on `RET`, while callers skip spilling them across callees that never read them.
//! - System state (`TPIDR_EL0`, `TPIDRRO_EL0`, `FPCR`, `FPSR`) is always kept in `ret_live` and `HOST_ABI_READS`.

use crate::switch::Version;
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
use std::sync::atomic::{AtomicBool, AtomicU64, AtomicUsize, Ordering};
use std::sync::{Mutex, PoisonError};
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
        let jobs = jobs.max(1);
        let entries: Vec<u64> = plan.functions.keys().copied().collect();
        let n = entries.len();
        let index: HashMap<u64, u32> = entries.iter().enumerate().map(|(i, &e)| (e, i as u32)).collect();

        // Functions with edits or mod switches are lifted conservatively (every location live in their own code).
        let mut conservative: BTreeSet<u64> = edits.functions.keys().copied().collect();
        conservative.extend(switched.keys().copied());
        let lifted_all: Vec<bool> = entries.iter().map(|e| conservative.contains(e)).collect();
        // (their callers, and those of setjmp owners and of host hooks that are discovered functions, see every
        // location read and kept, CalleeSummary::ALL: in the fixed points as in the code, so these are never evaluated)
        let opaque: Vec<bool> = entries
            .iter()
            .zip(&lifted_all)
            .map(|(e, &all)| all || plan.hooks.contains_key(e) || plan.setjmp_owners.contains_key(e))
            .collect();

        // Phase 1: build compact per-function CFG summaries in parallel.
        let per = n.div_ceil(jobs).max(1);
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

        // Who reads each function's `may_preserve` and `reads`: its callers (direct, tail, a BLR's usual target).
        let mut callers: Vec<Vec<u32>> = vec![Vec::new(); n];
        for (i, f) in fns.iter().enumerate() {
            if !opaque[i] {
                for c in f.callees() {
                    callers[c as usize].push(i as u32);
                }
            }
        }
        let evaluated: Vec<u32> = (0..n as u32).filter(|&i| !opaque[i as usize]).collect();
        let seeds = || -> Vec<Bits> { opaque.iter().map(|&o| Bits::new(if o { ALL } else { 0 })).collect() };

        // Phase 2: may_preserve[f] (forward MAY-not-written from entry to a return).
        let mp = seeds();
        let mp_evals =
            solve(&mp, jobs, evaluated.clone(), Requeue::Callers(&callers), &|i: usize, out: &mut Vec<(u32, u128)>| {
                out.push((i as u32, eval_may_preserve(&fns[i], &|j: usize| mp[j].get())));
            });
        let may_preserve: Vec<u128> = mp.iter().map(Bits::get).collect();

        // Phase 3: reads[f] across direct calls and tails (indirect BLR/BR targets read `blr_reads`, AAPCS64's
        // arguments, matching `Options::callee_saved`, while direct BL/B calls track exact non-AAPCS64 outlined
        // helpers).
        let blr_reads = HOST_ABI_READS;
        let rd = seeds();
        let reads_evals =
            solve(&rd, jobs, evaluated, Requeue::Callers(&callers), &|i: usize, out: &mut Vec<(u32, u128)>| {
                let live = backward(&fns[i], 0, &|j: usize| rd[j].get(), &|j: usize| may_preserve[j], blr_reads);
                out.push((i as u32, live.first().copied().unwrap_or(0) & VALID_MASK));
            });
        let reads: Vec<u128> = rd.iter().map(Bits::get).collect();

        // Phase 4: ret_live[f], pushed from each function to its callees and tail calls. Every function starts with
        // HOST_ABI_RET (AAPCS64 return + callee-saved registers, what indirect and host callers read); the opaque
        // ones, and every function the conservatively lifted ones may call or tail call, start with everything, before
        // solving, so that demand reaches their own callees and tails too.
        let mut ret_seed: Vec<u128> = opaque.iter().map(|&o| if o { ALL } else { HOST_ABI_RET }).collect();
        for (i, &e) in entries.iter().enumerate() {
            if lifted_all[i] {
                for t in emitted_targets(image, plan, edits, switched.get(&e), &index, e) {
                    ret_seed[t as usize] = ALL;
                }
            }
        }
        let gives_all = ret_seed.iter().filter(|&&r| r == ALL).count();
        let rl: Vec<Bits> = ret_seed.into_iter().map(Bits::new).collect();
        // (a conservatively lifted function pushes nothing: every function it may call or tail call has everything)
        let pushers: Vec<u32> = (0..n as u32).filter(|&i| !lifted_all[i as usize]).collect();
        let ret_evals = solve(&rl, jobs, pushers, Requeue::Itself, &|i: usize, out: &mut Vec<(u32, u128)>| {
            eval_ret_live(&fns[i], rl[i].get(), &reads, &may_preserve, blr_reads, out);
        });
        let ret_live: Vec<u128> = rl.iter().map(|r| (r.get() & VALID_MASK) | KEPT | SYS_STATE).collect();

        // Final direct-callee summaries: the solved values (opaque functions' are everything, as solved).
        let summaries: Vec<CalleeSummary> = (0..n)
            .map(|i| {
                if opaque[i] {
                    CalleeSummary::ALL
                } else {
                    CalleeSummary { reads: reads[i] & VALID_MASK, may_preserve: may_preserve[i] & VALID_MASK }
                }
            })
            .collect();

        let avg_reads = summaries.iter().map(|s| (s.reads & VALID_MASK).count_ones() as f64).sum::<f64>() / n as f64;
        let avg_ret = ret_live.iter().map(|r| r.count_ones() as f64).sum::<f64>() / n as f64;
        let abi_ret_count = ret_live.iter().filter(|&&r| r == HOST_ABI_RET).count();
        let summary_line = format!(
            "lift: whole-program liveness for {n} functions ({} conservative, {gives_all} giving back every location \
             before solving): avg reads {avg_reads:.1}/72, avg ret_live {avg_ret:.1}/72 ({abi_ret_count} at ABI ret), \
             blr_reads {}/72 [evaluations {mp_evals}/{reads_evals}/{ret_evals}] ({:.2} s)",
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

// ---- the worklist ----

/// A location set that workers grow at once: two halves, each only ever or-ed into. A read between another worker's
/// updates of the two halves sees part of the new value, a subset of it: enough for a monotone analysis, as the worker
/// that grew it queues the readers again after both.
struct Bits([AtomicU64; 2]);

impl Bits {
    fn new(v: u128) -> Bits {
        Bits([AtomicU64::new(v as u64), AtomicU64::new((v >> 64) as u64)])
    }

    fn get(&self) -> u128 {
        u128::from(self.0[0].load(Ordering::SeqCst)) | (u128::from(self.0[1].load(Ordering::SeqCst)) << 64)
    }

    /// `v` or-ed in; whether that grew it.
    fn grow(&self, v: u128) -> bool {
        let mut grew = false;
        for (half, bits) in self.0.iter().zip([v as u64, (v >> 64) as u64]) {
            if bits != 0 && half.load(Ordering::SeqCst) & bits != bits {
                grew |= half.fetch_or(bits, Ordering::SeqCst) & bits != bits;
            }
        }
        grew
    }
}

/// Which functions to evaluate again when a function's value grows.
#[derive(Clone, Copy)]
enum Requeue<'a> {
    /// Those that read it, its callers (`may_preserve`, `reads`: pulled from the callees).
    Callers(&'a [Vec<u32>]),
    /// The function itself, which passes its value on to its callees and tail calls (`ret_live`: pushed to them).
    Itself,
}

/// How many queued functions a worker takes at once.
const BATCH: usize = 256;

/// Runs a monotone analysis to its least fixed point on `jobs` workers (started once for the whole run): `eval(i, out)`
/// evaluates function `i` against the current `values` and lists `(j, bits)` to or into `values[j]`. Each function of
/// `start` is evaluated, and a function again whenever a value it reads (as `requeue` says) grows after its evaluation
/// began, so nothing is evaluated against a value that later changed. A value only grows, within 72 bits, so this ends
/// without a cap, and in any order it ends at the same values. How many evaluations it took.
fn solve<E>(values: &[Bits], jobs: usize, start: Vec<u32>, requeue: Requeue<'_>, eval: &E) -> usize
where
    E: Fn(usize, &mut Vec<(u32, u128)>) + Sync,
{
    let queued: Vec<AtomicBool> = (0..values.len()).map(|_| AtomicBool::new(false)).collect();
    for &i in &start {
        queued[i as usize].store(true, Ordering::SeqCst);
    }
    // (queued or being evaluated: a worker that finds the queue empty stops only once nothing is)
    let pending = AtomicUsize::new(start.len());
    let evaluations = AtomicUsize::new(0);
    let queue = Mutex::new(start);
    let work = || {
        let (mut updates, mut more) = (Vec::new(), Vec::new());
        let (mut done, mut idle) = (0usize, 0u32);
        loop {
            let batch = {
                let mut q = queue.lock().unwrap_or_else(PoisonError::into_inner);
                let keep = q.len().saturating_sub(BATCH);
                q.split_off(keep)
            };
            if batch.is_empty() {
                if pending.load(Ordering::SeqCst) == 0 {
                    break;
                }
                idle = idle.saturating_add(1);
                if idle < 64 {
                    std::hint::spin_loop();
                } else {
                    std::thread::yield_now();
                }
                continue;
            }
            idle = 0;
            for &i in &batch {
                // (cleared first: a value it reads that grows from here on queues it again)
                queued[i as usize].store(false, Ordering::SeqCst);
                updates.clear();
                eval(i as usize, &mut updates);
                done += 1;
                for &(j, bits) in &updates {
                    if !values[j as usize].grow(bits) {
                        continue;
                    }
                    let mut wake = |d: u32| {
                        if !queued[d as usize].swap(true, Ordering::SeqCst) {
                            more.push(d);
                        }
                    };
                    match requeue {
                        Requeue::Callers(callers) => callers[j as usize].iter().for_each(|&d| wake(d)),
                        Requeue::Itself => wake(j),
                    }
                }
            }
            if !more.is_empty() {
                pending.fetch_add(more.len(), Ordering::SeqCst);
                queue.lock().unwrap_or_else(PoisonError::into_inner).append(&mut more);
            }
            pending.fetch_sub(batch.len(), Ordering::SeqCst);
        }
        evaluations.fetch_add(done, Ordering::SeqCst);
    };
    if jobs <= 1 {
        work();
    } else {
        std::thread::scope(|sc| {
            for _ in 0..jobs {
                // (the closure holds shared references alone: each worker takes a copy)
                sc.spawn(work);
            }
        });
    }
    evaluations.into_inner()
}

// ---- compact per-function CFG summary ----

#[derive(Clone, Copy)]
enum Event {
    /// A straight-line run of instructions compressed into `(may_read_before_write, must_write)`.
    Step { uses: u128, kill: u128 },
    /// Direct `BL` to known function index (the lift's `Op::Call`).
    Call(u32),
    /// `BLR` (the lift's `Op::CallIndirect`), with its devirtualised usual target's index: a hit calls it directly, a
    /// miss goes through the site's cache to any function, or returns at once for a target of 0 (`a64_call_miss`).
    Blr(Option<u32>),
    /// `BL` to a setjmp owner (the lift's `Op::SetjmpCall`): it reads and may write every location; its return demand
    /// reaches the resume entries `FnSummary::resumes[from..to]`, which return in its place after a longjmp.
    Setjmp { from: u32, to: u32 },
    /// `SVC`, or `BL` to a host HLE hook that is no discovered function: reads `HOST_ABI_READS`, may preserve any
    /// location.
    HostCall,
    /// Direct call to an entry neither in `plan.functions` nor in `plan.hooks`, or a devirtualised BLR's usual target
    /// that is such an entry: reads every location (its summary is `CalleeSummary::ALL`).
    AllCall,
}

#[derive(Default)]
struct BlockSummary {
    events: Vec<Event>,
    succs: Vec<u32>,
    tails: Vec<u32>,
    has_hook_tail: bool,
    /// A tail call of an entry neither in `plan.functions` nor in `plan.hooks` (its summary is `CalleeSummary::ALL`).
    has_all_tail: bool,
    has_return: bool,
    /// An indirect jump: a BR that is no table, or a jump table's runtime fallback for a target outside its cases.
    has_indirect_jump: bool,
}

struct FnSummary {
    blocks: Vec<BlockSummary>,
    /// The resume entries of the setjmp owners it calls ([`Event::Setjmp`]).
    resumes: Vec<u32>,
}

impl FnSummary {
    /// The functions whose `reads` and `may_preserve` it reads: direct callees, tail calls, BLRs' usual targets.
    fn callees(&self) -> Vec<u32> {
        let mut out = Vec::new();
        for b in &self.blocks {
            out.extend(&b.tails);
            for ev in &b.events {
                match *ev {
                    Event::Call(c) | Event::Blr(Some(c)) => out.push(c),
                    _ => {}
                }
            }
        }
        out.sort_unstable();
        out.dedup();
        out
    }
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
        } else {
            b.has_all_tail = true;
        }
        return (FnSummary { blocks: vec![b], resumes: Vec::new() }, deps);
    }

    let Some(func) = plan.functions.get(&entry) else {
        return (FnSummary { blocks: Vec::new(), resumes: Vec::new() }, FnDeps::default());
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
    let mut resumes: Vec<u32> = Vec::new();
    let mut callee_set: BTreeSet<u64> = BTreeSet::new();
    let mut has_blr = false;

    // (as lift::Builder::transfer: a block of the function, a tail call of another entry, or a trap)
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
            } else {
                b.has_all_tail = true;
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
                    if let Some(owned) = plan.setjmp_owners.get(&t) {
                        let from = resumes.len() as u32;
                        resumes.extend(owned.iter().filter_map(|r| index.get(r).copied()));
                        blocks[bi].events.push(Event::Setjmp { from, to: resumes.len() as u32 });
                    } else if let Some(&ci) = index.get(&t) {
                        blocks[bi].events.push(Event::Call(ci));
                        callee_set.insert(t);
                    } else if plan.hooks.contains_key(&t) {
                        blocks[bi].events.push(Event::HostCall);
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
                // (as lift::Builder: the usual address's function, when it is an entry)
                let usual = plan.devirt.get(&pc).map(|&addr| plan.callee(addr)).filter(|c| plan.entries.contains(c));
                let ev = match usual {
                    None => Event::Blr(None),
                    Some(c) => match index.get(&c) {
                        Some(&ui) => {
                            callee_set.insert(c);
                            Event::Blr(Some(ui))
                        }
                        None if plan.hooks.contains_key(&c) => Event::Blr(None),
                        None => Event::AllCall,
                    },
                };
                blocks[bi].events.push(ev);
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
                }
                // (a table's switch goes on as an indirect jump for any other target: llvm's `Term::Switch` default)
                blocks[bi].has_indirect_jump = true;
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

    (FnSummary { blocks, resumes }, FnDeps { callees: callee_set.into_iter().collect(), has_blr })
}

/// The functions the lifted code of `entry`, a function the edits or the mods' switches change, may call or tail call,
/// as `Program::lift` resolves them (`Program::inputs` lists the same places): from its instructions as the image has
/// them, from each version's (`versions`: its words and jump tables), and through its edits' gotos and labels; with the
/// resume entries of any setjmp owner among them. Its edits' code may read any location after any of them returns.
fn emitted_targets(
    image: &Image,
    plan: &Plan,
    edits: &Edits,
    versions: Option<&Switched>,
    index: &HashMap<u64, u32>,
    entry: u64,
) -> BTreeSet<u32> {
    let mut out = BTreeSet::new();
    let Some(own) = plan.functions.get(&entry) else {
        return out;
    };
    let mut add = |f: u64| {
        if let Some(&i) = index.get(&f) {
            out.insert(i);
        }
        for r in plan.setjmp_owners.get(&f).into_iter().flatten() {
            if let Some(&i) = index.get(r) {
                out.insert(i);
            }
        }
    };
    let bodies = std::iter::once((own, None))
        .chain(versions.into_iter().flat_map(|s| &s.versions).map(|v: &Version| (&v.function, Some(v))));
    for (func, version) in bodies {
        let word =
            |pc: u64| version.and_then(|v| v.words.get(&pc).copied()).unwrap_or_else(|| image.insn(pc).unwrap_or(0));
        let table = |pc: u64| match version {
            Some(v) => v.jump_tables.get(&pc),
            None => plan.jump_tables.get(&pc),
        };
        let mut transfers: BTreeSet<u64> = BTreeSet::new();
        for pc in func.pcs() {
            transfers.insert(pc + 4);
            match a64::decode(word(pc)).map(|i| i.flow()) {
                Some(Flow::Jump { offset } | Flow::CondJump { offset }) => {
                    transfers.insert(pc.wrapping_add(offset as u64));
                }
                Some(Flow::Call { offset }) => {
                    let t = plan.callee(pc.wrapping_add(offset as u64));
                    if plan.entries.contains(&t) {
                        add(t);
                    }
                }
                Some(Flow::CallReg) => {
                    if let Some(&u) = plan.devirt.get(&pc) {
                        let c = plan.callee(u);
                        if plan.entries.contains(&c) {
                            add(c);
                        }
                    }
                }
                Some(Flow::JumpReg) => transfers.extend(table(pc).into_iter().flatten().copied()),
                _ => {}
            }
        }
        if let Some(e) = edits.functions.get(&entry) {
            transfers.extend(e.targets());
        }
        for t in transfers {
            if func.contains(t) && (!plan.entries.contains(&t) || t == entry) {
                continue;
            }
            if plan.entries.contains(&t) {
                add(plan.callee(t));
            }
        }
    }
    out
}

// ---- per-function evaluators ----

/// Forward MAY-not-written from block 0 to any Return / Tail / IndirectJump of `f`.
fn eval_may_preserve(f: &FnSummary, may_preserve: &impl Fn(usize) -> u128) -> u128 {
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
                    Event::Call(ci) => p &= may_preserve(ci as usize),
                    // (may preserve any location)
                    Event::Blr(_) | Event::Setjmp { .. } | Event::HostCall | Event::AllCall => {}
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
        if blk.has_return || blk.has_indirect_jump || blk.has_hook_tail || blk.has_all_tail {
            out |= p;
        }
        for &ti in &blk.tails {
            out |= p & may_preserve(ti as usize);
        }
    }
    out
}

/// Locations live where block `blk` leaves (its successors' `live_in`, its exits'), with `ret` live at a return.
fn block_exit(
    blk: &BlockSummary,
    ret: u128,
    live_in: &[u128],
    reads: &impl Fn(usize) -> u128,
    may_preserve: &impl Fn(usize) -> u128,
    blr_reads: u128,
) -> u128 {
    let mut live = 0u128;
    if blk.has_return {
        live |= ret;
    }
    if blk.has_indirect_jump {
        live |= blr_reads | ret;
    }
    if blk.has_hook_tail {
        live |= HOST_ABI_READS | ret;
    }
    if blk.has_all_tail {
        live = ALL;
    }
    for &s in &blk.succs {
        live |= live_in[s as usize];
    }
    for &ti in &blk.tails {
        let ti = ti as usize;
        live |= reads(ti) | (ret & may_preserve(ti));
    }
    live
}

/// Locations live before event `ev` when `live` are live after it (the lift's `Liveness::live_before_op`, with the
/// same callee summaries).
fn live_before(
    ev: Event,
    live: u128,
    reads: &impl Fn(usize) -> u128,
    may_preserve: &impl Fn(usize) -> u128,
    blr_reads: u128,
) -> u128 {
    match ev {
        Event::Step { uses, kill } => uses | (live & !kill),
        Event::Call(ci) => {
            let ci = ci as usize;
            (live & KEPT) | reads(ci) | ((live & !KEPT) & may_preserve(ci))
        }
        Event::Blr(usual) => live | blr_reads | usual.map_or(0, |u| reads(u as usize)),
        Event::HostCall => live | HOST_ABI_READS,
        // (a setjmp owner's call reads and may write everything, `Op::SetjmpCall`; so does an unknown callee)
        Event::Setjmp { .. } | Event::AllCall => ALL,
    }
}

/// Backward liveness of `f` with `ret` live at its returns: each block's live-in. With `ret` 0, block 0's is what `f`
/// reads before writing (`reads[f]`; what a return passes on is the caller's `may_preserve` side).
fn backward(
    f: &FnSummary,
    ret: u128,
    reads: &impl Fn(usize) -> u128,
    may_preserve: &impl Fn(usize) -> u128,
    blr_reads: u128,
) -> Vec<u128> {
    let nb = f.blocks.len();
    let mut live_in = vec![0u128; nb];
    let mut changed = true;
    while changed {
        changed = false;
        for b in (0..nb).rev() {
            let blk = &f.blocks[b];
            let mut live = block_exit(blk, ret, &live_in, reads, may_preserve, blr_reads);
            for &ev in blk.events.iter().rev() {
                live = live_before(ev, live, reads, may_preserve, blr_reads);
            }
            if live != live_in[b] {
                live_in[b] = live;
                changed = true;
            }
        }
    }
    live_in
}

/// `ret_live` pushed on from `f` (its own being `ret_live`): to each tail call its own, to each direct callee, BLR's
/// usual target and setjmp owner's resume entry what is live after the call.
fn eval_ret_live(
    f: &FnSummary,
    ret_live: u128,
    reads: &[u128],
    may_preserve: &[u128],
    blr_reads: u128,
    callee_updates: &mut Vec<(u32, u128)>,
) {
    let reads = |i: usize| reads[i];
    let may_preserve = |i: usize| may_preserve[i];
    let ret_non_kept = ret_live & !KEPT;
    let live_in = backward(f, ret_non_kept, &reads, &may_preserve, blr_reads);
    for blk in &f.blocks {
        for &ti in &blk.tails {
            callee_updates.push((ti, ret_live & VALID_MASK));
        }
        let mut live = block_exit(blk, ret_non_kept, &live_in, &reads, &may_preserve, blr_reads);
        for &ev in blk.events.iter().rev() {
            let after = live & !KEPT & VALID_MASK;
            if after != 0 {
                match ev {
                    Event::Call(ci) | Event::Blr(Some(ci)) => callee_updates.push((ci, after)),
                    Event::Setjmp { from, to } => {
                        for &r in &f.resumes[from as usize..to as usize] {
                            callee_updates.push((r, after));
                        }
                    }
                    _ => {}
                }
            }
            live = live_before(ev, live, &reads, &may_preserve, blr_reads);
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

    // ---- the boundaries the review of #3592 found unsound (L1 to L7) ----

    const BASE: u64 = 0x1000;
    const SIZE: u64 = 0x2000;
    const RET: u32 = 0xD65F_03C0;
    const BEQ_8: u32 = 0x5400_0040; // b.eq .+8
    const CMP_X0_0: u32 = 0xF100_001F; // cmp x0, #0 (writes NZCV)
    const CMP_X9_5: u32 = 0xF100_153F; // cmp x9, #5 (reads X9, writes NZCV)
    const BLR_X8: u32 = 0xD63F_0100;

    fn movz(rd: u32, imm: u32) -> u32 {
        0xD280_0000 | (imm << 5) | rd
    }

    fn b_to(from: u64, to: u64) -> u32 {
        0x1400_0000 | ((to.wrapping_sub(from) >> 2) as u32 & 0x03FF_FFFF)
    }

    fn bl_to(from: u64, to: u64) -> u32 {
        0x9400_0000 | ((to.wrapping_sub(from) >> 2) as u32 & 0x03FF_FFFF)
    }

    /// An image of these functions (each its entry and its words) and its plan: each an entry and a function of its
    /// words' addresses.
    fn program(funcs: &[(u64, Vec<u32>)]) -> (Image, Plan) {
        let mut mem = vec![0u8; SIZE as usize];
        let mut plan = Plan { base: BASE, code: std::iter::once(BASE..BASE + SIZE).collect(), ..Plan::default() };
        for (entry, words) in funcs {
            for (k, w) in words.iter().enumerate() {
                let off = (entry - BASE) as usize + 4 * k;
                mem[off..off + 4].copy_from_slice(&w.to_le_bytes());
            }
            plan.entries.insert(*entry);
            let pcs = (0..words.len() as u64).map(|k| entry + 4 * k);
            plan.functions.insert(*entry, cfg::plan::Function::from_pcs(pcs, BTreeSet::new()));
        }
        let segments = vec![image::Segment { name: ".text".into(), addr: BASE, size: SIZE }];
        let module = image::Module { name: "main".into(), base: BASE, size: SIZE, build_id: String::new(), segments };
        (Image::new(BASE, mem, vec![module]).unwrap(), plan)
    }

    fn edited(entries: &[(u64, ::edits::FunctionEdits)]) -> Edits {
        Edits { functions: entries.iter().cloned().collect(), ..Edits::default() }
    }

    /// The locations `entry`'s lifted code still writes after [`passes::simplify_with`] under `wl`'s view of it.
    fn writes(img: &Image, plan: &Plan, wl: &WholeLiveness, entry: u64) -> BTreeSet<Loc> {
        let no_edits = ::edits::Edits::new();
        let mut f = crate::Program::new(img, plan, &no_edits).lift(entry).expect("a function").body;
        passes::simplify_with(&mut f, &wl.for_function(entry));
        f.verify().unwrap();
        let mut out = BTreeSet::new();
        for (_, b) in f.blocks() {
            for &v in &b.insts {
                if let Op::Set(loc, _) = f.inst(v).op {
                    out.insert(loc);
                }
            }
        }
        out
    }

    /// L1: a call chain longer than the old 64 rounds. P sets X0 and X9 and calls F0, which tail calls F1, ... F100;
    /// F100 reads X9, writes the flags and returns with X0 untouched; P branches on Z after the call. Each of the three
    /// analyses carries its bit one hop of the chain per round, so a cap of 64 rounds left P's writes of X0 and X9 and
    /// F100's flag write out. Solved to the end, on one worker or eight, they stay, with the same summaries.
    #[test]
    fn a_call_chain_longer_than_64_hops_is_solved_to_the_end() {
        const P: u64 = 0x1000;
        const CHAIN: u64 = 0x1100;
        const HOPS: u64 = 100;
        let f = |k: u64| CHAIN + 4 * k;
        let mut funcs = vec![(P, vec![movz(0, 1), movz(9, 5), bl_to(P + 8, f(0)), BEQ_8, RET, RET])];
        for k in 0..HOPS {
            funcs.push((f(k), vec![b_to(f(k), f(k + 1))]));
        }
        funcs.push((f(HOPS), vec![CMP_X9_5, RET]));
        let (img, plan) = program(&funcs);
        let wl = WholeLiveness::compute(&img, &plan, &Edits::default(), &BTreeMap::new(), true, 1);
        let head = wl.callee(f(0));
        assert_ne!(head.may_preserve & Loc::X(0).bit(), 0, "X0 passes the whole chain untouched");
        assert_ne!(head.reads & Loc::X(9).bit(), 0, "the chain's last function reads X9");
        assert_ne!(wl.for_function(f(HOPS)).ret_live & FLAG_Z, 0, "P branches on the last function's Z");
        let p = writes(&img, &plan, &wl, P);
        assert!(p.contains(&Loc::X(0)) && p.contains(&Loc::X(9)), "P keeps X0 and X9 for the chain: {p:?}");
        assert!(writes(&img, &plan, &wl, f(HOPS)).contains(&Loc::Flag(mir::Flag::Z)), "the chain's end keeps Z");

        let parallel = WholeLiveness::compute(&img, &plan, &Edits::default(), &BTreeMap::new(), true, 8);
        assert_eq!(parallel.summaries, wl.summaries, "the same summaries on eight workers");
        assert_eq!(parallel.ret_live, wl.ret_live, "the same ret_live on eight workers");
    }

    /// L2: P sets X9 and calls A, which tail calls E, a function with an entry edit that reads X9 (its own code reads
    /// nothing). E reads everything for its callers in the code, so in the fixed point too: A reads X9, and P keeps it.
    #[test]
    fn an_edited_callee_behind_a_forwarding_function_keeps_its_callers_writes() {
        const P: u64 = 0x1000;
        const A: u64 = 0x1100;
        const E: u64 = 0x1200;
        let (img, plan) =
            program(&[(P, vec![movz(9, 5), bl_to(P + 4, A), RET]), (A, vec![b_to(A, E)]), (E, vec![RET])]);
        let reads_x9 = ::edits::Stmt::Set(Loc::X(0), ::edits::Expr::Reg(Loc::X(9)));
        let edits = edited(&[(E, ::edits::FunctionEdits { entry: vec![reads_x9], ..Default::default() })]);
        let wl = WholeLiveness::compute(&img, &plan, &edits, &BTreeMap::new(), true, 1);
        assert_eq!(wl.callee(E), CalleeSummary::ALL);
        assert_ne!(wl.callee(A).reads & Loc::X(9).bit(), 0, "A forwards to an edited function: it reads X9");
        assert!(writes(&img, &plan, &wl, P).contains(&Loc::X(9)), "P keeps X9 for E's entry edit");
    }

    /// L3: C is edited after its call of A (its edit reads X9); A calls B, which writes X9 and returns, and A returns
    /// with B's X9. A gives back everything (a direct callee of an edited function) before solving, so the demand
    /// reaches B: B keeps its write of X9.
    #[test]
    fn an_edited_callers_demand_reaches_a_nested_call() {
        const C: u64 = 0x1000;
        const A: u64 = 0x1100;
        const B: u64 = 0x1200;
        let (img, plan) =
            program(&[(C, vec![bl_to(C, A), RET]), (A, vec![bl_to(A, B), RET]), (B, vec![movz(9, 3), RET])]);
        let reads_x9 = ::edits::Stmt::Set(Loc::X(0), ::edits::Expr::Reg(Loc::X(9)));
        let after = BTreeMap::from([(C, vec![reads_x9])]);
        let edits = edited(&[(C, ::edits::FunctionEdits { after, ..Default::default() })]);
        let wl = WholeLiveness::compute(&img, &plan, &edits, &BTreeMap::new(), true, 1);
        assert_eq!(wl.for_function(A).ret_live & VALID_MASK, VALID_MASK, "A gives back everything");
        assert_ne!(wl.for_function(B).ret_live & Loc::X(9).bit(), 0, "B gives back X9 through A");
        assert!(writes(&img, &plan, &wl, B).contains(&Loc::X(9)), "B keeps its write of X9");
    }

    /// L4: E is switched by a code mod: on (the image) it calls A, off (its version) it calls B, whose flags it
    /// branches on; and G's edit goes to H, which no instruction of G's reaches. Both B and H give back everything.
    #[test]
    fn every_version_and_edit_of_a_conservative_function_names_its_targets() {
        const E: u64 = 0x1000;
        const A: u64 = 0x1100;
        const B: u64 = 0x1200;
        const G: u64 = 0x1300;
        const H: u64 = 0x1400;
        let (img, plan) = program(&[
            (E, vec![bl_to(E, A), BEQ_8, RET, RET]),
            (A, vec![RET]),
            (B, vec![CMP_X0_0, RET]),
            (G, vec![RET]),
            (H, vec![movz(9, 1), RET]),
        ]);
        let off = Version {
            entry: E,
            state: 0,
            function: plan.functions[&E].clone(),
            jump_tables: BTreeMap::new(),
            words: BTreeMap::from([(E, bl_to(E, B))]),
        };
        let switched = BTreeMap::from([(E, Switched { switches: vec![0], versions: vec![off] })]);
        let goto_h = BTreeMap::from([(G, vec![::edits::Stmt::Goto(::edits::Target::Pc(H))])]);
        let edits = edited(&[(G, ::edits::FunctionEdits { before: goto_h, ..Default::default() })]);
        let wl = WholeLiveness::compute(&img, &plan, &edits, &switched, true, 1);
        assert_ne!(wl.for_function(B).ret_live & FLAG_Z, 0, "the off version branches on B's Z");
        assert!(writes(&img, &plan, &wl, B).contains(&Loc::Flag(mir::Flag::Z)), "B keeps its flags");
        assert_ne!(wl.for_function(H).ret_live & Loc::X(9).bit(), 0, "H, an edit's goto target, gives back X9");
        assert!(writes(&img, &plan, &wl, H).contains(&Loc::X(9)), "H keeps its write of X9");
    }

    /// L5: a BLR's usual target U writes the flags its caller G branches on after the call (a hit calls U directly): U
    /// keeps them. An unresolved BLR in G2 keeps the AAPCS64 arguments (X1) and what may pass through an unknown target
    /// to a later read (X10); a scratch register no target reads and nothing reads after (X9) goes, by the convention.
    #[test]
    fn a_blr_sends_its_demand_to_its_usual_target_and_keeps_the_convention_on_a_miss() {
        const G: u64 = 0x1000;
        const U: u64 = 0x1100;
        const G2: u64 = 0x1200;
        let (img, mut plan) = program(&[
            (G, vec![BLR_X8, BEQ_8, RET, RET]),
            (U, vec![CMP_X0_0, RET]),
            // movz x1; movz x9; movz x10; blr x8; mov x2, x10; ret
            (G2, vec![movz(1, 1), movz(9, 2), movz(10, 3), BLR_X8, 0xAA0A_03E2, RET]),
        ]);
        plan.devirt.insert(G, U);
        let wl = WholeLiveness::compute(&img, &plan, &Edits::default(), &BTreeMap::new(), true, 1);
        assert_ne!(wl.for_function(U).ret_live & FLAG_Z, 0, "G branches on U's Z after a hit");
        assert!(writes(&img, &plan, &wl, U).contains(&Loc::Flag(mir::Flag::Z)), "U keeps its flags");
        let g2 = writes(&img, &plan, &wl, G2);
        assert!(g2.contains(&Loc::X(1)), "an argument for an unknown target stays: {g2:?}");
        assert!(g2.contains(&Loc::X(10)), "a value an unknown target may pass back stays: {g2:?}");
        assert!(!g2.contains(&Loc::X(9)), "a scratch register outside the convention goes: {g2:?}");
    }

    /// L6: every case of F's jump table writes X0, but a target outside them goes on as an indirect jump (0 returns at
    /// once, `a64_call_miss`), with X0 untouched: F may preserve X0, and P, which reads it after the call, keeps it.
    #[test]
    fn a_jump_tables_runtime_fallback_may_return_with_x0_untouched() {
        const P: u64 = 0x1000;
        const F: u64 = 0x1100;
        let (img, mut plan) = program(&[
            (P, vec![movz(0, 7), bl_to(P + 4, F), RET]),
            // br x1; case 1: movz x0, #1; ret; case 2: movz x0, #2; ret
            (F, vec![0xD61F_0020, movz(0, 1), RET, movz(0, 2), RET]),
        ]);
        plan.jump_tables.insert(F, vec![F + 4, F + 12]);
        let wl = WholeLiveness::compute(&img, &plan, &Edits::default(), &BTreeMap::new(), true, 1);
        assert_ne!(wl.callee(F).may_preserve & Loc::X(0).bit(), 0, "the fallback may leave X0 as it was");
        assert!(writes(&img, &plan, &wl, P).contains(&Loc::X(0)), "P keeps X0 for F's fallback");
    }

    /// L7: P calls setjmp owner O and reads X9 after it; after a longjmp, O's resume entry R returns in O's place, and
    /// R writes X9. P's demand reaches R: it keeps its write of X9.
    #[test]
    fn a_setjmp_callers_demand_reaches_the_owners_resume_entries() {
        const P: u64 = 0x1000;
        const O: u64 = 0x1100;
        const R: u64 = 0x1200;
        // P: bl O; mov x0, x9; ret
        let (img, mut plan) =
            program(&[(P, vec![bl_to(P, O), 0xAA09_03E0, RET]), (O, vec![RET]), (R, vec![movz(9, 3), RET])]);
        plan.setjmp_owners.insert(O, vec![R]);
        let wl = WholeLiveness::compute(&img, &plan, &Edits::default(), &BTreeMap::new(), true, 1);
        assert_ne!(wl.for_function(R).ret_live & Loc::X(9).bit(), 0, "R returns to P, which reads X9");
        assert!(writes(&img, &plan, &wl, R).contains(&Loc::X(9)), "R keeps its write of X9");
    }
}
