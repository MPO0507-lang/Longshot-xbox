//! `save_progress` and `save_progress_mark`: the Progress catalogue (the crate `progress`) against a save slot of the
//! profile, for the launcher's Progress page (docs/dev/reference/mod-ops.md, "A save's progress"). Not from the game: its
//! own window, `system/progress`, reads the live game.
//!
//! A mark writes the save while nothing plays the profile: its save lock (`.longshot-save-transfer.lock`, build_core's
//! SaveLock, which the builder's play holds for the game's run and the launcher for its own save changes) is taken for
//! the write, so neither the game nor a launcher transfer runs in the middle of it, and the slot's save is chosen under
//! it; the mark names the save it was read from (`revision`), so a save made the slot's newest since is not marked; the
//! revision covers the catalogue too, so a line's index read from one builder is not marked by another whose catalogue
//! moved it; the save is copied to `saves/progress-backups/` first, then replaced whole (each through a temporary file
//! of the mark's own, flushed, renamed, its folder flushed).

use std::fs;
use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

use serde_json::{Value, json};

use crate::ops::{OpError, SaveProgressArgs, SaveProgressMarkArgs};

/// The highest slot a profile has (`slot_00` to `slot_99`).
const SLOT_MAX: u8 = 99;
/// The largest save read, bytes: a slot's `progress.sav` is some 120 KB, the game's whole save data 0.7 MB.
const SAVE_MAX: u64 = 4 << 20;

fn failed(text: impl Into<String>) -> OpError {
    OpError::new("failed", text)
}

fn catalogue() -> Result<&'static progress::Catalogue, OpError> {
    progress::CATALOGUE.as_ref().map_err(|e| failed(format!("the Progress catalogue: {e}")))
}

/// The slot's save: `<profile>/saves/save/<uid>/slot_NN/progress.sav`, the newest when there are several uids.
pub(crate) fn save_file(profile: &Path, slot: u8) -> Result<PathBuf, OpError> {
    if slot > SLOT_MAX {
        return Err(OpError::new("bad_args", format!("slot {slot}: 0 to {SLOT_MAX}")));
    }
    let slot_dir = format!("slot_{slot:02}");
    let saves = profile.join("saves").join("save");
    let newest = fs::read_dir(&saves)
        .into_iter()
        .flatten()
        .flatten()
        .map(|uid| uid.path().join(&slot_dir).join("progress.sav"))
        .filter_map(|f| Some((fs::metadata(&f).ok()?.modified().ok()?, f)))
        .max_by_key(|(when, _)| *when);
    newest
        .map(|(_, f)| f)
        .ok_or_else(|| OpError::new("not_found", format!("no save in slot {slot} of {}", profile.display())))
}

/// The save `file` read whole: a regular file of at most SAVE_MAX bytes, held to it while it is read too (one that grows
/// meanwhile is refused, not read on).
fn read_save(file: &Path) -> Result<Vec<u8>, OpError> {
    let why = |e: std::io::Error| failed(format!("{}: {e}", file.display()));
    // (a folder, a pipe or a device where the save should be: not opened, a pipe's open would wait for a writer)
    if !fs::metadata(file).map_err(why)?.is_file() {
        return Err(failed(format!("{} is not a file", file.display())));
    }
    let mut d = Vec::new();
    fs::File::open(file).map_err(why)?.take(SAVE_MAX + 1).read_to_end(&mut d).map_err(why)?;
    if d.len() as u64 > SAVE_MAX {
        return Err(failed(format!("{} is larger than a save ({SAVE_MAX} bytes at most)", file.display())));
    }
    Ok(d)
}

/// Which save `save_progress` read and against which catalogue (its text, `catalogue`: a mark names a line by its
/// index in it): the file, its bytes and the catalogue, hashed (FNV-1a, 64 bits), as hex.
fn revision(file: &Path, d: &[u8], catalogue: &str) -> String {
    let mut h: u64 = 0xcbf2_9ce4_8422_2325;
    let len = (d.len() as u64).to_le_bytes();
    let parts = [file.as_os_str().as_encoded_bytes(), &[0], &len, d, catalogue.as_bytes()];
    for b in parts.into_iter().flatten() {
        h = (h ^ u64::from(*b)).wrapping_mul(0x0100_0000_01b3);
    }
    format!("{h:016x}")
}

