//! `longshot/progress-host`: the Progress and Collectibles pages' data and edits, for the system mod that draws them
//! (`system/progress`, TypeScript). Data only: the mod draws everything. Its permission, `progress.host`, is a system
//! mod's alone (docs/dev/reference/progress.md).
//!
//! **The catalog** (what the pages list: [`progress::Catalog`]) is made from the player's own RomFS by
//! [`progress::extract`], once per game version and language: the first ask starts it on a thread of its own (about a
//! second: some 2,700 files read on [`READERS`] threads), which keeps it in the game folder's `cache/progress/`, keyed by
//! the GameDataList's and the text archive's names and sizes and the catalog's version; a later start reads it from
//! there. The fake game makes it at the call from the files a test serves, and keeps no cache.
//!
//! **Values** are read from the game's flags as `game.flags` reads them; a Bool64 (a placement's: a chest of the one
//! model with no switch, a Gold Skulltula, a piece of heart) from the save's sorted list, its entry's place kept. A
//! change made counts as made until the game has taken it (it takes a switch, a chapter's step and a count at its next
//! update), until a save is loaded, or for [`PENDING_NS`] at most.
//!
//! **Changes** go through the game's own setters (`game_core::flags`' queued ones), a Bool64 in place (the game has no
//! setter for that kind), the items a group gives through the Debug tools' action queue, as the Inventory pages give them.
//! A chest's or a collectible's row ticked gives what it holds, unticked takes it back ([`gifts_of`]): an item, an
//! amount (rupees, ammunition, a Gold Skulltula's token), a piece of heart, a dungeon's small key, map, compass or boss
//! key.

use std::cell::RefCell;
use std::collections::{BTreeMap, HashMap};
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex, PoisonError, mpsc};

use game_core::flags::{Bool64Cursor, FlagKind, GameData};
use progress::extract::Files;
use progress::{Catalog, Change, Collectible, Gift, Kind};
use serde_json::{Value as J, json};

use game_sites::MainThread;

use crate::bindings::{GameMode, Permission, ProgressHostApi, ProgressHostChanged};
use crate::call::CallCx;
use crate::error::{ApiError, ApiResult};
use crate::script::ScriptHost;
use crate::value::{Json, ToValue};

use super::Services;

/// A file's decoded bytes, at most (the largest a catalog reads, the GameDataList, is 1.4 MB; a text archive 3 MB).
const FILE_MAX: usize = 64 << 20;
/// The threads that read the RomFS's files at once.
const READERS: usize = 8;
/// How long a change made counts as made when the game has not taken it (ns).
const PENDING_NS: i64 = 30_000_000_000;

/// A catalog made, with its answer for the script.
struct Ready {
    catalog: Catalog,
    json: Json,
}

/// What making a catalog came to.
#[derive(Clone)]
enum Made {
    Ready(Arc<Ready>),
    Failed(Arc<str>),
}

/// The real game's catalog, by the key of the files it was made from.
static KEPT: Mutex<Option<(String, Made)>> = Mutex::new(None);
/// A thread is making one.
static READING: AtomicBool = AtomicBool::new(false);
/// The files of the game's language last found: the language, and what they are.
static SOURCE: Mutex<Option<(String, Option<Source>)>> = Mutex::new(None);
thread_local! {
    /// The fake game's catalog, by its key (the fake RomFS is the test thread's).
    static FAKE_KEPT: RefCell<Option<(String, Made)>> = const { RefCell::new(None) };
}

/// The files a catalog is made from.
#[derive(Clone)]
struct Source {
    /// `GameData/GameDataList.Product.<n>.byml.zs` and its size.
    list: (String, u64),
    /// The text archive of the game's language (`Mals/USen.Product.<n>.sarc.zs`) and its size; none: no words.
    archive: Option<(String, u64)>,
    /// The archive's code (`USen`), the cache file's name.
    code: String,
}

impl Source {
    /// What a cached catalog must have been made from.
    fn key(&self) -> String {
        let (archive, size) = self.archive.as_ref().map_or(("", 0), |(a, s)| (a.as_str(), *s));
        format!("progress catalog {} {} {} {archive} {size}", progress::catalog::VERSION, self.list.0, self.list.1)
    }
}

/// The last file of `dir` ending `tail` whose name begins `stem` (`"<stem>.Product.<n>..."`): the highest version.
fn last_of(dir: &str, stem: &str, tail: &str) -> Option<String> {
    host_sys::romfs::list(dir)?
        .into_iter()
        .filter(|e| {
            !e.is_dir
                && e.name.len() < 100
                && e.name.ends_with(tail)
                && e.name.strip_prefix(stem).is_some_and(|rest| rest.starts_with(".Product."))
        })
        .map(|e| e.name)
        .max()
        .map(|n| format!("{dir}/{n}"))
}

