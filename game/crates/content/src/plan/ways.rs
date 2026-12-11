//! What a mod's exits and entrances would do wrong in the game, said as its outputs are made (the log's `content:` lines):
//! nothing here stops them.

use super::outputs::numbers;
use super::{Content, Decl, Kind};
use crate::json::Json;

/// Entrances always there that may be near each other (the game holds about five of them, its own counted).
const ALWAYS: usize = 4;
/// How near that is, in the map's units.
const NEAR: f64 = 60.0;

fn far(a: [f64; 3], b: [f64; 3]) -> f64 {
    (0..3).map(|k| (a[k] - b[k]).powi(2)).sum::<f64>().sqrt()
}

/// Where a declaration of a position is.
fn at(e: &Decl) -> [f64; 3] {
    numbers(e.json.get("position"), 1.0, 0.0)
}

impl Content {
    /// Exits that would take Link again as he arrives, and entrances too many to be there at once.
    #[must_use]
    pub fn way_notes(&self) -> Vec<String> {
        let mut out = Vec::new();
        let entrances: Vec<&Decl> = self.decls.iter().filter(|e| e.kind == Kind::Entrance).collect();
        for (exit, e) in self.exits().zip(self.decls.iter().filter(|e| e.kind == Kind::Exit)) {
            for x in &entrances {
                let there = self
                    .arrival(&x.id)
                    .is_some_and(|a| exit.maps.iter().flatten().any(|m| a.maps.iter().flatten().any(|n| n == m)));
                if there && exit.holds(at(x)) {
                    out.push(format!(
                        "content.exit {}: the entrance {} is inside its box: Link arrives in it, and it takes him only once \
                         he has stepped out of it and in again",
                        e.id, x.id
                    ));
                }
            }
        }
        let always: Vec<&&Decl> =
            entrances.iter().filter(|e| e.json.get("always") == Some(&Json::Bool(true))).collect();
        // (in one map of the game's: a child's and an adult's entrance of one map are never there together)
        let maps = |e: &Decl| self.arrival(&e.id).map(|a| a.maps).unwrap_or_default();
        let shared = |a: &Decl, b: &Decl| maps(a).iter().flatten().any(|m| maps(b).iter().flatten().any(|n| n == m));
        for e in &always {
            let near = always.iter().filter(|x| shared(x, e) && far(at(x), at(e)) <= NEAR).count();
            if near > ALWAYS {
                out.push(format!(
                    "content.entrance {}: {near} entrances that are always there are within {NEAR:.0} of it: the game \
                     holds about five, its own counted, and an arrival at a later one never starts",
                    e.id
                ));
                break;
            }
        }
        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_exit_over_its_entrance_and_too_many_entrances_are_said() {
        let mut c = Content::new("a/b", "");
        let mut add = |kind: &str, def: &str| c.declare(kind, def.as_bytes()).unwrap();
        let gate = add("entrance", r#"{"id": "Gate", "map": "M", "age": "child", "position": [5, 1, 0]}"#);
        add(
            "exit",
            &format!(
                r#"{{"id": "Out", "map": "M", "age": "child", "center": [5, 1, 0], "size": [4, 4, 4], "to": "{gate}"}}"#
            ),
        );
        for n in 0..5 {
            add(
                "entrance",
                &format!(r#"{{"id": "E{n}", "map": "M", "age": "adult", "position": [{n}, 0, 0], "always": true}}"#),
            );
        }
        // (four of the other age beside them, out of the exit's box: not counted with them)
        for n in 0..4 {
            add(
                "entrance",
                &format!(r#"{{"id": "C{n}", "map": "M", "age": "child", "position": [{n}, 0, 10], "always": true}}"#),
            );
        }
        let said = c.way_notes();
        assert_eq!(said.len(), 2, "{said:#?}");
        assert!(said[0].contains("the entrance Gate is inside its box"), "{}", said[0]);
        assert!(said[1].contains("5 entrances that are always there"), "{}", said[1]);
    }
}
