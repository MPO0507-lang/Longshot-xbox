//! The fake game's reader of its data, `content.read` (`api::services::host::ContentReader`, as the game's
//! `longshot-game::reader` is): the game's data is the test's (`game.contentData(...)`: tables by name, texts by an
//! archive's code, the actors' components, the maps' place folders), with the mods' layers over it as the game serves
//! them (the content stage's text archives, its rows, its packs' components and its changed placements: a mod's own
//! texts, rows and actors read as the game's, a placement it changed read changed). What the game's reader decodes from
//! files is given here as the test wrote it; the answers are made as the game's are (a text plain or with its tags,
//! an actor's name the label `<actor>_Name` of the same message files, the same errors in the same words).

use std::collections::BTreeMap;
use std::sync::{Mutex, PoisonError};

use api::error::ErrorClass;
use api::services::host::{ContentReader, ReadJob};
use serde_json::Value as J;

/// The message files an actor's name is looked for in, in order (the game's reader's).
const NAME_FILES: [&str; 3] = ["ActorMsg/PouchContent.msbt", "ActorMsg/Enemy.msbt", "ActorMsg/Npc.msbt"];
/// The place names' message file.
const LOCATION_FILE: &str = "LocationMsg/Location.msbt";

/// A map's name without its tails (`_MQ`, `_Alternative`, then `_Child` or `_Adult`): its place name's label, as
/// `longshot-game::reader::place_stem` takes it (`SunkenPeak_Adult` is labelled `SunkenPeak`).
fn place_stem(map: &str) -> &str {
    let strip = |m: &str, tail: &str| -> Option<usize> {
        (m.len() > tail.len() && m.ends_with(tail)).then(|| m.len() - tail.len())
    };
    let mut s = map;
    for tail in ["_MQ", "_Alternative"] {
        if let Some(n) = strip(s, tail) {
            s = &s[..n];
        }
    }
    match strip(s, "_Child").or_else(|| strip(s, "_Adult")) {
        Some(n) => &s[..n],
        None => s,
    }
}

/// The texts of one archive: by message file, then label, each written as `content.text` takes a text.
type Archive = BTreeMap<String, BTreeMap<String, String>>;

#[derive(Default)]
struct Data {
    /// The test's (`contentData`).
    tables: BTreeMap<String, Vec<J>>,
    texts: BTreeMap<String, Archive>,
    components: BTreeMap<String, BTreeMap<String, J>>,
    placements: BTreeMap<String, Vec<J>>,
    maps: BTreeMap<String, String>,
    language: Option<String>,
    /// The content stage's texts (its outputs' `patches/texts-<code>-<n>.json`), over the game's.
    staged: BTreeMap<String, Archive>,
    /// The content stage's other layers, over the game's data.
    layers: Layers,
}

/// What the content stage's outputs change of the game's data, as the game's layers serve it: its rows patches
/// (`patches/rows-<table>.json`), its changed placements (`patches/change-<n>.json`) and its packs (`packs/<name>.txt`
/// with their component patches).
#[derive(Default)]
struct Layers {
    /// Each table's ops, in their order: `{ op: "add", key, from, set? }` or `{ op: "set", key, path, value }`.
    rows: BTreeMap<String, Vec<J>>,
    /// Each map file's changes, in their order: the placement's hash, the path (`Gyaml`, `Dynamic/<key>`), the value.
    changes: BTreeMap<String, Vec<(u64, String, J)>>,
    /// The packs made or changed, by the actor's name.
    packs: BTreeMap<String, Pack>,
}

/// A pack the content stage makes (a new actor: `from` the one it copies) or changes (a game actor: `from` itself).
#[derive(Default)]
struct Pack {
    from: String,
    /// The components it copies from another actor (`add-from`), by the reference's stem.
    added: BTreeMap<String, String>,
    /// The references it takes away (`remove`), by their stem.
    removed: Vec<String>,
    /// Each changed component's ops (`{ op: "set", path, value }`), by the reference's stem.
    ops: BTreeMap<String, Vec<J>>,
}

