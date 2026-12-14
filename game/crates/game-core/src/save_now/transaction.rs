//! The game's request, choice and file mapping can run inside the call to the save manager.
//! Keep their observations separate from the menu lock, which the caller already holds.
use super::*;
use crate::call::OwnThread;
use std::cell::Cell;
use std::sync::OnceLock;

/// One slot of the active quest and the record that will display its caption.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Target {
    /// Index within the quest.
    pub logical: u32,
    /// Folder number after quest mapping.
    pub file: u32,
    /// Whether the active quest is Master Quest.
    pub master: bool,
    /// Guest address of the caption record.
    pub record: u64,
}

/// Storage advances the serial when it consumes a save's commit and queues the mods' writes.
#[derive(Clone, Copy, Default, Debug)]
pub struct StorageReceipt {
    /// Number of commit notes consumed.
    pub serial: u32,
    /// Folder of the last commit, or -1 before the first.
    pub slot: i32,
    /// All jobs handed to the storage worker have finished.
    pub idle: bool,
    /// Number of failed per-save writes and removals.
    pub failures: u32,
    /// An earlier native request still owns the pending snapshot.
    pub pending: bool,
}

pub type Check<T> = Result<T, &'static str>;

/// Save-slots owns the caption manager and the mapping between quests and folders.
pub struct Slots {
    /// Validate the active quest and pick an autosave slot.
    pub choose: fn(&mut OwnThread) -> Check<Target>,
    /// Write an autosave with the current pause preview.
    pub submit: fn(&mut OwnThread, Target) -> Check<()>,
    /// Start or poll the caption refresh.
    pub refresh: fn(&mut OwnThread, Target, &mut bool) -> Check<bool>,
}

static SLOTS: OnceLock<Slots> = OnceLock::new();

/// Install the game's slot policy at startup.
pub fn install(slots: Slots) {
    let _ = SLOTS.set(slots);
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Stage {
    Request,
    Choosing,
    Writer,
    Mapped,
    Rejected,
    Ambiguous,
    /// The dialog ended while the game was still waiting to choose a slot.
    Delayed,
}

#[derive(Debug, Clone, Copy)]
struct Watch {
    trace: Option<Trace>,
    target: Target,
    paused: bool,
    stage: Stage,
}

#[derive(Debug, Clone, Copy)]
struct Trace {
    run: u32,
    start: i64,
}

impl Trace {
    fn log(self, stage: &str, target: Option<Target>) {
        let elapsed = host_sys::time::now_ns().saturating_sub(self.start) / 1_000_000;
        let slot = target.map_or_else(|| "unbound".to_owned(), |t| format!("{} file={}", t.logical, t.file));
        host_sys::log::info(&format!("save trace: run={} stage={stage} slot={slot} elapsed_ms={elapsed}", self.run));
    }
}

static REQUESTS: AtomicU64 = AtomicU64::new(0);

pub(super) fn requests() -> u64 {
    REQUESTS.load(Ordering::Acquire)
}

static WATCH: Mutex<Option<Watch>> = Mutex::new(None);

thread_local! {
    static SUBMITTING: Cell<bool> = const { Cell::new(false) };
}

fn watch() -> MutexGuard<'static, Option<Watch>> {
    WATCH.lock().unwrap_or_else(PoisonError::into_inner)
}

/// Observe every native save request that passes the game's transition filter.
pub(crate) fn requested() {
    let mut guard = watch();
    REQUESTS.fetch_add(1, Ordering::Release);
    if let Some(w) = guard.as_mut()
        && w.stage != Stage::Delayed
    {
        w.transition(if SUBMITTING.get() && w.stage == Stage::Request { Stage::Choosing } else { Stage::Ambiguous });
    }
}

/// Whether the native chooser needs to validate a requested destination.
#[must_use]
pub fn choosing() -> bool {
    watch()
        .as_ref()
        .is_some_and(|w| !w.paused && matches!(w.stage, Stage::Choosing | Stage::Ambiguous | Stage::Delayed))
}

/// The chooser could not safely name a slot. Never pass a negative slot to the writer.
pub fn rejected() {
    if let Some(w) = watch().as_mut() {
        w.transition(if w.stage == Stage::Choosing { Stage::Rejected } else { Stage::Ambiguous });
    }
}

