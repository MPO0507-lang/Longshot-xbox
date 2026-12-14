//! Samples-passed reports. The renderer owns the ring, the report slots and
//! their submission lifetimes. An uncertain count must leave the slot visible.

use super::{COUNTER_WRITTEN, REPORT_COUNTER, SAMPLES_PASSED};
use crate::Read;
use crate::records::{HASH, Header, replay::read_payload};

const POOL: u64 = 65536;
const BUFFER: u64 = 8192;
const MAX_RUN: u64 = 256;
const RESET_COUNTER: u32 = 37;

/// Exclusive tail of the renderer's NvnState, starting at occ_next.
/// The part planner hands us its own copy. No device or guest pointers cross here.
#[repr(C)]
struct QueryState {
    next: u64,
    first: u64,
    limit: u64,
    active: bool,
    overflow: bool,
    color: bool,
}

#[repr(C)]
#[derive(Default)]
struct QueryRun {
    first: u64,
    n: u64,
    counted: u8,
    color: u8,
}

const _: () = {
    assert!(size_of::<QueryState>() == 32 && core::mem::offset_of!(QueryState, active) == 24);
    assert!(core::mem::offset_of!(QueryState, color) == 26);
    assert!(size_of::<QueryRun>() == 24 && core::mem::offset_of!(QueryRun, color) == 17);
};

/// A copied queue never inherits an open run. A real reset may start one
/// after replay has queued the abandoned queries for retirement.
#[allow(unsafe_code)]
#[unsafe(no_mangle)]
extern "C" fn hos_nvn_query_reset(s: &mut QueryState, begin: i32) {
    s.active = begin != 0 && s.next < s.limit;
    s.first = s.next;
    s.overflow = false;
    s.color = false;
}

/// Replay filters inactive, disabled and discarded draws before this call.
/// Only ask about color policy for a candidate that could take a query.
#[allow(unsafe_code)]
#[unsafe(no_mangle)]
extern "C" fn hos_nvn_query_take(s: &mut QueryState, color: i32, count_color: extern "C" fn() -> i32) -> i32 {
    if color != 0 {
        s.color = true;
    }
    if s.overflow {
        return 0;
    }
    if s.next.wrapping_sub(s.first) >= MAX_RUN || s.next >= s.limit || (color != 0 && count_color() == 0) {
        s.overflow = true;
        return 0;
    }
    s.next += 1;
    1
}

/// Close an active samples-passed run. Overflow leaves the guest's visible
/// value in place, but the renderer still needs the range to free its queries.
fn close(s: &mut QueryState) -> QueryRun {
    let run = QueryRun {
        first: s.first,
        n: s.next.wrapping_sub(s.first),
        counted: u8::from(!s.overflow),
        color: u8::from(s.color),
    };
    s.active = false;
    s.overflow = false;
    run
}

/// # Safety
/// Replay lends a counter payload and its separate sample and query state.
/// The callback queues an abandoned range without reentering replay.
#[allow(unsafe_code)]
#[unsafe(no_mangle)]
unsafe extern "C-unwind" fn hos_nvn_reset_counter(
    s: &mut QueryState,
    samples: &mut u64,
    payload: *const u8,
    len: u32,
    value: u64,
    retire: extern "C-unwind" fn(u64, u64, u64),
) {
    // SAFETY: the reset command carries the initialized type prefix.
    if unsafe { read_payload::<u64>(payload, len) } != SAMPLES_PASSED {
        return;
    }
    *samples = 0;
    if s.active && s.next > s.first {
        retire(s.first, s.next - s.first, value);
    }
    hos_nvn_query_reset(s, 1);
}

/// Consecutive counter commands cannot draw, split a part or end a pass.
/// Only the last reset and any following close affect the planner's copy.
///
/// # Safety
/// The stream is retained and contains initialized headers and counter types
/// up to the supplied byte limit or an END header for an unbounded handle.
/// Both mutable fields belong exclusively to the planner.
#[allow(unsafe_code)]
#[unsafe(no_mangle)]
unsafe extern "C" fn hos_nvn_plan_counters(
    s: &mut QueryState,
    samples: &mut u64,
    stream: *const u8,
    limit: usize,
) -> usize {
    let mut offset = 0;
    let mut reset = false;
    let mut closed = false;
    while limit - offset >= size_of::<Header>() {
        // SAFETY: an unbounded handle has a sentinel. A bounded walk checks
        // the complete header and record before inspecting its type.
        let h = unsafe { stream.add(offset).cast::<Header>().read_unaligned() };
        let n = h.size as usize;
        if n < size_of::<Header>() || n > limit - offset || !matches!(h.op, REPORT_COUNTER | RESET_COUNTER) {
            break;
        }
        if h.op == RESET_COUNTER || (!closed && (s.active || reset)) {
            // SAFETY: the type is a prefix of this complete counter command.
            let kind: u64 =
                unsafe { read_payload(stream.add(offset + size_of::<Header>()), h.size - size_of::<Header>() as u32) };
            if h.op == RESET_COUNTER {
                if kind == SAMPLES_PASSED {
                    reset = true;
                    closed = false;
                }
            } else if kind as u32 == SAMPLES_PASSED as u32 {
                closed = true;
            }
        }
        offset += n;
    }
    if reset {
        *samples = 0;
        hos_nvn_query_reset(s, 1);
    }
    if closed && s.active {
        close(s);
    }
    offset
}

