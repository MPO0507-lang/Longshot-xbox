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
//! **Changes** are edits (`game_core::edits`): a row's flag, or a whole part's flags, with what each switch stands for
//! (`progress::plan::gifts_of`: an item, an amount, a Gold Skulltula's token, a piece of heart, a dungeon's small key,
//! map, compass or boss key) given as it is set and taken back as it is cleared, all made together at Link's next update
//! through the game's own setters (a Bool64 in place: the game has no setter for that kind), on the inventory as it is
//! then, or none of it; what came of each is read back at the next look, a refused one's values no longer shown as
//! made (`values().refused` says why).

use std::cell::RefCell;
use std::collections::{BTreeMap, HashMap};
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::{Arc, Condvar, Mutex, PoisonError, mpsc};

use game_core::edits::{self, Outcome, Write};
use game_core::flags::{FlagKind, GameData};
use progress::extract::Files;
use progress::{Catalog, Change, Gift, Kind};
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
/// The files read past the one given next, at most (each held until those before it are given).
const AHEAD: usize = READERS * 4;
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
    /// Every other file the extract reads, by path and size, and the Inventory editor's items, as one number.
    files: u64,
}

impl Source {
    /// What a cached catalog must have been made from.
    fn key(&self) -> String {
        let (archive, size) = self.archive.as_ref().map_or(("", 0), |(a, s)| (a.as_str(), *s));
        format!(
            "progress catalog {} {} {} {archive} {size} {:016x}",
            progress::catalog::VERSION,
            self.list.0,
            self.list.1,
            self.files
        )
    }
}

/// FNV-1a over `bytes`, onto `h`.
fn fnv(h: &mut u64, bytes: &[u8]) {
    for &b in bytes {
        *h = (*h ^ u64::from(b)).wrapping_mul(0x0100_0000_01b3);
    }
}

/// The paths and sizes of the files under the extract's folders (`READ_DIRS`), and the Inventory editor's items, as one
/// number: a game update or a mod that changes any of them, or a Longshot that gives other items, makes the catalog
/// again. (The host's index lists them: no file is read.)
fn files_now() -> u64 {
    fn walk(dir: &str, depth: u32, h: &mut u64) {
        let Some(mut list) = host_sys::romfs::list(dir) else { return };
        list.sort_by(|a, b| a.name.cmp(&b.name));
        for e in list {
            let path = format!("{dir}/{}", e.name);
            if !e.is_dir {
                fnv(h, path.as_bytes());
                fnv(h, &e.size.to_le_bytes());
            } else if depth > 0 {
                walk(&path, depth - 1, h);
            }
        }
    }
    let mut h = 0xcbf2_9ce4_8422_2325;
    for (dir, depth) in progress::extract::READ_DIRS {
        walk(dir, depth, &mut h);
    }
    for item in game_core::travel::INVENTORY_ITEMS {
        fnv(&mut h, item.as_bytes());
        fnv(&mut h, &[0]);
    }
    h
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
        Source { list, archive, code: code.to_owned(), files: files_now() }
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

    /// Read on [`READERS`] threads (the host's RomFS index serves any thread), given in their order: [`read_in_order`].
    fn read_each(&self, rels: &[String], each: &mut dyn FnMut(usize, &[u8])) {
        read_in_order(rels, &|r: &str| self.read(r), !host_sys::FAKE, each);
    }
}