fn pair(p: [&str; 2]) -> Value {
    json!([p[0], p[1]])
}

/// Every line of the catalogue, its texts and its state in the slot's save.
pub(crate) fn save_progress(profile: &Path, a: &SaveProgressArgs) -> Result<Value, OpError> {
    let c = catalogue()?;
    let file = save_file(profile, a.slot)?;
    let d = read_save(&file)?;
    let s = progress::Save::read(&d).ok_or_else(|| failed(format!("{} is not a save this reads", file.display())))?;
    let lines: Vec<Value> = c
        .items
        .iter()
        .map(|i| {
            json!({
                "chapter": i.chapter, "place": i.place, "area": i.area, "kind": i.kind,
                "reward": progress::REWARDS[i.reward].0,
                "name": pair([i.name(false), i.name(true)]),
                "note": pair([i.note(false), i.note(true)]),
                "done": i.done(&s), "feasible": i.feasible(&s), "can_mark": i.can_mark(),
            })
        })
        .collect();
    let places: serde_json::Map<String, Value> =
        c.places.iter().map(|(k, v)| (k.clone(), pair([v[0].as_str(), v[1].as_str()]))).collect();
    Ok(json!({
        "file": file.display().to_string(),
        "revision": revision(&file, &d, progress::CATALOGUE_TEXT),
        "chapters": c.chapters.iter().map(|ch| pair([ch[0].as_str(), ch[1].as_str()])).collect::<Vec<_>>(),
        "places": places,
        "lines": lines,
    }))
}

/// Line `a.line` marked done in the slot's save, the profile's save lock held throughout.
pub(crate) fn save_progress_mark(profile: &Path, a: &SaveProgressMarkArgs) -> Result<Value, OpError> {
    mark_flushing(profile, a, &dir_synced)
}

/// [`save_progress_mark`], its folders flushed by `flush` ([`dir_synced`]; a test's fails).
fn mark_flushing(
    profile: &Path,
    a: &SaveProgressMarkArgs,
    flush: &dyn Fn(&Path) -> std::io::Result<()>,
) -> Result<Value, OpError> {
    let c = catalogue()?;
    let item = c.items.get(a.line).ok_or_else(|| OpError::new("bad_args", format!("no line {}", a.line)))?;
    // (the lock first: the slot's newest save is chosen while nothing can write a newer one)
    let Some(_saves) = build_core::lock::SaveLock::take(profile).map_err(|e| failed(e.to_string()))? else {
        return Err(OpError::refused(
            "Close the game first: it is playing this profile, or the launcher is changing its saves.",
        ));
    };
    let file = save_file(profile, a.slot)?;
    // (a save the game left half written is put back by the game from its journal at its next start, over a mark; a
    //  save-work/ that can't be read, opened or listed, counts as one: build_core's check, the user folder's)
    if build_core::user_folder::journal_pending(&profile.join("saves")) {
        return Err(OpError::refused("Start the game once and quit it: it has a save to finish first."));
    }
    let backups = profile.join("saves").join("progress-backups");
    let before = read_save(&file)?;
    // (another uid's slot made the newest since the read, a copy or an import, this save written meanwhile, or another
    //  builder's catalogue, where the line's index may be another line)
    if revision(&file, &before, progress::CATALOGUE_TEXT) != a.revision {
        return Err(OpError::refused("The save changed since it was read: read it again, then mark the line."));
    }
    leftovers_removed(file.parent().unwrap_or(profile), |base| base == "progress.sav");
    leftovers_removed(&backups, backup_name);
    let after = progress::complete(&before, item).map_err(|e| OpError::refused(e.to_string()))?;
    let backup = new_backup(&backups, a.slot, &before, flush)?;
    write_marked(&file, &after)
        .map_err(|e| failed(format!("{}: {e} (the save before is kept: {})", file.display(), backup.display())))?;
    // (the save replaced: a flush of its folder that fails no longer undoes the mark, it is said beside it)
    Ok(marked(&backup, flush(file.parent().unwrap_or(profile))))
}

