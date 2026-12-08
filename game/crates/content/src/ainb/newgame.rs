//! A new game's first map: the game's root sequence changed so that a new game loads a mod's map in place of Kokiri
//! Forest (`content.map`'s `newGame`).
//!
//! The game's root sequence (`Sequence/FormalSequence.root.ainb`) gives its title module (node `Title.module`) the
//! input `FirstBancParam`, a constant: the map's parameter file (`Work/Banc/GameBancParam/<map>...gyml`), which the
//! title hands down (`NormalTitle.module`, then `Opening.module`) to the map change of the opening
//! (`Sequence/Opening.module.ainb`, node `ChangeBanc.module`, its input `BancParam`). It is a constant string input of
//! a named node: [`Ainb::change`]'s `input`, so a graph of another shape is refused untouched. Read from the game's
//! graphs and confirmed by game runs (a new game opened in a mod's map, its opening's events skipped).
//!
//! Where Link arrives is the game's pick: the map's first arrival point by name, in the runs. The opening map change's
//! `OverrideTraverseStartPosName` (empty in the game) did not change it when set. Nor is the camera handed back: with
//! the opening's events skipped, its event camera stayed (in one map; a run in another framed Link).
//!
//! A new game that begins at one of the map's arrival points ([`arrival`]): the opening's map change
//! (`Sequence/Opening.module.ainb`, node `ChangeBanc.module`) puts Link at the point's place (its
//! `IsOverrideTraverseBasePos` and `OverrideTraversePos`, as its cancelled sleep's turn `OverrideCancelSleepRot`: the
//! game's opening wakes Link in his bed), and the event the map plays as it opens (node
//! `SeqOneShotSetNonStructGameDataEventName`, the game data `Sequence_ReservedBootEventName`: the game's own opening,
//! `Opening_Introduction`) is the one a travel's arrival plays, `Dm_SY_BancChangeArrive`, whose end hands Link his
//! own camera: the new game opens at the point, as a travel there would, with no travel after.

use super::{Ainb, AinbError};
use crate::json;

/// The game's root sequence, whose title module takes the first map.
pub const ROOT: &str = "Sequence/FormalSequence.root.ainb";

/// The game's opening, whose map change opens the first map.
pub const OPENING: &str = "Sequence/Opening.module.ainb";

/// The event a travel's arrival plays as its map opens: it ends with the player's own camera.
pub const ARRIVAL_EVENT: &str = "Dm_SY_BancChangeArrive";

/// Constant inputs of named nodes set: each `(node, input, value)`, the value as JSON (a string's quoted).
fn set_all(file: &[u8], inputs: &[(&str, &str, serde_json::Value)]) -> Result<Vec<u8>, AinbError> {
    let mut a = Ainb::read(file)?;
    for (node, input, value) in inputs {
        let op = serde_json::json!({"op": "input", "node": node, "name": input, "value": value}).to_string();
        let op = json::parse(op.as_bytes()).map_err(|_| AinbError::BadOp)?;
        a.change(&op)?;
    }
    Ok(a.into_bytes())
}

/// A constant string input of a named node set.
fn set(file: &[u8], node: &str, input: &str, value: &str) -> Result<Vec<u8>, AinbError> {
    set_all(file, &[(node, input, serde_json::Value::from(value))])
}

/// The root sequence (`ROOT`) with `map` (a map's game name) as a new game's first map.
pub fn first_map(root: &[u8], map: &str) -> Result<Vec<u8>, AinbError> {
    let param = format!("Work/Banc/GameBancParam/{map}.game__banc__GameBancParam.gyml");
    set(root, "Title.module", "FirstBancParam", &param)
}

/// The opening (`OPENING`) of a new game that begins at an arrival point: Link put at `at` (the map's metres),
/// turned `turn` (radians about the up axis, as the point's `Rot`), the map opening with the travel's arrival event.
pub fn arrival(opening: &[u8], at: [f64; 3], turn: f64) -> Result<Vec<u8>, AinbError> {
    let place = set_all(
        opening,
        &[
            ("ChangeBanc.module", "IsOverrideTraverseBasePos", serde_json::json!(true)),
            ("ChangeBanc.module", "OverrideTraversePos", serde_json::json!(at)),
            ("ChangeBanc.module", "IsOverrideCancelSleepRot", serde_json::json!(true)),
            ("ChangeBanc.module", "OverrideCancelSleepRot", serde_json::json!([0.0, turn, 0.0])),
        ],
    )?;
    boot_event(&place, ARRIVAL_EVENT)
}

/// The opening with `event` as the one its map plays as it opens.
fn boot_event(opening: &[u8], event: &str) -> Result<Vec<u8>, AinbError> {
    set(opening, "SeqOneShotSetNonStructGameDataEventName", "EventName", event)
}

#[cfg(test)]
mod tests {
    use super::super::tests::sample_with;
    use super::*;

    /// A changed graph's node 1 string input, as the reader shows it.
    fn input_of(file: &[u8], name: &str) -> String {
        let shown = Ainb::read(file).expect("read").to_json().expect("shown");
        let v = json::parse(shown.as_bytes()).expect("json");
        let node = &v.get("nodes").and_then(Json::as_array).expect("nodes")[1];
        let inputs = node.get("inputs").and_then(Json::as_array).expect("inputs");
        let i = inputs.iter().find(|i| i.get("name").and_then(Json::as_str) == Some(name)).expect("the input");
        i.get("value").and_then(Json::as_str).expect("a string").to_owned()
    }

    use crate::json::Json;

    #[test]
    fn the_root_sequence_gives_the_title_the_maps_parameter_file() {
        let root = sample_with(["Root.Start", "Title.module"], "FirstBancParam", false);
        let out = first_map(&root, "M1a2b3c4d_Hollow").expect("changed");
        assert_eq!(
            input_of(&out, "FirstBancParam"),
            "Work/Banc/GameBancParam/M1a2b3c4d_Hollow.game__banc__GameBancParam.gyml"
        );
        assert_eq!(Ainb::read(&out).expect("read").node_count(), 2, "nothing else of it");
    }

    #[test]
    fn the_opening_opens_its_map_with_a_travel_s_arrival() {
        let opening = sample_with(["Seq", "SeqOneShotSetNonStructGameDataEventName"], "EventName", false);
        let out = boot_event(&opening, ARRIVAL_EVENT).expect("changed");
        assert_eq!(input_of(&out, "EventName"), "Dm_SY_BancChangeArrive");
        // (a graph with no map change of the opening's: refused, untouched)
        assert!(arrival(&opening, [0.0, 100.0, 24.0], 0.0).is_err());
    }

    #[test]
    fn a_graph_of_another_shape_is_refused() {
        let other = sample_with(["Seq", "Leaf"], "FirstBancParam", false);
        assert!(first_map(&other, "M_Hollow").is_err(), "no Title.module");
        let fed = sample_with(["Seq", "Title.module"], "FirstBancParam", true);
        assert!(first_map(&fed, "M_Hollow").is_err(), "its input fed by another node: the value unused");
        assert!(first_map(b"not a graph", "M_Hollow").is_err());
    }
}
