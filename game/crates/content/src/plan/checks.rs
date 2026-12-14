//! What a mod's content would do wrong in the game, said as its outputs are made (the log's `content:` lines, kept beside them
//! in `notes.txt`): nothing here stops it. What would be no content at all (a placement the map's file does not have, a map
//! the game does not have) is an error of the outputs' own ([`super::outputs::OutputError`]).

use super::declare::{own_actor, path_closed, path_knots, place_file, routine_door, schedule_file};
use super::outputs::{GameFiles, numbers};
use super::place_hash;
use super::{Content, Decl, Kind, str_field};
use crate::byml::{Document, Node};
use crate::json::Json;

/// How far a walker may be placed from its path, in the map's units, before it is said: a rule of thumb, not measured
/// over the game's walkers (the note says "may").
const PATH_FAR: f64 = 80.0;

fn far(a: [f64; 3], b: [f64; 3]) -> f64 {
    (0..3).map(|k| (a[k] - b[k]).powi(2)).sum::<f64>().sqrt()
}

/// How far `p` is from the span between `a` and `b`.
fn to_span(p: [f64; 3], a: [f64; 3], b: [f64; 3]) -> f64 {
    let ab: Vec<f64> = (0..3).map(|k| b[k] - a[k]).collect();
    let len2: f64 = ab.iter().map(|v| v * v).sum();
    let t = if len2 == 0.0 { 0.0 } else { ((0..3).map(|k| (p[k] - a[k]) * ab[k]).sum::<f64>() / len2).clamp(0.0, 1.0) };
    far(p, [a[0] + t * ab[0], a[1] + t * ab[1], a[2] + t * ab[2]])
}

/// Where a declaration of a position is.
fn at(e: &Decl) -> [f64; 3] {
    numbers(e.json.get("position"), 1.0, 0.0)
}

/// The notes, in the order their parts are made.
pub(super) fn notes(c: &Content, files: &dyn GameFiles) -> Vec<String> {
    let mut out = Vec::new();
    actors(c, files, &mut out);
    doors(c, files, &mut out);
    walkers(c, &mut out);
    out
}

/// The file and the placement a `change` is of.
fn key(e: &Decl) -> (Option<&str>, Option<&str>) {
    (str_field(&e.json, "file"), str_field(&e.json, "placement"))
}

/// Placements of an actor the game does not have: one note for each actor, naming the first declaration that has it. A
/// `change` whose actor a later `change` of the same placement sets again is not the final one, and is not said.
fn actors(c: &Content, files: &dyn GameFiles, out: &mut Vec<String>) {
    let mut said: Vec<&str> = Vec::new();
    let sets = |e: &Decl| e.kind == Kind::Change && str_field(&e.json, "actor").is_some();
    for (i, e) in c.decls.iter().enumerate() {
        if !matches!(e.kind, Kind::Place | Kind::Change) {
            continue;
        }
        let Some(actor) = str_field(&e.json, "actor") else { continue };
        if e.kind == Kind::Change && c.decls[i + 1..].iter().any(|l| sets(l) && key(l) == key(e)) {
            continue;
        }
        if said.contains(&actor) || own_actor(c, actor).is_some() || files.has(&format!("Pack/Actor/{actor}.pack.zs")) {
            continue;
        }
        said.push(actor);
        let whose = if e.kind == Kind::Place {
            format!("placement {}", e.id)
        } else {
            let (file, at) = key(e);
            format!("change of {} in {}", at.unwrap_or_default(), file.unwrap_or_default())
        };
        out.push(format!("content.{}: the game has no actor {actor} ({whose}): nothing is there", e.kind.name()));
    }
}

/// The map files a placement of the mod's goes into (its age: a child's, an adult's, or both).
fn files_of(e: &Decl) -> Vec<String> {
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
}