/// A component's reference without its `Ref` (`LifeRef` and `Life` name one component).
fn ref_stem(name: &str) -> &str {
    name.strip_suffix("Ref").filter(|s| !s.is_empty()).unwrap_or(name)
}

/// A placement's id or a patch's hash as a number (`00000000000000a1`, `0x00000000000000a1`).
fn hash_of(text: &str) -> Option<u64> {
    let t = text.strip_prefix("0x").unwrap_or(text);
    u64::from_str_radix(t, 16).ok()
}

/// A component op's relative value, `{ "$mul": n }` or `{ "$add": n }`: whether it multiplies, and `n`.
fn relative_of(v: &J) -> Option<(bool, f64)> {
    let o = v.as_object().filter(|o| o.len() == 1)?;
    let (how, n) = o.iter().next()?;
    let mul = match how.as_str() {
        "$mul" => true,
        "$add" => false,
        _ => return None,
    };
    Some((mul, n.as_f64()?))
}

/// The number at a relative op's place changed by it, as the game's packs change it (`content::pack`'s
/// `apply_relative`): a whole number stays whole, rounded half away from zero; anything else there refuses the op.
fn relative_value(path: &str, old: &J, mul: bool, x: f64) -> Result<J, String> {
    let word = if mul { "$mul" } else { "$add" };
    let v = old.as_f64().ok_or_else(|| format!("{path} is not a number, so {word} does not apply"))?;
    let r = if mul { v * x } else { v + x };
    if !r.is_finite() {
        return Err(format!("{path} would not be a number"));
    }
    if old.is_i64() || old.is_u64() {
        let r = r.round();
        return Ok(if r >= 0.0 { J::from(r.min(9.2e18) as u64) } else { J::from(r.max(-9.2e18) as i64) });
    }
    serde_json::Number::from_f64(r).map(J::Number).ok_or_else(|| format!("{path} would not be a number"))
}

/// `value` put at `path` (`/` between keys, an array's index a number) in `doc`, as a typed patch's set op puts it.
/// `make`: the path's missing dictionaries are made (and an array's next index added); without it, a part that is not
/// there refuses the op. `relative`: a `{ $mul }` or `{ $add }` value changes the number there, and refuses the op
/// where there is none (a pack's component ops only: a row takes such a value as it is, as the game's rows do).
fn put(doc: &mut J, path: &str, value: &J, make: bool, relative: bool) -> Result<(), String> {
    let rel = if relative { relative_of(value) } else { None };
    let make = make && rel.is_none();
    let nothing = || format!("nothing at {path}");
    let parts: Vec<&str> = path.split('/').collect();
    let mut at = doc;
    for (i, part) in parts.iter().enumerate() {
        let fresh = || if i + 1 == parts.len() { J::Null } else { J::Object(serde_json::Map::new()) };
        at = match at {
            J::Array(a) => {
                let n: usize = part.parse().map_err(|_| nothing())?;
                if n == a.len() && make {
                    a.push(fresh());
                }
                a.get_mut(n).ok_or_else(nothing)?
            }
            J::Object(o) => {
                if !o.contains_key(*part) {
                    if !make {
                        return Err(nothing());
                    }
                    o.insert((*part).to_owned(), fresh());
                }
                o.get_mut(*part).ok_or_else(nothing)?
            }
            _ => return Err(nothing()),
        };
    }
    *at = match rel {
        Some((mul, x)) => relative_value(path, at, mul, x)?,
        None => value.clone(),
    };
    Ok(())
}

