//! The mods' navmesh queries: the point on the navmesh closest to a position, asked on the main thread at the acquire
//! phase and made on the navmesh manager's update job's thread, after its update. The mods' `nav.closest` uses it.
//! docs/dev/reference/nav.md has what was read of the game, and what a run showed.
//!
//! Why not on the main thread: the game's query (`nav.closest`, f_80542dc0) takes the navmesh manager's reader/writer
//! lock shared, and the manager's update (f_80781b00, run as a job) holds it exclusively while it steps the navmesh
//! world, which may wait on job batches the main thread runs. A query from the main thread could wait on an update that
//! waits on the main thread. So the query is made by the update's own thread, at its return (`nav.updated`), with every
//! lock it took released and the navmesh as that update left it; the game's own readers (the AI's query nodes, the
//! movement code) take the same lock shared at the same time, as they always do.
//!
//! The hand-over is the rays' ([`crate::rays`]): a fixed array of slots, no lock: the main thread writes a slot's ask and
//! makes it asked (a release store); the update takes asked slots (a compare-and-swap to querying), queries, writes
//! the answer and makes it done; the main thread reads a done slot's answer (an acquire load) and frees it. An asker
//! that gives up ([`cancel`]) frees an asked slot at once, or marks a querying one dropped for the update to free. With
//! nothing asked the site is off; while it is on, an update with nothing asked reads one word.
//!
//! The request is built as the game's own callers build it on their stack ([`crate::layout::nav`]): a character type,
//! the position, how far to look, the game's default face filter, no navmesh object of the asker's, no flags. A mod has
//! no actor asking, so its character type is the map's first (0), and no cut of its own is passed over.

use core::sync::atomic::{AtomicBool, AtomicU32, AtomicUsize, Ordering};
use std::sync::{Mutex, PoisonError};

use game_sites::chain::{self, Handler};
use game_sites::{MainThread, SiteCx, SiteId};
use guest::GuestCtx;

use crate::call;
use crate::layout::nav as layout;
use crate::locations::Location;
use crate::mem;

/// Queries waiting or being made at once, every asker's together.
pub const QUERIES: usize = 128;

/// Most queries made by one update; the remainder wait for a later update.
const QUERIES_PER_UPDATE: usize = 32;

/// The site the queries are made at.
const SITE: &str = "nav.updated";

/// One query: the point on the navmesh closest to `position`, looked for within `radius` metres; or, with `to`, the
/// path along it from `position` to `to` (each end's face looked for within `radius`).
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct Ask {
    /// Where to look from (a path's start), in metres.
    pub position: [f32; 3],
    /// How far to look, in metres, along the ground and up and down alike.
    pub radius: f32,
    /// A path's goal: `None` for the closest point.
    pub to: Option<[f32; 3]>,
}

/// A query's answer.
#[derive(Debug, Clone, PartialEq, Default)]
pub enum Answer {
    /// The game has no navmesh manager now (the title screen, a load), or the call was refused.
    #[default]
    NoNavMesh,
    /// No navmesh within the radius (a path: no face at an end, or no way at all).
    Nothing,
    /// The closest point on the navmesh.
    Point([f32; 3]),
    /// A path along the navmesh.
    Path {
        /// Its points, from its start to its end.
        points: Vec<[f32; 3]>,
        /// Whether it reaches the goal (else it ends as near it as the search came).
        complete: bool,
    },
}

/// This build has the closest-point query, the manager's variable and the update's site (the bit of [`features`]).
pub const CLOSEST: u32 = 1 << 0;
/// This build has Havok's path search and what it needs (the input's and output's constructors, the allocator, the
/// release), besides [`CLOSEST`]'s.
pub const PATH: u32 = 1 << 1;

/// A path query counts as this many closest-point queries against an update's [`QUERIES_PER_UPDATE`].
const PATH_COST: usize = 8;
/// The most points a path answers with (the rest left out: a path that long is cut, not complete).
pub const PATH_POINTS: usize = 256;
/// The most nodes a mod's path search opens (the navigator's own limit).
const PATH_ITERATIONS: i32 = 10_000;

/// What this build provides (`game_nav_features`): [`CLOSEST`] and [`PATH`], or less.
#[must_use]
pub fn features() -> u32 {
    if test_navmesh_on() {
        return CLOSEST | PATH;
    }
    let base =
        Location::nav_closest.func().is_some() && Location::nav_manager.addr() != 0 && SiteId::by_name(SITE).is_some();
    let path = base
        && [Location::nav_findPath, Location::nav_pathInput, Location::nav_pathOutput, Location::nav_release]
            .iter()
            .all(|l| l.func().is_some())
        && Location::nav_allocator.addr() != 0;
    (u32::from(base) * CLOSEST) | (u32::from(path) * PATH)
}

fn put<T: mem::Scalar>(at: u64, off: u64, v: T) -> Option<()> {
    mem::write(at, off, v).then_some(())
}