/// The files of the game's language now (`None`: the game has no list of flags).
fn source_now() -> Option<Source> {
    let lang = host_sys::info::game_language();
    let mut kept = SOURCE.lock().unwrap_or_else(PoisonError::into_inner);
    if !host_sys::FAKE
        && let Some((l, s)) = kept.as_ref()
        && *l == lang
    {
        return s.clone();
    }
    let list = last_of("GameData", "GameDataList", ".byml.zs");
    let s = list.and_then(|l| host_sys::romfs::stat(&l).map(|n| (l, n))).map(|list| {
        let code = content::read::archive_code(&lang).unwrap_or("USen");
        let archive = last_of("Mals", code, ".sarc.zs").and_then(|a| host_sys::romfs::stat(&a).map(|n| (a, n)));
        Source { list, archive, code: code.to_owned() }
    });
    *kept = Some((lang, s.clone()));
    s
}

/// The player's RomFS, as the extract reads it.
struct RomFiles;

impl Files for RomFiles {
    fn list(&self, dir: &str) -> Vec<(String, bool)> {
        host_sys::romfs::list(dir).unwrap_or_default().into_iter().map(|e| (e.name, e.is_dir)).collect()
    }

    fn read(&self, rel: &str) -> Option<Vec<u8>> {
        if rel.ends_with(".zs") {
            host_sys::romfs::read_zs(rel, FILE_MAX)
        } else {
            host_sys::romfs::read(rel, FILE_MAX)
        }
    }

    /// Read on [`READERS`] threads (the host's RomFS index serves any thread), given in their order.
    fn read_each(&self, rels: &[String], each: &mut dyn FnMut(usize, &[u8])) {
        let sequential = |each: &mut dyn FnMut(usize, &[u8])| {
            for (i, r) in rels.iter().enumerate() {
                if let Some(b) = self.read(r) {
                    each(i, &b);
                }
            }
        };
        if host_sys::FAKE || rels.len() < 2 {
            return sequential(each);
        }
        let next = AtomicUsize::new(0);
        let (tx, rx) = mpsc::sync_channel::<(usize, Option<Vec<u8>>)>(READERS * 4);
        let given = std::thread::scope(|s| {
            let mut readers = 0;
            for n in 0..READERS {
                let (tx, next) = (tx.clone(), &next);
                let spawned =
                    std::thread::Builder::new().name(format!("progress-read-{n}")).spawn_scoped(s, move || {
                        loop {
                            let i = next.fetch_add(1, Ordering::Relaxed);
                            let Some(r) = rels.get(i) else { break };
                            if tx.send((i, self.read(r))).is_err() {
                                break;
                            }
                        }
                    });
                readers += usize::from(spawned.is_ok());
            }
            drop(tx);
            if readers == 0 {
                return false;
            }
            // (each in its order: the ones read ahead held until those before them are in)
            let mut held: BTreeMap<usize, Option<Vec<u8>>> = BTreeMap::new();
            let mut want = 0;
            for (i, b) in rx {
                held.insert(i, b);
                while let Some(b) = held.remove(&want) {
                    if let Some(b) = b {
                        each(want, &b);
                    }
                    want += 1;
                }
            }
            true
        });
        if !given {
            sequential(each);
        }
    }
}

/// The cache file of a language's catalog.
fn cache_file(code: &str) -> Option<PathBuf> {
    let safe = code.chars().all(|c| c.is_ascii_alphanumeric()) && !code.is_empty();
    host_sys::paths::dir(host_sys::paths::Dir::Cache)
        .map(|d| d.join("progress").join(format!("catalog-{}.json", if safe { code } else { "none" })))
}

/// A cached catalog of `key`: its first line the key, the rest the catalog's JSON.
fn read_cache(file: &PathBuf, key: &str) -> Option<Catalog> {
    let text = std::fs::read_to_string(file).ok()?;
    let (first, rest) = text.split_once('\n')?;
    (first == key).then(|| Catalog::from_json(rest)).flatten()
}

fn write_cache(file: &PathBuf, key: &str, cat: &Catalog) {
    let tmp = file.with_extension("json.part");
    let written = file.parent().is_some_and(|d| std::fs::create_dir_all(d).is_ok())
        && std::fs::write(&tmp, format!("{key}\n{}", cat.to_json())).is_ok()
        && std::fs::rename(&tmp, file).is_ok();
    if !written {
        let _ = std::fs::remove_file(&tmp);
        host_sys::log::warn(&format!("progress: the catalog could not be kept in {}", file.display()));
    }
}