/// The doors schedules go home by that the map they walk in does not have: neither a placement of the mod's in that
/// file (by the hash it has there), nor one the game's own static file of that map holds. Another patch may still add
/// one before the link is made, so a door only the game's file lacks is said as that.
fn doors(c: &Content, files: &dyn GameFiles, out: &mut Vec<String>) {
    // (each map file read once: the hashes of its placements, or `None` when it cannot be read)
    let mut maps: Vec<(String, Option<Vec<u64>>)> = Vec::new();
    for e in c.decls.iter().filter(|e| e.kind == Kind::Schedule) {
        let Some(door) = routine_door(&e.json) else { continue };
        let file = schedule_file(&e.json);
        let mine = |p: &&Decl| p.kind == Kind::Place && files_of(p).contains(&file);
        if c.decls.iter().filter(mine).any(|p| place_hash(&c.mod_id, &file, &p.id) == door) {
            continue;
        }
        let named = format!("0x{door:016x}");
        if let Some(p) = c.decls.iter().find(|p| p.kind == Kind::Place && p.name == named) {
            out.push(format!(
                "content.schedule of {}: its home's door {named} is the placement {} of this mod's, which is not in {file} \
                 (its map, age and layer): it goes home without one",
                e.name, p.id
            ));
            continue;
        }
        if !maps.iter().any(|(f, _)| *f == file) {
            let hashes = files.file(&file).and_then(|b| Document::read(&b).ok()).map(|doc| {
                let placed = doc.root.as_ref().and_then(|r| r.get("Actors")).and_then(Node::as_array);
                placed.into_iter().flatten().filter_map(crate::patch::placement_hash).collect()
            });
            maps.push((file.clone(), hashes));
        }
        let Some((_, Some(hashes))) = maps.iter().find(|(f, _)| *f == file) else { continue };
        if !hashes.contains(&door) {
            out.push(format!(
                "content.schedule of {}: its home's door {named} is not in the game's {file}: it goes home without one \
                 unless another patch adds it there",
                e.name
            ));
        }
    }
}

/// The paths a routine walks, each once: its own (`walk`, a patrol's `path`), its actions', and its states' actions'.
fn walked(d: &Json) -> Vec<&str> {
    fn walks(j: &Json) -> Option<&str> {
        str_field(j, "walk").or_else(|| str_field(j, "path"))
    }
    let states = d.get("states").and_then(Json::as_array).unwrap_or_default();
    let lists = std::iter::once(d).chain(states).filter_map(|j| j.get("actions").and_then(Json::as_array));
    let mut out: Vec<&str> = walks(d).into_iter().collect();
    for p in lists.flatten().filter_map(walks) {
        if !out.contains(&p) {
            out.push(p);
        }
    }
    out
}