/// The closest point to `ask`'s position, made on this thread (the update's): the request and the point out built
/// below the thread's own stack, as an event's parameters are put.
fn closest(g: &mut GuestCtx<'_>, ask: &Ask) -> Option<Answer> {
    // (the variable read as it is: 0 while the game has no manager)
    let manager = mem::read::<u64>(Location::nav_manager.addr(), 0)?;
    if manager == 0 {
        return Some(Answer::NoNavMesh);
    }
    if !ask.position.iter().all(|v| v.is_finite()) || !(ask.radius.is_finite() && ask.radius > 0.0) {
        return Some(Answer::Nothing);
    }
    let req = g.sp().checked_sub(layout::REQ_SIZE + layout::OUT_SIZE + layout::STACK_GAP)? & !0xf;
    let out = req + layout::REQ_SIZE;
    mem::at(req, 0, layout::REQ_SIZE + layout::OUT_SIZE)?;
    mem::write_bytes(req, 0, &[0u8; (layout::REQ_SIZE + layout::OUT_SIZE) as usize]).then_some(())?;
    put(req, layout::REQ_TYPE, 0i32)?;
    for (k, v) in ask.position.iter().enumerate() {
        put(req, layout::REQ_POS + 4 * k as u64, *v)?;
    }
    put(req, layout::REQ_RADIUS, ask.radius)?;
    // (the filter, the object and the flags stay 0: the game's default filter, no cut passed over, no flags)
    let found = call::nav::closest(g, req, manager, req, out).ok()?;
    if found & 1 == 0 {
        return Some(Answer::Nothing);
    }
    let point: [f32; 3] = core::array::from_fn(|k| mem::read::<f32>(out, 4 * k as u64).unwrap_or(f32::NAN));
    Some(if point.iter().all(|v| v.is_finite()) { Answer::Point(point) } else { Answer::Nothing })
}

/// The path from `ask.position` to `ask.to`, made on this thread (the update's) by Havok's search, as the game's path
/// requests make it ([`crate::layout::nav`]): an input by its constructor with the start and one goal (their faces
/// looked for by the search, within the radius), an output allocated and made as the request's, the path read off it
/// and the output released.
fn path(g: &mut GuestCtx<'_>, ask: &Ask) -> Option<Answer> {
    let to = ask.to?;
    let manager = mem::read::<u64>(Location::nav_manager.addr(), 0)?;
    if manager == 0 {
        return Some(Answer::NoNavMesh);
    }
    let world = mem::read::<u64>(manager, 0)?;
    let collection = if world == 0 { 0 } else { mem::read::<u64>(world, layout::WORLD_COLLECTION)? };
    if collection == 0 {
        return Some(Answer::NoNavMesh);
    }
    let finite = ask.position.iter().chain(to.iter()).all(|v| v.is_finite());
    if !finite || !(ask.radius.is_finite() && ask.radius > 0.0) {
        return Some(Answer::Nothing);
    }
    let table = mem::read::<u64>(Location::nav_allocator.addr(), 0)?;
    if table == 0 {
        return None;
    }
    let size = layout::INPUT_SIZE + layout::POINT_SIZE + 0x10;
    let base = g.sp().checked_sub(size + layout::STACK_GAP)? & !0xf;
    let (input, goal, size_word) = (base, base + layout::INPUT_SIZE, base + layout::INPUT_SIZE + layout::POINT_SIZE);
    mem::at(base, 0, size)?;
    mem::write_bytes(base, 0, &vec![0u8; size as usize]).then_some(())?;
    call::nav::path_input(g, base, input).ok()?;
    // (the start and the one goal, as the navigator's point maker f_81e9b320 writes each: its position, no face (its
    // face looked for), the world's up (the navigator's own: the constructor's is zero, and no face is found along
    // it), the flag byte cleared)
    let start = input + layout::INPUT_START;
    for (point, at) in [(start, ask.position), (goal, to)] {
        for (k, v) in at.iter().enumerate() {
            put(point, 4 * k as u64, *v)?;
        }
        put(point, 12, 0f32)?;
        put(point, layout::POINT_KEY, u64::MAX)?;
        for (k, v) in layout::UP.iter().enumerate() {
            put(point, layout::POINT_UP + 4 * k as u64, *v)?;
        }
        put(point, layout::POINT_FLAG, 0u8)?;
    }
    put(input, layout::INPUT_GOALS, goal)?;
    put(input, layout::INPUT_GOALS + 8, 1i32)?;
    put(input, layout::INPUT_GOALS + 12, layout::ARRAY_DONT_FREE | 1)?;
    put(input, layout::INPUT_SEARCH, ask.radius)?;
    put(input, layout::INPUT_SEARCH + 4, ask.radius)?;
    let most = mem::read::<i32>(input, layout::INPUT_ITERATIONS)?;
    put(input, layout::INPUT_ITERATIONS, if most > 0 { most.min(PATH_ITERATIONS) } else { PATH_ITERATIONS })?;
    put(size_word, 0, layout::OUTPUT_SIZE)?;
    let output = call::nav::alloc(g, base, table, size_word).ok()?;
    if output == 0 {
        return None;
    }
    let answer = (|| {
        call::nav::path_output(g, base, output).ok()?;
        call::nav::find_path(g, base, collection, input, output).ok()?;
        let data = mem::read::<u64>(output, layout::OUTPUT_PATH)?;
        let n = mem::read::<i32>(output, layout::OUTPUT_PATH + 8)?;
        log_results(output, n);
        let n = usize::try_from(n).unwrap_or(0);
        let points: Vec<[f32; 3]> = (0..n.min(PATH_POINTS))
            .map_while(|i| {
                let at = data + layout::PATH_POINT * i as u64;
                let p: [f32; 3] = core::array::from_fn(|k| mem::read::<f32>(at, 4 * k as u64).unwrap_or(f32::NAN));
                p.iter().all(|v| v.is_finite()).then_some(p)
            })
            .collect();
        Some(path_answer(points, n > PATH_POINTS, to, ask.radius))
    })();
    // (the output's arrays and itself freed by its last reference, as the request's are)
    let _ = call::nav::release(g, base, output);
    answer
}

