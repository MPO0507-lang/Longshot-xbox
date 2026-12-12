//! What a mod's content would do wrong in the game, said as its outputs are made (the log's `content:` lines, kept beside them
//! in `notes.txt`): nothing here stops it. What would be no content at all (a placement the map's file does not have, a map
//! the game does not have) is an error of the outputs' own ([`super::outputs::OutputError`]).

use super::declare::{own_actor, path_knots, place_file, routine_door};
use super::outputs::{GameFiles, numbers};
use super::{Content, Decl, Kind, str_field};
use crate::byml::{Document, Node};
use crate::json::Json;

/// How far a walker may be placed from its path, in the map's units, before it is said: a rule of thumb, not measured
/// over the game's walkers (the note says "may").
const PATH_FAR: f64 = 80.0;

fn far(a: [f64; 3], b: [f64; 3]) -> f64 {
    (0..3).map(|k| (a[k] - b[k]).powi(2)).sum::<f64>().sqrt()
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

/// Placements of an actor the game does not have.
fn actors(c: &Content, files: &dyn GameFiles, out: &mut Vec<String>) {
    let mut said: Vec<&str> = Vec::new();
    for e in c.decls.iter().filter(|e| matches!(e.kind, Kind::Place | Kind::Change)) {
        let Some(actor) = str_field(&e.json, "actor") else { continue };
        if said.contains(&actor) || own_actor(c, actor).is_some() || files.has(&format!("Pack/Actor/{actor}.pack.zs")) {
            continue;
        }
        said.push(actor);
        out.push(format!("content.{}: the game has no actor {actor}: nothing is there", e.kind.name()));
    }
}

/// The doors schedules go home by that are not in the walker's map file.
fn doors(c: &Content, files: &dyn GameFiles, out: &mut Vec<String>) {
    for e in c.decls.iter().filter(|e| e.kind == Kind::Schedule) {
        let Some(door) = routine_door(&e.json) else { continue };
        if c.decls.iter().any(|p| p.kind == Kind::Place && p.name == format!("0x{door:016x}")) {
            continue;
        }
        let map = str_field(&e.json, "map").unwrap_or_default();
        let file = place_file(map, str_field(&e.json, "age") == Some("adult"), Some("static"));
        let Some(doc) = files.file(&file).and_then(|b| Document::read(&b).ok()) else { continue };
        let placed = doc.root.as_ref().and_then(|r| r.get("Actors")).and_then(Node::as_array);
        let found = placed.into_iter().flatten().any(|a| match a.get("Hash") {
            Some(&Node::UInt64(h)) => h == door,
            Some(&Node::Int64(h)) => h as u64 == door,
            _ => false,
        });
        if !found {
            out.push(format!(
                "content.schedule of {}: its home's door 0x{door:016x} is not in {file}: it goes home without one",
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
            let nearest = path_knots(&path.json).iter().map(|k| far(k.at, from)).fold(f64::INFINITY, f64::min);
            if nearest > PATH_FAR {
                out.push(format!(
                    "the placement {} is {nearest:.0} from its path {}: the walk to it may be too long to be made",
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
        assert_eq!(said[0], "content.place: the game has no actor Obj_Pto: nothing is there");
        assert!(said[1].starts_with("the placement W is 291 from its path P"), "{}", said[1]);
    }

    #[test]
    fn a_changed_placements_actor_the_game_lacks_is_said_as_a_change() {
        let mut c = Content::new("a/b", "");
        let def =
            r#"{"file": "Banc/M/M_Child_Dynamic.bcett.byml.zs", "placement": "00a1b2c3d4e5f607", "actor": "Obj_Pto"}"#;
        c.declare("change", def.as_bytes()).unwrap();
        assert_eq!(notes(&c, &Small), ["content.change: the game has no actor Obj_Pto: nothing is there"]);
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
        assert!(said[0].starts_with("the placement W is 291 from its path Far"), "{}", said[0]);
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
        assert!(said[0].contains("its home's door 0x0000000000000078 is not in Banc/M/M_Adult_Static"), "{}", said[0]);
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
}
