//! Validate autosave destinations for the power menu before asking the game to write.
use super::*;
use game_core::call::{Caller, OwnThread};
use game_core::pause::{self, PauseType};
use game_core::save_now::{Target, ready_manager as manager};
use std::cell::Cell;
use std::io::Read;

type Check<T> = Result<T, &'static str>;

#[derive(Clone, Copy, PartialEq, Eq)]
#[repr(u8)]
enum SaveKind {
    Manual = 0,
    Automatic = 1,
}

impl SaveKind {
    fn read(record: u64) -> Option<Self> {
        match mem::read::<u8>(record, l::REC_AUTOSAVE)? {
            0 => Some(Self::Manual),
            1 => Some(Self::Automatic),
            _ => None,
        }
    }
}

fn scratch(caller: &OwnThread) -> Check<u64> {
    caller.stack_pointer().and_then(|v| v.checked_sub(l::FRAME_BELOW)).map(|v| v & !15).ok_or("no guest stack")
}

/// Choose a slot using the active quest and the configured rotation policy.
pub fn choose_target(caller: &mut OwnThread) -> Check<Target> {
    let mgr = caption_manager();
    let n = config::slot_count();
    if !ready(mgr) {
        return Err("caption manager unavailable");
    }
    let sp = scratch(caller)?;
    let now = Now {
        place: place_now(caller, sp).ok_or("missing place")?,
        date: clock_now(caller, sp).ok_or("missing clock")?,
    };
    let choice =
        auto_choice(mgr, n as usize, AutoReq::default(), &now, config::auto_limit(), n > l::GAME_SLOTS, |rec| {
            call::at_sp(caller, Location::saves_dateLater, sp, &[rec]).ok().map(|r| r & 1 != 0)
        })
        .ok_or("chooser unavailable")?;
    validate(mgr, choice.slot)
}

/// Check the live record and the mounted files again when the native chooser runs.
pub(super) fn validate(mgr: u64, slot: i32) -> Check<Target> {
    let (target, existing) = destination(mgr, slot)?;
    let root = host_sys::files::save_root().ok_or("no save mount")?;
    check_folder(Path::new(&root), target.file, existing)?;
    Ok(target)
}

/// Selection and card refresh must agree on the quest, mapping, reservation and record.
fn destination(mgr: u64, slot: i32) -> Check<(Target, bool)> {
    let n = config::slot_count();
    if n > l::GAME_SLOTS && !config::slots_at_boot() {
        return Err("caption manager not ready");
    }
    record_for(mgr, slot, n)
}

pub(super) fn record_for(mgr: u64, slot: i32, n: i32) -> Check<(Target, bool)> {
    let master = match mem::read::<u8>(mgr, l::MGR_MQ_MODE) {
        Some(0) => false,
        Some(1) => true,
        _ => return Err("unknown quest"),
    };
    let (num, ptrs) = active_array(mgr).ok_or("missing caption array")?;
    if !ready(mgr) || num != n as u32 || !(l::GAME_SLOTS..=l::MAX_SLOTS).contains(&n) {
        return Err("caption manager not ready");
    }
    if !(0..n).contains(&slot) {
        return Err("no eligible slot");
    }
    if picked() == slot {
        return Err("slot reserved for a manual save");
    }
    let logical = slot as u32;
    let file = crate::files::file_slot(master, logical);
    let record = refresh_record(ptrs, u64::from(num), logical).ok_or("no caption record")?;
    if !has_caption_heap(record) {
        return Err("no caption heap");
    }
    let mut existing = false;
    for i in 0..u64::from(num) {
        let r = mem::read_ptr(ptrs, i * 8).ok_or("missing record")?;
        if mem::read::<u8>(r, l::REC_USABLE).ok_or("unreadable record")? & 1 == 0 {
            continue;
        }
        if mem::read::<u32>(r, l::REC_SLOT).ok_or("missing slot")? == logical {
            if existing || record != r || SaveKind::read(r) != Some(SaveKind::Automatic) {
                return Err("manual or ambiguous slot");
            }
            existing = true;
        }
    }
    Ok((Target { logical, file, master, record }, existing))
}

