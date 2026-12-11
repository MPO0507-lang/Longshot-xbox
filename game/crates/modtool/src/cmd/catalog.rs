//! `mod catalog [folder] [--out DIR] [--game DIR] [--renderer FILE] [--actors A,B,...] [--maps M,N,...] [--all-maps]`: the
//! game's models and textures a campaign
//! (or any mod) names, read from the player's own game into a local catalog for Blender: `game/models/<Actor>.glb`
//! (each shape's first LOD, its materials pointing at the textures), `game/textures/<Tex>.png`, and `index.json`.
//! Made on this PC from the player's own game: like `mod data`'s output it never goes in a mod, a package or a
//! repository. `index.json` carries [`gamedata::NOTICE`], so `mod check` and `mod pack` refuse any folder that holds
//! the catalog, and `--out` is refused inside a mod's folder. The default place is the builder's cache
//! (`<cache>/catalog/<mod id>`).
//!
//! The names are gathered from the folder's own files: every identifier-like word of its text files (`.ts`, `.js`,
//! `.json`, `.py`, `.toml`, `.md`) and of its `.glb`s' JSON that is an actor of the game's `ActorInfo` (whose model is
//! then written) or a texture of its `Tex/`. So an `actor = "<Actor>"` empty, a `look`, a `game_material(..., "<Tex>")`
//! are all found with no rule per key. `--actors` adds names. `--maps` adds whole game maps (`KakarikoVillage_Child`:
//! its `Banc/<folder>/<map>_Static` and `_Dynamic` placements) as `game/maps/<map>.json`, each placement's actor and
//! its `Hash`, its place, turn and size, and their actors' models: an overlay to lay a campaign's map out against.
//! `--all-maps` adds every map of the game (child and adult, each variant). The maps written before stay in the index.
//! Each placement also has its `links` (`{"to", "name"}`: the placements it names, an NPC's schedule anchors among them)
//! and its `rails` (the hashes of the rails it follows), and each map its `rails` (`{"hash", "closed", "points"}`).
//! Each character placed in those maps (an `Npc_` actor with a schedule) is written as `game/characters/<actor>.json`:
//! its schedule file, the actors that share that file, and each of its schedules (the default, then each story
//! state's with its condition flag) as rows (`division`, `kind`, `start`, `arrival`: its `ArrivalAS`) and the events it
//! starts (`type`: `OnPlayerTalk`, `OnNearPlayer`, `OnActorGathering`; `row`: the EventSetting row). A mod's tool reads
//! them to write a starting file for one of the game's characters (Flame of Hope's npcs mod: `tools/take.py`).
//!
//! The textures are decoded by the game's own renderer library (`longshot_vk`'s `mkwvk_texture_decode`, no Vulkan
//! needed), found beside the game (`--renderer` to name it). Without it the models are still written, untextured.
//! An entry already written for the same game is not read again (`.cache.json`: the game's stamp per entry).

use std::collections::{BTreeMap, BTreeSet};
use std::ffi::OsString;
use std::path::{Path, PathBuf};

use content::assets::bfres_read;
use serde_json::{Value, json};

use crate::args::Args;
use crate::cx::BuilderCx;
use crate::error::{Error, Result};
use crate::gamedata;
use crate::moddir::{self, ModDir};
use crate::out::Out;

/// The catalog's index shape.
const SHAPE: u32 = 1;
/// The model writer's version, in each model's stamp: a change of what a model is written as makes them again.
const WRITER: u32 = 3;
/// The text files a mod's names are gathered from.
const TEXT_EXT: [&str; 7] = ["ts", "tsx", "js", "json", "py", "toml", "md"];
/// The folders never walked.
const SKIP_DIRS: [&str; 6] = ["node_modules", ".git", ".jj", "vendor", "dist", "catalog"];
/// The largest file read for names.
const TEXT_MAX: u64 = 16 << 20;
/// The renderer library's file name.
#[cfg(windows)]
const RENDERER: &str = "longshot_vk.dll";
#[cfg(not(windows))]
const RENDERER: &str = "longshot_vk.so";