impl Layers {
    /// The layers of the content stage's outputs (`game.content.outputs`).
    fn of(outputs: &J) -> Self {
        let mut l = Layers::default();
        let Some(files) = outputs.as_object() else { return l };
        for (path, v) in files {
            if let Some(table) = path.strip_prefix("patches/rows-").and_then(|t| t.strip_suffix(".json")) {
                let ops = v.get("rows").and_then(J::as_array).cloned().unwrap_or_default();
                l.rows.entry(table.to_owned()).or_default().extend(ops);
            } else if path.starts_with("patches/change-") {
                let Some(target) = v.get("target").and_then(J::as_str) else { continue };
                let list = l.changes.entry(target.to_owned()).or_default();
                for op in v.get("placements").and_then(J::as_array).into_iter().flatten() {
                    let hash = op.get("hash").and_then(J::as_str).and_then(hash_of);
                    let path = op.get("path").and_then(J::as_str);
                    if let (Some("set"), Some(hash), Some(path)) = (op.get("op").and_then(J::as_str), hash, path) {
                        list.push((hash, path.to_owned(), op.get("value").cloned().unwrap_or(J::Null)));
                    }
                }
            } else if path.starts_with("packs/")
                && path.ends_with(".txt")
                && let Some(spec) = v.as_str()
            {
                let (mut name, mut pack) = (None, Pack::default());
                for line in spec.lines() {
                    let mut w = line.split(' ');
                    match (w.next(), w.next(), w.next()) {
                        (Some("name"), Some(n), None) => name = Some(n.to_owned()),
                        (Some("from"), Some(f), None) => f.clone_into(&mut pack.from),
                        (Some("component"), Some(r), Some(file)) => {
                            let ops = files.get(file).and_then(|p| p.get("ops")).and_then(J::as_array);
                            // (two lines of one reference, should a pack have them: both its changes, in order)
                            pack.ops
                                .entry(ref_stem(r).to_owned())
                                .or_default()
                                .extend(ops.cloned().unwrap_or_default());
                        }
                        (Some("add-from"), Some(r), Some(from)) => {
                            pack.added.insert(ref_stem(r).to_owned(), from.to_owned());
                        }
                        (Some("remove"), Some(r), None) => pack.removed.push(ref_stem(r).to_owned()),
                        _ => {}
                    }
                }
                if let Some(name) = name {
                    l.packs.insert(name, pack);
                }
            }
        }
        l
    }
}

/// The reader, its data shared with the fake game's members.
#[derive(Default)]
pub struct FakeReader {
    data: Mutex<Data>,
}

fn obj_map<T>(v: &J, f: impl Fn(&J) -> Option<T>) -> BTreeMap<String, T> {
    v.as_object().map_or_else(BTreeMap::new, |o| o.iter().filter_map(|(k, v)| Some((k.clone(), f(v)?))).collect())
}

fn archive_of(v: &J) -> Option<Archive> {
    Some(obj_map(v, |file| Some(obj_map(file, |t| t.as_str().map(str::to_owned)))))
}

impl FakeReader {
    fn lock(&self) -> std::sync::MutexGuard<'_, Data> {
        self.data.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// `game.contentData(data)`: the game's data from now on, each part given replacing that part.
    pub fn set(&self, a: &J) {
        let mut d = self.lock();
        if let Some(t) = a.get("tables") {
            d.tables = obj_map(t, |rows| rows.as_array().cloned());
        }
        if let Some(t) = a.get("texts") {
            d.texts = obj_map(t, archive_of);
        }
        if let Some(c) = a.get("components") {
            d.components = obj_map(c, |a| Some(obj_map(a, |v| Some(v.clone()))));
        }
        if let Some(placements) = a.get("placements") {
            d.placements = obj_map(placements, |rows| rows.as_array().cloned());
        }
        if let Some(m) = a.get("maps") {
            d.maps = obj_map(m, |f| f.as_str().map(str::to_owned));
        }
        if let Some(l) = a.get("language").and_then(J::as_str) {
            d.language = Some(l.to_owned());
        }
    }

    /// The game's language (`en-US` unless the test gave one).
    pub fn language(&self) -> String {
        self.lock().language.clone().unwrap_or_else(|| "en-US".into())
    }