fn check_folder(root: &Path, file: u32, existing: bool) -> Check<()> {
    let dir = root.join(format!("slot_{file:02}"));
    if existing {
        if !dir.symlink_metadata().is_ok_and(|stat| stat.is_dir()) {
            return Err("unexpected slot directory");
        }
        for name in ["caption.sav", "progress.sav"] {
            let stat = dir.join(name).symlink_metadata().map_err(|_| "missing slot file")?;
            if !stat.is_file() || stat.len() == 0 || stat.len() > 4 * 1024 * 1024 {
                return Err("invalid slot file");
            }
        }
        let mut header = [0; 1392];
        std::fs::File::open(dir.join("caption.sav"))
            .and_then(|mut f| f.read_exact(&mut header))
            .map_err(|_| "unreadable caption")?;
        let key = game_core::flags::hash(b"CaptionData.IsAutoSave").to_le_bytes();
        let mut hits = header.windows(8).filter(|b| b[..4] == key);
        if !hits.next().is_some_and(|b| b[4..] == (SaveKind::Automatic as u32).to_le_bytes()) || hits.next().is_some() {
            return Err("disk record is not an autosave");
        }
    } else if !matches!(dir.symlink_metadata(),Err(e) if e.kind()==std::io::ErrorKind::NotFound) {
        return Err("occupied or unavailable folder");
    }
    Ok(())
}

#[derive(Clone, Copy, PartialEq, Eq)]
struct Preview {
    owner: u64,
    data: u64,
    len: u32,
}

fn preview_owner() -> Option<u64> {
    mem::read_ptr(Location::items_pouchState.addr(), 0).and_then(|a| mem::read_ptr(a, 0))
}

impl Preview {
    fn current() -> Check<Self> {
        let owner = preview_owner().ok_or("preview owner unavailable")?;
        let data = mem::copy::<u64>(owner, l::PREVIEW_DATA).ok_or("preview unavailable")?;
        let len = mem::copy::<u32>(owner, l::PREVIEW_SIZE).ok_or("preview unavailable")?;
        if data == 0 || !(4..=CAPACITY).contains(&u64::from(len)) {
            return Err("invalid preview size");
        }
        if !BASELINE.get().is_some_and(|(o, n)| o == owner && n != len) {
            return Err("preview not fresh");
        }
        Ok(Self { owner, data, len })
    }

    fn snapshot(self) -> Check<Vec<u8>> {
        let mut bytes = vec![0; self.len as usize];
        if !mem::copy_bytes(self.data, 0, &mut bytes)
            || !bytes.starts_with(&[255, 216])
            || !bytes.ends_with(&[255, 217])
            || Self::current()? != self
        {
            return Err("invalid or changing JPEG");
        }
        Ok(bytes)
    }

    fn unchanged(self, bytes: &[u8]) -> bool {
        let mut chunk = [0; 4096];
        bytes.len() == self.len as usize
            && bytes.chunks(chunk.len()).enumerate().all(|(i, part)| {
                let offset = (i * chunk.len()) as u64;
                let buf = &mut chunk[..part.len()];
                mem::copy_bytes(self.data, offset, buf) && buf == part
            })
            && Self::current() == Ok(self)
    }
}

const CAPACITY: u64 = 0xcc000;
const HEADER: usize = 32;
thread_local! {
    static BASELINE: Cell<Option<(u64,u32)>> = const { Cell::new(None) };
    static BUFFER: Cell<Option<u64>> = const { Cell::new(None) };
}

fn held() -> bool {
    pause::types() == Some(PauseType::Game.bit())
}

/// Remember the previous preview's owner and length. An unchanged length cannot establish freshness.
/// Keep the last gameplay sample through all three stages of the pause menu.
pub fn observe_preview() {
    if pause::types() != Some(0) {
        return;
    }
    let base = preview_owner().and_then(|owner| Some((owner, mem::copy::<u32>(owner, l::PREVIEW_SIZE)?)));
    BASELINE.set(base);
}

/// The caption call reads the request synchronously. Its image setter stores the JPEG pointer,
/// so keep our copy until the writer is ready again, even if the player cancels the exit.
fn prepare_caption(caller: &mut OwnThread, target: Target, photo: &[u8]) -> Check<()> {
    let data = match BUFFER.get() {
        Some(p) => p,
        None => {
            let p = host_sys::mem::sys_alloc(CAPACITY, 16).ok_or("no guest memory")?;
            BUFFER.set(Some(p));
            p
        }
    };
    let request = scratch(caller)?;
    if !mem::write_bytes(request, 0, &[0; HEADER])
        || !mem::write::<u32>(request, l::REQ_SLOT, target.logical)
        || !mem::write::<u8>(request, l::REQ_STATE, l::REQ_CHOSEN)
        || !mem::write_bytes(data, 0, photo)
    {
        return Err("cannot stage preview");
    }
    call::at_sp(
        caller,
        Location::saves_pausedCaption,
        request,
        &[request, data, photo.len() as u64, SaveKind::Automatic as u64],
    )
    .map(|_| ())
    .map_err(|_| "caption call refused")
}