/// Runs `mod catalog`.
pub(crate) fn run(args: &[OsString], cx: &BuilderCx<'_>, out: &mut Out) -> Result<()> {
    let a = Args::parse("catalog", args, &["--all-maps"], &["--out", "--game", "--renderer", "--actors", "--maps"])?;
    // (`--game`: a built game's folder (a runtime) to read from, its romfs index there or in its `data/`, in place of
    // the builder's own: a builder run from elsewhere (a development build) reads the game all the same)
    let game = a.value("--game").map(game_folder).transpose()?;
    let with_game;
    let cx = match game {
        Some(g) => {
            with_game = BuilderCx {
                profile_dir: cx.profile_dir.clone(),
                game_input: cx.game_input.clone(),
                version_dir: Some(g),
                cache_dir: cx.cache_dir.clone(),
                output: cx.output,
                play: cx.play,
                confirm: cx.confirm,
            };
            &with_game
        }
        None => cx,
    };
    let dir = moddir::folder(a.at_most("catalog", 1)?);
    let m = ModDir::open(&dir)?;
    let id = m.manifest()?.id.clone();
    let target = a.value("--out").map_or_else(
        || cx.cache_dir.join("catalog").join(id.replace('/', ".")),
        |o| std::path::absolute(o).unwrap_or_else(|_| PathBuf::from(o)),
    );
    if let Some(md) = target.ancestors().find(|d| api::manifest::file::has(d)) {
        return Err(Error::Failed(format!(
            "--out {}: inside the mod {}: the catalog is your own game's models and textures, which never go in a \
             mod's folder, a package or a repository",
            target.display(),
            md.display()
        )));
    }
    let romfs = super::data::open_romfs(cx)?;
    let mut reader = super::data::Reader::new(romfs.as_ref())?;
    let info = reader.table("ActorInfo")?;
    let models: BTreeMap<String, String> = info
        .iter()
        .filter_map(|r| {
            let id = super::data::row_id(r);
            let m = r.get("ModelProjectName").and_then(Value::as_str).filter(|m| !m.is_empty())?;
            let f = r.get("FmdbName").and_then(Value::as_str).filter(|f| !f.is_empty());
            Some((id, f.map_or_else(|| m.to_owned(), |f| format!("{m}.{f}"))))
        })
        .collect();
    let actors_known: BTreeSet<String> = info.iter().map(super::data::row_id).collect();

    // the names the folder uses
    let mut words = BTreeSet::new();
    gather(&dir, 0, &mut words);
    if let Some(list) = a.value("--actors") {
        words.extend(list.split(',').map(|s| s.trim().to_owned()).filter(|s| !s.is_empty()));
    }
    // (whole game maps: their placements, their actors added)
    std::fs::create_dir_all(target.join("game/maps")).map_err(|e| Error::io(&target, e))?;
    // (the maps written before and still there kept in the index: a run adds maps, it never forgets them)
    let mut index_maps = previous_maps(&target);
    let mut wanted: Vec<String> = a
        .value("--maps")
        .into_iter()
        .flat_map(|l| l.split(','))
        .map(str::trim)
        .filter(|m| !m.is_empty())
        .map(str::to_owned)
        .collect();
    let named: BTreeSet<String> = wanted.iter().cloned().collect();
    if a.has("--all-maps") {
        // (every map of the game, child and adult and each variant: `mod data --lists maps`'s names)
        wanted.extend(reader.map_names());
    }
    wanted.sort();
    wanted.dedup();
    // (the characters placed in these maps: their schedules written below)
    let mut characters: BTreeSet<String> = BTreeSet::new();
    for map in wanted.iter().map(String::as_str) {
        let (placed, rails) = match map_placements(&mut reader, map) {
            Ok(placed) => placed,
            // (a map of the game's list with no placements of its own (a boss's stage kept in another map's folder):
            // passed over by --all-maps, said; a map named in --maps still fails)
            Err(e) if !named.contains(map) => {
                eprintln!("mod catalog: --all-maps: {map} passed over: {e}");
                continue;
            }
            Err(e) => return Err(e),
        };
        for p in &placed {
            if let Some(actor) = p["actor"].as_str() {
                words.insert(actor.to_owned());
                if actor.starts_with("Npc_") {
                    characters.insert(actor.to_owned());
                }
            }
        }
        let rel = format!("game/maps/{map}.json");
        let doc = json!({"map": map, "notice": gamedata::NOTICE, "placements": placed, "rails": rails});
        let text = serde_json::to_string(&doc).map_err(|e| Error::Failed(e.to_string()))? + "\n";
        super::pack::write_whole(&target.join(&rel), text.as_bytes())?;
        index_maps.insert(map.to_owned(), json!({"file": rel, "placements": placed.len()}));
    }
    // (each character placed in them: its schedule file's rows and events, the actors sharing the file)
    std::fs::create_dir_all(target.join("game/characters")).map_err(|e| Error::io(&target, e))?;
    let mut index_characters = previous_characters(&target);
    for actor in &characters {
        let Some(doc) = character(&mut reader, actor, &actors_known) else { continue };
        let rel = format!("game/characters/{actor}.json");
        let text = serde_json::to_string_pretty(&doc).map_err(|e| Error::Failed(e.to_string()))? + "\n";
        super::pack::write_whole(&target.join(&rel), text.as_bytes())?;
        index_characters.insert(actor.clone(), json!(rel));
    }
    let actors: Vec<String> = words.iter().filter(|w| actors_known.contains(*w)).cloned().collect();
    let mut textures: BTreeSet<String> =
        words.iter().filter(|w| romfs.has(&format!("Tex/{w}.bntx.zs"))).cloned().collect();

    let stamp = game_stamp(cx);
    // (a model's stamp also says the writer's version: the textures are only the game's)
    let model_stamp = format!("{stamp}:w{WRITER}");
    let cache_file = target.join(".cache.json");
    let mut cache: BTreeMap<String, String> =
        std::fs::read(&cache_file).ok().and_then(|b| serde_json::from_slice(&b).ok()).unwrap_or_default();
    let fresh = |cache: &BTreeMap<String, String>, key: &str, file: &Path| {
        cache.get(key).is_some_and(|s| *s == stamp) && file.is_file()
    };
    std::fs::create_dir_all(target.join("game/models")).map_err(|e| Error::io(&target, e))?;
    std::fs::create_dir_all(target.join("game/textures")).map_err(|e| Error::io(&target, e))?;

    // the models
    let mut index_actors = serde_json::Map::new();
    let mut missing = Vec::new();
    let (mut made, mut kept) = (0usize, 0usize);
    for actor in &actors {
        let Some(model) = models.get(actor) else {
            index_actors.insert(actor.clone(), json!({"model": null}));
            continue;
        };
        let rel = format!("Model/{model}.bfres.zs");
        let file = target.join("game/models").join(format!("{actor}.glb"));
        if !romfs.has(&rel) {
            missing.push(rel);
            continue;
        }
        let key = format!("model:{actor}");
        let read = if cache.get(&key).is_some_and(|s| *s == model_stamp) && file.is_file() {
            kept += 1;
            None
        } else {
            let bytes = reader.read(&rel)?;
            Some(bfres_read::read(&bytes).map_err(|e| Error::Failed(format!("{rel}: {e}")))?)
        };
        let names: Vec<String> = match &read {
            Some(model) => {
                let glb = glb(actor, model);
                super::pack::write_whole(&file, &glb)?;
                made += 1;
                cache.insert(key, model_stamp.clone());
                model.materials.iter().flat_map(|m| m.textures.clone()).collect()
            }
            // (kept: its textures from the index already written)
            None => previous_textures(&target, actor),
        };
        let used: Vec<String> = names.into_iter().filter(|t| romfs.has(&format!("Tex/{t}.bntx.zs"))).collect();
        textures.extend(used.iter().cloned());
        index_actors.insert(
            actor.clone(),
            json!({"model": model, "file": format!("game/models/{actor}.glb"), "textures": used}),
        );
    }

    // the textures
    let decoder = Renderer::find(a.value("--renderer").map(Path::new), cx);
    let mut index_textures = serde_json::Map::new();
    let mut untextured = 0usize;
    for tex in &textures {
        let file = target.join("game/textures").join(format!("{tex}.png"));
        let key = format!("texture:{tex}");
        if fresh(&cache, &key, &file) {
            index_textures.insert(tex.clone(), json!(format!("game/textures/{tex}.png")));
            kept += 1;
            continue;
        }
        let Some(dec) = &decoder else {
            untextured += 1;
            continue;
        };
        let rel = format!("Tex/{tex}.bntx.zs");
        let b = reader.read(&rel)?;
        let Some(t) = content::textures::brtis(&b, b.len() as u64)
            .unwrap_or_default()
            .into_iter()
            .find(|t| t.kind == content::textures::Kind::Plain2d)
        else {
            missing.push(format!("{rel} (no plain 2D picture)"));
            continue;
        };
        let Some(data) = t.bytes(&b) else {
            missing.push(format!("{rel} (cut short)"));
            continue;
        };
        match dec.decode(t.format, t.width, t.height, t.gobs, data) {
            Some(rgba) => {
                let png = content::assets::png::encode_rgba(t.width, t.height, &rgba)
                    .ok_or_else(|| Error::Failed(format!("{rel}: its PNG could not be made")))?;
                super::pack::write_whole(&file, &png)?;
                cache.insert(key, stamp.clone());
                index_textures.insert(tex.clone(), json!(format!("game/textures/{tex}.png")));
                made += 1;
            }
            None => missing.push(format!("{rel} (format {:#x} not decoded)", t.format)),
        }
    }
    if decoder.is_none() && untextured > 0 {
        out.line(format!(
            "warning: no {RENDERER} found beside the game (--renderer FILE): {untextured} textures not written, the \
             models untextured"
        ));
    }

    let index = json!({
        "catalog": SHAPE,
        "notice": gamedata::NOTICE,
        "mod": id,
        "game": stamp,
        "actors": index_actors,
        "textures": index_textures,
        "maps": index_maps,
        "characters": index_characters,
        "missing": missing,
    });
    let text = serde_json::to_string_pretty(&index).map_err(|e| Error::Failed(e.to_string()))? + "\n";
    super::pack::write_whole(&target.join("index.json"), text.as_bytes())?;
    let c = serde_json::to_string_pretty(&cache).map_err(|e| Error::Failed(e.to_string()))? + "\n";
    super::pack::write_whole(&cache_file, c.as_bytes())?;
    out.line(format!(
        "wrote {}: {} actors, {} textures ({made} made, {kept} kept){} (made of your own game: never commit or ship it)",
        target.display(),
        index["actors"].as_object().map_or(0, serde_json::Map::len),
        index["textures"].as_object().map_or(0, serde_json::Map::len),
        if missing.is_empty() { String::new() } else { format!(", {} missing", missing.len()) },
    ));
    out.result(json!({"folder": target.display().to_string(), "made": made, "kept": kept, "missing": missing}));
    Ok(())
}