    /// The content stage's outputs (`game.content.outputs`): its text archives served over the game's.
    pub fn staged(&self, outputs: &J) {
        let mut staged: BTreeMap<String, Archive> = BTreeMap::new();
        for (path, v) in outputs.as_object().into_iter().flatten() {
            let Some(rest) = path.strip_prefix("patches/texts-") else { continue };
            let Some(code) = rest.split('-').next() else { continue };
            let Some(file) = v.get("file").and_then(J::as_str) else { continue };
            let labels = staged.entry(code.to_owned()).or_default().entry(file.to_owned()).or_default();
            for t in v.get("texts").and_then(J::as_array).into_iter().flatten() {
                if let (Some(l), Some(x)) = (t.get("label").and_then(J::as_str), t.get("text").and_then(J::as_str)) {
                    labels.insert(l.to_owned(), x.to_owned());
                }
            }
        }
        let mut d = self.lock();
        d.staged = staged;
        d.layers = Layers::of(outputs);
    }

    /// The archive's code of a language (`None`: the game's own), or the game's error.
    fn code(&self, language: Option<&str>) -> Result<String, (ErrorClass, String)> {
        let lang = language.map_or_else(|| self.language(), str::to_owned);
        let d = self.lock();
        content::read::archive_code(&lang)
            .filter(|c| d.texts.contains_key(*c) || d.staged.contains_key(*c))
            .map(str::to_owned)
            .ok_or_else(|| {
                let shown: String = lang.chars().take(40).collect();
                (
                    ErrorClass::Argument,
                    format!("no text archive of the language \"{shown}\" in this game (an archive's code such as USen, or a language such as en-GB)"),
                )
            })
    }

    /// A text as the game's reader gives it: with its tags as written, or plain.
    fn text_in(&self, code: &str, file: &str, label: &str, tags: bool) -> Option<String> {
        let d = self.lock();
        let t = [&d.staged, &d.texts]
            .iter()
            .find_map(|a| a.get(code).and_then(|f| f.get(file)).and_then(|l| l.get(label)))?
            .clone();
        drop(d);
        if tags {
            return Some(t);
        }
        let enc = content::text::Encoding::Utf8;
        match content::text::tags::encode(enc, &t, content::text::Tags::game()) {
            Ok(bytes) => Some(content::read::plain(&bytes, enc)),
            Err(e) => {
                host_sys::log::warn(&format!("mods: content.read: {file}'s {label}: {e}"));
                None
            }
        }
    }
}

fn json_text(t: Option<String>) -> Option<String> {
    t.map(|t| J::String(t).to_string())
}

impl Data {
    /// A table's row by its key, the content stage's rows over the game's, as the game's patches apply them
    /// (`content::patch`'s `apply_row`): an `add` copies its `from` row (none when the table lacks it, or has a row of
    /// the key already), its `ActorName` that names the row it copies naming the new one, each path of its `set` set
    /// where the row has it, else added; a `set` sets a path the row has. A refused op changes nothing.
    fn row(&self, rows: &[J], table: &str, key: &str) -> Option<J> {
        let of = |k: &str| rows.iter().find(|r| r.get("__RowId").and_then(J::as_str) == Some(k)).cloned();
        let mut row = of(key);
        for op in self.layers.rows.get(table).into_iter().flatten() {
            if op.get("key").and_then(J::as_str) != Some(key) {
                continue;
            }
            match op.get("op").and_then(J::as_str) {
                Some("add") if row.is_none() => {
                    let Some(from) = op.get("from").and_then(J::as_str) else { continue };
                    let Some(mut r) = of(from) else { continue };
                    if r.get("ActorName").and_then(J::as_str) == Some(from) {
                        r["ActorName"] = J::String(key.to_owned());
                    }
                    for (path, v) in op.get("set").and_then(J::as_object).into_iter().flatten() {
                        if put(&mut r, path, v, false, false).is_err() {
                            let _ = put(&mut r, path, v, true, false);
                        }
                    }
                    r["__RowId"] = J::String(key.to_owned());
                    row = Some(r);
                }
                Some("set") => {
                    if let (Some(r), Some(path)) = (row.as_mut(), op.get("path").and_then(J::as_str)) {
                        let _ = put(r, path, op.get("value").unwrap_or(&J::Null), false, false);
                    }
                }
                _ => {}
            }
        }
        row
    }