/// A mark's answer: its backup, and `unconfirmed`, why, when the save was replaced but its folder could not be
/// flushed ([`dir_synced`]): the slot holds the marked save (its revision is another: read it again), though a power
/// cut could still bring back the one before, kept as the backup.
fn marked(backup: &Path, flushed: std::io::Result<()>) -> Value {
    let unconfirmed = flushed.err().map(|e| {
        format!(
            "the line is marked, its folder not flushed ({e}): read the slot again; the save before is {}",
            backup.display()
        )
    });
    json!({ "backup": backup.display().to_string(), "unconfirmed": unconfirmed })
}

/// What a mark's temporary files are named after the file they become: `<name>.progress-mark.<pid>-<n>.tmp`, a name
/// of the mark's own, so a cleanup never takes another program's or the player's file.
const MARK_TEMPORARY: &str = ".progress-mark";

/// `d` written to `path` whole or not at all, as `build_core::fsx::write_atomic` writes, through a temporary file of
/// the mark's own name ([`MARK_TEMPORARY`]). Its folder is the caller's to flush ([`dir_synced`]): a backup's before
/// the save is replaced, the save's after, without undoing it.
fn write_marked(path: &Path, d: &[u8]) -> std::io::Result<()> {
    let mut name = path.file_name().unwrap_or_default().to_os_string();
    name.push(MARK_TEMPORARY);
    let tmp = build_core::fsx::temporary(&path.with_file_name(name));
    let written = (|| {
        // (create_new: a name of this call's own, never a link someone left at it followed)
        let mut f = fs::OpenOptions::new().write(true).create_new(true).open(&tmp)?;
        f.write_all(d)?;
        f.sync_all()
    })()
    .and_then(|()| build_core::fsx::rename(&tmp, path));
    if written.is_err() {
        let _ = fs::remove_file(&tmp);
    }
    written
}

/// `dir`'s entries flushed to the disk, so a rename into it (a backup's name, the save's) outlives a power cut: on
/// Linux and macOS a file's flush does not carry its name. Windows' NTFS logs a rename itself, and std has no handle
/// to flush a folder through there: nothing to do; nor on a file system that takes no flush of a folder (EINVAL: the
/// rename stands, a mark is not failed for it).
fn dir_synced(dir: &Path) -> std::io::Result<()> {
    #[cfg(unix)]
    match fs::File::open(dir)?.sync_all() {
        Err(e) if !matches!(e.kind(), std::io::ErrorKind::InvalidInput | std::io::ErrorKind::Unsupported) => {
            return Err(e);
        }
        _ => {}
    }
    #[cfg(not(unix))]
    let _ = dir;
    Ok(())
}

/// Whether `name` is a temporary file a mark made, its whole name: `<base>.progress-mark.<pid>-<n>.tmp`, `base` one
/// `is_base` takes.
fn mark_temporary(name: &str, is_base: impl Fn(&str) -> bool) -> bool {
    let digits = |s: &str| !s.is_empty() && s.bytes().all(|b| b.is_ascii_digit());
    name.strip_suffix(".tmp")
        .and_then(|n| n.rsplit_once(&format!("{MARK_TEMPORARY}.")))
        .and_then(|(base, run)| Some((base, run.split_once('-')?)))
        .is_some_and(|(base, (pid, n))| digits(pid) && digits(n) && is_base(base))
}