/// Each of `rels` read by `read` (on [`READERS`] threads when `threaded`) and given to `each` in their order. A reader
/// waits rather than read more than [`AHEAD`] files past the one given next, so a slow file holds at most that many read
/// ahead (the game's maps are up to a few MB each).
fn read_in_order(
    rels: &[String],
    read: &(dyn Fn(&str) -> Option<Vec<u8>> + Sync),
    threaded: bool,
    each: &mut dyn FnMut(usize, &[u8]),
) {
    let sequential = |each: &mut dyn FnMut(usize, &[u8])| {
        for (i, r) in rels.iter().enumerate() {
            if let Some(b) = read(r) {
                each(i, &b);
            }
        }
    };
    if !threaded || rels.len() < 2 {
        return sequential(each);
    }
    let next = AtomicUsize::new(0);
    // (the index given next, and its signal: a reader of one too far ahead waits on it)
    let given_to = (Mutex::new(0usize), Condvar::new());
    let wait_turn = |i: usize| {
        let (m, cv) = &given_to;
        let mut g = m.lock().unwrap_or_else(PoisonError::into_inner);
        while i >= g.saturating_add(AHEAD) {
            g = cv.wait(g).unwrap_or_else(PoisonError::into_inner);
        }
    };
    let (tx, rx) = mpsc::sync_channel::<(usize, Option<Vec<u8>>)>(AHEAD);
    let given = std::thread::scope(|s| {
        let mut readers = 0;
        for n in 0..READERS {
            let (tx, next, wait_turn) = (tx.clone(), &next, &wait_turn);
            let spawned = std::thread::Builder::new().name(format!("progress-read-{n}")).spawn_scoped(s, move || {
                loop {
                    let i = next.fetch_add(1, Ordering::Relaxed);
                    let Some(r) = rels.get(i) else { break };
                    wait_turn(i);
                    if tx.send((i, read(r))).is_err() {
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
        // (each in its order: the ones read ahead held until those before them are in; on the way out, a panic in
        // `each` included, every reader let go)
        struct Release<'a>(&'a (Mutex<usize>, Condvar));
        impl Drop for Release<'_> {
            fn drop(&mut self) {
                *self.0.0.lock().unwrap_or_else(PoisonError::into_inner) = usize::MAX;
                self.0.1.notify_all();
            }
        }
        let _release = Release(&given_to);
        let mut held: BTreeMap<usize, Option<Vec<u8>>> = BTreeMap::new();
        let mut want = 0;
        for (i, b) in rx {
            held.insert(i, b);
            let was = want;
            while let Some(b) = held.remove(&want) {
                if let Some(b) = b {
                    each(want, &b);
                }
                want += 1;
            }
            if want != was {
                *given_to.0.lock().unwrap_or_else(PoisonError::into_inner) = want;
                given_to.1.notify_all();
            }
        }
        true
    });
    if !given {
        sequential(each);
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

/// `cat` kept in `file` under `key`: written to a part of its own first (this process's and this write's: two games, or
/// two threads, never write one part), then renamed over the file whole.
fn write_cache(file: &PathBuf, key: &str, cat: &Catalog) {
    static WRITES: AtomicUsize = AtomicUsize::new(0);
    let n = WRITES.fetch_add(1, Ordering::Relaxed);
    let tmp = file.with_extension(format!("json.{}-{n}.part", std::process::id()));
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
                        Gift::Flag { .. } | Gift::HeartPiece | Gift::Dungeon { .. } => {}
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

/// What the service keeps between calls: the changes not taken yet and the edits they are in, what `changed` last told,
/// and the pages that watch.
#[derive(Default)]
pub(crate) struct ProgressHostService {
    /// Each change asked: its value, when (ns) and its edit (`game_core::edits`), until the game has taken it (or
    /// refused it).
    pending: HashMap<usize, (i64, i64, u64)>,
    /// The game's data the changes were asked of.
    data: Option<GameData>,
    /// Each edit not made yet: the flags it writes.
    edits: HashMap<u64, Vec<usize>>,
    /// Why the last edit asked was not made, until the next is asked.
    refused: Option<String>,
    /// The pages shown (`watch`).
    watching: u32,
    /// The frames since the step last looked.
    frames: u32,
    /// The state, the values, and the edits waiting and refused the holders were last told of (or read themselves).
    told: Option<(Told, Vec<Option<i64>>, EditsTold)>,
}

/// The edits waiting, and why the last one was refused, as `changed` compares them.
type EditsTold = (usize, Option<String>);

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
    /// The game's data now; the changes and edits of another save's dropped.
    fn data(&mut self) -> Option<GameData> {
        let d = GameData::current();
        if d != self.data {
            self.pending.clear();
            self.edits.clear();
            self.refused = None;
            self.data = d;
        }
        d
    }

    /// What came of the edits made or refused since the last look: a refused one's changes no longer shown as made.
    fn absorb(&mut self) {
        for (id, outcome) in edits::take_outcomes() {
            let Some(flags) = self.edits.remove(&id) else { continue };
            match outcome {
                Outcome::Refused(why) => {
                    for f in flags {
                        if self.pending.get(&f).is_some_and(|p| p.2 == id) {
                            self.pending.remove(&f);
                        }
                    }
                    self.refused = Some(why);
                }
                Outcome::Applied { missed } if missed > 0 => {
                    host_sys::log::info(&format!(
                        "progress: edit {id} made, {missed} of its gifts not taken by the game"
                    ));
                }
                Outcome::Applied { .. } => {}
            }
        }
    }

    /// The edits waiting and the last refusal, as the holders are told them.
    fn edits_told(&self) -> EditsTold {
        (edits::waiting(), self.refused.clone())
    }

    /// Each listed flag's value as read (an Enum's: its value's hash), the changes not taken yet over it. The Bool64
    /// list is read once for all of them.
    fn values(&mut self, cat: &Catalog, playing: bool) -> Vec<Option<i64>> {
        let data = self.data();
        self.absorb();
        let (Some(mgr), true) = (data, playing) else {
            self.pending.clear();
            return vec![None; cat.flags.len()];
        };
        let table = if cat.flags.iter().any(|f| f.kind == Kind::Bool64) { mgr.bool64_all() } else { None };
        let now = host_sys::time::now_ns();
        let mut out = Vec::with_capacity(cat.flags.len());
        for (i, f) in cat.flags.iter().enumerate() {
            #[allow(clippy::cast_possible_truncation, reason = "a hash's 32 bits: the catalog's keys of those kinds")]
            let h = f.key as u32;
            let read = match f.kind {
                Kind::Bool => mgr.bool(h).map(i64::from),
                Kind::Int => mgr.number(FlagKind::Int, h),
                Kind::Enum => mgr.number(FlagKind::Enum, h),
                Kind::Bool64 => table.as_ref().and_then(|t| t.get(&f.key)).map(|&v| i64::from(v)),
            };
            let v = match self.pending.get(&i) {
                Some(&(v, at, _)) if read != Some(v) && now - at < PENDING_NS => Some(v),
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

    /// An edit asked: `flags` to their values (an Enum's: its value's hash) and `gifts` given (or taken back), made
    /// together at Link's next update ([`game_core::edits`]); the flags shown as asked until then. Whether it was asked.
    fn ask(&mut self, cat: &Catalog, flags: &[(usize, i64)], gifts: &[(Gift, bool)]) -> bool {
        let Some(data) = self.data() else { return false };
        let mut writes = Vec::with_capacity(flags.len());
        for &(i, raw) in flags {
            let Some(w) = write_of(cat, i, raw) else { return false };
            writes.push(w);
        }
        let mut given = Vec::with_capacity(gifts.len());
        for (g, give) in gifts {
            match edit_gift(cat, g, *give) {
                Some(Edited::Gift(e)) => given.push(e),
                Some(Edited::Write(w)) => writes.push(w),
                None => {}
            }
        }
        let Some(id) = edits::queue(data, writes, given) else { return false };
        let at = host_sys::time::now_ns();
        for &(i, raw) in flags {
            self.pending.insert(i, (raw, at, id));
        }
        self.edits.insert(id, flags.iter().map(|&(i, _)| i).collect());
        self.refused = None;
        true
    }
}

/// Flag `i`'s write to `raw` (an Enum's: its value's hash), `None` when it is no value of its kind.
fn write_of(cat: &Catalog, i: usize, raw: i64) -> Option<Write> {
    let f = cat.flags.get(i)?;
    #[allow(clippy::cast_possible_truncation, reason = "a hash's 32 bits: the catalog's keys of those kinds")]
    let hash = f.key as u32;
    Some(match f.kind {
        Kind::Bool => Write::Bool { hash, on: raw != 0 },
        Kind::Enum => Write::Enum { hash, value: u32::try_from(raw).ok()? },
        Kind::Int => Write::IntTo { hash, value: i32::try_from(raw).ok()? },
        Kind::Bool64 => Write::Bool64 { key: f.key, on: raw != 0 },
    })
}

/// A catalog's gift as an edit makes it: a gift, or (a flag's) a write.
#[derive(Debug, PartialEq, Eq)]
enum Edited {
    Gift(edits::Gift),
    Write(Write),
}

/// Gift `g` given (else taken back), as an edit makes it: a bottle counted (one more, or one taken back), an amount or
/// an upgrade's step signed, a flag's added to or set. `None` for a flag no gift can change.
fn edit_gift(cat: &Catalog, g: &Gift, give: bool) -> Option<Edited> {
    let sign = if give { 1 } else { -1 };
    Some(Edited::Gift(match g {
        Gift::Have { item } if item == progress::plan::BOTTLE => edits::Gift::Count { item: item.clone(), delta: sign },
        Gift::Have { item } => edits::Gift::Have { item: item.clone(), have: give },
        Gift::Count { item, n } => edits::Gift::Count { item: item.clone(), delta: sign * n },
        Gift::Upgrade { items } => edits::Gift::Upgrade { sizes: items.clone(), steps: sign },
        Gift::HeartPiece => edits::Gift::HeartPieces(sign),
        Gift::Dungeon { item } => edits::Gift::Dungeon { item: item.clone(), delta: sign },
        Gift::Flag { flag, n } => {
            let f = cat.flags.get(*flag)?;
            #[allow(clippy::cast_possible_truncation, reason = "a hash's 32 bits: the catalog's keys of those kinds")]
            let hash = f.key as u32;
            return Some(Edited::Write(match f.kind {
                Kind::Int => Write::IntAdd { hash, delta: i32::try_from(*n).ok()?.saturating_mul(sign) },
                Kind::Bool => Write::Bool { hash, on: give },
                Kind::Bool64 => Write::Bool64 { key: f.key, on: give },
                Kind::Enum => return None,
            }));
        }
    }))
}

impl Services {
    /// A save is played: a change can be made.
    fn progress_playing(&self) -> bool {
        matches!(self.game_mode(), GameMode::Play | GameMode::Paused)
    }

    /// The acquire phase's look (frame.rs): while a holder of `progress.host` runs, one of its pages watches
    /// (`watch`) and the Insert menu is open, every [`STEP_FRAMES`] frames with the Debug tools on (and once as they
    /// are turned off, to tell it): the catalog started (its first look), the state, the values and the edits read,
    /// and `changed` fired when any moved since the holders were last told or read them. Nothing otherwise.
    pub(crate) fn progress_host_step(&mut self, main: &MainThread, scripts: &mut dyn ScriptHost) {
        if !host_sys::settings_link::menu_open() {
            return;
        }
        let tools = game_core::debug::tools_on();
        {
            let st = self.progress_host.get_mut();
            // (the tools off: looked at only until the holders were told so)
            if st.watching == 0 || (!tools && st.told.as_ref().is_some_and(|(t, _, _)| !t.tools)) {
                return;
            }
            st.frames += 1;
            if st.frames < STEP_FRAMES && st.told.is_some() {
                return;
            }
            st.frames = 0;
        }
        if !self.held_by_any_p(Permission::ProgressHost) {
            self.progress_host.get_mut().watching = 0;
            return;
        }
        let play = self.progress_playing();
        // (the catalog started only while the tools are on: a player who never turns them on never pays for it)
        let found = lookup(tools);
        let told = told_of(&found, play);
        let st = self.progress_host.get_mut();
        let values = match &found {
            Lookup::Ready(r) => st.values(&r.catalog, play),
            _ => Vec::new(),
        };
        let edits_told = st.edits_told();
        if st.told.as_ref().is_some_and(|(t, v, e)| *t == told && *v == values && *e == edits_told) {
            return;
        }
        st.told = Some((told.clone(), values, edits_told));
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
        let (raw, (waiting, refused)) = {
            let mut st = self.progress_host.borrow_mut();
            let raw = st.values(cat, play);
            let e = st.edits_told();
            // (what the holder read is what the step compares with: a change it made is not told back to it)
            st.told = Some((told_of(&Lookup::Ready(Arc::clone(&r)), play), raw.clone(), e.clone()));
            (raw, e)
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
        Json::tree(json!({ "flags": flags, "groups": groups, "waiting": waiting, "refused": refused }))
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
        if !self.progress_playing() || !game_core::debug::tools_on() {
            return Ok(false);
        }
        let mut svc = self.progress_host.borrow_mut();
        let values = svc.values(cat, true);
        let now = values.get(i).copied().flatten();
        if now == Some(raw) {
            return Ok(true);
        }
        // (a switch that stands for something gives it as it is set and takes it back as it is cleared, with the switch
        //  in one edit: as a whole part's plan does)
        let turns = now.is_none_or(|n| (n != 0) != (raw != 0));
        let gifts: Vec<(Gift, bool)> = if turns {
            progress::plan::gifts_of(cat, i).into_iter().map(|g| (g, raw != 0)).collect()
        } else {
            Vec::new()
        };
        let asked = svc.ask(cat, &[(i, raw)], &gifts);
        host_sys::log::info(&format!(
            "progress: {} to {value}{}: {}",
            if f.name.is_empty() { "a placement" } else { &f.name },
            if gifts.is_empty() { String::new() } else { format!(" with {} gifts", gifts.len()) },
            if asked { "asked" } else { "not asked (too many waiting)" },
        ));
        Ok(asked)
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
        if !game_core::debug::tools_on() {
            return Ok(0);
        }
        let mut svc = self.progress_host.borrow_mut();
        let now = svc.values(cat, true);
        let get = |i: usize| now.get(i).copied().flatten();
        let mut flags = Vec::new();
        let mut gifts = Vec::new();
        for c in progress::plan::plan(cat, g, done, &get) {
            match c {
                Change::Flag { flag, value } => flags.push((flag, value)),
                Change::Gift { gift, give } => gifts.push((gift, give)),
            }
        }
        let n = flags.len() + gifts.len();
        let asked = n > 0 && svc.ask(cat, &flags, &gifts);
        host_sys::log::info(&format!(
            "progress: {} {}: {n} changes {}",
            cat.groups[g].key,
            if done { "done" } else { "not done" },
            if asked || n == 0 { "asked" } else { "not asked (too many waiting)" },
        ));
        Ok(if asked { i64::try_from(n).unwrap_or(i64::MAX) } else { 0 })
    }

    fn watch(&self, _cx: &mut CallCx<'_>, shown: bool) -> ApiResult<()> {
        let mut st = self.progress_host.borrow_mut();
        st.watching = if shown { st.watching.saturating_add(1) } else { st.watching.saturating_sub(1) };
        if shown {
            // (told at the step's next look, not a quarter of a second later)
            st.told = None;
        }
        Ok(())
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
        assert_eq!(progress::plan::gifts_of(&cat, 1), cat.prizes[1].gives, "ticked, its row gives its prize");
    }

    #[test]
    fn a_gift_is_made_as_an_edit_signed_a_bottle_counted() {
        let cat = catalog();
        let bottle = Gift::Have { item: progress::plan::BOTTLE.into() };
        assert_eq!(
            edit_gift(&cat, &bottle, false),
            Some(Edited::Gift(edits::Gift::Count { item: progress::plan::BOTTLE.into(), delta: -1 })),
            "a bottle taken back is one bottle, not every one"
        );
        let key = Gift::Dungeon { item: "Item_Dungeon_SmallKey_ForestTemple".into() };
        assert_eq!(
            edit_gift(&cat, &key, true),
            Some(Edited::Gift(edits::Gift::Dungeon { item: "Item_Dungeon_SmallKey_ForestTemple".into(), delta: 1 })),
            "a small key through the game's own (the count ever got too)"
        );
        let ammo = Gift::Count { item: "Item_Arrow_Normal".into(), n: 10 };
        assert_eq!(
            edit_gift(&cat, &ammo, false),
            Some(Edited::Gift(edits::Gift::Count { item: "Item_Arrow_Normal".into(), delta: -10 }))
        );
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
        let left: Vec<_> =
            std::fs::read_dir(file.parent().unwrap()).unwrap().flatten().map(|e| e.file_name()).collect();
        assert_eq!(left, [std::ffi::OsString::from("catalog-USen.json")], "no part left");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn a_source_key_names_its_files_and_the_version() {
        let s = Source { list: ("GameData/L.byml.zs".into(), 5), archive: None, code: "USen".into(), files: 0xab };
        assert_eq!(
            s.key(),
            format!("progress catalog {} GameData/L.byml.zs 5  0 00000000000000ab", progress::catalog::VERSION)
        );
    }

    #[test]
    fn files_read_on_threads_come_in_order_and_a_slow_one_holds_few_ahead() {
        let rels: Vec<String> = (0..300).map(|i| format!("f{i}")).collect();
        let (started, given, most) = (AtomicUsize::new(0), AtomicUsize::new(0), AtomicUsize::new(0));
        let read = |r: &str| {
            let i: usize = r[1..].parse().unwrap();
            let ahead = started.fetch_add(1, Ordering::SeqCst) - given.load(Ordering::SeqCst);
            most.fetch_max(ahead, Ordering::SeqCst);
            if i == 0 {
                std::thread::sleep(std::time::Duration::from_millis(100));
            }
            // (one not read: skipped, its turn passed)
            (i != 7).then(|| i.to_le_bytes().to_vec())
        };
        let mut order = Vec::new();
        read_in_order(&rels, &read, true, &mut |i, b| {
            assert_eq!(b, i.to_le_bytes());
            order.push(i);
            given.fetch_add(1, Ordering::SeqCst);
        });
        let want: Vec<usize> = (0..300).filter(|&i| i != 7).collect();
        assert_eq!(order, want);
        let most = most.load(Ordering::SeqCst);
        assert!(most <= AHEAD + READERS, "{most} read ahead of the first, slow one");
    }

    #[test]
    fn a_changed_map_or_flow_changes_the_key() {
        host_sys::fake::put_romfs("Banc/Forest/Forest_Dynamic.bcett.byml.zs", b"map");
        host_sys::fake::put_romfs("Event/EventFlow/Dm.bfevfl.zs", b"flow");
        let first = files_now();
        assert_eq!(files_now(), first, "the same files: the same key");
        host_sys::fake::put_romfs("Banc/Forest/Forest_Dynamic.bcett.byml.zs", b"a map");
        let map = files_now();
        assert_ne!(map, first, "a map of another size");
        host_sys::fake::put_romfs("Event/EventFlow/Sub/Dm2.bfevfl.zs", b"flow");
        assert_ne!(files_now(), map, "a flow added, a folder down");
        host_sys::fake::put_romfs("Other/Unread.bin", b"x");
        let before = files_now();
        host_sys::fake::put_romfs("Other/Unread.bin", b"xyz");
        assert_eq!(files_now(), before, "a file the extract does not read: no change");
    }
}