    /// An actor's component as the test gave it: by its reference, or with `Ref` added (as the game's pack reader
    /// finds it), or without it (the fake data's key may be either).
    fn game_component(&self, actor: &str, name: &str) -> Option<J> {
        let c = self.components.get(actor)?;
        let stem = ref_stem(name);
        [name.to_owned(), stem.to_owned(), format!("{stem}Ref")].iter().find_map(|k| c.get(k)).cloned()
    }

    /// One component of a pack the content stage makes or changes: its copied actor's (or the one it adds it from),
    /// changed by the pack's set ops; an error when one of them fails (a relative value on no number, a component
    /// to change that is not there), as the game's pack builder refuses it.
    fn pack_component(&self, actor: &str, p: &Pack, name: &str, depth: usize) -> Result<Option<J>, String> {
        let stem = ref_stem(name);
        let base = match p.added.get(stem) {
            Some(from) => self.component(from, name, depth + 1),
            None if p.from != actor => self.component(&p.from, name, depth + 1),
            None => self.game_component(actor, name),
        };
        let Some(ops) = p.ops.get(stem) else { return Ok(base) };
        let mut doc = base.ok_or_else(|| format!("{actor} has no {stem} component to change"))?;
        for op in ops.iter().filter(|op| op.get("op").and_then(J::as_str) == Some("set")) {
            let Some(path) = op.get("path").and_then(J::as_str) else { continue };
            put(&mut doc, path, op.get("value").unwrap_or(&J::Null), true, true)?;
        }
        Ok(Some(doc))
    }

    /// An actor's component, the content stage's packs over the game's: a new actor's its copy's (or the actor's it
    /// adds it from), changed; one it takes away `None`. A pack one of whose ops fails is not made, as in the game: a
    /// new actor then has no component, a changed game actor keeps its own.
    fn component(&self, actor: &str, name: &str, depth: usize) -> Option<J> {
        let Some(p) = self.layers.packs.get(actor).filter(|_| depth < 8) else {
            return self.game_component(actor, name);
        };
        if p.ops.keys().any(|stem| self.pack_component(actor, p, stem, depth).is_err()) {
            return if p.from == actor { self.game_component(actor, name) } else { None };
        }
        if p.removed.iter().any(|r| r == ref_stem(name)) {
            return None;
        }
        self.pack_component(actor, p, name, depth).ok().flatten()
    }

    /// A placement as the content stage's changes leave it (`change()`: its actor, its parameters).
    fn changed(&self, row: &J) -> J {
        let mut row = row.clone();
        let file = row.get("file").and_then(J::as_str).map(str::to_owned);
        let id = row.get("id").and_then(J::as_str).and_then(hash_of);
        let (Some(file), Some(id)) = (file, id) else { return row };
        for (hash, path, value) in self.layers.changes.get(&file).into_iter().flatten() {
            if *hash != id {
                continue;
            }
            // (a parameter the placement lacks is the game's stage error: not changed here)
            let _ = if path == "Gyaml" {
                put(&mut row, "actor", value, true, false)
            } else if let Some(key) = path.strip_prefix("Dynamic/") {
                put(&mut row, &format!("params/{key}"), value, false, false)
            } else {
                Ok(())
            };
        }
        row
    }
}