/// A game map's folder under `Banc/`: its name without its age and its variant (`KakarikoVillage_Adult_Alternative`
/// is in `KakarikoVillage`).
fn map_folder(map: &str) -> String {
    let base = map.trim_end_matches("_Alternative").trim_end_matches("_MQ");
    base.trim_end_matches("_Child").trim_end_matches("_Adult").to_owned()
}

/// A game map's placements, its `_Static` file's then its `_Dynamic`'s: each `{"actor", "hash" ("0x" and 16 hex
/// digits, its `Hash`: the name a placement patch gives it; null when it has none), "layer": "static"|"dynamic",
/// "position": [x, y, z], "rotate": [x, y, z] (radians, the game's), "scale": [x, y, z], "links": [{"to", "name"}],
/// "rails": ["0x..."]}` (`rotate` and `scale` the game's defaults when the placement has none: 0 and 1; `links` the
/// placements its `Links` name, `rails` the rails its `Rails` do). And the map's rails: each `{"hash", "layer",
/// "closed", "points": [[x, y, z]...]}`.
fn map_placements(reader: &mut super::data::Reader<'_>, map: &str) -> Result<(Vec<Value>, Vec<Value>)> {
    let folder = map_folder(map);
    let mut out = Vec::new();
    let mut rails = Vec::new();
    let mut found = false;
    for layer in ["Static", "Dynamic"] {
        let rel = format!("Banc/{folder}/{map}_{layer}.bcett.byml.zs");
        if !reader.under(&format!("Banc/{folder}")).contains(&rel) {
            continue;
        }
        found = true;
        let doc = reader.byml(&rel)?;
        let three = |v: &Value, d: f64| -> Value {
            match v.as_array() {
                Some(a) if a.len() == 3 => json!(a.iter().map(|n| n.as_f64().unwrap_or(d)).collect::<Vec<_>>()),
                // (a uniform size written as one number)
                _ => {
                    let n = v.as_f64().unwrap_or(d);
                    json!([n, n, n])
                }
            }
        };
        let hex = |v: &Value| hash_of(v).map(|h| format!("0x{h:016x}"));
        for p in doc["Actors"].as_array().into_iter().flatten() {
            let Some(actor) = p["Gyaml"].as_str() else { continue };
            // (what it names: the placements its links go to (an NPC's anchors), the rails it follows)
            let links: Vec<Value> = p["Links"]
                .as_array()
                .into_iter()
                .flatten()
                .filter_map(|l| Some(json!({"to": hex(&l["Dst"])?, "name": l["Name"].as_str().unwrap_or_default()})))
                .collect();
            let follows: Vec<Value> =
                p["Rails"].as_array().into_iter().flatten().filter_map(|r| hex(&r["Dst"])).map(Value::from).collect();
            out.push(json!({
                "actor": actor,
                // (its 64-bit Hash, the name a placement patch gives it: "0x" and 16 hex digits)
                "hash": hex(&p["Hash"]),
                "layer": layer.to_ascii_lowercase(),
                "position": three(&p["Translate"], 0.0),
                "rotate": three(&p["Rotate"], 0.0),
                "scale": three(&p["Scale"], 1.0),
                "links": links,
                "rails": follows,
            }));
        }
        for r in doc["Rails"].as_array().into_iter().flatten() {
            let points: Vec<Value> =
                r["Points"].as_array().into_iter().flatten().map(|pt| three(&pt["Translate"], 0.0)).collect();
            rails.push(json!({
                "hash": hex(&r["Hash"]),
                "layer": layer.to_ascii_lowercase(),
                "closed": r["IsClosed"].as_bool().unwrap_or(false),
                "points": points,
            }));
        }
    }
    if !found {
        return Err(Error::Failed(format!(
            "--maps {map}: no such map (Banc/{folder}/{map}_Static or _Dynamic): `mod data --lists maps` names them"
        )));
    }
    Ok((out, rails))
}

/// A placement's or a rail's 64-bit hash as the map's JSON has it (a number, or a text of digits or of `0x` and hex).
fn hash_of(v: &Value) -> Option<u64> {
    match v {
        Value::Number(n) => n.as_u64().or_else(|| n.as_i64().map(|i| i as u64)),
        Value::String(t) => t.parse::<u64>().ok().or_else(|| u64::from_str_radix(t.trim_start_matches("0x"), 16).ok()),
        _ => None,
    }
}