/// A path's answer from its points: none, no way; complete when not cut and its last point is within the radius of
/// the goal (the search ends at the goal's face, or as near it as it came).
fn path_answer(points: Vec<[f32; 3]>, cut: bool, to: [f32; 3], radius: f32) -> Answer {
    let Some(last) = points.last() else { return Answer::Nothing };
    let d = ((last[0] - to[0]).powi(2) + (last[1] - to[1]).powi(2) + (last[2] - to[2]).powi(2)).sqrt();
    let complete = !cut && d <= radius + 0.05;
    Answer::Path { points, complete }
}

/// The first paths' results logged as the output holds them (its counters, its length, its status; its points'
/// count): what docs/dev/reference/nav.md says of them was read so.
fn log_results(output: u64, n: i32) {
    static LOGGED: AtomicU32 = AtomicU32::new(0);
    if LOGGED.fetch_add(1, Ordering::Relaxed) >= 4 {
        return;
    }
    let words: Vec<String> = (0..4)
        .map(|k| format!("{:08x}", mem::read::<u32>(output, layout::OUTPUT_RESULTS + 4 * k).unwrap_or(0)))
        .collect();
    host_sys::log::info(&format!("nav: a path's results {} ({n} points)", words.join(" ")));
}

// ---- the slots ----

/// A slot's state.
const FREE: u32 = 0;
const ASKED: u32 = 1;
const QUERYING: u32 = 2;
const DONE: u32 = 3;
const DROPPED: u32 = 4;

/// One slot: its state, the ask (the main thread's, before it is asked) and the answer (the update's, before it is
/// done). Which side may touch the ask and the answer is the state's: their locks are never contended.
struct Slot {
    state: AtomicU32,
    ask: Mutex<Ask>,
    answer: Mutex<Answer>,
}

impl Slot {
    const fn new() -> Self {
        Self {
            state: AtomicU32::new(FREE),
            ask: Mutex::new(Ask { position: [0.0; 3], radius: 0.0, to: None }),
            answer: Mutex::new(Answer::NoNavMesh),
        }
    }

    fn put_ask(&self, a: &Ask) {
        *self.ask.lock().unwrap_or_else(PoisonError::into_inner) = *a;
    }

    fn get_ask(&self) -> Ask {
        *self.ask.lock().unwrap_or_else(PoisonError::into_inner)
    }

    fn put_answer(&self, a: Answer) {
        *self.answer.lock().unwrap_or_else(PoisonError::into_inner) = a;
    }

    fn get_answer(&self) -> Answer {
        self.answer.lock().unwrap_or_else(PoisonError::into_inner).clone()
    }
}

/// Every slot, and how many are asked and not yet taken by an update.
struct Queries {
    slots: [Slot; QUERIES],
    waiting: AtomicU32,
    next: AtomicUsize,
    /// (the main thread's: whether the site is on)
    site_on: AtomicBool,
}

static QUERIES_NOW: Queries = Queries::new();

impl Queries {
    const fn new() -> Self {
        Self {
            slots: [const { Slot::new() }; QUERIES],
            waiting: AtomicU32::new(0),
            next: AtomicUsize::new(0),
            site_on: AtomicBool::new(false),
        }
    }

    /// The main thread: a free slot asked, its number; `None` when every slot is taken.
    fn ask(&self, a: &Ask) -> Option<usize> {
        let (i, slot) = self.slots.iter().enumerate().find(|(_, s)| s.state.load(Ordering::Acquire) == FREE)?;
        slot.put_ask(a);
        self.waiting.fetch_add(1, Ordering::AcqRel);
        slot.state.store(ASKED, Ordering::Release);
        Some(i)
    }