/// Prepare an autosave caption and call the shared writer on the game's main thread.
pub fn submit(caller: &mut OwnThread, target: Target) -> Check<()> {
    let safe = || {
        held()
            && game_core::state::event() == Some(false)
            && game_core::flags::GameData::current().and_then(game_core::state::loading) == Some(false)
            && !host_sys::files::save_progress().writing
    };
    if !safe() {
        return Err("pause or save state changed");
    }
    let mgr = manager(caller)?;
    let preview = Preview::current()?;
    let photo = preview.snapshot()?;
    for at in [
        Location::saves_pausedCaption,
        Location::saves_pausedWriter,
        Location::saves_pausedFollowup,
        Location::saves_recordRefresh,
        Location::saves_setLatest,
        Location::saves_sortCaptions,
    ] {
        call::func(at).map_err(|_| "missing save binding")?;
    }

    if !safe() || manager(caller)? != mgr || choose_target(caller)? != target || !preview.unchanged(&photo) {
        return Err("save state or preview changed");
    }
    prepare_caption(caller, target, &photo)?;
    if !safe() || manager(caller)? != mgr || choose_target(caller)? != target {
        return Err("writer or slot changed");
    }
    call::at(caller, Location::saves_pausedWriter, &[mgr, u64::from(target.logical)]).map_err(|_| "writer refused")?;
    call::at(caller, Location::saves_pausedFollowup, &[mgr]).map_err(|_| "followup refused")?;
    Ok(())
}

/// Wait for the caption loader to finish before selecting and sorting the new card.
pub fn refresh(caller: &mut OwnThread, t: Target, started: &mut bool) -> Check<bool> {
    let mgr = caption_manager();
    if !held() || mgr == 0 || mem::read::<u8>(mgr, l::MGR_MQ_MODE) != Some(u8::from(t.master)) {
        return Err("save state changed before refresh");
    }
    if !ready(mgr) {
        return Ok(false);
    }
    let (current, present) = destination(mgr, t.logical as i32)?;
    if current != t {
        return Err("unexpected caption record");
    }
    if !*started && manager(caller).is_err() {
        return Ok(false);
    }
    update_card(t, mgr, started, present, |location, args| call::at(caller, location, args).is_ok())
}

pub(super) fn update_card(
    t: Target,
    mgr: u64,
    started: &mut bool,
    present: bool,
    mut invoke: impl FnMut(Location, &[u64]) -> bool,
) -> Check<bool> {
    if !*started {
        if !invoke(Location::saves_recordRefresh, &[t.record, u64::from(t.logical)]) {
            return Err("record refresh refused");
        }
        *started = true;
    } else if present {
        if !invoke(Location::saves_setLatest, &[mgr, u64::from(t.logical)]) {
            return Err("latest slot refused");
        }
        if !invoke(Location::saves_sortCaptions, &[mgr]) {
            return Err("caption sort refused");
        }
        return Ok(true);
    }
    Ok(false)
}

#[cfg(test)]
mod tests {
    use super::*;
    use game_core::locations::fake as locations;

    #[test]
    fn only_a_stable_fresh_preview_can_reach_the_caption() {
        let owner = 0x8600_1000;
        let data = owner + 0x1000;
        host_sys::fake::reset();
        locations::reset();
        locations::set(Location::items_pouchState, owner - 16);
        host_sys::fake::map(owner - 16, 0x4000);
        assert!(mem::write(owner - 16, 0, owner - 8));
        assert!(mem::write(owner - 8, 0, owner));
        assert!(mem::write(owner, l::PREVIEW_DATA, data));
        BASELINE.set(Some((owner, 8)));
        for n in [0, 3, 8, CAPACITY as u32 + 1] {
            assert!(mem::write(owner, l::PREVIEW_SIZE, n));
            assert!(Preview::current().is_err());
        }
        assert!(mem::write(owner, l::PREVIEW_SIZE, 4100_u32));
        let preview = Preview::current().unwrap();
        assert!(preview.snapshot().is_err());
        assert!(mem::write_bytes(data, 0, &[255, 216]));
        assert!(mem::write_bytes(data, 4098, &[255, 217]));
        let bytes = preview.snapshot().unwrap();
        assert!(preview.unchanged(&bytes));
        assert!(mem::write(data, 4096, 5_u8));
        assert!(!preview.unchanged(&bytes));
        assert!(mem::write(data, 4096, 0_u8));
        assert!(mem::write(owner, l::PREVIEW_DATA, data + 4));
        assert!(!preview.unchanged(&bytes));
    }
}