/// The names a schedule's hashed values are known by: its time divisions and its action kinds (the game's files hold
/// their hashes, `content::patch::flag_hash`). A hash none of them gives is written as `0x` and 8 hex digits.
fn schedule_name(hash: u32) -> String {
    const DIVISIONS: [&str; 4] = ["Always", "Free", "Noon", "Night"];
    const STEMS: [&str; 4] = ["Action", "Wander", "Sleep", "GoBackHome"];
    let plain = DIVISIONS.iter().chain(&STEMS).map(|n| (*n).to_owned());
    let numbered = STEMS.iter().flat_map(|s| (1..=16).map(move |n| format!("{s}{n}")));
    plain
        .chain(numbered)
        .find(|n| content::patch::flag_hash(n.as_bytes()) == hash)
        .unwrap_or_else(|| format!("0x{hash:08x}"))
}

/// A hashed value of a schedule's (`ActionTimeDivision`, `ActionType`) by its name, or null; a list of them
/// (`TargetAction`, the actions a meeting is at) each by its name.
fn named(v: &Value) -> Value {
    if let Some(list) = v.as_array() {
        return Value::Array(list.iter().map(named).collect());
    }
    v.as_u64()
        .or_else(|| v.as_i64().map(|i| u64::from(i as u32)))
        .map_or(Value::Null, |h| json!(schedule_name(h as u32)))
}

/// An EventSetting row from the path the schedule names it by (`Work/Event/EventSetting/<row>.engine__...gyml`).
fn event_row(v: &Value) -> Value {
    v.as_str().map_or(Value::Null, |p| {
        let file = p.rsplit('/').next().unwrap_or(p);
        json!(file.split('.').next().unwrap_or(file))
    })
}

/// One of a character's schedules (its default, or a story state's) as rows and events.
fn schedule_json(s: &Value, state: Value) -> Value {
    let rows: Vec<Value> = s["ActionSchedule"]
        .as_array()
        .into_iter()
        .flatten()
        .map(|r| {
            let division = named(&r["ActionTimeDivision"]);
            // (a row that holds at every hour starts at none; the others at their hour and minutes)
            let start = match (&division, r["StartTime"].as_u64()) {
                (Value::String(d), _) if d == "Always" => Value::Null,
                (_, h) => json!(format!("{}:{:02}", h.unwrap_or(0), r["StartTime_Minutes"].as_u64().unwrap_or(0))),
            };
            json!({
                "division": division,
                // (none: it stands where it is placed)
                "kind": named(&r["ActionType"]),
                "start": start,
                "arrival": r["Setting"]["ArrivalAS"].as_str(),
            })
        })
        .collect();
    let events: Vec<Value> = s["EventEntry"]
        .as_array()
        .into_iter()
        .flatten()
        .map(|e| {
            let kind = e["$type"].as_str().unwrap_or_default();
            let kind = kind.rsplit("__").next().unwrap_or(kind);
            let mut ev = json!({"type": kind, "row": event_row(&e["EventName"])});
            // (a meeting with another character: its talk and its near event, at an action of whose)
            if !e["TalkEventName"].is_null() || !e["TargetAction"].is_null() {
                ev["talkRow"] = event_row(&e["TalkEventName"]);
                ev["nearRow"] = event_row(&e["NearEventName"]);
                ev["targetAction"] = named(&e["TargetAction"]);
                ev["targetActor"] = e["TargetActor"].clone();
            }
            ev
        })
        .collect();
    json!({
        "state": state,
        "condition": s["ConditionFlag"].as_str(),
        "reverse": s["IsReverseCondition"].as_bool().unwrap_or(false),
        "rows": rows,
        "events": events,
    })
}

/// A character's schedule as `game/characters/<actor>.json` has it: `{"actor", "notice", "file", "shares": [the actors
/// whose schedule is that file, itself first], "schedules": [the default (state "default"), then each story state's
/// (its index)]}`. None for an actor with no pack or no schedule.
fn character(reader: &mut super::data::Reader<'_>, actor: &str, known: &BTreeSet<String>) -> Option<Value> {
    let file = schedule_file(reader, actor)?;
    let doc = reader.byml(&file).ok()?;
    // (variant actors share a schedule file (`<actor>_<Word>`, or `actor` a variant of another): those named so read)
    let mut shares = vec![actor.to_owned()];
    for other in known.iter().filter(|o| o.as_str() != actor) {
        let akin = other.strip_prefix(actor).is_some_and(|r| r.starts_with('_'))
            || actor.strip_prefix(other.as_str()).is_some_and(|r| r.starts_with('_'));
        if akin && schedule_file(reader, other).as_deref() == Some(file.as_str()) {
            shares.push(other.clone());
        }
    }
    let mut schedules = Vec::new();
    if !doc["DefaultSchedule"].is_null() {
        schedules.push(schedule_json(&doc["DefaultSchedule"], json!("default")));
    }
    for (i, s) in doc["ConditionalSchedule"].as_array().into_iter().flatten().enumerate() {
        schedules.push(schedule_json(s, json!(i)));
    }
    Some(json!({"actor": actor, "notice": gamedata::NOTICE, "file": file, "shares": shares, "schedules": schedules}))
}

/// The schedule file an actor's pack names (its `AISchedule` component), or none.
fn schedule_file(reader: &mut super::data::Reader<'_>, actor: &str) -> Option<String> {
    let pack = reader.read(&format!("Pack/Actor/{actor}.pack.zs")).ok()?;
    content::pack::reference(&pack, actor, "AISchedule")
}

/// The characters of the index already written whose files are still there.
fn previous_characters(target: &Path) -> serde_json::Map<String, Value> {
    std::fs::read(target.join("index.json"))
        .ok()
        .and_then(|b| serde_json::from_slice::<Value>(&b).ok())
        .and_then(|v| v["characters"].as_object().cloned())
        .map(|m| m.into_iter().filter(|(_, f)| f.as_str().is_some_and(|f| target.join(f).is_file())).collect())
        .unwrap_or_default()
}

/// The maps of the index already written whose files are still there.
fn previous_maps(target: &Path) -> serde_json::Map<String, Value> {
    std::fs::read(target.join("index.json"))
        .ok()
        .and_then(|b| serde_json::from_slice::<Value>(&b).ok())
        .and_then(|v| v["maps"].as_object().cloned())
        .map(|m| m.into_iter().filter(|(_, e)| e["file"].as_str().is_some_and(|f| target.join(f).is_file())).collect())
        .unwrap_or_default()
}

/// The textures an actor's entry named in the index already written.
fn previous_textures(target: &Path, actor: &str) -> Vec<String> {
    std::fs::read(target.join("index.json"))
        .ok()
        .and_then(|b| serde_json::from_slice::<Value>(&b).ok())
        .and_then(|v| {
            v["actors"][actor]["textures"]
                .as_array()
                .map(|a| a.iter().filter_map(|t| t.as_str().map(str::to_owned)).collect())
        })
        .unwrap_or_default()
}

