//! What the game's files say of its characters, for `content.read`: a character's schedule (its day by the hour, in
//! each state of the story, and what it says in each) and a map's rails (the paths its walkers follow), as JSON for a
//! mod: an editor that shows what a character does, a tracker that follows the story through them.
//!
//! - **A schedule** is an actor's `AISchedule` component, a file of its own (`Component/AIScheduleParam/...bgyml`):
//!   its `DefaultSchedule`, and its `ConditionalSchedule`, the schedules a flag of the story's turns on (each its
//!   `ConditionFlag`), in the file's order. Each has its `ActionSchedule`, the actions by the hour (`StartTime`,
//!   `StartTime_Minutes`; `ActionType`: `Action<n>` goes to the place its placement links as `AnchorAction<n>`,
//!   `Wander<n>` walks the Guide rail its placement names, `Sleep<n>`; `ActionTimeDivision`: `Always`, `Free` for a
//!   day of many, ...) with each one's `Setting`, and its `EventEntry`, what happens when Link talks to it
//!   (`OnPlayerTalk`) or comes near (`OnNearPlayer`): an event setting's name, a row of `RSDB/EventSetting` that names
//!   the event flow and its entry point.
//! - **A rail** is a member of a map file's `Rails`: its 64-bit id, its kind (`Guide`, `NavigationMeshRoad`, or none),
//!   whether it is closed, and its points (each an id, a position and the rest of its keys). A placement uses one by a
//!   link in its own `Rails` list; each rail says which placements use it.
//!
//! The game names many values by the MurmurHash3 of a name ([`crate::patch::flag_hash`]); a 32-bit value one of
//! [`NAMES`] hashes to is given as that name, any other as its number (a number that is such a hash by chance is given
//! as the name too: the hashes are spread over 2^32, far from the small counts and times a schedule holds). The table
//! is the names the game's own files were seen to use (and the content stage writes); more are added as they are found.

use std::collections::HashMap;
use std::fmt::Write as _;
use std::sync::OnceLock;

use crate::byml::{Document, Node};
use crate::read::json_string;

/// The largest schedule answer, as JSON.
pub const SCHEDULE_JSON: usize = 1 << 20;
/// The largest rails answer, as JSON (every rail of a map's files together).
pub const RAILS_JSON: usize = 8 << 20;
/// Containers nested deeper than this are written as null.
const DEPTH: usize = 16;

/// Why a schedule, rails or flow read failed, by the error a mod is given.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum AnswerError {
    /// The answer would be over its limit as JSON: a `LimitError`.
    #[error("{0}")]
    TooLarge(String),
    /// A file is not one this reads: a `HostError`.
    #[error("{0}")]
    Unreadable(String),
}

/// The names the game's schedules were seen to hash (`ActionType`, `ActionTimeDivision` and the `Setting`s' kinds).
pub const NAMES: &[&str] = &[
    "Action1", "Action2", "Action3", "Action4", "Action5", "Action6", "Action7", "Action8", "Action9", "Wander1",
    "Wander2", "Wander3", "Wander4", "Sleep1", "Sleep2", "Sleep3", "Home1", "Home2", "Always", "Free", "Morning",
    "Daytime", "Evening", "Night", "Midnight", "Hold", "Equip", "Unequip", "None", "Normal", "Happy", "Sad", "Angry",
    "Surprise", "Sit", "Stand", "Lie", "Turn", "Look", "Ignore", "Talk",
];

fn names() -> &'static HashMap<u32, &'static str> {
    static N: OnceLock<HashMap<u32, &'static str>> = OnceLock::new();
    N.get_or_init(|| NAMES.iter().map(|n| (crate::patch::flag_hash(n.as_bytes()), *n)).collect())
}

/// The name a 32-bit hash is of, when it is one of [`NAMES`].
#[must_use]
pub fn hash_name(h: u32) -> Option<&'static str> {
    names().get(&h).copied()
}