/// A flag's kind as one letter of the script's `flags.kind`.
fn kind_letter(k: Kind) -> char {
    match k {
        Kind::Bool => 'b',
        Kind::Int => 'i',
        Kind::Enum => 'e',
        Kind::Bool64 => 'B',
    }
}

/// The catalog as the script reads it, in one call within a callback's budget: the flags as columns (their names, their
/// kinds as one string, their homes), not an object each (3,000 objects cost the call some 12 ms); what sets each and
/// where else it is used left to [`ProgressHostApi::uses`]; a chest's gifts as whether it has any; the flags' keys (a
/// placement's 64-bit id is past a script's numbers) and what only the plans need left out; a prize's gifts as the
/// items it gives (an upgrade's sizes, smallest first), for its row's help.
fn script_json(cat: &Catalog) -> ApiResult<Json> {
    let mut v =
        serde_json::to_value(cat).map_err(|e| ApiError::host(format!("the catalog could not be written: {e}")))?;
    if let Some(o) = v.as_object_mut() {
        for k in ["version", "language", "depends", "stones"] {
            o.remove(k);
        }
        let names: Vec<&str> = cat.flags.iter().map(|f| f.name.as_str()).collect();
        let kinds: String = cat.flags.iter().map(|f| kind_letter(f.kind)).collect();
        let homes: Vec<i64> = cat.flags.iter().map(|f| f.home.map_or(-1, |h| h as i64)).collect();
        o.insert("flags".into(), json!({ "name": names, "kind": kinds, "home": homes }));
        if let Some(J::Array(chests)) = o.get_mut("chests") {
            for c in chests.iter_mut().filter_map(J::as_object_mut) {
                c.remove("key");
                if c.remove("gives").is_some() {
                    c.insert("gives".into(), J::Bool(true));
                }
            }
        }
        let prizes = cat
            .prizes
            .iter()
            .map(|p| {
                let mut items = Vec::new();
                let mut upgrade = false;
                for g in &p.gives {
                    match g {
                        Gift::Have { item } | Gift::Count { item, .. } => items.push(item.clone()),
                        Gift::Upgrade { items: sizes } => {
                            items.extend(sizes.iter().cloned());
                            upgrade = true;
                        }
                        Gift::Flag { .. } | Gift::HeartPiece => {}
                    }
                }
                let mut o = json!({ "flag": p.flag, "items": items });
                if upgrade {
                    o["upgrade"] = J::Bool(true);
                }
                o
            })
            .collect();
        o.insert("prizes".into(), J::Array(prizes));
    }
    Json::tree(v)
}

/// The most flags one `uses` call takes.
const USES_MAX: usize = 4096;

/// The catalog of `src`: the cache's when it has one of the same files, else made from the RomFS (and kept).
fn make(src: &Source) -> Made {
    let key = src.key();
    let file = if host_sys::FAKE { None } else { cache_file(&src.code) };
    let t0 = host_sys::time::now_ns();
    let cached = file.as_ref().and_then(|f| read_cache(f, &key));
    let catalog = match cached {
        Some(c) => c,
        None => {
            let archive = src.archive.as_ref().map(|(a, _)| a.as_str());
            match progress::extract::extract(&RomFiles, archive, game_core::travel::INVENTORY_ITEMS) {
                Ok((c, notes)) => {
                    for n in notes {
                        host_sys::log::info(&format!("progress: {n}"));
                    }
                    host_sys::log::info(&format!(
                        "progress: the catalog made from the game's files in {} ms",
                        (host_sys::time::now_ns() - t0) / 1_000_000
                    ));
                    if let Some(f) = &file {
                        write_cache(f, &key, &c);
                    }
                    c
                }
                Err(e) => {
                    host_sys::log::warn(&format!("progress: no catalog: {e}"));
                    return Made::Failed(Arc::from(format!("The game's files could not be read: {e}.")));
                }
            }
        }
    };
    match script_json(&catalog) {
        Ok(json) => Made::Ready(Arc::new(Ready { catalog, json })),
        Err(e) => Made::Failed(Arc::from(e.to_string())),
    }
}

/// What an ask finds.
enum Lookup {
    Ready(Arc<Ready>),
    Reading,
    Failed(Arc<str>),
}