/// The folder of `--game DIR` holding the game's romfs index: DIR's own or its `data/`.
fn game_folder(dir: &str) -> Result<PathBuf> {
    let d = std::path::absolute(dir).unwrap_or_else(|_| PathBuf::from(dir));
    [d.clone(), d.join("data")]
        .into_iter()
        .find(|p| p.join(game_files::romfs::INDEX_FILE).is_file() || p.join("romfs").is_dir())
        .ok_or_else(|| {
            Error::Failed(format!(
                "--game {}: no game's files there ({} or romfs/, in it or in its data/)",
                d.display(),
                game_files::romfs::INDEX_FILE
            ))
        })
}

/// The game's stamp: the version folder's name and its romfs index's size and time (a new game build makes all again).
fn game_stamp(cx: &BuilderCx<'_>) -> String {
    let Some(v) = &cx.version_dir else { return "unknown".into() };
    let idx = v.join(game_files::romfs::INDEX_FILE);
    let meta = std::fs::metadata(&idx).ok();
    let time = meta.as_ref().and_then(|m| m.modified().ok()).and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok());
    format!(
        "{}:{}:{}",
        v.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default(),
        meta.map_or(0, |m| m.len()),
        time.map_or(0, |t| t.as_secs())
    )
}

/// Every identifier-like word of the folder's text files and `.glb` JSON chunks.
fn gather(dir: &Path, depth: usize, words: &mut BTreeSet<String>) {
    let Ok(entries) = std::fs::read_dir(dir) else { return };
    for entry in entries.flatten() {
        let name = entry.file_name().to_string_lossy().into_owned();
        let Ok(kind) = entry.file_type() else { continue };
        let path = entry.path();
        if kind.is_dir() {
            if depth < 32 && !SKIP_DIRS.contains(&name.as_str()) && !name.starts_with('.') {
                gather(&path, depth + 1, words);
            }
            continue;
        }
        if !kind.is_file() || entry.metadata().is_ok_and(|m| m.len() > TEXT_MAX) {
            continue;
        }
        let ext = path.extension().map(|e| e.to_string_lossy().to_ascii_lowercase()).unwrap_or_default();
        let text = if TEXT_EXT.contains(&ext.as_str()) {
            std::fs::read(&path).ok()
        } else if ext == "glb" {
            std::fs::read(&path).ok().and_then(|b| content::assets::gltf::glb(&b).ok().map(|(j, _)| j.to_vec()))
        } else {
            None
        };
        if let Some(t) = text {
            for w in t.split(|c: &u8| !(c.is_ascii_alphanumeric() || *c == b'_')) {
                if w.len() >= 4 && w.len() <= 96 && w.contains(&b'_') && w[0].is_ascii_alphabetic() {
                    words.insert(String::from_utf8_lossy(w).into_owned());
                }
            }
        }
    }
}

/// A model as a binary glTF: one mesh, one primitive a shape, a material per game material (its albedo the
/// `../textures/<Tex>.png` beside it), the shapes' names kept.
pub(crate) fn glb(name: &str, m: &bfres_read::Model) -> Vec<u8> {
    let mut bin: Vec<u8> = Vec::new();
    let mut views = Vec::new();
    let mut accessors = Vec::new();
    let mut push = |bin: &mut Vec<u8>, bytes: &[u8], target: u32| -> usize {
        while !bin.len().is_multiple_of(4) {
            bin.push(0);
        }
        views.push(json!({"buffer": 0, "byteOffset": bin.len(), "byteLength": bytes.len(), "target": target}));
        bin.extend_from_slice(bytes);
        views.len() - 1
    };
    let mut prims = Vec::new();
    for p in &m.primitives {
        // (a shape whose material names no texture is a fade or effect shell the game draws over the model only in
        // passing: left out, or it hides the model in Blender)
        let textured = m.materials.get(p.material).is_some_and(|mat| !mat.textures.is_empty());
        if p.positions.is_empty() || p.indices.is_empty() || !textured {
            continue;
        }
        let f3 = |v: &[[f32; 3]]| v.iter().flat_map(|a| a.iter().flat_map(|c| c.to_le_bytes())).collect::<Vec<u8>>();
        let (mut lo, mut hi) = ([f32::MAX; 3], [f32::MIN; 3]);
        for q in &p.positions {
            for k in 0..3 {
                lo[k] = lo[k].min(q[k]);
                hi[k] = hi[k].max(q[k]);
            }
        }
        let vp = push(&mut bin, &f3(&p.positions), 34962);
        accessors.push(json!({"bufferView": vp, "componentType": 5126, "count": p.positions.len(), "type": "VEC3",
            "min": lo, "max": hi}));
        let pos = accessors.len() - 1;
        let vn = push(&mut bin, &f3(&p.normals), 34962);
        accessors.push(json!({"bufferView": vn, "componentType": 5126, "count": p.normals.len(), "type": "VEC3"}));
        let nrm = accessors.len() - 1;
        let uv: Vec<u8> = p.uvs.iter().flat_map(|a| a.iter().flat_map(|c| c.to_le_bytes())).collect();
        let vu = push(&mut bin, &uv, 34962);
        accessors.push(json!({"bufferView": vu, "componentType": 5126, "count": p.uvs.len(), "type": "VEC2"}));
        let tex = accessors.len() - 1;
        let idx: Vec<u8> = p.indices.iter().flat_map(|i| i.to_le_bytes()).collect();
        let vi = push(&mut bin, &idx, 34963);
        accessors.push(json!({"bufferView": vi, "componentType": 5125, "count": p.indices.len(), "type": "SCALAR"}));
        let ind = accessors.len() - 1;
        let mut prim = json!({"attributes": {"POSITION": pos, "NORMAL": nrm, "TEXCOORD_0": tex}, "indices": ind,
            "extras": {"shape": p.name}});
        if p.material < m.materials.len() {
            prim["material"] = json!(p.material);
        }
        prims.push(prim);
    }
    // the materials, their textures by file
    let mut images: Vec<String> = Vec::new();
    let image_of = |t: &str, images: &mut Vec<String>| -> usize {
        images.iter().position(|i| i == t).unwrap_or_else(|| {
            images.push(t.to_owned());
            images.len() - 1
        })
    };
    let materials: Vec<Value> = m
        .materials
        .iter()
        .map(|mat| {
            let mut v = json!({"name": mat.name, "extras": {"textures": mat.textures},
                "pbrMetallicRoughness": {"metallicFactor": 0.0, "roughnessFactor": 0.9}});
            if let Some(alb) = mat.albedo() {
                v["pbrMetallicRoughness"]["baseColorTexture"] = json!({"index": image_of(alb, &mut images)});
                v["extras"]["game_texture"] = json!(alb);
            }
            // (the game's normal maps hold two channels, x and y: a glTF normal map wants three, so it is named in
            // extras only, for the Blender materials to rebuild z from)
            if let Some(n) = mat.normal() {
                v["extras"]["normal"] = json!(n);
            }
            v
        })
        .collect();
    let doc = json!({
        "asset": {"version": "2.0", "generator": "Longshot.exe mod catalog (made of your own game's model: never ship it)"},
        "scene": 0,
        "scenes": [{"nodes": [0]}],
        "nodes": [{"name": name, "extras": {"catalog": 1, "actor": name}}],
        "materials": materials,
        "images": images.iter().map(|t| json!({"uri": format!("../textures/{t}.png"), "name": t})).collect::<Vec<_>>(),
        "textures": (0..images.len()).map(|i| json!({"source": i, "sampler": 0})).collect::<Vec<_>>(),
        "samplers": [{"wrapS": 10497, "wrapT": 10497}],
        "accessors": accessors,
        "bufferViews": views,
        "buffers": [{"byteLength": bin.len()}],
    });
    // (a model with no drawn shape, only effect shells, is a node with no mesh: glTF wants a mesh's primitives)
    let mut doc = doc;
    if !prims.is_empty() {
        doc["nodes"][0]["mesh"] = json!(0);
        doc["meshes"] = json!([{"name": name, "primitives": prims}]);
    }
    let mut text = serde_json::to_vec(&doc).unwrap_or_default();
    while !text.len().is_multiple_of(4) {
        text.push(b' ');
    }
    while !bin.len().is_multiple_of(4) {
        bin.push(0);
    }
    let total = 12 + 8 + text.len() + 8 + bin.len();
    let mut out = Vec::with_capacity(total);
    out.extend_from_slice(b"glTF");
    out.extend_from_slice(&2u32.to_le_bytes());
    out.extend_from_slice(&(total as u32).to_le_bytes());
    out.extend_from_slice(&(text.len() as u32).to_le_bytes());
    out.extend_from_slice(b"JSON");
    out.extend_from_slice(&text);
    out.extend_from_slice(&(bin.len() as u32).to_le_bytes());
    out.extend_from_slice(b"BIN\0");
    out.extend_from_slice(&bin);
    out
}

