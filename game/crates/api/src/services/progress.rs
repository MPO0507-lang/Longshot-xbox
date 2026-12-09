//! `longshot/progress` (progress.toml): the Progress catalogue (the crate `progress`, which the launcher's modtool ops
//! read too) and each line's state in the save being played, evaluated here once for every mod.
//!
//! **Reads.** Nothing of the game is read while no mod asks. `states()` reads the catalogue's flags and placements at
//! once when it has nothing fresh (the first call after a save is loaded, or values over [`STALE_NS`] old), else it
//! answers from the last read and starts a new one. While a mod listens to `changed`, a read starts each [`EVERY_NS`].
//! A read is spread over frames ([`PART`] flags a frame, then the placements in a frame of their own) and works the
//! states out again only when a value differs from the last read; the lines whose state moved go to `changed`'s
//! listeners. A load of a save (storage's save serial) or the title screen drops what was read: the next read is the
//! save's states as a whole, told with no `previous`.

use std::sync::LazyLock;

use game_sites::MainThread;

use crate::bindings::{
    EventId, GameMode, ProgressApi, ProgressChange, ProgressLineChange, ProgressState, ProgressTextOptions,
};
use crate::call::CallCx;
use crate::error::{ApiError, ApiResult, ErrorClass};
use crate::script::ScriptHost;
use crate::value::{Json, ToValue};

use super::Services;

/// The flags one frame of a spread read reads (some 6 frames for the catalogue's).
const PART: usize = 64;
/// While a mod listens to `changed`: a read each second at most.
const EVERY_NS: i64 = 1_000_000_000;
/// Values older than this are read again whole, at once, by `states()`.
const STALE_NS: i64 = 3_000_000_000;
/// A spread read under way longer than this is taken for lost (a frame rate too low for it, a stall).
const LOST_NS: i64 = 2_000_000_000;

/// What the service keeps between frames.
#[derive(Default)]
pub(crate) struct ProgressService {
    /// The raw reads the states were worked out from (flags in the catalogue's `hashes` order, keys in its `keys`
    /// order), the states, when (the clock's ns) and in which save (storage's save serial).
    last: Option<Last>,
    /// A spread read under way: the flags read so far, its start and its save.
    reading: Option<Reading>,
    /// When the last spread read started (the clock's ns).
    started: i64,
    /// Changes found by a `states()` call's read, for the listeners at the next step.
    pending: Vec<ProgressLineChange>,
}

struct Last {
    flags: Vec<Option<i64>>,
    keys: Vec<Option<bool>>,
    states: Vec<progress::State>,
    at: i64,
    serial: u32,
}

struct Reading {
    flags: Vec<Option<i64>>,
    at: i64,
    serial: u32,
}

/// The catalogue Longshot ships, read at its first use.
fn catalogue() -> ApiResult<&'static progress::Catalogue> {
    progress::CATALOGUE.as_ref().map_err(|e| {
        ApiError::new(ErrorClass::NotAvailable, format!("longshot/progress: its catalogue cannot be read: {e}"))
    })
}

/// `catalogue()`'s answer, made once.
static LINES: LazyLock<Result<Json, String>> = LazyLock::new(|| {
    let c = progress::CATALOGUE.as_ref().map_err(Clone::clone)?;
    let hex = |k: &u64| serde_json::Value::String(format!("{k:016x}"));
    let lines = c
        .items
        .iter()
        .map(|i| {
            serde_json::json!({
                "id": i.id, "kind": i.kind, "area": i.area, "place": i.place, "chapter": i.chapter,
                "reward": progress::REWARDS[i.reward].0,
                "placements": i.placements.iter().map(hex).collect::<Vec<_>>(),
                "needs": i.needs_text,
            })
        })
        .collect();
    Json::tree(serde_json::Value::Array(lines)).map_err(|e| e.message)
});