/// The catalog now; with `start`, the first ask (or the first after the language changed) starts making it (without:
/// `Reading` only while it is being made, else `Failed` with no words).
fn lookup(start: bool) -> Lookup {
    let Some(src) = source_now() else {
        return Lookup::Failed(Arc::from("This game's files have no list of flags."));
    };
    let key = src.key();
    let as_lookup = |m: &Made| match m {
        Made::Ready(r) => Lookup::Ready(Arc::clone(r)),
        Made::Failed(w) => Lookup::Failed(Arc::clone(w)),
    };
    if host_sys::FAKE {
        return FAKE_KEPT.with(|kept| {
            let mut kept = kept.borrow_mut();
            if let Some((k, m)) = kept.as_ref()
                && *k == key
            {
                return as_lookup(m);
            }
            let m = make(&src);
            let l = as_lookup(&m);
            *kept = Some((key, m));
            l
        });
    }
    if let Some((k, m)) = KEPT.lock().unwrap_or_else(PoisonError::into_inner).as_ref()
        && *k == key
    {
        return as_lookup(m);
    }
    if !start {
        return if READING.load(Ordering::Acquire) { Lookup::Reading } else { Lookup::Failed(Arc::from("")) };
    }
    if READING.swap(true, Ordering::AcqRel) {
        return Lookup::Reading;
    }
    let spawned = std::thread::Builder::new().name("progress-catalog".into()).spawn(move || {
        let m = make(&src);
        *KEPT.lock().unwrap_or_else(PoisonError::into_inner) = Some((key, m));
        READING.store(false, Ordering::Release);
    });
    if spawned.is_err() {
        READING.store(false, Ordering::Release);
        return Lookup::Failed(Arc::from("The game could not start reading its files."));
    }
    Lookup::Reading
}

/// Frames between two looks of the step (four times a second at 60 fps).
const STEP_FRAMES: u32 = 15;

/// What the service keeps between calls: where each Bool64 was found, the changes not taken yet, and what `changed`
/// last told.
#[derive(Default)]
pub(crate) struct ProgressHostService {
    cursors: HashMap<usize, Bool64Cursor>,
    /// Each change made: its value and when (ns), until the game has taken it; and the game's data it was made in.
    pending: HashMap<usize, (i64, i64)>,
    data: Option<GameData>,
    /// The frames since the step last looked.
    frames: u32,
    /// The state and the values the holders were last told of (or read themselves).
    told: Option<(Told, Vec<Option<i64>>)>,
}

/// What `state()` says, as `changed` compares it.
#[derive(Debug, Clone, PartialEq, Eq)]
struct Told {
    ready: bool,
    reading: bool,
    failed: bool,
    play: bool,
    tools: bool,
}

impl ProgressHostService {
    /// The game's data now, the cursors and the changes of another save's dropped.
    fn data(&mut self) -> Option<GameData> {
        let d = GameData::current();
        if d != self.data {
            self.cursors.clear();
            self.pending.clear();
            self.data = d;
        }
        d
    }

    /// Each listed flag's value as read (an Enum's: its value's hash), the changes not taken yet over it.
    fn values(&mut self, cat: &Catalog, playing: bool) -> Vec<Option<i64>> {
        let data = self.data();
        let (Some(mgr), true) = (data, playing) else {
            self.pending.clear();
            return vec![None; cat.flags.len()];
        };
        let now = host_sys::time::now_ns();
        let mut out = Vec::with_capacity(cat.flags.len());
        for (i, f) in cat.flags.iter().enumerate() {
            #[allow(clippy::cast_possible_truncation, reason = "a hash's 32 bits: the catalog's keys of those kinds")]
            let h = f.key as u32;
            let read = match f.kind {
                Kind::Bool => mgr.bool(h).map(i64::from),
                Kind::Int => mgr.number(FlagKind::Int, h),
                Kind::Enum => mgr.number(FlagKind::Enum, h),
                Kind::Bool64 => mgr.bool64(f.key, self.cursors.entry(i).or_default()).map(i64::from),
            };
            let v = match self.pending.get(&i) {
                Some(&(v, at)) if read != Some(v) && now - at < PENDING_NS => Some(v),
                Some(_) => {
                    self.pending.remove(&i);
                    read
                }
                None => read,
            };
            out.push(v);
        }
        out
    }