/// Whether `name` is a backup's, as [`new_backup`] names them: `<ms>-slot_NN-progress.sav`, `<ms>-slot_NN-<n>-progress.sav`.
fn backup_name(name: &str) -> bool {
    let digits = |s: &str| !s.is_empty() && s.bytes().all(|b| b.is_ascii_digit());
    let Some(head) = name.strip_suffix("-progress.sav") else { return false };
    let parts: Vec<&str> = head.split('-').collect();
    let slot = |s: &str| s.strip_prefix("slot_").is_some_and(|n| n.len() == 2 && digits(n));
    match parts[..] {
        [ms, s] => digits(ms) && slot(s),
        [ms, s, n] => digits(ms) && slot(s) && digits(n),
        _ => false,
    }
}

/// The temporary files a mark cut short left in `dir` ([`mark_temporary`] of a base `is_base` takes), removed: the
/// save lock is held, so none is another mark's under way, and a slot's copy would carry them. Nothing else is.
fn leftovers_removed(dir: &Path, is_base: impl Fn(&str) -> bool) {
    for e in fs::read_dir(dir).into_iter().flatten().flatten() {
        let n = e.file_name();
        if n.to_str().is_some_and(|n| mark_temporary(n, &is_base)) && e.file_type().is_ok_and(|t| t.is_file()) {
            let _ = fs::remove_file(e.path());
        }
    }
}