    /// The update's thread: a bounded batch, starting at a rotating slot so waiting slots get a turn.
    fn update(&self, g: &mut GuestCtx<'_>, mut query: impl FnMut(&mut GuestCtx<'_>, &Ask) -> Option<Answer>) {
        if self.waiting.load(Ordering::Acquire) == 0 {
            return;
        }
        let start = self.next.fetch_add(QUERIES_PER_UPDATE, Ordering::Relaxed) % QUERIES;
        let mut made = 0;
        for offset in 0..QUERIES {
            let slot = &self.slots[(start + offset) % QUERIES];
            if slot.state.compare_exchange(ASKED, QUERYING, Ordering::AcqRel, Ordering::Acquire).is_err() {
                continue;
            }
            self.waiting.fetch_sub(1, Ordering::AcqRel);
            let ask = slot.get_ask();
            slot.put_answer(query(g, &ask).unwrap_or_default());
            if slot.state.compare_exchange(QUERYING, DONE, Ordering::Release, Ordering::Acquire).is_err() {
                // (dropped: its asker gave up)
                slot.state.store(FREE, Ordering::Release);
            }
            // (a path costs as several points: its search opens many nodes)
            made += if ask.to.is_some() { PATH_COST } else { 1 };
            if made >= QUERIES_PER_UPDATE {
                break;
            }
        }
    }

    /// The main thread: a done slot's answer, and the slot freed; `None` while it waits or is being made.
    fn take(&self, i: usize) -> Option<Answer> {
        let slot = self.slots.get(i)?;
        if slot.state.load(Ordering::Acquire) != DONE {
            return None;
        }
        let out = slot.get_answer();
        slot.state.store(FREE, Ordering::Release);
        Some(out)
    }

    /// The main thread: the slot given up, freed now or by the update that makes it.
    fn cancel(&self, i: usize) {
        let Some(slot) = self.slots.get(i) else { return };
        match slot.state.compare_exchange(ASKED, FREE, Ordering::AcqRel, Ordering::Acquire) {
            Ok(_) => {
                self.waiting.fetch_sub(1, Ordering::AcqRel);
            }
            Err(QUERYING) => {
                if let Err(DONE) = slot.state.compare_exchange(QUERYING, DROPPED, Ordering::AcqRel, Ordering::Acquire) {
                    slot.state.store(FREE, Ordering::Release);
                }
            }
            Err(DONE) => slot.state.store(FREE, Ordering::Release),
            Err(_) => {}
        }
    }

    fn waiting(&self) -> u32 {
        self.waiting.load(Ordering::Acquire)
    }

    /// The main thread, for the test navmesh: an asked slot answered at once, as an update would.
    fn answer_now(&self, i: usize, answer: Answer) {
        let Some(slot) = self.slots.get(i) else { return };
        if slot.state.compare_exchange(ASKED, QUERYING, Ordering::AcqRel, Ordering::Acquire).is_ok() {
            self.waiting.fetch_sub(1, Ordering::AcqRel);
            slot.put_answer(answer);
            slot.state.store(DONE, Ordering::Release);
        }
    }
}

/// A flat walkable area of a test navmesh: from `min` to `max` (x and z, metres) at height `y`.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct TestArea {
    /// Its lowest x and z.
    pub min: [f32; 2],
    /// Its highest x and z.
    pub max: [f32; 2],
    /// Its height.
    pub y: f32,
}

/// The test navmesh (`mod test`'s fake game: `game.navmesh(areas)`): `None` in the game.
static TEST_NAVMESH: Mutex<Option<Vec<TestArea>>> = Mutex::new(None);

fn test_navmesh_on() -> bool {
    TEST_NAVMESH.lock().unwrap_or_else(PoisonError::into_inner).is_some()
}

/// The fake game's navmesh: flat areas the queries are answered from, at once (`Some(vec![])`: a map with none);
/// `None` puts the game's own back. Never set in the game.
pub fn set_test_navmesh(areas: Option<Vec<TestArea>>) {
    *TEST_NAVMESH.lock().unwrap_or_else(PoisonError::into_inner) = areas;
}

/// The test navmesh's answer to `ask`: the closest point of its areas within the radius; `None` without a test
/// navmesh (the game's update answers).
fn test_answer(ask: &Ask) -> Option<Answer> {
    let areas = TEST_NAVMESH.lock().unwrap_or_else(PoisonError::into_inner);
    let areas = areas.as_ref()?;
    if areas.is_empty() {
        return Some(Answer::NoNavMesh);
    }
    if let Some(to) = ask.to {
        return Some(test_path(areas, ask.position, to, ask.radius));
    }
    Some(match test_closest(areas, ask.position, ask.radius) {
        Some((_, p)) => Answer::Point(p),
        None => Answer::Nothing,
    })
}

/// The test navmesh's closest point to `at` within `radius`: its area's index and the point.
fn test_closest(areas: &[TestArea], at: [f32; 3], radius: f32) -> Option<(usize, [f32; 3])> {
    let [x, y, z] = at;
    let (d, i, p) = areas
        .iter()
        .enumerate()
        .map(|(i, a)| {
            let p = [x.clamp(a.min[0], a.max[0]), a.y, z.clamp(a.min[1], a.max[1])];
            let d = ((p[0] - x).powi(2) + (p[1] - y).powi(2) + (p[2] - z).powi(2)).sqrt();
            (d, i, p)
        })
        .min_by(|a, b| a.0.total_cmp(&b.0))?;
    (d <= radius).then_some((i, p))
}

/// Where two test areas meet (their edges touching or overlapping, at heights within half a metre): the middle of
/// what they share, at the higher's height.
fn test_door(a: &TestArea, b: &TestArea) -> Option<[f32; 3]> {
    let lo = [a.min[0].max(b.min[0]), a.min[1].max(b.min[1])];
    let hi = [a.max[0].min(b.max[0]), a.max[1].min(b.max[1])];
    if lo[0] > hi[0] || lo[1] > hi[1] || (a.y - b.y).abs() > 0.5 {
        return None;
    }
    Some([(lo[0] + hi[0]) / 2.0, a.y.max(b.y), (lo[1] + hi[1]) / 2.0])
}