/// `details()`'s answer, made once: each line's test and effects, apart from `catalogue()` (their text, about 400 KB,
/// would be copied to every mod that reads the lines).
static DETAILS: LazyLock<Result<Json, String>> = LazyLock::new(|| {
    let c = progress::CATALOGUE.as_ref().map_err(Clone::clone)?;
    let details =
        c.items.iter().map(|i| serde_json::json!({ "id": i.id, "test": i.test_text, "effects": i.effects })).collect();
    Json::tree(serde_json::Value::Array(details)).map_err(|e| e.message)
});

/// `lists()`'s answer, made once: every list the catalogue keeps, in its order, each entry with the key of its name.
static LISTS: LazyLock<Result<Json, String>> = LazyLock::new(|| {
    use serde_json::{Value, json};
    let c = progress::CATALOGUE.as_ref().map_err(Clone::clone)?;
    let keyed = |keys: &mut dyn Iterator<Item = &str>, prefix: &str| -> Vec<Value> {
        keys.map(|k| json!({ "key": k, "textKey": format!("{prefix}.{k}") })).collect()
    };
    let mut kinds = keyed(&mut progress::KINDS.iter().map(|k| k.0), "kind");
    for (k, (key, _)) in kinds.iter_mut().zip(progress::KINDS) {
        k["rewardInName"] = progress::REWARD_IN_NAME.contains(key).into();
    }
    let answer = json!({
        "chapters": (0..c.chapters).map(|n| json!({ "key": n, "textKey": format!("chapter.{n}") })).collect::<Vec<_>>(),
        "places": keyed(&mut c.places.iter().map(String::as_str), "place"),
        "areas": keyed(&mut progress::AREA_ORDER.iter().copied(), "place"),
        "kinds": kinds,
        "rewards": keyed(&mut progress::REWARDS.iter().map(|r| r.0), "reward"),
        "stats": c.stat_names.iter().map(|n| json!({ "key": n })).collect::<Vec<_>>(),
        "needsWords": keyed(&mut progress::NEEDS_WORDS.iter().copied(), "needs"),
    });
    Json::tree(answer).map_err(|e| e.message)
});

fn state_of(s: progress::State) -> ProgressState {
    match s {
        progress::State::Done => ProgressState::Done,
        progress::State::Available => ProgressState::Available,
        progress::State::Locked => ProgressState::Locked,
    }
}

/// The catalogue's flags, as the game has them now (`None`: a flag it lacks, or its flags not made yet).
fn read_flags(hashes: &[u32]) -> Vec<Option<i64>> {
    hashes.iter().map(|&h| game_core::watch::flag_value(h).ok().flatten()).collect()
}

/// The catalogue's placements' done flags, in one pass over the game's Bool64bitKey list (`None` in it: a placement
/// the list does not hold). `None`: the list could not be read (no game data, a count past its bounds while the game
/// writes it): the read is dropped, not taken for "nothing done".
fn read_keys(keys: &[u64]) -> Option<Vec<Option<bool>>> {
    game_core::flags::GameData::current().and_then(|d| d.bool64_many(keys))
}

/// The save's values the catalogue reads, as a save file would hold them: a flag the game lacks left out (its test's
/// default), a placement set when the game says so.
fn save_of(c: &progress::Catalogue, flags: &[Option<i64>], keys: &[Option<bool>]) -> progress::Save {
    let values = c.hashes.iter().zip(flags).filter_map(|(&h, v)| v.map(|v| (h, v as u32))).collect();
    let keys = c.keys.iter().zip(keys).filter(|(_, d)| **d == Some(true)).map(|(&k, _)| k).collect();
    progress::Save { values, keys }
}