/// `d` written as a new file in `dir`, never over an earlier backup: `<ms>-slot_NN-progress.sav`, `-2`… then. The
/// name appears only once the copy is whole and flushed, with its folder (and the folder's own entry when it was just
/// made), by `flush` ([`dir_synced`]): a backup's name always holds a whole save, before the save is replaced (a
/// folder's flush that fails after it fails the mark, the save untouched, the whole copy left). The save lock held by
/// the caller means nothing else picks the same name meanwhile.
fn new_backup(
    dir: &Path,
    slot: u8,
    d: &[u8],
    flush: &dyn Fn(&Path) -> std::io::Result<()>,
) -> Result<PathBuf, OpError> {
    let why = |e: std::io::Error| failed(format!("{}: {e}", dir.display()));
    if !dir.is_dir() {
        fs::create_dir_all(dir).map_err(why)?;
    }
    // (its entry in its parent flushed at each mark, not only when made: a mark that failed at that flush left the
    // folder there, its entry maybe not on the disk)
    flush(dir.parent().unwrap_or(Path::new("."))).map_err(why)?;
    let when = SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |t| t.as_millis());
    for n in 1..100 {
        let p = dir.join(if n == 1 {
            format!("{when}-slot_{slot:02}-progress.sav")
        } else {
            format!("{when}-slot_{slot:02}-{n}-progress.sav")
        });
        if fs::symlink_metadata(&p).is_err() {
            return write_marked(&p, d).and_then(|()| flush(dir)).map(|()| p).map_err(why);
        }
    }
    Err(failed("too many backups at once"))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testing::Scratch;

    /// Every flag and enum value the catalogue names, at 0: a save that has a place for whatever a line writes.
    fn every_value() -> Vec<(u32, u32)> {
        let text = include_str!("../../../mods/progress/data/catalogue.tsv");
        let mut seen = std::collections::BTreeSet::new();
        for l in text.lines().filter(|l| !l.starts_with('#')) {
            let col: Vec<&str> = l.split('\t').collect();
            for c in [4, 5, 10].into_iter().filter_map(|i| col.get(i)) {
                for t in c.split([' ', '/', ';', '|', ',', ':', '=']) {
                    if !t.is_empty() && !t.bytes().all(|b| b.is_ascii_digit()) {
                        seen.insert(progress::hash(t.as_bytes()));
                    }
                }
            }
        }
        seen.into_iter().map(|h| (h, 0)).collect()
    }

    /// The line `english` names, by its index.
    fn line(english: &str) -> usize {
        let c = progress::CATALOGUE.as_ref().unwrap();
        c.items.iter().position(|i| i.name(true) == english).expect(english)
    }

    /// A mark of the Piece of Heart in the cliff's chest in slot 0, of the save as read now (its revision).
    fn cliff(s: &Scratch) -> SaveProgressMarkArgs {
        let r = save_progress(s.path(), &SaveProgressArgs { slot: 0 }).unwrap();
        let revision = r["revision"].as_str().unwrap().to_owned();
        SaveProgressMarkArgs { slot: 0, line: line("Piece of Heart: Cliff Chest"), revision }
    }

    /// The names in folder `rel` of the scratch.
    fn names(s: &Scratch, rel: &str) -> Vec<String> {
        let mut n: Vec<String> =
            fs::read_dir(s.path().join(rel)).unwrap().map(|e| e.unwrap().file_name().into_string().unwrap()).collect();
        n.sort();
        n
    }

    #[test]
    fn a_slot_reads_from_the_newest_save_and_a_slot_without_one_is_not_found() {
        let s = Scratch::new("progress-read");
        let chest = progress::hash(b"IsTreasureBoxOpen.15856256242099990922");
        s.write("saves/save/old/slot_01/progress.sav", progress::blank_save(&[(chest, 0)], &[]));
        std::thread::sleep(std::time::Duration::from_millis(50));
        s.write("saves/save/new/slot_01/progress.sav", progress::blank_save(&[(chest, 1)], &[]));
        let r = save_progress(s.path(), &SaveProgressArgs { slot: 1 }).unwrap();
        assert!(r["file"].as_str().unwrap().contains("new"));
        let lines = r["lines"].as_array().unwrap();
        assert_eq!(lines.len(), progress::CATALOGUE.as_ref().unwrap().items.len());
        assert_eq!(lines[line("Piece of Heart: Cliff Chest")]["done"], true);
        assert_eq!(lines[line("Piece of Heart: Cliff Chest")]["name"][0], "Fragment de cœur : le coffre de la falaise");
        assert_eq!(save_progress(s.path(), &SaveProgressArgs { slot: 2 }).unwrap_err().code, "not_found");
        assert_eq!(save_progress(s.path(), &SaveProgressArgs { slot: 100 }).unwrap_err().code, "bad_args");
    }

    /// A mark that made the backups' folder but could not flush its entry fails; the next one flushes it again before
    /// the save is replaced, the folder there already or not.
    #[test]
    fn a_mark_flushes_the_backups_folders_entry_again_after_one_that_failed_to() {
        let s = Scratch::new("progress-flush-again");
        let file = s.write("saves/save/u/slot_00/progress.sav", progress::blank_save(&every_value(), &[]));
        let before = fs::read(&file).unwrap();
        let saves = std::cell::Cell::new(0);
        let flush = |dir: &Path| {
            if dir.ends_with("saves") {
                saves.set(saves.get() + 1);
                if saves.get() == 1 {
                    return Err(std::io::Error::other("EIO"));
                }
                assert_eq!(fs::read(&file).unwrap(), before, "the retry flushes before the save is replaced");
            }
            Ok(())
        };
        assert!(super::mark_flushing(s.path(), &cliff(&s), &flush).is_err());
        assert_eq!(fs::read(&file).unwrap(), before, "the save untouched");
        assert!(s.path().join("saves/progress-backups").is_dir(), "the folder made, its entry not flushed");
        super::mark_flushing(s.path(), &cliff(&s), &flush).expect("marked");
        assert_eq!(saves.get(), 2, "the saves' folder flushed again before the save is replaced");
    }

    /// A folder's flush that fails: the save's, once it is replaced, leaves the mark done and says so; a backup's, before
    /// the save is touched, fails the mark and leaves the save as it was.
    #[test]
    fn a_folder_flush_that_fails_is_said_after_the_save_is_replaced_and_fails_the_mark_before() {
        let s = Scratch::new("progress-flush");
        let file = s.write("saves/save/u/slot_00/progress.sav", progress::blank_save(&every_value(), &[]));
        let before = fs::read(&file).unwrap();
        let refuse = |name: &'static str| {
            move |dir: &Path| {
                if dir.ends_with(name) { Err(std::io::Error::other("EIO")) } else { Ok(()) }
            }
        };
        // the backups' folder: failed, nothing marked
        let e = super::mark_flushing(s.path(), &cliff(&s), &refuse("progress-backups")).unwrap_err();
        assert!(e.text.contains("EIO"), "{}", e.text);
        assert_eq!(fs::read(&file).unwrap(), before, "the save untouched");
        // the save's folder: done, said, its backup the save before
        let r = super::mark_flushing(s.path(), &cliff(&s), &refuse("slot_00")).expect("marked");
        assert!(r["unconfirmed"].as_str().is_some_and(|w| w.contains("EIO")), "{r}");
        assert_ne!(fs::read(&file).unwrap(), before, "the line marked");
        assert_eq!(fs::read(r["backup"].as_str().unwrap()).unwrap(), before, "the save before, kept");
        assert!(marked(Path::new("b"), Ok(()))["unconfirmed"].is_null(), "flushed: nothing to say");
    }

    #[test]
    fn a_mark_writes_the_line_done_after_a_backup_and_never_twice() {
        let s = Scratch::new("progress-mark");
        let file = s.write("saves/save/u/slot_00/progress.sav", progress::blank_save(&every_value(), &[]));
        let before = fs::read(&file).unwrap();
        let a = cliff(&s);
        let r = save_progress_mark(s.path(), &a).unwrap();
        assert_eq!(fs::read(r["backup"].as_str().unwrap()).unwrap(), before, "the save before, kept");
        let after = save_progress(s.path(), &SaveProgressArgs { slot: 0 }).unwrap();
        assert_eq!(after["lines"][a.line]["done"], true);
        let e = save_progress_mark(s.path(), &cliff(&s)).unwrap_err();
        assert!(e.code == "refused" && !e.text.contains("changed since"), "done already: {}", e.text);
        assert_eq!(names(&s, "saves/save/u/slot_00"), ["progress.sav"], "no temporary file left");
        assert_eq!(names(&s, "saves/progress-backups").len(), 1, "one backup, no temporary file");
    }

    /// The player read slot 0 of uid `a`; a copy or an import then made uid `b`'s slot 0 the newest. A mark of what
    /// they read must not write `b`'s adventure, nor `a`'s once it is no longer the slot's save.
    #[test]
    fn a_mark_of_a_save_no_longer_the_slots_is_refused_and_writes_nothing() {
        let s = Scratch::new("progress-stale");
        let first = s.write("saves/save/a/slot_00/progress.sav", progress::blank_save(&every_value(), &[]));
        let a = cliff(&s);
        std::thread::sleep(std::time::Duration::from_millis(50));
        let mut other = every_value();
        other.push((progress::hash(b"Step_Other"), 0));
        let second = s.write("saves/save/b/slot_00/progress.sav", progress::blank_save(&other, &[]));
        let (was_first, was_second) = (fs::read(&first).unwrap(), fs::read(&second).unwrap());
        let e = save_progress_mark(s.path(), &a).unwrap_err();
        assert!(e.code == "refused" && e.text.contains("changed since"), "{}", e.text);
        assert_eq!(fs::read(&first).unwrap(), was_first, "the save read, untouched");
        assert_eq!(fs::read(&second).unwrap(), was_second, "the newest, another adventure, untouched");
        assert!(!s.path().join("saves/progress-backups").exists(), "no backup made");
        // (read again: the newest is marked)
        assert!(save_progress_mark(s.path(), &cliff(&s)).is_ok());
        assert_ne!(fs::read(&second).unwrap(), was_second);
        // (a copy of the same bytes made the newest under a third uid: the same save to the byte, another adventure)
        let a = cliff(&s);
        std::thread::sleep(std::time::Duration::from_millis(50));
        let third = s.write("saves/save/c/slot_00/progress.sav", fs::read(&second).unwrap());
        let was_third = fs::read(&third).unwrap();
        assert!(save_progress_mark(s.path(), &a).unwrap_err().text.contains("changed since"));
        assert_eq!(fs::read(&third).unwrap(), was_third, "the copy, untouched");
    }

    /// A mark cut short (the launcher killed) leaves its temporary files: the next one removes them, as a slot's copy
    /// would carry them; anything else is left.
    #[test]
    fn a_mark_removes_what_a_mark_cut_short_left() {
        let s = Scratch::new("progress-leftovers");
        s.write("saves/save/u/slot_00/progress.sav", progress::blank_save(&every_value(), &[]));
        s.write("saves/save/u/slot_00/progress.sav.progress-mark.123-0.tmp", b"half");
        s.write("saves/progress-backups/1-slot_00-progress.sav.progress-mark.123-1.tmp", b"half");
        s.write("saves/progress-backups/1-slot_00-2-progress.sav.progress-mark.123-2.tmp", b"half");
        save_progress_mark(s.path(), &cliff(&s)).unwrap();
        assert_eq!(names(&s, "saves/save/u/slot_00"), ["progress.sav"]);
        let left = names(&s, "saves/progress-backups");
        assert!(left.len() == 1 && left[0].ends_with("-slot_00-progress.sav"), "{left:?}");
    }

    /// Files beside the save and its backups that a mark did not make, whatever they look like, are left: by a
    /// refused mark (nothing is touched before the save read is the one the player saw) and by one that writes.
    #[test]
    fn a_mark_leaves_every_file_it_did_not_make() {
        let s = Scratch::new("progress-not-ours");
        s.write("saves/save/u/slot_00/progress.sav", progress::blank_save(&every_value(), &[]));
        let slot = [
            "progress.sav.manual-copy.tmp",
            "progress.sav.123-0.tmp",
            "progress.sav.progress-mark.tmp",
            "progress.sav.progress-mark.1-x.tmp",
            "old-progress.sav.progress-mark.1-2.tmp",
        ];
        let backups = [
            "keep.tmp",
            "keep-progress.sav.notes.tmp",
            "mine-progress.sav.progress-mark.1-2.tmp",
            "1-slot_0-progress.sav.progress-mark.1-2.tmp",
        ];
        for n in slot {
            s.write(&format!("saves/save/u/slot_00/{n}"), b"someone's");
        }
        for n in backups {
            s.write(&format!("saves/progress-backups/{n}"), b"someone's");
        }
        let mut theirs: Vec<String> = slot.iter().map(|n| (*n).to_owned()).collect();
        theirs.push("progress.sav".to_owned());
        theirs.sort();
        // (and a mark's own leftover: a refused mark touches nothing, that one included)
        let own = s.write("saves/save/u/slot_00/progress.sav.progress-mark.1-2.tmp", b"half");
        let stale = SaveProgressMarkArgs { revision: "0".repeat(16), ..cliff(&s) };
        assert!(save_progress_mark(s.path(), &stale).unwrap_err().text.contains("changed since"));
        assert!(own.exists(), "a refused mark cleans nothing");
        fs::remove_file(&own).unwrap();
        assert_eq!(names(&s, "saves/save/u/slot_00"), theirs, "a refused mark");
        assert_eq!(names(&s, "saves/progress-backups").len(), backups.len());
        save_progress_mark(s.path(), &cliff(&s)).unwrap();
        assert_eq!(names(&s, "saves/save/u/slot_00"), theirs, "a mark that writes");
        let left = names(&s, "saves/progress-backups");
        assert!(backups.iter().all(|n| left.contains(&(*n).to_owned())) && left.len() == backups.len() + 1, "{left:?}");
    }

    /// A line is marked by its index in the catalogue the read was made against: a builder whose catalogue differs
    /// (a line added or moved since the read) refuses the read's revision, as for a save changed meanwhile.
    #[test]
    fn a_read_of_another_catalogue_is_not_marked() {
        let s = Scratch::new("progress-catalogue");
        let file = s.write("saves/save/u/slot_00/progress.sav", progress::blank_save(&every_value(), &[]));
        let d = fs::read(&file).unwrap();
        let moved = format!("# a line added at the top\n{}", progress::CATALOGUE_TEXT);
        let older = SaveProgressMarkArgs { revision: revision(&file, &d, &moved), ..cliff(&s) };
        let e = save_progress_mark(s.path(), &older).unwrap_err();
        assert!(e.code == "refused" && e.text.contains("changed since"), "{}", e.text);
        assert_eq!(fs::read(&file).unwrap(), d, "the save untouched");
        assert!(save_progress_mark(s.path(), &cliff(&s)).is_ok(), "read again, it is marked");
    }

    /// A slot's file larger than any save is refused before it is read whole; a folder in its place is no save.
    #[test]
    fn a_file_larger_than_a_save_is_refused_unread() {
        let s = Scratch::new("progress-large");
        let mut big = progress::blank_save(&every_value(), &[]);
        big.resize(usize::try_from(SAVE_MAX).unwrap() + 1, 0);
        s.write("saves/save/u/slot_00/progress.sav", &big);
        let e = save_progress(s.path(), &SaveProgressArgs { slot: 0 }).unwrap_err();
        assert!(e.text.contains("larger than a save"), "{}", e.text);
        fs::create_dir_all(s.path().join("saves/save/v/slot_01/progress.sav")).unwrap();
        let e = save_progress(s.path(), &SaveProgressArgs { slot: 1 }).unwrap_err();
        assert!(e.text.contains("is not a file"), "{}", e.text);
    }

    /// Something left at the name an earlier mark wrote its new save to (`progress.sav.progress`) is neither followed
    /// nor in the way: each write takes a temporary name of its own.
    #[test]
    fn a_mark_takes_a_temporary_name_of_its_own() {
        let s = Scratch::new("progress-temporary");
        s.write("saves/save/u/slot_00/progress.sav", progress::blank_save(&every_value(), &[]));
        let left = s.write("saves/save/u/slot_00/progress.sav.progress/kept", b"someone's");
        save_progress_mark(s.path(), &cliff(&s)).unwrap();
        assert_eq!(fs::read(&left).unwrap(), b"someone's");
        assert_eq!(names(&s, "saves/save/u/slot_00"), ["progress.sav", "progress.sav.progress"]);
    }

    #[test]
    fn a_mark_is_refused_while_the_game_has_a_save_journal_to_replay() {
        let s = Scratch::new("progress-journal");
        let file = s.write("saves/save/u/slot_00/progress.sav", progress::blank_save(&every_value(), &[]));
        s.write("saves/save-work/u.journal", b"pending");
        let before = fs::read(&file).unwrap();
        let a = cliff(&s);
        assert_eq!(save_progress_mark(s.path(), &a).unwrap_err().code, "refused");
        assert_eq!(fs::read(&file).unwrap(), before, "the save untouched");
    }

    #[test]
    fn a_mark_is_refused_while_the_save_journal_cannot_be_read() {
        let s = Scratch::new("progress-journal-unread");
        let file = s.write("saves/save/u/slot_00/progress.sav", progress::blank_save(&every_value(), &[]));
        // (a file where the folder should be: read_dir fails, and what it holds is not known)
        s.write("saves/save-work", b"not a folder");
        let before = fs::read(&file).unwrap();
        let a = cliff(&s);
        assert_eq!(save_progress_mark(s.path(), &a).unwrap_err().code, "refused");
        assert_eq!(fs::read(&file).unwrap(), before, "the save untouched");
    }

    #[test]
    fn a_mark_is_refused_while_the_profiles_saves_are_held() {
        let s = Scratch::new("progress-playing");
        let file = s.write("saves/save/u/slot_00/progress.sav", progress::blank_save(&every_value(), &[]));
        let before = fs::read(&file).unwrap();
        // (the game's run holds it from the builder's play, and the launcher's import, copy or mark holds it too)
        let playing = build_core::lock::SaveLock::take(s.path()).unwrap().expect("the lock");
        let a = cliff(&s);
        let e = save_progress_mark(s.path(), &a).unwrap_err();
        assert_eq!(e.code, "refused");
        assert_eq!(fs::read(&file).unwrap(), before, "the save untouched");
        drop(playing);
        assert!(save_progress_mark(s.path(), &a).is_ok(), "the game closed, it is written");
    }
}