    /// Flag `i` written to `raw` (an Enum's: its value's hash), `now` its value as [`values`](Self::values) gave it.
    fn write(&mut self, cat: &Catalog, i: usize, raw: i64, now: Option<i64>) -> bool {
        let (Some(mgr), Some(f)) = (self.data(), cat.flags.get(i)) else { return false };
        #[allow(clippy::cast_possible_truncation, reason = "a hash's 32 bits: the catalog's keys of those kinds")]
        let h = f.key as u32;
        // (a change queued and not taken yet is what the game will have: an add goes on from it)
        let now = self.pending.get(&i).map(|&(v, _)| v).or(now);
        let caller = &mut game_core::call::OwnThread;
        let made = match f.kind {
            Kind::Bool => mgr.set_bool_queued(caller, h, raw != 0).is_ok(),
            Kind::Enum => u32::try_from(raw).is_ok_and(|v| mgr.set_enum_queued(caller, h, v).is_ok()),
            // (the game's adder, from the value it will have taken by then)
            Kind::Int => now
                .and_then(|n| i32::try_from(raw - n).ok())
                .is_some_and(|d| d == 0 || mgr.add_int_queued(caller, h, d).is_ok()),
            Kind::Bool64 => mgr.set_bool64(f.key, raw != 0, self.cursors.entry(i).or_default()).is_ok(),
        };
        if made && f.kind != Kind::Bool64 {
            self.pending.insert(i, (raw, host_sys::time::now_ns()));
        }
        made
    }
}

/// One of the Inventory editor's items had or not, through the Debug tools' queue (as the Inventory pages give it):
/// whether a change was queued.
fn give_item(item: &str, have: bool) -> bool {
    // (a bottle is counted: one more, or one taken back)
    if item == game_core::travel::BOTTLE_ITEM {
        return count(item, if have { 1 } else { -1 });
    }
    let Some(i) = game_core::travel::INVENTORY_ITEMS.iter().position(|n| *n == item) else { return false };
    let had = game_core::travel::inventory().counts.get(i).copied().flatten().map(|c| c > 0);
    if had.is_none_or(|h| h == have) {
        return false;
    }
    let Ok(i) = i32::try_from(i) else { return false };
    let toggle = i32::try_from(game_core::debug::INVENTORY_TOGGLE).unwrap_or(200);
    game_core::debug::queue_action(game_core::debug::INVENTORY_ACTION + i * 256 + toggle);
    true
}

/// An amount of one of the Inventory editor's counted items added (taken when negative, never past none), through the
/// Debug tools' queue in steps the Inventory page's edits take (at most 63 each): whether a change was queued.
fn count(item: &str, delta: i32) -> bool {
    let Some(i) = game_core::travel::INVENTORY_ITEMS.iter().position(|n| *n == item) else { return false };
    let Some(had) = game_core::travel::inventory().counts.get(i).copied().flatten() else { return false };
    let mut d = delta.max(-had);
    let Ok(i) = i32::try_from(i) else { return false };
    let queued = d != 0;
    while d != 0 {
        let step = d.clamp(-63, 63);
        game_core::debug::queue_action(game_core::debug::INVENTORY_ACTION + i * 256 + 64 + step);
        d -= step;
    }
    queued
}

/// The next of an upgrade's `sizes` above the biggest Link has (`give`), or that biggest one taken back, through the
/// Debug tools' queue: whether a change was queued.
fn upgrade(sizes: &[String], give: bool) -> bool {
    let inv = game_core::travel::inventory();
    let held = |name: &str| {
        let i = game_core::travel::INVENTORY_ITEMS.iter().position(|n| *n == name);
        i.and_then(|i| inv.counts.get(i).copied().flatten()).is_some_and(|c| c > 0)
    };
    let top = sizes.iter().rposition(|s| held(s));
    let to = match (give, top) {
        (true, t) => t.map_or(0, |t| t + 1),
        (false, Some(t)) => t,
        (false, None) => return false,
    };
    sizes.get(to).is_some_and(|s| give_item(s, give))
}

/// What ticking flag `i`'s row gives (unticking takes it back): its chest's gifts, its prize's, a Gold Skulltula's
/// token, a piece of heart.
fn gifts_of(cat: &Catalog, i: usize) -> Vec<Gift> {
    if let Some(c) = cat.chests.iter().find(|c| c.flag == i) {
        return c.gives.clone();
    }
    if let Some(p) = cat.prizes.iter().find(|p| p.flag == i) {
        return p.gives.clone();
    }
    let placed = cat.areas.iter().flat_map(|a| &a.placed).find(|p| p.flag == i);
    match placed.map(|p| p.kind) {
        Some(Collectible::Skulltula) => vec![Gift::Count { item: "Item_Token_Gold".into(), n: 1 }],
        Some(Collectible::Heart) => vec![Gift::HeartPiece],
        None => Vec::new(),
    }
}

