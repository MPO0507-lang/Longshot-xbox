//! `save_progress` and `save_progress_mark`: the Progress catalogue (the crate `progress`) against a save slot of the
//! profile, for the launcher's Progress page (docs/dev/reference/mod-ops.md, "A save's progress"). Not from the game: in
//! the game, `longshot/progress` evaluates the same catalogue over the live game's values.
//!
//! A mark writes the save while nothing plays the profile: its save lock (`.longshot-save-transfer.lock`, build_core's
//! SaveLock, which the builder's play holds for the game's run and the launcher for its own save changes) is taken for
//! the write, so neither the game nor a launcher transfer runs in the middle of it; the save is copied to
//! `saves/progress-backups/` first, then replaced whole through a temporary file.

use std::fs;
use std::io::Read;
use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

use serde_json::{Value, json};

use crate::ops::{OpError, SaveProgressArgs, SaveProgressMarkArgs};

/// The highest slot a profile has (`slot_00` to `slot_99`).
const SLOT_MAX: u8 = 99;

/// The largest save this reads, as the save tools' own limit.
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

/// The profile's save lock taken (nothing writes a save while it is held), the slot's save picked under it, and no
/// save journal waiting: a save read or written now is whole, and its caption is the same record's.
fn locked_save(profile: &Path, slot: u8) -> Result<(build_core::lock::SaveLock, PathBuf), OpError> {
    // (the lock first: the newest save is picked while nothing can write a newer one)
    let Some(saves) = build_core::lock::SaveLock::take(profile).map_err(|e| failed(e.to_string()))? else {
        return Err(OpError::refused(
            "Close the game first: it is playing this profile, or the launcher is changing its saves.",
        ));
    };
    let file = save_file(profile, slot)?;
    // (a save the game left half written is put back by the game from its journal at its next start, over a mark)
    if pending_journal(profile) {
        return Err(OpError::refused("Start the game once and quit it: it has a save to finish first."));
    }
    Ok((saves, file))
}

/// `file` read whole: a regular file of at most `SAVE_MAX` bytes. At most one byte more is read, so a file that grows
/// after it was looked at stays bounded.
fn read_save(file: &Path) -> Result<Vec<u8>, OpError> {
    let bad = |e: std::io::Error| failed(format!("{}: {e}", file.display()));
    let not_regular = || failed(format!("{} is not a regular file", file.display()));
    // (looked at before it is opened: opening a pipe would wait for a writer)
    if !fs::metadata(file).map_err(bad)?.is_file() {
        return Err(not_regular());
    }
    let f = fs::File::open(file).map_err(bad)?;
    if !f.metadata().map_err(bad)?.is_file() {
        return Err(not_regular());
    }
    let mut d = vec![];
    f.take(SAVE_MAX + 1).read_to_end(&mut d).map_err(bad)?;
    if d.len() as u64 > SAVE_MAX {
        return Err(failed(format!("{} is larger than {SAVE_MAX} bytes", file.display())));
    }
    Ok(d)
}