/// Recheck the choice after any time the game spent holding the request.
#[must_use]
pub fn chosen(target: Target) -> bool {
    let mut guard = watch();
    let Some(w) = guard.as_mut() else { return false };
    if !w.paused && matches!(w.stage, Stage::Ambiguous | Stage::Delayed) {
        // A late or competing write still needs a safe destination. It cannot confirm an exit.
        let same_quest = target.master == w.target.master;
        *guard = None;
        return same_quest;
    }
    if w.paused || w.stage != Stage::Choosing || target.master != w.target.master {
        w.transition(Stage::Rejected);
        return false;
    }
    // Only the live request supplies the reuse window. A recent autosave can win over a free slot.
    w.target = target;
    w.transition(Stage::Writer);
    true
}

impl Watch {
    fn log(&self, stage: &str) {
        if let Some(trace) = self.trace {
            trace.log(stage, matches!(self.stage, Stage::Writer | Stage::Mapped).then_some(self.target));
        }
    }

    fn transition(&mut self, stage: Stage) {
        self.stage = stage;
        if self.trace.is_some() {
            self.log(&format!("{stage:?}"));
        }
    }

    fn mapped(&mut self, file: u32, master: bool, submitting: bool) -> bool {
        if self.stage != Stage::Writer
            || (file, master) != (self.target.file, self.target.master)
            || (self.paused && !submitting)
        {
            self.transition(Stage::Ambiguous);
            return false;
        }
        self.transition(Stage::Mapped);
        self.paused
    }
}

/// The native writer has stored its file slot. A direct save bypasses the normal request notification.
pub fn mapped(file: u32, master: bool) {
    let notify = watch().as_mut().is_some_and(|w| w.mapped(file, master, SUBMITTING.get()));
    if notify {
        crate::session::notify_save();
    }
}

#[derive(Debug)]
pub(super) struct Ticket {
    before: SaveProgress,
    storage: StorageReceipt,
    refreshing: bool,
    observed: Option<&'static str>,
}

pub(super) fn unavailable(reason: &str) -> Why {
    host_sys::log::info(&format!("save now: {reason}"));
    match reason {
        "native writer busy" => Why::Pending,
        "no eligible slot" | "manual or ambiguous slot" | "slot reserved for a manual save" | "no caption heap" => {
            Why::NoSlot
        }
        _ => Why::Other,
    }
}

pub(super) fn files_finished(before: u32, p: SaveProgress) -> bool {
    before.checked_add(1) == Some(p.done) && p.begun == p.done && !p.writing
}

impl Ticket {
    pub(super) fn submit(
        caller: &mut OwnThread,
        paused: bool,
        before: SaveProgress,
        storage: StorageReceipt,
        prior_requests: u64,
        run: u32,
    ) -> Result<Self, Why> {
        if storage.pending && before.begun == before.done {
            return Err(Why::Pending);
        }
        let slots = SLOTS.get().ok_or(Why::Other)?;
        let target = (slots.choose)(caller).map_err(unavailable)?;
        if host_sys::files::save_progress() != before {
            return Err(Why::Other);
        }
        {
            let mut guard = watch();
            if requests() != prior_requests {
                return Err(Why::Pending);
            }
            let trace = crate::session::trace_saves().then(|| Trace { run, start: host_sys::time::now_ns() });
            let mut owner = Watch { trace, target, paused, stage: Stage::Request };
            owner.transition(if paused { Stage::Writer } else { Stage::Request });
            *guard = Some(owner);
        }
        SUBMITTING.set(true);
        let result = if paused { (slots.submit)(caller, target).map_err(unavailable) } else { request(caller) };
        SUBMITTING.set(false);
        result?;
        Ok(Self { before, storage, refreshing: false, observed: None })
    }