/// The game's own texture decoder, from its renderer library. (The builder's one foreign call: the decoder is the
/// game's C++, loaded by name as the game's host loads it; allowed here only, for this one export.)
struct Renderer {
    _lib: libloading::Library,
    decode: unsafe extern "C" fn(u32, u32, u32, u32, *const u8, u64, *mut u8) -> i32,
}

#[allow(unsafe_code)]
impl Renderer {
    /// The renderer named, else the one beside the game: the version folder's, its parents', the builder's own folder
    /// and its `rt-*` runtimes.
    fn find(named: Option<&Path>, cx: &BuilderCx<'_>) -> Option<Self> {
        let mut places: Vec<PathBuf> = Vec::new();
        if let Some(n) = named {
            places.push(n.to_path_buf());
        }
        if let Some(v) = &cx.version_dir {
            places.extend(v.ancestors().take(4).map(|d| d.join(RENDERER)));
        }
        if let Some(exe) = std::env::current_exe().ok().and_then(|e| e.parent().map(Path::to_path_buf)) {
            places.push(exe.join(RENDERER));
            if let Ok(rd) = std::fs::read_dir(&exe) {
                let mut rts: Vec<PathBuf> = rd
                    .flatten()
                    .filter(|e| e.file_name().to_string_lossy().starts_with("rt-"))
                    .map(|e| e.path().join(RENDERER))
                    .collect();
                rts.sort();
                places.extend(rts);
            }
        }
        places.into_iter().filter(|p| p.is_file()).find_map(|p| {
            // SAFETY: the game's own renderer library, loaded for its one self-contained decode export (no init
            // runs it: gpu/vk/vk_api.h's mkwvk_texture_decode needs no Vulkan and no mkwvk_init).
            let lib = unsafe { libloading::Library::new(&p) }.ok()?;
            let decode = unsafe {
                *lib.get::<unsafe extern "C" fn(u32, u32, u32, u32, *const u8, u64, *mut u8) -> i32>(
                    b"mkwvk_texture_decode\0",
                )
                .ok()?
            };
            Some(Self { _lib: lib, decode })
        })
    }