/// Every line of the catalogue, its texts in the language asked for (English by default, and where that language has
/// none) and its state in the slot's save.
pub(crate) fn save_progress(profile: &Path, a: &SaveProgressArgs) -> Result<Value, OpError> {
    let c = catalogue()?;
    // (the save and its caption are one record: read with the lock held, no save journal waiting)
    let (_saves, file) = locked_save(profile, a.slot)?;
    let d = read_save(&file)?;
    let s = progress::Save::read(&d).ok_or_else(|| failed(format!("{} is not a save this reads", file.display())))?;
    let lang = a.language.as_deref().unwrap_or("en");
    let text = |key: &str| progress::text(lang, key).map_or_else(|| key.to_owned(), str::to_owned);
    let lines: Vec<Value> = c
        .items
        .iter()
        .map(|i| {
            let [reward_text, needs, detail] = i.parts(lang);
            json!({
                "id": i.id, "chapter": i.chapter, "place": i.place, "area": i.area, "kind": i.kind,
                "reward": progress::REWARDS[i.reward].0,
                "name": i.name(lang), "gives": reward_text, "needs": needs, "detail": detail,
                "state": i.state(&s).key(), "can_mark": i.can_mark(),
                "placements": i.placements.iter().map(|k| format!("{k:016x}")).collect::<Vec<_>>(),
                "test": i.test_text, "needs_tests": i.needs_text, "effects": i.effects,
            })
        })
        .collect();
    let places: serde_json::Map<String, Value> =
        c.places.iter().map(|k| (k.clone(), json!(text(&format!("place.{k}"))))).collect();
    // (each list in its order, each entry named: a line's `kind`, `reward` and `area` are their keys)
    let named = |keys: &mut dyn Iterator<Item = &str>, prefix: &str| {
        keys.map(|k| json!({ "key": k, "name": text(&format!("{prefix}.{k}")) })).collect::<Vec<_>>()
    };
    let mut kinds = named(&mut progress::KINDS.iter().map(|k| k.0), "kind");
    for (k, (key, _)) in kinds.iter_mut().zip(progress::KINDS) {
        k["reward_in_name"] = progress::REWARD_IN_NAME.contains(key).into();
    }
    let words: serde_json::Map<String, Value> = progress::NEEDS_WORDS
        .iter()
        .map(|w| ((*w).to_owned(), json!(text(&format!("needs.{w}")).split('|').collect::<Vec<_>>())))
        .collect();
    let stats: Vec<Value> = c
        .stat_names
        .iter()
        .map(|n| json!({ "key": n, "value": c.stats.get(n).and_then(|h| s.values.get(h)) }))
        .collect();
    // (the slot's caption, beside its save: where the save was made, for the file list)
    let mut head = vec![];
    let saved_area = fs::File::open(file.with_file_name("caption.sav"))
        .and_then(|f| f.take(progress::CAPTION_READ as u64).read_to_end(&mut head))
        .ok()
        .and_then(|_| progress::caption_area(&head));
    Ok(json!({
        "file": file.display().to_string(),
        "chapters": (0..c.chapters).map(|n| text(&format!("chapter.{n}"))).collect::<Vec<_>>(),
        "places": places,
        "areas": named(&mut progress::AREA_ORDER.iter().copied(), "place"),
        "kinds": kinds,
        "rewards": named(&mut progress::REWARDS.iter().map(|r| r.0), "reward"),
        "stats": stats,
        "words": words,
        "saved_area": saved_area,
        "lines": lines,
    }))
}

/// Line `a.line` marked done in the slot's save, the profile's save lock held throughout.
pub(crate) fn save_progress_mark(profile: &Path, a: &SaveProgressMarkArgs) -> Result<Value, OpError> {
    let c = catalogue()?;
    let (_, item) = c.line(&a.line).ok_or_else(|| OpError::new("bad_args", format!("no line {}", a.line)))?;
    let (_saves, file) = locked_save(profile, a.slot)?;
    let before = read_save(&file)?;
    let after = progress::complete(&before, item).map_err(|e| OpError::refused(e.to_string()))?;
    let backup = new_backup(&profile.join("saves").join("progress-backups"), a.slot, &before)?;
    build_core::fsx::write_atomic(&file, &after).map_err(|e| failed(e.to_string()))?;
    Ok(json!({ "backup": backup.display().to_string() }))
}

/// `d` written as a new file in `dir`, never over an earlier backup: `<ms>-slot_NN-progress.sav`, `-2`… then. The
/// name appears only once the copy is whole and flushed (a failed write leaves nothing under it); the save lock held
/// by the caller means nothing else picks the same name meanwhile.
fn new_backup(dir: &Path, slot: u8, d: &[u8]) -> Result<PathBuf, OpError> {
    fs::create_dir_all(dir).map_err(|e| failed(format!("{}: {e}", dir.display())))?;
    let when = SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |t| t.as_millis());
    for n in 1..100 {
        let p = dir.join(if n == 1 {
            format!("{when}-slot_{slot:02}-progress.sav")
        } else {
            format!("{when}-slot_{slot:02}-{n}-progress.sav")
        });
        if fs::symlink_metadata(&p).is_err() {
            return build_core::fsx::write_atomic(&p, d).map(|()| p).map_err(|e| failed(e.to_string()));
        }
    }
    Err(failed("too many backups at once"))
}

