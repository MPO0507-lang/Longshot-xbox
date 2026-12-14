//! Validate autosave destinations for the power menu before asking the game to write.
use super::*;
use game_core::call::{Caller, OwnThread};
use game_core::pause::{self, PauseType};
use game_core::save_now::Target;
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

/// Choose a slot using the active quest and the configured rotation policy.
pub fn choose_target(caller: &mut OwnThread) -> Check<Target> {
    let mgr = caption_manager();
    let n = config::slot_count();
    if !ready(mgr) {
        return Err("caption manager unavailable");
    }
    let sp = caller.stack_pointer().and_then(|v| v.checked_sub(l::FRAME_BELOW)).ok_or("no guest stack")? & !15;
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
    let master = match mem::read::<u8>(mgr, l::MGR_MQ_MODE) {
        Some(0) => false,
        Some(1) => true,
        _ => return Err("unknown quest"),
    };
    let (num, ptrs) = active_array(mgr).ok_or("missing caption array")?;
    if !ready(mgr)
        || num != n as u32
        || !(l::GAME_SLOTS..=l::MAX_SLOTS).contains(&n)
        || (n > l::GAME_SLOTS && !config::slots_at_boot())
    {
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
fn preview() -> Check<(u64, Vec<u8>)> {
    let owner = mem::read_ptr(Location::items_pouchState.addr(), 0)
        .and_then(|a| mem::read_ptr(a, 0))
        .ok_or("preview owner unavailable")?;
    let descriptor = || mem::copy::<u64>(owner, l::PREVIEW_DATA).zip(mem::copy::<u32>(owner, l::PREVIEW_SIZE));
    let (data, len) = descriptor().ok_or("preview unavailable")?;
    if data == 0 || !(4..=CAPACITY).contains(&u64::from(len)) {
        return Err("invalid preview size");
    }
    let mut photo = vec![0; len as usize];
    if !mem::copy_bytes(data, 0, &mut photo)
        || descriptor() != Some((data, len))
        || !photo.starts_with(&[255, 216])
        || !photo.ends_with(&[255, 217])
    {
        return Err("invalid or changing JPEG");
    }
    Ok((owner, photo))
}

fn manager(caller: &mut OwnThread) -> Check<u64> {
    let holder = mem::read_ptr(Location::saves_managerHolder.addr(), 0)
        .and_then(|p| mem::read_ptr(p, 0))
        .ok_or("no manager holder")?;
    let manager = call::at(caller, Location::saves_managerOf, &[holder, 12]).map_err(|_| "manager unavailable")?;
    if manager == 0
        || call::at(caller, Location::saves_pausedReady, &[manager]).map_err(|_| "readiness unavailable")? & 1 == 0
    {
        return Err("native writer busy");
    }
    Ok(manager)
}

const CAPACITY: u64 = 0xcc000;
const HEADER: u64 = 32;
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
    let base = mem::read_ptr(Location::items_pouchState.addr(), 0)
        .and_then(|p| mem::read_ptr(p, 0))
        .and_then(|owner| Some((owner, mem::copy::<u32>(owner, l::PREVIEW_SIZE)?)));
    BASELINE.set(base);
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
    let (owner, photo) = preview()?;
    if !BASELINE.get().is_some_and(|(o, n)| o == owner && n as usize != photo.len()) {
        return Err("preview not fresh");
    }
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

    // The worker may still read this buffer after submission. Reuse it only once the manager is ready.
    let request = match BUFFER.get() {
        Some(p) => p,
        None => {
            let p = host_sys::mem::sys_alloc(HEADER + CAPACITY, 16).ok_or("no guest memory")?;
            BUFFER.set(Some(p));
            p
        }
    };
    if !mem::write_bytes(request, 0, &[0; HEADER as usize])
        || !mem::write::<u32>(request, l::REQ_SLOT, target.logical)
        || !mem::write::<u8>(request, l::REQ_STATE, l::REQ_CHOSEN)
        || !mem::write_bytes(request, HEADER, &photo)
    {
        return Err("cannot stage preview");
    }
    let (current_owner, current_photo) = preview()?;
    if !safe()
        || manager(caller)? != mgr
        || current_owner != owner
        || current_photo != photo
        || choose_target(caller)? != target
    {
        return Err("save state or preview changed");
    }
    call::at(
        caller,
        Location::saves_pausedCaption,
        &[request, request + HEADER, photo.len() as u64, SaveKind::Automatic as u64],
    )
    .map_err(|_| "caption call refused")?;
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
    if !*started {
        if manager(caller).is_err() {
            return Ok(false);
        }
        *started = true;
        call::at(caller, Location::saves_recordRefresh, &[t.record, u64::from(t.logical)])
            .map_err(|_| "record refresh refused")?;
    } else if present {
        call::at(caller, Location::saves_setLatest, &[mgr, u64::from(t.logical)]).map_err(|_| "latest slot refused")?;
        call::at(caller, Location::saves_sortCaptions, &[mgr]).map_err(|_| "caption sort refused")?;
        return Ok(true);
    }
    Ok(false)
}
