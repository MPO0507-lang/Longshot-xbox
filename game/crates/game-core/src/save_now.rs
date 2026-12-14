//! The power menu requests an autosave on the main thread at the end of a frame.
//! During a game pause, all three Save actions use the pause menu's writer directly.
//! The request succeeds only when its own files commit and mod storage finishes.

use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Mutex, MutexGuard, PoisonError};

use host_sys::files::SaveProgress;

mod transaction;
use transaction::Ticket;
pub(crate) use transaction::requested;
pub use transaction::{Slots, StorageReceipt, Target, choosing, chosen, install, mapped, rejected};

use crate::call::{self, Caller};
use crate::locations::Location;
use crate::mem;
use crate::pause::PauseType;

/// How long a save may take to be committed before it counts as not made.
pub const WAIT_NS: i64 = 10_000_000_000;
/// Normal saves started in 254–424 ms in tests on one CPU core, including a run with writes capped at 1 MB/s.
/// Allow two seconds before reporting a delay. The host sees file opens, so the cause is an estimate.
pub const HOLD_NS: i64 = 2_000_000_000;

/// The request's reason. The save manager holds every other one back while its timer runs (shortly after a load or a
/// save); this one is the player's own, so it is not.
const REASON: u64 = 0;
/// The component of the holder the save manager is (`saves.managerOf`).
const MANAGER: u64 = 12;

/// The reason the menu gives when a save fails. Each value indexes [`WHYS`] in the published status.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
enum Why {
    /// None of the others (a timeout, a build or a moment with no save manager).
    #[default]
    Other = 0,
    /// The title screen or the file select is up.
    Title = 1,
    Loading = 2,
    /// A conversation, cutscene or movie is playing.
    Cutscene = 3,
    /// The game's pause menu is up: it holds its autosaves.
    Paused = 4,
    /// No new save started before the menu stopped waiting. The game may still save later.
    Busy = 5,
    Pending,
    NoSlot,
    OpenFailed,
    CommitFailed,
}

/// Where the save under way is.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
enum At {
    /// None asked for yet.
    #[default]
    Idle,
    /// Asked for, the game not yet told.
    Asked,
    /// `before` is the last save number at request time. Check for a missing write from `hold` onward.
    /// The host must commit by `until`.
    Waiting { before: u32, until: i64, hold: i64 },
    /// Committed.
    Saved,
    /// The menu stopped waiting without confirming a save.
    Failed(Why),
}

/// The menu keeps the specific action to run after a successful save.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum Intent {
    /// Report the result and keep playing.
    #[default]
    Save,
    /// The player can cancel the exit while the write finishes.
    SaveThenExit,
}

#[derive(Debug, Clone, Copy)]
struct Limits {
    delay: i64,
    commit: i64,
}

impl Default for Limits {
    fn default() -> Self {
        Self::NORMAL
    }
}

impl Limits {
    const NORMAL: Self = Self { delay: HOLD_NS, commit: WAIT_NS };
}

#[derive(Debug, Default)]
struct SaveRequest {
    /// Which request is the latest, counted from 1.
    run: u32,
    at: At,
    /// The latest request came while an earlier one's save was being made: it is made after that one.
    again: bool,
    /// Last write number before a request whose write has yet to start.
    pending_before: Option<u32>,
    /// Only Save and Quit or Save and Restart can have a pending exit to cancel.
    intent: Intent,
    limits: Limits,
    cancelled: bool,
    ticket: Option<Ticket>,
}

impl SaveRequest {
    fn busy(&self) -> bool {
        matches!(self.at, At::Asked | At::Waiting { .. })
    }

    /// A save asked for: always a new one, of the game as it is now or later.
    fn ask(&mut self, intent: Intent) {
        self.intent = intent;
        self.cancelled = false;
        self.run = self.run.wrapping_add(1);
        if matches!(self.at, At::Waiting { .. }) {
            self.again = true;
        } else {
            self.at = At::Asked;
        }
    }

