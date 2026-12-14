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
    /// Number of failed per-save writes.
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
}

#[derive(Debug, Clone, Copy)]
struct Watch {
    target: Target,
    paused: bool,
    stage: Stage,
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
    if let Some(w) = guard.as_mut() {
        w.stage = if SUBMITTING.get() && w.stage == Stage::Request { Stage::Choosing } else { Stage::Ambiguous };
    }
}

/// Whether the native chooser needs to validate a requested destination.
#[must_use]
pub fn choosing() -> bool {
    watch().as_ref().is_some_and(|w| !w.paused && w.stage == Stage::Choosing)
}

/// The chooser could not safely name a slot. Never pass a negative slot to the writer.
pub fn rejected() {
    if let Some(w) = watch().as_mut() {
        w.stage = if w.stage == Stage::Choosing { Stage::Rejected } else { Stage::Ambiguous };
    }
}

/// Recheck the choice after any time the game spent holding the request.
#[must_use]
pub fn chosen(target: Target) -> bool {
    let mut guard = watch();
    let Some(w) = guard.as_mut() else { return false };
    if w.paused || w.stage != Stage::Choosing || target.master != w.target.master {
        w.stage = Stage::Ambiguous;
        return false;
    }
    // Only the live request supplies the reuse window. A recent autosave can win over a free slot.
    w.target = target;
    w.stage = Stage::Writer;
    true
}

impl Watch {
    fn mapped(&mut self, file: u32, master: bool, submitting: bool) -> bool {
        if self.stage != Stage::Writer
            || (file, master) != (self.target.file, self.target.master)
            || (self.paused && !submitting)
        {
            self.stage = Stage::Ambiguous;
            return false;
        }
        self.stage = Stage::Mapped;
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
}

fn unavailable(reason: &str) -> Why {
    host_sys::log::info(&format!("save now: {reason}"));
    match reason {
        "no eligible slot" | "manual or ambiguous slot" | "slot reserved for a manual save" | "no caption heap" => {
            Why::NoSlot
        }
        _ => Why::Other,
    }
}

impl Ticket {
    pub(super) fn submit(
        caller: &mut OwnThread,
        paused: bool,
        before: SaveProgress,
        storage: StorageReceipt,
        prior_requests: u64,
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
            *guard = Some(Watch { target, paused, stage: if paused { Stage::Writer } else { Stage::Request } });
        }
        SUBMITTING.set(true);
        let result = if paused {
            (slots.submit)(caller, target).map_err(unavailable)
        } else if request(caller) {
            Ok(())
        } else {
            Err(Why::Other)
        };
        SUBMITTING.set(false);
        result?;
        Ok(Self { before, storage, refreshing: false })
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
        if stage != Stage::Mapped || p.done_slot != slot || p.begun != next || p.writing {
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
        let Watch { target, paused, stage } = (*watch()).ok_or(Why::Other)?;
        if paused && crate::pause::types() != Some(crate::pause::PauseType::Game.bit()) {
            return Err(Why::Other);
        }
        if !self.committed(stage, target, p, storage)? {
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

pub(super) fn finish() {
    *watch() = None;
}

#[cfg(test)]
mod tests {
    use super::*;

    const TARGET: Target = Target { logical: 7, file: 15, master: true, record: 1 };

    fn ticket() -> Ticket {
        Ticket { before: SaveProgress::default(), storage: StorageReceipt::default(), refreshing: false }
    }

    #[test]
    fn live_chooser_can_bind_once_to_a_recent_autosave_in_the_same_quest() {
        let reused = Target { logical: 6, file: 14, record: 2, ..TARGET };
        for (paused, choice, accepted) in
            [(false, reused, true), (false, Target { master: false, ..reused }, false), (true, reused, false)]
        {
            *watch() = Some(Watch { target: TARGET, paused, stage: Stage::Choosing });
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
            finish();
            assert_eq!(bound, accepted);
            assert_eq!(actual, if accepted { reused } else { TARGET });
            assert!(!duplicate);
        }
    }

    #[test]
    fn a_native_request_already_waiting_cannot_be_claimed_by_the_menu() {
        let storage = StorageReceipt { pending: true, ..StorageReceipt::default() };
        let result = Ticket::submit(&mut OwnThread, false, SaveProgress::default(), storage, requests());
        assert_eq!(result.unwrap_err(), Why::Pending);
    }

    #[test]
    fn only_one_matching_writer_can_own_the_commit() {
        let mut w = Watch { target: TARGET, paused: true, stage: Stage::Writer };
        assert!(!w.mapped(15, true, false));
        assert_eq!(w.stage, Stage::Ambiguous);
        w.stage = Stage::Writer;
        assert!(!w.mapped(15, false, true));
        assert_eq!(w.stage, Stage::Ambiguous);
        w.stage = Stage::Writer;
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