/// The mod's own walkers placed far from a path they walk, each path once.
fn walkers(c: &Content, out: &mut Vec<String>) {
    for e in c.decls.iter().filter(|e| e.kind.is_routine()) {
        let Some(place) = c.decls.iter().find(|p| p.kind == Kind::Place && p.name == e.name) else { continue };
        let from = at(place);
        for p in walked(&e.json) {
            let Some(path) = c.decls.iter().find(|d| d.kind == Kind::Path && d.name == p) else { continue };
            let knots: Vec<[f64; 3]> = path_knots(&path.json).iter().map(|k| k.at).collect();
            let mut spans: Vec<([f64; 3], [f64; 3])> = knots.windows(2).map(|w| (w[0], w[1])).collect();
            if path_closed(&path.json) && knots.len() > 1 {
                spans.push((knots[knots.len() - 1], knots[0]));
            }
            let nearest = if spans.is_empty() {
                knots.iter().map(|&k| far(k, from)).fold(f64::INFINITY, f64::min)
            } else {
                spans.iter().map(|&(a, b)| to_span(from, a, b)).fold(f64::INFINITY, f64::min)
            };
            if nearest > PATH_FAR {
                out.push(format!(
                    "the placement {} is {nearest:.0} from the straight spans of its path {}: the walk to it may be too long to be made",
                    place.id, path.id
                ));
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::plan::{GameModel, GameSchedule};

    /// A game of one actor and no map.
    struct Small;

    impl GameFiles for Small {
        fn model_of(&self, _: &str) -> Result<GameModel, String> {
            Err(String::new())
        }
        fn file(&self, _: &str) -> Option<Vec<u8>> {
            None
        }
        fn schedule_of(&self, a: &str) -> Result<GameSchedule, String> {
            Ok(GameSchedule::named(a))
        }
        fn has(&self, path: &str) -> bool {
            path == "Pack/Actor/Obj_Pot.pack.zs"
        }
        fn animations_of(&self, _: &str) -> Result<Vec<String>, String> {
            Ok(Vec::new())
        }
        fn plays(&self, _: &[String], _: &[&str]) -> bool {
            true
        }
    }

    #[test]
    fn what_would_go_wrong_is_said() {
        let mut c = Content::new("a/b", "");
        let mut add = |kind: &str, def: &str| c.declare(kind, def.as_bytes()).unwrap();
        add("place", r#"{"id": "A", "map": "M", "age": "child", "actor": "Obj_Pot", "position": [0, 0, 0]}"#);
        add("place", r#"{"id": "B", "map": "M", "age": "child", "actor": "Obj_Pto", "position": [0, 0, 0]}"#);
        add("place", r#"{"id": "C", "map": "M", "age": "child", "actor": "Obj_Pto", "position": [1, 0, 0]}"#);
        let walker = add("actor", r#"{"id": "Walker", "from": "Npc_V"}"#);
        let place = add(
            "place",
            &format!(
                r#"{{"id": "W", "map": "M", "age": "child", "layer": "static", "actor": "{walker}", "position": [300, 0, 0]}}"#
            ),
        );
        let path = add("path", r#"{"id": "P", "map": "M", "age": "child", "points": [[0, 0, 0], [9, 0, 0]]}"#);
        add("patrol", &format!(r#"{{"path": "{path}", "actor": "{walker}", "placement": "{place}"}}"#));
        let said = notes(&c, &Small);
        assert_eq!(said.len(), 2, "{said:#?}");
        assert_eq!(said[0], "content.place: the game has no actor Obj_Pto (placement B): nothing is there");
        assert!(said[1].starts_with("the placement W is 291 from the straight spans of its path P"), "{}", said[1]);
    }

    #[test]
    fn a_changed_placements_actor_the_game_lacks_is_said_as_a_change() {
        let mut c = Content::new("a/b", "");
        let def =
            r#"{"file": "Banc/M/M_Child_Dynamic.bcett.byml.zs", "placement": "00a1b2c3d4e5f607", "actor": "Obj_Pto"}"#;
        c.declare("change", def.as_bytes()).unwrap();
        assert_eq!(
            notes(&c, &Small),
            [
                "content.change: the game has no actor Obj_Pto (change of 00a1b2c3d4e5f607 in Banc/M/M_Child_Dynamic.bcett.byml.zs): nothing is there"
            ]
        );
        // (a later change of the same placement that sets an actor the game has is the final one: nothing is said)
        let later =
            r#"{"file": "Banc/M/M_Child_Dynamic.bcett.byml.zs", "placement": "00a1b2c3d4e5f607", "actor": "Obj_Pot"}"#;
        c.declare("change", later.as_bytes()).unwrap();
        assert_eq!(notes(&c, &Small), [""; 0]);
    }

    #[test]
    fn a_walk_of_a_state_is_checked_and_each_path_said_once() {
        let mut c = Content::new("a/b", "");
        let mut add = |kind: &str, def: &str| c.declare(kind, def.as_bytes()).unwrap();
        add("flag", r#"{"id": "Busy", "kind": "bool"}"#);
        let walker = add("actor", r#"{"id": "Walker", "from": "Npc_V"}"#);
        let place = add(
            "place",
            &format!(
                r#"{{"id": "W", "map": "M", "age": "adult", "layer": "static", "actor": "{walker}", "position": [300, 0, 0]}}"#
            ),
        );
        let far = add("path", r#"{"id": "Far", "map": "M", "age": "adult", "points": [[0, 0, 0], [9, 0, 0]]}"#);
        // (the path walked only in the states, by two of them: said once)
        add(
            "schedule",
            &format!(
                r#"{{"actor": "{walker}", "placement": "{place}", "map": "M", "age": "adult", "actions": [{{"go": [300, 0, 0]}}],
                    "states": [{{"flag": ":Busy", "actions": [{{"at": 6, "walk": "{far}"}}, {{"at": 20, "go": [300, 0, 0]}}]}},
                               {{"flag": ":Busy", "not": true, "actions": [{{"walk": "{far}"}}]}}]}}"#
            ),
        );
        let said = notes(&c, &Small);
        assert_eq!(said.len(), 1, "{said:#?}");
        assert!(said[0].starts_with("the placement W is 291 from the straight spans of its path Far"), "{}", said[0]);
    }

    /// A game whose map `M` has one placement in its static file (the adult's), by its hash.
    struct Doors(u64);

    impl GameFiles for Doors {
        fn model_of(&self, _: &str) -> Result<GameModel, String> {
            Err(String::new())
        }
        fn file(&self, path: &str) -> Option<Vec<u8>> {
            if path != place_file("M", true, Some("static")) {
                return None;
            }
            let mut door = crate::byml::Dict::new();
            door.insert(b"Hash", Node::UInt64(self.0));
            let mut root = crate::byml::Dict::new();
            root.insert(b"Actors", Node::Array(vec![Node::Dict(door)]));
            Document { big_endian: false, version: 7, root: Some(Node::Dict(root)) }.write().ok()
        }
        fn schedule_of(&self, a: &str) -> Result<GameSchedule, String> {
            Ok(GameSchedule::named(a))
        }
        fn has(&self, _: &str) -> bool {
            true
        }
        fn animations_of(&self, _: &str) -> Result<Vec<String>, String> {
            Ok(Vec::new())
        }
        fn plays(&self, _: &[String], _: &[&str]) -> bool {
            true
        }
    }

    #[test]
    fn a_home_door_the_maps_static_file_lacks_is_said() {
        let schedule = |c: &mut Content, door: &str, age: &str| {
            let def = format!(
                r#"{{"actor": "Npc_V", "placement": "00a1b2c3d4e5f607", "map": "M", "age": "{age}",
                    "home": {{"at": [9, 0, 9], "door": "{door}"}}, "actions": [{{"at": 6, "go": [1, 0, 1]}}, {{"at": 20, "home": true}}]}}"#
            );
            c.declare("schedule", def.as_bytes()).unwrap();
        };
        let game = Doors(0x77);
        // (found in the map's static file)
        let mut c = Content::new("a/b", "");
        schedule(&mut c, "0x0000000000000077", "adult");
        assert_eq!(notes(&c, &game), [""; 0]);
        // (not in it)
        let mut c = Content::new("a/b", "");
        schedule(&mut c, "0x0000000000000078", "adult");
        let said = notes(&c, &game);
        assert_eq!(said.len(), 1, "{said:#?}");
        assert!(
            said[0].contains("its home's door 0x0000000000000078 is not in the game's Banc/M/M_Adult_Static"),
            "{}",
            said[0]
        );
        // (a file the game does not have is not read, and says nothing: the child's)
        let mut c = Content::new("a/b", "");
        schedule(&mut c, "0x0000000000000078", "child");
        assert_eq!(notes(&c, &game), [""; 0]);
        // (a door of the mod's own placements is not looked for in the game's file)
        let mut c = Content::new("a/b", "");
        let door = c
            .declare("place", br#"{"id": "Door", "map": "M", "age": "adult", "layer": "static", "actor": "Obj_Door", "position": [9, 0, 9]}"#)
            .unwrap();
        schedule(&mut c, &door, "adult");
        assert_eq!(notes(&c, &game), [""; 0]);
    }
    /// A walker `[100, 0, 0]` from a straight path `[0, 0, 0]` to `[200, 0, 0]` is on it, not 100 from it; a closed
    /// path's last span leads back to its first point.
    #[test]
    fn a_walker_is_measured_against_the_spans_of_its_path() {
        let said = |points: &str, closed: bool, at: &str| {
            let mut c = Content::new("a/b", "");
            let mut add = |kind: &str, def: &str| c.declare(kind, def.as_bytes()).unwrap();
            let walker = add("actor", r#"{"id": "Walker", "from": "Npc_V"}"#);
            let place = add(
                "place",
                &format!(
                    r#"{{"id": "W", "map": "M", "age": "adult", "layer": "static", "actor": "{walker}", "position": {at}}}"#
                ),
            );
            let path = add(
                "path",
                &format!(r#"{{"id": "P", "map": "M", "age": "adult", "closed": {closed}, "points": {points}}}"#),
            );
            add("patrol", &format!(r#"{{"path": "{path}", "actor": "{walker}", "placement": "{place}"}}"#));
            notes(&c, &Small).len()
        };
        let line = "[[0, 0, 0], [200, 0, 0]]";
        assert_eq!(said(line, false, "[100, 0, 0]"), 0, "in the middle of a span");
        assert_eq!(said(line, false, "[100, 0, 200]"), 1, "far from every span");
        // (the closing span of a loop: the walker is in the middle of it)
        let square = "[[0, 0, 0], [200, 0, 0], [200, 0, 200], [0, 0, 200]]";
        assert_eq!(said(square, true, "[0, 0, 100]"), 0);
        assert_eq!(said(square, false, "[0, 0, 100]"), 1);
    }

    /// A door the map has by a 32-bit hash is a door; a placement of the mod's in another layer or a hash other than
    /// the schedule's file's is said, with the placement named.
    #[test]
    fn a_door_is_found_as_the_link_applier_finds_it() {
        struct Narrow;
        impl GameFiles for Narrow {
            fn model_of(&self, _: &str) -> Result<GameModel, String> {
                Err(String::new())
            }
            fn file(&self, path: &str) -> Option<Vec<u8>> {
                if path != place_file("M", true, Some("static")) {
                    return None;
                }
                let mut door = crate::byml::Dict::new();
                door.insert(b"Hash", Node::UInt(0x77));
                let mut root = crate::byml::Dict::new();
                root.insert(b"Actors", Node::Array(vec![Node::Dict(door)]));
                Document { big_endian: false, version: 7, root: Some(Node::Dict(root)) }.write().ok()
            }
            fn schedule_of(&self, a: &str) -> Result<GameSchedule, String> {
                Ok(GameSchedule::named(a))
            }
            fn has(&self, _: &str) -> bool {
                true
            }
            fn animations_of(&self, _: &str) -> Result<Vec<String>, String> {
                Ok(Vec::new())
            }
            fn plays(&self, _: &[String], _: &[&str]) -> bool {
                true
            }
        }
        let schedule = |c: &mut Content, door: &str| {
            let def = format!(
                r#"{{"actor": "Npc_V", "placement": "00a1b2c3d4e5f607", "map": "M", "age": "adult",
                    "home": {{"at": [9, 0, 9], "door": "{door}"}}, "actions": [{{"at": 6, "go": [1, 0, 1]}}, {{"at": 20, "home": true}}]}}"#
            );
            c.declare("schedule", def.as_bytes()).unwrap();
        };
        let mut c = Content::new("a/b", "");
        schedule(&mut c, "0x0000000000000077");
        assert_eq!(notes(&c, &Narrow), [""; 0], "a 32-bit hash is the door");
        // (a placement of the mod's in the dynamic layer is not in the schedule's static file)
        let mut c = Content::new("a/b", "");
        let door = c
            .declare("place", br#"{"id": "Door", "map": "M", "age": "adult", "layer": "dynamic", "actor": "Obj_Door", "position": [9, 0, 9]}"#)
            .unwrap();
        schedule(&mut c, &door);
        let said = notes(&c, &Narrow);
        assert_eq!(said.len(), 1, "{said:#?}");
        assert!(said[0].contains("the placement Door of this mod's, which is not in"), "{}", said[0]);
        // (a placement for both ages: its id is the child's file's, and the adult's schedule needs the adult's)
        let mut c = Content::new("a/b", "");
        let door = c
            .declare(
                "place",
                br#"{"id": "Door", "map": "M", "layer": "static", "actor": "Obj_Door", "position": [9, 0, 9]}"#,
            )
            .unwrap();
        schedule(&mut c, &door);
        let said = notes(&c, &Narrow);
        assert_eq!(said.len(), 1, "the child's id is not the adult file's: {said:#?}");
        assert!(said[0].contains("is the placement Door of this mod's, which is not in"), "{}", said[0]);
        let mut c = Content::new("a/b", "");
        c.declare(
            "place",
            br#"{"id": "Door", "map": "M", "layer": "static", "actor": "Obj_Door", "position": [9, 0, 9]}"#,
        )
        .unwrap();
        let hash = place_hash("a/b", &place_file("M", true, Some("static")), "Door");
        schedule(&mut c, &format!("0x{hash:016x}"));
        assert_eq!(notes(&c, &Narrow), [""; 0], "the adult file's own id is the door");
    }
}
