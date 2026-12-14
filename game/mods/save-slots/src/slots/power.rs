//! Validate autosave destinations for the power menu before asking the game to write.
use super::*;
use game_core::call::{Caller, OwnThread};
use game_core::save_now::Target;
use std::io::Read;

type Check<T> = Result<T, &'static str>;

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
    let root = host_sys::files::save_root().ok_or("no save mount")?;
    let root = Path::new(&root);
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
            if existing || record != r || mem::read::<u8>(r, l::REC_AUTOSAVE) != Some(1) {
                return Err("manual or ambiguous slot");
            }
            existing = true;
        }
    }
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
        if !hits.next().is_some_and(|b| b[4..] == 1_u32.to_le_bytes()) || hits.next().is_some() {
            return Err("disk record is not an autosave");
        }
    } else if !matches!(dir.symlink_metadata(),Err(e) if e.kind()==std::io::ErrorKind::NotFound) {
        return Err("occupied or unavailable folder");
    }
    Ok(Target { logical, file, master, record })
}