    fn committed(&self, stage: Stage, target: Target, p: SaveProgress, storage: StorageReceipt) -> Result<bool, Why> {
        let slot = target.file as i32;
        let next = self.before.begun.checked_add(1).ok_or(Why::Other)?;
        if stage == Stage::Rejected {
            return Err(Why::NoSlot);
        }
        if stage == Stage::Ambiguous
            || p.begun > next
            || storage.failures != self.storage.failures
            || (p.begun == next && p.begun_slot != slot)
        {
            return Err(Why::Other);
        }
        for (old, new, failed, why) in [
            (self.before.open_failures, p.open_failures, p.open_failed_slot, Why::OpenFailed),
            (self.before.commit_failures, p.commit_failures, p.commit_failed_slot, Why::CommitFailed),
        ] {
            if old != new {
                return Err(if stage == Stage::Mapped && old.checked_add(1) == Some(new) && failed == slot {
                    why
                } else {
                    Why::Other
                });
            }
        }
        if p.done != next {
            return Ok(false);
        }
        if stage != Stage::Mapped || p.done_slot != slot || !files_finished(self.before.begun, p) {
            return Err(Why::Other);
        }
        if storage.serial == self.storage.serial {
            return Ok(false);
        }
        if storage.serial != self.storage.serial.wrapping_add(1) || storage.slot != slot {
            return Err(Why::Other);
        }
        Ok(storage.idle)
    }

    pub(super) fn check(
        &mut self,
        caller: &mut OwnThread,
        p: SaveProgress,
        storage: StorageReceipt,
    ) -> Result<bool, Why> {
        let owner = (*watch()).ok_or(Why::Other)?;
        let Watch { target, paused, stage, .. } = owner;
        if paused && crate::pause::types() != Some(crate::pause::PauseType::Game.bit()) {
            return Err(Why::Other);
        }
        let committed = self.committed(stage, target, p, storage)?;
        if owner.trace.is_some() && stage == Stage::Mapped {
            let next = if committed {
                if paused { "refresh" } else { "storage-complete" }
            } else if p.done != self.before.done {
                "files-committed"
            } else if p.writing {
                "writing"
            } else {
                "mapped"
            };
            if self.observed.replace(next) != Some(next) {
                owner.log(next);
            }
        }
        if !committed {
            return Ok(false);
        }
        if paused
            && !(SLOTS.get().ok_or(Why::Other)?.refresh)(caller, target, &mut self.refreshing).map_err(unavailable)?
        {
            return Ok(false);
        }
        if !watch().as_ref().is_some_and(|w| w.stage == Stage::Mapped) || host_sys::files::save_progress() != p {
            return Err(Why::Other);
        }
        Ok(true)
    }
}