    fn cancel(&mut self, run: u32) {
        if run != self.run || self.intent != Intent::SaveThenExit || !self.busy() {
            return;
        }
        self.cancelled = true;
        self.again = false;
        if self.at == At::Asked {
            self.at = At::Failed(Why::Other);
        }
    }

    #[cfg(test)]
    fn step(
        &mut self,
        now: i64,
        saves: SaveProgress,
        refusal: impl FnOnce() -> Option<Why>,
        request: impl FnOnce() -> bool,
    ) {
        let verified = matches!(self.at, At::Waiting { before, .. } if transaction::files_finished(before, saves));
        self.advance(
            now,
            saves,
            || refusal().map_or(Ok(false), Err),
            |_| request().then_some(None).ok_or(Why::Other),
            Ok(verified),
        );
    }

    /// Check for a refusal before calling the save manager. On later frames, check the host's write progress.
    fn advance(
        &mut self,
        now: i64,
        saves: SaveProgress,
        availability: impl FnOnce() -> Result<bool, Why>,
        request: impl FnOnce(bool) -> Result<Option<Ticket>, Why>,
        verified: Result<bool, Why>,
    ) {
        // Once the write starts, a retry records its number in `before`. A late commit of that
        // write cannot satisfy the retry, and a discarded write may never commit.
        if self.pending_before.is_some_and(|before| saves.begun > before) {
            self.pending_before = None;
        }
        let over = match self.at {
            At::Asked => {
                let submitted = availability().and_then(|paused| {
                    // The game can combine two requests until the first write starts. Mod storage
                    // keeps its snapshot until the progress file closes.
                    if self.pending_before.is_some() {
                        Err(Why::Pending)
                    } else if saves.writing {
                        Err(Why::Other)
                    } else {
                        request(paused)
                    }
                });
                match submitted {
                    Err(why) => At::Failed(why),
                    Ok(ticket) => {
                        self.ticket = ticket;
                        self.pending_before = Some(saves.begun);
                        self.at = At::Waiting {
                            before: saves.begun,
                            until: now.saturating_add(self.limits.commit),
                            hold: now.saturating_add(self.limits.delay),
                        };
                        return;
                    }
                }
            }
            At::Waiting { .. } if verified.is_err() => {
                let why = verified.unwrap_err();
                if why == Why::NoSlot {
                    self.pending_before = None;
                }
                At::Failed(why)
            }
            At::Waiting { until, .. }
                if verified == Ok(true) && saves.done_ns <= until && (self.intent == Intent::Save || now <= until) =>
            {
                At::Saved
            }
            // Leave the request with the game. Clearing it can stall the save manager and block every
            // subsequent save until the game restarts.
            At::Waiting { before, hold, .. } if now >= hold && saves.begun == before => At::Failed(Why::Busy),
            At::Waiting { until, .. } if now >= until => At::Failed(Why::Other),
            _ => return,
        };
        self.ticket = None;
        self.at = if std::mem::take(&mut self.again) {
            At::Asked
        } else if self.cancelled {
            At::Failed(Why::Other)
        } else {
            over
        };
    }

    fn state(&self) -> u8 {
        match self.at {
            At::Idle => 0,
            At::Asked | At::Waiting { .. } => 1,
            At::Saved => 2,
            At::Failed(_) => 3,
        }
    }

    /// Why it failed ([`WHYS`]'s index), 0 when it did not.
    fn why(&self) -> u8 {
        match self.at {
            At::Failed(why) => why as u8,
            _ => 0,
        }
    }
}

/// The state's names, by [`SaveRequest::state`].
const STATES: [&str; 4] = ["", "saving", "saved", "failed"];
/// The failures' reasons, by [`SaveRequest::why`]: `""` for any other.
const WHYS: [&str; 10] =
    ["", "title", "loading", "cutscene", "paused", "busy", "pending", "no_slot", "open_failed", "commit_failed"];

static SAVE: Mutex<SaveRequest> = Mutex::new(SaveRequest {
    run: 0,
    at: At::Idle,
    again: false,
    pending_before: None,
    intent: Intent::Save,
    limits: Limits::NORMAL,
    cancelled: false,
    ticket: None,
});
/// [`status`] without the lock, read every frame: the run, then the reason in the second byte and the state in the low
/// byte.
static STATUS: AtomicU64 = AtomicU64::new(0);