    /// Level 0 of a BNTX texture as RGBA8 (`None`: a format the decoder does not take, or data cut short).
    fn decode(&self, format: u32, width: u32, height: u32, gobs: u32, data: &[u8]) -> Option<Vec<u8>> {
        if width == 0 || height == 0 || width > 16384 || height > 16384 {
            return None;
        }
        let mut rgba = vec![0u8; width as usize * height as usize * 4];
        // SAFETY: rgba holds width * height * 4 bytes, data its len, as the export asks.
        let r =
            unsafe { (self.decode)(format, width, height, gobs, data.as_ptr(), data.len() as u64, rgba.as_mut_ptr()) };
        (r == 1).then_some(rgba)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testing::Scratch;

    #[test]
    fn a_model_s_glb_reads_back() {
        let m = bfres_read::Model {
            materials: vec![bfres_read::Material {
                name: "Mt".into(),
                textures: vec!["Pot_Alb".into(), "Pot_Nrm".into()],
            }],
            primitives: vec![bfres_read::Primitive {
                name: "Shape".into(),
                material: 0,
                positions: vec![[0.0, 0.0, 0.0], [1.0, 0.0, 0.0], [0.0, 1.0, 0.0]],
                normals: vec![[0.0, 0.0, 1.0]; 3],
                uvs: vec![[0.0, 0.0], [1.0, 0.0], [0.0, 1.0]],
                indices: vec![0, 1, 2],
            }],
        };
        let g = glb("Obj_Pot", &m);
        let (json, bin) = content::assets::gltf::glb(&g).expect("a glb");
        let v: Value = serde_json::from_slice(json).unwrap();
        assert_eq!(v["nodes"][0]["extras"]["catalog"], 1);
        assert_eq!(v["images"][0]["uri"], "../textures/Pot_Alb.png");
        assert_eq!(v["materials"][0]["extras"]["normal"], "Pot_Nrm");
        assert_eq!(v["materials"][0]["extras"]["game_texture"], "Pot_Alb");
        assert_eq!(v["accessors"][0]["count"], 3);
        assert_eq!(bin.map_or(0, <[u8]>::len) % 4, 0);
    }

    #[test]
    fn a_map_s_folder_is_its_name_without_age_or_variant() {
        assert_eq!(map_folder("KakarikoVillage_Child"), "KakarikoVillage");
        assert_eq!(map_folder("KakarikoVillage_Adult_Alternative"), "KakarikoVillage");
        assert_eq!(map_folder("DekuTree_Child_MQ"), "DekuTree");
        assert_eq!(map_folder("GoronCity"), "GoronCity");
    }

    #[test]
    fn the_names_are_gathered_from_text_and_glb_but_not_vendor() {
        let s = Scratch::new("catalog-names");
        s.write(
            "m/data/maps/a/make.py",
            "empty(\"Rock\", actor=\"Land_Goron_Prop_A_75\")\ngame_material(\"x\", \"CmnTex_Rock_A_Alb\")",
        );
        s.write("m/vendor/x.js", "Obj_Vendor_Only_A");
        s.write("m/src/a.ts", "const look = \"Npc_Goron_GON_001\";");
        let mut w = BTreeSet::new();
        gather(&s.path().join("m"), 0, &mut w);
        assert!(
            w.contains("Land_Goron_Prop_A_75") && w.contains("CmnTex_Rock_A_Alb") && w.contains("Npc_Goron_GON_001")
        );
        assert!(!w.contains("Obj_Vendor_Only_A"));
    }

    /// A made-up game with one map: a character placed with a link to its anchor and a rail it walks, its variant
    /// sharing its schedule file, and the schedule (a default of a place and a walk, a story state under a flag). No
    /// real game's names or bytes.
    fn fake_village(v: &Scratch) {
        use content::byml::{Dict, Document, Node};
        let s = |t: &str| Node::String(t.as_bytes().to_vec());
        let dict = |e: Vec<(&str, Node)>| {
            Node::Dict(
                Dict::from_entries(e.into_iter().map(|(k, v)| (k.as_bytes().to_vec(), v)).collect()).expect("dict"),
            )
        };
        let byml =
            |root: Node| Document { big_endian: false, version: 7, root: Some(root) }.write().expect("a document");
        let zs = |b: &[u8]| build_assets::zs::compress(b);
        let h = |n: &str| Node::UInt(content::patch::flag_hash(n.as_bytes()));
        let at = |x: f32, z: f32| Node::Array(vec![Node::Float(x), Node::Float(0.0), Node::Float(z)]);
        let rows = |ids: &[&str]| byml(Node::Array(ids.iter().map(|i| dict(vec![("__RowId", s(i))])).collect()));
        v.write(
            "romfs/RSDB/ActorInfo.Product.110.rstbl.byml.zs",
            zs(&rows(&["Npc_Fake_Child", "Npc_Fake_Child_Later", "Npc_Other_Child", "AnchorAction1"])),
        );
        let map = dict(vec![
            (
                "Actors",
                Node::Array(vec![
                    dict(vec![
                        ("Gyaml", s("Npc_Fake_Child")),
                        ("Hash", Node::UInt64(0x00a1)),
                        ("Translate", at(1.0, 2.0)),
                        (
                            "Links",
                            Node::Array(vec![dict(vec![
                                ("Dst", Node::UInt64(0x00b1)),
                                ("Gyaml", s("Reference")),
                                ("Name", s("Reference")),
                                ("Src", Node::UInt64(0x00a1)),
                            ])]),
                        ),
                        (
                            "Rails",
                            Node::Array(vec![dict(vec![
                                ("Dst", Node::UInt64(0x00c1)),
                                ("Gyaml", s("Reference")),
                                ("Name", s("Reference")),
                            ])]),
                        ),
                    ]),
                    dict(vec![
                        ("Gyaml", s("AnchorAction1")),
                        ("Hash", Node::UInt64(0x00b1)),
                        ("Translate", at(5.0, 6.0)),
                    ]),
                ]),
            ),
            (
                "Rails",
                Node::Array(vec![dict(vec![
                    ("Gyaml", s("Guide")),
                    ("Hash", Node::UInt64(0x00c1)),
                    ("IsClosed", Node::Bool(true)),
                    (
                        "Points",
                        Node::Array(vec![
                            dict(vec![("Hash", Node::UInt64(0x00d1)), ("Translate", at(0.0, 0.0))]),
                            dict(vec![("Hash", Node::UInt64(0x00d2)), ("Translate", at(4.0, 0.0))]),
                            dict(vec![("Hash", Node::UInt64(0x00d3)), ("Translate", at(4.0, 4.0))]),
                        ]),
                    ),
                ])]),
            ),
        ]);
        v.write("romfs/Banc/FakeVillage/FakeVillage_Child_Static.bcett.byml.zs", zs(&byml(map)));
        // (each actor's pack names its schedule file: the character and its variant the same one, the other its own)
        let file = "Component/AIScheduleParam/Npc_Fake_Child.game__component__AIScheduleParam.bgyml";
        for (actor, sched) in [
            ("Npc_Fake_Child", file),
            ("Npc_Fake_Child_Later", file),
            ("Npc_Other_Child", "Component/AIScheduleParam/Other.bgyml"),
        ] {
            let param = byml(dict(vec![("Components", dict(vec![("AIScheduleRef", s(sched))]))]));
            let member = format!("Actor/{actor}.engine__actor__ActorParam.bgyml");
            let pack = content::sarc::build(&[(member.as_str(), param.as_slice())]).expect("a pack");
            v.write(&format!("romfs/Pack/Actor/{actor}.pack.zs"), zs(&pack));
        }
        let talk = |row: &str| {
            dict(vec![
                ("$type", s("game__aischedule__OnPlayerTalk")),
                ("EventName", s(&format!("Work/Event/EventSetting/{row}.engine__event__EventSettingParam.gyml"))),
            ])
        };
        let row = |div: &str, kind: Option<&str>, hour: i32, minutes: Option<i32>, arrival: Option<&str>| {
            let mut e = vec![("ActionTimeDivision", h(div)), ("StartTime", Node::Int(hour))];
            if let Some(k) = kind {
                e.push(("ActionType", h(k)));
            }
            if let Some(m) = minutes {
                e.push(("StartTime_Minutes", Node::Int(m)));
            }
            e.push(("Setting", dict(arrival.map(|a| vec![("ArrivalAS", s(a))]).unwrap_or_default())));
            dict(e)
        };
        let schedule = dict(vec![
            (
                "DefaultSchedule",
                dict(vec![
                    (
                        "ActionSchedule",
                        Node::Array(vec![
                            row("Free", Some("Action1"), 6, Some(30), Some("Act_Fake")),
                            row("Free", Some("Wander1"), 18, None, None),
                        ]),
                    ),
                    (
                        "EventEntry",
                        Node::Array(vec![
                            talk("Npc_Fake_Child_D_T"),
                            dict(vec![
                                ("$type", s("game__aischedule__OnNearPlayer")),
                                (
                                    "EventName",
                                    s(
                                        "Work/Event/EventSetting/Npc_Fake_Child_Near.engine__event__EventSettingParam.gyml",
                                    ),
                                ),
                            ]),
                        ]),
                    ),
                ]),
            ),
            (
                "ConditionalSchedule",
                Node::Array(vec![dict(vec![
                    ("ConditionFlag", s("Fake_StoryStep")),
                    ("IsReverseCondition", Node::Bool(true)),
                    ("ActionSchedule", Node::Array(vec![row("Always", None, 0, None, None)])),
                    ("EventEntry", Node::Array(vec![talk("Npc_Fake_Child_Story")])),
                ])]),
            ),
        ]);
        v.write(&format!("romfs/{file}"), byml(schedule));
    }

    #[test]
    fn a_map_s_characters_are_written_with_their_schedules_links_and_rails() {
        let v = Scratch::new("catalog-village");
        fake_village(&v);
        v.write(
            "m/mod.toml",
            crate::testing::toml_of(r#"{"id": "me/m", "name": "M", "version": "1.0.0", "api": "0.1"}"#),
        );
        let mut b = crate::testing::FakeBuilder::new("catalog-village");
        b.version_dir = Some(v.path().to_path_buf());
        let out = v.path().join("out");
        let m = v.path().join("m");
        let (r, text) =
            b.run(&["catalog", &m.to_string_lossy(), "--out", &out.to_string_lossy(), "--maps", "FakeVillage_Child"]);
        assert!(r.is_ok(), "{text}");
        let read =
            |rel: &str| -> Value { serde_json::from_slice(&std::fs::read(out.join(rel)).expect(rel)).expect("JSON") };
        let map = read("game/maps/FakeVillage_Child.json");
        let p = &map["placements"][0];
        assert_eq!(p["actor"], "Npc_Fake_Child");
        assert_eq!(p["links"], json!([{"to": "0x00000000000000b1", "name": "Reference"}]), "its anchor");
        assert_eq!(p["rails"], json!(["0x00000000000000c1"]), "the rail it walks");
        assert_eq!(map["placements"][1]["links"], json!([]));
        assert_eq!(
            map["rails"],
            json!([{"hash": "0x00000000000000c1", "layer": "static", "closed": true, "points": [[0.0, 0.0, 0.0], [4.0, 0.0, 0.0], [4.0, 0.0, 4.0]]}])
        );
        let c = read("game/characters/Npc_Fake_Child.json");
        assert_eq!(c["notice"], crate::gamedata::NOTICE, "made of the player's game: marked");
        assert_eq!(c["file"], "Component/AIScheduleParam/Npc_Fake_Child.game__component__AIScheduleParam.bgyml");
        assert_eq!(
            c["shares"],
            json!(["Npc_Fake_Child", "Npc_Fake_Child_Later"]),
            "its variant shares its file, the other does not"
        );
        let d = &c["schedules"][0];
        assert_eq!((&d["state"], &d["condition"], &d["reverse"]), (&json!("default"), &Value::Null, &json!(false)));
        assert_eq!(
            d["rows"],
            json!([
                {"division": "Free", "kind": "Action1", "start": "6:30", "arrival": "Act_Fake"},
                {"division": "Free", "kind": "Wander1", "start": "18:00", "arrival": null}
            ])
        );
        assert_eq!(
            d["events"],
            json!([{"type": "OnPlayerTalk", "row": "Npc_Fake_Child_D_T"}, {"type": "OnNearPlayer", "row": "Npc_Fake_Child_Near"}])
        );
        let story = &c["schedules"][1];
        assert_eq!(
            (&story["state"], &story["condition"], &story["reverse"]),
            (&json!(0), &json!("Fake_StoryStep"), &json!(true))
        );
        assert_eq!(
            story["rows"],
            json!([{"division": "Always", "kind": null, "start": null, "arrival": null}]),
            "it stands where it is placed"
        );
        assert_eq!(story["events"][0]["row"], "Npc_Fake_Child_Story");
        let index = read("index.json");
        assert_eq!(index["characters"]["Npc_Fake_Child"], "game/characters/Npc_Fake_Child.json");
        assert!(!out.join("game/characters/AnchorAction1.json").exists(), "an anchor is no character");
    }

    #[test]
    fn a_schedule_s_hashes_are_read_by_their_names() {
        let h = |n: &str| content::patch::flag_hash(n.as_bytes());
        assert_eq!(schedule_name(h("Noon")), "Noon");
        assert_eq!(schedule_name(h("Action9")), "Action9");
        assert_eq!(schedule_name(h("Wander2")), "Wander2");
        assert_eq!(schedule_name(0x1234_5678), "0x12345678", "a name not known: its hash");
        assert_eq!(
            event_row(&json!("Work/Event/EventSetting/Npc_A_D_T.engine__event__EventSettingParam.gyml")),
            json!("Npc_A_D_T")
        );
        assert_eq!(hash_of(&json!("12165388530348294305")), Some(12_165_388_530_348_294_305));
        assert_eq!(hash_of(&json!("0x00a1")), Some(0xa1));
    }

    /// A meeting's `TargetAction` is a list of action hashes in the game's schedules (an `OnActorGathering` entry:
    /// `[Action5]`), each read by its name.
    #[test]
    fn a_meeting_s_target_actions_are_read_by_their_names() {
        let h = |n: &str| u64::from(content::patch::flag_hash(n.as_bytes()));
        let schedule = json!({"EventEntry": [{
            "$type": "game__aischedule__OnActorGathering",
            "TalkEventName": "Work/Event/EventSetting/Npc_A_GT.engine__event__EventSettingParam.gyml",
            "NearEventName": "Work/Event/EventSetting/Npc_A_GN.engine__event__EventSettingParam.gyml",
            "TargetAction": [h("Action5"), h("Wander1")],
            "TargetActor": "Npc_B",
        }]});
        let ev = &schedule_json(&schedule, json!("default"))["events"][0];
        assert_eq!(ev["type"], "OnActorGathering");
        assert_eq!(ev["targetAction"], json!(["Action5", "Wander1"]), "each of the list's, by its name");
        assert_eq!(ev["targetActor"], "Npc_B");
    }
}