impl ProgressService {
    /// The states from these reads: worked out again only when a value differs from the last read; the lines whose
    /// state moved (all, with no `previous`, for the first read of a save) added to `out`.
    fn keep(
        &mut self,
        c: &progress::Catalogue,
        flags: Vec<Option<i64>>,
        keys: Vec<Option<bool>>,
        at: i64,
        serial: u32,
        out: &mut Vec<ProgressLineChange>,
    ) {
        if let Some(l) = &mut self.last
            && l.serial == serial
            && l.flags == flags
            && l.keys == keys
        {
            l.at = at;
            return;
        }
        let save = save_of(c, &flags, &keys);
        let states: Vec<progress::State> = c.items.iter().map(|i| i.state(&save)).collect();
        let before = self.last.as_ref().filter(|l| l.serial == serial).map(|l| &l.states);
        for (i, &now) in states.iter().enumerate() {
            let previous = before.map(|b| b[i]);
            if previous != Some(now) {
                out.push(ProgressLineChange {
                    id: c.items[i].id.clone(),
                    state: state_of(now),
                    previous: previous.map(state_of),
                });
            }
        }
        self.last = Some(Last { flags, keys, states, at, serial });
    }
}

impl Services {
    /// The save's serial, and whether a save is played: `None` on the title screen, `Some(false)` while an area or a
    /// save loads (its flags being written: no read, what was read kept), `Some(true)` else.
    fn progress_save(&self) -> (u32, Option<bool>) {
        let serial = self.storage.borrow().save_serial();
        match self.game_mode() {
            GameMode::Title => (serial, None),
            GameMode::Loading => (serial, Some(false)),
            _ => (serial, Some(true)),
        }
    }

    /// The frame's part of the reads, and `changed` fired: after the frame's other events (order 35).
    pub(crate) fn progress_step(&mut self, main: &MainThread, scripts: &mut dyn ScriptHost) {
        let listened = scripts.listened(EventId::ProgressChanged as u16);
        // (no mod listening and nothing under way: the frame's usual case reads nothing, the game's mode included; a
        // save's change is still seen, by its serial, at the next read)
        let p = self.progress.get_mut();
        if !listened && p.reading.is_none() && p.pending.is_empty() {
            return;
        }
        let (serial, mode) = self.progress_save();
        let p = self.progress.get_mut();
        if mode.is_none() || p.last.as_ref().is_some_and(|l| l.serial != serial) {
            p.last = None;
            p.reading = None;
            p.pending.clear();
        }
        if mode != Some(true) || (!listened && p.reading.is_none() && p.pending.is_empty()) {
            return;
        }
        let Ok(c) = catalogue() else { return };
        let now = host_sys::time::now_ns();
        let mut changes = std::mem::take(&mut p.pending);
        if p.reading.as_ref().is_some_and(|r| r.serial != serial || now - r.at > LOST_NS) {
            p.reading = None;
        }
        if p.reading.is_none() && listened && now - p.started >= EVERY_NS {
            p.started = now;
            p.reading = Some(Reading { flags: Vec::with_capacity(c.hashes.len()), at: now, serial });
        }
        if let Some(r) = &mut p.reading {
            if r.flags.len() < c.hashes.len() {
                let end = (r.flags.len() + PART).min(c.hashes.len());
                r.flags.extend(read_flags(&c.hashes[r.flags.len()..end]));
            } else if let Some(r) = p.reading.take()
                && let Some(keys) = read_keys(&c.keys)
            {
                p.keep(c, r.flags, keys, now, serial, &mut changes);
            }
        }
        if !changes.is_empty() && listened {
            let payload = ProgressChange { frame: self.frame_no(), lines: changes }.to_value();
            scripts.fire(main, self, EventId::ProgressChanged as u16, &payload, None);
        }
    }
}

impl ProgressApi for Services {
    fn catalogue(&self, _cx: &mut CallCx<'_>) -> ApiResult<Json> {
        LINES.as_ref().cloned().map_err(|e| {
            ApiError::new(ErrorClass::NotAvailable, format!("longshot/progress: its catalogue cannot be read: {e}"))
        })
    }

    fn lists(&self, _cx: &mut CallCx<'_>) -> ApiResult<Json> {
        LISTS.as_ref().cloned().map_err(|e| {
            ApiError::new(ErrorClass::NotAvailable, format!("longshot/progress: its catalogue cannot be read: {e}"))
        })
    }

    fn details(&self, _cx: &mut CallCx<'_>) -> ApiResult<Json> {
        DETAILS.as_ref().cloned().map_err(|e| {
            ApiError::new(ErrorClass::NotAvailable, format!("longshot/progress: its catalogue cannot be read: {e}"))
        })
    }