/// A number as JSON: null when it is not finite.
fn num(o: &mut String, v: f64) {
    if v.is_finite() {
        let _ = write!(o, "{v}");
    } else {
        o.push_str("null");
    }
}

/// A 64-bit id as 16 lower-case hex digits (a JavaScript number holds 53 bits).
fn id(o: &mut String, v: u64) {
    let _ = write!(o, "\"{v:016x}\"");
}

/// A value as JSON: a 32-bit unsigned one by its name when [`hash_name`] knows it; a 64-bit one past 2^53 as 16 hex
/// digits, a negative one as its decimal digits in a string (`"-9007199254740993"`); binaries as null.
fn value(o: &mut String, n: &Node, depth: usize) {
    value_in(o, n, depth, true);
}

/// [`value`], with the 32-bit unsigned numbers given by their names (`named`) or always as numbers: a field known to
/// store a name has one, a rail's parameter is a number whatever it equals.
fn value_in(o: &mut String, n: &Node, depth: usize, named: bool) {
    match n {
        Node::String(s) => o.push_str(&json_string(s)),
        Node::Bool(b) => o.push_str(if *b { "true" } else { "false" }),
        Node::Int(v) => num(o, f64::from(*v)),
        Node::UInt(v) => match hash_name(*v).filter(|_| named) {
            Some(name) => o.push_str(&json_string(name.as_bytes())),
            None => num(o, f64::from(*v)),
        },
        Node::Float(v) => num(o, f64::from(*v)),
        Node::Double(v) => num(o, *v),
        Node::Int64(v) if v.unsigned_abs() <= 1 << 53 => num(o, *v as f64),
        Node::Int64(v) if *v < 0 => {
            let _ = write!(o, "\"{v}\"");
        }
        Node::Int64(v) => id(o, v.cast_unsigned()),
        Node::UInt64(v) if *v <= 1 << 53 => num(o, *v as f64),
        Node::UInt64(v) => id(o, *v),
        Node::Array(a) if depth < DEPTH => {
            o.push('[');
            for (i, x) in a.iter().enumerate() {
                if i > 0 {
                    o.push(',');
                }
                value_in(o, x, depth + 1, named);
            }
            o.push(']');
        }
        Node::Dict(d) if depth < DEPTH => {
            o.push('{');
            for (i, (k, x)) in d.iter().enumerate() {
                if i > 0 {
                    o.push(',');
                }
                o.push_str(&json_string(k));
                o.push(':');
                value_in(o, x, depth + 1, named);
            }
            o.push('}');
        }
        Node::Hash32(m) | Node::Hash64(m) if depth < DEPTH => {
            o.push('{');
            for (i, (k, x)) in m.iter().enumerate() {
                if i > 0 {
                    o.push(',');
                }
                let _ = write!(o, "\"{k:x}\":");
                value_in(o, x, depth + 1, named);
            }
            o.push('}');
        }
        _ => o.push_str("null"),
    }
}

fn uint(n: Option<&Node>) -> Option<u32> {
    match n? {
        Node::UInt(v) => Some(*v),
        Node::Int(v) => u32::try_from(*v).ok(),
        _ => None,
    }
}

/// An event setting's name from the path a schedule names it by
/// (`Work/Event/EventSetting/Npc_Kokiri_Saria_Child_C0_T.engine__event__EventSettingParam.gyml`: its file's name up to
/// its first dot), the key of its row in `RSDB/EventSetting`.
#[must_use]
pub fn event_name(path: &str) -> &str {
    let file = path.rsplit('/').next().unwrap_or(path);
    file.split('.').next().unwrap_or(file)
}