#[repr(C)]
struct CounterClock {
    scale: f64,
    fixed: i64,
    base: u64,
    global: u8,
}

const _: () = assert!(size_of::<CounterClock>() == 32 && core::mem::offset_of!(CounterClock, global) == 24);

impl CounterClock {
    fn timestamp(&mut self, ticks: u64, anchor: u64) -> u64 {
        let mut ns = ticks.wrapping_mul(32);
        if self.scale != 1.0 {
            let base = if self.global != 0 {
                if self.base == 0 {
                    self.base = ns;
                }
                self.base
            } else if anchor == 0 {
                ns
            } else {
                anchor.min(ns)
            };
            let delta = ns.wrapping_sub(base) as f64 * self.scale;
            ns = base.wrapping_add(delta as u64);
        }
        ns.wrapping_mul(12) / 625
    }
}

/// # Safety
/// Replay lends its exclusive query state and separate clock. The tick
/// source only observes the already closed run.
#[allow(unsafe_code)]
unsafe fn counter_result(
    state: *mut QueryState,
    kind: u64,
    samples: u64,
    clock: *mut CounterClock,
    anchor: u64,
    ticks: extern "C" fn() -> u64,
) -> (QueryRun, [u64; 2]) {
    // The high bits include COUNTER_WRITTEN. They affect the guest write,
    // never the kind of run being closed.
    let passed = kind as u32 == SAMPLES_PASSED as u32;
    let mut run = QueryRun::default();
    if passed {
        // SAFETY: end the exclusive borrow before sampling the host clock.
        let s = unsafe { &mut *state };
        if s.active {
            run = close(s);
        }
    }
    let now = ticks();
    // SAFETY: the tick callback has returned and the clock is exclusive.
    let clock = unsafe { &mut *clock };
    let timestamp = clock.timestamp(now, anchor);
    let value = if passed { u64::try_from(clock.fixed).unwrap_or(samples) } else { 0 };
    (run, [value, timestamp])
}

/// # Safety
/// The v2 caller supplies counter_result's inputs and two writable words.
#[allow(unsafe_code)]
#[unsafe(no_mangle)]
unsafe extern "C" fn hos_nvn_replay_counter(
    state: *mut QueryState,
    kind: u64,
    samples: u64,
    clock: *mut CounterClock,
    anchor: u64,
    ticks: extern "C" fn() -> u64,
    words: *mut [u64; 2],
) -> QueryRun {
    // SAFETY: the state, clock and two-word output are distinct.
    let (run, data) = unsafe { counter_result(state, kind, samples, clock, anchor, ticks) };
    // SAFETY: v2 guarantees space for both guest words.
    unsafe { words.write(data) };
    run
}

#[repr(C)]
struct CounterUpdate {
    addr: u64,
    write_addr: u64,
    words: [u64; 2],
    run: QueryRun,
    log_type: u32,
    timestamp_only: u32,
}

const _: () = {
    assert!(size_of::<CounterUpdate>() == 64);
    assert!(core::mem::offset_of!(CounterUpdate, run) == 32);
    assert!(core::mem::offset_of!(CounterUpdate, log_type) == 56);
};