fn save() -> MutexGuard<'static, SaveRequest> {
    SAVE.lock().unwrap_or_else(PoisonError::into_inner)
}

fn publish(s: &SaveRequest) {
    STATUS.store(u64::from(s.run) << 16 | u64::from(s.why()) << 8 | u64::from(s.state()), Ordering::Release);
}

/// Submit a menu request. The main thread rechecks availability before telling the game.
pub fn ask(intent: Intent) {
    let mut s = save();
    s.ask(intent);
    publish(&s);
}

/// Cancel only the matching exit. A submitted save still needs its storage and caption updates.
pub fn cancel_power(run: u32) {
    let mut s = save();
    s.cancel(run);
    publish(&s);
}

/// A test's status in place of the real one, until `None`.
#[cfg(feature = "fake")]
static SAID: Mutex<Option<(u32, String, String)>> = Mutex::new(None);

/// Override the request number, state and reason returned by [`status`] in menu tests.
#[cfg(feature = "fake")]
pub fn set_for_tests(said: Option<(u32, &str, &str)>) {
    *SAID.lock().unwrap_or_else(PoisonError::into_inner) =
        said.map(|(run, state, why)| (run, state.to_owned(), why.to_owned()));
}

/// The latest request: which, its state (`""` none yet, `"saving"`, `"saved"` or `"failed"`), and when it failed, why
/// (one of the entries in `WHYS`).
#[must_use]
pub fn status() -> (u32, &'static str, &'static str) {
    #[cfg(feature = "fake")]
    if let Some((run, state, why)) = SAID.lock().unwrap_or_else(PoisonError::into_inner).as_ref() {
        let name = |names: &[&'static str], by: &str| names.iter().find(|s| *s == &by).copied().unwrap_or("");
        return (*run, name(&STATES, state), name(&WHYS, why));
    }
    let v = STATUS.load(Ordering::Acquire);
    (
        u32::try_from(v >> 16).unwrap_or(0),
        STATES.get((v & 0xff) as usize).copied().unwrap_or(""),
        WHYS.get(((v >> 8) & 0xff) as usize).copied().unwrap_or(""),
    )
}

/// What of the game says whether there is progress to save now.
#[derive(Debug, Clone, Copy, Default)]
struct Game {
    /// The title screen or the file select is up.
    title: bool,
    loading: bool,
    event: bool,
    movie: bool,
    /// The game's pause menu is up.
    paused: bool,
    /// A map is named, and Link has updated in this run. (However long ago: the game's own pause menu stops him.)
    played: bool,
}

impl Game {
    fn now(held: Option<u32>) -> Self {
        let mgr = crate::flags::GameData::current();
        Self {
            title: crate::menus::title_up(),
            loading: mgr.and_then(crate::state::loading) == Some(true),
            event: crate::state::event() == Some(true),
            movie: crate::video::movie_playing(),
            paused: pause_menu_up(held, crate::menus::pause_up),
            played: mgr.and_then(crate::state::map).is_some_and(|m| !m.is_empty())
                && crate::player::seen_ns().is_some(),
        }
    }

    /// Choose the direct writer only while the game holds a stable pause.
    fn availability(self, held: Option<u32>) -> Result<bool, Why> {
        match self.refusal() {
            None => Ok(false),
            Some(Why::Paused) if self.played && held == Some(PauseType::Game.bit()) => Ok(true),
            Some(why) => Err(why),
        }
    }

    /// Reject the request before it reaches the save manager. The title screen can also set the loading flag.
    fn refusal(self) -> Option<Why> {
        if self.title {
            Some(Why::Title)
        } else if self.loading {
            Some(Why::Loading)
        } else if self.event || self.movie {
            Some(Why::Cutscene)
        } else if self.paused {
            Some(Why::Paused)
        } else if !self.played {
            Some(Why::Other)
        } else {
            None
        }
    }
}

/// Fall back to the pause screen's updates only when the pause manager is unavailable.
fn pause_menu_up(types: Option<u32>, recent_menu: impl FnOnce() -> bool) -> bool {
    types.map_or_else(recent_menu, |held| held & crate::pause::GAME_MENU != 0)
}

/// A delayed native request can outlive its mod snapshot. Check the manager itself before
/// accepting a new request, even when the host has no open file.
pub fn ready_manager(caller: &mut impl Caller) -> Result<u64, &'static str> {
    let holder = mem::read_ptr(Location::saves_managerHolder.addr(), 0)
        .and_then(|p| mem::read_ptr(p, 0))
        .ok_or("no manager holder")?;
    let manager = call::at(caller, Location::saves_managerOf, &[holder, MANAGER]).map_err(|_| "manager unavailable")?;
    if manager == 0
        || call::at(caller, Location::saves_pausedReady, &[manager]).map_err(|_| "readiness unavailable")? & 1 == 0
    {
        return Err("native writer busy");
    }
    Ok(manager)
}