    fn text(&self, _cx: &mut CallCx<'_>, key: &str, options: &ProgressTextOptions) -> ApiResult<Option<String>> {
        let language = match &options.language {
            Some(l) => l.clone(),
            None => self.lang_now(),
        };
        Ok(progress::text(&language, key).map(str::to_owned))
    }

    fn states(&self, _cx: &mut CallCx<'_>) -> ApiResult<Json> {
        let c = catalogue()?;
        let (serial, mode) = self.progress_save();
        let now = host_sys::time::now_ns();
        let mut p = self.progress.borrow_mut();
        let Some(readable) = mode else { return Json::tree(serde_json::Value::Null) };
        let known = p.last.as_ref().is_some_and(|l| l.serial == serial);
        if !readable && !known {
            // (a load under way and nothing read before it)
            return Json::tree(serde_json::Value::Null);
        }
        // (a load under way: what was read before it)
        let fresh = !readable || p.last.as_ref().is_some_and(|l| l.serial == serial && now - l.at <= STALE_NS);
        if fresh {
            // (a read for the next call, one a second at most)
            if readable && p.reading.is_none() && now - p.started >= EVERY_NS {
                p.started = now;
                p.reading = Some(Reading { flags: Vec::with_capacity(c.hashes.len()), at: now, serial });
            }
        } else {
            match read_keys(&c.keys) {
                Some(keys) => {
                    let mut changes = if known { std::mem::take(&mut p.pending) } else { Vec::new() };
                    p.reading = None;
                    p.keep(c, read_flags(&c.hashes), keys, now, serial, &mut changes);
                    p.pending = changes;
                }
                // (the placements not readable now: the last read's states, or none yet)
                None if !known => return Json::tree(serde_json::Value::Null),
                None => {}
            }
        }
        let states = p.last.as_ref().map_or_else(Vec::new, |l| {
            l.states.iter().map(|s| serde_json::Value::String(s.key().to_owned())).collect()
        });
        Json::tree(serde_json::Value::Array(states))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_catalogue_reads_and_names_each_line() {
        let c = catalogue().expect("the catalogue");
        let Ok(lines) = LINES.as_ref() else { panic!("the lines") };
        let lines = lines.as_tree().and_then(serde_json::Value::as_array).expect("a list");
        assert_eq!(lines.len(), c.items.len());
        // every list in the crate's order, each entry with the key of its name, which the catalogue's texts have
        let Ok(answer) = LISTS.as_ref() else { panic!("the lists") };
        let answer = answer.as_tree().expect("a record");
        let places: Vec<&str> = c.places.iter().map(String::as_str).collect();
        let kinds: Vec<&str> = progress::KINDS.iter().map(|k| k.0).collect();
        let rewards: Vec<&str> = progress::REWARDS.iter().map(|r| r.0).collect();
        for (list, ours, prefix) in [
            ("kinds", &kinds[..], "kind"),
            ("rewards", &rewards[..], "reward"),
            ("areas", progress::AREA_ORDER, "place"),
            ("places", &places[..], "place"),
            ("needsWords", progress::NEEDS_WORDS, "needs"),
        ] {
            let told = answer[list].as_array().expect(list);
            assert_eq!(told.len(), ours.len(), "{list}");
            for (t, key) in told.iter().zip(ours) {
                let text_key = format!("{prefix}.{key}");
                assert_eq!((t["key"].as_str(), t["textKey"].as_str()), (Some(*key), Some(&*text_key)));
                assert!(progress::text("en", &text_key).is_some(), "{text_key}");
            }
        }
        assert_eq!(
            answer["kinds"][4],
            serde_json::json!({ "key": "chest", "textKey": "kind.chest", "rewardInName": false })
        );
        assert_eq!(answer["kinds"][5]["rewardInName"], true, "a Piece of Heart says what it gives");
        assert_eq!(answer["chapters"].as_array().map(Vec::len), Some(c.chapters));
        assert_eq!(answer["chapters"][1], serde_json::json!({ "key": 1, "textKey": "chapter.1" }));
        assert_eq!(answer["stats"][1], serde_json::json!({ "key": "PlayerStatus.MaxLife" }));
        // each line's test and effects apart, in the lines' order
        let Ok(details) = DETAILS.as_ref() else { panic!("the details") };
        let details = details.as_tree().and_then(serde_json::Value::as_array).expect("a list");
        assert_eq!(details.len(), lines.len());
        assert!(details.iter().zip(lines).all(|(d, l)| d["id"] == l["id"]));
        assert_eq!(details[0]["test"].as_str().map(|t| t.starts_with("enum ")), Some(true));
        assert!(details.iter().any(|l| l["effects"].as_str().is_some_and(|e| e.contains("set IsGet."))));
        assert!(lines[0].get("effects").is_none(), "not copied with every line");
        assert_eq!(lines[0]["id"], "story.kokiri_forest.link_wakes_up");
        let chest =
            lines.iter().find(|l| l["id"] == "chest.shadow_temple.invisible_floormaster_chest").expect("a chest");
        assert_eq!(chest["placements"], serde_json::json!(["f872a2d9f751b318"]), "its IsTreasureBoxOpen id, in hex");
        assert_eq!(chest["needs"][0][0][0], "bool IsGet.Item_Melody_ZeldaLullaby 0");
    }

    #[test]
    fn the_catalogue_hashes_a_flag_as_the_game_does() {
        for name in ["IsGet.Weapon_Sword_Master", "Step_Meet_DekuTree", "IsTreasureBoxOpen.9891111455604007674"] {
            assert_eq!(progress::hash(name.as_bytes()), game_core::flags::hash(name.as_bytes()), "{name}");
        }
    }

    #[test]
    fn a_read_keeps_its_states_and_tells_only_what_moved() {
        let c = Box::leak(Box::new(
            progress::Catalogue::read(
                "#chapter\t0\nchest.field.a\t0\tField\tField\tchest\titem\tbool A 0\tbool N 0\t\n\
                 chest.field.b\t0\tField\tField\tchest\titem\tkey 9\t\t\n",
            )
            .unwrap(),
        ));
        let (a, n) = (progress::hash(b"A"), progress::hash(b"N"));
        let at = |h: u32| c.hashes.iter().position(|&x| x == h).unwrap();
        let flags = |va: i64, vn: i64| {
            let mut f = vec![None; c.hashes.len()];
            f[at(a)] = Some(va);
            f[at(n)] = Some(vn);
            f
        };
        let mut p = ProgressService::default();
        let mut out = vec![];
        p.keep(c, flags(0, 0), vec![Some(false)], 1, 7, &mut out);
        let told = |o: &[ProgressLineChange]| -> Vec<(String, ProgressState, Option<ProgressState>)> {
            o.iter().map(|l| (l.id.clone(), l.state, l.previous)).collect()
        };
        assert_eq!(
            told(&out),
            [
                ("chest.field.a".into(), ProgressState::Locked, None),
                ("chest.field.b".into(), ProgressState::Available, None)
            ],
            "a save's first read tells every line"
        );
        out.clear();
        p.keep(c, flags(0, 0), vec![Some(false)], 2, 7, &mut out);
        assert!(out.is_empty(), "the same values: nothing");
        assert_eq!(p.last.as_ref().map(|l| l.at), Some(2), "read again: fresh");
        p.keep(c, flags(0, 1), vec![Some(true)], 3, 7, &mut out);
        assert_eq!(
            told(&out),
            [
                ("chest.field.a".into(), ProgressState::Available, Some(ProgressState::Locked)),
                ("chest.field.b".into(), ProgressState::Done, Some(ProgressState::Available))
            ]
        );
        out.clear();
        p.keep(c, flags(0, 1), vec![Some(true)], 4, 8, &mut out);
        assert_eq!(out.len(), 2, "another save (its serial): every line again");
        assert!(out.iter().all(|l| l.previous.is_none()));
    }
}