impl ContentReader for FakeReader {
    fn read(&self, job: &ReadJob) -> Result<Option<String>, (ErrorClass, String)> {
        match job {
            ReadJob::Row { table, key } => {
                let d = self.lock();
                let rows = d
                    .tables
                    .get(table)
                    .ok_or_else(|| (ErrorClass::UnknownName, format!("no table \"{table}\" in this game (RSDB/)")))?;
                Ok(d.row(rows, table, key).map(|r| r.to_string()))
            }
            ReadJob::Text { language, file, label, tags } => {
                let code = self.code(language.as_deref())?;
                Ok(json_text(self.text_in(&code, file, label, *tags)))
            }
            ReadJob::ActorName { language, actor, tags } => {
                let code = self.code(language.as_deref())?;
                let label = format!("{actor}_Name");
                Ok(json_text(NAME_FILES.iter().find_map(|f| self.text_in(&code, f, &label, *tags))))
            }
            ReadJob::MapName { language, map, tags } => {
                let code = self.code(language.as_deref())?;
                let folder = self.lock().maps.get(map).cloned();
                Ok(json_text(
                    self.text_in(&code, LOCATION_FILE, place_stem(map), *tags)
                        .or_else(|| folder.and_then(|b| self.text_in(&code, LOCATION_FILE, &b, *tags))),
                ))
            }
            ReadJob::Component { actor, name } => Ok(self.lock().component(actor, name, 0).map(|c| c.to_string())),
            ReadJob::Placements { map, param, actor, .. } => {
                let d = self.lock();
                Ok(d.placements.get(map).map(|rows| {
                    let matched: Vec<J> = rows
                        .iter()
                        .map(|row| d.changed(row))
                        .filter(|row| {
                            actor.as_deref().is_none_or(|name| row.get("actor").and_then(J::as_str) == Some(name))
                                && param
                                    .as_deref()
                                    .is_none_or(|key| row.get("params").and_then(|params| params.get(key)).is_some())
                        })
                        .collect();
                    serde_json::to_string(&matched).expect("fixture placements serialize")
                }))
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::{place_stem, put};
    use serde_json::json;

    /// A component op's `$mul` and `$add` as the game's packs apply them: a whole number stays whole, rounded half away
    /// from zero; a text, or nothing there, refuses the op. A row's op puts the value in as it is.
    #[test]
    fn relative_values_and_paths_as_the_game_applies_them() {
        let mut d = json!({ "a": { "n": 3, "f": 1.5, "t": "x", "l": [1, 2] } });
        put(&mut d, "a/n", &json!({ "$mul": 1.5 }), true, true).expect("a number");
        put(&mut d, "a/l/1", &json!({ "$add": -2.5 }), true, true).expect("a number in an array");
        put(&mut d, "a/f", &json!({ "$mul": 2 }), true, true).expect("a fraction");
        assert_eq!(d, json!({ "a": { "n": 5, "f": 3.0, "t": "x", "l": [1, -1] } }));
        assert!(put(&mut d, "a/t", &json!({ "$mul": 2 }), true, true).is_err(), "not a number");
        assert!(put(&mut d, "a/gone", &json!({ "$add": 1 }), true, true).is_err(), "nothing there");
        assert_eq!(d["a"].get("gone"), None, "nothing made for a refused op");
        put(&mut d, "a/n", &json!({ "$mul": 2 }), false, false).expect("a row's set");
        assert_eq!(d["a"]["n"], json!({ "$mul": 2 }), "a row takes the value as it is");
        assert!(put(&mut d, "a/new/x", &json!(1), false, false).is_err(), "a set of a path the row lacks");
        put(&mut d, "a/new/x", &json!(1), true, false).expect("added where the row lacks it");
        put(&mut d, "a/l/2", &json!(7), true, false).expect("an array's next index");
        assert_eq!((d["a"]["new"]["x"].clone(), d["a"]["l"].clone()), (json!(1), json!([1, -1, 7])));
    }

    #[test]
    fn a_maps_place_label_is_its_name_without_its_tails() {
        assert_eq!(place_stem("SunkenPeak_Adult"), "SunkenPeak");
        assert_eq!(place_stem("CopperFord_Child"), "CopperFord");
        assert_eq!(place_stem("Deku_MQ_Child"), "Deku_MQ", "_MQ before the age only");
        assert_eq!(place_stem("Deku_Child_MQ"), "Deku");
        assert_eq!(place_stem("GiantStage"), "GiantStage");
        assert_eq!(place_stem("_Child"), "_Child", "never the whole name");
    }
}