fn request(caller: &mut impl Caller) -> Result<(), Why> {
    let manager = ready_manager(caller).map_err(transaction::unavailable)?;
    let accepted = call::at(caller, Location::saves_request, &[manager, REASON, 0]).map_err(|_| Why::Other)?;
    if accepted & 1 == 0 {
        return Err(Why::Other);
    }
    Ok(())
}

/// A frame's end, on the main thread.
pub fn step(caller: &mut call::OwnThread, storage: impl FnOnce() -> StorageReceipt) {
    // (idle: one atomic read)
    if STATUS.load(Ordering::Acquire) & 0xff != 1 {
        return;
    }
    let mut s = save();
    if !s.busy() {
        return;
    }
    let before = s.at;
    let now = host_sys::time::now_ns();
    let progress = host_sys::files::save_progress();
    let prior_requests = transaction::requests();
    let receipt = storage();
    let run = s.run;
    let verified = s.ticket.as_mut().map_or(Err(Why::Other), |t| t.check(caller, progress, receipt));
    s.advance(
        now,
        progress,
        || {
            let held = crate::pause::types();
            Game::now(held).availability(held)
        },
        |paused| Ticket::submit(caller, paused, progress, receipt, prior_requests, run).map(Some),
        verified,
    );
    if !matches!(s.at, At::Waiting { .. }) {
        transaction::finish(s.run, s.at);
    }
    publish(&s);
    if s.at != before {
        let (state, why) = (STATES[usize::from(s.state())], WHYS[usize::from(s.why())]);
        if why.is_empty() {
            host_sys::log::info(&format!("save now: {state}"));
        } else {
            host_sys::log::info(&format!("save now: {state} ({why})"));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn saves(begun: u32, done: u32, done_ns: i64) -> SaveProgress {
        SaveProgress { begun, writing: false, done, done_ns, ..SaveProgress::default() }
    }

    fn told(s: &mut SaveRequest, begun: u32) {
        s.step(0, saves(begun, 0, 0), || None, || true);
    }

    fn look(s: &mut SaveRequest, now: i64, p: SaveProgress) {
        s.step(now, p, || unreachable!(), || unreachable!());
    }

    #[test]
    fn ordinary_saves_require_an_idle_manager_and_native_acceptance() {
        use crate::locations::fake as locations;
        use host_sys::{call::CallResult, fake};

        const PTR: u64 = 0x8600_0000;
        fake::reset();
        locations::reset();
        fake::map(PTR, 64);
        fake::set_own_sp(Some(0x7000));
        locations::set(Location::saves_managerHolder, PTR);
        fake::write_u64(PTR, PTR + 8);
        fake::write_u64(PTR + 8, PTR + 16);
        locations::set(Location::saves_managerOf, PTR + 128);
        fake::add_function(PTR + 128, |_| CallResult { x0: PTR + 32, ..CallResult::default() });
        for (i, (idle, accepted, result)) in
            [(0, 1, Err(Why::Pending)), (1, 0, Err(Why::Other)), (1, 2, Err(Why::Other)), (1, 1, Ok(()))]
                .into_iter()
                .enumerate()
        {
            let ready = PTR + 256 + i as u64 * 32;
            locations::set(Location::saves_pausedReady, ready);
            locations::set(Location::saves_request, ready + 16);
            fake::add_function(ready, move |_| CallResult { x0: idle, ..CallResult::default() });
            fake::add_function(ready + 16, move |_| {
                assert_eq!(idle, 1);
                CallResult { x0: accepted, ..CallResult::default() }
            });
            assert_eq!(request(&mut call::OwnThread), result);
        }
    }

    #[test]
    fn only_a_save_begun_after_the_request_counts() {
        let mut s = SaveRequest::default();
        s.ask(Intent::Save);
        told(&mut s, 3);
        // (one begun before the request, committed after it)
        look(&mut s, 1, saves(3, 3, 1));
        assert_eq!((s.run, s.state()), (1, 1));
        look(&mut s, 2, saves(4, 4, 2));
        assert_eq!((s.run, s.state()), (1, 2));
    }

    #[test]
    fn the_deadline_is_the_commit_s_not_the_look_s() {
        let mut s = SaveRequest::default();
        s.ask(Intent::Save);
        told(&mut s, 0);
        look(&mut s, WAIT_NS + 5, saves(1, 1, WAIT_NS + 1));
        assert_eq!(s.state(), 3, "committed too late");
        s.ask(Intent::Save);
        told(&mut s, 1);
        look(&mut s, WAIT_NS + 5, saves(2, 2, WAIT_NS - 1));
        assert_eq!(s.state(), 2, "in time, seen late");
    }

    #[test]
    fn a_request_during_a_save_is_made_after_it() {
        let mut s = SaveRequest::default();
        s.ask(Intent::Save);
        told(&mut s, 0);
        s.ask(Intent::Save);
        look(&mut s, 1, saves(1, 1, 1));
        assert_eq!((s.run, s.state()), (2, 1), "the first save does not answer the second request");
        told(&mut s, 1);
        look(&mut s, 2, saves(1, 1, 1));
        assert_eq!(s.state(), 1);
        look(&mut s, 3, saves(2, 2, 3));
        assert_eq!((s.run, s.state()), (2, 2));
    }

    #[test]
    fn refused_or_never_committed_fails() {
        let mut s = SaveRequest::default();
        s.ask(Intent::Save);
        s.step(0, saves(0, 0, 0), || None, || false);
        assert_eq!((s.state(), s.why()), (3, 0), "the game did not take the request");
        s.ask(Intent::Save);
        told(&mut s, 0);
        look(&mut s, WAIT_NS, saves(1, 0, 0));
        assert_eq!((s.run, s.state(), s.why()), (2, 3, 0));
        s.ask(Intent::Save);
        s.step(WAIT_NS + 1, saves(1, 0, 0), || None, || true);
        look(&mut s, WAIT_NS + 2, saves(1, 1, WAIT_NS + 2));
        assert_eq!((s.run, s.state()), (3, 1), "the timed-out write cannot answer the retry");
        look(&mut s, WAIT_NS + 3, saves(2, 2, WAIT_NS + 3));
        assert_eq!(s.at, At::Saved);
    }

    #[test]
    fn a_retry_can_save_after_a_discarded_write() {
        let mut s = SaveRequest::default();
        s.ask(Intent::Save);
        told(&mut s, 0);
        // The host opened progress.sav but discarded the write. Its number never becomes done.
        look(&mut s, HOLD_NS, saves(1, 0, 0));
        look(&mut s, WAIT_NS, saves(1, 0, 0));
        assert_eq!(s.at, At::Failed(Why::Other));

        // Storage is writable again. No other save has committed in the meantime.
        let retry = 60_000_000_000;
        s.ask(Intent::Save);
        let mut requested = false;
        s.step(
            retry,
            saves(1, 0, 0),
            || None,
            || {
                requested = true;
                true
            },
        );
        assert!(requested, "the retry never reached the save manager");
        look(&mut s, retry + 1, saves(2, 0, 0));
        assert_eq!(s.state(), 1);
        look(&mut s, retry + 2, saves(2, 2, retry + 2));
        assert_eq!((s.run, s.at), (2, At::Saved));
    }

    #[test]
    fn a_retry_cannot_replace_the_mod_snapshot_before_the_progress_file_closes() {
        let mut s = SaveRequest::default();
        s.ask(Intent::Save);
        told(&mut s, 0);
        let open = SaveProgress { writing: true, ..saves(1, 0, 0) };
        look(&mut s, WAIT_NS, open);
        s.ask(Intent::Save);
        s.step(WAIT_NS + 1, open, || None, || unreachable!("the first write still needs its snapshot"));
        assert_eq!(s.at, At::Failed(Why::Other));

        s.ask(Intent::Save);
        s.step(WAIT_NS + 2, saves(1, 0, 0), || None, || true);
        look(&mut s, WAIT_NS + 3, saves(2, 2, WAIT_NS + 3));
        assert_eq!(s.at, At::Saved);
    }

    #[test]
    fn only_the_pause_menu_blocks_a_save_by_pause_type() {
        for kind in PauseType::ALL {
            let menu = matches!(kind, PauseType::PreGame | PauseType::Game | PauseType::PostGame);
            assert_eq!(pause_menu_up(Some(kind.bit()), || unreachable!()), menu, "{kind:?}");
        }
        assert!(!pause_menu_up(Some(0), || true));
        assert!(pause_menu_up(None, || true));
        assert!(!pause_menu_up(None, || false));
    }

    #[test]
    fn the_title_screen_is_known_before_game_data_exists() {
        use host_sys::fake;

        fake::reset();
        crate::locations::fake::reset();
        fake::set_now(1);
        crate::menus::note_screen(crate::layout::menus::TITLE_SCREEN_VTABLE);
        assert!(crate::flags::GameData::current().is_none());
        assert_eq!(Game::now(None).refusal(), Some(Why::Title));
    }

    #[test]
    fn without_the_pause_manager_only_the_pause_screen_counts() {
        use crate::layout::menus::{KEY_ITEMS_VTABLE, PANEL_FRAME_VTABLE, PAUSE_SCREEN_VTABLE, THREADS_VTABLE};
        use host_sys::fake;

        fake::reset();
        crate::locations::fake::reset();
        fake::set_now(1);
        assert!(crate::pause::types().is_none());
        for screen in [PANEL_FRAME_VTABLE, KEY_ITEMS_VTABLE, THREADS_VTABLE, PAUSE_SCREEN_VTABLE] {
            crate::menus::note_screen(screen);
            assert!(crate::menus::up_now());
            assert_eq!(Game::now(None).paused, screen == PAUSE_SCREEN_VTABLE, "screen {screen:#x}");
        }
        fake::advance(200_000_000);
        assert!(!Game::now(None).paused);
    }

    #[test]
    fn the_pause_writer_requires_a_stable_game_pause_and_active_playthrough() {
        let paused = Game { paused: true, played: true, ..Game::default() };
        let game = PauseType::Game.bit();
        assert_eq!(paused.availability(Some(game)), Ok(true));
        for held in [
            None,
            Some(0),
            Some(PauseType::PreGame.bit()),
            Some(PauseType::PostGame.bit()),
            Some(game | PauseType::Debug.bit()),
        ] {
            assert_eq!(paused.availability(held), Err(Why::Paused));
        }
        for blocked in [
            Game { played: false, ..paused },
            Game { title: true, ..paused },
            Game { loading: true, ..paused },
            Game { event: true, ..paused },
            Game { movie: true, ..paused },
            Game { paused: false, ..paused },
        ] {
            assert_ne!(blocked.availability(Some(game)), Ok(true));
        }
    }

    #[test]
    fn a_refusal_says_why() {
        let play = Game { played: true, ..Game::default() };
        assert_eq!(play.refusal(), None);
        // (back on the title, the map flag kept)
        assert_eq!(Game { title: true, loading: true, ..play }.refusal(), Some(Why::Title));
        assert_eq!(Game { loading: true, ..play }.refusal(), Some(Why::Loading));
        assert_eq!(Game { event: true, ..play }.refusal(), Some(Why::Cutscene));
        assert_eq!(Game { movie: true, ..play }.refusal(), Some(Why::Cutscene));
        assert_eq!(Game { paused: true, ..play }.refusal(), Some(Why::Paused));
        assert_eq!(Game::default().refusal(), Some(Why::Other));
        for (why, name) in
            [(Why::Title, "title"), (Why::Loading, "loading"), (Why::Cutscene, "cutscene"), (Why::Paused, "paused")]
        {
            let mut s = SaveRequest::default();
            s.ask(Intent::Save);
            s.step(0, saves(0, 0, 0), || Some(why), || unreachable!());
            assert_eq!((s.state(), WHYS[usize::from(s.why())]), (3, name));
        }
    }

    #[test]
    fn a_late_commit_does_not_revive_a_busy_request() {
        let mut s = SaveRequest::default();
        s.ask(Intent::Save);
        told(&mut s, 0);
        look(&mut s, HOLD_NS - 1, saves(0, 0, 0));
        assert_eq!(s.state(), 1, "before the hold");
        look(&mut s, HOLD_NS, saves(0, 0, 0));
        assert_eq!((s.state(), WHYS[usize::from(s.why())]), (3, "busy"), "no save begun by then");
        look(&mut s, HOLD_NS + 1, saves(1, 1, HOLD_NS + 1));
        assert_eq!(s.at, At::Failed(Why::Busy), "a late commit must not trigger Quit or Restart");
        s.ask(Intent::Save);
        s.step(HOLD_NS + 2, saves(1, 1, HOLD_NS + 1), || None, || true);
        look(&mut s, HOLD_NS + 3, saves(2, 2, HOLD_NS + 3));
        assert_eq!((s.run, s.at), (2, At::Saved));
    }

    #[test]
    fn a_retry_after_a_delay_needs_a_separate_write() {
        let mut s = SaveRequest::default();
        s.ask(Intent::Save);
        told(&mut s, 0);
        look(&mut s, HOLD_NS, saves(0, 0, 0));
        assert_eq!(s.at, At::Failed(Why::Busy));

        s.ask(Intent::Save);
        s.step(HOLD_NS + 1, saves(0, 0, 0), || None, || unreachable!());
        assert_eq!((s.run, s.at), (2, At::Failed(Why::Pending)));
        look(&mut s, HOLD_NS + 3, saves(1, 1, HOLD_NS + 3));
        assert_eq!((s.run, s.at), (2, At::Failed(Why::Pending)));

        s.ask(Intent::Save);
        s.step(HOLD_NS + 4, saves(1, 1, HOLD_NS + 3), || None, || true);
        look(&mut s, HOLD_NS + 5, saves(1, 1, HOLD_NS + 3));
        assert_eq!((s.run, s.state()), (3, 1));
        look(&mut s, HOLD_NS + 6, saves(2, 2, HOLD_NS + 6));
        assert_eq!((s.run, s.at), (3, At::Saved));
    }

    #[test]
    fn a_retry_during_the_hold_cannot_use_the_delayed_write() {
        let mut s = SaveRequest::default();
        s.ask(Intent::Save);
        told(&mut s, 0);
        s.ask(Intent::Save);
        look(&mut s, HOLD_NS, saves(0, 0, 0));
        assert_eq!((s.run, s.at), (2, At::Asked));
        s.step(HOLD_NS + 1, saves(1, 0, 0), || None, || true);
        look(&mut s, HOLD_NS + 2, saves(1, 1, HOLD_NS + 2));
        assert_eq!((s.run, s.state()), (2, 1), "the delayed write cannot answer the retry");
        look(&mut s, HOLD_NS + 3, saves(2, 2, HOLD_NS + 3));
        assert_eq!(s.at, At::Saved);
    }

    #[test]
    fn a_write_seen_after_a_frame_stall_still_counts() {
        let mut s = SaveRequest::default();
        s.ask(Intent::Save);
        told(&mut s, 0);
        look(&mut s, HOLD_NS - 1, saves(0, 0, 0));
        look(&mut s, HOLD_NS + 2, saves(1, 1, HOLD_NS + 1));
        assert_eq!(s.at, At::Saved);
    }

    #[test]
    fn a_save_in_progress_has_until_the_commit_deadline() {
        let mut s = SaveRequest::default();
        s.ask(Intent::Save);
        told(&mut s, 0);
        look(&mut s, HOLD_NS, saves(1, 0, 0));
        assert_eq!(s.state(), 1);
        look(&mut s, WAIT_NS - 1, saves(1, 1, WAIT_NS - 1));
        assert_eq!(s.state(), 2);
    }

    #[test]
    fn the_status_carries_the_reason() {
        let mut s = SaveRequest::default();
        s.ask(Intent::Save);
        s.step(0, saves(0, 0, 0), || Some(Why::Cutscene), || unreachable!());
        publish(&s);
        assert_eq!(status(), (1, "failed", "cutscene"));
        s.ask(Intent::Save);
        publish(&s);
        assert_eq!(status(), (2, "saving", ""), "a new request has no reason yet");
    }

    #[test]
    fn a_power_action_cannot_wait_past_its_deadline_for_storage() {
        let mut s = SaveRequest::default();
        s.ask(Intent::SaveThenExit);
        told(&mut s, 0);
        s.advance(1, saves(1, 1, 1), || unreachable!(), |_| unreachable!(), Ok(false));
        assert!(s.busy());
        look(&mut s, WAIT_NS + 1, saves(1, 1, 1));
        assert_eq!(s.at, At::Failed(Why::Other));
    }

    #[test]
    fn a_failed_open_cannot_let_a_retry_inherit_a_pending_write() {
        let mut s = SaveRequest::default();
        s.ask(Intent::Save);
        told(&mut s, 0);
        s.advance(1, saves(0, 0, 0), || unreachable!(), |_| unreachable!(), Err(Why::OpenFailed));
        assert_eq!(s.at, At::Failed(Why::OpenFailed));
        s.ask(Intent::Save);
        s.step(2, saves(0, 0, 0), || None, || unreachable!());
        assert_eq!(s.at, At::Failed(Why::Pending));
        look(&mut s, 3, saves(1, 1, 3));
        assert_eq!(s.at, At::Failed(Why::Pending));
    }

    #[test]
    fn a_stale_cancel_cannot_disarm_a_new_exit_or_extend_its_deadline() {
        let mut s = SaveRequest { limits: Limits { delay: 2, commit: 5 }, ..SaveRequest::default() };
        s.ask(Intent::SaveThenExit);
        let old = s.run;
        s.cancel(old);
        s.ask(Intent::SaveThenExit);
        s.cancel(old);
        told(&mut s, 0);
        look(&mut s, 1, saves(1, 1, 1));
        assert_eq!(s.at, At::Saved);
        s.ask(Intent::SaveThenExit);
        told(&mut s, 1);
        look(&mut s, 6, saves(2, 2, 4));
        assert_eq!(s.at, At::Failed(Why::Other));
        s.ask(Intent::SaveThenExit);
        told(&mut s, 2);
        look(&mut s, 2, saves(2, 2, 4));
        assert_eq!(s.at, At::Failed(Why::Busy));
    }

    #[test]
    fn cancellation_keeps_a_late_write_from_answering_a_power_action() {
        let mut s = SaveRequest::default();
        s.ask(Intent::SaveThenExit);
        s.cancel(s.run);
        assert_eq!(s.at, At::Failed(Why::Other));
        s.ask(Intent::SaveThenExit);
        told(&mut s, 0);
        s.cancel(s.run);
        look(&mut s, 1, saves(1, 1, 1));
        assert_eq!(s.at, At::Failed(Why::Other));
        s.ask(Intent::Save);
        told(&mut s, 1);
        look(&mut s, 2, saves(2, 2, 2));
        assert_eq!(s.at, At::Saved);
    }
}