impl ProgressHostService {
    /// `gift` given (else taken back), `now` the flags' values as [`values`](Self::values) gave them; an item, an
    /// amount or a piece of heart only while the Debug tools are on (their queue makes it): whether a change was made.
    fn bestow(&mut self, cat: &Catalog, gift: &Gift, give: bool, now: &[Option<i64>], tools: bool) -> bool {
        match gift {
            Gift::Have { item } => tools && give_item(item, give),
            Gift::Count { item, n } => tools && count(item, if give { *n } else { -n }),
            Gift::Upgrade { items } => tools && upgrade(items, give),
            Gift::HeartPiece => {
                if tools {
                    game_core::debug::queue_action(game_core::debug::HEART_PIECE_ACTION + i32::from(!give));
                }
                tools
            }
            Gift::Flag { flag, n } => {
                let was = now.get(*flag).copied().flatten();
                let raw = match cat.flags.get(*flag).map(|f| f.kind) {
                    Some(Kind::Int) => (was.unwrap_or(0) + if give { *n } else { -n }).max(0),
                    Some(_) => i64::from(give),
                    None => return false,
                };
                was != Some(raw) && self.write(cat, *flag, raw, was)
            }
        }
    }
}

impl Services {
    /// A save is played: a change can be made.
    fn progress_playing(&self) -> bool {
        matches!(self.game_mode(), GameMode::Play | GameMode::Paused)
    }

    /// The acquire phase's look (frame.rs): while a holder of `progress.host` runs, the Insert menu is open and the
    /// Debug tools are on, four times a second: the catalog started (its first look), the state and the values read,
    /// and `changed` fired when either moved since the holders were last told or read them. Nothing otherwise.
    pub(crate) fn progress_host_step(&mut self, main: &MainThread, scripts: &mut dyn ScriptHost) {
        if !game_core::debug::tools_on() || !host_sys::settings_link::menu_open() {
            return;
        }
        {
            let st = self.progress_host.get_mut();
            st.frames += 1;
            if st.frames < STEP_FRAMES && st.told.is_some() {
                return;
            }
            st.frames = 0;
        }
        if !self.held_by_any_p(Permission::ProgressHost) {
            return;
        }
        let play = self.progress_playing();
        let found = lookup(true);
        let told = told_of(&found, play);
        let st = self.progress_host.get_mut();
        let values = match &found {
            Lookup::Ready(r) => st.values(&r.catalog, play),
            _ => Vec::new(),
        };
        if st.told.as_ref().is_some_and(|(t, v)| *t == told && *v == values) {
            return;
        }
        st.told = Some((told.clone(), values));
        if let Some(n) = super::event_number("progressHost.changed") {
            scripts.fire(main, self, n, &ProgressHostChanged { ready: told.ready, play }.to_value(), None);
        }
    }

    /// The catalog, or an `ArgumentError` naming `op` while there is none.
    fn progress_ready(op: &str) -> ApiResult<Arc<Ready>> {
        match lookup(true) {
            Lookup::Ready(r) => Ok(r),
            _ => Err(ApiError::argument(format!("progressHost.{op}: the catalog is not ready (state().ready)"))),
        }
    }
}

/// What `state()` says of a lookup.
fn told_of(found: &Lookup, play: bool) -> Told {
    let (ready, reading, failed) = match found {
        Lookup::Ready(_) => (true, false, false),
        Lookup::Reading => (false, true, false),
        Lookup::Failed(w) => (false, false, !w.is_empty()),
    };
    Told { ready, reading, failed, play, tools: game_core::debug::tools_on() }
}

impl ProgressHostApi for Services {
    fn state(&self, _cx: &mut CallCx<'_>) -> ApiResult<Json> {
        let found = lookup(false);
        let t = told_of(&found, self.progress_playing());
        let why = match &found {
            Lookup::Failed(w) if !w.is_empty() => Some(w.to_string()),
            _ => None,
        };
        Json::from_value(&json!({
            "ready": t.ready,
            "reading": t.reading,
            "why": why,
            "play": t.play,
            "tools": t.tools,
        }))
    }

    fn catalog(&self, _cx: &mut CallCx<'_>) -> ApiResult<Json> {
        Ok(match lookup(true) {
            Lookup::Ready(r) => r.json.clone(),
            _ => Json::null(),
        })
    }