/// # Safety
/// The caller supplies counter_result's inputs, a readable command prefix
/// and separate output storage. Guest memory and pending reports stay in C++.
#[allow(unsafe_code)]
#[unsafe(no_mangle)]
unsafe extern "C" fn hos_nvn_counter_report(
    state: *mut QueryState,
    payload: *const u8,
    bytes: u32,
    samples: u64,
    clock: *mut CounterClock,
    anchor: u64,
    ticks: extern "C" fn() -> u64,
    out: *mut CounterUpdate,
) {
    // SAFETY: the submitted payload is two integers, possibly short or unaligned.
    let [kind, addr] = unsafe { read_payload::<[u64; 2]>(payload, bytes) };
    // SAFETY: the callback observes only the closed state. No payload borrow survives.
    let (run, words) = unsafe { counter_result(state, kind, samples, clock, anchor, ticks) };
    let timestamp_only = u32::from(kind & COUNTER_WRITTEN != 0);
    let write_addr = if timestamp_only != 0 { addr.wrapping_add(8) } else { addr };
    // SAFETY: the caller owns this output and writes guest memory after return.
    unsafe { out.write(CounterUpdate { addr, write_addr, words, run, log_type: kind as u32, timestamp_only }) };
}

/// The last scan included every open run. A newly queued run started at or after that
/// scan's next query, or was already covered by its lower bound. Retiring
/// reports can only raise the true tail. Rescan before denying space.
fn has_room(bounds: &mut [u64; 2], next: u64, oldest_open: u64, oldest_queued: extern "C" fn() -> u64) -> bool {
    let [floor, previous] = bounds;
    let rewound = next < core::mem::replace(previous, next);
    *floor = (*floor).min(oldest_open);
    if !rewound && next - *floor <= POOL - BUFFER {
        return true;
    }
    *floor = next.min(oldest_open).min(oldest_queued());
    (next - *floor).wrapping_add(BUFFER) <= POOL
}

/// A different queue may have claimed queries since this one last recorded.
/// Replay has already queued the old range for retirement. Keep the report
/// visible and count the split only once, even across several queue switches.
/// No callback means the device has queries disabled. It still shares numbering.
#[allow(unsafe_code)]
#[unsafe(no_mangle)]
extern "C" fn hos_nvn_query_begin(
    s: &mut QueryState,
    bounds: &mut [u64; 2],
    next: u64,
    mut oldest_open: u64,
    oldest_queued: Option<extern "C" fn() -> u64>,
) -> i32 {
    let mut split = false;
    if s.next != next {
        if s.active {
            split = s.next > s.first || !s.overflow;
            s.overflow = true;
            s.first = next;
        }
        s.next = next;
    }
    if s.active {
        oldest_open = oldest_open.min(s.first);
    }
    s.limit = match oldest_queued {
        Some(scan) if has_room(bounds, next, oldest_open, scan) => next.wrapping_add(BUFFER),
        _ => 0,
    };
    i32::from(split)
}

#[repr(C)]
struct Slot {
    addr: u64,
    seq: u64,
}

const _: () = assert!(size_of::<Slot>() == 16);
type Slots = [Slot; 1 << 14];
type GuestWrite = unsafe extern "C-unwind" fn(u64, *const core::ffi::c_void, u64) -> i32;

fn index(addr: u64) -> usize {
    ((addr >> 4).wrapping_mul(HASH) >> 50) as usize
}

/// Each report advances the sequence, including those with no queries.
/// The replay thread lends its entire table and separate counter exclusively.
#[allow(unsafe_code)]
#[unsafe(no_mangle)]
extern "C" fn hos_nvn_report_next(slots: &mut Slots, seq: &mut u64, addr: u64) -> u64 {
    *seq = seq.wrapping_add(1);
    slots[index(addr)] = Slot { addr, seq: *seq };
    *seq
}

/// Make a stopped queue's reports visible in submission order. Even an already
/// visible word supersedes the older count. Count write attempts as replay does.
///
/// # Safety
/// Replay lends count initialized, sorted triples disjoint from the slots and sequence.
/// The synchronous callbacks touch only their eight-byte word and guest state.
/// Neither retains the word or reenters replay. The writer is a C++ function.
#[allow(unsafe_code)]
#[unsafe(no_mangle)]
unsafe extern "C-unwind" fn hos_nvn_report_visible(
    slots: &mut Slots,
    seq: &mut u64,
    words: *const u64,
    count: usize,
    cb: u64,
    offset: u64,
    visible: u64,
    read: Read,
    write: GuestWrite,
) -> u64 {
    if count == 0 {
        return 0;
    }
    // SAFETY: the list contains count complete triples and lives through this call.
    let reports = unsafe { core::slice::from_raw_parts(words.cast::<[u64; 3]>(), count) };
    let first = super::waits::first_report(reports, cb, offset);
    let mut writes = 0;
    for &[_, _, addr] in &reports[first..] {
        hos_nvn_report_next(slots, seq, addr);
        let mut now = 0u64;
        // SAFETY: the reader may fill at most this word. Preserve zeros on a short read.
        unsafe { read(addr, (&raw mut now).cast(), 8) };
        if now != visible {
            // SAFETY: the renderer copies this word before returning.
            unsafe { write(addr, (&raw const visible).cast(), 8) };
            writes += 1;
        }
    }
    writes
}