/// The test navmesh's path: each end on its closest area, then through the areas that meet (fewest first), by the
/// middle of each meeting; nothing when an end has no area within the radius or no way joins them.
fn test_path(areas: &[TestArea], from: [f32; 3], to: [f32; 3], radius: f32) -> Answer {
    let (Some((a, start)), Some((b, goal))) = (test_closest(areas, from, radius), test_closest(areas, to, radius))
    else {
        return Answer::Nothing;
    };
    let mut came = vec![usize::MAX; areas.len()];
    came[a] = a;
    let mut queue = std::collections::VecDeque::from([a]);
    while let Some(i) = queue.pop_front() {
        for j in 0..areas.len() {
            if came[j] == usize::MAX && test_door(&areas[i], &areas[j]).is_some() {
                came[j] = i;
                queue.push_back(j);
            }
        }
    }
    if came[b] == usize::MAX {
        return Answer::Nothing;
    }
    let mut doors = Vec::new();
    let mut i = b;
    while i != a {
        let j = came[i];
        doors.extend(test_door(&areas[j], &areas[i]));
        i = j;
    }
    doors.reverse();
    let mut points = vec![start];
    points.extend(doors);
    points.push(goal);
    Answer::Path { points, complete: true }
}

/// Turns the update's site on or off.
fn site(on: bool) {
    let Some(id) = SiteId::by_name(SITE) else { return };
    let handler = on.then_some(Handler::Fn(on_nav_updated));
    if let Err(e) = chain::set_owner(id, handler) {
        host_sys::log::warn(&format!("mods: nav: {e}"));
    }
}

/// A query asked, on the main thread (`game_nav_ask`): its slot, or `None` when every slot is taken or the build has
/// no navmesh queries. The first ask turns the update's site on.
pub fn ask(_main: &MainThread, ask: &Ask) -> Option<usize> {
    if features() & if ask.to.is_some() { PATH } else { CLOSEST } == 0 {
        return None;
    }
    let slot = QUERIES_NOW.ask(ask)?;
    if let Some(answer) = test_answer(ask) {
        // (the fake game's navmesh: made now, as an update would, and taken at the frame's end)
        QUERIES_NOW.answer_now(slot, answer);
        return Some(slot);
    }
    if !QUERIES_NOW.site_on.swap(true, Ordering::Relaxed) {
        site(true);
    }
    Some(slot)
}

/// The slot's answer, on the main thread (`game_nav_take`): once made, the answer (the slot freed); `None` while it
/// waits or is being made.
#[must_use]
pub fn take(_main: &MainThread, slot: usize) -> Option<Answer> {
    QUERIES_NOW.take(slot)
}

/// The asker gives the slot up, on the main thread (`game_nav_cancel`): freed now, or by the update that makes it.
pub fn cancel(_main: &MainThread, slot: usize) {
    QUERIES_NOW.cancel(slot);
}

/// Queries asked and not yet taken by an update (`game_nav_waiting`): any thread, one load.
#[must_use]
pub fn waiting() -> u32 {
    QUERIES_NOW.waiting()
}

/// The update's site off, on the main thread, once nothing waits (`game_nav_idle`): the asker calls it when it has no
/// query left.
pub fn idle(_main: &MainThread) {
    if !QUERIES_NOW.site_on.load(Ordering::Relaxed) || QUERIES_NOW.waiting() != 0 {
        return;
    }
    QUERIES_NOW.site_on.store(false, Ordering::Relaxed);
    site(false);
}