    fn values(&self, _cx: &mut CallCx<'_>) -> ApiResult<Json> {
        let Lookup::Ready(r) = lookup(true) else { return Ok(Json::null()) };
        let cat = &r.catalog;
        let play = self.progress_playing();
        let raw = {
            let mut st = self.progress_host.borrow_mut();
            let raw = st.values(cat, play);
            // (what the holder read is what the step compares with: a change it made is not told back to it)
            st.told = Some((told_of(&Lookup::Ready(Arc::clone(&r)), play), raw.clone()));
            raw
        };
        let get = |i: usize| raw.get(i).copied().flatten();
        let flags: Vec<J> = cat
            .flags
            .iter()
            .enumerate()
            .map(|(i, f)| match (get(i), f.chapter) {
                (None, _) => J::Null,
                (Some(v), Some(c)) => cat.step_of(c, v).map_or(J::Null, |s| json!(s)),
                (Some(v), None) => json!(v),
            })
            .collect();
        let groups: Vec<i64> = (0..cat.groups.len())
            .map(|g| progress::plan::state(cat, g, &get).map_or(-1, |s| i64::from(s.number())))
            .collect();
        Json::tree(json!({ "flags": flags, "groups": groups }))
    }

    fn uses(&self, _cx: &mut CallCx<'_>, flags: &Json) -> ApiResult<Json> {
        let r = Self::progress_ready("uses")?;
        let cat = &r.catalog;
        let list = match flags.to_value()? {
            J::Array(a) if a.len() <= USES_MAX => a,
            J::Array(a) => {
                return Err(ApiError::argument(format!("progressHost.uses: {} flags, at most {USES_MAX}", a.len())));
            }
            _ => return Err(ApiError::argument("progressHost.uses: a list of flags")),
        };
        let out = list
            .iter()
            .map(|v| {
                let f = v.as_u64().and_then(|i| cat.flags.get(usize::try_from(i).ok()?)).ok_or_else(|| {
                    ApiError::argument(format!(
                        "progressHost.uses: no flag {v} (the catalog lists {})",
                        cat.flags.len()
                    ))
                })?;
                Ok(json!({ "by": f.by, "also": f.also }))
            })
            .collect::<ApiResult<Vec<J>>>()?;
        Json::tree(J::Array(out))
    }

    fn set(&self, _cx: &mut CallCx<'_>, flag: i64, value: i64) -> ApiResult<bool> {
        let r = Self::progress_ready("set")?;
        let cat = &r.catalog;
        let i = usize::try_from(flag).ok().filter(|&i| i < cat.flags.len()).ok_or_else(|| {
            ApiError::argument(format!("progressHost.set: no flag {flag} (the catalog lists {})", cat.flags.len()))
        })?;
        let f = &cat.flags[i];
        let raw = match (f.kind, f.chapter) {
            (_, Some(c)) => {
                let steps = &cat.chapters[c].steps;
                let s = usize::try_from(value).ok().and_then(|s| steps.get(s)).ok_or_else(|| {
                    ApiError::argument(format!(
                        "progressHost.set: chapter {c} has no step {value} ({} steps)",
                        steps.len()
                    ))
                })?;
                i64::from(s.hash)
            }
            (Kind::Bool | Kind::Bool64, None) if (0..=1).contains(&value) => value,
            (Kind::Int, None) if i32::try_from(value).is_ok() => value,
            _ => {
                return Err(ApiError::argument(format!(
                    "progressHost.set: {value} is no value of flag {flag} (a switch's 0 or 1, a count of 32 bits)"
                )));
            }
        };
        if !self.progress_playing() {
            return Ok(false);
        }
        let mut svc = self.progress_host.borrow_mut();
        let values = svc.values(cat, true);
        let now = values.get(i).copied().flatten();
        if now == Some(raw) {
            return Ok(true);
        }
        if !svc.write(cat, i, raw, now) {
            return Ok(false);
        }
        // (a chest's or a collectible's row: what it holds given, or taken back)
        let gifts = if matches!(f.kind, Kind::Bool | Kind::Bool64) { gifts_of(cat, i) } else { Vec::new() };
        if !gifts.is_empty() {
            let tools = game_core::debug::tools_on();
            let made = gifts.iter().filter(|g| svc.bestow(cat, g, raw != 0, &values, tools)).count();
            host_sys::log::info(&format!(
                "progress: {} {}: {made} of {} gifts {}",
                if f.name.is_empty() { "a placement" } else { &f.name },
                if raw != 0 { "ticked" } else { "unticked" },
                gifts.len(),
                if raw != 0 { "given" } else { "taken back" },
            ));
        }
        Ok(true)
    }