/// One schedule of the file (the default or one of the story's) as `{"when", "actions", "talk"}`: `when` null for the
/// default, else `{"flag"}` (null when the file gives the story's state no `ConditionFlag`).
fn state(o: &mut String, s: &Node, story: bool) {
    o.push_str("{\"when\":");
    let flag = s.get("ConditionFlag").and_then(Node::text);
    if flag.is_some() || story {
        o.push_str("{\"flag\":");
        match flag {
            Some(f) => o.push_str(&json_string(f.as_bytes())),
            None => o.push_str("null"),
        }
        // (any other key of the condition, as the file has it)
        if let Some(d) = s.as_dict() {
            for (k, v) in d.iter() {
                if k != b"ConditionFlag" && k != b"ActionSchedule" && k != b"EventEntry" && !v.is_container() {
                    o.push(',');
                    o.push_str(&json_string(k));
                    o.push(':');
                    value(o, v, 1);
                }
            }
        }
        o.push('}');
    } else {
        o.push_str("null");
    }
    o.push_str(",\"actions\":[");
    for (i, a) in s.get("ActionSchedule").and_then(Node::as_array).map_or(&[][..], Vec::as_slice).iter().enumerate() {
        if o.len() > SCHEDULE_JSON {
            return;
        }
        if i > 0 {
            o.push(',');
        }
        o.push_str("{\"at\":");
        match uint(a.get("StartTime")) {
            Some(h) => {
                let m = uint(a.get("StartTime_Minutes")).unwrap_or(0);
                let _ = write!(o, "\"{h:02}:{m:02}\"");
            }
            None => o.push_str("null"),
        }
        for (key, field) in [("type", "ActionType"), ("division", "ActionTimeDivision")] {
            let _ = write!(o, ",\"{key}\":");
            match a.get(field) {
                Some(v) => value(o, v, 1),
                None => o.push_str("null"),
            }
        }
        o.push_str(",\"setting\":");
        match a.get("Setting") {
            Some(v @ Node::Dict(_)) => value(o, v, 1),
            _ => o.push_str("{}"),
        }
        o.push('}');
    }
    o.push_str("],\"talk\":[");
    for (i, e) in s.get("EventEntry").and_then(Node::as_array).map_or(&[][..], Vec::as_slice).iter().enumerate() {
        if o.len() > SCHEDULE_JSON {
            return;
        }
        if i > 0 {
            o.push(',');
        }
        let ty = e.get("$type").and_then(Node::text).unwrap_or("");
        let on = ty.rsplit("__").next().unwrap_or(ty);
        o.push_str("{\"on\":");
        o.push_str(&json_string(on.as_bytes()));
        o.push_str(",\"event\":");
        match e.get("EventName").and_then(Node::text) {
            Some(p) => o.push_str(&json_string(event_name(p).as_bytes())),
            None => o.push_str("null"),
        }
        if let Some(d) = e.get("Distance") {
            o.push_str(",\"distance\":");
            value(o, d, 1);
        }
        o.push('}');
    }
    o.push_str("]}");
}

/// A schedule file's bytes (decompressed BYML) as `{"file", "states": [...]}`: its default schedule first (`when`
/// null), then the story's in the file's order (`when: {"flag"}`), each `{"when", "actions": [{"at": "HH:MM" or null,
/// "type", "division", "setting"}], "talk": [{"on", "event", "distance"?}]}`; `lodDistance` when the file has one.
/// `file` is given as the file's path.
///
/// # Errors
/// [`AnswerError::Unreadable`]: the file is no BYML. [`AnswerError::TooLarge`]: its answer is over
/// [`SCHEDULE_JSON`].
pub fn schedule_json(file: &str, data: &[u8]) -> Result<String, AnswerError> {
    let doc = Document::read(data).map_err(|e| AnswerError::Unreadable(format!("{file}: {e}")))?;
    let root = doc.root.as_ref();
    let mut o = String::from("{\"file\":");
    o.push_str(&json_string(file.as_bytes()));
    if let Some(l) = root.and_then(|r| r.get("AIScheduleLodDistance")) {
        o.push_str(",\"lodDistance\":");
        value(&mut o, l, 1);
    }
    o.push_str(",\"states\":[");
    let mut first = true;
    if let Some(d) = root.and_then(|r| r.get("DefaultSchedule")) {
        state(&mut o, d, false);
        first = false;
    }
    for s in root.and_then(|r| r.get("ConditionalSchedule")).and_then(Node::as_array).map_or(&[][..], Vec::as_slice) {
        if o.len() > SCHEDULE_JSON {
            break;
        }
        if !first {
            o.push(',');
        }
        first = false;
        state(&mut o, s, true);
    }
    o.push_str("]}");
    if o.len() > SCHEDULE_JSON {
        return Err(AnswerError::TooLarge(format!("{file}: its schedule is over {} KiB as JSON", SCHEDULE_JSON >> 10)));
    }
    Ok(o)
}

