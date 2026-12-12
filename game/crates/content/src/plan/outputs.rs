//! The files the content stage makes of a mod's declarations ([`Content::outputs`]), byte for byte the C's
//! (`mod_content_outputs` and its writers in `host/mod_content.c`): the fake game and the vectors expect them so.

use std::f64::consts::PI;

use super::curve;
use super::declare::navmesh_carrier_id;
use super::declare::{
    Action, TABLES, anim_file, anim_last, hex_color, icon_file, model_texture_file, own_actor, own_place, path_closed,
    path_files, path_knots, path_stops, place_file, ref_stem, routine_actions, schedule_file, skin_file, skin_format,
    texture_name_of,
};
use super::raw::Src;
use super::{
    Content, Decl, Kind, WAIT_FRAMES, anchor_hash, count, navmesh_shape, path_hash, path_point_hash, place_hash,
    str_field,
};
use crate::byml::{Dict, Document, Node};
use crate::json::Json;
use crate::phive::{Placed, Solid, Water, static_compound};

/// The game's water plane a map's water is drawn by, unless it names another: its model (`Land_WaterPlane_A_01`) 10 m
/// a side at scale 1 (its bounds ±5 m, flat).
const WATER_PLANE: &str = "Obj_WaterPlane_A_01";
/// See [`WATER_PLANE`].
const WATER_PLANE_SIZE: f64 = 10.0;

/// A map actor's flag's reset when it names none: the game's Gold Skulltulas' (`ResetTypeValue` 24).
const MAP_FLAG_RESET: u32 = 24;

/// The keys of a game map's parameters that make its sky, light and weather (its environment set, its clouds, its
/// air's effects): what a map's `sky` copies from the game map it names. The others (its height map, its foliage, its
/// location) are of that map's own ground, and its world manager (`WorldMgrName`), which [`world_of`] makes the map's
/// own: the field's as it is lit the game's actors white (2026-12-01), its palettes' sky light meant for baked probes
/// a mod's map has not.
const SKY_KEYS: [&str; 3] = ["EnvSetName", "CloudEnvType", "EnvEffectType"];

/// The sky keys ([`SKY_KEYS`]) of game map `sky`'s parameters, as the player's game has them; none from a stand-in
/// with no game files (`mod test`'s fake game).
fn sky_of(g: &Game<'_>, sky: &str) -> Result<Vec<(&'static str, Node)>, String> {
    let path = format!("Banc/GameBancParam/{sky}.game__banc__GameBancParam.bgyml");
    let Some(bytes) = g.files.and_then(|f| f.file(&path)) else {
        if g.files.is_some_and(|f| f.reads_files()) {
            return Err(format!("the game has no {path}"));
        }
        return Ok(Vec::new());
    };
    let root = Document::read(&bytes).map_err(|e| format!("{path} cannot be read: {e}"))?.root;
    let Some(root) = root.filter(|r| r.as_dict().is_some()) else { return Err(format!("{path} is not a dictionary")) };
    let keys: Vec<(&'static str, Node)> =
        SKY_KEYS.iter().filter_map(|&k| root.get(k).map(|v| (k, v.clone()))).collect();
    if keys.is_empty() {
        return Err(format!("{path} names no sky ({})", SKY_KEYS.join(", ")));
    }
    Ok(keys)
}

/// A made file: its romfs path and bytes.
type MadeFile = (String, Vec<u8>);

/// A map's turf ([`crate::foliage`]): the files of its own foliage scene (romfs paths and bytes, the placement to be
/// compressed), made of the game scene `from` names: its settings with its turf alone on, its samples' bytes and its
/// file's floats, over `areas` laid on the map's solids' tops; none from a stand-in with no game files.
fn turf_of(
    g: &Game<'_>,
    turf: &Json,
    map_json: &Json,
    map: &str,
    word: &str,
    seed: u64,
) -> Result<Option<Vec<MadeFile>>, String> {
    use crate::foliage::{Area, Turf, folder_of, make};
    let Some(files) = g.files.filter(|f| f.reads_files()) else { return Ok(None) };
    let from = str_field(turf, "from").unwrap_or("HyruleField_Child");
    let scene_path = format!("Foliage/ResFoliageScene/{from}.game__foliage__ResFoliageScene.bgyml");
    let scene = files
        .file(&scene_path)
        .and_then(|b| Document::read(&b).ok())
        .ok_or_else(|| format!("the game has no foliage scene {from} ({scene_path})"))?;
    let placement = format!("Foliage/Placement/Scene/{}/{from}.{from}.Turf.flnt.zs", folder_of(from));
    let game = files
        .file(&placement)
        .and_then(|b| Turf::read(&b))
        .ok_or_else(|| format!("the game has no turf placement of {from} this reads ({placement})"))?;
    let list_path = "Foliage/ResTurfList/Default.game__foliage__ResTurfList.bgyml";
    let list: Vec<String> = files
        .file(list_path)
        .and_then(|b| Document::read(&b).ok()?.root)
        .and_then(|r| {
            r.get("TurfList")
                .and_then(Node::as_array)
                .map(|l| l.iter().filter_map(Node::text).map(str::to_owned).collect())
        })
        .ok_or_else(|| format!("the game has no turf list ({list_path})"))?;
    let mut areas = Vec::new();
    for (k, a) in turf.get("areas").and_then(Json::as_array).unwrap_or_default().iter().enumerate() {
        let kind = str_field(a, "kind").unwrap_or("Default");
        let index = list
            .iter()
            .position(|t| t.ends_with(&format!("/{kind}.game__foliage__ResTurf.gyml")))
            .ok_or_else(|| format!("areas[{k}]: the game has no turf kind {kind}"))?;
        let size = a.get("size").and_then(Json::as_array).unwrap_or_default();
        let w = |i: usize| size.get(i).and_then(Json::as_f64).unwrap_or(0.0);
        areas.push(Area {
            centre: floats(a.get("position")),
            size: [w(0), w(1)],
            turn: a.get("turn").and_then(Json::as_f64).unwrap_or(0.0).to_radians(),
            kind: index as u8,
        });
    }
    // (the ground: the highest top of the map's solids over a spot, within 2 m above an area's height and 8 m below)
    let solids: Vec<Solid> = map_json
        .get("solids")
        .and_then(Json::as_array)
        .unwrap_or_default()
        .iter()
        .map(|b| {
            Solid::ground(
                floats(b.get("position")),
                floats(b.get("size")),
                b.get("turn").and_then(Json::as_f64).unwrap_or(0.0).to_radians(),
            )
        })
        .collect();
    let ground = |x: f64, z: f64, near: f64| -> Option<f64> {
        solids
            .iter()
            .filter(|s| {
                let (sin, cos) = s.turn.sin_cos();
                let (dx, dz) = (x - s.centre[0], z - s.centre[2]);
                let (lx, lz) = (dx * cos - dz * sin, dx * sin + dz * cos);
                lx.abs() <= s.size[0] / 2.0 && lz.abs() <= s.size[2] / 2.0
            })
            .map(|s| s.centre[1] + s.size[1] / 2.0)
            .filter(|top| (near - 8.0..=near + 2.0).contains(top))
            .reduce(f64::max)
    };
    let made = make(&game, &areas, ground, seed).map_err(|e| e.to_string())?;
    // (the scene: the game's, its turf alone on)
    let Some(mut root) = scene.root.filter(|r| r.as_dict().is_some()) else {
        return Err(format!("{scene_path} is not a dictionary"));
    };
    if let Node::Dict(d) = &mut root {
        for key in [
            "IsEnableForest",
            "IsEnableMoss",
            "IsEnableStone",
            "IsEnableUndergrowth4",
            "IsEnableUndergrowth8",
            "IsEnableFrost",
            "IsExistLakeHylia",
        ] {
            d.set(key, Node::Bool(false));
        }
        d.set("IsEnableTurf", Node::Bool(true));
    }
    let scene_out = Document { root: Some(root), ..scene };
    Ok(Some(vec![
        (
            format!("Foliage/ResFoliageScene/{map}.game__foliage__ResFoliageScene.bgyml"),
            scene_out.write().map_err(|e| format!("its scene cannot be written: {e}"))?,
        ),
        (format!("Foliage/Placement/Scene/{word}/{map}.{map}.Turf.flnt.zs"), made.write()),
    ]))
}

/// How much of a palette's sky light (`BgDifIntensity`, the diffuse light the sky gives the game's actors) a map's own
/// world gives them: the game's maps scale it by their baked probes (how much sky a spot sees: none from below, little
/// under a roof), which a mod's map has not, so the actors took the whole sky from every side: lit white and green at
/// noon (2026-12-01, again 2026-12-06). A quarter of it lit the smith in Emberfall at noon as the game's own outdoor
/// maps light theirs, dark at night (measured in the dev game: 0 left them lit by the sun alone, 1 white).
const SKY_DIFFUSE: f64 = 0.25;

/// How much of a palette's caustics (`CausticsIntensity`, the light the water's surface throws on what is under it) a
/// map's own world keeps: a field's are a million at noon, made for its baked light, and on a mod's map they lit
/// everything under its water white, yellow and red, flickering (Link and the rupees in the Ember Mine's pool,
/// 2026-12-08). A ten-thousandth of it (a hundred at noon, as the game's water dungeons have) showed the water's light on
/// Link without burning him out (measured in the dev game: 1000 burned his hands white, 0 left no caustics).
const CAUSTICS: f64 = 0.0001;

/// A map's world of the day: its world manager's name and its files (romfs paths and their documents).
type World = (String, Vec<(String, Node)>);

/// The world a map's sky makes when the game map it names has a world of the day (its world manager's time tables of
/// palettes: a field's, its sun and moon going round): the map's own world manager over that one, whose time tables
/// are the game's own with each palette the game's but for its sky light ([`SKY_DIFFUSE`]) and its caustics
/// ([`CAUSTICS`]). Its files (romfs paths
/// and their documents) and its world manager's name for the map's parameters; none when the named map's world has
/// no time tables (a dungeon's fixed palette: the base's world stays, as before) or the game has no such files.
fn world_of(g: &Game<'_>, sky: &str, map: &str) -> Result<Option<World>, String> {
    let Some(files) = g.files.filter(|f| f.reads_files()) else { return Ok(None) };
    let read = |path: &str| -> Option<Node> { Document::read(&files.file(path)?).ok()?.root };
    let param = read(&format!("Banc/GameBancParam/{sky}.game__banc__GameBancParam.bgyml"))
        .ok_or_else(|| format!("the game has no parameters of {sky}"))?;
    let Some(world) = param.get("WorldMgrName").and_then(Node::text).map(str::to_owned) else { return Ok(None) };
    // (the palettes and their time tables are the EnvPalette pack's; a world manager is a file of its own)
    let pack = files.file("Pack/EnvPalette.pack.zs").unwrap_or_default();
    let members: std::collections::HashMap<Vec<u8>, Vec<u8>> = crate::sarc::members(&pack)
        .map(|m| m.into_iter().map(|m| (m.name.to_vec(), m.data.to_vec())).collect())
        .unwrap_or_default();
    // (a "Work/<path>.gyml" name's document: the file "<path>.bgyml", loose or in the pack)
    let doc = |work: &str| -> Option<Node> {
        let path = format!("{}.bgyml", work.strip_prefix("Work/")?.strip_suffix(".gyml")?);
        match members.get(path.as_bytes()) {
            Some(b) => Document::read(b).ok()?.root,
            None => read(&path),
        }
    };
    // (a key as the document gives it or, failing that, its parents)
    let inherited = |work: &str, key: &str| -> Option<Node> {
        let mut at = Some(work.to_owned());
        for _ in 0..16 {
            let d = doc(at.as_deref()?)?;
            if let Some(v) = d.get(key) {
                return Some(v.clone());
            }
            at = d.get("$parent").and_then(Node::text).map(str::to_owned);
        }
        None
    };
    let work_of = |path: &str| format!("Work/{}", path.replace(".bgyml", ".gyml"));
    let mut out: Vec<(String, Node)> = Vec::new();
    let mut own_world = Dict::new();
    own_world.insert("$parent", Node::String(world.clone().into_bytes()));
    let mut made_any = false;
    for kind in ["BasePalette_Bluesky", "BasePalette_Cloudy"] {
        let Some(table) = inherited(&world, kind).and_then(|n| n.text().map(str::to_owned)).filter(|t| !t.is_empty())
        else {
            continue;
        };
        let mut t = doc(&table).ok_or_else(|| format!("the game has no {table}"))?;
        let entries =
            t.get_mut("TimeTableArray").and_then(Node::as_array_mut).ok_or_else(|| format!("{table} has no times"))?;
        for e in entries.iter_mut() {
            let Some(palette) = e.get("EnvPalette").and_then(Node::text).map(str::to_owned) else { continue };
            let base = palette.rsplit('/').next().unwrap_or_default().split('.').next().unwrap_or_default().to_owned();
            let path = format!("WorldMgr/ResEnvPalette/{map}_{base}.game__wm__ResEnvPalette.bgyml");
            if !out.iter().any(|(p, _)| *p == path) {
                let mut own = Dict::new();
                own.insert("$parent", Node::String(palette.clone().into_bytes()));
                if let Some(sky_light) = inherited(&palette, "BgDifIntensity").and_then(|n| n.as_f64()) {
                    own.insert("BgDifIntensity", Node::Float((sky_light * SKY_DIFFUSE) as f32));
                }
                if let Some(caustics) = inherited(&palette, "CausticsIntensity").and_then(|n| n.as_f64()) {
                    own.insert("CausticsIntensity", Node::Float((caustics * CAUSTICS) as f32));
                }
                out.push((path.clone(), Node::Dict(own)));
            }
            if let Some(d) = e.as_dict_mut() {
                d.set("EnvPalette", Node::String(work_of(&path).into_bytes()));
            }
        }
        let suffix = kind.trim_start_matches("BasePalette_");
        let path = format!("WorldMgr/ResEnvPaletteTimeTable/{map}_{suffix}.game__wm__ResEnvPaletteTimeTable.bgyml");
        out.push((path.clone(), t));
        own_world.insert(kind, Node::String(work_of(&path).into_bytes()));
        made_any = true;
    }
    if !made_any {
        return Ok(None);
    }
    // (a world's palettes by a flag of the game's (Hyrule Field's change of sky) are its own maps': left out)
    if inherited(&world, "ConditionEnvTimePalette").is_some() {
        own_world.insert("ConditionEnvTimePalette", Node::Array(Vec::new()));
    }
    let path = format!("WorldMgr/WorldParam/{map}.game__wm__WorldParam.bgyml");
    let name = work_of(&path);
    out.push((path, Node::Dict(own_world)));
    Ok(Some((name, out)))
}

/// Metres a map's navmesh carrier stands below its lowest ground: its model (the paddle ship's, some 36 m high) out of
/// sight.
const NAVMESH_DEPTH: f64 = 60.0;

/// The properties of a map's navmesh source: its walkable ground, and what it leaves out (the game's
/// `DontGenerateNavMesh` preset, read from the player's game's physics settings; none in a stand-in without it).
fn navmesh_surfaces(g: &Game<'_>) -> [crate::phive::shapes::Surface; 2] {
    let ground = crate::phive::shapes::Surface { layers: 0, sublayers: 0, ..crate::phive::shapes::Surface::GROUND };
    let out = g
        .files
        .filter(|f| f.reads_files())
        .and_then(|f| crate::phive::shapes::Config::of_game(&|p| f.file(p)).ok())
        .and_then(|c| c.surface(&["DontGenerateNavMesh"]).ok())
        .map_or(ground, |s| crate::phive::shapes::Surface {
            layers: 0,
            sublayers: 0,
            tags: ground.tags | s.tags,
            ..ground
        });
    [ground, out]
}

/// What the outputs read of the player's game: the files their patches target, as this game has them, and a reader
/// of its files.
#[derive(Clone, Copy, Default)]
pub struct Game<'a> {
    /// The text archives ("Mals/USen.Product.110.sarc.zs"), in the order the texts patches are made.
    pub mals: &'a [&'a str],
    /// The actor tables' paths (`None`: the game has none, and no rows patch is made for it).
    pub actor_info: Option<&'a str>,
    /// See `actor_info`.
    pub game_actor_info: Option<&'a str>,
    /// See `actor_info`.
    pub pouch_actor_info: Option<&'a str>,
    /// The flag list ("GameData/GameDataList.Product.110.byml.zs"); `None`: no flags patch is made.
    pub game_data_list: Option<&'a str>,
    /// The pause menu's table ("UI/Pouch/PouchTable/PouchTable.game__ui__PouchTable.bgyml"); `None` none.
    pub pouch_table: Option<&'a str>,
    /// The events' table ("RSDB/EventSetting.Product.111.rstbl.byml.zs"): the flow and entry point of each event a
    /// character's schedule starts (its talk). `None`: a game character's talk is not read.
    pub event_setting: Option<&'a str>,
    /// The player's game files, `None` when there is no game to read: a modelOf declared is then the outputs' error,
    /// and so are an item's slot and a patrol.
    pub files: Option<&'a dyn GameFiles>,
}

/// The player's game, as the outputs read it.
pub trait GameFiles {
    /// A game model by the name content.modelOf was given (an actor's: its ModelInfo component's ModelProjectName and
    /// FmdbName; a model's: `"<project>.<fmdb>"`, or `"<project>"` for `<project>.<project>`), read from the player's
    /// copy; or why not (no such actor or model, an actor with no model).
    fn model_of(&self, name: &str) -> Result<GameModel, String>;
    /// A game file, decompressed, by its RomFS path; `None` when the game has none.
    fn file(&self, path: &str) -> Option<Vec<u8>>;
    /// Whether [`GameFiles::file`] reads a game's files. A stand-in without the game (the test vectors', `mod test`'s
    /// fake game) has none: a routine's placement is then taken as given, where the player's game checks it against
    /// the map's file and stops the content when the map is not there.
    fn reads_files(&self) -> bool {
        true
    }
    /// The schedule of one of the game's actors (its AISchedule component's file, found through its ActorParam's
    /// parents) as the player's copy has it; or why not (no such actor, an actor with no schedule).
    fn schedule_of(&self, actor: &str) -> Result<GameSchedule, String>;
    /// Whether one of the game's actors has a run: one of its animation files (its Animation component's
    /// `AnimationResources`) has the clip a schedule's `MovingAS: "Run"` plays ([`RUN_CLIPS`]); or why it cannot be
    /// told (no such actor).
    fn runs(&self, actor: &str) -> Result<bool, String>;
    /// The static bodies of one of the game's actors, those the game bakes into its maps' compounds, each its quads in
    /// the actor's space and what they are and hit ([`crate::phive::shapes`]); none for an actor of no such body (a
    /// box, a pot: they make their own), or why they cannot be read. A stand-in without the game has none.
    fn bodies_of(&self, _actor: &str) -> Result<Vec<crate::phive::shapes::Body>, String> {
        Ok(Vec::new())
    }
}

/// The clip a run plays: every one of the game's actors whose schedule asks for `MovingAS: "Run"` has one of these in
/// its animation files (its people `Def_Move_Run`, its animals `Move_Run`), and most of its people have neither.
pub const RUN_CLIPS: [&str; 2] = ["Def_Move_Run", "Move_Run"];

/// A game actor's schedule: its file, and what of a schedule the file has (a patch sets what is there and adds what
/// is not).
#[derive(Debug, Clone, PartialEq)]
pub struct GameSchedule {
    /// The file a patch targets: its RomFS path, or its path inside the actors' packs.
    pub file: String,
    /// Its `ConditionalSchedule`: the schedules the story's flags turn on, in the file's order, each by whether it
    /// has an `ActionSchedule`. Each has its own `EventEntry` too: what the character says in that state.
    pub conditional: Vec<bool>,
    /// It has a `DefaultSchedule`.
    pub default: bool,
    /// Its `DefaultSchedule` has an `ActionSchedule`.
    pub actions: bool,
    /// The game's actions of each schedule, the default's (empty when it has none) and then the story's in their
    /// order: what a routine's actions start their `Setting` from ([`Content::schedule_ops`]). Empty when no file was
    /// read.
    pub game_actions: Vec<Vec<GameAction>>,
    /// Which of its schedules have an `EventEntry` (what starts the character's talk): the default's first, then the
    /// story's in their order.
    pub entries: Vec<bool>,
    /// Where each schedule's talk is in its `EventEntry` (the indexes of its `OnPlayerTalk` entries, the event that
    /// starts as Link talks to the character): the default's first, then the story's in their order; empty for a
    /// schedule with no talk (its other entries, what it does as Link comes near or as it meets others, are not
    /// talks).
    pub talks: Vec<Vec<usize>>,
    /// The EventSetting rows its talks start (an `OnPlayerTalk`'s `EventName`, `Work/Event/EventSetting/<row>...`),
    /// each once, in the order of [`GameSchedule::talks`]: what [`Content::routine_schedules`] reads the character's
    /// own talk's flow by.
    pub talk_rows: Vec<String>,
}

impl GameSchedule {
    /// The schedule file an actor has when it has one of its own name, with a default schedule and none of the
    /// story's: what a game with no file to read (the fake game) takes an actor's for.
    #[must_use]
    pub fn named(actor: &str) -> GameSchedule {
        GameSchedule {
            file: format!("Component/AIScheduleParam/{actor}.game__component__AIScheduleParam.bgyml"),
            conditional: Vec::new(),
            default: true,
            actions: true,
            game_actions: Vec::new(),
            entries: vec![true],
            talks: vec![vec![0]],
            talk_rows: Vec::new(),
        }
    }

    /// A schedule as the game's file `file` has it (`root`: its document's root).
    #[must_use]
    pub fn read(file: String, root: Option<&Node>) -> GameSchedule {
        let default = root.and_then(|r| r.get("DefaultSchedule"));
        let story: &[Node] =
            root.and_then(|r| r.get("ConditionalSchedule")).and_then(Node::as_array).map_or(&[][..], Vec::as_slice);
        let actions_of = |s: Option<&Node>| -> Vec<GameAction> {
            let list = s.and_then(|s| s.get("ActionSchedule")).and_then(Node::as_array).map_or(&[][..], Vec::as_slice);
            list.iter().map(GameAction::read).collect()
        };
        let mut game_actions = vec![actions_of(default)];
        game_actions.extend(story.iter().map(|c| actions_of(Some(c))));
        let talks = |s: Option<&Node>| s.is_some_and(|s| s.get("EventEntry").is_some());
        let talk_at = |s: Option<&Node>| -> Vec<usize> {
            let list = s.and_then(|s| s.get("EventEntry")).and_then(Node::as_array).map_or(&[][..], Vec::as_slice);
            (0..list.len())
                .filter(|&k| {
                    list[k].get("$type").and_then(Node::text) == Some(ON_PLAYER_TALK_TYPE)
                        || list[k].get("$parent").and_then(Node::text) == Some(ON_PLAYER_TALK)
                })
                .collect()
        };
        let mut talk_rows: Vec<String> = Vec::new();
        for s in std::iter::once(default).chain(story.iter().map(Some)) {
            let list = s.and_then(|s| s.get("EventEntry")).and_then(Node::as_array).map_or(&[][..], Vec::as_slice);
            for k in talk_at(s) {
                let row = list[k].get("EventName").and_then(Node::text).and_then(talk_row);
                if let Some(row) = row.filter(|r| !talk_rows.iter().any(|t| t == r)) {
                    talk_rows.push(row.to_owned());
                }
            }
        }
        GameSchedule {
            talk_rows,
            conditional: story.iter().map(|c| c.get("ActionSchedule").is_some()).collect(),
            default: default.is_some(),
            actions: default.is_some_and(|d| d.get("ActionSchedule").is_some()),
            game_actions,
            entries: std::iter::once(talks(default)).chain(story.iter().map(|c| talks(Some(c)))).collect(),
            talks: std::iter::once(talk_at(default)).chain(story.iter().map(|c| talk_at(Some(c)))).collect(),
            file,
        }
    }
}

/// One of the game's schedule's actions: its kind, and its `Setting` (the character's equipment, talk turns, emotion,
/// balloons, ... while it does this).
#[derive(Debug, Clone, PartialEq)]
pub struct GameAction {
    /// Its `ActionType`, the hash of its name (`Wander1`, `Action1`, ...); 0 when it has none.
    pub kind: u32,
    /// Its `Setting`'s values that are not containers, by key, in the file's order and of the file's types.
    pub setting: Vec<(String, Node)>,
}

impl GameAction {
    fn read(action: &Node) -> GameAction {
        let kind = match action.get("ActionType") {
            Some(&Node::UInt(k)) => k,
            Some(&Node::Int(k)) => k.cast_unsigned(),
            _ => 0,
        };
        let setting = action
            .get("Setting")
            .and_then(Node::as_dict)
            .map(|d| {
                // (a key that is not UTF-8 cannot be a patch's path: it stays out, never rewritten as another)
                d.iter()
                    .filter(|(_, v)| !v.is_container())
                    .filter_map(|(k, v)| Some((std::str::from_utf8(k).ok()?.to_owned(), v.clone())))
                    .collect()
            })
            .unwrap_or_default();
        GameAction { kind, setting }
    }
}

/// A game model's names.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct GameModel {
    /// Its ModelProjectName.
    pub project: String,
    /// Its FmdbName.
    pub fmdb: String,
}

/// One output file's content.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum OutputFile {
    /// Its bytes.
    Bytes(Vec<u8>),
    /// A file to copy or make: a path in the mod's folder, or a recipe the writer makes it by (`bntx:<format>:<png>`,
    /// `bwav:<loop>:<file>`, `zs:<file>`: host/modapi/content.c's).
    Copy {
        /// The path or recipe.
        from: String,
    },
}

/// One output: its path in the stage's folder and its content.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Output {
    /// The path ("patches/rows-ActorInfo.json").
    pub path: String,
    /// What it holds.
    pub file: OutputFile,
}

/// Why the outputs could not be made (nothing is made then).
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum OutputError {
    /// The body of a game actor placed in a map could not be read from the player's game.
    #[error("the map {map}: the body of its {actor}: {why}")]
    Body {
        /// The map's game name.
        map: String,
        /// The game's actor.
        actor: String,
        /// Why.
        why: String,
    },
    /// A map's solids could not be made its collision.
    #[error("the map {map}: its solids: {why}")]
    Solids {
        /// The map's game name.
        map: String,
        /// Why.
        why: String,
    },
    /// A map has `newGame`, and the game's start graphs could not be changed to begin there.
    #[error("the map {map}: a new game cannot begin there: {why}")]
    NewGame {
        /// The map's game name.
        map: String,
        /// Why.
        why: String,
    },
    /// A map's actor has parameters a number of which fits no type of the game's.
    #[error("the map {map}: its actors[{actor}].params: {why}")]
    Params {
        /// The map's game name.
        map: String,
        /// The actor's index.
        actor: usize,
        /// Why.
        why: String,
    },
    /// An actor has `talk`, and the schedule of the actor it copies cannot be read; or a changed game actor has
    /// `talk`, and its schedule cannot be read or has no talk to take the place of.
    #[error("the actor {actor}: its talk: {why}")]
    Talk {
        /// The actor's game name.
        actor: String,
        /// Why.
        why: String,
    },
    /// A map has `sky`, and the game map it names has no parameters this reads.
    #[error("the map {map}: its sky cannot be the game map's {sky}: {why}")]
    Sky {
        /// The map's game name.
        map: String,
        /// The game map named.
        sky: String,
        /// Why.
        why: String,
    },
    /// A map has a `navmesh`, and its source cannot be made.
    #[error("the map {map}: its navmesh: {why}")]
    Navmesh {
        /// The map's game name.
        map: String,
        /// Why.
        why: String,
    },
    /// A map has `turf`, and it cannot be made of the game scene it names.
    #[error("the map {map}: its turf: {why}")]
    Turf {
        /// The map's game name.
        map: String,
        /// Why.
        why: String,
    },
    /// An item has a slot, and the game has no pause-menu table this reads.
    #[error("the slot of {item}: this game has no pause-menu table this reads ({table})")]
    NoPouchTable {
        /// The item's game name.
        item: String,
        /// The table's path (or "UI/Pouch/PouchTable" when the game names none).
        table: String,
    },
    /// No slot of the pause menu holds the actor an item's slot names.
    #[error("the slot of {item}: no slot of the pause menu holds {with}")]
    NoSlot {
        /// The item's game name.
        item: String,
        /// The actor its slot names.
        with: String,
    },
    /// A modelOf names nothing the game has.
    #[error("content.modelOf(\"{of}\"): {why}")]
    ModelOf {
        /// The name it was given.
        of: String,
        /// Why (the reader's, or "this build reads no game models").
        why: String,
    },
    /// A patrol or a schedule names a placement or an actor the game does not have so.
    #[error("content.{kind} of the placement {placement}: {why}")]
    Patrol {
        /// The declaration's kind: "patrol" or "schedule".
        kind: &'static str,
        /// The placement's id.
        placement: String,
        /// Why (the map's file has no such placement, the placement is another actor's, the actor has no schedule).
        why: String,
    },
}

impl OutputError {
    /// A stable code for the kind of error, which never changes meaning.
    #[must_use]
    pub fn code(&self) -> &'static str {
        match self {
            OutputError::NoPouchTable { .. } => "plan.no_pouch_table",
            OutputError::NoSlot { .. } => "plan.no_slot",
            OutputError::ModelOf { .. } => "plan.model_of",
            OutputError::Patrol { .. } => "plan.patrol",
            OutputError::Solids { .. } => "plan.solids",
            OutputError::Body { .. } => "plan.body",
            OutputError::NewGame { .. } => "plan.new_game",
            OutputError::Sky { .. } => "plan.sky",
            OutputError::Turf { .. } => "plan.turf",
            OutputError::Navmesh { .. } => "plan.navmesh",
            OutputError::Params { .. } => "plan.params",
            OutputError::Talk { .. } => "plan.talk",
        }
    }
}

// ---- text out

/// A file being written.
#[derive(Default)]
pub(super) struct Buf(pub(super) Vec<u8>);

impl Buf {
    pub(super) fn s(&mut self, s: &str) {
        self.0.extend_from_slice(s.as_bytes());
    }
    /// A JSON string, escaped as the C wrote them: `"` and `\` with a backslash, a line break `\n`, another control
    /// character `\u00XX`, every other byte as it is.
    pub(super) fn jstr(&mut self, s: &[u8]) {
        self.0.push(b'"');
        for &c in s {
            match c {
                b'"' | b'\\' => self.0.extend_from_slice(&[b'\\', c]),
                b'\n' => self.0.extend_from_slice(b"\\n"),
                c if c < 0x20 => self.s(&format!("\\u{c:04x}")),
                c => self.0.push(c),
            }
        }
        self.0.push(b'"');
    }
    fn js(&mut self, s: &str) {
        self.jstr(s.as_bytes());
    }
    /// The entries' separator: `"\n  "` before the first, `",\n  "` before the others.
    fn sep(&mut self, any: &mut usize, comma: &str) {
        self.s(if *any > 0 { comma } else { "" });
        *any += 1;
    }
}

/// A string as the C's JSON writer wrote it.
pub(super) fn json_str(s: &[u8]) -> String {
    let mut b = Buf::default();
    b.jstr(s);
    String::from_utf8_lossy(&b.0).into_owned()
}

/// A number as C's `%.9g` writes it: 9 significant digits, the shorter of the fixed and the exponent forms, trailing
/// zeros dropped.
fn fmt_g9(x: f64) -> String {
    if x == 0.0 {
        return if x.is_sign_negative() { "-0".to_owned() } else { "0".to_owned() };
    }
    let e = format!("{x:.8e}");
    let (mant, exp) = e.split_once('e').unwrap_or((&e, "0"));
    let exp: i32 = exp.parse().unwrap_or(0);
    let strip = |s: &str| -> String {
        if s.contains('.') { s.trim_end_matches('0').trim_end_matches('.').to_owned() } else { s.to_owned() }
    };
    if !(-4..9).contains(&exp) {
        format!("{}e{}{:02}", strip(mant), if exp < 0 { '-' } else { '+' }, exp.unsigned_abs())
    } else {
        strip(&format!("{:.*}", (8 - exp) as usize, x))
    }
}

/// A flag's op of the flags patch: its name, kind and the declaration's default, values and reset as written.
pub(super) fn flag_op(b: &mut Buf, src: Src<'_>, name: &str) {
    let d = src.json;
    b.s("{\"op\": \"add\", \"name\": ");
    b.js(name);
    b.s(", \"kind\": ");
    b.s(d.get("kind").map_or("null", |k| src.raw(k)));
    for more in ["default", "values", "reset"] {
        if let Some(v) = d.get(more) {
            b.s(&format!(", \"{more}\": "));
            b.s(src.raw(v));
        }
    }
    // ("saved": false is the session's: left out)
    if d.get("saved") == Some(&Json::Bool(true)) {
        b.s(", \"saved\": true");
    }
    b.s("}");
}

/// A language code's language: "USen" en, "CNzh" zh-Hans, "TWzh" zh-Hant, another as it is ("" past 23 bytes).
fn lang_of(code: &str) -> String {
    match code {
        "CNzh" => "zh-Hans".to_owned(),
        "TWzh" => "zh-Hant".to_owned(),
        _ if code.len() == 4 && code.is_char_boundary(2) => code[2..].to_owned(),
        _ if code.len() < 24 => code.to_owned(),
        _ => String::new(),
    }
}

/// The keys a localized text may have for an archive ("Mals/USen.Product.110.sarc.zs"), best first: its code, its
/// language, the manifest's defaultLanguage ("USen") and its language, English.
fn lang_keys(archive: &str, dflt: &str) -> [String; 5] {
    let l = super::declare::leaf(archive);
    let code = super::cut(&l[..l.find('.').unwrap_or(l.len())], 23).to_owned();
    let dflt = if dflt.len() < 24 { dflt.to_owned() } else { String::new() };
    let (code_lang, dflt_lang) = (lang_of(&code), lang_of(&dflt));
    [code, code_lang, dflt, dflt_lang, "en".to_owned()]
}

/// The text of a localized value for an archive, `None` when it has none (an object without any of its keys: its
/// first text).
fn text_for<'a>(v: Option<&'a Json>, archive: &str, dflt: &str) -> Option<&'a str> {
    let v = v?;
    if let Some(s) = v.as_str() {
        return Some(s);
    }
    let keys = lang_keys(archive, dflt);
    keys.iter().filter(|k| !k.is_empty()).find_map(|k| str_field(v, k)).or_else(|| v.as_object()?.first()?.1.as_str())
}

/// The outputs being made, and the game models the modelOfs name (read before any output is made).
struct Out<'c> {
    models: Vec<(&'c str, GameModel)>,
    /// The glTF models: each one's name and the game model it is made of (its material's).
    meshes: Vec<(&'c str, GameModel)>,
    files: Vec<Output>,
}

impl Out<'_> {
    fn emit(&mut self, path: impl Into<String>, b: Buf) {
        self.files.push(Output { path: path.into(), file: OutputFile::Bytes(b.0) });
    }
    fn copy(&mut self, path: impl Into<String>, from: impl Into<String>) {
        self.files.push(Output { path: path.into(), file: OutputFile::Copy { from: from.into() } });
    }
}

impl Content {
    /// The files made of the declarations, in the order the C made them, `plan.json` last (its presence says the
    /// outputs are whole); or why none can be made (an item's slot, a modelOf or a patrol the game lacks).
    pub fn outputs(&self, g: &Game<'_>) -> Result<Vec<Output>, OutputError> {
        // (an item of the game's given a model: the pause menu draws it as its pouch actor, which takes the model too)
        let followers = self.pouch_followers(g);
        if followers.is_empty() {
            return self.outputs_with(g, self.plan());
        }
        let mut with = self.clone();
        with.decls.extend(followers);
        with.outputs_with(g, self.plan())
    }

    /// The changed game items given a model (`model`, `mesh` or `skin`) whose pause-menu slot draws another actor (the
    /// game's PouchTable: its `PouchActorShort`): that actor changed with the same model, its own declaration's id kept
    /// (one made model for both). An actor the mod changes itself is left to it.
    fn pouch_followers(&self, g: &Game<'_>) -> Vec<Decl> {
        let looks = |e: &Decl| ["model", "mesh", "skin"].iter().any(|k| e.json.get(k).is_some());
        let items: Vec<&Decl> = self.decls.iter().filter(|e| e.kind == Kind::ChangeActor && looks(e)).collect();
        if items.is_empty() {
            return Vec::new();
        }
        let bytes = g.pouch_table.zip(g.files).and_then(|(t, f)| f.file(t));
        let Some(root) = bytes.and_then(|b| Document::read(&b).ok()).and_then(|d| d.root) else {
            return Vec::new();
        };
        let mut out: Vec<Decl> = Vec::new();
        for e in items {
            let pouch = root.as_dict().into_iter().flat_map(|d| d.iter()).find_map(|(_, arr)| {
                arr.as_array()?.iter().find_map(|slot| {
                    slot.get("Actor")?.as_array()?.iter().find_map(|a| {
                        (a.get("ActorShort").and_then(Node::as_bytes) == Some(e.name.as_bytes()))
                            .then(|| a.get("PouchActorShort").and_then(Node::as_bytes))
                            .flatten()
                    })
                })
            });
            let Some(pouch) = pouch.and_then(|p| std::str::from_utf8(p).ok()) else { continue };
            let mine =
                |n: &str| self.decls.iter().chain(out.iter()).any(|d| d.kind == Kind::ChangeActor && d.name == n);
            if pouch == e.name || mine(pouch) {
                continue;
            }
            let json = Json::Object(
                e.json
                    .as_object()
                    .unwrap_or_default()
                    .iter()
                    .filter(|(k, _)| matches!(k.as_str(), "model" | "mesh" | "skin"))
                    .cloned()
                    .collect(),
            );
            out.push(Decl { name: pouch.to_owned(), json, ..e.clone() });
        }
        out
    }

    /// [`Content::outputs`] of these declarations, `plan` the plan.json written (the mod's own declarations').
    fn outputs_with(&self, g: &Game<'_>, plan: String) -> Result<Vec<Output>, OutputError> {
        // (the pause menu's slots, the modelOfs and the patrols, read from the player's game first: one the game
        // lacks makes nothing)
        let pouch = self.pouch_patch(g)?;
        let mut routines = self.routines();
        let (schedules, copies) = self.routine_schedules(g, &mut routines)?;
        let talks = self.talk_schedules(g, &routines, &schedules)?;
        let changed_talks = self.changed_talks(g)?;
        let flag_talks = self.flag_talks(g, &changed_talks)?;
        let mut models = Vec::new();
        for e in self.decls.iter().filter(|e| e.kind == Kind::ModelOf) {
            let m = match g.files {
                Some(f) => f.model_of(&e.name),
                None => Err("this build reads no game models".to_owned()),
            };
            let m = m.map_err(|why| OutputError::ModelOf { of: e.name.clone(), why })?;
            models.push((e.name.as_str(), m));
        }
        // (the glTF models' donors, read from the player's game too; a stand-in without it takes `from` as both names)
        let mut meshes = Vec::new();
        for e in self.decls.iter().filter(|e| e.kind == Kind::Model && e.json.get("gltf").is_some()) {
            let from = str_field(&e.json, "from").unwrap_or_default();
            let m = match g.files {
                Some(f) if f.reads_files() => {
                    f.model_of(from).map_err(|why| OutputError::ModelOf { of: from.to_owned(), why })?
                }
                _ => {
                    let (p, f) = from.split_once('.').unwrap_or((from, from));
                    GameModel { project: p.to_owned(), fmdb: f.to_owned() }
                }
            };
            meshes.push((e.name.as_str(), m));
        }
        let mut o = Out { models, meshes, files: Vec::new() };
        for (path, table) in [g.actor_info, g.game_actor_info, g.pouch_actor_info].into_iter().zip(TABLES) {
            if let Some(path) = path {
                self.rows_patch(&mut o, path, table);
            }
        }
        self.texts_patches(&mut o, g);
        for (k, e) in self.decls.iter().filter(|e| e.kind == Kind::Patch).enumerate() {
            o.files.push(Output {
                path: format!("patches/patch-{k}.json"),
                file: OutputFile::Bytes(e.def.clone().into()),
            });
        }
        self.place_patches(&mut o);
        self.change_patches(&mut o);
        self.rails_patches(&mut o);
        self.anchor_patches(&mut o, &routines);
        self.walk_patches(&mut o, &routines);
        self.schedule_patches(&mut o, &routines, &schedules, &copies);
        Self::talk_copy_patches(&mut o, &routines, &schedules, &copies);
        Self::talk_patches(&mut o, &changed_talks);
        Self::flag_talk_patches(&mut o, &flag_talks);
        self.flags_patch(&mut o, g);
        self.pack_specs(&mut o, &routines, &schedules, &talks);
        self.tree_specs(&mut o);
        self.assets(&mut o);
        self.aliases(&mut o);
        self.map_outputs(&mut o, g)?;
        if let Some(p) = pouch {
            o.emit("patches/pouch.json", p);
        }
        let mut files = o.files;
        files.push(Output { path: "plan.json".to_owned(), file: OutputFile::Bytes(plan.into_bytes()) });
        Ok(files)
    }

    /// Each map's files (docs/dev/reference/content.md#maps): its row of the game's map table (a copy of its base's,
    /// its placements' file its own), its parameters (`$parent`: the base's, its baked light off), its two placement
    /// files (the actors static, the arrival points dynamic), its arrival points and its areas.
    fn map_outputs(&self, o: &mut Out<'_>, g: &Game<'_>) -> Result<(), OutputError> {
        let table = g.actor_info.map_or("RSDB/GameBancInfo.Product.111.rstbl.byml.zs".to_owned(), |a| {
            a.replace("ActorInfo", "GameBancInfo")
        });
        for (k, e) in self.decls.iter().filter(|e| e.kind == Kind::Map).enumerate() {
            let (name, word) = (e.name.as_str(), self.word.as_str());
            let base = str_field(&e.json, "base").unwrap_or_default();
            let main = format!("Work/Banc/Scene/{word}/{name}.bcett.json");
            let mut b = Buf::default();
            b.s("{\"description\": \"the content stage: a map's row\", \"target\": ");
            b.jstr(table.as_bytes());
            b.s(", \"rows\": [{\"op\": \"add\", \"key\": ");
            b.jstr(name.as_bytes());
            b.s(", \"from\": ");
            b.jstr(base.as_bytes());
            b.s(", \"set\": {\"BancMain\": ");
            b.jstr(main.as_bytes());
            b.s("}}]}\n");
            o.emit(format!("patches/map-{k}-row.json"), b);
            let starts = e.json.get("starts").and_then(Json::as_array).unwrap_or_default();
            let mut b = Buf::default();
            b.s("{\"description\": \"the content stage: a map's arrivals\", \"target\": \"Banc/BancBasedResource/StartPos.byml.zs\", \"ops\": [{\"op\": \"add\", \"path\": ");
            b.jstr(name.as_bytes());
            b.s(", \"value\": {");
            for (i, st) in starts.iter().enumerate() {
                let p = floats(st.get("position"));
                let turn = st.get("turn").and_then(Json::as_f64).unwrap_or(0.0).to_radians();
                b.s(if i > 0 { ", " } else { "" });
                b.jstr(str_field(st, "name").unwrap_or_default().as_bytes());
                b.s(&format!(
                    ": {{\"Rot\": [{:?}, {:?}, {:?}], \"Trans\": [{:?}, {:?}, {:?}]}}",
                    0.0_f64, turn, 0.0_f64, p[0], p[1], p[2]
                ));
            }
            b.s("}}]}\n");
            o.emit(format!("patches/map-{k}-starts.json"), b);
            let mut b = Buf::default();
            b.s("{\"description\": \"the content stage: a map's areas\", \"target\": \"Banc/BancBasedResource/LocationArea.byml.zs\", \"ops\": [{\"op\": \"add\", \"path\": ");
            b.jstr(name.as_bytes());
            b.s(", \"value\": {\"Dungeon\": [], \"LargeZone\": [], \"Zone\": []}}]}\n");
            o.emit(format!("patches/map-{k}-areas.json"), b);
            // (its parameters: the base's, its own placements, no baked light: the base's is of the base's own scene)
            let mut param = Dict::new();
            param.insert(
                "$parent",
                Node::String(format!("Work/Banc/GameBancParam/{base}.game__banc__GameBancParam.gyml").into_bytes()),
            );
            let mut banc = Dict::new();
            banc.insert("Main", Node::String(main.clone().into_bytes()));
            param.insert("Banc", Node::Dict(banc));
            for key in ["IsEnableBakeAO", "IsEnableBakeLight", "IsEnableBakeLightResource"] {
                param.insert(key, Node::Bool(false));
            }
            // (its clock: the hour passes there, as in the game's fields (Hyrule Field, Death Mountain Trail: neither
            // key); or time stands still, as in its dungeons (IsEnableTimerCounting false). Never a village's
            // IsSunSongMakesMiddleTime: it is what stops a village's clock (Kakariko, Kokiri Forest, Zora's Domain,
            // Goron City), the Sun's Song there turning noon and midnight; false over a base that has it. A sky that
            // follows the hour (a field's environment set) follows it)
            if let Some(clock) = e.json.get("clock").and_then(Json::as_bool) {
                param.insert("IsEnableTimerCounting", Node::Bool(clock));
                param.insert("IsSunSongMakesMiddleTime", Node::Bool(false));
            }
            if let Some(sky) = str_field(&e.json, "sky") {
                let sky_error = |why| OutputError::Sky { map: name.to_owned(), sky: sky.to_owned(), why };
                for (key, value) in sky_of(g, sky).map_err(sky_error)? {
                    param.insert(key, value);
                }
                // (a field's sky: its world of the day too, its time tables and sun and moon, the actors lit by it)
                if let Some((world, files)) = world_of(g, sky, name).map_err(sky_error)? {
                    for (path, doc) in files {
                        o.emit(format!("romfs/{path}"), byml(doc));
                    }
                    param.set("WorldMgrName", Node::String(world.into_bytes()));
                }
            }
            // (its turf: the game's short grass on its ground, a foliage scene of its own)
            if let Some(turf) = e.json.get("turf") {
                let turf_error = |why| OutputError::Turf { map: name.to_owned(), why };
                let seed = place_hash(&self.mod_id, &format!("Banc/{word}/{name}"), &format!("{}~turf", e.id));
                if let Some(files) = turf_of(g, turf, &e.json, name, word, seed).map_err(turf_error)? {
                    for (path, bytes) in files {
                        o.emit(format!("romfs/{path}"), Buf(bytes));
                    }
                    param.set(
                        "FoliageScene",
                        Node::String(
                            format!("Work/Foliage/ResFoliageScene/{name}.game__foliage__ResFoliageScene.gyml")
                                .into_bytes(),
                        ),
                    );
                }
            }
            // (its lights: the game's locational point lights, a placement of the scene's own and a setting a light)
            if let Some(lights) = e.json.get("lights").and_then(Json::as_array) {
                let dir = "System/GameGraphics";
                let mut placements = Dict::new();
                for (k, l) in lights.iter().enumerate() {
                    let num = |key: &str| l.get(key).and_then(Json::as_f64).unwrap_or(0.0) as f32;
                    let rgb = str_field(l, "color").and_then(super::declare::hex_rgb).unwrap_or([1.0; 3]);
                    let mut color = Dict::new();
                    for (c, v) in ["R", "G", "B"].iter().zip(rgb) {
                        color.insert(*c, Node::Float(v));
                    }
                    color.insert("A", Node::Float(1.0));
                    let mut set = Dict::new();
                    set.insert("Color", Node::Dict(color));
                    set.insert("Intensity", Node::Float(num("intensity")));
                    set.insert("IsUseColorTemperature", Node::Bool(false));
                    set.insert("IsEnableExposure", Node::Bool(false));
                    set.insert(
                        "SourceRadius",
                        Node::Float(l.get("radius").and_then(Json::as_f64).unwrap_or(0.2) as f32),
                    );
                    if l.get("flicker").and_then(Json::as_bool) == Some(true) {
                        set.insert("IsEnableFlickering", Node::Bool(true));
                        set.insert("FlickeringIntensityRate", Node::Float(0.2));
                        set.insert("FlickeringSpeed", Node::Float(0.08));
                    }
                    let setting = format!("{name}_{k}.game__gfx__LocationalLightPointSetting");
                    o.emit(format!("romfs/{dir}/LocationalLightPointSetting/{setting}.bgyml"), byml(Node::Dict(set)));
                    let p = l.get("position").and_then(Json::as_array).unwrap_or_default();
                    let at = |i: usize| p.get(i).and_then(Json::as_f64).unwrap_or(0.0) as f32;
                    let mut pos = Dict::new();
                    for (i, c) in ["X", "Y", "Z"].iter().enumerate() {
                        pos.insert(*c, Node::Float(at(i)));
                    }
                    let mut one = Dict::new();
                    one.insert(
                        "PointLightSetting",
                        Node::String(format!("Work/{dir}/LocationalLightPointSetting/{setting}.gyml").into_bytes()),
                    );
                    one.insert("Position", Node::Dict(pos));
                    let hash = place_hash(&self.mod_id, &format!("{dir}/{name}"), &format!("{}~light{k}", e.id));
                    one.insert("RandomHash", Node::UInt(hash as u32));
                    placements.insert(format!("Light{k:03}"), Node::Dict(one));
                }
                let mut group = Dict::new();
                group.insert("EnableGroupOffset", Node::Bool(false));
                let gh = place_hash(&self.mod_id, &format!("{dir}/{name}"), &format!("{}~lights", e.id));
                group.insert("Hash", Node::UInt(gh as u32));
                group.insert("PlacementSetting", Node::Dict(placements));
                let mut groups = Dict::new();
                groups.insert("Lamps", Node::Dict(group));
                let mut scene = Dict::new();
                scene.insert("GroupSetting", Node::Dict(groups));
                scene.insert("Hash", Node::UInt((gh >> 32) as u32));
                let placement = format!("{name}.game__gfx__LocationalLightScenePlacement");
                o.emit(format!("romfs/{dir}/LocationalLightScenePlacement/{placement}.bgyml"), byml(Node::Dict(scene)));
                param.set(
                    "LocationalLightScenePlacement",
                    Node::String(format!("Work/{dir}/LocationalLightScenePlacement/{placement}.gyml").into_bytes()),
                );
            }
            o.emit(format!("romfs/Banc/GameBancParam/{name}.game__banc__GameBancParam.bgyml"), byml(Node::Dict(param)));
            let file = format!("Banc/{word}/{name}");
            let actors = e.json.get("actors").and_then(Json::as_array).unwrap_or_default();
            // (an actor `static` is the Static file's, where the game's maps keep their scenery: its water planes)
            let (mut fixed, mut placed) = (Vec::new(), Vec::new());
            let (mut fixed_rails, mut placed_rails) = (Vec::new(), Vec::new());
            let hash_of = |i: usize| place_hash(&self.mod_id, &file, &format!("{}#{i}", e.id));
            // (the game's actors' static bodies, put where each is placed, for the map's compound: the game bakes
            // them into its maps' compounds, Static and Dynamic placements alike, and such an actor makes none of its
            // own: without them a tree or a rock of the game's is drawn and has no collision)
            // (each placed one its own actor in the compound, holding its bodies: what Link bumps into is its, as a
            // tree's he rolls into)
            let mut bodies: Vec<Placed> = Vec::new();
            let mut known: std::collections::HashMap<&str, Vec<crate::phive::shapes::Body>> = Default::default();
            for (i, a) in actors.iter().enumerate() {
                let hash = hash_of(i);
                // (an actor there only while a flag says so bakes none: its body in the compound would stay once it
                // is gone (a web burnt) and where a load leaves it out; it makes its own, or none)
                if let Some(files) = g.files.filter(|_| a.get("presence").is_none()) {
                    let kind = str_field(a, "actor").unwrap_or_default();
                    if !known.contains_key(kind) {
                        let q = files.bodies_of(kind).map_err(|why| OutputError::Body {
                            map: name.to_owned(),
                            actor: kind.to_owned(),
                            why,
                        })?;
                        known.insert(kind, q);
                    }
                    if let Some(q) = known.get(kind).filter(|q| !q.is_empty()) {
                        let at = floats(a.get("position"));
                        let rotate = a.get("rotate").map_or([0.0; 3], |r| floats(Some(r)));
                        let scale = a.get("scale").map_or([1.0; 3], |s| floats(Some(s)));
                        bodies.push(Placed { hash, bodies: q.iter().map(|b| b.placed(at, rotate, scale)).collect() });
                    }
                }
                let mut p = placement(
                    hash,
                    str_field(a, "actor").unwrap_or_default(),
                    str_field(a, "name"),
                    floats(a.get("position")),
                    a.get("rotate").map(|r| floats(Some(r))),
                    a.get("scale").map(|s| floats(Some(s))),
                );
                // (its parameters, the placement's Dynamic: typed as a patch types a new value, `45` an int and `45.0`
                // a float, or `{ value, type }`; as the game's own placements have them)
                if let Some(params) = a.get("params").filter(|p| p.as_object().is_some_and(|o| !o.is_empty())) {
                    let dynamic = crate::patch::params_of(e.raw(params).as_bytes())
                        .map_err(|why| OutputError::Params { map: name.to_owned(), actor: i, why })?;
                    if let Node::Dict(d) = &mut p {
                        d.insert("Dynamic", dynamic);
                    }
                }
                // (its links to the map's other actors, as the game's: a Gold Skulltula's Reference to the anchor it
                // drops to, a box's to the Gold Skulltula inside it)
                let links: Vec<Node> = a
                    .get("links")
                    .and_then(Json::as_array)
                    .unwrap_or_default()
                    .iter()
                    .filter_map(|l| {
                        let to = l.get("to").and_then(Json::as_f64)? as usize;
                        let kind = str_field(l, "type").unwrap_or("Reference");
                        let mut d = Dict::new();
                        d.insert("Dst", Node::UInt64(hash_of(to)));
                        d.insert("Gyaml", Node::string(kind));
                        d.insert("Name", Node::string(kind));
                        d.insert("Src", Node::UInt64(hash));
                        Some(Node::Dict(d))
                    })
                    .collect();
                if !links.is_empty()
                    && let Node::Dict(d) = &mut p
                {
                    d.insert("Links", Node::Array(links));
                }
                // (there only while its flag says so: the game's Presence, as Kakariko's water plane's; the mod's own
                // flag named as content.flag names it)
                if let Some(pr) = a.get("presence")
                    && let Some(flag) = str_field(pr, "flag").and_then(|f| crate::evfl::flag_name(&self.mod_id, f))
                    && let Node::Dict(d) = &mut p
                {
                    let mut presence = Dict::new();
                    presence.insert("FlagName", Node::String(flag.into_bytes()));
                    presence.insert("IsCheckLazy", Node::Bool(false));
                    presence.insert("IsNegation", Node::Bool(pr.get("not").and_then(Json::as_bool) == Some(true)));
                    d.insert("Presence", Node::Dict(presence));
                }
                // (the rail it moves along, as the game's bean leaf rises up its own: in the same file as it, named
                // by its Rails)
                let fixed_one = a.get("static").and_then(Json::as_bool) == Some(true);
                if let Some(points) = a.get("rail").and_then(Json::as_array).filter(|p| p.len() >= 2) {
                    let rail = place_hash(&self.mod_id, &file, &format!("{}#{i}~rail", e.id));
                    let at: Vec<[f64; 3]> = points.iter().map(|p| floats(Some(p))).collect();
                    let vec = |v: [f64; 3]| Node::Array(v.iter().map(|&x| Node::Float(x as f32)).collect());
                    let ps = at
                        .iter()
                        .enumerate()
                        .map(|(k, &t)| {
                            let mut d = Dict::new();
                            d.insert(
                                "Hash",
                                Node::UInt64(place_hash(&self.mod_id, &file, &format!("{}#{i}~rail/{k}", e.id))),
                            );
                            let gap = |o: [f64; 3]| {
                                Node::Float(((0..3).map(|j| (o[j] - t[j]).powi(2)).sum::<f64>()).sqrt() as f32)
                            };
                            if let Some(&n) = at.get(k + 1) {
                                d.insert("NextDistance", gap(n));
                            }
                            if k > 0 {
                                d.insert("PrevDistance", gap(at[k - 1]));
                            }
                            d.insert("Translate", vec(t));
                            Node::Dict(d)
                        })
                        .collect();
                    let mut r = Dict::new();
                    r.insert("Hash", Node::UInt64(rail));
                    r.insert("IsClosed", Node::Bool(false));
                    r.insert("Points", Node::Array(ps));
                    if fixed_one {
                        fixed_rails.push(Node::Dict(r))
                    } else {
                        placed_rails.push(Node::Dict(r))
                    }
                    if let Node::Dict(d) = &mut p {
                        let mut to = Dict::new();
                        to.insert("Dst", Node::UInt64(rail));
                        to.insert("Gyaml", Node::string("Reference"));
                        to.insert("Name", Node::string("Reference"));
                        d.insert("Rails", Node::Array(vec![Node::Dict(to)]));
                    }
                }
                if fixed_one { fixed.push(p) } else { placed.push(p) }
            }
            // (its AI groups: each a game logic module run over the map's actors by the names it knows them by, and
            // over the groups it holds, which are only its: the game's maps' AiGroups, in the Static file)
            let groups =
                map_groups(&e.json, hash_of, |k| place_hash(&self.mod_id, &file, &format!("{}~group#{k}", e.id)));
            // (each arrival's doorway: the game's arrival event looks for the entrance actor named as the start and
            // ends (the fade in, the HUD) only when it finds one, as at the game's own doors; its two anchors are where
            // Link walks out and where his horse waits. Walking back out leads to the same arrival. Where he walks out:
            // the start's `go`, through its doorway, as the game's maps place it (the leaving event, Dm_SY_BancChangeGo,
            // walks him there while the screen fades); without one, the arrival itself.)
            // (the mod's actors are the Dynamic file's, as the game's own scaled air walls and pots: each makes its own
            // body there; a Static actor's collision is the one the map's compound body holds for it, which a mod's
            // map has not)
            let mut doors = Vec::new();
            for st in starts {
                let n = str_field(st, "name").unwrap_or_default();
                let at = floats(st.get("position"));
                let turn = [0.0, st.get("turn").and_then(Json::as_f64).unwrap_or(0.0).to_radians(), 0.0];
                let h = |what: &str| place_hash(&self.mod_id, &file, &format!("{}@{n}/{what}", e.id));
                let go = if st.get("go").is_some() { floats(st.get("go")) } else { at };
                doors.push(placement(
                    h("go"),
                    "DestinationAnchor",
                    Some("FieldDungeonEntranceGo"),
                    go,
                    Some(turn),
                    None,
                ));
                doors.push(placement(h("horse"), "DestinationAnchor", Some("HorsePos"), at, Some(turn), None));
                doors.push(doorway(h("door"), n, name, at, turn, [h("go"), h("horse")]));
            }
            doors.extend(fixed);
            // (its water: each a game water plane placed in the Static file, as Zora's Domain's, and its box in the
            // compound under the plane's hash, from which the plane makes its body; the plane's 20 m scaled to it)
            let mut waters = Vec::new();
            for (k, w) in e.json.get("waters").and_then(Json::as_array).unwrap_or_default().iter().enumerate() {
                let hash = place_hash(&self.mod_id, &file, &format!("{}~water#{k}", e.id));
                let size = floats(w.get("size"));
                // (the game's water box is placed at its surface, its volume below it: a box's top)
                let mut at = floats(w.get("position"));
                at[1] += size[1] / 2.0;
                let turn = w.get("turn").and_then(Json::as_f64).unwrap_or(0.0).to_radians();
                let actor = str_field(w, "actor").unwrap_or(WATER_PLANE);
                let scale = size.map(|s| s / WATER_PLANE_SIZE);
                doors.push(placement(hash, actor, None, at, Some([0.0, turn, 0.0]), Some(scale)));
                waters.push(Water { at, size, turn, actor: hash });
            }
            o.emit(format!("romfs/{file}_Static.bcett.byml.zs"), banc_file_of(doors, fixed_rails, groups, &main));
            // (its navmesh: the game makes it, at the map's load, of its carrier's body, a mesh of its solids, the
            // game's actors' bodies and its own areas, the carrier out of sight under it)
            if let Some(nav) = e.json.get("navmesh") {
                let nav_error = |why| OutputError::Navmesh { map: name.to_owned(), why };
                let carrier = self
                    .decls
                    .iter()
                    .find(|d| d.kind == Kind::Actor && d.id == navmesh_carrier_id(&e.id))
                    .map(|d| d.name.clone())
                    .ok_or_else(|| nav_error("its carrier was not declared".to_owned()))?;
                let solids: Vec<(Solid, bool)> = e
                    .json
                    .get("solids")
                    .and_then(Json::as_array)
                    .unwrap_or_default()
                    .iter()
                    .map(|b| {
                        let s = Solid::ground(
                            floats(b.get("position")),
                            floats(b.get("size")),
                            b.get("turn").and_then(Json::as_f64).unwrap_or(0.0).to_radians(),
                        );
                        (s, b.get("navmesh").and_then(Json::as_bool) != Some(false))
                    })
                    .collect();
                let areas: Vec<[[f64; 3]; 3]> = nav
                    .get("areas")
                    .and_then(Json::as_array)
                    .unwrap_or_default()
                    .iter()
                    .filter_map(|t| {
                        let p = t.as_array()?;
                        Some([floats(p.first()), floats(p.get(1)), floats(p.get(2))])
                    })
                    .collect();
                let quads = crate::phive::navmesh_source(&solids, &bodies, &areas);
                if quads.is_empty() {
                    return Err(nav_error("no solid, body or area to make it of".to_owned()));
                }
                let (at, mine) = crate::phive::navmesh_carried(&quads, NAVMESH_DEPTH);
                let bytes = crate::phive::mesh_shape_file(&mine, &navmesh_surfaces(g)).map_err(nav_error)?;
                o.emit(format!("romfs/{}.Nin_Ounce_NVN2.bphsh.zs", navmesh_shape(name)), Buf(bytes));
                let hash = place_hash(&self.mod_id, &file, &format!("{}~navmesh", e.id));
                placed.push(placement(hash, &carrier, Some("NavMesh"), at, None, None));
            }
            let arrivals: Vec<Node> = starts
                .iter()
                .map(|st| {
                    let n = str_field(st, "name").unwrap_or_default();
                    let hash = place_hash(&self.mod_id, &file, &format!("{}@{n}", e.id));
                    let turn = st.get("turn").and_then(Json::as_f64).unwrap_or(0.0).to_radians();
                    placement(hash, "StartPos", Some(n), floats(st.get("position")), Some([0.0, turn, 0.0]), None)
                })
                .collect();
            let mut dynamic = arrivals;
            dynamic.extend(placed);
            o.emit(
                format!("romfs/{file}_Dynamic.bcett.byml.zs"),
                banc_file_of(dynamic, placed_rails, Vec::new(), &main),
            );
            // (its collision: the solids as the compound the game loads a map's static collision from; a map with none
            // has none, the base's being of the base's own scene)
            // (its water: boxes written in the same compound, where the game's maps keep theirs)
            // (a solid naming the game's material presets is of their surface (the game's lava, a pit's floor), read
            // from the player's game's physics settings; a stand-in without the game has none: the ground's)
            let config = g
                .files
                .filter(|f| f.reads_files())
                .and_then(|f| crate::phive::shapes::Config::of_game(&|p| f.file(p)).ok());
            let solids_error = |why| OutputError::Solids { map: name.to_owned(), why };
            let solids = e
                .json
                .get("solids")
                .and_then(Json::as_array)
                .unwrap_or_default()
                .iter()
                .map(|b| {
                    let s = Solid::ground(
                        floats(b.get("position")),
                        floats(b.get("size")),
                        b.get("turn").and_then(Json::as_f64).unwrap_or(0.0).to_radians(),
                    );
                    let presets: Vec<&str> = b
                        .get("presets")
                        .and_then(Json::as_array)
                        .unwrap_or_default()
                        .iter()
                        .filter_map(Json::as_str)
                        .collect();
                    match (&config, presets.is_empty()) {
                        (Some(c), false) => Ok(Solid { surface: c.surface(&presets)?, ..s }),
                        _ => Ok(s),
                    }
                })
                .collect::<Result<Vec<Solid>, String>>()
                .map_err(solids_error)?;
            if !solids.is_empty() || !bodies.is_empty() {
                let actor = place_hash(&self.mod_id, &file, &format!("{}/solids", e.id));
                let bytes = static_compound(name, actor, &solids, &bodies, &waters).map_err(solids_error)?;
                o.emit(format!("romfs/Phive/StaticCompoundBody/{word}/{name}.Nin_Ounce_NVN2.bphsc.zs"), Buf(bytes));
            }
            // (a new game begins in it: at the game's pick of its arrivals, or at the one it names)
            match e.json.get("newGame") {
                Some(Json::Bool(true)) => self.new_game(o, g, name, None)?,
                Some(Json::String(at)) => {
                    let start = starts.iter().find(|s| str_field(s, "name") == Some(at.as_str()));
                    let place = start.map(|s| {
                        (floats(s.get("position")), s.get("turn").and_then(Json::as_f64).unwrap_or(0.0).to_radians())
                    });
                    self.new_game(o, g, name, place)?;
                }
                _ => {}
            }
        }
        Ok(())
    }

    /// A new game's first map: the game's root sequence changed by [`crate::ainb::newgame`]. Read from the player's
    /// game; a stand-in with no game files (`mod test`'s fake game) that has not that graph makes none.
    /// `at`: the arrival point a new game begins at (its position and turn, radians), else the game's pick.
    fn new_game(
        &self,
        o: &mut Out<'_>,
        g: &Game<'_>,
        name: &str,
        at: Option<([f64; 3], f64)>,
    ) -> Result<(), OutputError> {
        use crate::ainb::newgame::{OPENING, ROOT, arrival, first_map};
        let why = |why: String| OutputError::NewGame { map: name.to_owned(), why };
        let Some(root) = g.files.and_then(|f| f.file(ROOT)) else {
            if g.files.is_some_and(|f| f.reads_files()) {
                return Err(why(format!("the game has no {ROOT}")));
            }
            return Ok(());
        };
        let root = first_map(&root, name).map_err(|e| why(format!("{ROOT}: {e}")))?;
        o.emit(format!("romfs/{ROOT}"), Buf(root));
        if let Some((place, turn)) = at {
            let opening =
                g.files.and_then(|f| f.file(OPENING)).ok_or_else(|| why(format!("the game has no {OPENING}")))?;
            let opening = arrival(&opening, place, turn).map_err(|e| why(format!("{OPENING}: {e}")))?;
            o.emit(format!("romfs/{OPENING}"), Buf(opening));
        }
        Ok(())
    }

    /// The game model a declaration's "model" names, if any: `(project, fmdb, a game model's)`.
    fn model_of_decl(&self, o: &Out<'_>, d: &Json) -> Option<(String, String, bool)> {
        let m = str_field(d, "model")?;
        if let Some((name, donor)) = o.meshes.iter().find(|(n, _)| *n == m) {
            // (a glTF model: its own project, the donor's file name)
            return Some(((*name).to_owned(), donor.fmdb.clone(), false));
        }
        Some(match o.models.iter().find(|(of, _)| *of == m) {
            Some((_, g)) => (g.project.clone(), g.fmdb.clone(), true),
            None => (m.to_owned(), m.to_owned(), false),
        })
    }

    /// The actor table's rows patch: each actor and item copying its row (and its overrides of it), each changed game
    /// actor's row's paths set.
    fn rows_patch(&self, o: &mut Out<'_>, target: &str, table: &str) {
        let mut b = Buf::default();
        let mut any = 0;
        b.s("{\"description\": \"the content stage: new actors' rows\", \"target\": ");
        b.js(target);
        b.s(", \"rows\": [");
        let actor_info = table == "ActorInfo";
        for e in &self.decls {
            let project = format!("{}_{}", self.word, e.id);
            let skin = e.json.get("skin").is_some() || e.json.get("mesh").is_some();
            let model = self.model_of_decl(o, &e.json);
            if e.kind == Kind::ChangeActor {
                // (a changed game actor: its own row's paths set, its model's names first)
                let set = e.json.get("rows").and_then(|r| r.get(table));
                let model = model.filter(|_| actor_info);
                let skin = actor_info && skin;
                let project_name = match &model {
                    Some((p, _, _)) => Some(p.as_str()),
                    None if skin => Some(project.as_str()),
                    None => None,
                };
                let fixed = [("ModelProjectName", project_name), ("FmdbName", model.as_ref().map(|m| m.1.as_str()))];
                for (field, value) in fixed {
                    let Some(value) = value else { continue };
                    b.sep(&mut any, ",");
                    b.s("\n  {\"op\": \"set\", \"key\": ");
                    b.js(&e.name);
                    b.s(&format!(", \"path\": \"{field}\", \"value\": "));
                    b.js(value);
                    b.s("}");
                }
                for (k, v) in set.and_then(Json::as_object).unwrap_or_default() {
                    // (the model's names win)
                    if ((model.is_some() || skin) && k == "ModelProjectName") || (model.is_some() && k == "FmdbName") {
                        continue;
                    }
                    b.sep(&mut any, ",");
                    b.s("\n  {\"op\": \"set\", \"key\": ");
                    b.js(&e.name);
                    b.s(", \"path\": ");
                    b.js(k);
                    b.s(", \"value\": ");
                    b.s(e.raw(v));
                    b.s("}");
                }
                continue;
            }
            if !e.kind.is_actor() {
                continue;
            }
            let pouch = table == "PouchActorInfo";
            if pouch && e.kind != Kind::Item {
                continue;
            }
            let rows = e.json.get("rows");
            let set = match e.json.get("pouch") {
                Some(p) if pouch => Some(p),
                _ => rows.and_then(|r| r.get(table)),
            };
            b.sep(&mut any, ",");
            b.s("\n  {\"op\": \"add\", \"key\": ");
            b.js(&e.name);
            b.s(", \"from\": ");
            b.js(str_field(&e.json, "from").unwrap_or_default());
            if set.is_some() || ((model.is_some() || skin) && actor_info) {
                b.s(", \"set\": {");
                let mut n = 0;
                if let (Some((p, f, _)), true) = (&model, actor_info) {
                    // (the row says the model too: its project and file)
                    b.s("\"ModelProjectName\": ");
                    b.js(p);
                    b.s(", \"FmdbName\": ");
                    b.js(f);
                    n = 2;
                } else if skin && actor_info {
                    b.s("\"ModelProjectName\": ");
                    b.js(&project);
                    n = 1;
                }
                for (k, v) in set.and_then(Json::as_object).unwrap_or_default() {
                    if model.is_some() && actor_info && (k == "ModelProjectName" || k == "FmdbName") {
                        continue;
                    }
                    if skin && actor_info && k == "ModelProjectName" {
                        continue;
                    }
                    if n > 0 {
                        b.s(", ");
                    }
                    n += 1;
                    b.js(k);
                    b.s(": ");
                    b.s(e.raw(v));
                }
                b.s("}");
            }
            b.s("}");
        }
        b.s("\n]}\n");
        if any > 0 {
            o.emit(format!("patches/rows-{table}.json"), b);
        }
    }

    /// One texts patch for each archive and message file the texts name.
    fn texts_patches(&self, o: &mut Out<'_>, g: &Game<'_>) {
        const POUCH: &str = "ActorMsg/PouchContent.msbt";
        // (the message files the texts name, the items' first, each once)
        let mut files: Vec<&str> = Vec::new();
        for e in &self.decls {
            let f = match e.kind {
                Kind::Item => Some(POUCH),
                Kind::Text => str_field(&e.json, "file"),
                Kind::Messages => Some(e.name.as_str()),
                _ => None,
            };
            if let Some(f) = f
                && !files.contains(&f)
            {
                files.push(f);
            }
        }
        for archive in g.mals {
            for (fi, file) in files.iter().enumerate() {
                let mut b = Buf::default();
                let mut any = 0;
                b.s("{\"description\": \"the content stage: texts\", \"target\": ");
                b.js(archive);
                b.s(", \"file\": ");
                b.js(file);
                // (one of the mod's own message files: made in the archive)
                if self.decls.iter().any(|e| e.kind == Kind::Messages && e.name == *file) {
                    b.s(", \"create\": true");
                }
                b.s(", \"texts\": [");
                let mut op = |b: &mut Buf, label: &str, v: Option<&Json>| {
                    if let Some(t) = text_for(v, archive, &self.lang) {
                        b.sep(&mut any, ",");
                        b.s("\n  {\"op\": \"set\", \"label\": ");
                        b.js(label);
                        b.s(", \"text\": ");
                        b.js(t);
                        b.s("}");
                    }
                };
                for e in &self.decls {
                    if e.kind == Kind::Item && *file == POUCH {
                        // (the get box shows the description after the get message: an item without one
                        // would leave it waiting for a text no file has, so its name, else its get message, stands in)
                        let name = e.json.get("name");
                        let get = e.json.get("getMessage").or(name);
                        let desc = e.json.get("description").or(name).or(get);
                        op(&mut b, &format!("{}_Name", e.name), name);
                        op(&mut b, &format!("{}_Caption", e.name), desc);
                        op(&mut b, &format!("{}_GetCaption", e.name), desc);
                        op(&mut b, &format!("{}_GetMessage", e.name), get);
                    } else if e.kind == Kind::Text && str_field(&e.json, "file") == Some(*file) {
                        op(&mut b, str_field(&e.json, "label").unwrap_or_default(), e.json.get("text"));
                    } else if e.kind == Kind::Messages && e.name == *file {
                        for (k, m) in e.json.get("labels").and_then(Json::as_object).unwrap_or_default() {
                            op(&mut b, k, Some(m));
                        }
                    }
                }
                b.s("\n]}\n");
                if any > 0 {
                    let code = &lang_keys(archive, "")[0];
                    o.emit(format!("patches/texts-{code}-{fi}.json"), b);
                }
            }
        }
    }

    /// The new placements: a patch of add ops for each map file they go into, in their order.
    fn place_patches(&self, o: &mut Out<'_>) {
        // (each map file the placements go into, once, in their order: a child's, then an adult's)
        let files_of = |e: &Decl| -> Vec<String> {
            let (age, layer) = (str_field(&e.json, "age"), str_field(&e.json, "layer"));
            let map = str_field(&e.json, "map").unwrap_or_default();
            let mut v = Vec::new();
            if age != Some("adult") {
                v.push(place_file(map, false, layer));
            }
            if age != Some("child") {
                v.push(place_file(map, true, layer));
            }
            v
        };
        let mut files: Vec<String> = Vec::new();
        for e in self.decls.iter().filter(|e| e.kind == Kind::Place) {
            for f in files_of(e) {
                if !files.contains(&f) {
                    files.push(f);
                }
            }
        }
        for (fi, file) in files.iter().enumerate() {
            let mut b = Buf::default();
            let mut any = 0;
            b.s("{\"description\": \"the content stage: placements\", \"target\": ");
            b.js(file);
            b.s(", \"placements\": [");
            for e in self.decls.iter().filter(|e| e.kind == Kind::Place && files_of(e).contains(file)) {
                let t = numbers(e.json.get("position"), 1.0, 0.0);
                let r = numbers(e.json.get("rotation"), PI / 180.0, 0.0);
                let s = numbers(e.json.get("scale"), 1.0, 1.0);
                let srt = [s[0], s[1], s[2], r[0], r[1], r[2], t[0], t[1], t[2]];
                b.sep(&mut any, ",");
                b.s(&format!(
                    "\n  {{\"op\": \"add\", \"hash\": \"0x{:016x}\", \"value\": {{\"Gyaml\": ",
                    place_hash(&self.mod_id, file, &e.id)
                ));
                b.js(str_field(&e.json, "actor").unwrap_or_default());
                b.s(&format!(", \"SRTHash\": {}, \"Translate\": {}", srt_hash(&srt), triple(&t)));
                if e.json.get("rotation").is_some() {
                    b.s(&format!(", \"Rotate\": {}", triple(&r)));
                }
                if e.json.get("scale").is_some() {
                    b.s(&format!(", \"Scale\": {}", triple(&s)));
                }
                if let Some(p) = e.json.get("params").filter(|p| count(p) > 0) {
                    b.s(", \"Dynamic\": ");
                    b.s(e.raw(p));
                }
                b.s("}}");
            }
            b.s("\n]}\n");
            if any > 0 {
                o.emit(format!("patches/place-{fi}.json"), b);
            }
        }
    }

    /// The changes of the game's placements: a patch of set ops for each map file they change, in their order.
    fn change_patches(&self, o: &mut Out<'_>) {
        let mut files: Vec<&str> = Vec::new();
        for e in self.decls.iter().filter(|e| e.kind == Kind::Change) {
            let f = str_field(&e.json, "file").unwrap_or_default();
            if !files.contains(&f) {
                files.push(f);
            }
        }
        for (fi, file) in files.iter().enumerate() {
            let mut b = Buf::default();
            let mut any = 0;
            b.s("{\"description\": \"the content stage: changed placements\", \"target\": ");
            b.js(file);
            b.s(", \"placements\": [");
            for e in self.decls.iter().filter(|e| e.kind == Kind::Change && str_field(&e.json, "file") == Some(*file)) {
                if let Some(actor) = e.json.get("actor") {
                    b.sep(&mut any, ",");
                    b.s(&format!("\n  {{\"op\": \"set\", \"hash\": \"{}\", \"path\": \"Gyaml\", \"value\": ", e.name));
                    b.s(e.raw(actor));
                    b.s("}");
                }
                for (k, v) in e.json.get("params").and_then(Json::as_object).unwrap_or_default() {
                    b.sep(&mut any, ",");
                    b.s(&format!(
                        "\n  {{\"op\": \"set\", \"hash\": \"{}\", \"path\": \"Dynamic/{k}\", \"value\": ",
                        e.name
                    ));
                    b.s(e.raw(v));
                    b.s("}");
                }
            }
            b.s("\n]}\n");
            if any > 0 {
                o.emit(format!("patches/change-{fi}.json"), b);
            }
        }
    }

    /// The mod's routines, in their order: each patrol and each schedule, with who walks it and what it does.
    fn routines(&self) -> Vec<Routine<'_>> {
        let mut out = Vec::new();
        for e in self.decls.iter().filter(|e| e.kind.is_routine()) {
            let actions = routine_actions(e.kind, &e.json);
            let rail = actions.iter().find_map(|a| a.walk);
            let file = if e.kind == Kind::Schedule {
                schedule_file(&e.json)
            } else {
                // (a patrol's: its path's, a path of one age)
                let path = rail.and_then(|r| self.decls.iter().find(|p| p.kind == Kind::Path && p.name == r));
                path.and_then(|p| path_files(&p.json).into_iter().next()).unwrap_or_default()
            };
            let placement = u64::from_str_radix(e.name.trim_start_matches("0x"), 16).unwrap_or(0);
            let actor = str_field(&e.json, "actor").unwrap_or_default();
            out.push(Routine { decl: e, actor, placement, file, rail, actions, numbers: Vec::new() });
        }
        out
    }

    /// Each routine's actor's schedule as the player's game has it, once an actor (`(the routine's index, the
    /// schedule)`: a mod's own actor's is the game actor's it copies); and each routine's placement checked against
    /// the map's file where the game has it to read (a game's placement is there, and it is the actor's).
    /// With each schedule, the numbers of its actor's places ([`shared_numbers`], set on each of its routines), the
    /// character's own talk copied to the day's actions ([`talk_copy`]), and keepTalk's refusal where it is not.
    fn routine_schedules(&self, g: &Game<'_>, routines: &mut [Routine<'_>]) -> Result<RoutineSchedules, OutputError> {
        let mut out: Vec<(usize, GameSchedule)> = Vec::new();
        // (each actor's talk as read: the switches on the action it asks, or why it is not read)
        let mut talks: Vec<Result<Vec<FlowSwitches>, String>> = Vec::new();
        let mut maps: Vec<(&str, Result<Document, String>)> = Vec::new();
        for (i, r) in routines.iter().enumerate() {
            let fail =
                |why: String| OutputError::Patrol { kind: r.decl.kind.name(), placement: r.decl.name.clone(), why };
            let Some(files) = g.files else { return Err(fail("this build reads no game files".to_owned())) };
            let own = own_actor(self, r.actor);
            let place = own_place(self, &r.decl.name);
            let original = if let Some(place) = place {
                str_field(&place.json, "actor")
            } else if files.reads_files() {
                let at = maps.iter().position(|(f, _)| *f == r.file).unwrap_or_else(|| {
                    let read = match files.file(&r.file) {
                        None => Err(format!("the game has no map file {}", r.file)),
                        Some(b) => Document::read(&b).map_err(|e| format!("{} cannot be read: {e}", r.file)),
                    };
                    maps.push((&r.file, read));
                    maps.len() - 1
                });
                let map = maps[at].1.as_ref().map_err(|why| fail(why.clone()))?;
                let Some(actors) = map.root.as_ref().and_then(|r| r.get("Actors")).and_then(Node::as_array) else {
                    return Err(fail(format!("{} has no placements (no Actors list)", r.file)));
                };
                let placed = actors.iter().find(|a| match a.get("Hash") {
                    Some(&Node::UInt64(h)) => h == r.placement,
                    Some(&Node::Int64(h)) => h as u64 == r.placement,
                    _ => false,
                });
                let Some(placed) = placed else {
                    return Err(fail(format!("{} has no placement of that id", r.file)));
                };
                Some(placed.get("Gyaml").and_then(Node::text).unwrap_or_default())
            } else {
                None
            };
            if let Some(original) = original {
                // Changes apply after placements, in declaration order; parameter-only changes leave the actor alone.
                let is = self
                    .decls
                    .iter()
                    .rev()
                    .find_map(|e| {
                        (e.kind == Kind::Change
                            && str_field(&e.json, "file") == Some(r.file.as_str())
                            && e.name == r.decl.name)
                            .then(|| str_field(&e.json, "actor"))
                            .flatten()
                    })
                    .unwrap_or(original);
                if is != r.actor {
                    let how = if own.is_some() {
                        format!(": place {} with place(), or change this placement's actor to it", r.actor)
                    } else {
                        String::new()
                    };
                    return Err(fail(format!("the placement is {is}, not {}{how}", r.actor)));
                }
            }
            let game_actor = own.and_then(|a| str_field(&a.json, "from")).unwrap_or(r.actor);
            // (a run: the actor's own clip of it. A mod's actor with animations of its own may bring one)
            let own_clips = own.is_some_and(|a| a.json.get("animations").is_some());
            if r.actions.iter().any(|a| a.run) && !own_clips && !files.runs(game_actor).map_err(fail)? {
                return Err(fail(format!(
                    "{game_actor} has no run (its animations have no {} clip): leave gait out for its walk",
                    RUN_CLIPS[0]
                )));
            }
            if !out.iter().any(|(k, _)| routines[*k].actor == r.actor) {
                let schedule = files.schedule_of(game_actor).map_err(fail)?;
                // (its own talk, unless the mod gives it one: the switches it asks the action at)
                talks.push(if self.talks(r.actor) { Ok(Vec::new()) } else { talk_switches(g, files, &schedule) });
                out.push((i, schedule));
            }
        }
        // (the numbers of each actor's places, set on its routines: every routine of an actor is one day)
        let numbers = shared_numbers(routines, &out, &talks)?;
        let actors: Vec<String> = out.iter().map(|(i, _)| routines[*i].actor.to_owned()).collect();
        for r in routines.iter_mut() {
            if let Some(k) = actors.iter().position(|a| a == r.actor) {
                r.numbers.clone_from(&numbers[k]);
            }
        }
        let routines: &[Routine<'_>] = routines;
        let mut copies: Vec<TalkCopy> = Vec::new();
        // (each answer the copies send, once: its flow, its switch, the answer, where it goes, and whose)
        let mut sent: Vec<(String, String, u32, u32, &str)> = Vec::new();
        for ((i, schedule), talk) in out.iter().zip(&talks) {
            let r = &routines[*i];
            let fail =
                |why: String| OutputError::Patrol { kind: r.decl.kind.name(), placement: r.decl.name.clone(), why };
            let own = own_actor(self, r.actor);
            let game_actor = own.and_then(|a| str_field(&a.json, "from")).unwrap_or(r.actor);
            {
                // (the patch file the stage writes for it must be one the patch reader takes, its ops and its bytes:
                // a schedule of many states and settings can pass either)
                // (its own talk kept, as asked: its lines copied to every action of the day, or every action one of its
                // game day's, unless the mod gives it a talk)
                let copy = talk_copy(r, schedule, talk);
                // (two characters whose talks are one switch: an answer is sent once, to one line)
                for (flow, ops) in &copy.flows {
                    for (switch, answer, like) in ops {
                        match sent.iter().find(|s| s.0 == *flow && s.1 == *switch && s.2 == *answer) {
                            Some(s) if s.3 != *like => return Err(fail(talk_clash(s.4, r.actor, flow, *answer))),
                            Some(_) => {}
                            None => sent.push((flow.clone(), switch.clone(), *answer, *like, r.actor)),
                        }
                    }
                }
                let silent = self.silent_of(r, schedule, &copy);
                // (asked on any routine of the actor: its patrols share this one schedule, read at the first)
                let keeps = routines
                    .iter()
                    .find(|k| k.actor == r.actor && k.decl.json.get("keepTalk").and_then(Json::as_bool) == Some(true));
                if let Some(k) = keeps.filter(|_| !silent.is_empty()) {
                    return Err(OutputError::Patrol {
                        kind: k.decl.kind.name(),
                        placement: k.decl.name.clone(),
                        why: format!(
                            "the talk of {game_actor} is not kept: its own talk may not answer at {} ({}), and is not \
                             copied there ({}): fewer places, or a talk of the mod's (changeActor's talk)",
                            silent.join(", "),
                            Routine::game_day(schedule),
                            copy.not.as_deref().unwrap_or_default()
                        ),
                    });
                }
                let (file, ops) = schedule_patch_file(own.is_some(), r, schedule, &silent, copy.not.as_deref());
                if ops > crate::patch::OPS || file.0.len() >= crate::patch::MAX {
                    return Err(fail(format!(
                        "the schedule of {game_actor} has too many states and settings for one patch ({ops} ops, {} \
                         bytes; a patch holds {} ops, under {} bytes): fewer actions",
                        file.0.len(),
                        crate::patch::OPS,
                        crate::patch::MAX
                    )));
                }
                copies.push(copy);
            }
        }
        Ok((out, copies))
    }

    /// Where a routine's character's own talk may have no answer ([`Routine::silent`]): nowhere when the mod gives it a
    /// talk, or its talk is copied to the day's actions (or asks nothing of them: `copy.not` is `None`).
    fn silent_of(&self, r: &Routine<'_>, s: &GameSchedule, copy: &TalkCopy) -> Vec<String> {
        if self.talks(r.actor) || copy.not.is_none() { Vec::new() } else { r.silent(s) }
    }

    /// The flow patches of the characters' own talks copied to their days' actions ([`talk_copy`]): one a flow, each
    /// switch's answer once.
    fn talk_copy_patches(
        o: &mut Out<'_>,
        routines: &[Routine<'_>],
        schedules: &[(usize, GameSchedule)],
        copies: &[TalkCopy],
    ) {
        let mut flows: Vec<(&str, Vec<&str>, Vec<&CaseOp>)> = Vec::new();
        for ((i, _), copy) in schedules.iter().zip(copies) {
            for (flow, ops) in &copy.flows {
                let at = flows.iter().position(|(f, _, _)| f == flow).unwrap_or_else(|| {
                    flows.push((flow, Vec::new(), Vec::new()));
                    flows.len() - 1
                });
                let (_, actors, all) = &mut flows[at];
                if !actors.contains(&routines[*i].actor) {
                    actors.push(routines[*i].actor);
                }
                for op in ops {
                    if !all.iter().any(|(s, a, _)| *s == op.0 && *a == op.1) {
                        all.push(op);
                    }
                }
            }
        }
        for (k, (flow, actors, ops)) in flows.iter().enumerate() {
            let mut b = Buf::default();
            b.s(&format!(
                "{{\"description\": \"the content stage: the talk of {} copied to the actions of its day\", \"target\": ",
                actors.join(", ")
            ));
            b.js(flow);
            b.s(", \"flow\": [");
            for (n, (switch, answer, like)) in ops.iter().enumerate() {
                b.s(if n > 0 { "," } else { "" });
                b.s(&format!("\n  {{\"op\": \"case\", \"id\": \"Copy{n}\", \"switch\": "));
                b.js(switch);
                b.s(&format!(", \"answer\": {answer}, \"like\": {like}}}"));
            }
            b.s("\n]}\n");
            o.emit(format!("patches/talk-copy-{k}.json"), b);
        }
    }

    /// The new rails: a patch of add ops for each map file the paths go into, each path the game's Guide rail through
    /// its points ([`curve::rail`]), a point's stop written as the game's rails have one (its wait in frames, its
    /// animation, and the way it faces as the point's rotation).
    fn rails_patches(&self, o: &mut Out<'_>) {
        let mut files: Vec<String> = Vec::new();
        for e in self.decls.iter().filter(|e| e.kind == Kind::Path) {
            for f in path_files(&e.json) {
                if !files.contains(&f) {
                    files.push(f);
                }
            }
        }
        for (fi, file) in files.iter().enumerate() {
            let mut b = Buf::default();
            let mut any = 0;
            b.s("{\"description\": \"the content stage: paths\", \"target\": ");
            b.js(file);
            b.s(", \"rails\": [");
            for e in self.decls.iter().filter(|e| e.kind == Kind::Path && path_files(&e.json).contains(file)) {
                let rail = path_hash(&self.mod_id, file, &e.id);
                let closed = path_closed(&e.json);
                let smooth = str_field(&e.json, "curve") != Some("straight");
                let stops = path_stops(&e.json);
                b.sep(&mut any, ",");
                b.s(&format!(
                    "\n  {{\"op\": \"add\", \"hash\": \"0x{rail:016x}\", \"value\": {{\"Gyaml\": \"Guide\", \"Name\": \
                     \"Guide\", \"IsClosed\": {closed}, \"Points\": ["
                ));
                for (i, p) in curve::rail(&path_knots(&e.json), closed, smooth).iter().enumerate() {
                    b.s(if i > 0 { "," } else { "" });
                    b.s(&format!(
                        "\n    {{\"Gyaml\": \"Guide\", \"Hash\": \"0x{:016x}\", \"Translate\": {}",
                        path_point_hash(rail, i),
                        triple(&p.at)
                    ));
                    for (key, c) in [("Control0", p.control0), ("Control1", p.control1)] {
                        if let Some(c) = c {
                            b.s(&format!(", \"{key}\": {}", triple(&c)));
                        }
                    }
                    for (key, d) in [("PrevDistance", p.prev), ("NextDistance", p.next)] {
                        if let Some(d) = d {
                            b.s(&format!(", \"{key}\": {}", fmt_g9(d)));
                        }
                    }
                    if let Some(stop) = stops.get(i).copied().flatten() {
                        if let Some(face) = stop.face {
                            b.s(&format!(", \"Rotate\": {}", triple(&[0.0, face * PI / 180.0, 0.0])));
                        }
                        b.s(", \"Dynamic\": {");
                        if stop.face.is_some() {
                            b.s("\"IsAdjustPosAndDirToPoint\": true, ");
                        }
                        if let Some(animation) = stop.animation {
                            b.s("\"WaitASKeyName\": ");
                            b.js(animation);
                            b.s(", ");
                        }
                        b.s(&format!("\"WaitFrame\": {}}}", fmt_g9(stop.wait * WAIT_FRAMES)));
                    }
                    b.s("}");
                }
                b.s("]}}");
            }
            b.s("\n]}\n");
            if any > 0 {
                o.emit(format!("patches/rails-{fi}.json"), b);
            }
        }
    }

    /// The map files the routines are in, each once, in the routines' order.
    fn routine_files<'r>(routines: &'r [Routine<'_>]) -> Vec<&'r str> {
        let mut files: Vec<&str> = Vec::new();
        for r in routines {
            if !files.contains(&r.file.as_str()) {
                files.push(&r.file);
            }
        }
        files
    }

    /// The places the schedules go to: a patch for each map file that adds each as a placement of the game's own kind
    /// for it (`AnchorAction<n>`, the place the schedule's `Action<n>` goes to), turned the way the walker stands.
    fn anchor_patches(&self, o: &mut Out<'_>, routines: &[Routine<'_>]) {
        for (fi, file) in Self::routine_files(routines).iter().enumerate() {
            let mut b = Buf::default();
            let mut any = 0;
            b.s("{\"description\": \"the content stage: the places schedules go to\", \"target\": ");
            b.js(file);
            b.s(", \"placements\": [");
            for r in routines.iter().filter(|r| r.file == *file) {
                for (n, a) in r.places() {
                    let Some(at) = a.go else { continue };
                    let turn = [0.0, a.face.unwrap_or(0.0) * PI / 180.0, 0.0];
                    let srt = [1.0, 1.0, 1.0, turn[0], turn[1], turn[2], at[0], at[1], at[2]];
                    b.sep(&mut any, ",");
                    b.s(&format!(
                        "\n  {{\"op\": \"add\", \"hash\": \"0x{:016x}\", \"value\": {{\"Gyaml\": \"AnchorAction{n}\", \
                         \"SRTHash\": {}, \"Translate\": {}",
                        anchor_hash(&self.mod_id, file, r.placement, n),
                        srt_hash(&srt),
                        triple(&at)
                    ));
                    if a.face.is_some() {
                        b.s(&format!(", \"Rotate\": {}", triple(&turn)));
                    }
                    b.s("}}");
                }
            }
            b.s("\n]}\n");
            if any > 0 {
                o.emit(format!("patches/anchors-{fi}.json"), b);
            }
        }
    }

    /// The routines' placements: a patch for each map file, each placement made to follow its path's rail and linked
    /// to each place it goes to (the patch applier writes its Rails, Links and MoveRadius from the file as it is).
    fn walk_patches(&self, o: &mut Out<'_>, routines: &[Routine<'_>]) {
        for (fi, file) in Self::routine_files(routines).iter().enumerate() {
            let mut b = Buf::default();
            let mut any = 0;
            b.s("{\"description\": \"the content stage: patrols and schedules\", \"target\": ");
            b.js(file);
            b.s(", \"placements\": [");
            for r in routines.iter().filter(|r| r.file == *file) {
                if let Some(rail) = r.rail {
                    b.sep(&mut any, ",");
                    b.s(&format!("\n  {{\"op\": \"set\", \"hash\": \"{}\", \"rail\": \"{rail}\"}}", r.decl.name));
                }
                for (n, _) in r.places() {
                    b.sep(&mut any, ",");
                    b.s(&format!(
                        "\n  {{\"op\": \"set\", \"hash\": \"{}\", \"link\": \"0x{:016x}\"}}",
                        r.decl.name,
                        anchor_hash(&self.mod_id, file, r.placement, n)
                    ));
                }
            }
            b.s("\n]}\n");
            if any > 0 {
                o.emit(format!("patches/walk-{fi}.json"), b);
            }
        }
    }

    /// A routine as the ops of its actor's schedule file: its actions in place of the file's, each the game's own
    /// action of its kind (a walk along the rail the placement names: `Wander1`; a place gone to: `Action<n>`, to the
    /// anchor of that number the placement is linked to). One action holds at every hour (`Always`); several each
    /// start at their hour (`Free`, the game's own for a day of many). The names are written as the game's files
    /// have them: the 32-bit hash of each, a uint.
    ///
    /// The same actions go into the default schedule and into each schedule the story's flags turn on, and nothing
    /// else of them is touched: a schedule's `EventEntry` is what the character says when talked to in that state
    /// of the story, and the default's is often not one the player's save can play (a talk of a group that gathers
    /// only by the game's own actions), so a routine that left only the default made a character nobody can talk
    /// to.
    ///
    /// Each action's `Setting` starts from the game's own in that schedule ([`game_setting`]): a soldier keeps his
    /// spear in hand (`EquipmentStateWhenWalk`), a character its talk turns, emotion and balloons. The routine's own
    /// keys go over it: its gait (`MovingAS`), and a place's `ArrivalAS` and `IsAlignmentWaitPosition`.
    fn schedule_ops(r: &Routine<'_>, s: &GameSchedule) -> Vec<String> {
        let many = r.actions.len() > 1;
        // (each place's number: the game's own day's first ([`place_numbers`]), so the character's own talk, which
        // asks which action it is at, still has its answer there)
        let mut numbers = r.places().map(|(n, _)| n).collect::<Vec<_>>().into_iter();
        let mut typed: Vec<(usize, &str, u32)> = Vec::new();
        // (each action's own Setting keys, in their order: (key, its JSON, its type, only when the game's has none))
        let mut own: Vec<(bool, Vec<OwnKey>)> = Vec::new();
        for (i, a) in r.actions.iter().enumerate() {
            let run = a.run.then(|| ("MovingAS", json_str(b"Run"), "string", false));
            // (the game's own walk waits at a talk; a place's turns from close by: when the game's has none)
            let close = ("IsTurnToTargetFromVeryClose", "false".to_owned(), "bool", true);
            let walk = a.go.is_none();
            let mut keys = Vec::new();
            let kind = if walk {
                keys.push(close);
                keys.extend(run);
                keys.push(("WaitMovePostTalkTime", "0".to_owned(), "int", true));
                SCHEDULE_WANDER.to_owned()
            } else {
                let place = numbers.next().unwrap_or(0);
                if let Some(animation) = a.animation {
                    keys.push(("ArrivalAS", json_str(animation.as_bytes()), "string", false));
                }
                if a.face.is_some() {
                    keys.push(("IsAlignmentWaitPosition", "true".to_owned(), "bool", false));
                }
                keys.extend(run);
                keys.push(close);
                format!("Action{place}")
            };
            own.push((walk, keys));
            let division = if many { SCHEDULE_FREE } else { SCHEDULE_ALWAYS };
            typed.push((i, "ActionTimeDivision", crate::patch::flag_hash(division.as_bytes())));
            typed.push((i, "ActionType", crate::patch::flag_hash(kind.as_bytes())));
            if let Some((hour, minute)) = a.at.filter(|_| many) {
                typed.push((i, "StartTime", hour));
                typed.push((i, "StartTime_Minutes", minute));
            }
        }
        let mut ops: Vec<String> = Vec::new();
        // (each schedule of the file: the default, then the story's in their order; `Some(has actions)`, or `None`
        // for a default the file lacks)
        let mut each: Vec<(String, Option<bool>)> =
            vec![("DefaultSchedule".to_owned(), s.default.then_some(s.actions))];
        each.extend(s.conditional.iter().enumerate().map(|(n, has)| (format!("ConditionalSchedule/{n}"), Some(*has))));
        for (k, (at, has)) in each.into_iter().enumerate() {
            // (each action's Setting: the game's ([`game_setting`]) and the action's own over it. A value whose type
            // the JSON tells (a bool, a string, an int, a null) is written in the list; the others (most of the game's, U32
            // hashes) are added after it with their type)
            let game = s.game_actions.get(k).map_or(&[][..], Vec::as_slice);
            let mut slots = Vec::new();
            let mut later = Vec::new();
            for (i, (walk, keys)) in own.iter().enumerate() {
                let mut setting = game_setting(game, *walk);
                setting.retain(|(key, _, _)| !keys.iter().any(|(k, _, _, weak)| !weak && k == key));
                for (key, v, t, weak) in keys {
                    if !(*weak && setting.iter().any(|(k, _, _)| k == key)) {
                        setting.push(((*key).to_owned(), v.clone(), *t));
                    }
                }
                let mut b = Buf::default();
                b.s("{\"Setting\": {");
                let mut any = 0;
                for (key, v, t) in setting {
                    if matches!(t, "bool" | "string" | "int" | "null") {
                        b.sep(&mut any, ", ");
                        b.js(&key);
                        b.s(&format!(": {v}"));
                    } else if !key.is_empty() {
                        // (an empty key has no path: a typed value under one stays out)
                        let key = key.replace('~', "~0").replace('/', "~1");
                        let path = json_str(format!("{at}/ActionSchedule/{i}/Setting/{key}").as_bytes());
                        later.push(format!("{{\"op\": \"add\", \"path\": {path}, \"value\": {v}, \"type\": \"{t}\"}}"));
                    }
                }
                b.s("}}");
                slots.push(String::from_utf8_lossy(&b.0).into_owned());
            }
            let slots = slots.join(", ");
            let (op, path, value) = match has {
                None => ("add", at.clone(), format!("{{\"ActionSchedule\": [{slots}]}}")),
                Some(false) => ("add", format!("{at}/ActionSchedule"), format!("[{slots}]")),
                Some(true) => ("set", format!("{at}/ActionSchedule"), format!("[{slots}]")),
            };
            ops.push(format!("{{\"op\": \"{op}\", \"path\": \"{path}\", \"value\": {value}}}"));
            ops.append(&mut later);
            for (i, key, value) in &typed {
                ops.push(format!(
                    "{{\"op\": \"add\", \"path\": \"{at}/ActionSchedule/{i}/{key}\", \"value\": {value}, \
                     \"type\": \"uint\"}}"
                ));
            }
        }
        ops
    }

    /// Whether the mod gives the actor a talk of its own (`changeActor`'s, or its `actor()`'s): the game's talk is then
    /// not what answers. A talk under a flag (`when`) is not: the game's answers while the flag is clear.
    fn talks(&self, actor: &str) -> bool {
        self.decls.iter().any(|e| {
            matches!(e.kind, Kind::ChangeActor | Kind::Actor)
                && e.name == actor
                && e.json.get("talk").is_some()
                && e.json.get("when").is_none()
        })
    }

    /// Each of the game's actors with a routine: a keys patch of its schedule file ([`Content::schedule_ops`]). A
    /// mod's own actor's schedule is a component of its pack ([`Content::pack_specs`]).
    fn schedule_patches(
        &self,
        o: &mut Out<'_>,
        routines: &[Routine<'_>],
        schedules: &[(usize, GameSchedule)],
        copies: &[TalkCopy],
    ) {
        let mut k = 0;
        for ((i, s), copy) in schedules.iter().zip(copies) {
            let r = &routines[*i];
            if own_actor(self, r.actor).is_some() {
                continue;
            }
            let silent = self.silent_of(r, s, copy);
            o.emit(
                format!("patches/schedule-{k}.json"),
                schedule_patch_file(false, r, s, &silent, copy.not.as_deref()).0,
            );
            k += 1;
        }
    }

    /// The flag list's patch: each flag added.
    fn flags_patch(&self, o: &mut Out<'_>, g: &Game<'_>) {
        let Some(list) = g.game_data_list else { return };
        let mut b = Buf::default();
        let mut any = 0;
        b.s("{\"description\": \"the content stage: new flags\", \"target\": ");
        b.js(list);
        b.s(", \"flags\": [");
        for e in self.decls.iter().filter(|e| e.kind == Kind::Flag) {
            if str_field(&e.json, "kind") == Some("bool64") {
                // (a placement's done flag: a key for each map file it is placed in, as place_patches places it, a
                // child's and an adult's of age "both")
                let Some(pl) = self.decls.iter().find(|p| p.kind == Kind::Place && p.id == e.id) else { continue };
                let (age, layer) = (str_field(&pl.json, "age"), str_field(&pl.json, "layer"));
                let map = str_field(&pl.json, "map").unwrap_or_default();
                for adult in [false, true] {
                    if (adult && age == Some("child")) || (!adult && age == Some("adult")) {
                        continue;
                    }
                    let key = format!("0x{:016x}", place_hash(&self.mod_id, &place_file(map, adult, layer), &pl.id));
                    b.s(if any > 0 { ",\n  " } else { "\n  " });
                    any += 1;
                    flag_op(&mut b, e.src(), &key);
                }
                continue;
            }
            b.s(if any > 0 { ",\n  " } else { "\n  " });
            any += 1;
            flag_op(&mut b, e.src(), &e.name);
        }
        // (each new item given every member its game item has in the flag list's structs, each holding a copy of that
        // item's flag: the pouch's add looks an item up in them (IsGet's and the others'), and takes nothing of an item
        // they do not name)
        for e in self.decls.iter().filter(|e| e.kind == Kind::Item) {
            b.s(if any > 0 { ",\n  " } else { "\n  " });
            any += 1;
            b.s("{\"op\": \"item\", \"name\": ");
            b.js(&e.name);
            b.s(", \"from\": ");
            b.js(str_field(&e.json, "from").unwrap_or_default());
            b.s("}");
        }
        // (a map's actors' saved done flags: a Bool64bitKey each, by its placement's id, as the game's Gold
        // Skulltulas' and chests' (without one, a Gold Skulltula is out at once))
        for e in self.decls.iter().filter(|e| e.kind == Kind::Map) {
            let file = format!("Banc/{}/{}", self.word, e.name);
            for (i, a) in e.json.get("actors").and_then(Json::as_array).unwrap_or_default().iter().enumerate() {
                let Some(f) = a.get("flag") else { continue };
                let reset = f.get("reset").and_then(Json::as_f64).unwrap_or(f64::from(MAP_FLAG_RESET)) as u32;
                let key = place_hash(&self.mod_id, &file, &format!("{}#{i}", e.id));
                b.s(if any > 0 { ",\n  " } else { "\n  " });
                any += 1;
                b.s(&format!(
                    "{{\"op\": \"add\", \"name\": \"0x{key:016x}\", \"kind\": \"bool64\", \"reset\": {reset}, \"saved\": true}}"
                ));
            }
        }
        b.s("\n]}\n");
        if any > 0 {
            o.emit("patches/flags.json", b);
        }
    }

    /// A tree of the mod's whose name the value is (a component's value that names a tree: content.tree's result).
    fn tree_named(&self, v: &Json) -> Option<&Decl> {
        let s = v.as_str()?;
        self.decls.iter().find(|e| e.kind == Kind::Tree && e.name == s)
    }

    /// A component change's value: as written, a tree's name made the reference the game reads
    /// (`"Work/AI/Root/<name>.ain"`).
    fn put_value(&self, b: &mut Buf, e: &Decl, v: &Json) {
        match self.tree_named(v) {
            Some(t) => b.s(&format!("\"Work/AI/Root/{}.ain\"", t.name)),
            None => b.s(e.raw(v)),
        }
    }

    /// Each new or changed actor's pack spec (`packs/<name>.txt`) and its component patches.
    fn pack_specs(
        &self,
        o: &mut Out<'_>,
        routines: &[Routine<'_>],
        schedules: &[(usize, GameSchedule)],
        talks: &[(String, GameSchedule)],
    ) {
        // (a game actor whose talk alone is changed has no pack: its talk is a patch of its schedule's file
        // ([`Content::talk_patches`]), and nothing else of the actor is touched)
        for e in self.decls.iter().filter(|e| e.kind.packed() && !talk_alone(e)) {
            self.pack_spec(o, e, routines, schedules, talks);
        }
    }

    /// Each changed game actor with a `talk` (`changeActor({ actor, talk })`): its schedule as the player's game
    /// has it. A game with no file to read (the fake game) takes the actor's for a file of its own name with one
    /// talk. An actor with no schedule, or whose schedules have no talk, stops the content: there is nothing to
    /// take the place of.
    fn changed_talks(&self, g: &Game<'_>) -> Result<Vec<(&Decl, GameSchedule)>, OutputError> {
        let mut out: Vec<(&Decl, GameSchedule)> = Vec::new();
        for e in self.decls.iter().filter(|e| e.kind == Kind::ChangeActor && e.json.get("talk").is_some()) {
            let s = match g.files {
                Some(f) if f.reads_files() => f.schedule_of(&e.name),
                _ => Ok(GameSchedule::named(&e.name)),
            };
            let s = s.map_err(|why| OutputError::Talk { actor: e.name.clone(), why })?;
            if s.talks.iter().all(Vec::is_empty) {
                return Err(OutputError::Talk {
                    actor: e.name.clone(),
                    why: format!("no schedule of {} has a talk (an OnPlayerTalk entry) to take the place of", s.file),
                });
            }
            // (variants of a character that share one schedule file share its talk: two different ones of this mod
            // would set the same keys, the last silently)
            // (a talk under a flag too: its check is in the flows of that file's talks, the same for both)
            let talk = |d: &Decl| {
                (str_field(&d.json, "talk") == str_field(&e.json, "talk"))
                    && (str_field(&d.json, "when") == str_field(&e.json, "when"))
            };
            if let Some((other, _)) = out.iter().find(|(o, t)| t.file == s.file && !talk(o)) {
                return Err(OutputError::Talk {
                    actor: e.name.clone(),
                    why: format!(
                        "its schedule file {} is {}'s too, given another talk: one talk a file (a talk set on one is \
                         the talk of both)",
                        s.file, other.name
                    ),
                });
            }
            out.push((e, s));
        }
        Ok(out)
    }

    /// Each changed game actor's talk: a keys patch of its schedule's file that sets the event of each talk entry
    /// (an `OnPlayerTalk`'s `EventName`) in the default schedule and in each schedule of the story's that has one,
    /// and nothing else: the schedules' actions, their conditions, and their other entries (what the character does
    /// as Link comes near, its meetings with others) are the game's. A schedule with no talk gets none.
    fn talk_patches(o: &mut Out<'_>, talks: &[(&Decl, GameSchedule)]) {
        // (a talk under a flag is not its schedule's: [`Content::flag_talk_patches`])
        for (k, (e, s)) in talks.iter().filter(|(e, _)| e.json.get("when").is_none()).enumerate() {
            let row = str_field(&e.json, "talk").unwrap_or_default();
            let mut b = Buf::default();
            b.s(&format!("{{\"description\": \"the content stage: the talk of {}\", \"target\": ", e.name));
            b.js(&s.file);
            b.s(", \"ops\": [");
            let mut any = 0;
            for (n, all) in s.talks.iter().enumerate() {
                let schedule =
                    if n == 0 { "DefaultSchedule".to_owned() } else { format!("ConditionalSchedule/{}", n - 1) };
                for at in all {
                    b.sep(&mut any, ",");
                    b.s(&format!(
                        "\n  {{\"op\": \"set\", \"path\": \"{schedule}/EventEntry/{at}/EventName\", \"value\": \"{}\"}}",
                        talk_event(row)
                    ));
                }
            }
            b.s("\n]}\n");
            o.emit(format!("patches/talk-{k}.json"), b);
        }
    }

    /// Each changed game actor whose `talk` is said under a flag (`changeActor({ actor, talk, when })`): the game's
    /// flows its talks start, each with its entry points (its schedule's talk rows read in the events' table, each
    /// entry point there in the flow), the mod's flow and entry point (its row, the mod's own patch of the events'
    /// table or a row of the game's), and what each event that starts at those entry points loads with the mod's flow
    /// and its loads added (`RSDB/GameAnalyzedEventInfo`, beside the events' table). A game with no file to read (the
    /// fake game) takes the actor's talk for its own flow's entry point `Talk`, and adds no loads. Refused (plan.talk):
    /// a flag of the mod's that is not a bool it declares; a talk that cannot be read, or a flow or entry point the
    /// game lacks.
    fn flag_talks<'d>(
        &'d self,
        g: &Game<'_>,
        talks: &[(&'d Decl, GameSchedule)],
    ) -> Result<Vec<FlagTalk<'d>>, OutputError> {
        let mut out = Vec::new();
        for (e, s) in talks {
            let Some(flag) = str_field(&e.json, "when") else { continue };
            let fail = |why: String| OutputError::Talk { actor: e.name.clone(), why };
            if let Some(id) = flag.strip_prefix(':') {
                let bool_flag = self
                    .decls
                    .iter()
                    .any(|f| f.kind == Kind::Flag && f.id == id && str_field(&f.json, "kind") == Some("bool"));
                if !bool_flag {
                    return Err(fail(format!(
                        "its \"when\" {flag} names no bool flag of the mod's (content.flag, kind \"bool\")"
                    )));
                }
            }
            let row = str_field(&e.json, "talk").unwrap_or_default();
            let read = g.files.filter(|f| f.reads_files()).zip(g.event_setting);
            let Some((files, table_path)) = read else {
                // (the fake game: no table to read; the mod's own row as its patch names it)
                let own = self.own_row(EVENT_SETTING_TABLE, row);
                let flow =
                    own.and_then(|op| op_text(op, "FlowchartFileName")).and_then(|f| flow_name(&f).map(str::to_owned));
                let entry = own.and_then(|op| op_text(op, "EntryPointName"));
                out.push(FlagTalk {
                    decl: e,
                    flag: flag.to_owned(),
                    ours: (flow.unwrap_or_else(|| row.to_owned()), entry.unwrap_or_else(|| "Talk".to_owned())),
                    flows: vec![(format!("Event/EventFlow/{}.bfevfl.zs", e.name), vec!["Talk".to_owned()])],
                    others: Vec::new(),
                    loads: Vec::new(),
                    info: None,
                });
                continue;
            };
            let table = read_table(files, table_path).map_err(fail)?;
            let rows = table.root.as_ref().and_then(Node::as_array).map_or(&[][..], Vec::as_slice);
            let named = |id: &str| rows.iter().find(|r| r.get("__RowId").and_then(Node::text) == Some(id));
            let start = |r: &Node| -> Option<(String, String)> {
                let flow = r.get("FlowchartFileName").and_then(Node::text).and_then(flow_file)?;
                Some((flow, r.get("EntryPointName").and_then(Node::text)?.to_owned()))
            };
            // (the game's talks: each flow and its entry points)
            let mut flows: Vec<(String, Vec<String>)> = Vec::new();
            for talk in &s.talk_rows {
                let Some(found) = named(talk) else {
                    return Err(fail(format!("its talk {talk} is no row of {table_path}")));
                };
                let Some((flow, entry)) = start(found) else {
                    return Err(fail(format!("its talk {talk} names no flow and entry point")));
                };
                match flows.iter_mut().find(|(f, _)| *f == flow) {
                    Some((_, entries)) if entries.contains(&entry) => {}
                    Some((_, entries)) => entries.push(entry),
                    None => flows.push((flow, vec![entry])),
                }
            }
            if flows.is_empty() {
                return Err(fail(format!("no schedule of {} has a talk of a row to check the flag before", s.file)));
            }
            for (flow, entries) in &flows {
                let Some(bytes) = files.file(flow) else { return Err(fail(format!("the game has no file {flow}"))) };
                for entry in entries {
                    crate::evfl::action_switches(&bytes, entry).map_err(|why| fail(format!("{flow}: {why}")))?;
                }
            }
            // (the mod's talk: its own row of the table (a copy of a game row, what it sets), else a row of the game's)
            let own = self.own_row(EVENT_SETTING_TABLE, row);
            let from = own.and_then(|op| str_field(op, "from")).and_then(named);
            let field = |key: &str| -> Option<String> {
                match own {
                    Some(op) => op_text(op, key).or_else(|| from?.get(key).and_then(Node::text).map(str::to_owned)),
                    None => named(row)?.get(key).and_then(Node::text).map(str::to_owned),
                }
            };
            let ours =
                field("FlowchartFileName").and_then(|f| flow_name(&f).map(str::to_owned)).zip(field("EntryPointName"));
            let Some(ours) = ours else {
                return Err(fail(format!(
                    "its talk {row} is neither a row the mod adds to {table_path} nor one of the game's, with a flow and \
                     an entry point"
                )));
            };
            // (what each event that starts at those entry points loads: the game's list, the mod's flow and its loads
            // added at their places in it)
            let info_path = event_info_of(table_path);
            let info = read_table(files, &info_path).map_err(fail)?;
            let infos = info.root.as_ref().and_then(Node::as_array).map_or(&[][..], Vec::as_slice);
            let info_named = |id: &str| infos.iter().find(|r| r.get("__RowId").and_then(Node::text) == Some(id));
            let list_of = |r: &Node| -> Vec<String> {
                let l = r.get("SubFlowList").and_then(Node::as_array).map_or(&[][..], Vec::as_slice);
                l.iter().filter_map(Node::text).map(str::to_owned).collect()
            };
            let own_info = self.own_row(EVENT_INFO_TABLE, row);
            let theirs = match own_info {
                Some(op) => op_list(op, "SubFlowList")
                    .or_else(|| str_field(op, "from").and_then(info_named).map(list_of))
                    .unwrap_or_default(),
                None => info_named(row).map(list_of).unwrap_or_default(),
            };
            let mut loads: Vec<(String, Vec<String>)> = Vec::new();
            let mut others: Vec<String> = Vec::new();
            for r in rows {
                let Some(at) = start(r) else { continue };
                if !flows.iter().any(|(f, entries)| *f == at.0 && entries.contains(&at.1)) {
                    continue;
                }
                let id = r.get("__RowId").and_then(Node::text).unwrap_or_default();
                if !s.talk_rows.iter().any(|t| t == id) {
                    others.push(id.to_owned());
                }
                // (an event the game has nothing of loads nothing: it does not start)
                let Some(game) = info_named(id) else { continue };
                let mut list = list_of(game);
                let before = list.len();
                for add in std::iter::once(&ours.0).chain(&theirs) {
                    loaded(&mut list, add);
                }
                if list.len() > before {
                    loads.push((id.to_owned(), list));
                }
            }
            out.push(FlagTalk { decl: e, flag: flag.to_owned(), ours, flows, others, loads, info: Some(info_path) });
        }
        Ok(out)
    }

    /// The mod's own add of the row `key` to a table (`prefix`: the table's path up to its product number), in a
    /// patch of its own: the op.
    fn own_row(&self, prefix: &str, key: &str) -> Option<&Json> {
        self.decls
            .iter()
            .filter(|e| e.kind == Kind::Patch && str_field(&e.json, "target").is_some_and(|t| t.starts_with(prefix)))
            .flat_map(|e| e.json.get("rows").and_then(Json::as_array).unwrap_or_default())
            .find(|op| str_field(op, "op") == Some("add") && str_field(op, "key") == Some(key))
    }

    /// Each talk under a flag ([`Content::flag_talks`]): a flow patch of each game flow its talks start, a check of the
    /// flag before each of their entry points (`branch`, the flow's `GameDataActor` given its query where it lacks it):
    /// set, a call of the mod's flow (`subflow`), then the end; clear, the game's own talk where it started. Every event
    /// of the game's stays as it was. Then one rows patch of what those events load (`patches/talk-when-loads.json`).
    /// Two talks of one file (variants of a character) check once.
    fn flag_talk_patches(o: &mut Out<'_>, talks: &[FlagTalk<'_>]) {
        let mut checked: Vec<(&str, &str, &FlagTalk<'_>)> = Vec::new();
        let mut n = 0;
        for (k, t) in talks.iter().enumerate() {
            for (flow, entries) in &t.flows {
                let same = |c: &FlagTalk<'_>| c.ours == t.ours && c.flag == t.flag;
                let todo: Vec<&String> = entries
                    .iter()
                    .filter(|en| !checked.iter().any(|(f, e, c)| f == flow && e == en && same(c)))
                    .collect();
                if todo.is_empty() {
                    continue;
                }
                let others = if t.others.is_empty() {
                    String::new()
                } else {
                    format!("; also the talk of {} (its flow and entry point)", t.others.join(", "))
                };
                let mut b = Buf::default();
                b.s("{\"description\": ");
                b.js(&format!(
                    "the content stage: the talk of {} while {} is set, its own while it is clear{others}",
                    t.decl.name, t.flag
                ));
                b.s(", \"target\": ");
                b.js(flow);
                b.s(&format!(
                    ", \"flow\": [\n  {{\"op\": \"actor\", \"id\": \"W{k}Data\", \"actor\": \"GameDataActor\", \
                     \"queries\": [\"EventQueryIsGameDataBool\"]}},\n  {{\"op\": \"subflow\", \"id\": \"W{k}Talk\", \
                     \"flowchart\": "
                ));
                b.js(&t.ours.0);
                b.s(", \"entry\": ");
                b.js(&t.ours.1);
                b.s("}");
                for (i, entry) in todo.iter().enumerate() {
                    b.s(&format!(",\n  {{\"op\": \"branch\", \"id\": \"W{k}If{i}\", \"before\": "));
                    b.js(&format!("@{entry}"));
                    b.s(", \"flag\": ");
                    b.js(&t.flag);
                    b.s(&format!(", \"then\": \"W{k}Talk\"}}"));
                    checked.push((flow, entry, t));
                }
                b.s("\n]}\n");
                o.emit(format!("patches/talk-when-{n}.json"), b);
                n += 1;
            }
        }
        // (what the events load: one patch of the table, each row's list once, two talks' additions merged)
        let mut rows: Vec<(&str, Vec<String>)> = Vec::new();
        for t in talks {
            for (row, list) in &t.loads {
                match rows.iter_mut().find(|(r, _)| r == row) {
                    Some((_, had)) => {
                        for add in list {
                            loaded(had, add);
                        }
                    }
                    None => rows.push((row, list.clone())),
                }
            }
        }
        let Some(table) = talks.iter().find_map(|t| t.info.as_deref()) else { return };
        if rows.is_empty() {
            return;
        }
        let mut b = Buf::default();
        b.s("{\"description\": \"the content stage: the talks under a flag, their flows loaded\", \"target\": ");
        b.js(table);
        b.s(", \"rows\": [");
        for (i, (row, list)) in rows.iter().enumerate() {
            b.s(if i > 0 { ",\n  " } else { "\n  " });
            b.s("{\"op\": \"set\", \"key\": ");
            b.js(row);
            b.s(", \"path\": \"SubFlowList\", \"value\": [");
            for (j, l) in list.iter().enumerate() {
                b.s(if j > 0 { ", " } else { "" });
                b.js(l);
            }
            b.s("]}");
        }
        b.s("\n]}\n");
        o.emit("patches/talk-when-loads.json", b);
    }

    /// Each actor of the mod's with a `talk`: the schedule its copy has (its routine's, else the one of the actor it
    /// copies), whose talk entries the talk takes the place of.
    fn talk_schedules(
        &self,
        g: &Game<'_>,
        routines: &[Routine<'_>],
        schedules: &[(usize, GameSchedule)],
    ) -> Result<Vec<(String, GameSchedule)>, OutputError> {
        let mut out = Vec::new();
        for e in self.decls.iter().filter(|e| e.kind == Kind::Actor && e.json.get("talk").is_some()) {
            if let Some((_, s)) = schedules.iter().find(|(i, _)| routines[*i].actor == e.name) {
                out.push((e.name.clone(), s.clone()));
                continue;
            }
            let from = str_field(&e.json, "from").unwrap_or_default();
            let s = match g.files {
                Some(f) if f.reads_files() => f.schedule_of(from),
                _ => Ok(GameSchedule::named(from)),
            };
            let s = s.map_err(|why| OutputError::Talk { actor: e.name.clone(), why })?;
            out.push((e.name.clone(), s));
        }
        Ok(out)
    }

    /// One new or changed actor's pack spec and its component patches, emitted in the spec's order.
    fn pack_spec(
        &self,
        o: &mut Out<'_>,
        e: &Decl,
        routines: &[Routine<'_>],
        schedules: &[(usize, GameSchedule)],
        talks: &[(String, GameSchedule)],
    ) {
        // (a changed game actor: its name and from the same, the pack builder's sign to change it in place)
        let from =
            if e.kind == Kind::ChangeActor { e.name.as_str() } else { str_field(&e.json, "from").unwrap_or_default() };
        let mut spec = format!("longshot content pack 1\nname {}\nfrom {from}\n", e.name);
        let model = self.model_of_decl(o, &e.json);
        let mesh = str_field(&e.json, "mesh");
        let skin = e.json.get("skin").and_then(Json::as_object).or_else(|| mesh.map(|_| &[][..]));
        let (mi, trees) = self.component_patches(o, e, &mut spec, model.is_some() || skin.is_some());
        // (a routine of this actor's: its schedule a component of its own, a copy of the file the actor it
        // copies names, changed; the pack builder takes that file from the RomFS where the pack has none)
        let routine = schedules.iter().map(|(i, s)| (&routines[*i], s)).find(|(r, _)| r.actor == e.name);
        let routine = routine.filter(|_| e.kind.is_actor());
        // (its talk: the event its schedule starts as Link talks to it, in the same component)
        let talk =
            str_field(&e.json, "talk").and_then(|row| talks.iter().find(|(n, _)| *n == e.name).map(|(_, s)| (row, s)));
        if routine.is_some() || talk.is_some() {
            schedule_patch(o, e, &mut spec, routine, talk);
        }
        for a in e.json.get("add").and_then(Json::as_array).unwrap_or_default() {
            let r = str_field(a, "ref").unwrap_or_default();
            match str_field(a, "file") {
                Some(file) => spec.push_str(&format!("add-file {r} {file}\n")),
                None => spec.push_str(&format!("add-from {r} {}\n", str_field(a, "from").unwrap_or_default())),
            }
        }
        for r in e.json.get("remove").and_then(Json::as_array).unwrap_or_default() {
            spec.push_str(&format!("remove {}\n", r.as_str().unwrap_or_default()));
        }
        // (its GameParameterTable's entries: each one's line, then its patch)
        for (entry, v) in e.json.get("gameParams").and_then(Json::as_object).unwrap_or_default() {
            let from = str_field(v, "from").unwrap_or("-");
            let set = v.get("set").and_then(Json::as_object).filter(|o| !o.is_empty());
            let patch = if set.is_some() { format!("packs/{}/param-{entry}.json", e.name) } else { "-".to_owned() };
            spec.push_str(&format!("param {entry} {from} {patch}\n"));
            if let Some(set) = set {
                let mut p = Buf::default();
                p.s("{\"target\": \"component\", \"ops\": [");
                let mut n = 0;
                for (k, v) in set {
                    p.sep(&mut n, ",");
                    p.s("\n  {\"op\": \"set\", \"path\": ");
                    p.js(k);
                    p.s(", \"value\": ");
                    self.put_value(&mut p, e, v);
                    p.s("}");
                }
                p.s("\n]}\n");
                o.emit(patch, p);
            }
        }
        // (each tree a component names, made into the pack: its changes, its member)
        for t in &trees {
            spec.push_str(&format!("tree {} trees/{}.json AI/{}.ainb\n", t.id, t.name, t.name));
        }
        let mesh_model = str_field(&e.json, "model").and_then(|m| o.meshes.iter().find(|(n, _)| *n == m).cloned());
        if let Some((name, donor)) = mesh_model {
            self.mesh_model_patch(o, e, &mut spec, name, &donor, mi);
        } else if let Some((mp, mf, game)) = &model {
            self.model_patch(o, e, &mut spec, (mp.as_str(), mf.as_str(), *game), mi);
        }
        if let Some(anims) = e.json.get("animations").and_then(Json::as_array) {
            self.animation_patch(o, e, &mut spec, anims);
        }
        if let Some(skin) = skin {
            self.skin_patch(o, e, &mut spec, skin, mi);
        }
        o.emit(format!("packs/{}.txt", e.name), Buf(spec.into_bytes()));
    }

    /// The patches of an actor's "params" and "components" (each one's spec line, then its patch), but for the
    /// ModelInfo component when the actor has a model or a skin (`model_info_later`): that one's changes, and the
    /// trees the values name (at most 64).
    fn component_patches<'d>(
        &'d self,
        o: &mut Out<'_>,
        e: &'d Decl,
        spec: &mut String,
        model_info_later: bool,
    ) -> (Option<&'d Json>, Vec<&'d Decl>) {
        // (the ModelInfo component's changes, written with the model's names)
        let mut mi: Option<&Json> = None;
        let mut trees: Vec<&Decl> = Vec::new();
        for (l, list) in ["params", "components"].into_iter().enumerate() {
            for (key, m) in e.json.get(list).and_then(Json::as_object).unwrap_or_default() {
                // (params name the reference with "Ref" added when it is left out; components as written, the
                // pack builder trying it then with "Ref")
                let r = if l == 0 && !key.ends_with("Ref") { format!("{key}Ref") } else { key.clone() };
                if model_info_later && ref_stem(key) == "ModelInfo" {
                    mi = Some(m);
                    continue;
                }
                spec.push_str(&format!("component {r} packs/{}/{r}.json\n", e.name));
                let mut p = Buf::default();
                p.s("{\"target\": \"component\", \"ops\": [");
                let mut n = 0;
                for (k, v) in m.as_object().unwrap_or_default() {
                    p.sep(&mut n, ",");
                    p.s("\n  {\"op\": \"set\", \"path\": ");
                    p.js(k);
                    p.s(", \"value\": ");
                    self.put_value(&mut p, e, v);
                    p.s("}");
                    if let Some(t) = self.tree_named(v)
                        && !trees.iter().any(|x| std::ptr::eq(*x, t))
                        && trees.len() < 64
                    {
                        trees.push(t);
                    }
                }
                p.s("\n]}\n");
                if n > 0 {
                    o.emit(format!("packs/{}/{r}.json", e.name), p);
                }
            }
        }
        (mi, trees)
    }

    /// The ModelInfo component of an actor's model: its model names, and the params' changes of it.
    fn model_patch(
        &self,
        o: &mut Out<'_>,
        e: &Decl,
        spec: &mut String,
        (mp, mf, game): (&str, &str, bool),
        mi: Option<&Json>,
    ) {
        let how = if game { "game-model" } else { "model" };
        spec.push_str(&format!("component ModelInfoRef packs/{}/ModelInfoRef.json\n{how} {mp} {mf}\n", e.name));
        let mut p = Buf::default();
        p.s("{\"target\": \"component\", \"ops\": [\n  {\"op\": \"set\", \"path\": \"ModelProjectName\", \"value\": ");
        p.js(mp);
        p.s("},\n  {\"op\": \"set\", \"path\": \"FmdbName\", \"value\": ");
        p.js(mf);
        p.s("}");
        self.model_info_ops(&mut p, e, mi);
        o.emit(format!("packs/{}/ModelInfoRef.json", e.name), p);
    }

    /// A glTF model's ModelInfo component and spec lines: the copy of its donor's model with the mesh and the skin's
    /// images (the skin's path, `skin-donor` naming the model copied), served as `<name>.<the donor's FmdbName>`.
    fn mesh_model_patch(
        &self,
        o: &mut Out<'_>,
        e: &Decl,
        spec: &mut String,
        name: &str,
        donor: &GameModel,
        mi: Option<&Json>,
    ) {
        let m = self.decls.iter().find(|d| d.kind == Kind::Model && d.name == name);
        let gltf = m.and_then(|m| str_field(&m.json, "gltf")).unwrap_or_default();
        spec.push_str(&format!(
            "component ModelInfoRef packs/{}/ModelInfoRef.json\nskin-model {name}\nskin-donor Model/{}.{}.bfres.zs\n\
             skin-mesh skins/{name}/mesh.{}\n",
            e.name,
            donor.project,
            donor.fmdb,
            if gltf.ends_with(".gltf") { "gltf" } else { "glb" }
        ));
        if let Some(t) = m.and_then(|m| str_field(&m.json, "wears")) {
            spec.push_str(&format!("skin-wears {t}\n"));
        }
        if let Some([r, g, b, a]) = m.and_then(|m| str_field(&m.json, "color")).and_then(hex_color) {
            spec.push_str(&format!("skin-color {r} {g} {b} {a}\n"));
        }
        for (from, to) in m.and_then(|m| m.json.get("gameTextures")).and_then(Json::as_object).unwrap_or_default() {
            if let Some(to) = to.as_str() {
                spec.push_str(&format!("skin-game {from} {to}\n"));
            }
        }
        for (k, (texture, t)) in
            m.and_then(|m| m.json.get("skin")).and_then(Json::as_object).unwrap_or_default().iter().enumerate()
        {
            spec.push_str(&format!("skin {texture} {} skins/{name}/{k}.png\n", skin_format(t)));
        }
        let mut p = Buf::default();
        p.s("{\"target\": \"component\", \"ops\": [\n  {\"op\": \"set\", \"path\": \"ModelProjectName\", \"value\": ");
        p.js(name);
        p.s("},\n  {\"op\": \"set\", \"path\": \"FmdbName\", \"value\": ");
        p.js(&donor.fmdb);
        p.s("}");
        self.model_info_ops(&mut p, e, mi);
        o.emit(format!("packs/{}/ModelInfoRef.json", e.name), p);
    }

    /// The Animation component's AnimationResources: each file's project, the first ones in their order.
    fn animation_patch(&self, o: &mut Out<'_>, e: &Decl, spec: &mut String, anims: &[Json]) {
        spec.push_str(&format!("component AnimationRef packs/{}/AnimationRef.json\n", e.name));
        let mut p = Buf::default();
        p.s("{\"target\": \"component\", \"ops\": [");
        let mut first = 0;
        for (k, m) in anims.iter().enumerate() {
            let path = if anim_last(m) {
                "AnimationResources/-".to_owned()
            } else {
                first += 1;
                format!("AnimationResources/{}", first - 1)
            };
            p.s(if k > 0 { "," } else { "" });
            p.s(&format!(
                "\n  {{\"op\": \"add\", \"path\": \"{path}\", \"value\": {{\"ModelProjectName\": \"{}_{}_A{k}\"}}}}",
                self.word, e.id
            ));
            spec.push_str(&format!("anim Model/{}_{}_A{k}.anim.bfres.zs\n", self.word, e.id));
        }
        p.s("\n]}\n");
        o.emit(format!("packs/{}/AnimationRef.json", e.name), p);
    }

    /// A skin's ModelInfo component: its project, the params' changes of it, and each texture's image.
    fn skin_patch(&self, o: &mut Out<'_>, e: &Decl, spec: &mut String, skin: &[(String, Json)], mi: Option<&Json>) {
        let project = format!("{}_{}", self.word, e.id);
        spec.push_str(&format!("component ModelInfoRef packs/{}/ModelInfoRef.json\nskin-model {project}\n", e.name));
        for (k, (texture, m)) in skin.iter().enumerate() {
            spec.push_str(&format!("skin {texture} {} skins/{}/{k}.png\n", skin_format(m), e.name));
        }
        if let Some(m) = str_field(&e.json, "mesh") {
            spec.push_str(&format!(
                "skin-mesh skins/{}/mesh.{}\n",
                e.name,
                if m.ends_with(".gltf") { "gltf" } else { "glb" }
            ));
        }
        let mut p = Buf::default();
        p.s("{\"target\": \"component\", \"ops\": [\n  {\"op\": \"set\", \"path\": \"ModelProjectName\", \"value\": ");
        p.js(&project);
        p.s("}");
        self.model_info_ops(&mut p, e, mi);
        o.emit(format!("packs/{}/ModelInfoRef.json", e.name), p);
    }

    /// The params' changes of the ModelInfo component, after its model's names, and the patch's end.
    fn model_info_ops(&self, p: &mut Buf, e: &Decl, mi: Option<&Json>) {
        for (k, v) in mi.and_then(Json::as_object).unwrap_or_default() {
            p.s(",\n  {\"op\": \"set\", \"path\": ");
            p.js(k);
            p.s(", \"value\": ");
            self.put_value(p, e, v);
            p.s("}");
        }
        p.s("\n]}\n");
    }

    /// Each tree's changes (`trees/<name>.json`), for the packs of the actors that name it.
    fn tree_specs(&self, o: &mut Out<'_>) {
        for e in self.decls.iter().filter(|e| e.kind == Kind::Tree) {
            let mut b = Buf::default();
            b.s("{\"tree\": 1, \"name\": ");
            b.js(&e.name);
            b.s(", \"from\": ");
            b.js(str_field(&e.json, "from").unwrap_or_default());
            if let Some(actor) = str_field(&e.json, "actor") {
                b.s(", \"actor\": ");
                b.js(actor);
            }
            if let Some(add) = e.json.get("add").filter(|a| count(a) > 0) {
                b.s(", \"add\": ");
                b.s(e.raw(add));
            }
            b.s(", \"patch\": ");
            b.s(e.json.get("patch").map_or("[]", |p| e.raw(p)));
            b.s("}\n");
            o.emit(format!("trees/{}.json", e.name), b);
        }
    }

    /// Each alias, the player's own game file the stage copies (`game:<from>`) to `romfs/<to>`. Made after the mod's
    /// other files: a path one of them makes already (a sound's stream, an item's icon, an animation) is that file's,
    /// and the alias is left out.
    fn aliases(&self, o: &mut Out<'_>) {
        for e in self.decls.iter().filter(|e| e.kind == Kind::Alias) {
            let path = format!("romfs/{}", e.name);
            if o.files.iter().any(|f| f.path.eq_ignore_ascii_case(&path)) {
                continue;
            }
            o.copy(path, format!("game:{}", str_field(&e.json, "from").unwrap_or_default()));
        }
    }

    /// The mod's own files the outputs copy (or make by a recipe).
    fn assets(&self, o: &mut Out<'_>) {
        for e in &self.decls {
            if e.kind.packed() {
                // (a skin's images, for the pack's step)
                for (k, (_, m)) in e.json.get("skin").and_then(Json::as_object).unwrap_or_default().iter().enumerate() {
                    o.copy(format!("skins/{}/{k}.png", e.name), skin_file(m).unwrap_or_default());
                }
                // (a mesh's glTF, for the pack's step)
                if let Some(m) = str_field(&e.json, "mesh") {
                    let ext = if m.ends_with(".gltf") { "gltf" } else { "glb" };
                    o.copy(format!("skins/{}/mesh.{ext}", e.name), m.to_owned());
                }
                // (a plain .anim.bfres made a frame: "zs:<file>")
                for (k, m) in e.json.get("animations").and_then(Json::as_array).unwrap_or_default().iter().enumerate() {
                    let f = anim_file(m).unwrap_or_default();
                    let from = if f.ends_with(".zs") { f.to_owned() } else { format!("zs:{f}") };
                    o.copy(format!("romfs/Model/{}_{}_A{k}.anim.bfres.zs", self.word, e.id), from);
                }
            }
            match e.kind {
                Kind::Sound => {
                    // (the mod's sound made the game's stream: "bwav:<loop>:<file>")
                    o.copy(format!("romfs/Sound/Resource/Stream/{}.bwav", e.name), sound_from(e));
                }
                // (a changed actor's icon: the game's own item's, under its own name)
                Kind::Item | Kind::ChangeActor => {
                    if let Some(icon) = e.json.get("icon") {
                        // (the icon and its shadow, each a PNG made a BNTX named as its file)
                        let (main, shadow) = (icon_file(icon, false), icon_file(icon, true));
                        o.copy(
                            format!("romfs/UI/Tex/Icon/{}.bntx.zs", e.name),
                            format!("bntx:bc7-srgb:{}", main.unwrap_or_default()),
                        );
                        o.copy(
                            format!("romfs/UI/Tex/IconSh/{}_Sh.bntx.zs", e.name),
                            format!("bntx:bc7-srgb:{}", shadow.unwrap_or_default()),
                        );
                    }
                }
                Kind::Model if e.json.get("gltf").is_some() => {
                    // (a glTF model's mesh and images, for the packs' step that makes its model)
                    let gltf = str_field(&e.json, "gltf").unwrap_or_default();
                    let ext = if gltf.ends_with(".gltf") { "gltf" } else { "glb" };
                    o.copy(format!("skins/{}/mesh.{ext}", e.name), gltf.to_owned());
                    for (k, (_, m)) in
                        e.json.get("skin").and_then(Json::as_object).unwrap_or_default().iter().enumerate()
                    {
                        o.copy(format!("skins/{}/{k}.png", e.name), skin_file(m).unwrap_or_default());
                    }
                }
                Kind::Model => {
                    o.copy(
                        format!("romfs/Model/{0}.{0}.bfres.zs", e.name),
                        str_field(&e.json, "file").unwrap_or_default(),
                    );
                    for t in e.json.get("textures").and_then(Json::as_array).unwrap_or_default() {
                        // (a PNG made a BNTX: "bntx:<format>:<file>")
                        let f = model_texture_file(t).unwrap_or_default();
                        let name = super::cut(texture_name_of(f), 250);
                        let from = if f.ends_with(".png") { model_png_from(t, f) } else { f.to_owned() };
                        o.copy(format!("romfs/Tex/{name}.bntx.zs"), from);
                    }
                }
                _ => {}
            }
        }
    }

    /// The pause menu's slots: each item's "slot" as an add to the actors of the slot that has its "with" (the table's
    /// lists of dictionaries, each with an "Actor" list of alternatives, the first holding an ActorShort of that name),
    /// a copy of that alternative with the item's name for its ActorShort (its strings and switches). `None` when no
    /// item has a slot.
    fn pouch_patch(&self, g: &Game<'_>) -> Result<Option<Buf>, OutputError> {
        let mut out = Buf::default();
        let mut table: Option<Node> = None;
        let mut any = 0;
        for e in self.decls.iter().filter(|e| e.kind == Kind::Item) {
            let Some(slot) = e.json.get("slot") else { continue };
            let independent = str_field(slot, "id");
            let with = str_field(slot, "with").or_else(|| str_field(&e.json, "from")).unwrap_or_default();
            if table.is_none() {
                let bytes = g.pouch_table.zip(g.files).and_then(|(t, f)| f.file(t));
                let root =
                    bytes.and_then(|b| Document::read(&b).ok()).and_then(|d| d.root).filter(|r| r.as_dict().is_some());
                let Some(root) = root else {
                    return Err(OutputError::NoPouchTable {
                        item: e.name.clone(),
                        table: g.pouch_table.unwrap_or("UI/Pouch/PouchTable").to_owned(),
                    });
                };
                table = Some(root);
                out.s("{\"description\": \"the content stage: pause-menu slots\", \"target\": ");
                out.js(g.pouch_table.unwrap_or_default());
                out.s(", \"ops\": [");
            }
            let root = table
                .as_ref()
                .and_then(Node::as_dict)
                .ok_or_else(|| OutputError::NoSlot { item: e.name.clone(), with: with.to_owned() })?;
            // (the table's lists in their keys' order, each slot, each alternative)
            let found = root.iter().find_map(|(list, arr)| {
                if independent.is_some() && list != b"ItemArray" {
                    return None;
                }
                arr.as_array()?.iter().enumerate().find_map(|(s, sl)| {
                    let alts = sl.get("Actor")?.as_array()?;
                    alts.iter()
                        .find(|a| a.get("ActorShort").and_then(Node::as_bytes) == Some(with.as_bytes()))
                        .map(|a| (list, s, a))
                })
            });
            let Some((list, at, alt)) = found else {
                return Err(OutputError::NoSlot { item: e.name.clone(), with: with.to_owned() });
            };
            out.s(if any > 0 { ",\n  " } else { "\n  " });
            any += 1;
            out.s("{\"op\": \"add\", \"path\": \"");
            // (the list's key as a JSON pointer's part: ~0 a '~', ~1 a '/')
            for &ch in list {
                match ch {
                    b'~' => out.s("~0"),
                    b'/' => out.s("~1"),
                    c => out.0.push(c),
                }
            }
            if let Some(id) = independent {
                // Keep the native row indices and upgrade alternatives intact.
                // The shortcut can list the item before its pause pane exists.
                out.s("/-\", \"value\": {\"BtnName\": ");
                out.js(&format!("Pa_{}_{id}", self.word));
                out.s(", \"Actor\": [{\"ActorShort\": ");
                out.js(&e.name);
                if let Some(model) = alt.get("PouchActorShort").and_then(Node::as_bytes) {
                    out.s(", \"PouchActorShort\": ");
                    out.jstr(model);
                }
                out.s(", \"IsUsableAdult\": true, \"IsUsableChild\": true}]}}");
                continue;
            }
            out.s(&format!("/{at}/Actor/-\", \"value\": {{"));
            let mut f = 0;
            for (k, v) in alt.as_dict().map(|d| d.iter().collect::<Vec<_>>()).unwrap_or_default() {
                let name = k == b"ActorShort";
                if !name && !matches!(v, Node::String(_) | Node::Bool(_)) {
                    continue;
                }
                if f > 0 {
                    out.s(", ");
                }
                f += 1;
                out.jstr(k);
                out.s(": ");
                match v {
                    _ if name => out.js(&e.name),
                    Node::String(s) => out.jstr(s),
                    Node::Bool(b) => out.s(if *b { "true" } else { "false" }),
                    _ => {}
                }
            }
            out.s("}}");
        }
        if any == 0 {
            return Ok(None);
        }
        out.s("\n]}\n");
        Ok(Some(out))
    }
}

/// The game's base of a schedule's talk entry.
const ON_PLAYER_TALK: &str = "Work/AISchedule/OnPlayerTalk/OnPlayerTalkBase.game__aischedule__OnPlayerTalk.gyml";
/// The type of a schedule's talk entry.
const ON_PLAYER_TALK_TYPE: &str = "game__aischedule__OnPlayerTalk";

/// The event a talk entry names for an EventSetting row.
fn talk_event(row: &str) -> String {
    format!("Work/Event/EventSetting/{row}.engine__event__EventSettingParam.gyml")
}

/// The EventSetting row a talk entry's event names (`Work/Event/EventSetting/<row>.engine__event__EventSettingParam.gyml`).
fn talk_row(event: &str) -> Option<&str> {
    let row = event.strip_prefix("Work/Event/EventSetting/")?.strip_suffix(".engine__event__EventSettingParam.gyml")?;
    (!row.is_empty() && !row.contains('/')).then_some(row)
}

/// The game file of the flow an EventSetting row names (`Work/Event/EventFlow/<name>.evfc`):
/// `Event/EventFlow/<name>.bfevfl.zs`.
fn flow_file(name: &str) -> Option<String> {
    let flow = name.strip_prefix("Work/Event/EventFlow/")?.strip_suffix(".evfc")?;
    (!flow.is_empty() && !flow.contains('/')).then(|| format!("Event/EventFlow/{flow}.bfevfl.zs"))
}

/// A switch's answer sent where another goes: the switch's event, the answer, the answer it goes like.
type CaseOp = (String, u32, u32);

/// Each routine's actor's schedule (`(the routine's index, the schedule)`) and its talk copied, in the same order
/// ([`Content::routine_schedules`]).
type RoutineSchedules = (Vec<(usize, GameSchedule)>, Vec<TalkCopy>);

/// A routine's character's own talk copied to the actions of its day ([`talk_copy`]).
#[derive(Debug, Default)]
struct TalkCopy {
    /// Each flow patched (its file), and its switches' answers that go where another goes: (the switch's event, the
    /// answer, the answer it goes like).
    flows: Vec<(String, Vec<CaseOp>)>,
    /// Why its talk is not copied: it is not read (no events' table, no such row, no flow file), a flow it calls asks
    /// the action too, or a switch has no line of its own to copy. `None`: copied, or nothing to copy (no talk, or a
    /// talk that never asks the action and so answers everywhere).
    not: Option<String>,
}

/// The flows its talk calls that are not its own (each flowchart and entry point): the first that asks the action
/// itself ([`crate::evfl::ACTION_QUERY`]), through the ones those call (at most 32 read); `None` when none does (or
/// one cannot be read: the game's file, as it is).
fn asked_elsewhere(files: &dyn GameFiles, calls: &[(String, String)]) -> Option<String> {
    let mut todo: Vec<(String, String)> = calls.to_vec();
    let mut seen: Vec<(String, String)> = Vec::new();
    while let Some(call) = todo.pop() {
        if seen.contains(&call) || seen.len() >= 32 {
            continue;
        }
        seen.push(call.clone());
        let file = format!("Event/EventFlow/{}.bfevfl.zs", call.0);
        let Some(asks) = files.file(&file).and_then(|b| crate::evfl::action_switches(&b, &call.1).ok()) else {
            continue;
        };
        if !asks.switches.is_empty() {
            return Some(format!("it calls {} of {file}, which asks it too and is the talk of others", call.1));
        }
        todo.extend(asks.calls);
    }
    None
}

/// The answer of `sw` a day's answer `v` its talk has no line for goes like: the same of the first place of its game
/// day it has a line for (`his`: its game day's numbers, [`game_numbers`]), at the place for a place and a walk, on the
/// way for the way (else the other), else its first case that has a line.
fn copied_from(sw: &crate::evfl::ActionSwitch, v: u32, his: &[usize]) -> Option<u32> {
    let phase = if v == crate::evfl::WALK_ANSWER { 0 } else { v % 2 };
    let at = |n: usize, p: u32| 2 * (u32::try_from(n).unwrap_or(1).max(1) - 1) + p;
    his.iter()
        .map(|&n| at(n, phase))
        .chain(his.iter().map(|&n| at(n, 1 - phase)))
        .chain(sw.cases.iter().filter(|c| c.1).map(|c| c.0))
        .find(|&a| sw.answers(a))
}

/// A talk's flow (its file) and the switches on [`crate::evfl::ACTION_QUERY`] its entry points reach there, each once.
type FlowSwitches = (String, Vec<crate::evfl::ActionSwitch>);

/// The character's own talk as its schedule starts it: each of its talks' flows (its schedule's talk rows, read in the
/// game's events' table) and the switches on [`crate::evfl::ACTION_QUERY`] its entry points reach there. None for a
/// character with no talk. Or why it is not read: no events' table, no such row, no flow file, or a flow it calls
/// asks the action too.
fn talk_switches(g: &Game<'_>, files: &dyn GameFiles, s: &GameSchedule) -> Result<Vec<FlowSwitches>, String> {
    if s.talk_rows.is_empty() {
        return Ok(Vec::new());
    }
    let Some(table_path) = g.event_setting.filter(|_| files.reads_files()) else {
        return Err("the game's events' table is not read".to_owned());
    };
    let table = match files.file(table_path).map(|b| Document::read(&b)) {
        Some(Ok(d)) => d,
        Some(Err(e)) => return Err(format!("{table_path} cannot be read ({e})")),
        None => return Err(format!("the game has no {table_path}")),
    };
    let rows = table.root.as_ref().and_then(Node::as_array).map_or(&[][..], Vec::as_slice);
    // (each flow, and the entry points of it the talks start at)
    let mut talks: Vec<(String, Vec<&str>)> = Vec::new();
    for row in &s.talk_rows {
        let Some(found) = rows.iter().find(|n| n.get("__RowId").and_then(Node::text) == Some(row.as_str())) else {
            return Err(format!("its talk {row} is no row of {table_path}"));
        };
        let flow = found.get("FlowchartFileName").and_then(Node::text).and_then(flow_file);
        let (Some(flow), Some(entry)) = (flow, found.get("EntryPointName").and_then(Node::text)) else {
            return Err(format!("its talk {row} names no flow and entry point"));
        };
        match talks.iter_mut().find(|(f, _)| *f == flow) {
            Some((_, entries)) if entries.contains(&entry) => {}
            Some((_, entries)) => entries.push(entry),
            None => talks.push((flow, vec![entry])),
        }
    }
    let mut out = Vec::new();
    for (flow, entries) in talks {
        let Some(bytes) = files.file(&flow) else { return Err(format!("the game has no file {flow}")) };
        let mut switches: Vec<crate::evfl::ActionSwitch> = Vec::new();
        for entry in entries {
            let asks = crate::evfl::action_switches(&bytes, entry).map_err(|e| format!("{flow}: {e}"))?;
            if let Some(why) = asked_elsewhere(files, &asks.calls) {
                return Err(format!("{flow}'s {entry}: {why}"));
            }
            for sw in asks.switches {
                if !switches.iter().any(|s| s.name == sw.name) {
                    switches.push(sw);
                }
            }
        }
        if !switches.is_empty() {
            out.push((flow, switches));
        }
    }
    Ok(out)
}

/// The answers a routine's day gives its talk's switches: two a place ([`Routine::places`]' numbers: `2(n-1)` at
/// `Action<n>`, `2n-1` on the way there), and the walk's [`crate::evfl::WALK_ANSWER`].
fn day_answers(r: &Routine<'_>) -> Vec<u32> {
    let mut used: Vec<u32> = Vec::new();
    for (n, _) in r.places() {
        let n = u32::try_from(n).unwrap_or(1).max(1);
        used.extend([2 * (n - 1), 2 * n - 1]);
    }
    if r.actions.iter().any(|a| a.go.is_none()) {
        used.push(crate::evfl::WALK_ANSWER);
    }
    used
}

/// The character's own talk copied to the actions of a routine's day: each switch its talk reaches
/// ([`talk_switches`]) sends every answer the day uses ([`day_answers`]) that it has no line for where one of its own
/// goes ([`copied_from`]). Its other answers stay as they are. Not copied when the talk is not read (`talk`'s why), or a
/// switch has no line of its own to copy.
fn talk_copy(r: &Routine<'_>, s: &GameSchedule, talk: &Result<Vec<FlowSwitches>, String>) -> TalkCopy {
    let not = |why: String| TalkCopy { flows: Vec::new(), not: Some(why) };
    let flows = match talk {
        Ok(flows) => flows,
        Err(why) => return not(why.clone()),
    };
    let used = day_answers(r);
    let his = game_numbers(s);
    let mut out = TalkCopy::default();
    for (flow, switches) in flows {
        let mut ops: Vec<CaseOp> = Vec::new();
        for sw in switches {
            for &v in &used {
                if sw.answers(v) || ops.iter().any(|(n, a, _)| *n == sw.name && *a == v) {
                    continue;
                }
                let Some(like) = copied_from(sw, v, &his) else {
                    return not(format!("{flow}: its switch {} has no line of its own to copy", sw.name));
                };
                ops.push((sw.name.clone(), v, like));
            }
        }
        if !ops.is_empty() {
            out.flows.push((flow.clone(), ops));
        }
    }
    out
}

/// Why two characters' talks clash: `first`'s and `then`'s talks are one switch of `flow`, and their days send its
/// `answer` (one the switch has no line for) to two lines of their own.
fn talk_clash(first: &str, then: &str, flow: &str, answer: u32) -> String {
    if answer == crate::evfl::WALK_ANSWER {
        format!(
            "{first} and {then} both walk a path, and their talks are one flow ({flow}), which has no line for a walk: \
             its walk's answer is one for both, and their game days would copy different lines to it: a walk for one \
             of them only, or a talk of the mod's (changeActor's talk)"
        )
    } else {
        format!(
            "{first} and {then} both go to Action{} and their talks are one flow ({flow}), which has no line there: \
             its answer is one for both, and their game days would copy different lines to it: other places, or a \
             talk of the mod's (changeActor's talk)",
            answer / 2 + 1
        )
    }
}

/// The numbers of each actor's places (`schedules`' order, `talks` each one's talk as read): those its game day uses
/// first ([`game_numbers`], so its own talk answers there as it always did), then numbers of its own.
///
/// Characters whose talks reach one switch share it: the game's switch asks the speaker's own action, so a number is
/// a line of whoever stands at it. A number another of these characters' places takes is not taken again (unless
/// their game days are the same: their copies then go to the same lines), and the numbers the switch has lines for
/// come last (another character's of the game's, as far as the stage can tell): each copy then sends an answer of the
/// character's alone, to a line of its own ([`talk_copy`]). Refused when the nine numbers run out on such a switch. A
/// character whose talk asks nothing (or is not read) takes the numbers it always took: its game day's, then the
/// others from 1.
fn shared_numbers(
    routines: &[Routine<'_>],
    schedules: &[(usize, GameSchedule)],
    talks: &[Result<Vec<FlowSwitches>, String>],
) -> Result<Vec<Vec<usize>>, OutputError> {
    let games: Vec<Vec<usize>> = schedules.iter().map(|(_, s)| game_numbers(s)).collect();
    let switches_of = |k: usize| -> Vec<(&str, &crate::evfl::ActionSwitch)> {
        match &talks[k] {
            Ok(flows) => flows.iter().flat_map(|(f, sws)| sws.iter().map(move |sw| (f.as_str(), sw))).collect(),
            Err(_) => Vec::new(),
        }
    };
    // (the numbers each character's places take on each switch: (flow, switch, number, the character))
    let mut taken: Vec<(&str, &str, usize, usize)> = Vec::new();
    for (k, (i, _)) in schedules.iter().enumerate() {
        for n in games[k].iter().take(routines[*i].place_count()) {
            for (flow, sw) in switches_of(k) {
                taken.push((flow, sw.name.as_str(), *n, k));
            }
        }
    }
    let mut out = Vec::new();
    for (k, (i, s)) in schedules.iter().enumerate() {
        let r = &routines[*i];
        let switches = switches_of(k);
        if switches.is_empty() {
            out.push(place_numbers(Some(s)));
            continue;
        }
        let need = r.place_count().saturating_sub(games[k].len());
        let free = |n: usize| {
            !games[k].contains(&n)
                && !switches.iter().any(|(flow, sw)| {
                    taken
                        .iter()
                        .any(|t| t.0 == *flow && t.1 == sw.name && t.2 == n && t.3 != k && games[t.3] != games[k])
                })
        };
        let lined = |n: usize| {
            let n = u32::try_from(n).unwrap_or(1);
            switches.iter().any(|(_, sw)| sw.answers(2 * (n - 1)) || sw.answers(2 * n - 1))
        };
        let all = 1..=crate::plan::SCHEDULE_PLACES;
        let mut chosen: Vec<usize> = all.clone().filter(|&n| free(n) && !lined(n)).collect();
        chosen.extend(all.clone().filter(|&n| free(n) && lined(n)));
        if chosen.len() < need {
            let mut others: Vec<&str> = Vec::new();
            for t in &taken {
                if t.3 != k && switches.iter().any(|(f, sw)| t.0 == *f && t.1 == sw.name) {
                    let who = routines[schedules[t.3].0].actor;
                    if !others.contains(&who) {
                        others.push(who);
                    }
                }
            }
            let mut flows: Vec<&str> = switches.iter().map(|(f, _)| *f).collect();
            flows.dedup();
            return Err(OutputError::Patrol {
                kind: r.decl.kind.name(),
                placement: r.decl.name.clone(),
                why: format!(
                    "the talk of {} is one flow with {}'s ({}): its {} places need {need} numbers (Action1 to \
                     Action{}) besides its game day's, and {} are left, the others' places taking the rest: fewer \
                     places, or a talk of the mod's (changeActor's talk)",
                    r.actor,
                    others.join(", "),
                    flows.join(", "),
                    r.place_count(),
                    crate::plan::SCHEDULE_PLACES,
                    chosen.len()
                ),
            });
        }
        chosen.truncate(need);
        for n in &chosen {
            for &(flow, sw) in &switches {
                taken.push((flow, sw.name.as_str(), *n, k));
            }
        }
        let mut numbers = games[k].clone();
        numbers.extend(chosen);
        let rest: Vec<usize> = all.filter(|n| !numbers.contains(n)).collect();
        numbers.extend(rest);
        out.push(numbers);
    }
    Ok(out)
}

/// The path of the events' table, up to its product number (a mod's patch of it names any).
const EVENT_SETTING_TABLE: &str = "RSDB/EventSetting.";
/// The path of the game's table of what each event loads (its flow's sub-flows), up to its product number.
const EVENT_INFO_TABLE: &str = "RSDB/GameAnalyzedEventInfo.";

/// The table of what each event loads beside the events' table `events` (`RSDB/EventSetting.Product.<n>...`): the
/// game ships the two of one product number (`RSDB/GameAnalyzedEventInfo.Product.<n>...`).
fn event_info_of(events: &str) -> String {
    events.replacen(EVENT_SETTING_TABLE, EVENT_INFO_TABLE, 1)
}

/// A table of the game's (a BYML array of rows), or why it cannot be read.
fn read_table(files: &dyn GameFiles, path: &str) -> Result<Document, String> {
    match files.file(path).map(|b| Document::read(&b)) {
        Some(Ok(d)) => Ok(d),
        Some(Err(e)) => Err(format!("{path} cannot be read ({e})")),
        None => Err(format!("the game has no {path}")),
    }
}

/// The flow an EventSetting row names (`Work/Event/EventFlow/<name>.evfc`): its name, as a subflow calls it.
fn flow_name(name: &str) -> Option<&str> {
    let flow = name.strip_prefix("Work/Event/EventFlow/")?.strip_suffix(".evfc")?;
    (!flow.is_empty() && !flow.contains('/')).then_some(flow)
}

/// A rows op's text of `key`: its whole row's (`value`), else what it sets.
fn op_text(op: &Json, key: &str) -> Option<String> {
    let v = op.get("value").and_then(|v| v.get(key)).or_else(|| op.get("set").and_then(|s| s.get(key)))?;
    v.as_str().map(str::to_owned)
}

/// A rows op's list of texts of `key`: its whole row's (`value`), else what it sets.
fn op_list(op: &Json, key: &str) -> Option<Vec<String>> {
    let v = op.get("value").and_then(|v| v.get(key)).or_else(|| op.get("set").and_then(|s| s.get(key)))?;
    Some(v.as_array()?.iter().filter_map(Json::as_str).map(str::to_owned).collect())
}

/// `add` put into a list of flows an event loads, once, at its place in the list's order (the game's lists are in
/// the order of their names, letters' case aside).
fn loaded(list: &mut Vec<String>, add: &str) {
    if list.iter().any(|l| l == add) {
        return;
    }
    let key = add.to_ascii_lowercase();
    let at = list.iter().position(|l| l.to_ascii_lowercase() > key).unwrap_or(list.len());
    list.insert(at, add.to_owned());
}

/// A game character's talk of the mod's said under a flag ([`Content::flag_talks`]).
struct FlagTalk<'d> {
    /// Its `changeActor`.
    decl: &'d Decl,
    /// The flag, as the flow's check names it.
    flag: String,
    /// The mod's flow (its name, as a subflow calls it) and its entry point.
    ours: (String, String),
    /// Each of the game's flows its talks start (the file), with their entry points.
    flows: Vec<(String, Vec<String>)>,
    /// The other rows of the events' table that start at one of those entry points (another's talk through them).
    others: Vec<String>,
    /// Each row of the events' table that starts at one of them, and what it loads with the mod's flow added.
    loads: Vec<(String, Vec<String>)>,
    /// The table of what each event loads, when read.
    info: Option<String>,
}

/// A changed game actor whose `talk` is its only change.
fn talk_alone(e: &Decl) -> bool {
    e.kind == Kind::ChangeActor
        && e.json.get("talk").is_some()
        && e.json.as_object().is_some_and(|o| o.iter().all(|(k, _)| matches!(k.as_str(), "actor" | "talk" | "when")))
}

/// An actor's `talk` in its schedule: each schedule's `EventEntry` (the default's, the story's) the one talk, an
/// EventSetting row's (`RSDB/EventSetting`) by its name, set where the schedule has entries and added where not. Its
/// other entries go (a near balloon, a gathering): what they start is the actor's it copies.
fn talk_ops(row: &str, s: &GameSchedule) -> Vec<String> {
    let entry = format!(
        "[{{\"$parent\": \"{ON_PLAYER_TALK}\", \"$type\": \"{ON_PLAYER_TALK_TYPE}\", \"EventName\": \"{}\"}}]",
        talk_event(row)
    );
    let mut each: Vec<(String, bool)> = Vec::new();
    if s.default {
        each.push(("DefaultSchedule".to_owned(), s.entries.first() == Some(&true)));
    }
    for n in 0..s.conditional.len() {
        each.push((format!("ConditionalSchedule/{n}"), s.entries.get(n + 1) == Some(&true)));
    }
    each.into_iter()
        .map(|(at, has)| {
            let op = if has { "set" } else { "add" };
            format!("{{\"op\": \"{op}\", \"path\": \"{at}/EventEntry\", \"value\": {entry}}}")
        })
        .collect()
}

/// A routine's schedule and a talk as an actor's own AIScheduleRef component: its spec line and its patch.
fn schedule_patch(
    o: &mut Out<'_>,
    e: &Decl,
    spec: &mut String,
    routine: Option<(&Routine<'_>, &GameSchedule)>,
    talk: Option<(&str, &GameSchedule)>,
) {
    spec.push_str(&format!("component AIScheduleRef packs/{}/AIScheduleRef.json\n", e.name));
    let mut p = Buf::default();
    p.s("{\"target\": \"component\", \"ops\": [");
    let mut ops = routine.map(|(r, s)| Content::schedule_ops(r, s)).unwrap_or_default();
    ops.extend(talk.map(|(row, s)| talk_ops(row, s)).unwrap_or_default());
    for (n, op) in ops.iter().enumerate() {
        p.s(if n > 0 { ",\n  " } else { "\n  " });
        p.s(op);
    }
    p.s("\n]}\n");
    o.emit(format!("packs/{}/AIScheduleRef.json", e.name), p);
}

/// A routine's schedule as the patch file the stage writes, and its ops' count: a keys patch of the game actor's
/// schedule file, or (`own`: a mod's own actor) the ops of its pack's AIScheduleRef component
/// ([`Content::schedule_ops`]).
fn schedule_patch_file(
    own: bool,
    r: &Routine<'_>,
    s: &GameSchedule,
    silent: &[String],
    not_copied: Option<&str>,
) -> (Buf, usize) {
    let mut b = Buf::default();
    if own {
        b.s("{\"target\": \"component\", \"ops\": [");
    } else {
        // (said in the patch: where the character's own talk may have no answer ([`Routine::silent`]))
        let note = if silent.is_empty() {
            String::new()
        } else {
            let why = not_copied.map(|w| format!("; not copied there: {w}")).unwrap_or_default();
            format!("; its own talk may not answer at {} ({}{why})", silent.join(", "), Routine::game_day(s))
        };
        b.s(&format!(
            "{{\"description\": \"the content stage: the {} of {}{note}\", \"target\": ",
            r.decl.kind.name(),
            r.actor
        ));
        b.js(&s.file);
        b.s(", \"ops\": [");
    }
    let ops = Content::schedule_ops(r, s);
    for (n, op) in ops.iter().enumerate() {
        b.s(if n > 0 { ",\n  " } else { "\n  " });
        b.s(op);
    }
    b.s("\n]}\n");
    (b, ops.len())
}

/// A patrol or a schedule: who walks, in which map file, and what it does through the day.
struct Routine<'a> {
    /// Its declaration, named by the placement's id.
    decl: &'a Decl,
    /// The actor placed there: the game's, or the mod's own (its game name).
    actor: &'a str,
    /// The placement's id.
    placement: u64,
    /// The map file of the placement, the rail and the places gone to.
    file: String,
    /// The path walked (its id, its rail's), if any action walks.
    rail: Option<&'a str>,
    /// Its actions, in their order.
    actions: Vec<Action<'a>>,
    /// The numbers its places take, the first place's first ([`shared_numbers`]): empty until its actor's schedule is
    /// read, 1, 2, 3... then.
    numbers: Vec<usize>,
}

impl<'a> Routine<'a> {
    /// The actions that go to a place, each with its number: the number of its anchor (`AnchorAction<n>`) and of the
    /// schedule's action that goes there (`Action<n>`). The numbers are [`Routine::numbers`]: those the actor's game
    /// day uses, in its order, then others ([`shared_numbers`]); with no schedule read, 1, 2, 3.
    fn places(&self) -> impl Iterator<Item = (usize, &Action<'a>)> {
        let numbers = if self.numbers.is_empty() { place_numbers(None) } else { self.numbers.clone() };
        self.actions.iter().filter(|a| a.go.is_some()).enumerate().map(move |(k, a)| (numbers[k.min(8)], a))
    }

    /// How many of its actions go to a place.
    fn place_count(&self) -> usize {
        self.actions.iter().filter(|a| a.go.is_some()).count()
    }

    /// The actions the actor's own talk may have no answer at, in words (`place 4`, `its walk`): a place past the
    /// numbers its game day goes to, a walk when its game day has none, in the states it can be talked in
    /// ([`talking_actions`]). The game's talks that ask which action the character is at
    /// (`EventQueryAIScheduleCheckActorActionAll`) answer for their own day's actions and end at once for the others.
    /// None when no state it talks in has actions: the game's schedule was not read, the character has no talk to
    /// keep, or no day where it talks.
    fn silent(&self, s: &GameSchedule) -> Vec<String> {
        if talking_actions(s).next().is_none() {
            return Vec::new();
        }
        let known = game_numbers(s).len();
        let mut out: Vec<String> = (known..self.actions.iter().filter(|a| a.go.is_some()).count())
            .map(|k| format!("place {}", k + 1))
            .collect();
        let wander = crate::patch::flag_hash(SCHEDULE_WANDER.as_bytes());
        let walks = talking_actions(s).any(|a| a.kind == wander);
        if !walks && self.actions.iter().any(|a| a.go.is_none()) {
            out.push("its walk".to_owned());
        }
        out
    }

    /// What the actor's game day does, in words: for a message about its talk.
    fn game_day(s: &GameSchedule) -> String {
        let wander = crate::patch::flag_hash(SCHEDULE_WANDER.as_bytes());
        let walks = talking_actions(s).any(|a| a.kind == wander);
        let n = game_numbers(s).len();
        format!(
            "its game day goes to {n} place{} and {}",
            if n == 1 { "" } else { "s" },
            if walks { "walks a path" } else { "walks no path" }
        )
    }
}

/// The game's actions of the schedules that have a talk (the default's, then the story's): a state the character
/// cannot be talked in never starts its talk, so its actions say nothing of what the talk answers.
fn talking_actions(s: &GameSchedule) -> impl Iterator<Item = &GameAction> {
    s.game_actions
        .iter()
        .enumerate()
        .filter(|(k, _)| s.talks.get(*k).is_some_and(|t| !t.is_empty()))
        .flat_map(|(_, a)| a)
}

/// The numbers of the places the game's own schedules go to (`Action<n>`, 1 to 9) in the states the character talks
/// in ([`talking_actions`]), in the order they first come: the default schedule's actions, then each story
/// schedule's. An action with no `ActionType` is the first kind (`Action1`), as the game reads a key left out.
fn game_numbers(s: &GameSchedule) -> Vec<usize> {
    let hashes: Vec<u32> =
        (1..=crate::plan::SCHEDULE_PLACES).map(|n| crate::patch::flag_hash(format!("Action{n}").as_bytes())).collect();
    let mut out = Vec::new();
    for a in talking_actions(s) {
        let n = if a.kind == 0 { Some(1) } else { hashes.iter().position(|h| *h == a.kind).map(|k| k + 1) };
        if let Some(n) = n.filter(|n| !out.contains(n)) {
            out.push(n);
        }
    }
    out
}

/// The numbers a routine's places take, the first place's first: the game's own day's ([`game_numbers`]), then the
/// numbers it does not use, from 1. Nine of them, each once.
fn place_numbers(s: Option<&GameSchedule>) -> Vec<usize> {
    let mut out = s.map(game_numbers).unwrap_or_default();
    for n in 1..=crate::plan::SCHEDULE_PLACES {
        if !out.contains(&n) {
            out.push(n);
        }
    }
    out
}

/// The schedule's time division that holds at every hour, as the game's schedules name it (its hash is what the
/// file has: 3710534274).
const SCHEDULE_ALWAYS: &str = "Always";
/// The time division of a day of several actions, each from its start time (2456755292).
const SCHEDULE_FREE: &str = "Free";
/// The schedule's action of walking the Guide rail the placement names (1644798398).
const SCHEDULE_WANDER: &str = "Wander1";

/// The `Setting` keys of the game's action that are that action's, not the character's: how it moves there and
/// whether it runs (a routine's gait is its own), what it does at the game's place, its sleep, its gathering, its
/// rain. They stay out of a routine's action.
const ACTION_KEYS: [&str; 12] = [
    "ArrivalAS",
    "CanAwake",
    "ChaseAS",
    "EventContinueArrivalAS",
    "IsAlignmentWaitPosition",
    "IsChase",
    "IsFlyMove",
    "IsForceArrived",
    "IsSleepInBed",
    "MovingAS",
    "MovingUpperAS",
    "WaitArrivalAS",
];
/// Prefixes of more such keys (`GatheringStateType`, `RainyMovingAS`, ...).
const ACTION_KEY_PREFIXES: [&str; 2] = ["Gathering", "Rainy"];
/// Keys of the posture an action holds (seated, asleep): kept only from the game's action of the same kind.
const POSTURE_KEYS: [&str; 2] = ["PostureTypeWhenWait", "PostureTypeWhenWalk"];

/// One of a routine's action's own `Setting` keys: its name, its value as JSON, its type as a patch names it, and
/// whether it is only for when the game's action has none.
type OwnKey = (&'static str, String, &'static str, bool);

/// Whether an action's kind (the hash of its `ActionType`) is `<stem><n>`, the game's `Wander1`... or `Action1`...
fn kind_is(kind: u32, stem: &str) -> bool {
    (1..=32).any(|n| crate::patch::flag_hash(format!("{stem}{n}").as_bytes()) == kind)
}

/// A routine's action's `Setting` as the game's schedule (its `actions`) has the character's: from the game's first
/// action of the same kind (a walk's from a `Wander<n>`, a place's from an `Action<n>`), else from its first, without
/// the keys that are that action's ([`ACTION_KEYS`]; a posture too from an action of another kind). Each key's value
/// as JSON, with its type as a patch names it.
fn game_setting(actions: &[GameAction], walk: bool) -> Vec<(String, String, &'static str)> {
    let stem = if walk { "Wander" } else { "Action" };
    let same = actions.iter().find(|a| kind_is(a.kind, stem));
    let Some(base) = same.or(actions.first()) else { return Vec::new() };
    base.setting
        .iter()
        .filter(|(k, _)| {
            !ACTION_KEYS.contains(&k.as_str())
                && !ACTION_KEY_PREFIXES.iter().any(|p| k.starts_with(p))
                && (same.is_some() || !POSTURE_KEYS.contains(&k.as_str()))
        })
        .filter_map(|(k, v)| {
            let (json, ty) = match v {
                Node::Bool(b) => (b.to_string(), "bool"),
                Node::Int(n) => (n.to_string(), "int"),
                Node::UInt(n) => (n.to_string(), "uint"),
                Node::Int64(n) => (n.to_string(), "int64"),
                Node::UInt64(n) => (n.to_string(), "uint64"),
                // (a float's exact value as a double, which reads back to the same float: 9 digits can round
                // f32::MAX past a float's range)
                Node::Float(x) if x.is_finite() => (format!("{:?}", f64::from(*x)), "float"),
                Node::Double(x) if x.is_finite() => (format!("{x:?}"), "double"),
                // (a string that is not UTF-8 cannot be a patch's: it stays out, never rewritten)
                Node::String(t) => (json_str(std::str::from_utf8(t).ok()?.as_bytes()), "string"),
                Node::Null => ("null".to_owned(), "null"),
                _ => return None,
            };
            Some((k.clone(), json, ty))
        })
        .collect()
}

/// How a model's PNG texture is made (the output's recipe `bntx:<format>:<file>`): bc7 or rgba8, sRGB (colour, the
/// default) or unorm.
fn model_png_from(t: &Json, file: &str) -> String {
    let obj = t.as_object().is_some();
    let format = if obj { str_field(t, "format") } else { None }.unwrap_or("bc7");
    let space = if obj && t.get("srgb") == Some(&Json::Bool(false)) { "unorm" } else { "srgb" };
    format!("bntx:{format}-{space}:{file}")
}

/// A sound's recipe: `bwav:<loop>:<file>`, the loop "game" (as the stream it replaces), "none", or the sample (at
/// 48 kHz) it starts at.
fn sound_from(e: &Decl) -> String {
    let how = match (e.json.get("loop"), e.json.get("loopStart").and_then(Json::as_f64)) {
        (_, Some(start)) => format!("{}", (start * 48000.0 + 0.5) as i64),
        (Some(l), None) => (if l == &Json::Bool(true) { "0" } else { "none" }).to_owned(),
        (None, None) => "game".to_owned(),
    };
    format!("bwav:{how}:{}", str_field(&e.json, "file").unwrap_or_default())
}

/// The game's SRTHash of a placement is not known (docs/dev/reference/content.md): this is the FNV-1a 32 of its scale,
/// rotation and position as floats' bytes.
fn srt_hash(v: &[f64; 9]) -> u32 {
    v.iter()
        .flat_map(|x| (*x as f32).to_le_bytes())
        .fold(0x811c_9dc5u32, |h, b| (h ^ u32::from(b)).wrapping_mul(0x0100_0193))
}

/// Three numbers of a list (scaled), the missing ones `dflt`.
fn numbers(v: Option<&Json>, scale: f64, dflt: f64) -> [f64; 3] {
    let mut out = [dflt; 3];
    for (o, m) in out.iter_mut().zip(v.and_then(Json::as_array).unwrap_or_default()) {
        *o = m.as_f64().unwrap_or(0.0) * scale;
    }
    out
}

fn triple(v: &[f64; 3]) -> String {
    format!("[{}, {}, {}]", fmt_g9(v[0]), fmt_g9(v[1]), fmt_g9(v[2]))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn numbers_as_printf_writes_them() {
        assert_eq!(fmt_g9(1.0), "1");
        assert_eq!(fmt_g9(-2.5), "-2.5");
        assert_eq!(fmt_g9(0.1), "0.1");
        assert_eq!(fmt_g9(1.0 / 3.0), "0.333333333");
        assert_eq!(fmt_g9(123_456_789.0), "123456789");
        assert_eq!(fmt_g9(1_234_567_890.0), "1.23456789e+09");
        assert_eq!(fmt_g9(0.000_012_5), "1.25e-05");
        assert_eq!(fmt_g9(0.0001), "0.0001");
        assert_eq!(fmt_g9(-0.0), "-0");
        assert_eq!(fmt_g9(90.0 * PI / 180.0), "1.57079633");
    }

    #[test]
    fn strings_as_the_c_escaped_them() {
        assert_eq!(json_str(b"a\"b\\c\nd\te\x01"), "\"a\\\"b\\\\c\\nd\\u0009e\\u0001\"");
        assert_eq!(json_str("é".as_bytes()), "\"é\"");
    }

    #[test]
    fn language_keys() {
        assert_eq!(lang_keys("Mals/USen.Product.1.sarc.zs", "EUfr"), ["USen", "en", "EUfr", "fr", "en"]);
        assert_eq!(lang_keys("Mals/CNzh.Product.1.sarc.zs", ""), ["CNzh", "zh-Hans", "", "", "en"]);
        let v = crate::json::parse(br#"{"fr": "Bonjour", "en": "Hello"}"#).unwrap();
        assert_eq!(text_for(Some(&v), "Mals/USen.Product.1.sarc.zs", ""), Some("Hello"));
        assert_eq!(text_for(Some(&v), "Mals/EUfr.Product.1.sarc.zs", ""), Some("Bonjour"));
        assert_eq!(text_for(Some(&v), "Mals/JPja.Product.1.sarc.zs", ""), Some("Hello"));
        let only_de = crate::json::parse(br#"{"de": "Hallo"}"#).unwrap();
        assert_eq!(text_for(Some(&only_de), "Mals/USen.Product.1.sarc.zs", ""), Some("Hallo"), "its first");
    }

    #[test]
    fn a_placement_and_its_patch() {
        let mut c = Content::new("local/seven-rupee", "USen");
        let id = c.declare("place", br#"{"id": "Pot", "map": "Field", "actor": "Obj_Jar", "position": [1, 2, 3]}"#);
        let id = id.unwrap();
        let out = c.outputs(&Game::default()).unwrap();
        let place = out.iter().find(|o| o.path == "patches/place-0.json").unwrap();
        let OutputFile::Bytes(b) = &place.file else { panic!("a file") };
        let text = String::from_utf8(b.clone()).unwrap();
        assert!(text.contains(&format!("\"hash\": \"{id}\"")), "the child's file's hash is the declaration's: {text}");
        assert!(text.contains("\"Translate\": [1, 2, 3]"), "{text}");
        assert_eq!(out.last().unwrap().path, "plan.json");
    }

    #[test]
    fn a_changed_items_icon_is_the_games_file_of_its_name() {
        let mut c = Content::new("local/sun-pearl", "USen");
        let def = br#"{"actor": "Item_AlarmCucco", "icon": {"file": "i/pearl.png", "shadow": "i/pearl-sh.png"}}"#;
        assert_eq!(c.declare("changeActor", def).unwrap(), "Item_AlarmCucco");
        let out = c.outputs(&Game::default()).unwrap();
        let file = |p: &str| out.iter().find(|o| o.path == p).map(|o| o.file.clone());
        assert_eq!(
            file("romfs/UI/Tex/Icon/Item_AlarmCucco.bntx.zs"),
            Some(OutputFile::Copy { from: "bntx:bc7-srgb:i/pearl.png".into() })
        );
        assert_eq!(
            file("romfs/UI/Tex/IconSh/Item_AlarmCucco_Sh.bntx.zs"),
            Some(OutputFile::Copy { from: "bntx:bc7-srgb:i/pearl-sh.png".into() })
        );
        // (an icon is a .png of the mod's, as an item's)
        let mut c = Content::new("local/sun-pearl", "USen");
        let e = c.declare("changeActor", br#"{"actor": "Item_AlarmCucco", "icon": "pearl.jpg"}"#).unwrap_err();
        assert!(e.to_string().contains(".png"), "{e}");
    }

    #[test]
    fn a_changed_items_model_is_its_pouch_actors_too() {
        use crate::byml::Dict;
        struct Pouch(Vec<u8>);
        impl GameFiles for Pouch {
            fn model_of(&self, _: &str) -> Result<GameModel, String> {
                Err("no models".into())
            }
            fn file(&self, _: &str) -> Option<Vec<u8>> {
                Some(self.0.clone())
            }
            fn schedule_of(&self, _: &str) -> Result<GameSchedule, String> {
                unreachable!()
            }
            fn runs(&self, _: &str) -> Result<bool, String> {
                unreachable!()
            }
        }
        let mut alt = Dict::new();
        alt.insert("ActorShort", Node::String(b"Item_AlarmCucco".to_vec()));
        alt.insert("PouchActorShort", Node::String(b"Pouch_AlarmCoucco".to_vec()));
        let mut row = Dict::new();
        row.insert("Actor", Node::Array(vec![Node::Dict(alt)]));
        let mut table = Dict::new();
        table.insert("ItemArray", Node::Array(vec![Node::Dict(row)]));
        let rom = Pouch(Document { big_endian: false, version: 7, root: Some(Node::Dict(table)) }.write().unwrap());
        let game = Game {
            files: Some(&rom),
            pouch_table: Some("table"),
            actor_info: Some("RSDB/ActorInfo"),
            ..Game::default()
        };
        let text = |out: &[Output], p: &str| {
            out.iter().find(|o| o.path == p).map(|o| match &o.file {
                OutputFile::Bytes(b) => String::from_utf8(b.clone()).unwrap(),
                f => panic!("{p}: {f:?}"),
            })
        };
        let mut c = Content::new("local/sun-pearl", "USen");
        let def = br#"{"actor": "Item_AlarmCucco", "skin": {"Mt_Alb": "pearl.png"}, "icon": "i/pearl.png"}"#;
        c.declare("changeActor", def).unwrap();
        let out = c.outputs(&game).unwrap();
        let item = text(&out, "packs/Item_AlarmCucco.txt").unwrap();
        let pouch = text(&out, "packs/Pouch_AlarmCoucco.txt").expect("the pouch actor's pack");
        assert!(pouch.contains("name Pouch_AlarmCoucco\nfrom Pouch_AlarmCoucco\n"), "{pouch}");
        // (the same made model: the item's skin, under the item's id, its image copied beside the pouch actor's pack)
        let model = |t: &str| {
            t.lines()
                .filter(|l| l.starts_with("skin"))
                .map(|l| l.split(" skins/").next().unwrap().to_owned())
                .collect::<Vec<_>>()
        };
        assert!(out.iter().any(|o| o.path == "skins/Pouch_AlarmCoucco/0.png"));
        assert!(!model(&item).is_empty());
        assert_eq!(model(&pouch), model(&item));
        // (its row's model name set, as the item's; the icon stays the item's)
        let rows = text(&out, "patches/rows-ActorInfo.json").unwrap();
        assert!(rows.contains("\"key\": \"Pouch_AlarmCoucco\", \"path\": \"ModelProjectName\""), "{rows}");
        assert!(!out.iter().any(|o| o.path.contains("Pouch_AlarmCoucco.bntx")));
        // (the plan lists the mod's own declarations)
        assert!(!text(&out, "plan.json").unwrap().contains("Pouch_AlarmCoucco"));
        // (an item without a model: its pouch actor untouched; one the mod changes itself: left to it)
        let mut c = Content::new("local/sun-pearl", "USen");
        c.declare("changeActor", br#"{"actor": "Item_AlarmCucco", "icon": "i/pearl.png"}"#).unwrap();
        assert!(text(&c.outputs(&game).unwrap(), "packs/Pouch_AlarmCoucco.txt").is_none());
        let mut c = Content::new("local/sun-pearl", "USen");
        c.declare("changeActor", def).unwrap();
        c.declare("changeActor", br#"{"actor": "Pouch_AlarmCoucco", "skin": {"Mt_Alb": "other.png"}}"#).unwrap();
        let out = c.outputs(&game).unwrap();
        assert_eq!(out.iter().filter(|o| o.path == "packs/Pouch_AlarmCoucco.txt").count(), 1);
        assert!(
            out.iter().any(|o| o.path == "skins/Pouch_AlarmCoucco/0.png"
                && o.file == OutputFile::Copy { from: "other.png".into() })
        );
    }

    #[test]
    fn a_mesh_and_its_spec_lines() {
        let mut c = Content::new("local/seven-rupee", "USen");
        let def = br#"{"id": "Crate", "from": "Land_Stone_A", "mesh": "models/crate.glb", "skin": {"Tex_Alb": "models/crate.png"}}"#;
        let name = c.declare("actor", def).unwrap();
        let out = c.outputs(&Game::default()).unwrap();
        let spec = out.iter().find(|o| o.path == format!("packs/{name}.txt")).unwrap();
        let OutputFile::Bytes(b) = &spec.file else { panic!("a file") };
        let text = String::from_utf8(b.clone()).unwrap();
        assert!(text.contains("skin-model M37444242_Crate\n"), "{text}");
        assert!(text.contains(&format!("skin-mesh skins/{name}/mesh.glb\n")), "{text}");
        let sk = crate::pack::skin(b).unwrap();
        assert_eq!(sk.mesh.as_deref(), Some(format!("skins/{name}/mesh.glb").as_str()));
        let copy = out.iter().find(|o| o.path == format!("skins/{name}/mesh.glb")).unwrap();
        assert_eq!(copy.file, OutputFile::Copy { from: "models/crate.glb".into() });
        // (a mesh alone: no texture of its own, the model still its own)
        let mut c = Content::new("local/seven-rupee", "USen");
        let name = c.declare("actor", br#"{"id": "Plain", "from": "Land_Stone_A", "mesh": "m.glb"}"#).unwrap();
        let out = c.outputs(&Game::default()).unwrap();
        let spec = out.iter().find(|o| o.path == format!("packs/{name}.txt")).unwrap();
        let OutputFile::Bytes(b) = &spec.file else { panic!("a file") };
        let sk = crate::pack::skin(b).unwrap();
        assert!(sk.textures.is_empty() && sk.project == "M37444242_Plain" && sk.mesh.is_some());
        // (refused: not a glTF, or with a model)
        let mut c = Content::new("local/seven-rupee", "USen");
        assert!(c.declare("actor", br#"{"id": "A", "from": "Land_Stone_A", "mesh": "m.obj"}"#).is_err());
        assert!(c.declare("actor", br#"{"id": "B", "from": "Land_Stone_A", "mesh": "../m.glb"}"#).is_err());
        assert!(c.declare("actor", br#"{"id": "C", "from": "Land_Stone_A", "mesh": "m.glb", "model": "X"}"#).is_err());
    }

    #[test]
    fn a_gltf_model_made_of_a_donor() {
        let mut c = Content::new("local/seven-rupee", "USen");
        let m = c.declare(
            "model",
            br#"{"id": "Ember", "gltf": "models/ember.glb", "from": "Obj_Stone_A", "skin": {"Tex_Alb": "models/ember.png"}}"#,
        );
        assert_eq!(m.unwrap(), "M37444242_Ember");
        let a = c.declare("item", br#"{"id": "EmberItem", "from": "Item_Ore_A", "model": "M37444242_Ember"}"#).unwrap();
        let b =
            c.declare("actor", br#"{"id": "EmberLying", "from": "Obj_Rock_A", "model": "M37444242_Ember"}"#).unwrap();
        let out = c.outputs(&Game::default()).unwrap();
        for name in [&a, &b] {
            let spec = out.iter().find(|o| o.path == format!("packs/{name}.txt")).unwrap();
            let OutputFile::Bytes(t) = &spec.file else { panic!("a file") };
            let sk = crate::pack::skin(t).unwrap();
            assert_eq!(sk.project, "M37444242_Ember", "one model for both");
            assert_eq!(sk.donor.as_deref(), Some("Model/Obj_Stone_A.Obj_Stone_A.bfres.zs"), "the fake game's names");
            assert_eq!(sk.mesh.as_deref(), Some("skins/M37444242_Ember/mesh.glb"));
            assert_eq!(sk.textures[0].file, "skins/M37444242_Ember/0.png");
            let text = String::from_utf8(t.clone()).unwrap();
            assert!(!text.contains("\nmodel ") && !text.contains("\ngame-model "), "{text}");
            let mi = out.iter().find(|o| o.path == format!("packs/{name}/ModelInfoRef.json")).unwrap();
            let OutputFile::Bytes(j) = &mi.file else { panic!("a file") };
            let j = String::from_utf8(j.clone()).unwrap();
            assert!(j.contains("\"M37444242_Ember\"") && j.contains("\"FmdbName\", \"value\": \"Obj_Stone_A\""), "{j}");
        }
        let copies: Vec<_> =
            out.iter().filter(|o| o.path.starts_with("skins/M37444242_Ember/")).map(|o| &o.path).collect();
        assert_eq!(copies, ["skins/M37444242_Ember/mesh.glb", "skins/M37444242_Ember/0.png"]);
        // (refused: no donor, a donor of a mod's, a file's fields with it)
        let mut c = Content::new("local/seven-rupee", "USen");
        assert!(c.declare("model", br#"{"id": "A", "gltf": "a.glb"}"#).is_err());
        assert!(c.declare("model", br#"{"id": "B", "gltf": "a.glb", "from": "Obj_M37444242_X"}"#).is_err());
        assert!(c.declare("model", br#"{"id": "C", "gltf": "a.glb", "from": "Obj_A", "file": "x.bfres.zs"}"#).is_err());
        assert!(c.declare("model", br#"{"id": "D", "gltf": "a.png", "from": "Obj_A"}"#).is_err());
        assert!(c.declare("model", br#"{"id": "E", "gltf": "a.glb", "from": "Obj_A", "gameTextures": {}}"#).is_err());
        assert!(c.declare("model", br#"{"id": "F", "gltf": "a.glb", "from": "Obj_A", "wears": "a/b"}"#).is_err());
        assert!(c.declare("model", br#"{"id": "G", "gltf": "a.glb", "from": "Obj_A.Obj_B.Obj_C"}"#).is_err());
        assert!(c.declare("model", br#"{"id": "H", "gltf": "a.glb", "from": "Obj_A", "color": "dbc7a3"}"#).is_err());
        assert!(c.declare("model", br##"{"id": "I", "gltf": "a.glb", "from": "Obj_A", "color": "#dbc7a"}"##).is_err());
        // (a model's <project>.<fmdb> longer than one name: each part is one)
        let long = br#"{"id": "Paving", "gltf": "a.glb", "from": "Land_FireTemple_PavingStone_A.Land_FireTemple_Common_PavingStone_A_04"}"#;
        assert!(c.declare("model", long).is_ok(), "a 69-byte project.fmdb");
        let too = format!(r#"{{"id": "Long", "gltf": "a.glb", "from": "{}.Obj_A"}}"#, "A".repeat(crate::plan::NAME));
        assert!(c.declare("model", too.as_bytes()).is_err(), "a part past a name");
        // (a shape named by its texture, the game's textures in its material: spec lines, nothing copied)
        let mut c = Content::new("local/seven-rupee", "USen");
        let m = c
            .declare(
                "model",
                br##"{"id": "Wall", "gltf": "look/wall.glb", "from": "Obj_Stone_A", "wears": "Soil_Alb",
                     "gameTextures": {"Soil_Alb": "CmnTex_Wood_Alb", "Soil_Nrm": "CmnTex_Wood_Nrm"}, "color": "#dbc7a3"}"##,
            )
            .unwrap();
        let a = c
            .declare("actor", &format!(r#"{{"id": "Wall", "from": "Obj_Rock_A", "model": "{m}"}}"#).into_bytes())
            .unwrap();
        let out = c.outputs(&Game::default()).unwrap();
        let spec = out.iter().find(|o| o.path == format!("packs/{a}.txt")).unwrap();
        let OutputFile::Bytes(t) = &spec.file else { panic!("a file") };
        let sk = crate::pack::skin(t).unwrap();
        assert_eq!(sk.wears.as_deref(), Some("Soil_Alb"));
        assert_eq!(sk.color, Some([0xdb, 0xc7, 0xa3, 0xff]), "the tint, its alpha 255");
        assert_eq!(
            sk.game,
            [
                ("Soil_Alb".to_owned(), "CmnTex_Wood_Alb".to_owned()),
                ("Soil_Nrm".to_owned(), "CmnTex_Wood_Nrm".to_owned())
            ]
        );
        assert!(sk.textures.is_empty());
        let copies: Vec<_> =
            out.iter().filter(|o| o.path.starts_with(&format!("skins/{m}/"))).map(|o| &o.path).collect();
        assert_eq!(copies, [&format!("skins/{m}/mesh.glb")]);
    }

    /// The get box shows an item's description (`_GetCaption`) after its get message, and waits for it: an item with a
    /// get message and neither a name nor a description still gets one, its get message (review F12 on PR 3645).
    #[test]
    fn an_item_with_only_a_get_message_has_a_get_caption() {
        let mut c = Content::new("local/seven-rupee", "USen");
        let name = c.declare("item", br#"{"id": "Gem", "from": "Obj_Rupee_Blue", "getMessage": "You got a gem!"}"#);
        let name = name.unwrap();
        let mals = ["Mals/USen.Product.1.sarc.zs"];
        let out = c.outputs(&Game { mals: &mals, ..Game::default() }).unwrap();
        let text = String::from_utf8(output(&out, "patches/texts-USen-0.json").to_vec()).unwrap();
        for label in ["_Caption", "_GetCaption", "_GetMessage"] {
            let set = format!("\"label\": \"{name}{label}\", \"text\": \"You got a gem!\"");
            assert!(text.contains(&set), "{name}{label}: {text}");
        }
    }

    /// A game of one map file with a villager placed in it, and the villager's schedule file.
    struct Village {
        map: Vec<u8>,
        schedule: GameSchedule,
        /// The villager has a run clip.
        runs: bool,
    }

    const VILLAGE_MAP: &str = "Banc/Village/Village_Adult_Static.bcett.byml.zs";

    fn dict(fields: Vec<(&str, Node)>) -> Node {
        let mut d = crate::byml::Dict::new();
        for (k, v) in fields {
            d.insert(k.as_bytes(), v);
        }
        Node::Dict(d)
    }

    fn byml(root: Node) -> Document {
        Document { big_endian: false, version: 7, root: Some(root) }
    }

    fn village_map() -> Document {
        let at = Node::Array(vec![Node::Float(1.0), Node::Float(0.0), Node::Float(2.0)]);
        let villager = dict(vec![
            ("Gyaml", Node::string("Npc_Villager")),
            ("Hash", Node::UInt64(0x00a1_b2c3_d4e5_f607)),
            ("Translate", at),
        ]);
        byml(dict(vec![("Actors", Node::Array(vec![villager]))]))
    }

    fn village_schedule() -> Document {
        let slot = dict(vec![("ActionType", Node::UInt(4_013_411_249)), ("StartTime", Node::UInt(6))]);
        let story = dict(vec![
            ("ConditionFlag", Node::string("Story_IsAfter")),
            ("EventEntry", Node::Array(vec![Node::string("its talk after")])),
        ]);
        byml(dict(vec![
            ("ConditionalSchedule", Node::Array(vec![story])),
            (
                "DefaultSchedule",
                dict(vec![
                    ("ActionSchedule", Node::Array(vec![slot.clone(), slot])),
                    ("EventEntry", Node::Array(vec![Node::string("its talk")])),
                ]),
            ),
        ]))
    }

    impl GameFiles for Village {
        fn model_of(&self, name: &str) -> Result<GameModel, String> {
            Err(format!("no model {name}"))
        }
        fn file(&self, path: &str) -> Option<Vec<u8>> {
            (path == VILLAGE_MAP).then(|| self.map.clone())
        }
        fn schedule_of(&self, actor: &str) -> Result<GameSchedule, String> {
            if actor == "Npc_Villager" {
                Ok(self.schedule.clone())
            } else {
                Err(format!("the game has no actor {actor}"))
            }
        }
        fn runs(&self, _actor: &str) -> Result<bool, String> {
            Ok(self.runs)
        }
    }

    fn village() -> Village {
        // (its schedule file, [`village_schedule`]: one schedule of the story's, with a talk and no actions yet)
        let schedule =
            GameSchedule { conditional: vec![false], entries: vec![true, true], ..GameSchedule::named("Npc_Villager") };
        Village { map: village_map().write().unwrap(), schedule, runs: true }
    }

    fn patrol_content(actor: &str, placement: &str, gait: &str) -> Content {
        let mut c = Content::new("a/b", "");
        let rail = c
            .declare(
                "path",
                br#"{"id": "Loop", "map": "Village", "age": "adult", "closed": true,
                    "points": [[0, 0, 0], {"at": [8, 0, 0], "corner": true}, [8, 2, 6], [0, 0, 6]]}"#,
            )
            .unwrap();
        let def = format!(r#"{{"path": "{rail}", "actor": "{actor}", "placement": "{placement}"{gait}}}"#);
        c.declare("patrol", def.as_bytes()).unwrap();
        c
    }

    fn output<'o>(out: &'o [Output], path: &str) -> &'o [u8] {
        match &out.iter().find(|o| o.path == path).unwrap_or_else(|| panic!("no {path}")).file {
            OutputFile::Bytes(b) => b,
            OutputFile::Copy { .. } => panic!("{path} is a copy"),
        }
    }

    fn applied(doc: &mut Document, text: &[u8]) {
        let p = crate::patch::Patch::parse(text).unwrap_or_else(|e| panic!("{e}: {}", String::from_utf8_lossy(text)));
        let a = crate::patch::apply(doc, &[crate::patch::PatchUse { patch: &p, layer: 1 }]);
        assert!(a.failures.is_empty(), "{:?} of {}", a.failures, String::from_utf8_lossy(text));
    }

    #[test]
    fn the_schedules_names_are_the_games_hashes() {
        assert_eq!(crate::patch::flag_hash(SCHEDULE_ALWAYS.as_bytes()), 3_710_534_274);
        assert_eq!(crate::patch::flag_hash(SCHEDULE_WANDER.as_bytes()), 1_644_798_398);
        assert_eq!(crate::patch::flag_hash(SCHEDULE_FREE.as_bytes()), 2_456_755_292);
        // (the actions that go to a place, as the game's schedules have them)
        assert_eq!(crate::patch::flag_hash(b"Action1"), 4_013_411_249);
        assert_eq!(crate::patch::flag_hash(b"Action2"), 3_610_578_669);
        assert_eq!(crate::patch::flag_hash(b"Action9"), 4_233_844_540);
    }

    #[test]
    fn a_patrol_makes_the_rail_the_follower_and_the_schedule() {
        let c = patrol_content("Npc_Villager", "00a1b2c3d4e5f607", "");
        let game = village();
        let out = c.outputs(&Game { files: Some(&game), ..Game::default() }).unwrap();
        let file = "Banc/Village/Village_Adult_Static.bcett.byml.zs";
        let rail = path_hash("a/b", file, "Loop");

        // the rail and the placement, onto the map as the game has it, in their files' order
        let mut order = ["patches/walk-0.json", "patches/rails-0.json", "patches/place-0.json"];
        order.sort_unstable();
        assert_eq!(order.last(), Some(&"patches/walk-0.json"), "the follower's patch applies after the rail's");
        let mut map = village_map();
        applied(&mut map, output(&out, "patches/rails-0.json"));
        applied(&mut map, output(&out, "patches/walk-0.json"));
        let root = map.root.unwrap();
        let rails = root.get("Rails").unwrap().as_array().unwrap();
        assert_eq!(rails.len(), 1);
        let r = &rails[0];
        assert_eq!(r.get("Hash"), Some(&Node::UInt64(rail)));
        assert_eq!(r.get("Gyaml"), Some(&Node::string("Guide")));
        assert_eq!(r.get("Name"), Some(&Node::string("Guide")));
        assert_eq!(r.get("IsClosed"), Some(&Node::Bool(true)));
        let points = r.get("Points").unwrap().as_array().unwrap();
        assert_eq!(points.len(), 4);
        for (i, p) in points.iter().enumerate() {
            assert_eq!(p.get("Hash"), Some(&Node::UInt64(path_point_hash(rail, i))));
            assert_eq!(p.get("Gyaml"), Some(&Node::string("Guide")));
            for key in ["Translate", "NextDistance", "PrevDistance"] {
                let v = p.get(key).unwrap_or_else(|| panic!("point {i} has no {key}"));
                let floats = match v {
                    Node::Array(a) => a.iter().all(|x| matches!(x, Node::Float(_))),
                    other => matches!(other, Node::Float(_)),
                };
                assert!(floats, "point {i}'s {key} is the game's float: {v:?}");
            }
            // (the second is a corner, as the game's own corners are: no handles)
            assert_eq!(p.get("Control0").is_some(), i != 1, "point {i}");
            assert_eq!(p.get("Control1").is_some(), i != 1, "point {i}");
        }
        assert_eq!(points[1].get("PrevDistance"), points[0].get("NextDistance"), "one length a way, on both its ends");
        assert_eq!(points[0].get("PrevDistance"), points[3].get("NextDistance"), "the way that closes the circuit");
        let villager = &root.get("Actors").unwrap().as_array().unwrap()[0];
        let refs = villager.get("Rails").unwrap().as_array().unwrap();
        assert_eq!(refs.len(), 1);
        assert_eq!(refs[0].get("Dst"), Some(&Node::UInt64(rail)));
        let Some(&Node::Float(radius)) = villager.get("MoveRadius") else { panic!("a float MoveRadius") };
        // (placed at (1, 0, 2): the far corner (8, 2, 6) is 8.3 away, and the curve goes a little past it)
        assert!((8.3..9.5).contains(&radius), "{radius}");

        // the schedule: one action, the walk, at every hour; the talk kept
        let mut schedule = village_schedule();
        let patch = output(&out, "patches/schedule-0.json");
        assert!(String::from_utf8_lossy(patch).contains(&game.schedule.file));
        applied(&mut schedule, patch);
        let root = schedule.root.unwrap();
        let default = root.get("DefaultSchedule").unwrap();
        assert_eq!(default.get("EventEntry").unwrap().len(), 1);
        let actions = default.get("ActionSchedule").unwrap().as_array().unwrap();
        // (the story's schedule: still there under its flag with its own talk, and the same walk)
        let story = &root.get("ConditionalSchedule").unwrap().as_array().unwrap()[0];
        assert_eq!(story.get("ConditionFlag"), Some(&Node::string("Story_IsAfter")));
        assert_eq!(story.get("EventEntry").unwrap().as_array().unwrap()[0], Node::string("its talk after"));
        assert_eq!(story.get("ActionSchedule"), default.get("ActionSchedule"));
        assert_eq!(actions.len(), 1);
        assert_eq!(actions[0].get("ActionType"), Some(&Node::UInt(1_644_798_398)));
        assert_eq!(actions[0].get("ActionTimeDivision"), Some(&Node::UInt(3_710_534_274)));
        let setting = actions[0].get("Setting").unwrap();
        assert_eq!(setting.get("WaitMovePostTalkTime"), Some(&Node::Int(0)));
        assert_eq!(setting.get("IsTurnToTargetFromVeryClose"), Some(&Node::Bool(false)));
        assert_eq!(setting.get("MovingAS"), None, "a walk is the game's own gait: nothing names it");
    }

    #[test]
    fn a_patrols_schedule_adds_what_the_file_lacks_and_runs() {
        let c = patrol_content("Npc_Villager", "00a1b2c3d4e5f607", r#", "gait": "run""#);
        let mut game = village();
        game.schedule = GameSchedule {
            file: "Component/AIScheduleParam/Shared.bgyml".to_owned(),
            conditional: Vec::new(),
            default: true,
            actions: false,
            game_actions: Vec::new(),
            entries: vec![false],
            talks: vec![Vec::new()],
            talk_rows: Vec::new(),
        };
        let out = c.outputs(&Game { files: Some(&game), ..Game::default() }).unwrap();
        let mut schedule = byml(dict(vec![("DefaultSchedule", dict(vec![]))]));
        applied(&mut schedule, output(&out, "patches/schedule-0.json"));
        let root = schedule.root.unwrap();
        assert!(root.get("ConditionalSchedule").is_none());
        let actions = root.get("DefaultSchedule").unwrap().get("ActionSchedule").unwrap().as_array().unwrap();
        assert_eq!(actions[0].get("Setting").unwrap().get("MovingAS"), Some(&Node::string("Run")));
        assert_eq!(actions[0].get("ActionType"), Some(&Node::UInt(1_644_798_398)));
        game.schedule.default = false;
        let out = c.outputs(&Game { files: Some(&game), ..Game::default() }).unwrap();
        let mut schedule = byml(dict(vec![]));
        applied(&mut schedule, output(&out, "patches/schedule-0.json"));
        assert!(schedule.root.unwrap().get("DefaultSchedule").unwrap().get("ActionSchedule").is_some());
        // (a villager with no run clip: refused, with what to do)
        game.runs = false;
        let e = c.outputs(&Game { files: Some(&game), ..Game::default() }).unwrap_err();
        assert_eq!(e.code(), "plan.patrol");
        assert!(
            e.to_string().ends_with(
                "Npc_Villager has no run (its animations have no Def_Move_Run clip): leave gait out for its walk"
            ),
            "{e}"
        );
        let walk = patrol_content("Npc_Villager", "00a1b2c3d4e5f607", "");
        assert!(walk.outputs(&Game { files: Some(&game), ..Game::default() }).is_ok());
    }

    #[test]
    fn a_patrol_the_game_lacks_makes_nothing() {
        let game = village();
        let g = Game { files: Some(&game), ..Game::default() };
        let e = patrol_content("Npc_Villager", "00a1b2c3d4e5f608", "").outputs(&g).unwrap_err();
        assert_eq!(e.code(), "plan.patrol");
        assert_eq!(
            e.to_string(),
            "content.patrol of the placement 0x00a1b2c3d4e5f608: Banc/Village/Village_Adult_Static.bcett.byml.zs has \
             no placement of that id"
        );
        let e = patrol_content("Npc_Other", "00a1b2c3d4e5f607", "").outputs(&g).unwrap_err();
        assert!(e.to_string().ends_with("the placement is Npc_Villager, not Npc_Other"), "{e}");
        let e = patrol_content("Npc_Villager", "00a1b2c3d4e5f607", "").outputs(&Game::default()).unwrap_err();
        assert!(e.to_string().ends_with("this build reads no game files"), "{e}");
        // (a map the game cannot read, or does not have: nothing is made, where a schedule alone would leave the
        // character with a walk and no rail)
        let unread = Village { map: Vec::new(), schedule: GameSchedule::named("Npc_Villager"), runs: true };
        let e = patrol_content("Npc_Villager", "00a1b2c3d4e5f607", "")
            .outputs(&Game { files: Some(&unread), ..Game::default() })
            .unwrap_err();
        assert_eq!(e.code(), "plan.patrol");
        assert!(e.to_string().contains("Village_Adult_Static.bcett.byml.zs cannot be read: "), "{e}");
        let mut c = Content::new("a/b", "");
        let rail = c
            .declare("path", br#"{"id": "Far", "map": "Field", "age": "adult", "points": [[0, 0, 0], [8, 0, 0]]}"#)
            .unwrap();
        let def = format!(r#"{{"path": "{rail}", "actor": "Npc_Villager", "placement": "00a1b2c3d4e5f607"}}"#);
        c.declare("patrol", def.as_bytes()).unwrap();
        let e = c.outputs(&g).unwrap_err();
        assert!(e.to_string().ends_with("the game has no map file Banc/Field/Field_Adult_Static.bcett.byml.zs"), "{e}");
        let empty = Village { map: byml(dict(vec![])).write().unwrap(), ..village() };
        let e = patrol_content("Npc_Villager", "00a1b2c3d4e5f607", "")
            .outputs(&Game { files: Some(&empty), ..Game::default() })
            .unwrap_err();
        assert!(e.to_string().ends_with("has no placements (no Actors list)"), "{e}");
        // (a stand-in with no game files, the fake game's: the placement is taken as given)
        struct NoFiles(Village);
        impl GameFiles for NoFiles {
            fn model_of(&self, name: &str) -> Result<GameModel, String> {
                self.0.model_of(name)
            }
            fn file(&self, _path: &str) -> Option<Vec<u8>> {
                None
            }
            fn reads_files(&self) -> bool {
                false
            }
            fn schedule_of(&self, actor: &str) -> Result<GameSchedule, String> {
                self.0.schedule_of(actor)
            }
            fn runs(&self, actor: &str) -> Result<bool, String> {
                self.0.runs(actor)
            }
        }
        let stand_in = NoFiles(village());
        assert!(
            patrol_content("Npc_Villager", "00a1b2c3d4e5f608", "")
                .outputs(&Game { files: Some(&stand_in), ..Game::default() })
                .is_ok()
        );
    }

    #[test]
    fn a_mods_own_actor_at_a_game_placement_needs_its_change_of_it() {
        // (the game's placement is the villager's: the mod's actor is there only once the mod changes the placement
        // to it. Without the change the rail would go to the villager and the routine to the mod's actor's pack)
        let walker = |change: bool| {
            let mut c = Content::new("a/b", "");
            let rail = c
                .declare(
                    "path",
                    br#"{"id": "Loop", "map": "Village", "age": "adult", "points": [[0, 0, 0], [8, 0, 0]]}"#,
                )
                .unwrap();
            let actor = c.declare("actor", br#"{"id": "Guard", "from": "Npc_Villager"}"#).unwrap();
            if change {
                let def =
                    format!(r#"{{"file": "{VILLAGE_MAP}", "placement": "00a1b2c3d4e5f607", "actor": "{actor}"}}"#);
                c.declare("change", def.as_bytes()).unwrap();
            }
            let def = format!(r#"{{"path": "{rail}", "actor": "{actor}", "placement": "00a1b2c3d4e5f607"}}"#);
            c.declare("patrol", def.as_bytes()).unwrap();
            (c, actor)
        };
        let game = village();
        let g = Game { files: Some(&game), ..Game::default() };
        let (c, actor) = walker(false);
        let e = c.outputs(&g).unwrap_err();
        assert_eq!(e.code(), "plan.patrol");
        let how = format!("not {actor}: place {actor} with place(), or change this placement's actor to it");
        assert!(e.to_string().ends_with(&format!("the placement is Npc_Villager, {how}")), "{e}");
        let (mut c, actor) = walker(true);
        let out = c.outputs(&g).unwrap();
        assert!(out.iter().any(|o| o.path == format!("packs/{actor}/AIScheduleRef.json")));
        assert!(!out.iter().any(|o| o.path.starts_with("patches/schedule")), "the game's actor's schedule is left");
        // Later changes apply even when declared after the patrol. Only actor changes of this placement and file count.
        let other = format!(r#"{{"file": "{VILLAGE_MAP}", "placement": "00a1b2c3d4e5f607", "actor": "Npc_Other"}}"#);
        c.declare("change", other.as_bytes()).unwrap();
        let params = format!(r#"{{"file": "{VILLAGE_MAP}", "placement": "00a1b2c3d4e5f607", "params": {{"X": 1}}}}"#);
        c.declare("change", params.as_bytes()).unwrap();
        let e = c.outputs(&g).unwrap_err();
        assert!(e.to_string().contains(&format!("the placement is Npc_Other, not {actor}")), "{e}");
        let restore = format!(r#"{{"file": "{VILLAGE_MAP}", "placement": "0x00A1B2C3D4E5F607", "actor": "{actor}"}}"#);
        c.declare("change", restore.as_bytes()).unwrap();
        let unrelated =
            format!(r#"{{"file": "{VILLAGE_MAP}", "placement": "00a1b2c3d4e5f608", "actor": "Npc_Other"}}"#);
        c.declare("change", unrelated.as_bytes()).unwrap();
        assert!(c.outputs(&g).is_ok());

        let mut game_walker = patrol_content("Npc_Villager", "00a1b2c3d4e5f607", "");
        game_walker.declare("change", other.as_bytes()).unwrap();
        let e = game_walker.outputs(&g).unwrap_err();
        assert!(e.to_string().ends_with("the placement is Npc_Other, not Npc_Villager"), "{e}");
    }

    #[test]
    fn a_points_stop_is_the_rails_own() {
        let mut c = Content::new("a/b", "");
        c.declare(
            "path",
            br#"{"id": "Beat", "map": "Village", "age": "adult", "curve": "straight", "points": [
                {"at": [0, 0, 0], "wait": 4, "animation": "Act_LookAround", "face": 90}, [6, 0, 0],
                {"at": [6, 0, 8], "wait": 1.5}]}"#,
        )
        .unwrap();
        let out = c.outputs(&Game::default()).unwrap();
        let mut map = village_map();
        applied(&mut map, output(&out, "patches/rails-0.json"));
        let root = map.root.unwrap();
        let points = root.get("Rails").unwrap().as_array().unwrap()[0].get("Points").unwrap().as_array().unwrap();
        let stop = points[0].get("Dynamic").unwrap();
        assert_eq!(stop.get("WaitFrame"), Some(&Node::Float(120.0)), "four seconds of thirty frames");
        assert_eq!(stop.get("WaitASKeyName"), Some(&Node::string("Act_LookAround")));
        assert_eq!(stop.get("IsAdjustPosAndDirToPoint"), Some(&Node::Bool(true)));
        let turn = points[0].get("Rotate").unwrap().as_array().unwrap();
        assert_eq!(turn[0], Node::Float(0.0));
        assert!(matches!(turn[1], Node::Float(y) if (y - std::f32::consts::FRAC_PI_2).abs() < 1e-6), "{turn:?}");
        assert!(points[1].get("Dynamic").is_none() && points[1].get("Rotate").is_none());
        let stop = points[2].get("Dynamic").unwrap();
        assert_eq!(stop.get("WaitFrame"), Some(&Node::Float(45.0)));
        assert!(stop.get("WaitASKeyName").is_none() && stop.get("IsAdjustPosAndDirToPoint").is_none());
        assert!(points[2].get("Rotate").is_none());
    }

    #[test]
    fn a_schedule_makes_its_places_its_links_and_its_day() {
        let mut c = Content::new("a/b", "");
        let rail = c
            .declare(
                "path",
                br#"{"id": "Loop", "map": "Village", "age": "adult", "closed": true,
                    "points": [[0, 0, 0], [8, 0, 0], [8, 0, 6]]}"#,
            )
            .unwrap();
        let def = format!(
            r#"{{"actor": "Npc_Villager", "placement": "00a1b2c3d4e5f607", "map": "Village", "age": "adult", "actions": [
                {{"at": "6:00", "walk": "{rail}"}},
                {{"at": "12:30", "go": [4, 0, 2], "face": 180, "animation": "Act_Think_Wait"}},
                {{"at": "20:00", "go": [1, 0, 30], "gait": "run"}}]}}"#
        );
        c.declare("schedule", def.as_bytes()).unwrap();
        let game = village();
        let out = c.outputs(&Game { files: Some(&game), ..Game::default() }).unwrap();
        let file = "Banc/Village/Village_Adult_Static.bcett.byml.zs";
        let anchor = |n| anchor_hash("a/b", file, 0x00a1_b2c3_d4e5_f607, n);

        // the places, then the walker's rail and links, in their files' order
        let mut order = ["patches/walk-0.json", "patches/rails-0.json", "patches/anchors-0.json"];
        order.sort_unstable();
        assert_eq!(order.last(), Some(&"patches/walk-0.json"));
        let mut map = village_map();
        applied(&mut map, output(&out, "patches/anchors-0.json"));
        applied(&mut map, output(&out, "patches/rails-0.json"));
        applied(&mut map, output(&out, "patches/walk-0.json"));
        let root = map.root.unwrap();
        let actors = root.get("Actors").unwrap().as_array().unwrap();
        assert_eq!(actors.len(), 3);
        assert_eq!(actors[1].get("Gyaml"), Some(&Node::string("AnchorAction1")));
        assert_eq!(actors[1].get("Hash"), Some(&Node::UInt64(anchor(1))));
        assert_eq!(actors[1].get("Phive").unwrap().get("Placement").unwrap().get("ID"), Some(&Node::UInt64(anchor(1))));
        assert!(matches!(actors[1].get("SRTHash"), Some(Node::UInt(_))));
        let turn = actors[1].get("Rotate").unwrap().as_array().unwrap();
        assert!(matches!(turn[1], Node::Float(y) if (y - std::f32::consts::PI).abs() < 1e-6), "{turn:?}");
        assert_eq!(actors[2].get("Gyaml"), Some(&Node::string("AnchorAction2")));
        assert!(actors[2].get("Rotate").is_none(), "no way to face: as it arrives");
        let villager = &actors[0];
        assert_eq!(villager.get("Rails").unwrap().len(), 1);
        let links = villager.get("Links").unwrap().as_array().unwrap();
        assert_eq!(
            links.iter().map(|l| l.get("Dst").cloned()).collect::<Vec<_>>(),
            [Some(Node::UInt64(anchor(1))), Some(Node::UInt64(anchor(2)))]
        );
        assert_eq!(links[0].get("Src"), Some(&Node::UInt64(0x00a1_b2c3_d4e5_f607)));
        // (placed at (1, 0, 2): the far place (1, 0, 30) is 28 away, further than the loop)
        assert_eq!(villager.get("MoveRadius"), Some(&Node::Float(28.0)));

        let mut schedule = village_schedule();
        applied(&mut schedule, output(&out, "patches/schedule-0.json"));
        let root = schedule.root.unwrap();
        let story = &root.get("ConditionalSchedule").unwrap().as_array().unwrap()[0];
        assert_eq!(story.get("ActionSchedule"), root.get("DefaultSchedule").unwrap().get("ActionSchedule"));
        let actions = root.get("DefaultSchedule").unwrap().get("ActionSchedule").unwrap().as_array().unwrap();
        assert_eq!(actions.len(), 3);
        let field = |i: usize, key: &str| actions[i].get(key).cloned();
        for i in 0..3 {
            assert_eq!(field(i, "ActionTimeDivision"), Some(Node::UInt(2_456_755_292)), "Free");
        }
        assert_eq!(field(0, "ActionType"), Some(Node::UInt(1_644_798_398)), "Wander1");
        assert_eq!(field(1, "ActionType"), Some(Node::UInt(4_013_411_249)), "Action1");
        assert_eq!(field(2, "ActionType"), Some(Node::UInt(3_610_578_669)), "Action2");
        assert_eq!((field(0, "StartTime"), field(0, "StartTime_Minutes")), (Some(Node::UInt(6)), Some(Node::UInt(0))));
        assert_eq!(
            (field(1, "StartTime"), field(1, "StartTime_Minutes")),
            (Some(Node::UInt(12)), Some(Node::UInt(30)))
        );
        assert_eq!(field(2, "StartTime"), Some(Node::UInt(20)));
        let there = actions[1].get("Setting").unwrap();
        assert_eq!(there.get("ArrivalAS"), Some(&Node::string("Act_Think_Wait")));
        assert_eq!(there.get("IsAlignmentWaitPosition"), Some(&Node::Bool(true)));
        assert_eq!(there.get("MovingAS"), None);
        let far = actions[2].get("Setting").unwrap();
        assert_eq!(far.get("MovingAS"), Some(&Node::string("Run")));
        assert!(far.get("ArrivalAS").is_none() && far.get("IsAlignmentWaitPosition").is_none());

        // a schedule that only goes to places names no rail
        let mut c = Content::new("a/b", "");
        let def = r#"{"actor": "Npc_Villager", "placement": "00a1b2c3d4e5f607", "map": "Village", "age": "adult",
            "actions": [{"go": [4, 0, 2]}]}"#;
        c.declare("schedule", def.as_bytes()).unwrap();
        let out = c.outputs(&Game { files: Some(&game), ..Game::default() }).unwrap();
        assert!(!out.iter().any(|o| o.path.starts_with("patches/rails")));
        let walk = String::from_utf8_lossy(output(&out, "patches/walk-0.json")).into_owned();
        assert!(walk.contains("\"link\"") && !walk.contains("\"rail\""), "{walk}");
        let day = String::from_utf8_lossy(output(&out, "patches/schedule-0.json")).into_owned();
        assert!(day.contains("3710534274") && !day.contains("StartTime"), "one action holds at every hour: {day}");
    }

    #[test]
    fn an_actors_game_params_copy_and_change_entries_of_its_game_parameter_table() {
        let mut c = Content::new("a/b", "");
        let def = br#"{"id": "Smith", "from": "Npc_Villager", "gameParams": {
            "ShowItemReplaceEventParam": {"from": "Npc_Hylia_Talon_Child",
                "set": {"ShowItemReplaceEventParamList/0/EventName": "Work/Event/EventSetting/Mb.gyml"}},
            "Terror": {"from": "Npc_Other"}}}"#;
        let actor = c.declare("actor", def).unwrap();
        for (bad, why) in [
            (r#"{"X": {}}"#, "copies an entry"),
            (r#"{"X": {"from": "a b"}}"#, "\"from\" is the actor"),
            (r#"{"X": {"set": {}}}"#, "\"set\" is an object"),
            (r#"{"X": {"set": {"A": 1}, "to": 1}}"#, "to"),
            (r#"{"X Y": {"from": "A"}}"#, "no entry's name"),
            (r#"{}"#, "1 to 16"),
        ] {
            let d = format!(r#"{{"id": "Bad", "from": "Npc_Villager", "gameParams": {bad}}}"#);
            let e = c.declare("actor", d.as_bytes()).unwrap_err().to_string();
            assert!(e.contains(why), "{bad}: {e}");
        }
        let d =
            br#"{"id": "Bad", "from": "N", "gameParams": {"X": {"from": "A"}}, "remove": ["GameParameterTableRef"]}"#;
        assert!(c.declare("actor", d).is_err());
        assert!(c.declare("changeActor", br#"{"actor": "Npc_Talon", "gameParams": {"X": {"set": {"A": 2}}}}"#).is_ok());
        let out = c.outputs(&Game::default()).unwrap();
        let spec = String::from_utf8_lossy(output(&out, &format!("packs/{actor}.txt"))).into_owned();
        let line = format!(
            "param ShowItemReplaceEventParam Npc_Hylia_Talon_Child packs/{actor}/param-ShowItemReplaceEventParam.json"
        );
        assert!(spec.contains(&line) && spec.contains("param Terror Npc_Other -\n"), "{spec}");
        let patch =
            String::from_utf8_lossy(output(&out, &format!("packs/{actor}/param-ShowItemReplaceEventParam.json")))
                .into_owned();
        assert!(patch.contains(r#""path": "ShowItemReplaceEventParamList/0/EventName""#), "{patch}");
        let p = crate::patch::Patch::parse(patch.as_bytes()).unwrap();
        assert_eq!(p.ops.len(), 1);
        let spec = String::from_utf8_lossy(output(&out, "packs/Npc_Talon.txt")).into_owned();
        assert!(spec.contains("param X - packs/Npc_Talon/param-X.json"), "{spec}");
    }

    #[test]
    fn a_tree_of_another_actors_pack_names_it() {
        let mut c = Content::new("a/b", "");
        let def =
            br#"{"id": "U", "actor": "Npc_Hylia_Talon_Child", "from": "AI/Npc_Hylia_Talon_Child.utility.root.ainb"}"#;
        let tree = c.declare("tree", def).unwrap();
        assert!(c.declare("tree", br#"{"id": "V", "actor": "a b", "from": "AI/X.utility.root.ainb"}"#).is_err());
        let out = c.outputs(&Game::default()).unwrap();
        let spec = String::from_utf8_lossy(output(&out, &format!("trees/{tree}.json"))).into_owned();
        assert!(spec.contains(r#""actor": "Npc_Hylia_Talon_Child""#), "{spec}");
    }

    #[test]
    fn an_actors_talk_takes_the_place_of_every_talk_its_schedule_starts() {
        let mut c = Content::new("a/b", "");
        let actor = c.declare("actor", br#"{"id": "Smith", "from": "Npc_Villager", "talk": "Mb_Talk_Smith"}"#).unwrap();
        assert!(c.declare("actor", br#"{"id": "Bad", "from": "Npc_Villager", "talk": "a/b"}"#).is_err());
        let mut game = village();
        let out = c.outputs(&Game { files: Some(&game), ..Game::default() }).unwrap();
        let spec = String::from_utf8_lossy(output(&out, &format!("packs/{actor}.txt"))).into_owned();
        assert!(spec.contains(&format!("component AIScheduleRef packs/{actor}/AIScheduleRef.json")), "{spec}");
        let ours = Node::string("Work/Event/EventSetting/Mb_Talk_Smith.engine__event__EventSettingParam.gyml");
        let talks = |root: &Node, at: &str| {
            let s = if at == "default" {
                root.get("DefaultSchedule").unwrap()
            } else {
                &root.get("ConditionalSchedule").unwrap().as_array().unwrap()[0]
            };
            let list = s.get("EventEntry").unwrap().as_array().unwrap().to_vec();
            assert_eq!(list.len(), 1, "{at}: one entry, the talk");
            assert_eq!(list[0].get("$type"), Some(&Node::string("game__aischedule__OnPlayerTalk")));
            list[0].get("EventName").cloned()
        };
        let mut schedule = village_schedule();
        applied(&mut schedule, output(&out, &format!("packs/{actor}/AIScheduleRef.json")));
        let root = schedule.root.unwrap();
        assert_eq!(talks(&root, "default"), Some(ours.clone()));
        assert_eq!(talks(&root, "story"), Some(ours.clone()), "the story's schedule talks through it too");
        assert_eq!(root.get("DefaultSchedule").unwrap().get("ActionSchedule").unwrap().len(), 2, "its actions left");
        // (a schedule of the story's without a talk of its own gets one)
        game.schedule.entries = vec![true, false];
        let out = c.outputs(&Game { files: Some(&game), ..Game::default() }).unwrap();
        let story = dict(vec![("ConditionFlag", Node::string("Story_IsAfter"))]);
        let mut schedule = byml(dict(vec![
            ("ConditionalSchedule", Node::Array(vec![story])),
            ("DefaultSchedule", dict(vec![("EventEntry", Node::Array(vec![Node::string("its talk")]))])),
        ]));
        applied(&mut schedule, output(&out, &format!("packs/{actor}/AIScheduleRef.json")));
        assert_eq!(talks(schedule.root.as_ref().unwrap(), "story"), Some(ours));
    }

    /// A game character's schedule file as the game's are: a default and three schedules of the story's, each with
    /// its actions and its entries. The talk (`talk`: an EventSetting row's name) is one entry among what the
    /// character does as Link comes near and its meeting with a friend; one schedule has no talk, one no entries.
    fn storied_schedule(talk: &str) -> Document {
        let event =
            |row: &str| Node::string(&format!("Work/Event/EventSetting/{row}.engine__event__EventSettingParam.gyml"));
        let entry = |kind: &str, keys: Vec<(&str, Node)>| {
            let mut all = vec![
                ("$parent", Node::string(&format!("Work/AISchedule/{kind}/{kind}Base.game__aischedule__{kind}.gyml"))),
                ("$type", Node::string(&format!("game__aischedule__{kind}"))),
            ];
            all.extend(keys);
            dict(all)
        };
        let action = |kind: &str, hour: u32| {
            dict(vec![
                ("ActionTimeDivision", Node::UInt(crate::patch::flag_hash(SCHEDULE_FREE.as_bytes()))),
                ("ActionType", Node::UInt(crate::patch::flag_hash(kind.as_bytes()))),
                ("Setting", dict(vec![("ArrivalAS", Node::string("Act_FoldArm"))])),
                ("StartTime", Node::UInt(hour)),
            ])
        };
        let near =
            entry("OnNearPlayer", vec![("Distance", Node::Float(8.0)), ("EventName", event("Npc_Villager_D_N"))]);
        let meeting = entry(
            "OnActorGathering",
            vec![
                ("NearEventName", event("Npc_Villager_C0_GN")),
                ("TalkEventName", event("Npc_Villager_C0_GT")),
                ("TargetAction", Node::Array(vec![Node::UInt(crate::patch::flag_hash(b"Action5"))])),
            ],
        );
        let said =
            |row: &str| entry("OnPlayerTalk", vec![("EventName", event(if talk.is_empty() { row } else { talk }))]);
        byml(dict(vec![
            (
                "ConditionalSchedule",
                Node::Array(vec![
                    dict(vec![
                        ("ActionSchedule", Node::Array(vec![action("Action5", 6), action("Action2", 20)])),
                        ("ConditionFlag", Node::string("Village_FriendsTalk01")),
                        ("EventEntry", Node::Array(vec![said("Npc_Villager_C0_T"), meeting])),
                    ]),
                    // (a state the character cannot be talked to in: it only reacts as Link comes near)
                    dict(vec![
                        ("ActionSchedule", Node::Array(vec![action("Action3", 0)])),
                        ("ConditionFlag", Node::string("Village_IsAfter_Exp")),
                        ("EventEntry", Node::Array(vec![near.clone()])),
                        ("IsReverseCondition", Node::Bool(true)),
                    ]),
                    dict(vec![
                        ("ActionSchedule", Node::Array(vec![action("Action3", 0)])),
                        ("ConditionFlag", Node::string("Village_Gone")),
                    ]),
                ]),
            ),
            (
                "DefaultSchedule",
                dict(vec![
                    (
                        "ActionSchedule",
                        Node::Array(vec![action("Action5", 6), action("Wander1", 12), action("Action2", 20)]),
                    ),
                    ("EventEntry", Node::Array(vec![near, said("Npc_Villager_D_T")])),
                ]),
            ),
        ]))
    }

    /// The village with the storied schedule as its villager's.
    fn storied_village() -> Village {
        let file = GameSchedule::named("Npc_Villager").file;
        let schedule = GameSchedule::read(file, storied_schedule("").root.as_ref());
        Village { schedule, ..village() }
    }

    const OUR_TALK: &str = "Work/Event/EventSetting/Mb_Talk_Smith.engine__event__EventSettingParam.gyml";

    #[test]
    fn a_changed_game_actors_talk_is_the_only_thing_of_its_schedule_that_differs() {
        let mut c = Content::new("a/b", "");
        assert!(c.declare("changeActor", br#"{"actor": "Npc_Villager", "talk": "a/b"}"#).is_err(), "a row's name");
        let actor = c.declare("changeActor", br#"{"actor": "Npc_Villager", "talk": "Mb_Talk_Smith"}"#).unwrap();
        assert_eq!(actor, "Npc_Villager");
        let game = storied_village();
        let out = c.outputs(&Game { files: Some(&game), ..Game::default() }).unwrap();
        // (nothing of the actor but its talk: no pack of it, no row, no other patch)
        let made: Vec<&str> = out.iter().map(|o| o.path.as_str()).collect();
        assert_eq!(made, ["patches/talk-0.json", "plan.json"], "the talk's patch and nothing else");
        let patch = String::from_utf8_lossy(output(&out, "patches/talk-0.json")).into_owned();
        assert!(patch.contains(&format!("\"target\": \"{}\"", game.schedule.file)), "its schedule's file: {patch}");
        // (the produced file: the game's, but for the talk's event in the two schedules that have a talk)
        let mut produced = storied_schedule("");
        applied(&mut produced, patch.as_bytes());
        assert_eq!(produced, storied_schedule("Mb_Talk_Smith"), "only the talk's entry differs");
        assert_ne!(produced, storied_schedule(""));
        let root = produced.root.as_ref().unwrap();
        let entries = |s: &Node| s.get("EventEntry").and_then(Node::as_array).cloned();
        let default = entries(root.get("DefaultSchedule").unwrap()).unwrap();
        assert_eq!(default[1].get("EventName").and_then(Node::text), Some(OUR_TALK));
        assert!(
            default[0].get("EventName").and_then(Node::text).unwrap().contains("Npc_Villager_D_N"),
            "its near reaction"
        );
        let story = root.get("ConditionalSchedule").and_then(Node::as_array).unwrap();
        let first = entries(&story[0]).unwrap();
        assert_eq!(first[0].get("EventName").and_then(Node::text), Some(OUR_TALK), "in the story's state too");
        assert!(
            first[1].get("TalkEventName").and_then(Node::text).unwrap().contains("C0_GT"),
            "its meeting is the game's"
        );
        assert_eq!(entries(&story[1]).unwrap().len(), 1, "a schedule with no talk gets none");
        assert!(story[2].get("EventEntry").is_none(), "nor one with no entries");
        assert_eq!(story[1].get("IsReverseCondition"), Some(&Node::Bool(true)));
    }

    #[test]
    fn a_changed_game_actors_talk_and_a_schedule_of_it_change_one_file_at_different_places() {
        let mut c = Content::new("a/b", "");
        c.declare("changeActor", br#"{"actor": "Npc_Villager", "talk": "Mb_Talk_Smith"}"#).unwrap();
        let def = br#"{"actor": "Npc_Villager", "placement": "00a1b2c3d4e5f607", "map": "Village", "age": "adult",
            "actions": [{"at": "6:00", "go": [4, 0, 2]}, {"at": "18:00", "go": [1, 0, 30]}]}"#;
        c.declare("schedule", def).unwrap();
        let game = storied_village();
        let out = c.outputs(&Game { files: Some(&game), ..Game::default() }).unwrap();
        assert!(!out.iter().any(|o| o.path.starts_with("packs/")), "no pack: the talk and the day are patches");
        let target = format!("\"target\": \"{}\"", game.schedule.file);
        for file in ["patches/talk-0.json", "patches/schedule-0.json"] {
            assert!(String::from_utf8_lossy(output(&out, file)).contains(&target), "{file}: the one file");
        }
        // (in either order: the day sets each schedule's actions, the talk one key of one entry)
        for order in
            [["patches/talk-0.json", "patches/schedule-0.json"], ["patches/schedule-0.json", "patches/talk-0.json"]]
        {
            let mut produced = storied_schedule("");
            for file in order {
                applied(&mut produced, output(&out, file));
            }
            let root = produced.root.as_ref().unwrap();
            let default = root.get("DefaultSchedule").unwrap();
            assert_eq!(default.get("ActionSchedule").unwrap().len(), 2, "the mod's day");
            // (its entries: the game's, the talk ours)
            let mut entries = storied_schedule("Mb_Talk_Smith");
            let theirs = entries.root.take().unwrap();
            assert_eq!(default.get("EventEntry"), theirs.get("DefaultSchedule").unwrap().get("EventEntry"));
            let story = |r: &Node, n: usize| r.get("ConditionalSchedule").and_then(Node::as_array).unwrap()[n].clone();
            assert_eq!(story(root, 0).get("EventEntry"), story(&theirs, 0).get("EventEntry"));
            assert_eq!(story(root, 1).get("ConditionFlag"), story(&theirs, 1).get("ConditionFlag"));
        }
    }

    #[test]
    fn a_changed_game_actors_talk_goes_with_its_other_changes_and_needs_a_talk_to_replace() {
        // (with another change: its pack as before, without a schedule component; the talk still the file's patch)
        let mut c = Content::new("a/b", "");
        let def = br#"{"actor": "Npc_Villager", "talk": "Mb_Talk_Smith", "components": {"Life": {"MaxLife": 12}}}"#;
        c.declare("changeActor", def).unwrap();
        let game = storied_village();
        let out = c.outputs(&Game { files: Some(&game), ..Game::default() }).unwrap();
        let spec = String::from_utf8_lossy(output(&out, "packs/Npc_Villager.txt")).into_owned();
        assert!(!spec.contains("AIScheduleRef"), "the talk is not a component of the pack: {spec}");
        let mut produced = storied_schedule("");
        applied(&mut produced, output(&out, "patches/talk-0.json"));
        assert_eq!(produced, storied_schedule("Mb_Talk_Smith"));
        // (a character nobody talks to has no talk to take the place of: said, never a talk added)
        let mut c = Content::new("a/b", "");
        c.declare("changeActor", br#"{"actor": "Npc_Villager", "talk": "Mb_Talk_Smith"}"#).unwrap();
        // (the village's plain schedule: entries that are no OnPlayerTalk)
        let mut game = storied_village();
        game.schedule = GameSchedule::read(game.schedule.file.clone(), village_schedule().root.as_ref());
        let e = c.outputs(&Game { files: Some(&game), ..Game::default() }).unwrap_err();
        assert_eq!(e.code(), "plan.talk");
        assert!(e.to_string().contains("Npc_Villager") && e.to_string().contains("no schedule"), "{e}");
        // (an actor of no schedule: the game's own word for it)
        let mut c = Content::new("a/b", "");
        c.declare("changeActor", br#"{"actor": "Npc_Nobody", "talk": "Mb_Talk_Smith"}"#).unwrap();
        let e = c.outputs(&Game { files: Some(&game), ..Game::default() }).unwrap_err();
        assert_eq!(e.code(), "plan.talk");
        // (a game with no file to read, the fake game: the actor's own file, its default's talk)
        let out = c.outputs(&Game::default()).unwrap();
        let patch = String::from_utf8_lossy(output(&out, "patches/talk-0.json")).into_owned();
        assert!(
            patch.contains("Component/AIScheduleParam/Npc_Nobody.game__component__AIScheduleParam.bgyml"),
            "{patch}"
        );
        assert!(patch.contains("\"path\": \"DefaultSchedule/EventEntry/0/EventName\""), "{patch}");
    }

    #[test]
    fn a_game_characters_places_take_its_game_days_own_action_numbers() {
        // (the villager's game day goes to Action5 then Action2 (and walks between): its own talk asks which action
        // it is at and answers only at those; a day of the mod's is numbered by them first, so its talk still answers.
        // Action3 is only in states it cannot be talked in: the third place takes the first number left, 1)
        let mut c = Content::new("a/b", "");
        let def = br#"{"actor": "Npc_Villager", "placement": "00a1b2c3d4e5f607", "map": "Village", "age": "adult",
            "actions": [{"at": "6:00", "go": [4, 0, 2]}, {"at": "12:00", "go": [8, 0, 2]}, {"at": "18:00", "go": [1, 0, 30]}]}"#;
        c.declare("schedule", def).unwrap();
        let game = storied_village();
        let out = c.outputs(&Game { files: Some(&game), ..Game::default() }).unwrap();
        let mut produced = storied_schedule("");
        applied(&mut produced, output(&out, "patches/schedule-0.json"));
        let root = produced.root.as_ref().unwrap();
        let kinds = |s: &Node| -> Vec<u32> {
            let list = s.get("ActionSchedule").and_then(Node::as_array).unwrap();
            list.iter()
                .map(|a| match a.get("ActionType") {
                    Some(&Node::UInt(k)) => k,
                    _ => 0,
                })
                .collect()
        };
        let hash = |name: &str| crate::patch::flag_hash(name.as_bytes());
        let want = vec![hash("Action5"), hash("Action2"), hash("Action1")];
        assert_eq!(kinds(root.get("DefaultSchedule").unwrap()), want, "the talking days' numbers, then the rest");
        for story in root.get("ConditionalSchedule").and_then(Node::as_array).unwrap() {
            assert_eq!(kinds(story), want, "the same in each state of the story");
        }
        // (each place's anchor is of its action's number, and the placement is linked to it)
        let file = "Banc/Village/Village_Adult_Static.bcett.byml.zs";
        let anchors = String::from_utf8_lossy(output(&out, "patches/anchors-0.json")).into_owned();
        let walk = String::from_utf8_lossy(output(&out, "patches/walk-0.json")).into_owned();
        for (n, at) in [(5, "[4, 0, 2]"), (2, "[8, 0, 2]"), (1, "[1, 0, 30]")] {
            let id = format!("0x{:016x}", anchor_hash("a/b", file, 0x00a1_b2c3_d4e5_f607, n));
            let anchor =
                anchors.lines().find(|l| l.contains(&id)).unwrap_or_else(|| panic!("no anchor {n}: {anchors}"));
            assert!(anchor.contains(&format!("\"Gyaml\": \"AnchorAction{n}\"")), "{anchor}");
            assert!(anchor.contains(&format!("\"Translate\": {at}")), "{anchor}");
            assert!(walk.contains(&format!("\"link\": \"{id}\"")), "{walk}");
        }
        // (the third place has no number of its talking days: said in the patch)
        let day = String::from_utf8_lossy(output(&out, "patches/schedule-0.json")).into_owned();
        assert!(day.contains("its own talk may not answer at place 3 ("), "{day}");
    }

    #[test]
    fn a_schedule_that_keeps_the_talk_is_refused_where_the_game_day_has_no_action_for_it() {
        let schedule = |actions: &str, keep: bool| {
            let mut c = Content::new("a/b", "");
            let rail = c
                .declare(
                    "path",
                    br#"{"id": "Loop", "map": "Village", "age": "adult", "points": [[0, 0, 0], [8, 0, 0]]}"#,
                )
                .unwrap();
            let keep = if keep { r#", "keepTalk": true"# } else { "" };
            let def = format!(
                r#"{{"actor": "Npc_Villager", "placement": "00a1b2c3d4e5f607", "map": "Village", "age": "adult"{keep},
                    "actions": [{}]}}"#,
                actions.replace("RAIL", &rail)
            );
            c.declare("schedule", def.as_bytes()).map(|_| c)
        };
        let game = storied_village();
        let made = |c: &Content| c.outputs(&Game { files: Some(&game), ..Game::default() });
        // (two places and a walk: the game's day has two places and a walk of its own)
        let fits =
            r#"{"at": "6:00", "go": [4, 0, 2]}, {"at": "12:00", "walk": "RAIL"}, {"at": "18:00", "go": [1, 0, 30]}"#;
        assert!(made(&schedule(fits, true).unwrap()).is_ok());
        // (a third and a fourth place: the states it talks in go to two numbers (5 and 2), no more)
        let more = r#"{"at": "6:00", "go": [4, 0, 2]}, {"at": "9:00", "go": [5, 0, 2]}, {"at": "12:00", "go": [6, 0, 2]},
            {"at": "18:00", "go": [1, 0, 30]}"#;
        let out = made(&schedule(more, false).unwrap()).expect("not asked: made, the patch saying so");
        let day = String::from_utf8_lossy(output(&out, "patches/schedule-0.json")).into_owned();
        assert!(day.contains("its own talk may not answer at place 3, place 4"), "{day}");
        let e = made(&schedule(more, true).unwrap()).unwrap_err();
        assert_eq!(e.code(), "plan.patrol");
        let why = e.to_string();
        assert!(why.contains("Npc_Villager") && why.contains("place 4") && why.contains("talk"), "{why}");
        // (with a talk of the mod's the character's own talk is not what answers: nothing to keep)
        let mut c = schedule(more, true).unwrap();
        c.declare("changeActor", br#"{"actor": "Npc_Villager", "talk": "Mb_Talk_Smith"}"#).unwrap();
        assert!(made(&c).is_ok());
        // (a walk for a character whose game day has none)
        let mut still = storied_village();
        let mut doc = storied_schedule("");
        let noon = crate::patch::Patch::parse(
            br#"{"target": "x", "ops": [{"op": "remove", "path": "DefaultSchedule/ActionSchedule/1"}]}"#,
        )
        .unwrap();
        assert!(
            crate::patch::apply(&mut doc, &[crate::patch::PatchUse { patch: &noon, layer: 1 }]).failures.is_empty()
        );
        still.schedule = GameSchedule::read(still.schedule.file.clone(), doc.root.as_ref());
        let e = schedule(fits, true).unwrap().outputs(&Game { files: Some(&still), ..Game::default() }).unwrap_err();
        assert!(e.to_string().contains("its walk"), "{e}");
        assert!(schedule(fits, false).is_ok() && schedule(r#"{"go": [4, 0, 2]}"#, true).is_ok());
        let mut c = Content::new("a/b", "");
        let bad = br#"{"actor": "Npc_Villager", "placement": "00a1b2c3d4e5f607", "map": "Village", "age": "adult",
            "keepTalk": "yes", "actions": [{"go": [4, 0, 2]}]}"#;
        assert!(c.declare("schedule", bad).is_err(), "true or false");
    }

    #[test]
    fn a_changed_game_actors_talk_replaces_every_talk_entry_of_a_schedule() {
        // (a schedule with two talk entries, the near reaction between them: both talks are the mod's)
        let entry = |kind: &str, row: &str| {
            dict(vec![
                ("$parent", Node::string(&format!("Work/AISchedule/{kind}/{kind}Base.game__aischedule__{kind}.gyml"))),
                ("$type", Node::string(&format!("game__aischedule__{kind}"))),
                (
                    "EventName",
                    Node::string(&format!("Work/Event/EventSetting/{row}.engine__event__EventSettingParam.gyml")),
                ),
            ])
        };
        let doc = |first: &str, second: &str| {
            byml(dict(vec![(
                "DefaultSchedule",
                dict(vec![(
                    "EventEntry",
                    Node::Array(vec![
                        entry("OnPlayerTalk", first),
                        entry("OnNearPlayer", "Npc_Villager_N"),
                        entry("OnPlayerTalk", second),
                    ]),
                )]),
            )]))
        };
        let mut game = village();
        game.schedule =
            GameSchedule::read(game.schedule.file.clone(), doc("Npc_Villager_T", "Npc_Villager_T2").root.as_ref());
        let mut c = Content::new("a/b", "");
        c.declare("changeActor", br#"{"actor": "Npc_Villager", "talk": "Mb_Talk_Smith"}"#).unwrap();
        let out = c.outputs(&Game { files: Some(&game), ..Game::default() }).unwrap();
        let mut produced = doc("Npc_Villager_T", "Npc_Villager_T2");
        applied(&mut produced, output(&out, "patches/talk-0.json"));
        assert_eq!(
            produced,
            doc("Mb_Talk_Smith", "Mb_Talk_Smith"),
            "both talks the mod's, the near reaction the game's"
        );
    }

    #[test]
    fn only_the_states_a_character_talks_in_give_its_places_numbers() {
        // (the storied villager talks in its default state and the story's first: Action5 and Action2. Action3 is
        // only in the states it cannot be talked in, so its talk gives no sign of answering there)
        let three = |keep: bool| {
            let mut c = Content::new("a/b", "");
            let keep = if keep { r#", "keepTalk": true"# } else { "" };
            let def = format!(
                r#"{{"actor": "Npc_Villager", "placement": "00a1b2c3d4e5f607", "map": "Village", "age": "adult"{keep},
                    "actions": [{{"at": "6:00", "go": [4, 0, 2]}}, {{"at": "12:00", "go": [8, 0, 2]}},
                    {{"at": "18:00", "go": [1, 0, 30]}}]}}"#
            );
            c.declare("schedule", def.as_bytes()).unwrap();
            c
        };
        let game = storied_village();
        let e = three(true).outputs(&Game { files: Some(&game), ..Game::default() }).unwrap_err();
        assert_eq!(e.code(), "plan.patrol");
        assert!(e.to_string().contains("place 3") && e.to_string().contains("2 places"), "{e}");
        let out = three(false).outputs(&Game { files: Some(&game), ..Game::default() }).unwrap();
        let day = String::from_utf8_lossy(output(&out, "patches/schedule-0.json")).into_owned();
        assert!(day.contains("its own talk may not answer at place 3"), "{day}");
        // (a character nobody can talk to has no talk to keep: nothing said, nothing refused)
        let mut mute = storied_village();
        mute.schedule = GameSchedule::read(mute.schedule.file.clone(), village_schedule().root.as_ref());
        assert!(mute.schedule.talks.iter().all(Vec::is_empty));
        let out = three(true).outputs(&Game { files: Some(&mute), ..Game::default() }).unwrap();
        let day = String::from_utf8_lossy(output(&out, "patches/schedule-0.json")).into_owned();
        assert!(!day.contains("may not answer"), "{day}");
    }

    /// The game's events' table, in the tests' game.
    const EVENT_SETTING: &str = "RSDB/EventSetting.Product.100.rstbl.byml.zs";
    /// The villager's talk's flow ([`crate::evfl::tests::talk_flow`]).
    const TALK_FLOW: &str = "Event/EventFlow/Npc_Villager.bfevfl.zs";

    /// The village whose villager's day goes to two places (`Action1` at 6:00, `Action2` at 18:00) and walks no path,
    /// and whose talk (row `Npc_Villager_D_T` of the events' table) is `flow`: the game's file of [`TALK_FLOW`], `None`
    /// when the game has no such file.
    struct Talker {
        village: Village,
        table: Vec<u8>,
        flow: Option<Vec<u8>>,
    }
    impl GameFiles for Talker {
        fn model_of(&self, name: &str) -> Result<GameModel, String> {
            self.village.model_of(name)
        }
        fn file(&self, path: &str) -> Option<Vec<u8>> {
            match path {
                EVENT_SETTING => Some(self.table.clone()),
                TALK_FLOW => self.flow.clone(),
                _ => self.village.file(path),
            }
        }
        fn schedule_of(&self, actor: &str) -> Result<GameSchedule, String> {
            self.village.schedule_of(actor)
        }
        fn runs(&self, actor: &str) -> Result<bool, String> {
            self.village.runs(actor)
        }
    }

    fn talker(flow: Option<Vec<u8>>) -> Talker {
        let event =
            |row: &str| Node::string(&format!("Work/Event/EventSetting/{row}.engine__event__EventSettingParam.gyml"));
        let action = |kind: &str, hour: u32| {
            dict(vec![
                ("ActionTimeDivision", Node::UInt(crate::patch::flag_hash(SCHEDULE_FREE.as_bytes()))),
                ("ActionType", Node::UInt(crate::patch::flag_hash(kind.as_bytes()))),
                ("StartTime", Node::UInt(hour)),
            ])
        };
        let talk = dict(vec![
            ("$parent", Node::string(ON_PLAYER_TALK)),
            ("$type", Node::string(ON_PLAYER_TALK_TYPE)),
            ("EventName", event("Npc_Villager_D_T")),
        ]);
        let doc = byml(dict(vec![(
            "DefaultSchedule",
            dict(vec![
                ("ActionSchedule", Node::Array(vec![action("Action1", 6), action("Action2", 18)])),
                ("EventEntry", Node::Array(vec![talk])),
            ]),
        )]));
        let row = |id: &str, entry: &str| {
            dict(vec![
                ("EntryPointName", Node::string(entry)),
                ("FlowchartFileName", Node::string("Work/Event/EventFlow/Npc_Villager.evfc")),
                ("__RowId", Node::string(id)),
            ])
        };
        let table = byml(Node::Array(vec![row("Npc_Villager_D_N", "Near"), row("Npc_Villager_D_T", "Talk")]));
        let file = GameSchedule::named("Npc_Villager").file;
        let village = Village { schedule: GameSchedule::read(file, doc.root.as_ref()), ..village() };
        Talker { village, table: table.write().unwrap(), flow }
    }

    /// A schedule of the villager of three places and a walk, keeping its talk when `keep`.
    fn longer_day(keep: bool) -> Content {
        let mut c = Content::new("a/b", "");
        let rail = c
            .declare("path", br#"{"id": "Loop", "map": "Village", "age": "adult", "points": [[0, 0, 0], [8, 0, 0]]}"#)
            .unwrap();
        let keep = if keep { r#", "keepTalk": true"# } else { "" };
        let def = format!(
            r#"{{"actor": "Npc_Villager", "placement": "00a1b2c3d4e5f607", "map": "Village", "age": "adult"{keep},
                "actions": [{{"at": "6:00", "go": [4, 0, 2]}}, {{"at": "9:00", "go": [5, 0, 2]}},
                {{"at": "12:00", "go": [6, 0, 2]}}, {{"at": "15:00", "walk": "{rail}"}}]}}"#
        );
        c.declare("schedule", def.as_bytes()).unwrap();
        c
    }

    /// The stage's patches of the event flow `target`.
    fn flow_patches<'o>(out: &'o [Output], target: &str) -> Vec<&'o [u8]> {
        out.iter()
            .filter(|o| o.path.starts_with("patches/"))
            .filter_map(|o| match &o.file {
                OutputFile::Bytes(b) => Some(b.as_slice()),
                OutputFile::Copy { .. } => None,
            })
            .filter(|b| String::from_utf8_lossy(b).contains(&format!("\"target\": \"{target}\"")))
            .collect()
    }

    #[test]
    fn a_day_longer_than_the_game_days_copies_the_characters_talk_to_its_new_places_and_its_walk() {
        // (its talk asks the action first: its own day's two answer, every other ends the talk. The mod's day goes
        // to a third place, Action3 (answers 4 at the place, 5 on the way), and walks (Wander1: answer 22, which the
        // switch has no case for))
        let flow = crate::evfl::tests::talk_flow();
        let game = talker(Some(flow.clone()));
        let g = Game { files: Some(&game), event_setting: Some(EVENT_SETTING), ..Game::default() };
        let out = longer_day(true).outputs(&g).expect("its talk copied: nothing to refuse");
        let day = String::from_utf8_lossy(output(&out, "patches/schedule-0.json")).into_owned();
        assert!(!day.contains("may not answer"), "{day}");
        let patches = flow_patches(&out, TALK_FLOW);
        assert_eq!(patches.len(), 1, "one patch of its talk's flow");
        let patch = crate::patch::Patch::parse(patches[0]).expect("a flow patch");
        let made =
            crate::evfl::apply(&flow, &[crate::patch::PatchUse { patch: &patch, layer: 1 }], &|_| "a/b".to_owned());
        assert!(made.failures.is_empty(), "{:?}", made.failures);
        let (before, first) = crate::evfl::tests::events(&flow);
        let (after, now) = crate::evfl::tests::events(&made.flow.expect("the flow patched"));
        assert_eq!((after.len(), now), (before.len(), first), "no event made, the talk starting where it did");
        // (the third place says what it says at its first place (There1), on the way there what it says on its way
        // (Way1); the walk what it says at its first place)
        let mut want = before[0].cases.clone();
        want.extend([(4, 1), (5, 2), (22, 1)]);
        assert_eq!(after[0].cases, want, "the new numbers' answers copied, the others as they were");
        for (b, a) in before.iter().zip(&after).skip(1) {
            assert_eq!(format!("{b:?}"), format!("{a:?}"), "nothing else of the flow changes");
        }
        // (the same without keepTalk: copied all the same)
        let out = longer_day(false).outputs(&g).unwrap();
        assert_eq!(flow_patches(&out, TALK_FLOW).len(), 1);
    }

    #[test]
    fn a_talk_that_cannot_be_copied_is_still_refused_with_keep_talk_and_one_that_asks_nothing_is_left() {
        // (the game has no file of its flow: the talk cannot be read, and keepTalk refuses as before, saying why)
        let game = talker(None);
        let g = Game { files: Some(&game), event_setting: Some(EVENT_SETTING), ..Game::default() };
        let e = longer_day(true).outputs(&g).unwrap_err();
        assert_eq!(e.code(), "plan.patrol");
        let why = e.to_string();
        assert!(why.contains("place 3") && why.contains("its walk") && why.contains(TALK_FLOW), "{why}");
        let out = longer_day(false).outputs(&g).expect("not asked: made, the patch saying so");
        assert!(flow_patches(&out, TALK_FLOW).is_empty());
        let day = String::from_utf8_lossy(output(&out, "patches/schedule-0.json")).into_owned();
        assert!(day.contains("its own talk may not answer at place 3, its walk"), "{day}");
        // (a talk that never asks the action answers everywhere: nothing to copy, nothing said, nothing refused)
        let game = talker(Some(crate::evfl::tests::made_up_flow()));
        let g = Game { files: Some(&game), event_setting: Some(EVENT_SETTING), ..Game::default() };
        let out = longer_day(true).outputs(&g).expect("nothing to refuse");
        assert!(flow_patches(&out, TALK_FLOW).is_empty());
        let day = String::from_utf8_lossy(output(&out, "patches/schedule-0.json")).into_owned();
        assert!(!day.contains("may not answer"), "{day}");
    }

    /// Two characters of the village whose talks are one flow ([`crate::evfl::tests::shared_talk_flow`]): the villager
    /// (its day `Action1` at 6:00 and `Action2` at 18:00, its talk the row `Npc_Villager_D_T`) and `Npc_Other`
    /// (`Action3` and `Action4`, the row `Npc_Other_D_T`), both rows starting the flow's `Talk`, each placed in the
    /// village (`...f607` and `...f608`).
    struct TwoTalkers {
        map: Vec<u8>,
        table: Vec<u8>,
        flow: Vec<u8>,
        villager: GameSchedule,
        other: GameSchedule,
    }
    impl GameFiles for TwoTalkers {
        fn model_of(&self, name: &str) -> Result<GameModel, String> {
            Err(format!("no model {name}"))
        }
        fn file(&self, path: &str) -> Option<Vec<u8>> {
            match path {
                VILLAGE_MAP => Some(self.map.clone()),
                EVENT_SETTING => Some(self.table.clone()),
                TALK_FLOW => Some(self.flow.clone()),
                _ => None,
            }
        }
        fn schedule_of(&self, actor: &str) -> Result<GameSchedule, String> {
            match actor {
                "Npc_Villager" => Ok(self.villager.clone()),
                "Npc_Other" => Ok(self.other.clone()),
                _ => Err(format!("the game has no actor {actor}")),
            }
        }
        fn runs(&self, _actor: &str) -> Result<bool, String> {
            Ok(true)
        }
    }

    fn two_talkers() -> TwoTalkers {
        let day = |actor: &str, row: &str, kinds: [&str; 2]| {
            let action = |kind: &str, hour: u32| {
                dict(vec![
                    ("ActionTimeDivision", Node::UInt(crate::patch::flag_hash(SCHEDULE_FREE.as_bytes()))),
                    ("ActionType", Node::UInt(crate::patch::flag_hash(kind.as_bytes()))),
                    ("StartTime", Node::UInt(hour)),
                ])
            };
            let talk = dict(vec![
                ("$parent", Node::string(ON_PLAYER_TALK)),
                ("$type", Node::string(ON_PLAYER_TALK_TYPE)),
                (
                    "EventName",
                    Node::string(&format!("Work/Event/EventSetting/{row}.engine__event__EventSettingParam.gyml")),
                ),
            ]);
            let doc = byml(dict(vec![(
                "DefaultSchedule",
                dict(vec![
                    ("ActionSchedule", Node::Array(vec![action(kinds[0], 6), action(kinds[1], 18)])),
                    ("EventEntry", Node::Array(vec![talk])),
                ]),
            )]));
            GameSchedule::read(GameSchedule::named(actor).file, doc.root.as_ref())
        };
        let row = |id: &str| {
            dict(vec![
                ("EntryPointName", Node::string("Talk")),
                ("FlowchartFileName", Node::string("Work/Event/EventFlow/Npc_Villager.evfc")),
                ("__RowId", Node::string(id)),
            ])
        };
        let table = byml(Node::Array(vec![row("Npc_Villager_D_T"), row("Npc_Other_D_T")]));
        let at = Node::Array(vec![Node::Float(1.0), Node::Float(0.0), Node::Float(2.0)]);
        let placed = |actor: &str, hash: u64| {
            dict(vec![("Gyaml", Node::string(actor)), ("Hash", Node::UInt64(hash)), ("Translate", at.clone())])
        };
        let map = byml(dict(vec![(
            "Actors",
            Node::Array(vec![
                placed("Npc_Villager", 0x00a1_b2c3_d4e5_f607),
                placed("Npc_Other", 0x00a1_b2c3_d4e5_f608),
            ]),
        )]));
        TwoTalkers {
            map: map.write().unwrap(),
            table: table.write().unwrap(),
            flow: crate::evfl::tests::shared_talk_flow(),
            villager: day("Npc_Villager", "Npc_Villager_D_T", ["Action1", "Action2"]),
            other: day("Npc_Other", "Npc_Other_D_T", ["Action3", "Action4"]),
        }
    }

    /// The villager's and the other character's days of the mod: `places` places each, and a walk each when `walk`.
    fn two_days(places: usize, walk: bool) -> Content {
        let mut c = Content::new("a/b", "");
        let rail = c
            .declare("path", br#"{"id": "Loop", "map": "Village", "age": "adult", "points": [[0, 0, 0], [8, 0, 0]]}"#)
            .unwrap();
        for (actor, placement) in [("Npc_Villager", "00a1b2c3d4e5f607"), ("Npc_Other", "00a1b2c3d4e5f608")] {
            let mut actions: Vec<String> =
                (0..places).map(|k| format!(r#"{{"at": "{}:00", "go": [{k}, 0, 2]}}"#, k + 1)).collect();
            if walk {
                actions.push(format!(r#"{{"at": "20:00", "walk": "{rail}"}}"#));
            }
            let def = format!(
                r#"{{"actor": "{actor}", "placement": "{placement}", "map": "Village", "age": "adult",
                    "actions": [{}]}}"#,
                actions.join(", ")
            );
            c.declare("schedule", def.as_bytes()).unwrap();
        }
        c
    }

    #[test]
    fn two_characters_whose_talks_are_one_flow_take_numbers_of_their_own_and_say_their_own_lines() {
        // (finding 8 of the base's review: the game's switch asks the speaker's own action, and its cases are one for
        // both. The villager's places past its game day's took Action3 and Action4, the other's lines there, and the
        // other's took Action1 and Action2, the villager's: each said the other's words. Now each new place takes a
        // number no line and no other place has: the villager 5 and 6, the other 7 and 8, each copied from its own)
        let game = two_talkers();
        let g = Game { files: Some(&game), event_setting: Some(EVENT_SETTING), ..Game::default() };
        let out = two_days(4, false).outputs(&g).expect("made");
        let file = "Banc/Village/Village_Adult_Static.bcett.byml.zs";
        let anchors = String::from_utf8_lossy(output(&out, "patches/anchors-0.json")).into_owned();
        for (placement, numbers) in [(0x00a1_b2c3_d4e5_f607, [1, 2, 5, 6]), (0x00a1_b2c3_d4e5_f608, [3, 4, 7, 8])] {
            for (k, n) in numbers.into_iter().enumerate() {
                let id = format!("0x{:016x}", anchor_hash("a/b", file, placement, n));
                let anchor = anchors
                    .lines()
                    .find(|l| l.contains(&id))
                    .unwrap_or_else(|| panic!("0x{placement:016x}: place {} is not Action{n}: {anchors}", k + 1));
                assert!(anchor.contains(&format!("\"Gyaml\": \"AnchorAction{n}\"")), "{anchor}");
                assert!(anchor.contains(&format!("\"Translate\": [{k}, 0, 2]")), "{anchor}");
            }
        }
        let patches = flow_patches(&out, TALK_FLOW);
        assert_eq!(patches.len(), 1, "one patch of the shared flow");
        let patch = crate::patch::Patch::parse(patches[0]).expect("a flow patch");
        let flow = crate::evfl::tests::shared_talk_flow();
        let made =
            crate::evfl::apply(&flow, &[crate::patch::PatchUse { patch: &patch, layer: 1 }], &|_| "a/b".to_owned());
        assert!(made.failures.is_empty(), "{:?}", made.failures);
        let (before, _) = crate::evfl::tests::events(&flow);
        let (after, _) = crate::evfl::tests::events(&made.flow.expect("the flow patched"));
        // (the villager's Action5 and Action6 say its There1 and Way1 (events 1 and 2); the other's Action7 and
        // Action8 its own OtherThere3 and OtherWay3 (5 and 6); every line of the game's where it was)
        let mut want = before[0].cases.clone();
        want.extend([(8, 1), (9, 2), (10, 1), (11, 2), (12, 5), (13, 6), (14, 5), (15, 6)]);
        assert_eq!(after[0].cases, want);
    }

    #[test]
    fn two_characters_whose_talks_are_one_flow_are_refused_where_one_answer_would_be_two_lines() {
        let game = two_talkers();
        let g = Game { files: Some(&game), event_setting: Some(EVENT_SETTING), ..Game::default() };
        // (five places each: the villager takes 1, 2, 5, 6 and 7, the other 3, 4, 8 and 9, and has no tenth number)
        let e = two_days(5, false).outputs(&g).expect_err("the nine numbers taken");
        assert_eq!(e.code(), "plan.patrol");
        let why = e.to_string();
        assert!(
            why.contains("Npc_Other")
                && why.contains("Npc_Villager")
                && why.contains(TALK_FLOW)
                && why.contains("fewer"),
            "{why}"
        );
        // (a walk each: the walk's answer is one, and neither's game day walks: the villager's copy would say its
        // There1 there, the other's its OtherThere3)
        let e = two_days(2, true).outputs(&g).expect_err("one walk answer, two lines");
        assert_eq!(e.code(), "plan.patrol");
        let why = e.to_string();
        assert!(why.contains("walk") && why.contains("Npc_Villager") && why.contains("Npc_Other"), "{why}");
        // (the same days without the walk: their own numbers, made)
        assert!(two_days(2, false).outputs(&g).is_ok());
    }

    #[test]
    fn two_talks_of_one_mod_on_one_schedule_file_are_refused() {
        // (a character and its variant of a later point of the story share one schedule file, as the game's shop
        // keepers do: two different talks of one mod would set the same keys, the last one silently winning)
        struct Shared(Village);
        impl GameFiles for Shared {
            fn model_of(&self, name: &str) -> Result<GameModel, String> {
                self.0.model_of(name)
            }
            fn file(&self, path: &str) -> Option<Vec<u8>> {
                self.0.file(path)
            }
            fn schedule_of(&self, actor: &str) -> Result<GameSchedule, String> {
                self.0.schedule_of(if actor == "Npc_Villager_Later" { "Npc_Villager" } else { actor })
            }
            fn runs(&self, actor: &str) -> Result<bool, String> {
                self.0.runs(actor)
            }
        }
        let game = Shared(storied_village());
        let both = |later: &str| {
            let mut c = Content::new("a/b", "");
            c.declare("changeActor", br#"{"actor": "Npc_Villager", "talk": "Mb_Talk_Smith"}"#).unwrap();
            let def = format!(r#"{{"actor": "Npc_Villager_Later", "talk": "{later}"}}"#);
            c.declare("changeActor", def.as_bytes()).unwrap();
            c.outputs(&Game { files: Some(&game), ..Game::default() })
        };
        let e = both("Mb_Talk_Other").expect_err("two talks of one file");
        assert_eq!(e.code(), "plan.talk");
        let why = e.to_string();
        assert!(
            why.contains("Npc_Villager_Later") && why.contains("Npc_Villager's") && why.contains(".bgyml"),
            "{why}"
        );
        // (the same talk for both is what either gives: made)
        assert!(both("Mb_Talk_Smith").is_ok());
    }

    /// The game's table of what each event's flow loads, beside its events' table ([`EVENT_SETTING`]).
    const EVENT_INFO: &str = "RSDB/GameAnalyzedEventInfo.Product.100.rstbl.byml.zs";
    /// The talk of the mod's a game character says under a flag: its flow ([`TALK_FLOW`]'s game file made of a game
    /// talk, as a dialog's is).
    const OUR_FLOW: &str = "Mb_Talk_Smith";

    /// The talker's village ([`talker`]), its events' table holding one more row of its talk's flow and entry point
    /// (`Npc_Other_D_T`, another character's talk through the same), and the game's table of what each event loads
    /// ([`EVENT_INFO`]: each talk's sub-flows).
    struct FlagTalker {
        talker: Talker,
        table: Vec<u8>,
        info: Vec<u8>,
    }
    impl GameFiles for FlagTalker {
        fn model_of(&self, name: &str) -> Result<GameModel, String> {
            self.talker.model_of(name)
        }
        fn file(&self, path: &str) -> Option<Vec<u8>> {
            match path {
                EVENT_SETTING => Some(self.table.clone()),
                EVENT_INFO => Some(self.info.clone()),
                _ => self.talker.file(path),
            }
        }
        fn schedule_of(&self, actor: &str) -> Result<GameSchedule, String> {
            self.talker.schedule_of(actor)
        }
        fn runs(&self, actor: &str) -> Result<bool, String> {
            self.talker.runs(actor)
        }
    }

    fn flag_talker(flow: Option<Vec<u8>>) -> FlagTalker {
        let row = |id: &str, entry: &str| {
            dict(vec![
                ("EntryPointName", Node::string(entry)),
                ("FlowchartFileName", Node::string("Work/Event/EventFlow/Npc_Villager.evfc")),
                ("__RowId", Node::string(id)),
            ])
        };
        let table = byml(Node::Array(vec![
            row("Npc_Other_D_T", "Talk"),
            row("Npc_Villager_D_N", "Near"),
            row("Npc_Villager_D_T", "Talk"),
        ]));
        let loads = |id: &str, flows: &[&str]| {
            dict(vec![
                ("SubFlowList", Node::Array(flows.iter().map(|f| Node::string(f)).collect())),
                ("__RowId", Node::string(id)),
            ])
        };
        let info = byml(Node::Array(vec![
            loads("Npc_Other_D_T", &["InitTalk"]),
            loads("Npc_Villager_D_N", &[]),
            loads("Npc_Villager_D_T", &["InitTalk", "NpcCommon"]),
        ]));
        FlagTalker { talker: talker(flow), table: table.write().unwrap(), info: info.write().unwrap() }
    }

    /// The game's table of what each event loads, as [`flag_talker`] has it.
    fn flag_talker_info() -> Document {
        Document::read(&flag_talker(None).info).unwrap()
    }

    /// A mod that gives the villager its talk ([`OUR_FLOW`], a row copied from the villager's own, made as a dialog's is,
    /// its loads the dialog's own) while its flag `:Ours` is set: `when` as given (none: the talk whole, as before).
    fn talk_under(when: Option<&str>) -> Content {
        let mut c = Content::new("a/b", "");
        c.declare("flag", br#"{"id": "Ours", "kind": "bool"}"#).unwrap();
        let row = format!(
            r#"{{"target": "{EVENT_SETTING}", "rows": [{{"op": "add", "key": "{OUR_FLOW}", "from": "Npc_Villager_D_T",
                "set": {{"FlowchartFileName": "Work/Event/EventFlow/{OUR_FLOW}.evfc"}}}}]}}"#
        );
        c.declare("patch", row.as_bytes()).unwrap();
        let loads = format!(
            r#"{{"target": "{EVENT_INFO}", "rows": [{{"op": "add", "key": "{OUR_FLOW}", "from": "Npc_Villager_D_T",
                "set": {{"SubFlowList": ["Dm_SY_GetInEvent", "InitTalk"]}}}}]}}"#
        );
        c.declare("patch", loads.as_bytes()).unwrap();
        let when = when.map(|w| format!(r#", "when": "{w}""#)).unwrap_or_default();
        let def = format!(r#"{{"actor": "Npc_Villager", "talk": "{OUR_FLOW}"{when}}}"#);
        c.declare("changeActor", def.as_bytes()).expect("a talk under a flag");
        c
    }

    /// The stage's rows patches of the table `target`.
    fn rows_patches<'o>(out: &'o [Output], target: &str) -> Vec<&'o [u8]> {
        out.iter()
            .filter(|o| o.path.starts_with("patches/talk"))
            .filter_map(|o| match &o.file {
                OutputFile::Bytes(b) => Some(b.as_slice()),
                OutputFile::Copy { .. } => None,
            })
            .filter(|b| String::from_utf8_lossy(b).contains(&format!("\"target\": \"{target}\"")))
            .collect()
    }

    #[test]
    fn a_talk_under_a_flag_leaves_the_games_schedule_and_its_talks_flow_as_they_were_while_the_flag_is_clear() {
        let flow = crate::evfl::tests::talk_flow();
        let game = flag_talker(Some(flow.clone()));
        let g = Game { files: Some(&game), event_setting: Some(EVENT_SETTING), ..Game::default() };
        let out = talk_under(Some(":Ours")).outputs(&g).expect("the talk under its flag");
        // (its schedule's file: not patched at all, every talk entry still the game's)
        let schedule = GameSchedule::named("Npc_Villager").file;
        assert!(
            !out.iter().any(|o| matches!(&o.file, OutputFile::Bytes(b)
                if String::from_utf8_lossy(b).contains(&format!("\"target\": \"{schedule}\"")))),
            "no patch of its schedule: {:?}",
            out.iter().map(|o| &o.path).collect::<Vec<_>>()
        );
        // (its talk's flow: one patch, applied with nothing left out)
        let patches = flow_patches(&out, TALK_FLOW);
        assert_eq!(patches.len(), 1, "one patch of its talk's flow");
        let text = String::from_utf8_lossy(patches[0]).into_owned();
        assert!(text.contains("Npc_Other_D_T"), "the other talk through the same flow and entry is named: {text}");
        let patch = crate::patch::Patch::parse(patches[0]).expect("a flow patch");
        let made =
            crate::evfl::apply(&flow, &[crate::patch::PatchUse { patch: &patch, layer: 1 }], &|_| "a/b".to_owned());
        assert!(made.failures.is_empty(), "{:?}", made.failures);
        let (before, first) = crate::evfl::tests::events(&flow);
        let (after, now) = crate::evfl::tests::events(&made.flow.expect("the flow patched"));
        // (every event of the game's as it was; the talk starts at a check of the flag whose clear side is the game's
        // first event, and whose set side calls the mod's talk, then ends)
        for (b, a) in before.iter().zip(&after) {
            assert_eq!(format!("{b:?}"), format!("{a:?}"), "the game's events as they were");
        }
        let check = &after[usize::from(now)];
        assert_ne!(now, first, "the talk starts at the check");
        assert_eq!(check.kind, 1, "a switch: {check:?}");
        assert_eq!(check.cases.get(&1), Some(&first), "clear: the game's own talk, where it started");
        let call = &after[usize::from(*check.cases.get(&0).expect("set: the mod's talk"))];
        assert_eq!(call.kind, 4, "a subflow: {call:?}");
        assert_eq!(call.call, (OUR_FLOW.to_owned(), "Talk".to_owned()), "the mod's flow at its row's entry point");
        assert_eq!(call.next, 0xffff, "the talk ends after it (no next event)");
        // (the events' loads: the mod's flow and what it loads added to each talk that goes through that entry point;
        // the game's own loads kept)
        let loads = rows_patches(&out, EVENT_INFO);
        assert_eq!(loads.len(), 1, "one patch of the events' loads");
        let mut info = flag_talker_info();
        applied(&mut info, loads[0]);
        let list = |id: &str| -> Vec<String> {
            let rows = info.root.as_ref().and_then(Node::as_array).unwrap();
            let row = rows.iter().find(|r| r.get("__RowId").and_then(Node::text) == Some(id)).unwrap();
            let list = row.get("SubFlowList").and_then(Node::as_array).unwrap();
            list.iter().map(|n| n.text().unwrap().to_owned()).collect()
        };
        assert_eq!(list("Npc_Villager_D_T"), ["Dm_SY_GetInEvent", "InitTalk", OUR_FLOW, "NpcCommon"]);
        assert_eq!(list("Npc_Other_D_T"), ["Dm_SY_GetInEvent", "InitTalk", OUR_FLOW]);
        assert!(list("Npc_Villager_D_N").is_empty(), "its near event goes through another entry point");
    }

    #[test]
    fn a_talk_without_a_flag_is_still_the_talk_entry_of_its_schedule_and_no_flow_is_patched() {
        let game = flag_talker(Some(crate::evfl::tests::talk_flow()));
        let g = Game { files: Some(&game), event_setting: Some(EVENT_SETTING), ..Game::default() };
        let out = talk_under(None).outputs(&g).unwrap();
        let talk = String::from_utf8_lossy(output(&out, "patches/talk-0.json")).into_owned();
        assert!(talk.contains(&format!("/EventName\", \"value\": \"{OUR_TALK}\"")), "{talk}");
        assert!(flow_patches(&out, TALK_FLOW).is_empty(), "the game's flow untouched");
        assert!(rows_patches(&out, EVENT_INFO).is_empty(), "nor what its events load");
    }

    #[test]
    fn a_talk_under_a_flag_keeps_the_games_talk_copied_to_a_day_of_the_mods() {
        // (the game's talk still answers while the flag is clear: a day of the mod's longer than its game day gets
        // it copied, as with no talk of the mod's; the flag's check goes before the copied talk's start)
        let flow = crate::evfl::tests::talk_flow();
        let game = flag_talker(Some(flow.clone()));
        let g = Game { files: Some(&game), event_setting: Some(EVENT_SETTING), ..Game::default() };
        let mut c = longer_day(true);
        c.declare("flag", br#"{"id": "Ours", "kind": "bool"}"#).unwrap();
        c.declare("changeActor", br#"{"actor": "Npc_Villager", "talk": "Npc_Other_D_T", "when": ":Ours"}"#).unwrap();
        let out = c.outputs(&g).expect("kept: copied");
        let day = String::from_utf8_lossy(output(&out, "patches/schedule-0.json")).into_owned();
        assert!(!day.contains("may not answer"), "{day}");
        let mut names: Vec<&str> = out
            .iter()
            .filter(|o| {
                String::from_utf8_lossy(output(&out, &o.path)).contains(&format!("\"target\": \"{TALK_FLOW}\""))
            })
            .map(|o| o.path.as_str())
            .collect();
        names.sort_unstable();
        assert_eq!(names.len(), 2, "the copy and the check: {names:?}");
        let parsed: Vec<crate::patch::Patch> =
            names.iter().map(|n| crate::patch::Patch::parse(output(&out, n)).unwrap()).collect();
        let uses: Vec<crate::patch::PatchUse<'_>> =
            parsed.iter().map(|p| crate::patch::PatchUse { patch: p, layer: 1 }).collect();
        let made = crate::evfl::apply(&flow, &uses, &|_| "a/b".to_owned());
        assert!(made.failures.is_empty(), "{:?}", made.failures);
        // (with a talk of the mod's whole, nothing is copied, as before)
        let mut whole = longer_day(true);
        whole.declare("changeActor", br#"{"actor": "Npc_Villager", "talk": "Npc_Other_D_T"}"#).unwrap();
        assert!(flow_patches(&whole.outputs(&g).unwrap(), TALK_FLOW).is_empty());
    }

    #[test]
    fn a_talk_under_a_flag_is_refused_where_it_cannot_be_bound() {
        // (`when` goes with a talk, and names a flag)
        let mut c = Content::new("a/b", "");
        for bad in [
            r#"{"actor": "Npc_Villager", "when": ":Ours"}"#,
            r#"{"actor": "Npc_Villager", "talk": "Mb_Talk_Smith", "when": 3}"#,
            r#"{"actor": "Npc_Villager", "talk": "Mb_Talk_Smith", "when": ""}"#,
            r#"{"actor": "Npc_Villager", "talk": "Mb_Talk_Smith", "when": ":no-id"}"#,
        ] {
            assert!(c.declare("changeActor", bad.as_bytes()).is_err(), "{bad}");
        }
        // (a flag of the mod's own that it does not declare, or that is not a bool)
        let game = flag_talker(Some(crate::evfl::tests::talk_flow()));
        let g = Game { files: Some(&game), event_setting: Some(EVENT_SETTING), ..Game::default() };
        let e = talk_under(Some(":Nope")).outputs(&g).unwrap_err();
        assert_eq!(e.code(), "plan.talk");
        assert!(e.to_string().contains(":Nope"), "{e}");
        let mut c = talk_under(Some(":Count"));
        c.declare("flag", br#"{"id": "Count", "kind": "int"}"#).unwrap();
        assert_eq!(c.outputs(&g).unwrap_err().code(), "plan.talk");
        // (a game flag by its name, and another mod's flag: taken as written, the flow checking it)
        assert!(talk_under(Some("Story_IsAfter")).outputs(&g).is_ok());
        assert!(talk_under(Some("other/mod:Flag")).outputs(&g).is_ok());
        // (its talk's flow the game does not have, or without the entry point its row names: nothing to check before)
        let none = flag_talker(None);
        let g = Game { files: Some(&none), event_setting: Some(EVENT_SETTING), ..Game::default() };
        let e = talk_under(Some(":Ours")).outputs(&g).unwrap_err();
        assert_eq!(e.code(), "plan.talk");
        assert!(e.to_string().contains(TALK_FLOW), "{e}");
        let elsewhere = flag_talker(Some(crate::evfl::tests::made_up_flow()));
        let g = Game { files: Some(&elsewhere), event_setting: Some(EVENT_SETTING), ..Game::default() };
        assert!(talk_under(Some(":Ours")).outputs(&g).is_ok(), "the made-up flow's entry point is Talk too");
    }

    #[test]
    fn a_talk_under_a_flag_in_the_fake_game_checks_before_the_flow_of_the_actors_name() {
        // (no game files to read: the actor's talk taken for its own flow's entry point Talk, as its schedule is taken
        // for a file of its name; the mod's flow its row's, as the mod's patch names it)
        let stand_in = NoFilesVillage(village());
        let out = talk_under(Some(":Ours")).outputs(&Game { files: Some(&stand_in), ..Game::default() }).unwrap();
        let patches = flow_patches(&out, TALK_FLOW);
        assert_eq!(patches.len(), 1);
        let text = String::from_utf8_lossy(patches[0]).into_owned();
        assert!(
            text.contains("\"before\": \"@Talk\"") && text.contains(&format!("\"flowchart\": \"{OUR_FLOW}\"")),
            "{text}"
        );
        assert!(text.contains("\"flag\": \":Ours\""), "{text}");
        assert!(!out.iter().any(|o| o.path == "patches/talk-0.json"), "no patch of its schedule");
    }

    #[test]
    fn a_place_of_the_mods_drops_the_game_links_of_its_number() {
        // (the villager's placement links its game anchors AnchorAction1 (twice: 0x11 and 0x12) and AnchorAction2
        // (0x20), and a door (0x30). Its game day, where it talks, goes to Action1 then Action3: the mod's two places
        // take 1 and 3. Number 1 is the mod's alone, 3 is added, the game's 2 and the door stay)
        let at = |x: f32| Node::Array(vec![Node::Float(x), Node::Float(0.0), Node::Float(2.0)]);
        let placed = |h: u64, kind: &str, x: f32| {
            dict(vec![("Gyaml", Node::string(kind)), ("Hash", Node::UInt64(h)), ("Translate", at(x))])
        };
        let reference = |to: u64| {
            dict(vec![
                ("Dst", Node::UInt64(to)),
                ("Gyaml", Node::string("Reference")),
                ("Name", Node::string("Reference")),
                ("Src", Node::UInt64(0x00a1_b2c3_d4e5_f607)),
            ])
        };
        let map = || {
            let mut villager = placed(0x00a1_b2c3_d4e5_f607, "Npc_Villager", 1.0);
            if let Some(d) = villager.as_dict_mut() {
                d.insert("Links", Node::Array([0x11, 0x20, 0x30, 0x12].map(reference).to_vec()));
                d.insert("MoveRadius", Node::Float(1.0));
            }
            byml(dict(vec![(
                "Actors",
                Node::Array(vec![
                    villager,
                    placed(0x11, "AnchorAction1", 3.0),
                    placed(0x12, "AnchorAction1", 4.0),
                    placed(0x20, "AnchorAction2", 5.0),
                    placed(0x30, "Obj_Door", 6.0),
                ]),
            )]))
        };
        let action = |name: &str| GameAction { kind: crate::patch::flag_hash(name.as_bytes()), setting: Vec::new() };
        let schedule = GameSchedule {
            game_actions: vec![vec![action("Action1"), action("Action3")]],
            ..GameSchedule::named("Npc_Villager")
        };
        let game = Village { map: map().write().unwrap(), schedule, ..village() };
        let mut c = Content::new("a/b", "");
        let def = br#"{"actor": "Npc_Villager", "placement": "00a1b2c3d4e5f607", "map": "Village", "age": "adult",
            "actions": [{"at": "6:00", "go": [4, 0, 2]}, {"at": "18:00", "go": [8, 0, 2]}]}"#;
        c.declare("schedule", def).unwrap();
        let out = c.outputs(&Game { files: Some(&game), ..Game::default() }).unwrap();
        let mut produced = map();
        applied(&mut produced, output(&out, "patches/anchors-0.json"));
        applied(&mut produced, output(&out, "patches/walk-0.json"));
        let root = produced.root.as_ref().unwrap();
        let villager = &root.get("Actors").and_then(Node::as_array).unwrap()[0];
        let links: Vec<u64> = villager
            .get("Links")
            .and_then(Node::as_array)
            .unwrap()
            .iter()
            .filter_map(|l| match l.get("Dst") {
                Some(&Node::UInt64(h)) => Some(h),
                _ => None,
            })
            .collect();
        let ours = |n: usize| anchor_hash("a/b", VILLAGE_MAP, 0x00a1_b2c3_d4e5_f607, n);
        assert_eq!(links, [ours(1), 0x20, 0x30, ours(3)], "the game's links of number 1 are both gone");
        // (the fake game, no file to read: the places are numbered 1, 2 and linked as before)
        let stand_in = NoFilesVillage(village());
        let out = c.outputs(&Game { files: Some(&stand_in), ..Game::default() }).unwrap();
        let walk = String::from_utf8_lossy(output(&out, "patches/walk-0.json")).into_owned();
        for n in [1, 2] {
            assert!(walk.contains(&format!("\"link\": \"0x{:016x}\"", ours(n))), "{walk}");
        }
        assert!(!walk.contains(&format!("0x{:016x}", ours(3))), "{walk}");
    }

    /// A stand-in with no game files, the fake game's: the placement taken as given, the village's schedule.
    struct NoFilesVillage(Village);
    impl GameFiles for NoFilesVillage {
        fn model_of(&self, name: &str) -> Result<GameModel, String> {
            self.0.model_of(name)
        }
        fn file(&self, _path: &str) -> Option<Vec<u8>> {
            None
        }
        fn reads_files(&self) -> bool {
            false
        }
        fn schedule_of(&self, actor: &str) -> Result<GameSchedule, String> {
            self.0.schedule_of(actor)
        }
        fn runs(&self, actor: &str) -> Result<bool, String> {
            self.0.runs(actor)
        }
    }

    /// The storied villager with no walk in its game day (its default's `Wander1` taken out).
    fn storied_schedule_without_walk() -> GameSchedule {
        let mut doc = storied_schedule("");
        let noon = crate::patch::Patch::parse(
            br#"{"target": "x", "ops": [{"op": "remove", "path": "DefaultSchedule/ActionSchedule/1"}]}"#,
        )
        .unwrap();
        assert!(
            crate::patch::apply(&mut doc, &[crate::patch::PatchUse { patch: &noon, layer: 1 }]).failures.is_empty()
        );
        GameSchedule::read(GameSchedule::named("Npc_Villager").file, doc.root.as_ref())
    }

    #[test]
    fn keep_talk_on_any_patrol_of_an_actor_is_checked() {
        // (two placements of the villager, each patrolling; its game day has no walk, so its own talk may not answer
        // on either. The schedule is one for both, read once: `keepTalk` on the second is still a refusal)
        let at = Node::Array(vec![Node::Float(1.0), Node::Float(0.0), Node::Float(2.0)]);
        let placed = |hash: u64| {
            dict(vec![("Gyaml", Node::string("Npc_Villager")), ("Hash", Node::UInt64(hash)), ("Translate", at.clone())])
        };
        let map = byml(dict(vec![(
            "Actors",
            Node::Array(vec![placed(0x00a1_b2c3_d4e5_f607), placed(0x00a1_b2c3_d4e5_f608)]),
        )]));
        let game = Village { map: map.write().unwrap(), schedule: storied_schedule_without_walk(), ..village() };
        let two = |keep_first: bool, keep_second: bool| {
            let mut c = patrol_content(
                "Npc_Villager",
                "00a1b2c3d4e5f607",
                if keep_first { r#", "keepTalk": true"# } else { "" },
            );
            let rail = c.decls.iter().find(|e| e.kind == Kind::Path).unwrap().name.clone();
            let keep = if keep_second { r#", "keepTalk": true"# } else { "" };
            let def =
                format!(r#"{{"path": "{rail}", "actor": "Npc_Villager", "placement": "00a1b2c3d4e5f608"{keep}}}"#);
            c.declare("patrol", def.as_bytes()).unwrap();
            c.outputs(&Game { files: Some(&game), ..Game::default() })
        };
        assert!(two(false, false).is_ok(), "not asked: made");
        let e = two(true, false).unwrap_err();
        assert!(e.to_string().contains("its walk"), "{e}");
        let e = two(false, true).expect_err("the second patrol's keepTalk is a refusal too");
        assert_eq!(e.code(), "plan.patrol");
        assert!(e.to_string().contains("its walk") && e.to_string().contains("0x00a1b2c3d4e5f608"), "{e}");
    }

    #[test]
    fn a_mods_own_actor_patrols_by_a_schedule_of_its_pack() {
        let mut c = Content::new("a/b", "");
        let rail = c
            .declare("path", br#"{"id": "Loop", "map": "Village", "age": "adult", "points": [[0, 0, 0], [8, 0, 0]]}"#)
            .unwrap();
        let actor = c.declare("actor", br#"{"id": "Guard", "from": "Npc_Villager"}"#).unwrap();
        let placed = c
            .declare(
                "place",
                format!(
                    r#"{{"id": "Post", "map": "Village", "age": "adult", "layer": "static", "actor": "{actor}",
                        "position": [2, 0, 0]}}"#
                )
                .as_bytes(),
            )
            .unwrap();
        let def = format!(r#"{{"path": "{rail}", "actor": "{actor}", "placement": "{placed}", "gait": "run"}}"#);
        c.declare("patrol", def.as_bytes()).unwrap();
        let game = village();
        let out = c.outputs(&Game { files: Some(&game), ..Game::default() }).unwrap();
        assert!(!out.iter().any(|o| o.path.starts_with("patches/schedule")), "the game's actor's schedule is left");
        let change = format!(r#"{{"file": "{VILLAGE_MAP}", "placement": "{placed}", "actor": "Npc_Other"}}"#);
        c.declare("change", change.as_bytes()).unwrap();
        let e = c.outputs(&Game { files: Some(&game), ..Game::default() }).unwrap_err();
        assert!(e.to_string().contains(&format!("the placement is Npc_Other, not {actor}")), "{e}");
        let spec = String::from_utf8_lossy(output(&out, &format!("packs/{actor}.txt"))).into_owned();
        assert_eq!(
            spec,
            format!(
                "longshot content pack 1\nname {actor}\nfrom Npc_Villager\ncomponent AIScheduleRef \
                 packs/{actor}/AIScheduleRef.json\n"
            )
        );
        // (the copied actor's schedule file, changed by the pack builder as a component of the new actor's)
        let mut schedule = village_schedule();
        let patch = output(&out, &format!("packs/{actor}/AIScheduleRef.json"));
        assert!(String::from_utf8_lossy(patch).starts_with("{\"target\": \"component\""));
        applied(&mut schedule, patch);
        let root = schedule.root.unwrap();
        let actions = root.get("DefaultSchedule").unwrap().get("ActionSchedule").unwrap().as_array().unwrap();
        assert_eq!(actions[0].get("ActionType"), Some(&Node::UInt(1_644_798_398)));
        assert_eq!(actions[0].get("Setting").unwrap().get("MovingAS"), Some(&Node::string("Run")));
        // the mod's placement, then its rail's reference: the walk's patch applies after the placement's
        let mut order = ["patches/walk-0.json", "patches/place-0.json"];
        order.sort_unstable();
        assert_eq!(order.last(), Some(&"patches/walk-0.json"));
        let mut map = village_map();
        applied(&mut map, output(&out, "patches/place-0.json"));
        applied(&mut map, output(&out, "patches/rails-0.json"));
        applied(&mut map, output(&out, "patches/walk-0.json"));
        let root = map.root.unwrap();
        let guard = &root.get("Actors").unwrap().as_array().unwrap()[1];
        assert_eq!(guard.get("Gyaml"), Some(&Node::string(&actor)));
        assert_eq!(guard.get("Rails").unwrap().len(), 1);
        assert_eq!(guard.get("MoveRadius"), Some(&Node::Float(6.0)));
    }

    #[test]
    fn a_schedules_actions_start_from_the_games_own_of_their_kind() {
        let mut c = Content::new("a/b", "");
        let rail = c
            .declare("path", br#"{"id": "Loop", "map": "Village", "age": "adult", "points": [[0, 0, 0], [8, 0, 0]]}"#)
            .unwrap();
        let def = format!(
            r#"{{"actor": "Npc_Villager", "placement": "00a1b2c3d4e5f607", "map": "Village", "age": "adult", "actions": [
                {{"at": "6:00", "walk": "{rail}"}},
                {{"at": "12:30", "go": [4, 0, 2], "animation": "Act_Think_Wait"}},
                {{"at": "20:00", "go": [1, 0, 30], "gait": "run"}}]}}"#
        );
        c.declare("schedule", def.as_bytes()).unwrap();
        // (the game's day: a seat at a place first, then a run along its rail; each with its own keys and the
        // character's, its emotion a U32 and a float of its own)
        let action = |kind: &str, setting: Vec<(&str, Node)>| {
            dict(vec![("ActionType", Node::UInt(crate::patch::flag_hash(kind.as_bytes()))), ("Setting", dict(setting))])
        };
        let seat = action(
            "Action1",
            vec![
                ("ArrivalAS", Node::string("Sit")),
                // (an empty key: a uint under it would need a path, so it stays out)
                ("", Node::UInt(4)),
                ("Emotion", Node::UInt(7)),
                ("GatheringStateType", Node::UInt(3)),
                ("IsAlignmentWaitPosition", Node::Bool(true)),
                ("PostureTypeWhenWait", Node::UInt(9)),
                ("RainyArrivalAS", Node::string("Shelter")),
                ("WaitArrivalAS", Node::string("Sit_Wait")),
            ],
        );
        let mut run = action(
            "Wander1",
            vec![
                ("Emotion", Node::UInt(5)),
                ("FloatMax", Node::Float(f32::MAX)),
                ("FloatMin", Node::Float(f32::MIN)),
                ("IntervalNearBalloonRegularly", Node::Float(2.5)),
                ("MovingAS", Node::string("Run")),
                ("Nested", dict(vec![])),
                ("Nothing", Node::Null),
                ("NotText", Node::String(vec![b'A', 0xFF])),
                // (an empty key: a null under it is written in the list, which needs no path)
                ("", Node::Null),
            ],
        );
        // (a key that is not UTF-8: no patch can name it)
        if let Some(Node::Dict(s)) = run.as_dict_mut().and_then(|d| d.get_mut("Setting")) {
            s.insert(vec![b'K', 0xFE], Node::Bool(true));
        }
        let file = byml(dict(vec![
            ("ConditionalSchedule", Node::Array(vec![dict(vec![("ConditionFlag", Node::string("Story_IsAfter"))])])),
            ("DefaultSchedule", dict(vec![("ActionSchedule", Node::Array(vec![seat, run]))])),
        ]));
        let mut game = village();
        game.schedule = GameSchedule::read(game.schedule.file.clone(), file.root.as_ref());
        assert_eq!((game.schedule.conditional.as_slice(), game.schedule.actions), (&[false][..], true));
        assert_eq!(game.schedule.game_actions.len(), 2, "the default's and the story's one");
        let out = c.outputs(&Game { files: Some(&game), ..Game::default() }).unwrap();
        let mut schedule = file.clone();
        applied(&mut schedule, output(&out, "patches/schedule-0.json"));
        let root = schedule.root.unwrap();
        let actions = root.get("DefaultSchedule").unwrap().get("ActionSchedule").unwrap().as_array().unwrap();
        let setting = |i: usize| actions[i].get("Setting").unwrap();
        // (the walk: from the game's walk, though its first action is a seat; its run left out)
        let walk = setting(0);
        assert_eq!(walk.get("Emotion"), Some(&Node::UInt(5)));
        assert_eq!(walk.get("IntervalNearBalloonRegularly"), Some(&Node::Float(2.5)));
        assert_eq!(walk.get("MovingAS"), None);
        assert_eq!(walk.get("Nested"), None, "only values, no containers");
        // (the float's ends read back as the same floats; a null kept a null; what is not UTF-8 left out)
        assert_eq!(walk.get("FloatMax"), Some(&Node::Float(f32::MAX)));
        assert_eq!(walk.get("FloatMin"), Some(&Node::Float(f32::MIN)));
        assert_eq!(walk.get("Nothing"), Some(&Node::Null));
        assert_eq!(walk.get("NotText"), None);
        assert_eq!(walk.get([b'K', 0xFE]), None);
        assert_eq!(walk.get(""), Some(&Node::Null), "a null under an empty key, in the list");
        assert_eq!(walk.get("WaitMovePostTalkTime"), Some(&Node::Int(0)), "the walk's own when the game's has none");
        // (the places: from the game's place, its arrival, gathering and rain left out, the schedule's own over it)
        let there = setting(1);
        assert_eq!(there.get("ArrivalAS"), Some(&Node::string("Act_Think_Wait")));
        assert_eq!(there.get("Emotion"), Some(&Node::UInt(7)));
        assert_eq!(there.get("PostureTypeWhenWait"), Some(&Node::UInt(9)), "the posture of the game's place");
        assert_eq!(there.get(""), None, "a uint under an empty key has no path");
        for key in ["GatheringStateType", "IsAlignmentWaitPosition", "RainyArrivalAS", "WaitArrivalAS"] {
            assert_eq!(there.get(key), None, "{key}");
        }
        let far = setting(2);
        assert_eq!(far.get("ArrivalAS"), None, "the game place's arrival is not this place's");
        assert_eq!(far.get("MovingAS"), Some(&Node::string("Run")));
        assert_eq!(far.get("Emotion"), Some(&Node::UInt(7)));
        // (the story's schedule had no actions: nothing of the game's to start from)
        let story = &root.get("ConditionalSchedule").unwrap().as_array().unwrap()[0];
        let story = story.get("ActionSchedule").unwrap().as_array().unwrap();
        assert_eq!(story[0].get("Setting").unwrap().get("Emotion"), None);
        assert_eq!(story[0].get("Setting").unwrap().get("WaitMovePostTalkTime"), Some(&Node::Int(0)));
        // (a walk of a schedule with no walk of the game's, only its seat: the seat's own keys, no posture)
        let mut c = Content::new("a/b", "");
        let rail = c
            .declare("path", br#"{"id": "Loop", "map": "Village", "age": "adult", "points": [[0, 0, 0], [8, 0, 0]]}"#)
            .unwrap();
        let def = format!(r#"{{"path": "{rail}", "actor": "Npc_Villager", "placement": "00a1b2c3d4e5f607"}}"#);
        c.declare("patrol", def.as_bytes()).unwrap();
        game.schedule.game_actions[0].retain(|a| a.kind == crate::patch::flag_hash(b"Action1"));
        let out = c.outputs(&Game { files: Some(&game), ..Game::default() }).unwrap();
        let mut schedule = file;
        applied(&mut schedule, output(&out, "patches/schedule-0.json"));
        let root = schedule.root.unwrap();
        let walk = root.get("DefaultSchedule").unwrap().get("ActionSchedule").unwrap().as_array().unwrap()[0]
            .get("Setting")
            .unwrap()
            .clone();
        assert_eq!(walk.get("Emotion"), Some(&Node::UInt(7)));
        assert_eq!(walk.get("PostureTypeWhenWait"), None, "a seat's posture is not a walk's");
        assert_eq!(walk.get("ArrivalAS"), None);
    }

    #[test]
    fn a_schedule_too_big_for_one_patch_is_refused() {
        // (the game's schedule: one default schedule, its walk with these settings)
        let game_with = |setting: Vec<(String, Node)>| {
            let walk = GameAction { kind: crate::patch::flag_hash(SCHEDULE_WANDER.as_bytes()), setting };
            let mut game = village();
            game.schedule = GameSchedule { game_actions: vec![vec![walk]], ..GameSchedule::named("Npc_Villager") };
            game
        };
        let made = |game: &Village| {
            patrol_content("Npc_Villager", "00a1b2c3d4e5f607", "")
                .outputs(&Game { files: Some(game), ..Game::default() })
        };
        let refused = |game: &Village, why: &str| {
            let e = made(game).unwrap_err();
            assert_eq!(e.code(), "plan.patrol");
            assert!(e.to_string().contains("too many states and settings for one patch"), "{e}");
            assert!(e.to_string().contains(why), "{e}");
        };
        // (the patch it writes, read back by the patch reader: it takes it)
        let taken = |game: &Village| {
            let out = made(game).unwrap();
            let text = output(&out, "patches/schedule-0.json").to_vec();
            let p = crate::patch::Patch::parse(&text).unwrap_or_else(|e| panic!("{e}"));
            (text.len(), p)
        };

        // the ops: one uint a setting is one op, beside the list's and the two names' (3); about 103 bytes each, so
        // 10,000 ops are under the bytes
        let uints = |n: u32| (0..n).map(|k| (format!("K{k}"), Node::UInt(1))).collect::<Vec<_>>();
        let (bytes, p) = taken(&game_with(uints(9997)));
        assert_eq!(p.ops.len(), crate::patch::OPS);
        assert!(bytes < crate::patch::MAX, "{bytes}");
        refused(&game_with(uints(9998)), "10001 ops");

        // the bytes: a string is written in the list, no op of its own; the file one byte under the reader's limit
        // is taken, at its limit refused
        let text = |n: usize| vec![("Long".to_owned(), Node::String(vec![b'a'; n]))];
        let (base, _) = taken(&game_with(text(0)));
        let fits = crate::patch::MAX - 1 - base;
        let (bytes, _) = taken(&game_with(text(fits)));
        assert_eq!(bytes, crate::patch::MAX - 1);
        refused(&game_with(text(fits + 1)), &format!("{} bytes", crate::patch::MAX));
    }

    #[test]
    fn a_slot_without_a_table_makes_nothing() {
        let mut c = Content::new("a/b", "");
        c.declare("item", br#"{"id": "I", "from": "Item_A", "slot": {"with": "Item_B"}}"#).unwrap();
        let e = c.outputs(&Game::default()).unwrap_err();
        assert_eq!(e.code(), "plan.no_pouch_table");
        assert!(e.to_string().contains("UI/Pouch/PouchTable"), "{e}");
    }

    #[test]
    fn independent_slots_leave_the_donors_button_and_upgrades_in_place() {
        use crate::byml::Dict;
        struct Pouch(Vec<u8>);
        impl GameFiles for Pouch {
            fn model_of(&self, _: &str) -> Result<GameModel, String> {
                unreachable!()
            }
            fn file(&self, _: &str) -> Option<Vec<u8>> {
                Some(self.0.clone())
            }
            fn schedule_of(&self, _: &str) -> Result<GameSchedule, String> {
                unreachable!()
            }
            fn runs(&self, _: &str) -> Result<bool, String> {
                unreachable!()
            }
        }
        let mut alt = Dict::new();
        alt.insert("ActorShort", Node::String(b"Item_Tool".to_vec()));
        alt.insert("PouchActorShort", Node::String(b"Pouch_Tool".to_vec()));
        let mut row = Dict::new();
        row.insert("BtnName", Node::String(b"Pa_Original".to_vec()));
        row.insert("Actor", Node::Array(vec![Node::Dict(alt)]));
        let mut table = Dict::new();
        table.insert("ItemArray", Node::Array(vec![Node::Dict(row)]));
        let rom = Pouch(Document { big_endian: false, version: 7, root: Some(Node::Dict(table)) }.write().unwrap());
        let mut c = Content::new("test/tools", "");
        let actor = c.declare("item", br#"{"id":"Tool","from":"Item_Tool","slot":{"id":"Primary"}}"#).unwrap();
        assert!(c.declare("item", br#"{"id":"Other","from":"Item_Tool","slot":{"id":"Primary"}}"#).is_err());
        assert!(
            c.declare("item", br#"{"id":"Other","from":"Item_Tool","slot":{"with":"Item_Tool","id":"X"}}"#).is_err()
        );
        c.declare("item", br#"{"id":"Upgrade","from":"Item_Tool","slot":{"with":"Item_Tool"}}"#).unwrap();
        let game = Game { files: Some(&rom), pouch_table: Some("table"), ..Game::default() };
        let patch = c.pouch_patch(&game).unwrap().unwrap();
        let json = crate::json::parse(&patch.0).unwrap();
        let ops = json.get("ops").unwrap().as_array().unwrap();
        assert_eq!(ops.len(), 2);
        assert_eq!(str_field(&ops[0], "path"), Some("ItemArray/-"));
        let row = ops[0].get("value").unwrap();
        assert_eq!(str_field(row, "BtnName").unwrap(), format!("Pa_{}_Primary", c.word));
        let alt = &row.get("Actor").unwrap().as_array().unwrap()[0];
        assert_eq!(str_field(alt, "ActorShort"), Some(actor.as_str()));
        assert_eq!(str_field(alt, "PouchActorShort"), Some("Pouch_Tool"));
        assert_eq!(str_field(&ops[1], "path"), Some("ItemArray/0/Actor/-"));
    }
}

/// Three numbers of a declaration (`[x, y, z]`, checked already).
fn floats(v: Option<&Json>) -> [f64; 3] {
    let mut out = [0.0; 3];
    for (o, n) in out.iter_mut().zip(v.and_then(Json::as_array).unwrap_or_default()) {
        *o = n.as_f64().unwrap_or(0.0);
    }
    out
}

/// A BYML document of the game's form (version 7, little-endian) as an output's bytes.
fn byml(root: Node) -> Buf {
    Buf(Document { big_endian: false, version: 7, root: Some(root) }.write().unwrap_or_default())
}

/// A map's placement as the game's map files hold one: its hash (its `Phive` placement id too), its actor, its name,
/// where (`SRTHash` the hash's low half: the game reads it as a change stamp of the transform).
/// A start's doorway: the game's entrance actor named as the start (`FieldAndDungeonEntranceEventRequestActor`, what
/// its arrival event looks for), its way back out leading to `map`'s same start, linked to its two anchors.
fn doorway(hash: u64, start: &str, map: &str, at: [f64; 3], rotate: [f64; 3], anchors: [u64; 2]) -> Node {
    let Node::Dict(mut d) =
        placement(hash, "FieldAndDungeonEntranceEventRequestActor", Some(start), at, Some(rotate), None)
    else {
        unreachable!("a placement is a dictionary")
    };
    let text = |s: &str| Node::String(s.as_bytes().to_vec());
    let mut dynamic = Dict::new();
    dynamic.insert("FirstEventName", text("Dm_SY_BancChangeGo"));
    dynamic.insert("NextBancParamNameAdult", text(map));
    dynamic.insert("NextBancParamNameChild", text(map));
    dynamic.insert("NextEventName", text("Dm_SY_BancChangeArrive"));
    dynamic.insert("NextStartPosName", text(start));
    d.insert("Dynamic", Node::Dict(dynamic));
    let links = anchors
        .iter()
        .map(|&dst| {
            let mut l = Dict::new();
            l.insert("Dst", Node::UInt64(dst));
            l.insert("Gyaml", text("Reference"));
            l.insert("Name", text("Reference"));
            l.insert("Src", Node::UInt64(hash));
            Node::Dict(l)
        })
        .collect();
    d.insert("Links", Node::Array(links));
    Node::Dict(d)
}

fn placement(
    hash: u64,
    actor: &str,
    name: Option<&str>,
    at: [f64; 3],
    rotate: Option<[f64; 3]>,
    scale: Option<[f64; 3]>,
) -> Node {
    let vec = |v: [f64; 3]| Node::Array(v.iter().map(|&x| Node::Float(x as f32)).collect());
    let mut d = Dict::new();
    d.insert("Gyaml", Node::String(actor.as_bytes().to_vec()));
    d.insert("Hash", Node::UInt64(hash));
    if let Some(n) = name {
        d.insert("Name", Node::String(n.as_bytes().to_vec()));
    }
    let mut id = Dict::new();
    id.insert("ID", Node::UInt64(hash));
    let mut phive = Dict::new();
    phive.insert("Placement", Node::Dict(id));
    d.insert("Phive", Node::Dict(phive));
    if let Some(r) = rotate {
        d.insert("Rotate", vec(r));
    }
    d.insert("SRTHash", Node::UInt(hash as u32));
    if let Some(s) = scale {
        d.insert("Scale", vec(s));
    }
    d.insert("Translate", vec(at));
    Node::Dict(d)
}

/// A map's placement file: its actors, its rails and AI groups (none: no key, as a map without them), and the scene it
/// is of.
fn banc_file_of(actors: Vec<Node>, rails: Vec<Node>, groups: Vec<Node>, main: &str) -> Buf {
    let mut d = Dict::new();
    d.insert("Actors", Node::Array(actors));
    if !groups.is_empty() {
        d.insert("AiGroups", Node::Array(groups));
    }
    d.insert("FilePath", Node::String(main.as_bytes().to_vec()));
    if !rails.is_empty() {
        d.insert("Rails", Node::Array(rails));
    }
    byml(Node::Dict(d))
}

/// A map's AI groups, as the game's maps write their `AiGroups`: each its `Logic` module and its `References`, an
/// actor's by its `Id` (the name the module knows it by), its `Path` and its placement's hash; a group it holds by
/// `Id` `AiGroup`, that group's `Logic`, an `InstanceName` and its hash. A held group is its holder's only, not one of
/// the file's.
fn map_groups(map: &Json, actor: impl Fn(usize) -> u64, group: impl Fn(usize) -> u64) -> Vec<Node> {
    let groups = map.get("groups").and_then(Json::as_array).unwrap_or_default();
    let logic = |k: usize| str_field(&groups[k], "logic").unwrap_or_default();
    let mut held = vec![false; groups.len()];
    let mut out = Vec::new();
    for (k, g) in groups.iter().enumerate() {
        let refs = g
            .get("refs")
            .and_then(Json::as_array)
            .unwrap_or_default()
            .iter()
            .filter_map(|r| {
                let id = str_field(r, "id")?;
                let mut d = Dict::new();
                d.insert("Id", Node::string(id));
                if let Some(c) = r.get("group").and_then(Json::as_f64).map(|c| c as usize).filter(|c| *c < groups.len())
                {
                    held[c] = true;
                    let module = logic(c).rsplit('/').next().unwrap_or_default().split('.').next().unwrap_or_default();
                    d.insert("InstanceName", Node::String(format!("{module}_{:04x}", group(c) & 0xffff).into_bytes()));
                    d.insert("Logic", Node::string(logic(c)));
                    d.insert("Path", Node::string(str_field(r, "path").unwrap_or(id)));
                    d.insert("Reference", Node::UInt64(group(c)));
                } else {
                    let to = r.get("to").and_then(Json::as_f64)? as usize;
                    d.insert("Path", Node::string(str_field(r, "path").unwrap_or(id)));
                    d.insert("Reference", Node::UInt64(actor(to)));
                }
                Some(Node::Dict(d))
            })
            .collect();
        let mut d = Dict::new();
        d.insert("Hash", Node::UInt64(group(k)));
        d.insert("Logic", Node::string(logic(k)));
        d.insert("References", Node::Array(refs));
        out.push((k, Node::Dict(d)));
    }
    out.into_iter().filter(|(k, _)| !held[*k]).map(|(_, g)| g).collect()
}

#[cfg(test)]
mod map_tests {
    use super::*;

    fn file<'a>(out: &'a [Output], path: &str) -> &'a [u8] {
        match &out.iter().find(|o| o.path == path).unwrap_or_else(|| panic!("no {path}")).file {
            OutputFile::Bytes(b) => b,
            OutputFile::Copy { .. } => panic!("{path} is a copy"),
        }
    }

    #[test]
    fn a_map_s_actor_s_params_are_its_placement_s_dynamic_typed_as_written() {
        // (a tree Link rolls into and the skulltula in its crown, as the game places its own: floats written with a
        // point, a whole number an int, bools and strings as they are)
        let mut c = Content::new("me/maps", "");
        let name = c
            .declare(
                "map",
                br#"{"id": "Grove", "base": "SageRoom", "starts": [{"name": "In", "position": [0, 100, 0]}],
                     "actors": [{"actor": "Obj_Tree_A_01", "position": [4, 100, 4], "params": {"Drop__DropTable": "None"}},
                                {"actor": "Enemy_Skulltula_Gold", "position": [4, 107.7, 4],
                                 "params": {"Enemy_Skulltula_Gold_AppearPopOut": true, "Enemy_Skulltula_Gold_AppearJumpSpeed": 2.8,
                                            "Enemy_Skulltula_Gold_AppearWarpRotOffset": 45.0, "Count": 3,
                                            "Height": {"value": 1, "type": "float"}}},
                                {"actor": "Obj_Pot_A_01", "position": [0, 100, 2]}]}"#,
            )
            .unwrap();
        let word = c.word().to_owned();
        let out = c.outputs(&Game::default()).unwrap();
        let dynamic = Document::read(file(&out, &format!("romfs/Banc/{word}/{name}_Dynamic.bcett.byml.zs")))
            .unwrap()
            .root
            .unwrap();
        let actors = dynamic.get("Actors").and_then(Node::as_array).unwrap();
        let of = |g: &str| actors.iter().find(|a| a.get("Gyaml").and_then(Node::text) == Some(g)).unwrap();
        let tree = of("Obj_Tree_A_01").get("Dynamic").unwrap();
        assert_eq!(tree.get("Drop__DropTable").and_then(Node::text), Some("None"));
        let gs = of("Enemy_Skulltula_Gold").get("Dynamic").unwrap();
        assert!(matches!(gs.get("Enemy_Skulltula_Gold_AppearPopOut"), Some(Node::Bool(true))));
        assert!(
            matches!(gs.get("Enemy_Skulltula_Gold_AppearJumpSpeed"), Some(Node::Float(f)) if (*f - 2.8).abs() < 1e-6)
        );
        assert!(
            matches!(gs.get("Enemy_Skulltula_Gold_AppearWarpRotOffset"), Some(Node::Float(f)) if *f == 45.0),
            "45.0 a float, as written"
        );
        assert!(matches!(gs.get("Count"), Some(Node::Int(3))), "a whole number an int");
        assert!(matches!(gs.get("Height"), Some(Node::Float(f)) if *f == 1.0), "a type named: a script's 1.0");
        assert!(of("Obj_Pot_A_01").get("Dynamic").is_none(), "none without params");
        let mut c = Content::new("me/maps", "");
        let bad = br#"{"id": "G", "base": "SageRoom", "starts": [{"name": "In", "position": [0, 100, 0]}],
                       "actors": [{"actor": "Obj_Pot_A_01", "position": [0, 100, 0], "params": [1]}]}"#;
        assert!(c.declare("map", bad).is_err(), "params are an object");
        let mut c = Content::new("me/maps", "");
        let odd = br#"{"id": "G", "base": "SageRoom", "starts": [{"name": "In", "position": [0, 100, 0]}],
                       "actors": [{"actor": "Obj_Pot_A_01", "position": [0, 100, 0], "params": {"A": {"value": 1, "type": "quad"}}}]}"#;
        c.declare("map", odd).unwrap();
        let e = c.outputs(&Game::default()).unwrap_err();
        assert_eq!(e.code(), "plan.params");
        assert!(e.to_string().contains("no type quad"), "{e}");
    }

    #[test]
    fn a_map_s_actor_is_there_only_while_its_presence_flag_says_so() {
        // (as Kakariko's water plane, gone once its event has played: the game's Presence, a flag and its negation; a
        // Gold Skulltula that comes once its tree is struck, by the mod's own flag)
        let mut c = Content::new("me/maps", "");
        let name = c
            .declare(
                "map",
                br#"{"id": "Grove", "base": "SageRoom", "starts": [{"name": "In", "position": [0, 100, 0]}],
                     "actors": [{"actor": "Enemy_Skulltula_Gold", "position": [4, 107.7, 4], "static": true,
                                 "presence": {"flag": ":TreeStruck"}},
                                {"actor": "Obj_Kakariko_WaterPlane_A_09", "position": [0, 96.6, 0],
                                 "presence": {"flag": "HavePlayedEvent.Dm_Kakariko_0050", "not": true}},
                                {"actor": "Obj_Pot_A_01", "position": [0, 100, 2]}]}"#,
            )
            .unwrap();
        let word = c.word().to_owned();
        let out = c.outputs(&Game::default()).unwrap();
        let read = |kind: &str| {
            Document::read(file(&out, &format!("romfs/Banc/{word}/{name}_{kind}.bcett.byml.zs"))).unwrap().root.unwrap()
        };
        let (fixed, placed) = (read("Static"), read("Dynamic"));
        let of = |d: &Node, g: &str| {
            d.get("Actors")
                .and_then(Node::as_array)
                .unwrap()
                .iter()
                .find(|a| a.get("Gyaml").and_then(Node::text) == Some(g))
                .cloned()
                .unwrap()
        };
        let gs = of(&fixed, "Enemy_Skulltula_Gold");
        let p = gs.get("Presence").unwrap();
        assert_eq!(
            p.get("FlagName").and_then(Node::text),
            Some(format!("{word}.TreeStruck").as_str()),
            "the mod's flag"
        );
        assert!(matches!(p.get("IsNegation"), Some(Node::Bool(false))));
        assert!(matches!(p.get("IsCheckLazy"), Some(Node::Bool(false))));
        let water = of(&placed, "Obj_Kakariko_WaterPlane_A_09");
        let p = water.get("Presence").unwrap();
        assert_eq!(
            p.get("FlagName").and_then(Node::text),
            Some("HavePlayedEvent.Dm_Kakariko_0050"),
            "a game flag as it is"
        );
        assert!(matches!(p.get("IsNegation"), Some(Node::Bool(true))));
        assert!(of(&placed, "Obj_Pot_A_01").get("Presence").is_none(), "none without one");
        for bad in [
            r#"{"flag": ""}"#,
            r#"{"flag": "A", "not": 1}"#,
            r#"{"flag": "A", "lazy": true}"#,
            r#"true"#,
            r#"{"flag": "me:"}"#,
        ] {
            let mut c = Content::new("me/maps", "");
            let map = format!(
                r#"{{"id": "G", "base": "SageRoom", "starts": [{{"name": "In", "position": [0, 100, 0]}}],
                    "actors": [{{"actor": "Obj_Pot_A_01", "position": [0, 100, 0], "presence": {bad}}}]}}"#
            );
            assert!(c.declare("map", map.as_bytes()).is_err(), "{bad}");
        }
    }

    #[test]
    fn a_map_s_actors_link_to_each_other_and_have_names_as_the_game_s() {
        // (Kakariko's tree Gold Skulltula: a Reference to the anchor it drops to, named AvoidTarget; Hyrule Field's box:
        // a Reference to the Gold Skulltula inside it)
        let mut c = Content::new("me/maps", "");
        let name = c
            .declare(
                "map",
                br#"{"id": "Grove", "base": "SageRoom", "starts": [{"name": "In", "position": [0, 100, 0]}],
                     "actors": [{"actor": "Enemy_Skulltula_Gold", "position": [4, 107.7, 4], "static": true, "links": [{"to": 1}]},
                                {"actor": "DestinationAnchor", "name": "AvoidTarget", "position": [0, 100, 4], "static": true},
                                {"actor": "Obj_BrokenBox_A_06", "position": [9, 100, 0], "static": true,
                                 "links": [{"to": 3, "type": "Reference"}]},
                                {"actor": "Enemy_Skulltula_Gold", "position": [9, 100, 0], "static": true}]}"#,
            )
            .unwrap();
        let word = c.word().to_owned();
        let out = c.outputs(&Game::default()).unwrap();
        let fixed = Document::read(file(&out, &format!("romfs/Banc/{word}/{name}_Static.bcett.byml.zs")))
            .unwrap()
            .root
            .unwrap();
        let all = fixed.get("Actors").and_then(Node::as_array).unwrap();
        // (the map's own actors, after its arrivals' doors: the four, by their actor and place)
        let at = |g: &str, x: f32| {
            all.iter()
                .find(|a| {
                    a.get("Gyaml").and_then(Node::text) == Some(g)
                        && matches!(a.get("Translate").and_then(Node::as_array).map(|t| &t[0]), Some(Node::Float(v)) if *v == x)
                })
                .unwrap()
        };
        let actors = [
            at("Enemy_Skulltula_Gold", 4.0),
            all.iter().find(|a| a.get("Name").and_then(Node::text) == Some("AvoidTarget")).unwrap(),
            at("Obj_BrokenBox_A_06", 9.0),
            at("Enemy_Skulltula_Gold", 9.0),
        ];
        let hash = |a: &Node| match a.get("Hash") {
            Some(Node::UInt64(h)) => *h,
            _ => panic!("no hash"),
        };
        let link = |a: &Node| {
            let l = &a.get("Links").and_then(Node::as_array).unwrap()[0];
            let n = |k: &str| match l.get(k) {
                Some(Node::UInt64(h)) => *h,
                _ => panic!("no {k}"),
            };
            (
                n("Src"),
                n("Dst"),
                l.get("Gyaml").and_then(Node::text).map(str::to_owned),
                l.get("Name").and_then(Node::text).map(str::to_owned),
            )
        };
        let r = Some("Reference".to_owned());
        assert_eq!(link(actors[0]), (hash(actors[0]), hash(actors[1]), r.clone(), r.clone()));
        assert_eq!(actors[1].get("Gyaml").and_then(Node::text), Some("DestinationAnchor"));
        assert_eq!(link(actors[2]), (hash(actors[2]), hash(actors[3]), r.clone(), r));
        assert!(actors[3].get("Links").is_none(), "none without links");
        let bad = |links: &str| {
            let mut c = Content::new("me/maps", "");
            let d = format!(
                r#"{{"id": "G", "base": "SageRoom", "starts": [{{"name": "In", "position": [0, 100, 0]}}],
                    "actors": [{{"actor": "Obj_Pot_A_01", "position": [0, 100, 0], "links": {links}}},
                               {{"actor": "Obj_Pot_A_01", "position": [0, 100, 1]}}]}}"#
            );
            c.declare("map", d.as_bytes()).is_err()
        };
        assert!(!bad(r#"[{"to": 1}]"#));
        assert!(bad(r#"[{"to": 0}]"#), "not itself");
        assert!(bad(r#"[{"to": 2}]"#), "an actor of the map's");
        assert!(bad(r#"[{"to": 1, "type": "../x"}]"#), "a game name's type");
        assert!(bad(r#"{"to": 1}"#), "a list");
    }

    #[test]
    fn a_map_s_rails_and_ai_groups_are_written_as_the_game_s() {
        // (a grotto's way out, as Death Mountain Trail's: the bean leaf on its rail from the grotto's floor up to the
        // field, the leaf's logic module holding the actors by the names it knows them by, run by a prefab's group)
        let mut c = Content::new("me/maps", "");
        let name = c
            .declare(
                "map",
                br#"{"id": "Hole", "base": "SageRoom", "starts": [{"name": "In", "position": [0, 100, 0]}],
                     "actors": [{"actor": "Obj_Plant_MagicBeanLeaf_A_02", "position": [0, 80, 0], "static": true,
                                 "rail": [[0, 80, 0], [0, 97.5, 0]]},
                                {"actor": "Area", "position": [0, 79.9, 0], "static": true},
                                {"actor": "EventRequestActor", "position": [2, 80, 0], "static": true}],
                     "groups": [{"logic": "Logic/Module/P/P_96c7.logic.module.ain",
                                 "refs": [{"id": "Leaf_be6a", "to": 0, "path": "_5913/Leaf_be6a"},
                                          {"id": "AiGroup", "group": 1, "path": "_5913/AiGroup"}]},
                                {"logic": "Logic/Module/M/M_65e4.logic.module.ain",
                                 "refs": [{"id": "Leaf_be6a", "to": 0}, {"id": "Area_6575", "to": 1},
                                          {"id": "EventRequestActor_63b5", "to": 2}]}]}"#,
            )
            .unwrap();
        let word = c.word().to_owned();
        let out = c.outputs(&Game::default()).unwrap();
        let fixed = Document::read(file(&out, &format!("romfs/Banc/{word}/{name}_Static.bcett.byml.zs")))
            .unwrap()
            .root
            .unwrap();
        let u64_of = |n: Option<&Node>| match n {
            Some(Node::UInt64(h)) => *h,
            other => panic!("not a uint64: {other:?}"),
        };
        let all = fixed.get("Actors").and_then(Node::as_array).unwrap();
        let of = |g: &str| all.iter().find(|a| a.get("Gyaml").and_then(Node::text) == Some(g)).unwrap();
        let (leaf, area, ask) = (of("Obj_Plant_MagicBeanLeaf_A_02"), of("Area"), of("EventRequestActor"));
        // (the rail: the file's, its two points 17.5 m apart; the leaf's Rails names it)
        let rails = fixed.get("Rails").and_then(Node::as_array).unwrap();
        assert_eq!(rails.len(), 1);
        let rail = &rails[0];
        assert_eq!(rail.get("IsClosed"), Some(&Node::Bool(false)));
        let points = rail.get("Points").and_then(Node::as_array).unwrap();
        assert_eq!(points.len(), 2);
        assert_eq!(points[0].get("NextDistance"), Some(&Node::Float(17.5)));
        assert_eq!(points[1].get("PrevDistance"), Some(&Node::Float(17.5)));
        assert!(points[0].get("PrevDistance").is_none() && points[1].get("NextDistance").is_none());
        assert_ne!(u64_of(points[0].get("Hash")), u64_of(points[1].get("Hash")));
        let to = &leaf.get("Rails").and_then(Node::as_array).unwrap()[0];
        assert_eq!(u64_of(to.get("Dst")), u64_of(rail.get("Hash")));
        assert_eq!(to.get("Gyaml").and_then(Node::text), Some("Reference"));
        assert!(area.get("Rails").is_none());
        // (the groups: the prefab's only, the module it holds named in its references)
        let groups = fixed.get("AiGroups").and_then(Node::as_array).unwrap();
        assert_eq!(groups.len(), 1, "a held group is its holder's only");
        let g = &groups[0];
        assert_eq!(g.get("Logic").and_then(Node::text), Some("Logic/Module/P/P_96c7.logic.module.ain"));
        let refs = g.get("References").and_then(Node::as_array).unwrap();
        assert_eq!(refs[0].get("Id").and_then(Node::text), Some("Leaf_be6a"));
        assert_eq!(refs[0].get("Path").and_then(Node::text), Some("_5913/Leaf_be6a"));
        assert_eq!(u64_of(refs[0].get("Reference")), u64_of(leaf.get("Hash")));
        assert_eq!(refs[1].get("Id").and_then(Node::text), Some("AiGroup"));
        assert_eq!(refs[1].get("Logic").and_then(Node::text), Some("Logic/Module/M/M_65e4.logic.module.ain"));
        assert_eq!(refs[1].get("Path").and_then(Node::text), Some("_5913/AiGroup"));
        assert!(refs[1].get("InstanceName").and_then(Node::text).is_some_and(|n| n.starts_with("M_65e4_")));
        assert_ne!(u64_of(refs[1].get("Reference")), u64_of(g.get("Hash")));
        let _ = ask;
        // (a map without them has neither key)
        let dynamic = Document::read(file(&out, &format!("romfs/Banc/{word}/{name}_Dynamic.bcett.byml.zs")))
            .unwrap()
            .root
            .unwrap();
        assert!(dynamic.get("Rails").is_none() && dynamic.get("AiGroups").is_none());
        let bad = |extra: &str| {
            let mut c = Content::new("me/maps", "");
            let d = format!(
                r#"{{"id": "G", "base": "SageRoom", "starts": [{{"name": "In", "position": [0, 100, 0]}}],
                    "actors": [{{"actor": "Area", "position": [0, 100, 0]}}, {{"actor": "Area", "position": [0, 100, 1]}}]
                    {extra}}}"#
            );
            c.declare("map", d.as_bytes()).is_err()
        };
        let group =
            |refs: &str| format!(r#", "groups": [{{"logic": "Logic/Module/A/A_1.logic.module.ain", "refs": {refs}}}]"#);
        assert!(!bad(&group(r#"[{"id": "Area_1", "to": 1}]"#)));
        assert!(bad(&group(r#"[{"id": "Area_1", "to": 2}]"#)), "an actor of the map's");
        assert!(bad(&group(r#"[{"id": "Area_1", "to": 0}, {"id": "Area_1", "to": 1}]"#)), "each id once");
        assert!(bad(&group(r#"[{"id": "AiGroup", "group": 0}]"#)), "not itself");
        assert!(bad(&group(r#"[{"id": "Area_1"}]"#)), "an actor or a group");
        assert!(bad(&group("[]")), "something to run over");
        assert!(
            bad(r#", "groups": [{"logic": "../x.logic.module.ain", "refs": [{"id": "A", "to": 0}]}]"#),
            "a module's path"
        );
        let rail = |r: &str| {
            let mut c = Content::new("me/maps", "");
            let d = format!(
                r#"{{"id": "G", "base": "SageRoom", "starts": [{{"name": "In", "position": [0, 100, 0]}}],
                    "actors": [{{"actor": "Area", "position": [0, 100, 0], "rail": {r}}}]}}"#
            );
            c.declare("map", d.as_bytes()).is_err()
        };
        assert!(!rail("[[0, 1, 0], [0, 2, 0]]"));
        assert!(rail("[[0, 1, 0]]"), "two points at least");
        assert!(rail("[[0, 1], [0, 2, 0]]"), "each [x, y, z]");
    }

    #[test]
    fn a_new_item_is_named_in_the_games_is_get_struct() {
        // (the pouch's add looks an item up in the game's structs (IsGet, which names each item's IsGet.<item> flag, and
        // the others): an item they do not name is not taken, as if the pouch were full. Its item op copies its game
        // item's members)
        let mut c = Content::new("me/blades", "");
        let name = c.declare("item", br#"{"id": "Blade", "from": "Weapon_Sword_Kokiri"}"#).unwrap();
        let game = Game { game_data_list: Some("GameData/GameDataList.Product.1.byml.zs"), ..Game::default() };
        let out = c.outputs(&game).unwrap();
        let flags = String::from_utf8(file(&out, "patches/flags.json").to_vec()).unwrap();
        assert!(
            flags.contains(&format!(r#"{{"op": "item", "name": "{name}", "from": "Weapon_Sword_Kokiri"}}"#)),
            "{flags}"
        );
        crate::patch::check(flags.as_bytes()).unwrap();
    }

    #[test]
    fn a_map_s_actor_s_flag_is_its_placement_s_saved_done_flag() {
        // (a Gold Skulltula's Bool64bitKey by its placement's id, reset 24 as the game's; without one it is out at once)
        let decl = br#"{"id": "Grove", "base": "SageRoom", "starts": [{"name": "In", "position": [0, 100, 0]}],
                        "actors": [{"actor": "Enemy_Skulltula_Gold", "position": [4, 107.7, 4], "flag": true},
                                   {"actor": "Obj_TBox_A_01", "position": [0, 100, 4], "flag": {"reset": 280}},
                                   {"actor": "Obj_Pot_A_01", "position": [2, 100, 4]}]}"#;
        let mut c = Content::new("me/maps", "");
        let name = c.declare("map", decl).unwrap();
        assert_eq!(c.saved_flags(), 1, "the map counts once, for the permission");
        let word = c.word().to_owned();
        let game = Game { game_data_list: Some("GameData/GameDataList.Product.1.byml.zs"), ..Game::default() };
        let out = c.outputs(&game).unwrap();
        let flags = String::from_utf8(file(&out, "patches/flags.json").to_vec()).unwrap();
        let file_of = format!("Banc/{word}/{name}");
        let key = |i: usize| format!("0x{:016x}", place_hash("me/maps", &file_of, &format!("Grove#{i}")));
        assert!(
            flags.contains(&format!(r#""name": "{}", "kind": "bool64", "reset": 24, "saved": true"#, key(0))),
            "{flags}"
        );
        assert!(flags.contains(&format!(r#""name": "{}", "kind": "bool64", "reset": 280"#, key(1))), "{flags}");
        assert!(!flags.contains(&key(2)), "none without flag");
        crate::patch::check(flags.as_bytes()).unwrap();
        // (a mod without save.flags: refused; a flag neither true nor { reset }: refused)
        let mut c = Content::new("me/maps", "");
        c.allow_saved(false);
        assert_eq!(c.declare("map", decl).unwrap_err().code(), "plan.needs_save_flags");
        let mut c = Content::new("me/maps", "");
        let bad = String::from_utf8(decl.to_vec()).unwrap().replace(r#""flag": true"#, r#""flag": "yes""#);
        assert!(c.declare("map", bad.as_bytes()).is_err());
    }

    #[test]
    fn a_map_s_compound_holds_its_game_actors_static_bodies_where_they_stand() {
        // (a made-up game: a tree whose body is a cube; a box of no static body; a rock whose body cannot be read)
        struct Bodies;
        impl GameFiles for Bodies {
            fn model_of(&self, _: &str) -> Result<GameModel, String> {
                unreachable!()
            }
            fn file(&self, _: &str) -> Option<Vec<u8>> {
                None
            }
            fn schedule_of(&self, _: &str) -> Result<GameSchedule, String> {
                unreachable!()
            }
            fn runs(&self, _: &str) -> Result<bool, String> {
                unreachable!()
            }
            fn bodies_of(&self, actor: &str) -> Result<Vec<crate::phive::shapes::Body>, String> {
                let cube: Vec<[f64; 3]> =
                    (0..8).map(|i| [0, 1, 2].map(|k| if i >> k & 1 == 1 { 0.5 } else { -0.5 })).collect();
                match actor {
                    "Obj_Tree_A_01" => Ok(vec![crate::phive::shapes::Body {
                        quads: crate::phive::shapes::hull(&cube),
                        surface: crate::phive::shapes::Surface::GROUND,
                        layer: 2,
                        persistence: 2,
                    }]),
                    "Obj_Rock" => Err("no such mesh".to_owned()),
                    _ => Ok(Vec::new()),
                }
            }
        }
        let game = Game { files: Some(&Bodies), ..Game::default() };
        let decl = |actor: &str| {
            format!(
                r#"{{"id": "Grove", "base": "SageRoom", "starts": [{{"name": "In", "position": [0, 100, 0]}}],
                "actors": [{{"actor": "{actor}", "position": [10, 110, 5]}}, {{"actor": "Obj_BrokenBox_A_01", "position": [0, 110, 0]}}]}}"#
            )
        };
        let mut c = Content::new("me/grove", "");
        let name = c.declare("map", decl("Obj_Tree_A_01").as_bytes()).unwrap();
        let out = c.outputs(&game).unwrap();
        let path = format!("romfs/Phive/StaticCompoundBody/{}/{name}.Nin_Ounce_NVN2.bphsc.zs", c.word());
        let f = file(&out, &path);
        let off = u32::from_le_bytes(f[12..16].try_into().unwrap()) as usize;
        assert_eq!(&f[off + 49152..off + 49156], &1u32.to_le_bytes(), "the tree's body, the box's none: one mesh");
        // (a map of no game files: no compound, as before; a body the game cannot give: why)
        assert!(!c.outputs(&Game::default()).unwrap().iter().any(|o| o.path == path));
        let mut c = Content::new("me/grove", "");
        c.declare("map", decl("Obj_Rock").as_bytes()).unwrap();
        let err = c.outputs(&game).unwrap_err();
        assert_eq!(err.code(), "plan.body");
        assert!(err.to_string().contains("Obj_Rock"), "{err}");
        // (a tree there only while a flag says so: none of its body in the compound, which would stay a wall once it is
        // gone (a web burnt, a hole's cover taken away), and stay where a load leaves the placement out)
        let mut c = Content::new("me/grove", "");
        let d = r#"{"id": "Grove", "base": "SageRoom", "starts": [{"name": "In", "position": [0, 100, 0]}],
                    "actors": [{"actor": "Obj_Tree_A_01", "position": [10, 110, 5], "presence": {"flag": ":Burnt", "not": true}}]}"#;
        let name = c.declare("map", d.as_bytes()).unwrap();
        let path = format!("romfs/Phive/StaticCompoundBody/{}/{name}.Nin_Ounce_NVN2.bphsc.zs", c.word());
        assert!(!c.outputs(&game).unwrap().iter().any(|o| o.path == path), "no compound: its only body is the tree's");
    }

    #[test]
    fn a_field_s_sky_makes_the_map_its_world_of_the_day_its_palettes_sky_light_scaled() {
        use crate::byml::Dict;
        let doc = |n: Node| Document { big_endian: false, version: 7, root: Some(n) }.write().unwrap();
        let text = |s: &str| Node::String(s.as_bytes().to_vec());
        let dict = |kv: Vec<(&str, Node)>| {
            let mut d = Dict::new();
            for (k, v) in kv {
                d.insert(k, v);
            }
            Node::Dict(d)
        };
        // (a made-up game: a field whose world manager's parent has a time table of two palettes, one of them over a
        // parent palette that gives its sky light; the pack holds the table and the palettes, as the game's does)
        let wm = "Work/WorldMgr/WorldParam/Ridge_Child.game__wm__WorldParam.gyml";
        let table = "Work/WorldMgr/ResEnvPaletteTimeTable/Field_Bluesky.game__wm__ResEnvPaletteTimeTable.gyml";
        let noon = "Work/WorldMgr/ResEnvPalette/Field_Bluesky_3_Noon.game__wm__ResEnvPalette.gyml";
        let night = "Work/WorldMgr/ResEnvPalette/Field_Bluesky_7_Night.game__wm__ResEnvPalette.gyml";
        let main_noon = "Work/WorldMgr/ResEnvPalette/Main_Bluesky_3_Noon.game__wm__ResEnvPalette.gyml";
        let entry = |hour: i32, palette: &str| dict(vec![("Hour", Node::Int(hour)), ("EnvPalette", text(palette))]);
        let member = |w: &str| w.trim_start_matches("Work/").replace(".gyml", ".bgyml");
        let pack = crate::sarc::build(&[
            (
                &member(table),
                &doc(dict(vec![("TimeTableArray", Node::Array(vec![entry(12, noon), entry(21, night)]))])),
            ),
            (&member(noon), &doc(dict(vec![("$parent", text(main_noon)), ("ExposureValue", Node::Float(14.0))]))),
            (
                &member(main_noon),
                &doc(dict(vec![
                    ("BgDifIntensity", Node::Float(110000.0)),
                    ("CausticsIntensity", Node::Float(1000000.0)),
                ])),
            ),
            (&member(night), &doc(dict(vec![("BgDifIntensity", Node::Float(64.0))]))),
        ])
        .unwrap();
        let files: Vec<(String, Vec<u8>)> = vec![
            (
                "Banc/GameBancParam/Ridge_Child.game__banc__GameBancParam.bgyml".into(),
                doc(dict(vec![("EnvSetName", text("Master_Field")), ("WorldMgrName", text(wm))])),
            ),
            (
                member(wm),
                doc(dict(vec![("$parent", text("Work/WorldMgr/WorldParam/Field.game__wm__WorldParam.gyml"))])),
            ),
            (
                "WorldMgr/WorldParam/Field.game__wm__WorldParam.bgyml".into(),
                doc(dict(vec![("BasePalette_Bluesky", text(table)), ("IsExistSunMoon", Node::Bool(true))])),
            ),
            ("Pack/EnvPalette.pack.zs".into(), pack),
        ];
        struct Rom(Vec<(String, Vec<u8>)>);
        impl GameFiles for Rom {
            fn model_of(&self, _: &str) -> Result<GameModel, String> {
                unreachable!()
            }
            fn file(&self, path: &str) -> Option<Vec<u8>> {
                self.0.iter().find(|(p, _)| p == path).map(|(_, b)| b.clone())
            }
            fn schedule_of(&self, _: &str) -> Result<GameSchedule, String> {
                unreachable!()
            }
            fn runs(&self, _: &str) -> Result<bool, String> {
                unreachable!()
            }
        }
        let rom = Rom(files);
        let game = Game { files: Some(&rom), ..Game::default() };
        let mut c = Content::new("me/sky", "");
        let decl = r#"{"id": "Ledge", "base": "SageRoom", "sky": "Ridge_Child", "clock": true, "starts": [{"name": "In", "position": [0, 100, 0]}]}"#;
        let name = c.declare("map", decl.as_bytes()).unwrap();
        let out = c.outputs(&game).unwrap();
        let read = |path: &str| Document::read(file(&out, &format!("romfs/{path}"))).unwrap().root.unwrap();
        let param = read(&format!("Banc/GameBancParam/{name}.game__banc__GameBancParam.bgyml"));
        let own = format!("Work/WorldMgr/WorldParam/{name}.game__wm__WorldParam.gyml");
        assert_eq!(param.get("WorldMgrName").and_then(Node::text), Some(own.as_str()), "its own world");
        let world = read(&member(&own));
        assert_eq!(world.get("$parent").and_then(Node::text), Some(wm), "over the field's own world manager");
        let own_table = world.get("BasePalette_Bluesky").and_then(Node::text).unwrap().to_owned();
        assert!(world.get("BasePalette_Cloudy").is_none(), "no table of its own where the field's world has none");
        let t = read(&member(&own_table));
        let times = t.get("TimeTableArray").and_then(Node::as_array).unwrap();
        assert_eq!(times.len(), 2);
        assert!(matches!(times[0].get("Hour"), Some(Node::Int(12))), "the game's times as they are");
        let palette = |i: usize| read(&member(times[i].get("EnvPalette").and_then(Node::text).unwrap()));
        let (p_noon, p_night) = (palette(0), palette(1));
        assert_eq!(p_noon.get("$parent").and_then(Node::text), Some(noon), "the game's palette, but for its sky light");
        assert!(p_noon.get("ExposureValue").is_none(), "its own keys inherited");
        // (the sky light found up the palette's parents, a quarter of it)
        assert_eq!(p_noon.get("BgDifIntensity").and_then(Node::as_f64), Some(110000.0 * SKY_DIFFUSE));
        assert_eq!(p_night.get("BgDifIntensity").and_then(Node::as_f64), Some(64.0 * SKY_DIFFUSE));
        // (the caustics found up its parents, a ten-thousandth of them; none where the game's palette has none)
        assert_eq!(p_noon.get("CausticsIntensity").and_then(Node::as_f64), Some(1000000.0 * CAUSTICS));
        assert!(p_night.get("CausticsIntensity").is_none(), "no caustics of its own where the game gives none");
        // (a dungeon's world, no time tables: the base's world stays)
        let mut rom = rom;
        rom.0[2].1 = doc(dict(vec![("DefaultEnvPalette", text(noon))]));
        let game = Game { files: Some(&rom), ..Game::default() };
        let mut c = Content::new("me/sky", "");
        let name = c.declare("map", decl.as_bytes()).unwrap();
        let out = c.outputs(&game).unwrap();
        let param =
            Document::read(file(&out, &format!("romfs/Banc/GameBancParam/{name}.game__banc__GameBancParam.bgyml")))
                .unwrap()
                .root
                .unwrap();
        assert!(param.get("WorldMgrName").is_none(), "the base's world");
        assert!(!out.iter().any(|o| o.path.contains("WorldMgr/")), "no world files");
    }

    #[test]
    fn a_map_s_sky_is_the_named_game_map_s_environment() {
        use crate::byml::Dict;
        // (a made-up game with one outdoor map: its parameters' sky keys and one of its own ground's)
        struct Sky(Vec<u8>);
        impl GameFiles for Sky {
            fn model_of(&self, _: &str) -> Result<GameModel, String> {
                unreachable!()
            }
            fn file(&self, path: &str) -> Option<Vec<u8>> {
                (path == "Banc/GameBancParam/Ridge_Child.game__banc__GameBancParam.bgyml").then(|| self.0.clone())
            }
            fn schedule_of(&self, _: &str) -> Result<GameSchedule, String> {
                unreachable!()
            }
            fn runs(&self, _: &str) -> Result<bool, String> {
                unreachable!()
            }
        }
        let mut param = Dict::new();
        param.insert("EnvSetName", Node::String(b"Master_Field".to_vec()));
        param.insert("CloudEnvType", Node::UInt(7));
        param.insert(
            "WorldMgrName",
            Node::String(b"Work/WorldMgr/WorldParam/Ridge_Child.game__wm__WorldParam.gyml".to_vec()),
        );
        param.insert("FoliageScene", Node::String(b"Work/Foliage/Ridge.gyml".to_vec()));
        let rom = Sky(Document { big_endian: false, version: 7, root: Some(Node::Dict(param)) }.write().unwrap());
        let game = Game { files: Some(&rom), ..Game::default() };
        let decl = |sky: &str| {
            format!(
                r#"{{"id": "Ledge", "base": "SageRoom", "sky": "{sky}", "clock": true, "starts": [{{"name": "In", "position": [0, 100, 0]}}]}}"#
            )
        };
        let mut c = Content::new("me/sky", "");
        let name = c.declare("map", decl("Ridge_Child").as_bytes()).unwrap();
        let out = c.outputs(&game).unwrap();
        let made =
            Document::read(file(&out, &format!("romfs/Banc/GameBancParam/{name}.game__banc__GameBancParam.bgyml")))
                .unwrap()
                .root
                .unwrap();
        assert_eq!(made.get("EnvSetName").and_then(Node::text), Some("Master_Field"));
        assert!(matches!(made.get("CloudEnvType"), Some(Node::UInt(7))), "the value as the game has it");
        assert!(made.get("WorldMgrName").is_none(), "not its world manager: the base's light for the game's actors");
        assert!(made.get("FoliageScene").is_none(), "the sky alone, not the other map's ground");
        // (its clock runs, as a field's: never a village's stopped clock)
        assert!(matches!(made.get("IsEnableTimerCounting"), Some(Node::Bool(true))));
        assert!(matches!(made.get("IsSunSongMakesMiddleTime"), Some(Node::Bool(false))), "a village's key stops it");
        assert!(made.get("$parent").and_then(Node::text).is_some_and(|p| p.contains("SageRoom")), "the base's still");
        // (a game map the game lacks: the outputs' error; a stand-in with no files: no sky, no error)
        let mut c = Content::new("me/sky", "");
        c.declare("map", decl("Nowhere").as_bytes()).unwrap();
        assert_eq!(c.outputs(&game).unwrap_err().code(), "plan.sky");
        assert!(c.outputs(&Game::default()).is_ok());
        let mut c = Content::new("me/sky", "");
        assert!(c.declare("map", decl("../x").as_bytes()).is_err(), "a name, not a path");
        let bad = decl("Ridge_Child").replace(r#""clock": true"#, r#""clock": "day""#);
        assert!(c.declare("map", bad.as_bytes()).is_err(), "a clock is true or false");
    }

    #[test]
    fn a_maps_lights_are_the_games_locational_point_lights_of_its_own_scene() {
        let mut c = Content::new("me/maps", "");
        let name = c
            .declare(
                "map",
                br##"{"id": "Forge", "base": "SageRoom", "starts": [{"name": "Gate", "position": [0, 100, 0]}],
                     "lights": [{"position": [1, 102, -3], "color": "#ff8000", "intensity": 40, "flicker": true},
                                {"position": [5, 101, 2], "color": "#ffffff", "intensity": 3, "radius": 0.5}]}"##,
            )
            .expect("declared");
        let out = c.outputs(&Game::default()).expect("made");
        let param =
            Document::read(file(&out, &format!("romfs/Banc/GameBancParam/{name}.game__banc__GameBancParam.bgyml")))
                .unwrap()
                .root
                .unwrap();
        let placement = format!(
            "System/GameGraphics/LocationalLightScenePlacement/{name}.game__gfx__LocationalLightScenePlacement"
        );
        assert_eq!(
            param.get("LocationalLightScenePlacement").and_then(Node::text),
            Some(format!("Work/{placement}.gyml").as_str())
        );
        let scene = Document::read(file(&out, &format!("romfs/{placement}.bgyml"))).unwrap().root.unwrap();
        let group = scene.get("GroupSetting").and_then(|g| g.get("Lamps")).unwrap();
        assert!(matches!(group.get("Hash"), Some(Node::UInt(_))));
        let lights = group.get("PlacementSetting").unwrap();
        let first = lights.get("Light000").unwrap();
        assert!(matches!(first.get("RandomHash"), Some(Node::UInt(_))));
        assert_eq!(first.get("Position").and_then(|p| p.get("Z")), Some(&Node::Float(-3.0)));
        let setting = first.get("PointLightSetting").and_then(Node::text).unwrap();
        let path = setting.strip_prefix("Work/").unwrap().replace(".gyml", ".bgyml");
        let set = Document::read(file(&out, &format!("romfs/{path}"))).unwrap().root.unwrap();
        assert_eq!(set.get("Intensity"), Some(&Node::Float(40.0)));
        assert_eq!(set.get("IsEnableFlickering"), Some(&Node::Bool(true)));
        assert_eq!(set.get("Color").and_then(|c| c.get("G")), Some(&Node::Float(128.0 / 255.0)));
        assert!(lights.get("Light001").is_some());
        // (refused: no colour, a bad one, an intensity of 0)
        for bad in [
            r#"[{"position": [0, 0, 0], "intensity": 1}]"#,
            r#"[{"position": [0, 0, 0], "color": "red", "intensity": 1}]"#,
            r##"[{"position": [0, 0, 0], "color": "#ffffff", "intensity": 0}]"##,
        ] {
            let mut c = Content::new("me/maps", "");
            let d = format!(
                r#"{{"id": "X", "base": "SageRoom", "starts": [{{"name": "G", "position": [0, 100, 0]}}], "lights": {bad}}}"#
            );
            assert!(c.declare("map", d.as_bytes()).is_err(), "{bad}");
        }
    }

    #[test]
    fn a_map_is_its_row_its_parameters_its_placements_and_its_arrivals() {
        let mut c = Content::new("me/maps", "");
        let name = c
            .declare(
                "map",
                br#"{"id": "Hollow", "base": "SageRoom",
                     "starts": [{"name": "Gate", "position": [0, 100, 0], "turn": 90}],
                     "actors": [{"actor": "FldObj_AirWall_All", "position": [0, 99, 0], "scale": [40, 1, 40]},
                                {"actor": "Obj_WaterPlane_A_01", "position": [0, 101, 0], "static": true}],
                     "solids": [{"position": [0, 92, 0], "size": [40, 1, 40]}],
                     "waters": [{"position": [0, 95, 0], "size": [20, 4, 10]}]}"#,
            )
            .expect("declared");
        let word = c.word().to_owned();
        assert_eq!(name, format!("{word}_Hollow"));
        assert_eq!(c.maps().collect::<Vec<_>>(), [(name.as_str(), "Gate")]);
        let out = c.outputs(&Game::default()).expect("made");
        let row = String::from_utf8(file(&out, "patches/map-0-row.json").to_vec()).unwrap();
        assert!(
            row.contains(r#""from": "SageRoom""#) && row.contains(&format!("Work/Banc/Scene/{word}/{name}.bcett.json"))
        );
        crate::patch::check(row.as_bytes()).expect("the row is a patch");
        for p in ["patches/map-0-starts.json", "patches/map-0-areas.json"] {
            crate::patch::check(file(&out, p)).unwrap_or_else(|e| panic!("{p}: {e}"));
        }
        let starts = String::from_utf8(file(&out, "patches/map-0-starts.json").to_vec()).unwrap();
        assert!(starts.contains(r#""Trans": [0.0, 100.0, 0.0]"#), "floats, written as floats: {starts}");
        let param =
            Document::read(file(&out, &format!("romfs/Banc/GameBancParam/{name}.game__banc__GameBancParam.bgyml")))
                .unwrap();
        let root = param.root.unwrap();
        assert_eq!(
            root.get("$parent").and_then(Node::text),
            Some("Work/Banc/GameBancParam/SageRoom.game__banc__GameBancParam.gyml")
        );
        let stat = Document::read(file(&out, &format!("romfs/Banc/{word}/{name}_Static.bcett.byml.zs")))
            .unwrap()
            .root
            .unwrap();
        let doors = stat.get("Actors").and_then(Node::as_array).unwrap();
        assert!(doors.iter().all(|a| a.get("Gyaml").and_then(Node::text) != Some("FldObj_AirWall_All")));
        assert!(
            doors.iter().any(|a| a.get("Gyaml").and_then(Node::text) == Some("Obj_WaterPlane_A_01")),
            "an actor `static` is the Static file's"
        );
        // (a water's plane on its top, scaled to its size: the plane's model is 10 m a side)
        let scale = |a: &Node| -> Option<Vec<f64>> {
            Some(a.get("Scale")?.as_array()?.iter().filter_map(Node::as_f64).collect())
        };
        let plane = doors.iter().find(|a| scale(a).is_some_and(|s| s.len() == 3)).expect("the water's plane");
        assert_eq!(plane.get("Gyaml").and_then(Node::text), Some("Obj_WaterPlane_A_01"));
        let got = scale(plane).unwrap();
        assert!(
            got.iter().zip([2.0, 0.4, 1.0]).all(|(g, w)| (g - w).abs() < 1e-6),
            "20 by 10 m of water: the plane at 2 by 1 ({got:?}, kept as 32-bit floats)"
        );
        let dynamic = Document::read(file(&out, &format!("romfs/Banc/{word}/{name}_Dynamic.bcett.byml.zs")))
            .unwrap()
            .root
            .unwrap();
        let actors = dynamic.get("Actors").and_then(Node::as_array).unwrap();
        assert!(actors.iter().all(|a| a.get("Gyaml").and_then(Node::text) != Some("Obj_WaterPlane_A_01")));
        assert_eq!(
            actors[1].get("Gyaml").and_then(Node::text),
            Some("FldObj_AirWall_All"),
            "the mod's actors are Dynamic"
        );
        assert!(matches!(actors[1].get("Hash"), Some(Node::UInt64(_))));
        let start = &actors[0];
        assert_eq!(
            (start.get("Gyaml").and_then(Node::text), start.get("Name").and_then(Node::text)),
            (Some("StartPos"), Some("Gate"))
        );
    }

    #[test]
    fn a_maps_navmesh_is_made_by_the_game_of_its_carriers_body_a_mesh_of_its_solids_and_areas() {
        let decl = |nav: &str| {
            format!(
                r#"{{"id": "Hollow", "base": "SageRoom", "starts": [{{"name": "Gate", "position": [0, 100, 0]}}],
                     "solids": [{{"position": [0, 99.5, 0], "size": [40, 1, 40]}},
                                {{"position": [5, 100.5, 5], "size": [2, 1, 2], "navmesh": false}}],
                     "navmesh": {nav}}}"#
            )
        };
        let mut c = Content::new("me/maps", "");
        let name =
            c.declare("map", decl(r#"{"areas": [[[30, 100, 0], [34, 100, 0], [30, 100, 4]]]}"#).as_bytes()).unwrap();
        // (its carrier: an actor declared with it, the paddle ship of no navmesh file, no AI, its body the map's mesh)
        assert_eq!(c.len(), 2, "the map and its carrier");
        let plan = c.plan();
        assert!(plan.contains("\"HollowNavMesh\""), "{plan}");
        let again = Content::from_plan("me/maps", "", plan.as_bytes()).unwrap();
        assert_eq!(again.len(), 2, "a plan read back: the same two");
        let out = c.outputs(&Game::default()).unwrap();
        let carrier = c.decls.iter().find(|d| d.id == "HollowNavMesh").unwrap().name.clone();
        let spec = String::from_utf8(file(&out, &format!("packs/{carrier}.txt")).to_vec()).unwrap();
        assert!(spec.contains(&format!("from {}", super::super::NAVMESH_CARRIER)), "{spec}");
        assert!(spec.contains("remove AIInfoRef"), "{spec}");
        let physics = String::from_utf8(file(&out, &format!("packs/{carrier}/Physics.json")).to_vec()).unwrap();
        assert!(physics.contains(&format!("Work/Phive/Shape/Dcc/{name}__NavMesh.phsh")), "{physics}");
        // (the mesh: the floor's faces, the block's left out, the area's triangle; the carrier under it all)
        let mesh = file(&out, &format!("romfs/Phive/Shape/Dcc/{name}__NavMesh.Nin_Ounce_NVN2.bphsh.zs"));
        let quads = crate::phive::shapes::mesh_file(mesh).unwrap();
        assert_eq!(quads.len(), 6 + 6 + 1);
        assert_eq!(quads.iter().filter(|q| q.0 == crate::phive::NAV_OUT).count(), 6, "the block's six faces left out");
        let surfaces = crate::phive::shapes::mesh_surfaces(mesh).unwrap();
        assert!(surfaces.iter().all(|s| s.layers == 0), "the carrier's body stops no one");
        let dynamic = Document::read(file(&out, &format!("romfs/Banc/{}/{name}_Dynamic.bcett.byml.zs", c.word())))
            .unwrap()
            .root
            .unwrap();
        let actors = dynamic.get("Actors").and_then(Node::as_array).unwrap();
        let at = actors.iter().find(|a| a.get("Gyaml").and_then(Node::text) == Some(carrier.as_str())).unwrap();
        let t: Vec<f64> =
            at.get("Translate").and_then(Node::as_array).unwrap().iter().filter_map(Node::as_f64).collect();
        assert_eq!(t, vec![7.0, 99.0 - NAVMESH_DEPTH, 0.0], "under the middle of it, out of sight");
        let lowest = quads.iter().flat_map(|q| q.1.iter()).map(|p| p[1]).fold(f64::MAX, f64::min);
        assert_eq!(lowest, NAVMESH_DEPTH, "its mesh in its own space, the floor's bottom over it");
        // (refused: a solid's navmesh true, an area not a triangle; true alone is one)
        let mut c = Content::new("me/maps", "");
        assert!(c.declare("map", decl(r#"{"areas": [[[0, 0, 0], [1, 0, 0]]]}"#).as_bytes()).is_err());
        assert!(c.declare("map", decl("true").as_bytes()).is_ok());
        let mut c = Content::new("me/maps", "");
        let bad = decl("true").replace(r#""navmesh": false"#, r#""navmesh": true"#);
        assert!(c.declare("map", bad.as_bytes()).is_err());
    }

    #[test]
    fn a_maps_turf_is_the_games_grass_on_its_solids_in_a_foliage_scene_of_its_own() {
        use crate::foliage::{Turf, position};
        let dict = |kv: Vec<(&str, Node)>| {
            let mut d = Dict::new();
            for (k, v) in kv {
                d.insert(k, v);
            }
            Node::Dict(d)
        };
        let doc = |root: Node| Document { big_endian: false, version: 7, root: Some(root) }.write().unwrap();
        let text = |t: &str| Node::String(t.as_bytes().to_vec());
        let mut fresh = [0u8; 12];
        fresh[3..12].copy_from_slice(&[7, 38, 0, 3, 255, 0, 141, 43, 1]);
        let field = Turf { floats: [0.01, 0.82, 0.08, 1.2, 0.0, 0.4], tiles: vec![([128, 140, 128], vec![fresh])] };
        let list = |k: &str| text(&format!("Work/Foliage/ResTurf/{k}.game__foliage__ResTurf.gyml"));
        struct Rom(Vec<(String, Vec<u8>)>);
        impl GameFiles for Rom {
            fn model_of(&self, _: &str) -> Result<GameModel, String> {
                unreachable!()
            }
            fn file(&self, path: &str) -> Option<Vec<u8>> {
                self.0.iter().find(|(p, _)| p == path).map(|(_, b)| b.clone())
            }
            fn schedule_of(&self, _: &str) -> Result<GameSchedule, String> {
                unreachable!()
            }
            fn runs(&self, _: &str) -> Result<bool, String> {
                unreachable!()
            }
        }
        let rom = Rom(vec![
            (
                "Foliage/ResFoliageScene/Meadow_Child.game__foliage__ResFoliageScene.bgyml".into(),
                doc(dict(vec![
                    ("IsEnableTurf", Node::Bool(true)),
                    ("IsEnableMoss", Node::Bool(true)),
                    ("TurfDensity", Node::Float(200.0)),
                ])),
            ),
            ("Foliage/Placement/Scene/Meadow/Meadow_Child.Meadow_Child.Turf.flnt.zs".into(), field.write()),
            (
                "Foliage/ResTurfList/Default.game__foliage__ResTurfList.bgyml".into(),
                doc(dict(vec![("TurfList", Node::Array(vec![list("Default"), list("Fresh")]))])),
            ),
        ]);
        let game = Game { files: Some(&rom), ..Game::default() };
        let decl = |turf: &str| {
            format!(
                r#"{{"id": "Hollow", "base": "SageRoom", "starts": [{{"name": "Gate", "position": [0, 100, 0]}}],
                     "solids": [{{"position": [0, 99.5, 0], "size": [40, 1, 40]}}], "turf": {turf}}}"#
            )
        };
        let mut c = Content::new("me/maps", "");
        let name = c
            .declare("map", decl(r#"{"from": "Meadow_Child", "areas": [{"position": [0, 100, 0], "size": [4, 4], "kind": "Fresh"}]}"#).as_bytes())
            .unwrap();
        let word = c.word().to_owned();
        let out = c.outputs(&game).unwrap();
        let read = |path: &str| Document::read(file(&out, &format!("romfs/{path}"))).unwrap().root.unwrap();
        let param = read(&format!("Banc/GameBancParam/{name}.game__banc__GameBancParam.bgyml"));
        let scene = format!("Foliage/ResFoliageScene/{name}.game__foliage__ResFoliageScene.bgyml");
        assert_eq!(
            param.get("FoliageScene").and_then(Node::text),
            Some(format!("Work/{}", scene.replace(".bgyml", ".gyml")).as_str()),
            "its own foliage scene"
        );
        let s = read(&scene);
        assert!(matches!(s.get("IsEnableTurf"), Some(Node::Bool(true))));
        assert!(matches!(s.get("IsEnableMoss"), Some(Node::Bool(false))), "the turf alone: no other's moss");
        assert_eq!(s.get("TurfDensity").and_then(Node::as_f64), Some(200.0), "the game scene's settings");
        let t = Turf::read(file(&out, &format!("romfs/Foliage/Placement/Scene/{word}/{name}.{name}.Turf.flnt.zs")))
            .unwrap();
        let n: usize = t.tiles.iter().map(|(_, r)| r.len()).sum();
        assert!((48..=64).contains(&n), "a 4 m square at 0.5 m: {n}");
        for (tile, recs) in &t.tiles {
            for r in recs {
                assert!((position(*tile, r)[1] - 100.0).abs() < 0.04, "on the solid's top");
                assert_eq!(r[11], 1, "Fresh, by the game's list");
            }
        }
        // (a kind the game has not; a stand-in with no files: no turf, no scene)
        let mut c = Content::new("me/maps", "");
        c.declare(
            "map",
            decl(r#"{"from": "Meadow_Child", "areas": [{"position": [0, 100, 0], "size": [4, 4], "kind": "Snow"}]}"#)
                .as_bytes(),
        )
        .unwrap();
        assert!(matches!(c.outputs(&game), Err(OutputError::Turf { .. })));
        let out = c.outputs(&Game::default()).unwrap();
        assert!(!out.iter().any(|o| o.path.contains("Foliage")));
        // (refused when declared: no areas, a size of 0)
        let mut c = Content::new("me/maps", "");
        assert!(c.declare("map", decl(r#"{"areas": []}"#).as_bytes()).is_err());
        assert!(c.declare("map", decl(r#"{"areas": [{"position": [0, 0, 0], "size": [0, 4]}]}"#).as_bytes()).is_err());
    }

    #[test]
    fn a_maps_solids_are_its_collision_the_compound_the_game_loads_by_its_name() {
        let mut c = Content::new("me/maps", "");
        let name = c
            .declare(
                "map",
                br#"{"id": "Hollow", "base": "SageRoom", "starts": [{"name": "Gate", "position": [0, 100, 0]}],
                     "solids": [{"position": [0, 97.5, 0], "size": [60, 1, 60]},
                                {"position": [10, 100, 0], "size": [4, 4, 4], "turn": 45}]}"#,
            )
            .expect("declared");
        let word = c.word().to_owned();
        let out = c.outputs(&Game::default()).expect("made");
        let f = file(&out, &format!("romfs/Phive/StaticCompoundBody/{word}/{name}.Nin_Ounce_NVN2.bphsc.zs"));
        assert_eq!(&f[..6], b"Phive\0");
        assert!(f.windows(name.len()).any(|w| w == name.as_bytes()), "the compound named as the map");
        // (a map with no solids has no compound: none of the base's either)
        let mut c = Content::new("me/maps", "");
        c.declare(
            "map",
            br#"{"id": "Bare", "base": "SageRoom", "starts": [{"name": "Gate", "position": [0, 100, 0]}]}"#,
        )
        .expect("declared");
        let out = c.outputs(&Game::default()).expect("made");
        assert!(!out.iter().any(|o| o.path.contains("StaticCompoundBody")));
    }

    /// The game's root sequence, in the shape `crate::ainb::newgame` changes (`reads`: a game's files, or a
    /// stand-in's).
    struct Starts {
        reads: bool,
        graphs: bool,
    }
    impl GameFiles for Starts {
        fn model_of(&self, _: &str) -> Result<GameModel, String> {
            unreachable!()
        }
        fn file(&self, path: &str) -> Option<Vec<u8>> {
            use crate::ainb::tests::sample_with;
            match path {
                "Sequence/FormalSequence.root.ainb" if self.graphs => {
                    Some(sample_with(["Root", "Title.module"], "FirstBancParam", false))
                }
                _ => None,
            }
        }
        fn reads_files(&self) -> bool {
            self.reads
        }
        fn schedule_of(&self, _: &str) -> Result<GameSchedule, String> {
            unreachable!()
        }
        fn runs(&self, _: &str) -> Result<bool, String> {
            unreachable!()
        }
    }

    const BEGIN: &[u8] = br#"{"id": "Hollow", "base": "SageRoom", "newGame": true,
        "starts": [{"name": "Gate", "position": [0, 100, 0]}, {"name": "Far", "position": [90, 100, 90]}]}"#;

    #[test]
    fn a_new_game_begins_in_the_map() {
        let mut c = Content::new("me/maps", "");
        let name = c.declare("map", BEGIN).expect("declared");
        let rom = Starts { reads: true, graphs: true };
        let out = c.outputs(&Game { files: Some(&rom), ..Game::default() }).expect("made");
        let shown = |path: &str| crate::ainb::Ainb::read(file(&out, path)).expect("a graph").to_json().expect("shown");
        assert!(
            shown("romfs/Sequence/FormalSequence.root.ainb")
                .contains(&format!("Work/Banc/GameBancParam/{name}.game__banc__GameBancParam.gyml"))
        );
        assert!(!out.iter().any(|o| o.path == "romfs/Sequence/Opening.module.ainb"), "the arrival is the game's pick");
        // (a stand-in with no game files, as mod test's fake game, makes neither; a game without them is refused)
        let out =
            c.outputs(&Game { files: Some(&Starts { reads: false, graphs: false }), ..Game::default() }).expect("made");
        assert!(!out.iter().any(|o| o.path.starts_with("romfs/Sequence/")));
        let e =
            c.outputs(&Game { files: Some(&Starts { reads: true, graphs: false }), ..Game::default() }).unwrap_err();
        assert_eq!(e.code(), "plan.new_game");
        // (a map without newGame changes neither)
        let mut c = Content::new("me/maps", "");
        c.declare(
            "map",
            br#"{"id": "Bare", "base": "SageRoom", "starts": [{"name": "Gate", "position": [0, 100, 0]}]}"#,
        )
        .expect("declared");
        let out = c.outputs(&Game { files: Some(&rom), ..Game::default() }).expect("made");
        assert!(!out.iter().any(|o| o.path.starts_with("romfs/Sequence/")));
    }

    #[test]
    fn a_new_game_begins_at_an_arrival_point_of_the_map() {
        let mut c = Content::new("me/maps", "");
        let at = br#"{"id": "Hollow", "base": "SageRoom", "newGame": "Far",
            "starts": [{"name": "Gate", "position": [0, 100, 0]}, {"name": "Far", "position": [90, 100, 90], "turn": 90}]}"#;
        c.declare("map", at).expect("declared");
        // (the opening changed too: a game without it is refused, naming it; a stand-in of no game files makes none)
        let rom = Starts { reads: true, graphs: true };
        let e = c.outputs(&Game { files: Some(&rom), ..Game::default() }).unwrap_err();
        assert_eq!(e.code(), "plan.new_game");
        assert!(e.to_string().contains("Sequence/Opening.module.ainb"), "{e}");
        let out =
            c.outputs(&Game { files: Some(&Starts { reads: false, graphs: false }), ..Game::default() }).expect("made");
        assert!(!out.iter().any(|o| o.path.starts_with("romfs/Sequence/")));
    }

    #[test]
    fn a_new_game_begins_in_one_map() {
        let mut c = Content::new("me/maps", "");
        let bad = br#"{"id": "Odd", "base": "SageRoom", "newGame": "Nowhere", "starts": [{"name": "Gate", "position": [0, 100, 0]}]}"#;
        assert!(c.declare("map", bad).unwrap_err().to_string().contains("one of its \"starts\""));
        c.declare("map", BEGIN).expect("declared");
        let again = br#"{"id": "Other", "base": "SageRoom", "newGame": "Gate", "starts": [{"name": "Gate", "position": [0, 100, 0]}]}"#;
        assert!(c.declare("map", again).unwrap_err().to_string().contains("one map"));
    }

    #[test]
    fn a_solid_is_a_centre_a_size_and_a_turn() {
        let refused = |solids: &str| {
            let mut c = Content::new("me/maps", "");
            let d = format!(
                r#"{{"id": "Hollow", "base": "SageRoom", "starts": [{{"name": "Gate", "position": [0, 100, 0]}}], "solids": {solids}}}"#
            );
            c.declare("map", d.as_bytes()).err().map(|e| e.to_string()).unwrap_or_default()
        };
        assert!(refused(r#"[{"position": [0, 0, 0], "size": [1, 0, 1]}]"#).contains("solids[0].size"));
        assert!(refused(r#"[{"position": [0, 0], "size": [1, 1, 1]}]"#).contains("solids[0].position"));
        assert!(refused(r#"[{"position": [0, 0, 0], "size": [1, 1, 1], "turn": 400}]"#).contains("solids[0].turn"));
        assert!(refused(r#"[{"position": [0, 0, 0], "size": [1, 1, 1], "solid": true}]"#).contains("solid"));
        assert!(refused(r#"[{"position": [0, 0, 0], "size": [5000, 1, 5000]}]"#).contains("too big together"));
        assert_eq!(refused(r#"[{"position": [0, 0, 0], "size": [3000, 1, 3000]}]"#), "", "a 3 km floor");
        // (the game's material presets of its surface, by name: the game's lava, a pit's floor)
        assert_eq!(refused(r#"[{"position": [0, 0, 0], "size": [1, 1, 1], "presets": ["Material_Lava"]}]"#), "");
        let abyss = r#"[{"position": [0, 0, 0], "size": [9, 1, 9], "presets": ["Material_Stone", "Floor_Abyss"], "navmesh": false}]"#;
        assert_eq!(refused(abyss), "", "a pit's floor out of the navmesh");
        assert!(
            refused(r#"[{"position": [0, 0, 0], "size": [1, 1, 1], "presets": []}]"#).contains("solids[0].presets")
        );
        assert!(
            refused(r#"[{"position": [0, 0, 0], "size": [1, 1, 1], "presets": "Material_Lava"}]"#).contains("presets")
        );
        assert!(
            refused(r#"[{"position": [0, 0, 0], "size": [1, 1, 1], "presets": ["Lava pool!"]}]"#).contains("presets")
        );
    }

    #[test]
    fn each_arrival_has_its_doorway_which_the_games_arrival_event_looks_for() {
        let mut c = Content::new("me/maps", "");
        let name = c
            .declare(
                "map",
                br#"{"id": "Hollow", "base": "SageRoom",
                     "starts": [{"name": "Gate", "position": [1, 100, 2], "turn": 0},
                                {"name": "Back", "position": [5, 100, 5], "turn": 180}]}"#,
            )
            .expect("declared");
        let word = c.word().to_owned();
        let out = c.outputs(&Game::default()).expect("made");
        let stat = Document::read(file(&out, &format!("romfs/Banc/{word}/{name}_Static.bcett.byml.zs")))
            .unwrap()
            .root
            .unwrap();
        let actors = stat.get("Actors").and_then(Node::as_array).unwrap();
        let hash = |a: &Node| match a.get("Hash") {
            Some(Node::UInt64(h)) => *h,
            _ => panic!("no hash"),
        };
        for start in ["Gate", "Back"] {
            let door = actors
                .iter()
                .find(|a| {
                    a.get("Gyaml").and_then(Node::text) == Some("FieldAndDungeonEntranceEventRequestActor")
                        && a.get("Name").and_then(Node::text) == Some(start)
                })
                .unwrap_or_else(|| panic!("no doorway named {start}"));
            let dynamic = door.get("Dynamic").unwrap();
            assert_eq!(
                dynamic.get("NextStartPosName").and_then(Node::text),
                Some(start),
                "out leads to the same arrival"
            );
            assert_eq!(dynamic.get("NextBancParamNameChild").and_then(Node::text), Some(name.as_str()));
            let links = door.get("Links").and_then(Node::as_array).unwrap();
            let names: Vec<_> = links
                .iter()
                .map(|l| {
                    let Some(Node::UInt64(dst)) = l.get("Dst") else { panic!("no Dst") };
                    let to = actors.iter().find(|a| hash(a) == *dst).expect("the link's anchor is placed");
                    (to.get("Gyaml").and_then(Node::text), to.get("Name").and_then(Node::text))
                })
                .collect();
            assert_eq!(
                names,
                [
                    (Some("DestinationAnchor"), Some("FieldDungeonEntranceGo")),
                    (Some("DestinationAnchor"), Some("HorsePos"))
                ]
            );
        }
        let mut hashes: Vec<u64> = actors.iter().map(hash).collect();
        hashes.sort_unstable();
        hashes.dedup();
        assert_eq!(hashes.len(), actors.len(), "every placement its own hash");
    }

    #[test]
    fn an_arrivals_go_point_is_where_its_doorway_walks_link_out() {
        // (the game's doors: the leaving event, Dm_SY_BancChangeGo, walks Link to the door's FieldDungeonEntranceGo
        // anchor, which the game's maps place through the doorway, metres behind the arrival (Kakariko's well side 8.4
        // m behind its start): at the arrival itself he would turn round and walk back out of the doorway he takes)
        let mut c = Content::new("me/maps", "");
        let name = c
            .declare(
                "map",
                br#"{"id": "Hollow", "base": "SageRoom",
                     "starts": [{"name": "Gate", "position": [1, 100, 2], "turn": 0, "go": [1, 100, -6]},
                                {"name": "Back", "position": [5, 100, 5], "turn": 180}]}"#,
            )
            .expect("declared");
        let word = c.word().to_owned();
        let out = c.outputs(&Game::default()).expect("made");
        let stat = Document::read(file(&out, &format!("romfs/Banc/{word}/{name}_Static.bcett.byml.zs")))
            .unwrap()
            .root
            .unwrap();
        let actors = stat.get("Actors").and_then(Node::as_array).unwrap();
        let at = |start: &str, anchor: &str| -> Vec<f32> {
            let door = actors
                .iter()
                .find(|a| {
                    a.get("Gyaml").and_then(Node::text) == Some("FieldAndDungeonEntranceEventRequestActor")
                        && a.get("Name").and_then(Node::text) == Some(start)
                })
                .unwrap_or_else(|| panic!("no doorway named {start}"));
            let links = door.get("Links").and_then(Node::as_array).unwrap();
            let to = links
                .iter()
                .find_map(|l| {
                    let Some(Node::UInt64(dst)) = l.get("Dst") else { return None };
                    actors.iter().find(|a| {
                        a.get("Hash") == Some(&Node::UInt64(*dst)) && a.get("Name").and_then(Node::text) == Some(anchor)
                    })
                })
                .unwrap_or_else(|| panic!("{start}'s doorway has no {anchor}"));
            let Some(Node::Array(v)) = to.get("Translate") else { panic!("no Translate") };
            v.iter().map(|x| if let Node::Float(f) = x { *f } else { panic!("a float") }).collect()
        };
        assert_eq!(at("Gate", "FieldDungeonEntranceGo"), [1.0, 100.0, -6.0], "through the doorway, as the game's");
        assert_eq!(at("Gate", "HorsePos"), [1.0, 100.0, 2.0], "the horse waits at the arrival");
        assert_eq!(at("Back", "FieldDungeonEntranceGo"), [5.0, 100.0, 5.0], "no go: at the arrival, as before");
        let bad =
            br#"{"id": "Bad", "base": "SageRoom", "starts": [{"name": "G", "position": [0, 0, 0], "go": [0, 0]}]}"#;
        assert!(c.declare("map", bad).unwrap_err().to_string().contains("starts[0].go"));
    }

    #[test]
    fn a_map_without_an_arrival_or_with_a_bad_actor_is_refused() {
        let mut c = Content::new("me/maps", "");
        let err = |c: &mut Content, d: &str| c.declare("map", d.as_bytes()).unwrap_err().to_string();
        assert!(err(&mut c, r#"{"id": "A", "base": "SageRoom", "starts": []}"#).contains("starts"));
        assert!(
            err(
                &mut c,
                r#"{"id": "B", "base": "SageRoom", "starts": [{"name": "G", "position": [0, 0, 0]}],
            "actors": [{"actor": "Bad Name", "position": [0, 0, 0]}]}"#
            )
            .contains("actors[0].actor")
        );
        assert!(
            err(
                &mut c,
                r#"{"id": "C", "base": "SageRoom", "starts": [{"name": "G", "position": [0, 0, 0]}],
            "actors": [{"actor": "Obj", "position": [0, 0, 0], "scale": [1, 0, 1]}]}"#
            )
            .contains("scale")
        );
        assert!(
            err(
                &mut c,
                r#"{"id": "D", "base": "SageRoom", "starts": [{"name": "G", "position": [0, 0, 0]}],
            "actors": [{"actor": "Obj", "position": [0, 0, 0], "static": "yes"}]}"#
            )
            .contains("actors[0].static")
        );
    }
}