pub(super) fn finish(run: u32, result: At) {
    let owner = {
        let mut guard = watch();
        let owner = *guard;
        // Expiring the dialog cannot withdraw a request already held by the scheduler.
        if let Some(w) = guard.as_mut()
            && !w.paused
            && matches!(w.stage, Stage::Choosing | Stage::Ambiguous | Stage::Delayed)
        {
            w.trace = None;
            w.stage = Stage::Delayed;
        } else {
            *guard = None;
        }
        owner
    };
    if crate::session::trace_saves() {
        let outcome = format!("outcome={result:?}");
        if let Some(owner) = owner {
            owner.log(&outcome);
        } else {
            Trace { run, start: host_sys::time::now_ns() }.log(&outcome, None);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    static SERIAL: Mutex<()> = Mutex::new(());
    const TARGET: Target = Target { logical: 7, file: 15, master: true, record: 1 };

    fn ticket() -> Ticket {
        Ticket {
            before: SaveProgress::default(),
            storage: StorageReceipt::default(),
            refreshing: false,
            observed: None,
        }
    }

    #[test]
    fn a_delayed_native_choice_still_requires_a_safe_slot_after_the_exit_expires() {
        let _serial = SERIAL.lock().unwrap();
        for competing in [false, true] {
            *watch() = Some(Watch { trace: None, target: TARGET, paused: false, stage: Stage::Choosing });
            if competing {
                requested();
            }
            let guarded = choosing();
            finish(1, At::Failed(Why::Busy));
            let delayed = choosing();
            let accepted = chosen(TARGET);
            let released = watch().take().is_none();
            assert!(guarded && delayed, "a delayed save must never reach the stock six-slot chooser");
            assert!(accepted && released, "the validated late write has no exit to satisfy");
        }
    }

    #[test]
    fn live_chooser_can_bind_once_to_a_recent_autosave_in_the_same_quest() {
        let _serial = SERIAL.lock().unwrap();
        let reused = Target { logical: 6, file: 14, record: 2, ..TARGET };
        for (paused, choice, accepted) in
            [(false, reused, true), (false, Target { master: false, ..reused }, false), (true, reused, false)]
        {
            *watch() = Some(Watch { trace: None, target: TARGET, paused, stage: Stage::Choosing });
            let bound = chosen(choice);
            let actual = watch().as_ref().unwrap().target;
            if accepted {
                let mut owner = watch().as_ref().copied().unwrap();
                owner.mapped(14, true, false);
                let p = SaveProgress { begun: 1, done: 1, begun_slot: 14, done_slot: 14, ..SaveProgress::default() };
                let receipt = StorageReceipt { serial: 1, slot: 14, idle: true, ..StorageReceipt::default() };
                assert_eq!(ticket().committed(owner.stage, owner.target, p, receipt), Ok(true));
                assert_eq!(ticket().committed(owner.stage, TARGET, p, receipt), Err(Why::Other));
            }
            let duplicate = chosen(TARGET);
            *watch() = None;
            assert_eq!(bound, accepted);
            assert_eq!(actual, if accepted { reused } else { TARGET });
            assert!(!duplicate);
        }
    }

    #[test]
    fn a_native_request_already_waiting_cannot_be_claimed_by_the_menu() {
        let storage = StorageReceipt { pending: true, ..StorageReceipt::default() };
        let result = Ticket::submit(&mut OwnThread, false, SaveProgress::default(), storage, requests(), 1);
        assert_eq!(result.unwrap_err(), Why::Pending);
    }

    #[test]
    fn only_one_matching_writer_can_own_the_commit() {
        let mut w = Watch { trace: None, target: TARGET, paused: true, stage: Stage::Writer };
        assert!(!w.mapped(15, true, false));
        assert_eq!(w.stage, Stage::Ambiguous);
        w.transition(Stage::Writer);
        assert!(!w.mapped(15, false, true));
        assert_eq!(w.stage, Stage::Ambiguous);
        w.transition(Stage::Writer);
        assert!(w.mapped(15, true, true));
        assert!(!w.mapped(15, true, true));
        assert_eq!(w.stage, Stage::Ambiguous);
    }

    #[test]
    fn a_commit_requires_the_expected_slot_and_completed_mod_writes() {
        let p = SaveProgress { begun: 1, done: 1, begun_slot: 15, done_slot: 15, ..SaveProgress::default() };
        let storage = StorageReceipt { serial: 1, slot: 15, idle: true, failures: 0, pending: false };
        let verify = |p, storage| ticket().committed(Stage::Mapped, TARGET, p, storage);
        assert_eq!(verify(p, storage), Ok(true));
        assert_eq!(verify(p, StorageReceipt::default()), Ok(false));
        assert_eq!(verify(p, StorageReceipt { idle: false, ..storage }), Ok(false));
        assert_eq!(verify(p, StorageReceipt { failures: 1, ..storage }), Err(Why::Other));
        assert_eq!(verify(p, StorageReceipt { slot: 14, ..storage }), Err(Why::Other));
        assert_eq!(verify(SaveProgress { done_slot: -1, ..p }, storage), Err(Why::Other));
        assert_eq!(verify(SaveProgress { begun: 2, done: 2, ..p }, storage), Err(Why::Other));
        assert_eq!(ticket().committed(Stage::Choosing, TARGET, p, storage), Err(Why::Other));
    }

    #[test]
    fn only_a_matching_file_error_explains_a_failed_save() {
        let storage = StorageReceipt::default();
        let p = SaveProgress { open_failures: 1, open_failed_slot: 15, ..SaveProgress::default() };
        assert_eq!(ticket().committed(Stage::Mapped, TARGET, p, storage), Err(Why::OpenFailed));
        assert_eq!(
            ticket().committed(Stage::Mapped, TARGET, SaveProgress { open_failed_slot: 12, ..p }, storage),
            Err(Why::Other)
        );
        let p = SaveProgress { commit_failures: 1, commit_failed_slot: 15, ..SaveProgress::default() };
        assert_eq!(ticket().committed(Stage::Mapped, TARGET, p, storage), Err(Why::CommitFailed));
        assert_eq!(ticket().committed(Stage::Ambiguous, TARGET, p, storage), Err(Why::Other));
    }
}