/// # Safety
/// The synchronous guest reader may write at most eight bytes. It retains
/// no pointer and cannot reenter replay or mutate the borrowed slot table.
#[allow(unsafe_code)]
unsafe fn report_current(slots: &Slots, report: &Report, read: Read) -> bool {
    let slot = &slots[index(report.addr)];
    if slot.addr != report.addr || slot.seq != report.seq {
        return false;
    }
    let mut now = 0u64;
    // SAFETY: the initialized word also preserves zeroes on a partial read.
    unsafe { read(report.addr.wrapping_add(8), (&raw mut now).cast(), 8) };
    now == report.ts
}

/// Snapshot the coherent query ring. A copy is ready only after both words arrive.
///
/// # Safety
/// The renderer owns the device mapping of 65536 aligned pairs for this call.
/// It supplies count disjoint, initialized scratch pairs for exclusive access.
#[allow(unsafe_code)]
#[unsafe(no_mangle)]
unsafe extern "C" fn hos_nvn_query_copy(pairs: *mut u64, ring: *const u64, first: u64, count: usize) {
    if count == 0 {
        return;
    }
    // SAFETY: only the collector's private memory is borrowed.
    let pairs = unsafe { core::slice::from_raw_parts_mut(pairs.cast::<[u64; 2]>(), count) };
    for (i, dst) in pairs.iter_mut().enumerate() {
        let at = first.wrapping_add(i as u64) as u16;
        let src = ring.wrapping_add(2 * usize::from(at));
        // SAFETY: the ring index is 16 bits. Poll availability before count.
        let (available, samples) = unsafe { (src.wrapping_add(1).read_volatile(), src.read_volatile()) };
        *dst = [samples, u64::from(available != 0 && samples != u64::MAX)];
    }
}

/// # Safety
/// The renderer lends count contiguous aligned mapped pairs at initialization
/// or after completion. No submission can access these slots during reset.
#[allow(unsafe_code)]
#[unsafe(no_mangle)]
unsafe extern "C" fn hos_nvn_query_clear(pairs: *mut u64, count: usize) {
    for i in 0..count {
        let dst = pairs.wrapping_add(2 * i);
        // SAFETY: the caller splits the cleared range at ring wrap.
        unsafe {
            dst.write_volatile(u64::MAX);
            dst.wrapping_add(1).write_volatile(0);
        }
    }
}

fn query_sum(pairs: &[[u64; 2]]) -> Option<u64> {
    let mut total = 0u64;
    for &[samples, available] in pairs {
        if available == 0 {
            return None;
        }
        total = total.wrapping_add(samples);
    }
    Some(total)
}

#[repr(C)]
struct Report {
    addr: u64,
    ts: u64,
    first: u64,
    n: u64,
    value: u64,
    part: u64,
    color: u64,
    seq: u64,
}

#[repr(C)]
struct QueryStats {
    real: u64,
    zero: u64,
    unknown: u64,
    stale: u64,
    lag: u64,
    sum: u64,
    small: u64,
    creal: u64,
    czero: u64,
    fell_back: u64,
}

#[derive(Default)]
#[repr(C)]
struct Published {
    ready: usize,
    latest: u64,
}

const _: () = {
    assert!(size_of::<Report>() == 64 && core::mem::offset_of!(Report, seq) == 56);
    assert!(size_of::<QueryStats>() == 80 && core::mem::offset_of!(QueryStats, fell_back) == 72);
    assert!(size_of::<Published>() == 16 && core::mem::offset_of!(Published, latest) == 8);
};

/// Stop at the first gap between queues. A blocked prefix stays in order
/// across polls, so only check the boundary and any appended reports.
///
/// # Safety
/// Replay lends count initialized reports. The first known reports
/// are contiguous and unchanged since the previous poll.
#[allow(unsafe_code)]
#[unsafe(no_mangle)]
unsafe extern "C" fn hos_nvn_query_span(reports: *const Report, count: usize, known: usize) -> usize {
    if known >= count {
        return count;
    }
    // SAFETY: count is nonzero and the queue cannot change during this call.
    let rows = unsafe { core::slice::from_raw_parts(reports, count) };
    let start = known.saturating_sub(1);
    for (i, pair) in rows[start..].windows(2).enumerate() {
        if pair[0].first.wrapping_add(pair[0].n) != pair[1].first {
            return start + i + 1;
        }
    }
    count
}