fn u64_of(n: Option<&Node>) -> Option<u64> {
    match n? {
        Node::UInt64(v) => Some(*v),
        Node::Int64(v) => Some(v.cast_unsigned()),
        Node::UInt(v) => Some(u64::from(*v)),
        Node::Int(v) => u64::try_from(*v).ok(),
        _ => None,
    }
}

/// A point's position: exactly three numbers of the kinds a placement's Translate has, all finite, else null.
fn position(o: &mut String, n: Option<&Node>) {
    let xs: Option<Vec<f64>> = n.and_then(Node::as_array).filter(|a| a.len() == 3).and_then(|a| {
        a.iter()
            .map(|v| match v {
                Node::Float(f) => Some(f64::from(*f)),
                Node::Double(d) => Some(*d),
                Node::Int(i) => Some(f64::from(*i)),
                Node::UInt(u) => Some(f64::from(*u)),
                _ => None,
            })
            .collect()
    });
    match xs {
        Some(xs) if xs.iter().all(|x| x.is_finite()) => {
            let _ = write!(o, "[{},{},{}]", xs[0], xs[1], xs[2]);
        }
        _ => o.push_str("null"),
    }
}

/// A map's rails: each map file's (`(layer, decompressed BYML)`: its `Dynamic` and `Static`) `Rails`, as a JSON array
/// of `{"id", "layer", "kind", "name", "closed", "points": [{"id", "position", "params"}], "users": [{"id", "actor"}]}`:
/// `kind` its `Gyaml` (`Guide` ...), `name` its `Name` (each null when it has none), `params` a point's keys but its
/// id, position and distances, `users` the placements of either file whose own `Rails` link it. A file that is no BYML
/// is an error; one with no rails gives none.
///
/// # Errors
/// [`AnswerError::Unreadable`]: a file is no BYML. [`AnswerError::TooLarge`]: the answer is over [`RAILS_JSON`].
pub fn rails_json(files: &[(&str, &[u8])]) -> Result<String, AnswerError> {
    let docs: Vec<(&str, Document)> = files
        .iter()
        .map(|(layer, data)| {
            Document::read(data)
                .map(|d| (*layer, d))
                .map_err(|e| AnswerError::Unreadable(format!("its {layer} file: {e}")))
        })
        .collect::<Result<_, _>>()?;
    // (who uses each rail: every placement's own Rails links, in both files)
    let rail_ids: std::collections::HashSet<u64> = docs
        .iter()
        .flat_map(|(_, d)| d.root.as_ref().and_then(|r| r.get("Rails")).and_then(Node::as_array).into_iter().flatten())
        .filter_map(|r| u64_of(r.get("Hash")))
        .collect();
    let mut users: HashMap<u64, Vec<(u64, &str)>> = HashMap::new();
    for (_, d) in &docs {
        for a in d.root.as_ref().and_then(|r| r.get("Actors")).and_then(Node::as_array).map_or(&[][..], Vec::as_slice) {
            let (Some(pid), Some(links)) = (u64_of(a.get("Hash")), a.get("Rails").and_then(Node::as_array)) else {
                continue;
            };
            let actor = a.get("Gyaml").and_then(Node::text).unwrap_or("");
            for l in links {
                // (a link to a rail the maps do not have is no user of one)
                if let Some(rail) = u64_of(l.get("Dst")).filter(|r| rail_ids.contains(r)) {
                    users.entry(rail).or_default().push((pid, actor));
                }
            }
        }
    }
    let mut o = String::from("[");
    let mut first = true;
    for (layer, d) in &docs {
        for r in d.root.as_ref().and_then(|r| r.get("Rails")).and_then(Node::as_array).map_or(&[][..], Vec::as_slice) {
            let Some(rid) = u64_of(r.get("Hash")) else { continue };
            if !first {
                o.push(',');
            }
            first = false;
            o.push_str("{\"id\":");
            id(&mut o, rid);
            o.push_str(",\"layer\":");
            o.push_str(&json_string(layer.as_bytes()));
            for (key, field) in [("kind", "Gyaml"), ("name", "Name")] {
                let _ = write!(o, ",\"{key}\":");
                match r.get(field).and_then(Node::text) {
                    Some(t) => o.push_str(&json_string(t.as_bytes())),
                    None => o.push_str("null"),
                }
            }
            let closed = matches!(r.get("IsClosed"), Some(Node::Bool(true)));
            let _ = write!(o, ",\"closed\":{closed},\"points\":[");
            for (i, p) in r.get("Points").and_then(Node::as_array).map_or(&[][..], Vec::as_slice).iter().enumerate() {
                if i > 0 {
                    o.push(',');
                }
                o.push_str("{\"id\":");
                match u64_of(p.get("Hash")) {
                    Some(h) => id(&mut o, h),
                    None => o.push_str("null"),
                }
                o.push_str(",\"position\":");
                position(&mut o, p.get("Translate"));
                o.push_str(",\"params\":{");
                let mut n = 0;
                if let Some(pd) = p.as_dict() {
                    for (k, v) in pd.iter() {
                        if matches!(k, b"Hash" | b"Translate" | b"NextDistance" | b"PrevDistance") {
                            continue;
                        }
                        if n > 0 {
                            o.push(',');
                        }
                        n += 1;
                        o.push_str(&json_string(k));
                        o.push(':');
                        value_in(&mut o, v, 1, false);
                    }
                }
                o.push_str("}}");
                if o.len() > RAILS_JSON {
                    break;
                }
            }
            o.push_str("],\"users\":[");
            for (i, (pid, actor)) in users.get(&rid).map_or(&[][..], Vec::as_slice).iter().enumerate() {
                if i > 0 {
                    o.push(',');
                }
                o.push_str("{\"id\":");
                id(&mut o, *pid);
                o.push_str(",\"actor\":");
                o.push_str(&json_string(actor.as_bytes()));
                o.push('}');
                if o.len() > RAILS_JSON {
                    break;
                }
            }
            o.push_str("]}");
            if o.len() > RAILS_JSON {
                return Err(AnswerError::TooLarge(format!("its rails are over {} KiB as JSON", RAILS_JSON >> 10)));
            }
        }
    }
    o.push(']');
    Ok(o)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::byml::Dict;

    fn dict(fields: Vec<(&str, Node)>) -> Node {
        let mut d = Dict::new();
        for (k, v) in fields {
            d.insert(k.as_bytes().to_vec(), v);
        }
        Node::Dict(d)
    }

    fn bytes(root: Node) -> Vec<u8> {
        Document { big_endian: false, version: 7, root: Some(root) }.write().unwrap()
    }

    fn json(s: &str) -> serde_json::Value {
        serde_json::from_str(s).unwrap_or_else(|e| panic!("{e}: {s}"))
    }

    #[test]
    fn names_are_the_flag_hash_of_theirs() {
        assert_eq!(hash_name(4_013_411_249), Some("Action1"));
        assert_eq!(hash_name(1_644_798_398), Some("Wander1"));
        assert_eq!(hash_name(3_710_534_274), Some("Always"));
        assert_eq!(hash_name(1), None);
    }

    #[test]
    fn an_event_settings_name_is_its_files_up_to_the_dot() {
        assert_eq!(
            event_name("Work/Event/EventSetting/Npc_Kokiri_Saria_Child_C0_T.engine__event__EventSettingParam.gyml"),
            "Npc_Kokiri_Saria_Child_C0_T"
        );
        assert_eq!(event_name("Plain"), "Plain");
    }

    #[test]
    fn a_schedule_by_its_states() {
        let action = |ty: u32, hour: Option<u32>, setting: Node| {
            let mut f = vec![
                ("ActionTimeDivision", Node::UInt(3_710_534_274)),
                ("ActionType", Node::UInt(ty)),
                ("Setting", setting),
            ];
            if let Some(h) = hour {
                f.push(("StartTime", Node::UInt(h)));
                f.push(("StartTime_Minutes", Node::UInt(30)));
            }
            dict(f)
        };
        let talk = |ty: &str, name: &str| {
            dict(vec![
                ("$type", Node::string(&format!("game__aischedule__{ty}"))),
                (
                    "EventName",
                    Node::string(&format!("Work/Event/EventSetting/{name}.engine__event__EventSettingParam.gyml")),
                ),
            ])
        };
        let root = dict(vec![
            (
                "DefaultSchedule",
                dict(vec![
                    (
                        "ActionSchedule",
                        Node::Array(vec![action(
                            4_013_411_249,
                            Some(6),
                            dict(vec![("ArrivalAS", Node::string("Act_Read_Tablet"))]),
                        )]),
                    ),
                    ("EventEntry", Node::Array(vec![talk("OnPlayerTalk", "Npc_A_D_T")])),
                ]),
            ),
            (
                "ConditionalSchedule",
                Node::Array(vec![
                    dict(vec![
                        (
                            "ActionSchedule",
                            Node::Array(vec![action(12_345, None, dict(vec![("Emotion", Node::UInt(99))]))]),
                        ),
                        ("ConditionFlag", Node::string("HavePlayedEvent.Dm_X")),
                        ("EventEntry", Node::Array(vec![talk("OnNearPlayer", "Npc_A_C0_N")])),
                    ]),
                    dict(vec![(
                        "ActionSchedule",
                        Node::Array(vec![action(
                            4_013_411_249,
                            Some(7),
                            dict(vec![("Far", Node::Int64(-(1 << 60))), ("Big", Node::UInt64(1 << 60))]),
                        )]),
                    )]),
                ]),
            ),
        ]);
        let j = json(&schedule_json("Component/AIScheduleParam/Npc_A.bgyml", &bytes(root)).unwrap());
        let states = j["states"].as_array().unwrap();
        assert_eq!(states.len(), 3);
        assert!(states[0]["when"].is_null());
        assert_eq!(states[0]["actions"][0]["at"], "06:30");
        assert_eq!(states[0]["actions"][0]["type"], "Action1");
        assert_eq!(states[0]["actions"][0]["division"], "Always");
        assert_eq!(states[0]["actions"][0]["setting"]["ArrivalAS"], "Act_Read_Tablet");
        assert_eq!(states[0]["talk"][0]["on"], "OnPlayerTalk");
        assert_eq!(states[0]["talk"][0]["event"], "Npc_A_D_T");
        assert_eq!(states[1]["when"]["flag"], "HavePlayedEvent.Dm_X");
        assert!(states[1]["actions"][0]["at"].is_null());
        // (a hash no name is known of stays its number)
        assert_eq!(states[1]["actions"][0]["type"], 12_345);
        assert_eq!(states[1]["actions"][0]["setting"]["Emotion"], 99);
        assert_eq!(states[1]["talk"][0]["on"], "OnNearPlayer");
        // (a story's state with no flag is still one: not the default's null)
        assert_eq!(states[2]["when"], serde_json::json!({ "flag": null }));
        // (64 bits past 2^53: a negative one in decimal, an unsigned one as 16 hex digits)
        assert_eq!(states[2]["actions"][0]["setting"]["Far"], "-1152921504606846976");
        assert_eq!(states[2]["actions"][0]["setting"]["Big"], "1000000000000000");
    }

    #[test]
    fn a_schedule_that_is_no_byml_is_refused_as_unreadable_whatever_its_name() {
        // (the class is the error's kind, not a word of its message: this one's file name holds "over")
        let e = schedule_json("Component/AIScheduleParam/Npc_Overworld.bgyml", b"not byml at all").unwrap_err();
        assert!(matches!(e, AnswerError::Unreadable(_)), "{e:?}");
        let e = rails_json(&[("dynamic", b"not byml, a file that is over")]).unwrap_err();
        assert!(matches!(e, AnswerError::Unreadable(_)), "{e:?}");
    }

    #[test]
    fn a_schedule_over_its_limit_is_too_large() {
        let text = Node::string(&"x".repeat(64 << 10));
        let actions = (0..20).map(|_| dict(vec![("Setting", dict(vec![("Text", text.clone())]))])).collect();
        let root = dict(vec![("DefaultSchedule", dict(vec![("ActionSchedule", Node::Array(actions))]))]);
        let e = schedule_json("Npc_A.bgyml", &bytes(root)).unwrap_err();
        assert!(matches!(e, AnswerError::TooLarge(_)), "{e:?}");
    }

    #[test]
    fn rails_with_their_points_and_users() {
        let point = |h: u64, x: f32, extra: Vec<(&str, Node)>| {
            let mut f = vec![
                ("Hash", Node::UInt64(h)),
                ("NextDistance", Node::Float(1.0)),
                ("Translate", Node::Array(vec![Node::Float(x), Node::Float(2.0), Node::Float(3.0)])),
            ];
            f.extend(extra);
            dict(f)
        };
        let rail = dict(vec![
            ("Gyaml", Node::string("Guide")),
            ("Hash", Node::UInt64(0xb727_43f3_0576_1bd5)),
            ("IsClosed", Node::Bool(true)),
            ("Name", Node::string("Guide")),
            ("Points", Node::Array(vec![point(1, 1.5, vec![]), point(2, -4.0, vec![("WaitTime", Node::Float(2.5))])])),
        ]);
        let user = dict(vec![
            ("Gyaml", Node::string("Npc_Walker")),
            ("Hash", Node::UInt64(0x1234)),
            (
                "Rails",
                Node::Array(vec![dict(vec![
                    ("Dst", Node::UInt64(0xb727_43f3_0576_1bd5)),
                    ("Name", Node::string("Reference")),
                ])]),
            ),
        ]);
        let st = bytes(dict(vec![("Actors", Node::Array(vec![])), ("Rails", Node::Array(vec![rail]))]));
        let dy = bytes(dict(vec![("Actors", Node::Array(vec![user]))]));
        let j = json(&rails_json(&[("dynamic", &dy), ("static", &st)]).unwrap());
        let r = &j[0];
        assert_eq!(r["id"], "b72743f305761bd5");
        assert_eq!(r["layer"], "static");
        assert_eq!(r["kind"], "Guide");
        assert_eq!(r["closed"], true);
        assert_eq!(r["points"][0]["id"], "0000000000000001");
        let at: Vec<f64> =
            r["points"][0]["position"].as_array().unwrap().iter().filter_map(serde_json::Value::as_f64).collect();
        assert_eq!(at, [1.5, 2.0, 3.0]);
        assert_eq!(r["points"][0]["params"], serde_json::json!({}));
        assert_eq!(r["points"][1]["params"]["WaitTime"], 2.5);
        assert_eq!(r["users"][0]["id"], "0000000000001234");
        assert_eq!(r["users"][0]["actor"], "Npc_Walker");
    }

    #[test]
    fn rail_points_are_read_as_numbers_and_users_are_of_rails_that_exist() {
        let act = crate::patch::flag_hash(b"Action1");
        let point = |h: u64, at: Node, extra: Vec<(&str, Node)>| {
            let mut f = vec![("Hash", Node::UInt64(h)), ("Translate", at)];
            f.extend(extra);
            dict(f)
        };
        let rail = dict(vec![
            ("Gyaml", Node::string("Guide")),
            ("Hash", Node::UInt64(7)),
            (
                "Points",
                Node::Array(vec![
                    // (three unsigned coordinates are numbers; a number that is a schedule's hash stays a number)
                    point(
                        1,
                        Node::Array(vec![Node::UInt(1), Node::UInt(2), Node::UInt(3)]),
                        vec![("Kind", Node::UInt(act))],
                    ),
                    // (four elements, or one that is no number, is no position)
                    point(
                        2,
                        Node::Array(vec![Node::Float(1.0), Node::Float(2.0), Node::Float(3.0), Node::Float(4.0)]),
                        vec![],
                    ),
                    point(3, Node::Array(vec![Node::Float(1.0), Node::string("x"), Node::Float(3.0)]), vec![]),
                ]),
            ),
        ]);
        let walker = |hash: u64, to: u64| {
            dict(vec![
                ("Gyaml", Node::string("Npc_Walker")),
                ("Hash", Node::UInt64(hash)),
                ("Rails", Node::Array(vec![dict(vec![("Dst", Node::UInt64(to))])])),
            ])
        };
        let st = bytes(dict(vec![
            ("Actors", Node::Array(vec![walker(0x10, 7), walker(0x11, 99)])),
            ("Rails", Node::Array(vec![rail])),
        ]));
        let j = json(&rails_json(&[("static", &st)]).unwrap());
        let r = &j[0];
        assert_eq!(r["points"][0]["position"], serde_json::json!([1.0, 2.0, 3.0]));
        assert_eq!(r["points"][0]["params"]["Kind"], act);
        assert!(r["points"][1]["position"].is_null() && r["points"][2]["position"].is_null());
        let users = r["users"].as_array().unwrap();
        assert_eq!(users.len(), 1, "the walker of a rail the map lacks is no user: {users:?}");
        assert_eq!(users[0]["id"], "0000000000000010");
    }

    /// A check run by hand on the player's own game's files (nothing of the game is in the repository): with
    /// `LONGSHOT_NPC_DATA` naming a folder holding the decompressed `Component/AIScheduleParam/` and `Banc/KokiriForest/`
    /// files, `cargo test -p content --lib -- --ignored the_players`. Each schedule reads with its default state first and
    /// every action's hour as `HH:MM`; the map's rails each have points, and each user a 16-digit id.
    #[test]
    #[ignore = "the player's own files: LONGSHOT_NPC_DATA=<folder> cargo test -p content --lib -- --ignored the_players"]
    fn the_players_files() {
        let dir = std::env::var("LONGSHOT_NPC_DATA").expect("LONGSHOT_NPC_DATA names the folder of the game's files");
        let dir = std::path::Path::new(&dir);
        for name in ["Npc_Kokiri_Saria_Child", "Npc_Kokiri_002_Child"] {
            let p = dir.join(format!("Component/AIScheduleParam/{name}.game__component__AIScheduleParam.bgyml"));
            let b = std::fs::read(&p).unwrap_or_else(|e| panic!("{}: {e}", p.display()));
            let j = json(&schedule_json(&p.display().to_string(), &b).unwrap());
            let states = j["states"].as_array().unwrap();
            assert!(!states.is_empty() && states[0]["when"].is_null(), "{name}: its default state first");
            for s in states {
                for a in s["actions"].as_array().unwrap() {
                    assert!(a["at"].is_null() || a["at"].as_str().is_some_and(|t| t.len() == 5), "{name}: {a}");
                }
            }
        }
        let st = std::fs::read(dir.join("Banc/KokiriForest/KokiriForest_Child_Static.bcett.byml")).unwrap();
        let dy = std::fs::read(dir.join("Banc/KokiriForest/KokiriForest_Child_Dynamic.bcett.byml")).unwrap();
        let j = json(&rails_json(&[("dynamic", &dy), ("static", &st)]).unwrap());
        let rails = j.as_array().unwrap();
        assert!(!rails.is_empty(), "the map has rails");
        for r in rails {
            assert!(!r["points"].as_array().unwrap().is_empty(), "{}", r["id"]);
            for u in r["users"].as_array().unwrap() {
                assert_eq!(u["id"].as_str().map(str::len), Some(16), "{u}");
            }
        }
    }
}