/// Whether the game left a save journal to replay (`saves/save-work/*.journal`): it writes its saves through one and
/// puts them in place again from it at its next start. A `save-work` that is there but can't be read counts as one,
/// as build_core's user folder counts it.
fn pending_journal(profile: &Path) -> bool {
    match fs::read_dir(profile.join("saves").join("save-work")) {
        Ok(rd) => rd.flatten().any(|e| e.path().extension().is_some_and(|x| x == "journal")),
        Err(e) => e.kind() != std::io::ErrorKind::NotFound,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testing::Scratch;

    /// Every flag and enum value the catalogue names, at 0: a save that has a place for whatever a line writes.
    fn every_value() -> Vec<(u32, u32)> {
        let text = include_str!("../../progress/data/catalogue.tsv");
        let mut seen = std::collections::BTreeSet::new();
        for l in text.lines().filter(|l| !l.starts_with('#')) {
            let col: Vec<&str> = l.split('\t').collect();
            for c in [6, 7, 8].into_iter().filter_map(|i| col.get(i)) {
                for t in c.split([' ', '/', ';', '|', ',', ':', '=']) {
                    if !t.is_empty() && !t.bytes().all(|b| b.is_ascii_digit()) {
                        seen.insert(progress::hash(t.as_bytes()));
                    }
                }
            }
        }
        seen.into_iter().map(|h| (h, 0)).collect()
    }

    /// The Piece of Heart in the cliff's chest (Gerudo Valley), by its id.
    const CLIFF: &str = "heart.gerudo_valley.cliff_chest";

    fn index(id: &str) -> usize {
        progress::CATALOGUE.as_ref().unwrap().line(id).expect(id).0
    }

    fn read(slot: u8, language: Option<&str>) -> SaveProgressArgs {
        SaveProgressArgs { slot, language: language.map(str::to_owned) }
    }

    #[test]
    fn a_slot_reads_from_the_newest_save_and_a_slot_without_one_is_not_found() {
        let s = Scratch::new("progress-read");
        let chest = progress::hash(b"IsTreasureBoxOpen.15856256242099990922");
        let max_life = progress::hash(b"PlayerStatus.MaxLife");
        // (the newer one written first, and the dates set: the newest is by date, not by when it was made)
        let new =
            s.write("saves/save/new/slot_01/progress.sav", progress::blank_save(&[(chest, 1), (max_life, 12)], &[]));
        let old = s.write("saves/save/old/slot_01/progress.sav", progress::blank_save(&[(chest, 0)], &[]));
        for (f, secs) in [(&old, 1_000_000), (&new, 2_000_000)] {
            let t = std::time::SystemTime::UNIX_EPOCH + std::time::Duration::from_secs(secs);
            fs::File::options().write(true).open(f).unwrap().set_modified(t).unwrap();
        }
        let r = save_progress(s.path(), &read(1, None)).unwrap();
        assert!(r["file"].as_str().unwrap().contains("new"));
        let lines = r["lines"].as_array().unwrap();
        assert_eq!(lines.len(), progress::CATALOGUE.as_ref().unwrap().items.len());
        let cliff = &lines[index(CLIFF)];
        assert_eq!((cliff["id"].as_str(), cliff["state"].as_str()), (Some(CLIFF), Some("done")));
        assert_eq!(cliff["name"], "Piece of Heart: Cliff Chest", "English by default");
        let fr = save_progress(s.path(), &read(1, Some("fr"))).unwrap();
        assert_eq!(fr["lines"][index(CLIFF)]["name"], "Fragment de cœur : le coffre de la falaise");
        assert_eq!(fr["places"]["Story"], "Histoire");
        // the kinds and rewards in their order, named in the language asked
        let keys =
            |r: &Value, list: &str| r[list].as_array().unwrap().iter().map(|k| k["key"].clone()).collect::<Vec<_>>();
        assert_eq!(keys(&r, "kinds").len(), progress::KINDS.len());
        assert_eq!(keys(&r, "kinds")[0], "story");
        assert_eq!(keys(&r, "rewards").last().unwrap(), "other");
        assert_eq!(keys(&fr, "rewards"), keys(&r, "rewards"));
        assert_eq!(r["kinds"][4], json!({ "key": "chest", "name": "Chests", "reward_in_name": false }));
        assert_eq!(r["kinds"][5]["reward_in_name"], true);
        assert_eq!(r["rewards"][7]["name"], "Everything else");
        assert_eq!(
            (fr["kinds"][4]["name"].as_str(), fr["rewards"][7]["name"].as_str()),
            (Some("Coffres"), Some("Tout le reste"))
        );
        // the areas in story order, the totals' values in this save, the needs' words, each line's test
        assert_eq!(keys(&r, "areas").len(), progress::AREA_ORDER.len());
        assert_eq!(r["areas"][0], json!({ "key": "KokiriForest", "name": r["places"]["KokiriForest"] }));
        assert_eq!(r["stats"][0], json!({ "key": "PlayerStatus.MPMax", "value": null }), "a value the save lacks");
        assert_eq!(r["stats"][1], json!({ "key": "PlayerStatus.MaxLife", "value": 12 }), "the save's value");
        assert_eq!(fr["words"]["or"], json!(["ou"]));
        assert!(r["words"]["adult_only"].as_array().unwrap().contains(&json!("hookshot")));
        assert_eq!(cliff["test"], "bool IsTreasureBoxOpen.15856256242099990922 0");
        let fall = &lines[index("heart.gerudo_valley.waterfall")];
        assert_eq!(fall["placements"], json!([format!("{:016x}", 16129198288828948135u64)]), "a key's placement");
        assert_eq!(cliff["placements"], json!(["dc0cbd0ac9f0b18a"]), "a chest's placement");
        let item = &progress::CATALOGUE.as_ref().unwrap().items[index(CLIFF)];
        assert_eq!(cliff["effects"], json!(item.effects));
        assert!(!item.effects.is_empty());
        // (a line with needs: the catalogue's tests, as catalogue() gives them)
        let poe = "chest.hyrule_field.north_poe_chest";
        assert_eq!(lines[index(poe)]["needs_tests"], json!([[["bool IsGet.Weapon_Sword_Master 0"]]]));
        assert_eq!(r["saved_area"], Value::Null, "no caption");
        let mut caption = vec![0u8; progress::CAPTION_READ];
        caption[..4].copy_from_slice(&[4, 3, 2, 1]);
        caption[684..684 + 26].copy_from_slice(b"GerudoValley/GerudoValley_");
        s.write("saves/save/new/slot_01/caption.sav", &caption[..800]);
        assert_eq!(save_progress(s.path(), &read(1, None)).unwrap()["saved_area"], Value::Null, "a caption cut short");
        s.write("saves/save/new/slot_01/caption.sav", caption);
        assert_eq!(save_progress(s.path(), &read(1, None)).unwrap()["saved_area"], "GerudoValley");
        let ja = save_progress(s.path(), &read(1, Some("ja"))).unwrap();
        assert_eq!(ja["lines"][index(CLIFF)]["name"], cliff["name"], "a language with no texts: English");
        assert_eq!(save_progress(s.path(), &read(2, None)).unwrap_err().code, "not_found");
        assert_eq!(save_progress(s.path(), &read(100, None)).unwrap_err().code, "bad_args");
    }

    #[test]
    fn a_mark_writes_the_line_done_after_a_backup_and_never_twice() {
        let s = Scratch::new("progress-mark");
        let file = s.write("saves/save/u/slot_00/progress.sav", progress::blank_save(&every_value(), &[]));
        let before = fs::read(&file).unwrap();
        let a = SaveProgressMarkArgs { slot: 0, line: CLIFF.to_owned() };
        let r = save_progress_mark(s.path(), &a).unwrap();
        assert_eq!(fs::read(r["backup"].as_str().unwrap()).unwrap(), before, "the save before, kept");
        let after = save_progress(s.path(), &read(0, None)).unwrap();
        assert_eq!(after["lines"][index(CLIFF)]["state"], "done");
        let none = SaveProgressMarkArgs { slot: 0, line: "heart.nowhere.none".to_owned() };
        assert_eq!(save_progress_mark(s.path(), &none).unwrap_err().code, "bad_args", "no such line");
        assert_eq!(save_progress_mark(s.path(), &a).unwrap_err().code, "refused", "done already");
        let names: Vec<_> =
            fs::read_dir(s.path().join("saves/save/u/slot_00")).unwrap().flatten().map(|e| e.file_name()).collect();
        assert_eq!(names, ["progress.sav"], "no temporary file left");
    }

    #[test]
    fn a_mark_leaves_a_file_at_the_old_fixed_temporary_name_alone() {
        let s = Scratch::new("progress-mark-temp");
        s.write("saves/save/u/slot_00/progress.sav", progress::blank_save(&every_value(), &[]));
        let planted = s.write("saves/save/u/slot_00/progress.sav.progress", b"not ours");
        let a = SaveProgressMarkArgs { slot: 0, line: CLIFF.to_owned() };
        save_progress_mark(s.path(), &a).unwrap();
        assert_eq!(fs::read(&planted).unwrap(), b"not ours", "the temporary file is a name of its own");
    }

    #[test]
    fn backups_never_share_a_name_and_none_is_left_half_named() {
        let s = Scratch::new("progress-backups");
        let dir = s.path().join("saves/progress-backups");
        // (more than one in the same millisecond: each takes the next free name)
        let made: Vec<_> = (0u8..5).map(|n| new_backup(&dir, 3, &[n; 4]).unwrap()).collect();
        for (n, p) in made.iter().enumerate() {
            assert_eq!(fs::read(p).unwrap(), [n as u8; 4], "{}", p.display());
        }
        let names: Vec<_> =
            fs::read_dir(&dir).unwrap().flatten().map(|e| e.file_name().into_string().unwrap()).collect();
        assert_eq!(names.len(), 5);
        assert!(names.iter().all(|n| n.ends_with("-progress.sav")), "only whole copies under their names: {names:?}");
    }

    #[test]
    fn a_save_that_is_too_large_or_not_a_file_is_not_read() {
        let s = Scratch::new("progress-bounded");
        let file = s.write("saves/save/u/slot_00/progress.sav", vec![0u8; SAVE_MAX as usize + 1]);
        let a = SaveProgressMarkArgs { slot: 0, line: CLIFF.to_owned() };
        for e in [save_progress(s.path(), &read(0, None)).unwrap_err(), save_progress_mark(s.path(), &a).unwrap_err()] {
            assert!(e.text.contains("is larger than"), "{}", e.text);
        }
        assert_eq!(read_save(&file).unwrap_err().code, "failed");
        fs::write(&file, vec![0u8; SAVE_MAX as usize]).unwrap();
        assert_eq!(read_save(&file).unwrap().len() as u64, SAVE_MAX, "the limit itself is let through");
        let dir = s.path().join("saves/save/u/slot_01/progress.sav");
        fs::create_dir_all(&dir).unwrap();
        let e = save_progress(s.path(), &read(1, None)).unwrap_err();
        assert!(e.text.contains("not a regular file"), "{}", e.text);
    }

    #[test]
    fn a_read_is_refused_while_the_saves_are_held_or_a_journal_waits() {
        let s = Scratch::new("progress-read-refused");
        s.write("saves/save/u/slot_00/progress.sav", progress::blank_save(&every_value(), &[]));
        let playing = build_core::lock::SaveLock::take(s.path()).unwrap().expect("the lock");
        assert_eq!(save_progress(s.path(), &read(0, None)).unwrap_err().code, "refused", "the lock is held");
        drop(playing);
        s.write("saves/save-work/u.journal", b"pending");
        assert_eq!(save_progress(s.path(), &read(0, None)).unwrap_err().code, "refused", "a journal waits");
        fs::remove_file(s.path().join("saves/save-work/u.journal")).unwrap();
        assert!(save_progress(s.path(), &read(0, None)).is_ok(), "nothing in the way, it is read");
    }

    #[test]
    fn a_mark_is_refused_while_the_game_has_a_save_journal_to_replay() {
        let s = Scratch::new("progress-journal");
        let file = s.write("saves/save/u/slot_00/progress.sav", progress::blank_save(&every_value(), &[]));
        s.write("saves/save-work/u.journal", b"pending");
        let before = fs::read(&file).unwrap();
        let a = SaveProgressMarkArgs { slot: 0, line: CLIFF.to_owned() };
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
        let a = SaveProgressMarkArgs { slot: 0, line: CLIFF.to_owned() };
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
        let a = SaveProgressMarkArgs { slot: 0, line: CLIFF.to_owned() };
        let e = save_progress_mark(s.path(), &a).unwrap_err();
        assert_eq!(e.code, "refused");
        assert_eq!(fs::read(&file).unwrap(), before, "the save untouched");
        drop(playing);
        assert!(save_progress_mark(s.path(), &a).is_ok(), "the game closed, it is written");
    }
}