/// A mapped copy can be incomplete even after submission. Finish all needed
/// pool reads before touching guest memory. Keep each sum in its run's first pair.
fn resolve_copies(
    reports: &[Report],
    mut pairs: &mut [[u64; 2]],
    done: u64,
    mut retry: impl FnMut(u64, &mut [[u64; 2]]),
) -> usize {
    for (i, report) in reports.iter().enumerate() {
        let Some((run, tail)) = pairs.split_at_mut_checked(report.n as usize) else { return i };
        if run.is_empty() {
            return i;
        }
        let mut sum = query_sum(run);
        if sum.is_none() {
            if report.value == 0 || report.value > done {
                return i;
            }
            run.fill([0, 0]);
            retry(report.first, run);
            sum = query_sum(run);
        }
        run[0] = [sum.unwrap_or(0), u64::from(sum.is_some())];
        pairs = tail;
    }
    reports.len()
}

/// Consume only the ready prefix. An unavailable draw may still finish until its
/// submission is complete. After that, retire its queries but leave the slot visible.
/// The renderer still waits for the latest submission before resetting the pool.
///
/// # Safety
/// The collector lends count initialized reports in query order and their queries
/// (sample, availability) pairs from its exclusive scratch snapshot. The retry
/// callback may fill only the supplied pairs. Guest callbacks each borrow one
/// word. No callback may retain pointers, access stats or reenter replay.
#[allow(unsafe_code)]
#[unsafe(no_mangle)]
unsafe extern "C-unwind" fn hos_nvn_query_publish(
    reports: *const Report,
    count: usize,
    pairs: *mut u64,
    queries: usize,
    done: u64,
    part: u64,
    slots: &Slots,
    stats: &mut QueryStats,
    read: Read,
    write: Option<GuestWrite>,
    retry: Option<unsafe extern "C" fn(u64, usize, *mut u64)>,
) -> Published {
    let mut result = Published::default();
    if count == 0 || queries == 0 {
        return result;
    }
    // SAFETY: the report slice stays initialized and immutable through this poll.
    let reports = unsafe { core::slice::from_raw_parts(reports, count) };
    // SAFETY: the renderer lends only this poll's private scratch pairs.
    let mut rest = unsafe { core::slice::from_raw_parts_mut(pairs.cast::<[u64; 2]>(), queries) };
    let reports = if let Some(retry) = retry {
        let ready = resolve_copies(reports, rest, done, |first, run| {
            // SAFETY: the synchronous pool read is bounded by the current run.
            unsafe { retry(first, run.len(), run.as_mut_ptr().cast()) };
            stats.fell_back = stats.fell_back.wrapping_add(run.len() as u64);
        });
        &reports[..ready]
    } else {
        reports
    };
    for report in reports {
        let Some((run, tail)) = rest.split_at_mut_checked(report.n as usize) else { break };
        let Some(&[sum, available]) = run.first() else { break };
        let samples = if retry.is_some() { (available != 0).then_some(sum) } else { query_sum(run) };
        if samples.is_none() && (report.value == 0 || report.value > done) {
            break;
        }
        rest = tail;
        result.ready += 1;
        result.latest = result.latest.max(report.value);
        if report.addr == 0 {
            continue;
        }
        let Some(sum) = samples else {
            stats.unknown = stats.unknown.wrapping_add(1);
            continue;
        };
        // SAFETY: the reader borrows only the timestamp word. Check it immediately
        // before publication, including when a newer report reused the address.
        if !unsafe { report_current(slots, report, read) } {
            stats.stale = stats.stale.wrapping_add(1);
            continue;
        }
        if let Some(write) = write {
            // SAFETY: the renderer copies the count and tracks the guest write.
            unsafe { write(report.addr, (&raw const sum).cast(), 8) };
        }
        let counter = if sum == 0 { &mut stats.zero } else { &mut stats.real };
        *counter = counter.wrapping_add(1);
        if report.color != 0 {
            let counter = if sum == 0 { &mut stats.czero } else { &mut stats.creal };
            *counter = counter.wrapping_add(1);
        }
        stats.sum = stats.sum.wrapping_add(sum);
        stats.small = stats.small.wrapping_add(u64::from((1..64).contains(&sum)));
        stats.lag = stats.lag.wrapping_add(part.wrapping_sub(report.part));
    }
    result
}