    fn group(&self, _cx: &mut CallCx<'_>, group: i64, done: bool) -> ApiResult<i64> {
        let r = Self::progress_ready("group")?;
        let cat = &r.catalog;
        let g = usize::try_from(group).ok().filter(|&g| g < cat.groups.len()).ok_or_else(|| {
            ApiError::argument(format!("progressHost.group: no group {group} (the catalog lists {})", cat.groups.len()))
        })?;
        if !self.progress_playing() {
            return Ok(-1);
        }
        let mut svc = self.progress_host.borrow_mut();
        let now = svc.values(cat, true);
        let get = |i: usize| now.get(i).copied().flatten();
        let changes = progress::plan::plan(cat, g, done, &get);
        let tools = game_core::debug::tools_on();
        let mut made = 0;
        for c in changes {
            let ok = match c {
                Change::Flag { flag, value } => svc.write(cat, flag, value, get(flag)),
                Change::Item { item, have } => tools && give_item(&item, have),
            };
            made += i64::from(ok);
        }
        host_sys::log::info(&format!(
            "progress: {} {}: {made} changes",
            cat.groups[g].key,
            if done { "done" } else { "not done" }
        ));
        Ok(made)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use progress::{Chest, Flag};

    fn catalog() -> Catalog {
        Catalog {
            version: progress::catalog::VERSION,
            flags: vec![
                Flag {
                    key: 0xdead_beef,
                    kind: Kind::Bool,
                    name: "IsTreasureBoxOpen.7".into(),
                    home: Some(0),
                    by: "ActorLogicTreasureBox".into(),
                    also: vec![1],
                    ..Flag::default()
                },
                Flag { key: 0x1234_5678_9abc_def0, kind: Kind::Bool64, ..Flag::default() },
            ],
            places: vec!["A_Level_Room_1".into(), "Dm_A_0010".into()],
            chests: vec![Chest {
                flag: 0,
                item: "Item_Range_Bow".into(),
                area: "A".into(),
                key: Some("Weapon_Range_Bow".into()),
                matters: true,
                gives: vec![Gift::Have { item: "Weapon_Range_Bow".into() }],
            }],
            ..Catalog::default()
        }
    }

    #[test]
    fn the_script_gets_no_keys_past_its_numbers() {
        let j = script_json(&catalog()).expect("written");
        let t = j.as_tree().expect("a tree");
        assert_eq!(t["flags"], json!({ "name": ["IsTreasureBoxOpen.7", ""], "kind": "bB", "home": [0, -1] }), "{t}");
        assert!(t["chests"][0].get("key").is_none());
        assert_eq!(t["chests"][0]["item"], "Item_Range_Bow");
        assert_eq!(t["chests"][0]["gives"], true, "whether it gives, not what");
        for gone in ["version", "language", "depends", "stones"] {
            assert!(t.get(gone).is_none(), "{gone}");
        }
        assert_eq!(t["prizes"], json!([]), "none: an empty list");
    }

    #[test]
    fn a_prize_is_given_to_the_script_as_the_items_it_gives() {
        let mut cat = catalog();
        cat.prizes = vec![
            progress::Prize { flag: 0, gives: vec![Gift::Have { item: "Item_Scale_Silver".into() }] },
            progress::Prize { flag: 1, gives: vec![Gift::Upgrade { items: vec!["Q_1".into(), "Q_2".into()] }] },
        ];
        let j = script_json(&cat).expect("written");
        let t = j.as_tree().expect("a tree");
        assert_eq!(
            t["prizes"],
            json!([{ "flag": 0, "items": ["Item_Scale_Silver"] }, { "flag": 1, "items": ["Q_1", "Q_2"], "upgrade": true }])
        );
        assert_eq!(gifts_of(&cat, 1), cat.prizes[1].gives, "ticked, its row gives its prize");
    }

    #[test]
    fn a_chest_that_gives_nothing_says_so_by_leaving_gives_out() {
        let mut cat = catalog();
        cat.chests[0].gives.clear();
        let j = script_json(&cat).expect("written");
        assert!(j.as_tree().expect("a tree")["chests"][0].get("gives").is_none());
    }

    #[test]
    fn a_cached_catalog_is_read_back_only_for_its_own_files() {
        let dir = std::env::temp_dir().join(format!("progress-cache-{}", std::process::id()));
        let file = dir.join("progress").join("catalog-USen.json");
        let key = "progress catalog 1 GameData/GameDataList.Product.100.byml.zs 10 Mals/USen.Product.100.sarc.zs 20";
        write_cache(&file, key, &catalog());
        assert_eq!(read_cache(&file, key), Some(catalog()));
        assert_eq!(read_cache(&file, &key.replace(" 20", " 21")), None, "another archive: made again");
        assert!(!file.with_extension("json.part").exists(), "no part left");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn a_source_key_names_its_files_and_the_version() {
        let s = Source { list: ("GameData/L.byml.zs".into(), 5), archive: None, code: "USen".into() };
        assert_eq!(s.key(), format!("progress catalog {} GameData/L.byml.zs 5  0", progress::catalog::VERSION));
    }
}