/// `nav.updated`, while queries are asked: a batch made on the update's thread (every register kept).
pub(crate) fn on_nav_updated(cx: &mut SiteCx<'_, '_>) -> i32 {
    QUERIES_NOW.update(cx.guest(), |g, ask| if ask.to.is_some() { path(g, ask) } else { closest(g, ask) });
    0
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::locations::fake as locations;
    use host_sys::call::CallResult;
    use host_sys::fake;

    const ASK: Ask = Ask { position: [1.0, 120.0, -3.0], radius: 2.0, to: None };

    fn ctx() -> guest::Ctx {
        guest::Ctx::zeroed()
    }

    #[test]
    fn a_query_is_asked_made_and_taken() {
        let q = Queries::new();
        let i = q.ask(&ASK).unwrap();
        assert_eq!(q.waiting(), 1);
        assert_eq!(q.take(i), None, "waits");
        let mut raw = ctx();
        let mut g = GuestCtx::new(&mut raw);
        q.update(&mut g, |_, a| {
            assert_eq!(*a, ASK);
            Some(Answer::Point([1.0, 118.5, -3.0]))
        });
        assert_eq!(q.waiting(), 0);
        assert_eq!(q.take(i), Some(Answer::Point([1.0, 118.5, -3.0])));
        assert_eq!(q.take(i), None, "the slot freed");
        // (a query the game refused reads as no navmesh)
        let i = q.ask(&ASK).unwrap();
        q.update(&mut g, |_, _| None);
        assert_eq!(q.take(i), Some(Answer::NoNavMesh));
    }

    #[test]
    fn a_cancelled_query_is_freed_or_dropped_for_the_update() {
        let q = Queries::new();
        let i = q.ask(&ASK).unwrap();
        q.cancel(i);
        assert_eq!(q.waiting(), 0, "freed at once");
        let mut raw = ctx();
        let mut g = GuestCtx::new(&mut raw);
        let mut made = 0;
        q.update(&mut g, |_, _| {
            made += 1;
            Some(Answer::Nothing)
        });
        assert_eq!(made, 0, "not made");
        // (given up while being made: dropped, then freed by the update)
        let i = q.ask(&ASK).unwrap();
        q.update(&mut g, |_, _| {
            q.cancel(i);
            Some(Answer::Nothing)
        });
        assert_eq!(q.slots[i].state.load(Ordering::Acquire), FREE);
        assert_eq!(q.take(i), None);
    }

    #[test]
    fn every_slot_taken_refuses_an_ask() {
        let q = Queries::new();
        for _ in 0..QUERIES {
            assert!(q.ask(&ASK).is_some());
        }
        assert_eq!(q.ask(&ASK), None);
    }

    #[test]
    fn updates_bound_batches_and_give_later_slots_a_turn() {
        let q = Queries::new();
        let slots: Vec<_> = (0..QUERIES).map(|_| q.ask(&ASK).unwrap()).collect();
        let mut raw = ctx();
        let mut g = GuestCtx::new(&mut raw);
        for batch in 0..QUERIES / QUERIES_PER_UPDATE {
            let mut made = 0;
            q.update(&mut g, |_, _| {
                made += 1;
                Some(Answer::Nothing)
            });
            assert_eq!(made, QUERIES_PER_UPDATE);
            for &i in &slots[batch * QUERIES_PER_UPDATE..(batch + 1) * QUERIES_PER_UPDATE] {
                assert_eq!(q.take(i), Some(Answer::Nothing));
                // Refill earlier slots; they must not starve the later ones.
                assert_eq!(q.ask(&ASK), Some(i));
            }
        }
    }

    /// A made-up navmesh manager whose query finds the floor 1.5 m below a position within 2 m, and records each
    /// request as the game's call would read it.
    fn game(stack: u64, manager: u64) -> std::rc::Rc<std::cell::RefCell<Vec<Vec<u8>>>> {
        const VAR: u64 = 0x8100_0000;
        fake::reset();
        locations::reset();
        fake::map(stack, 0x2000);
        fake::map(VAR, 0x100);
        fake::write_u64(VAR, manager);
        locations::set(Location::nav_manager, VAR);
        locations::set(Location::nav_closest, 0x8400_0000);
        let seen = std::rc::Rc::new(std::cell::RefCell::new(Vec::new()));
        let log = std::rc::Rc::clone(&seen);
        fake::add_function(0x8400_0000, move |a| {
            assert_eq!(a[0], 0x8800_0000, "the manager");
            assert_eq!(a[3], 0, "no face info asked");
            let req = fake::read(a[1], layout::REQ_SIZE as usize);
            log.borrow_mut().push(req.clone());
            let f = |o: u64| f32::from_le_bytes(req[o as usize..o as usize + 4].try_into().unwrap());
            let (x, y, z, r) =
                (f(layout::REQ_POS), f(layout::REQ_POS + 4), f(layout::REQ_POS + 8), f(layout::REQ_RADIUS));
            if r < 1.5 {
                return CallResult::default();
            }
            for (k, v) in [x, y - 1.5, z].iter().enumerate() {
                fake::write_u32(a[2] + 4 * k as u64, v.to_bits());
            }
            CallResult { x0: 1, ..CallResult::default() }
        });
        seen
    }

    #[test]
    fn the_request_is_built_as_the_games_callers_build_it() {
        const STACK: u64 = 0x8000_0000;
        let seen = game(STACK, 0x8800_0000);
        let mut raw = ctx();
        raw.x[31] = STACK + 0x2000;
        let mut g = GuestCtx::new(&mut raw);
        assert_eq!(closest(&mut g, &ASK), Some(Answer::Point([1.0, 118.5, -3.0])));
        let req = seen.borrow()[0].clone();
        let i32_at = |o: u64| i32::from_le_bytes(req[o as usize..o as usize + 4].try_into().unwrap());
        let u64_at = |o: u64| u64::from_le_bytes(req[o as usize..o as usize + 8].try_into().unwrap());
        let f = |o: u64| f32::from_le_bytes(req[o as usize..o as usize + 4].try_into().unwrap());
        assert_eq!(i32_at(layout::REQ_TYPE), 0, "the map's first character type");
        assert_eq!([f(layout::REQ_POS), f(layout::REQ_POS + 4), f(layout::REQ_POS + 8)], ASK.position);
        assert_eq!(f(layout::REQ_RADIUS), 2.0);
        assert_eq!((u64_at(layout::REQ_FILTER), u64_at(layout::REQ_OBJECT)), (0, 0), "the default filter, no object");
        assert_eq!(&req[layout::REQ_FLAGS as usize..layout::REQ_FLAGS as usize + 2], &[0, 0], "no flags");
        // (below the stack, 16-byte aligned, clear of the caller's frame)
        let at = (STACK + 0x2000 - layout::REQ_SIZE - layout::OUT_SIZE - layout::STACK_GAP) & !0xf;
        assert_eq!(fake::read(at + layout::REQ_RADIUS, 4), 2.0f32.to_le_bytes());
    }

    #[test]
    fn nothing_near_no_manager_and_a_bad_ask_answer_without_a_point() {
        const STACK: u64 = 0x8000_0000;
        let seen = game(STACK, 0x8800_0000);
        let mut raw = ctx();
        raw.x[31] = STACK + 0x2000;
        let mut g = GuestCtx::new(&mut raw);
        // (too small a radius for the made-up floor: none found)
        assert_eq!(closest(&mut g, &Ask { radius: 1.0, ..ASK }), Some(Answer::Nothing));
        // (a position or radius that is no number: not asked of the game)
        let n = seen.borrow().len();
        assert_eq!(closest(&mut g, &Ask { position: [f32::NAN, 0.0, 0.0], ..ASK }), Some(Answer::Nothing));
        assert_eq!(closest(&mut g, &Ask { radius: 0.0, ..ASK }), Some(Answer::Nothing));
        assert_eq!(seen.borrow().len(), n, "not asked of the game");
        // (no manager now: the title screen, a load)
        fake::write_u64(0x8100_0000, 0);
        assert_eq!(closest(&mut g, &ASK), Some(Answer::NoNavMesh));
        assert_eq!(seen.borrow().len(), n, "not asked of the game");
    }

    #[test]
    fn the_test_navmesh_answers_a_path_through_the_areas_that_meet() {
        let room = TestArea { min: [0.0, 0.0], max: [10.0, 10.0], y: 1.0 };
        let hall = TestArea { min: [10.0, 4.0], max: [30.0, 6.0], y: 1.0 };
        let far = TestArea { min: [50.0, 0.0], max: [60.0, 10.0], y: 1.0 };
        let areas = [room, hall, far];
        // (one area: straight)
        assert_eq!(
            test_path(&areas, [1.0, 1.0, 1.0], [9.0, 1.0, 9.0], 2.0),
            Answer::Path { points: vec![[1.0, 1.0, 1.0], [9.0, 1.0, 9.0]], complete: true }
        );
        // (the room to the hall's end: by the middle of the edge they share)
        assert_eq!(
            test_path(&areas, [2.0, 1.0, 2.0], [29.0, 1.0, 5.0], 2.0),
            Answer::Path { points: vec![[2.0, 1.0, 2.0], [10.0, 1.0, 5.0], [29.0, 1.0, 5.0]], complete: true }
        );
        // (no way to the far room, an end off the navmesh)
        assert_eq!(test_path(&areas, [2.0, 1.0, 2.0], [55.0, 1.0, 5.0], 2.0), Answer::Nothing);
        assert_eq!(test_path(&areas, [2.0, 1.0, 2.0], [40.0, 1.0, 5.0], 2.0), Answer::Nothing);
    }

    #[test]
    fn a_path_is_complete_when_it_ends_at_the_goal() {
        assert_eq!(path_answer(vec![], false, [0.0; 3], 1.0), Answer::Nothing);
        let near = path_answer(vec![[0.0; 3], [5.0, 0.0, 0.5]], false, [5.0, 0.0, 0.0], 1.0);
        assert_eq!(near, Answer::Path { points: vec![[0.0; 3], [5.0, 0.0, 0.5]], complete: true });
        let short = path_answer(vec![[0.0; 3], [3.0, 0.0, 0.0]], false, [5.0, 0.0, 0.0], 1.0);
        assert!(matches!(short, Answer::Path { complete: false, .. }), "ends 2 m short");
        let cut = path_answer(vec![[0.0; 3], [5.0, 0.0, 0.0]], true, [5.0, 0.0, 0.0], 1.0);
        assert!(matches!(cut, Answer::Path { complete: false, .. }), "cut at the most points");
    }

    /// A made-up game for the path search: its constructors, allocator and release as functions, and a search that
    /// records the input it is given and answers three points; the record of what it saw.
    fn read_u64(at: u64) -> u64 {
        u64::from_le_bytes(fake::read(at, 8).try_into().unwrap())
    }

    fn read_u32(at: u64) -> u32 {
        u32::from_le_bytes(fake::read(at, 4).try_into().unwrap())
    }

    fn path_game(stack: u64) -> std::rc::Rc<std::cell::RefCell<Vec<String>>> {
        const VAR: u64 = 0x8100_0000;
        const MGR: u64 = 0x8800_0000;
        const WORLD: u64 = 0x8810_0000;
        const COLL: u64 = 0x8820_0000;
        const HEAP: u64 = 0x8900_0000;
        const TABLE: u64 = 0x8a00_0000;
        fake::reset();
        locations::reset();
        fake::map(stack, 0x4000);
        for (at, size) in [(VAR, 0x100), (MGR, 0x100), (WORLD, 0x200), (HEAP, 0x1000), (TABLE, 0x100)] {
            fake::map(at, size);
        }
        fake::write_u64(VAR, MGR);
        fake::write_u64(VAR + 8, TABLE);
        fake::write_u64(MGR, WORLD);
        fake::write_u64(WORLD + layout::WORLD_COLLECTION, COLL);
        fake::write_u64(TABLE, 0x8400_0100);
        locations::set(Location::nav_manager, VAR);
        locations::set(Location::nav_allocator, VAR + 8);
        let seen = std::rc::Rc::new(std::cell::RefCell::new(Vec::new()));
        let fns: [(Location, u64); 4] = [
            (Location::nav_pathInput, 0x8400_0200),
            (Location::nav_pathOutput, 0x8400_0300),
            (Location::nav_findPath, 0x8400_0400),
            (Location::nav_release, 0x8400_0500),
        ];
        for (l, at) in fns {
            locations::set(l, at);
        }
        let log = std::rc::Rc::clone(&seen);
        fake::add_function(0x8400_0100, move |a| {
            log.borrow_mut().push(format!("alloc {:#x}", read_u64(a[1])));
            CallResult { x0: HEAP, ..CallResult::default() }
        });
        // (the input's constructor: its limit as the game's sets it, its start's up left zero and a stale flag)
        fake::add_function(0x8400_0200, |a| {
            fake::write_u32(a[0] + layout::INPUT_ITERATIONS, 100_000);
            fake::write_u32(a[0] + layout::INPUT_START + layout::POINT_FLAG, 1);
            CallResult::default()
        });
        let log = std::rc::Rc::clone(&seen);
        fake::add_function(0x8400_0300, move |a| {
            log.borrow_mut().push(format!("output {:#x}", a[0]));
            CallResult::default()
        });
        let log = std::rc::Rc::clone(&seen);
        fake::add_function(0x8400_0400, move |a| {
            assert_eq!(a[0], COLL, "the world's streaming collection");
            let (input, out) = (a[1], a[2]);
            let f = |at: u64| f32::from_bits(read_u32(at));
            let start = input + layout::INPUT_START;
            let goals = read_u64(input + layout::INPUT_GOALS);
            log.borrow_mut().push(format!(
                "find from {},{},{} key {:#x} to {},{},{} key {:#x} up {} {} flags {} {} goals {} cap {:#x} search {} {} iterations {}",
                f(start), f(start + 4), f(start + 8), read_u64(start + layout::POINT_KEY),
                f(goals), f(goals + 4), f(goals + 8), read_u64(goals + layout::POINT_KEY),
                f(start + layout::POINT_UP + 4), f(goals + layout::POINT_UP + 4),
                read_u32(start + layout::POINT_FLAG) & 0xff, read_u32(goals + layout::POINT_FLAG) & 0xff,
                read_u32(input + layout::INPUT_GOALS + 8), read_u32(input + layout::INPUT_GOALS + 12),
                f(input + layout::INPUT_SEARCH), f(input + layout::INPUT_SEARCH + 4),
                read_u32(input + layout::INPUT_ITERATIONS),
            ));
            // (three points, in the output's array, the game's stride)
            let data = HEAP + 0x200;
            for (i, p) in [[1.0f32, 0.0, 1.0], [4.0, 0.0, 1.0], [4.0, 0.0, 8.0]].iter().enumerate() {
                for (k, v) in p.iter().enumerate() {
                    fake::write_u32(data + layout::PATH_POINT * i as u64 + 4 * k as u64, v.to_bits());
                }
            }
            fake::write_u64(out + layout::OUTPUT_PATH, data);
            fake::write_u32(out + layout::OUTPUT_PATH + 8, 3);
            CallResult::default()
        });
        let log = std::rc::Rc::clone(&seen);
        fake::add_function(0x8400_0500, move |a| {
            log.borrow_mut().push(format!("release {:#x}", a[0]));
            CallResult::default()
        });
        seen
    }

    #[test]
    fn a_path_is_searched_as_the_games_requests_search_and_its_output_released() {
        const STACK: u64 = 0x8000_0000;
        let seen = path_game(STACK);
        let mut raw = ctx();
        raw.x[31] = STACK + 0x4000;
        let mut g = GuestCtx::new(&mut raw);
        let ask = Ask { position: [1.0, 0.2, 1.0], radius: 1.5, to: Some([4.0, 0.0, 8.5]) };
        assert_eq!(
            path(&mut g, &ask),
            Some(Answer::Path { points: vec![[1.0, 0.0, 1.0], [4.0, 0.0, 1.0], [4.0, 0.0, 8.0]], complete: true })
        );
        assert_eq!(
            *seen.borrow(),
            [
                "alloc 0x90".to_owned(),
                "output 0x89000000".to_owned(),
                "find from 1,0.2,1 key 0xffffffffffffffff to 4,0,8.5 key 0xffffffffffffffff up 1 1 flags 0 0 goals 1 cap 0x80000001 \
                 search 1.5 1.5 iterations 10000"
                    .to_owned(),
                "release 0x89000000".to_owned(),
            ]
        );
        // (no manager: the title screen, a load)
        fake::write_u64(0x8100_0000, 0);
        assert_eq!(path(&mut g, &ask), Some(Answer::NoNavMesh));
    }

    #[test]
    fn the_feature_needs_the_call_the_manager_and_the_site() {
        fake::reset();
        locations::reset();
        assert_eq!(features(), 0);
        fake::add_function(0x8400_0000, |_| CallResult::default());
        locations::set(Location::nav_closest, 0x8400_0000);
        locations::set(Location::nav_manager, 0x8100_0000);
        assert_eq!(features() & CLOSEST != 0, SiteId::by_name(SITE).is_some());
    }
}
