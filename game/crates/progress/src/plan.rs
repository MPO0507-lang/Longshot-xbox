//! A group's state from the flags' values, and the changes that make it done or not done.
//!
//! Done, a group's chapters go to the step it ends at (not back from a later one), its kept switches are set, the
//! chests that matter to the story are opened (and the key items they give given), the overworld's chests that give one
//! of its rewards opened, and its rewards given. Not done, the same are undone: its chapters back to the step an earlier
//! group of theirs ends at (not on from an earlier one). The chapters that wait for one of its chapters follow, as the
//! game's own end of a chapter moves them, and so does the Three Spiritual Stones' step.

use crate::catalog::Catalog;

/// A group's state.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum GroupState {
    /// Nothing of it done.
    NotDone,
    /// Some of it.
    Part,
    /// All of it.
    Done,
}

impl GroupState {
    /// Its number for the page: 0 not done, 1 part done, 2 done.
    #[must_use]
    pub fn number(self) -> u8 {
        match self {
            GroupState::NotDone => 0,
            GroupState::Part => 1,
            GroupState::Done => 2,
        }
    }
}

/// One change to the game.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Change {
    /// A flag (by its index in [`Catalog::flags`]) to a value: a switch's 0 or 1, a count, an Enum's value's hash.
    Flag {
        /// The flag.
        flag: usize,
        /// Its value.
        value: i64,
    },
    /// One of the Inventory editor's items had or not.
    Item {
        /// Its name (`game_core::travel::INVENTORY_ITEMS`').
        item: String,
        /// Had (else taken).
        have: bool,
    },
}

/// The flags' values as read: a flag's by its index, `None` when not known.
pub trait Values {
    /// Flag `flag`'s value.
    fn get(&self, flag: usize) -> Option<i64>;
}

impl<F: Fn(usize) -> Option<i64>> Values for F {
    fn get(&self, flag: usize) -> Option<i64> {
        self(flag)
    }
}

/// A plan's values: the read ones, with the plan's own changes over them (a next change plans from it).
struct Planned<'a> {
    read: &'a dyn Values,
    set: Vec<(usize, i64)>,
}

impl Planned<'_> {
    fn get(&self, flag: usize) -> Option<i64> {
        self.set.iter().rev().find(|(f, _)| *f == flag).map(|&(_, v)| v).or_else(|| self.read.get(flag))
    }
}

/// A chapter's step as read (its index among its steps).
fn step_now(cat: &Catalog, chapter: usize, v: &dyn Fn(usize) -> Option<i64>) -> Option<usize> {
    let flag = cat.chapters.get(chapter)?.flag;
    cat.step_of(chapter, v(flag)?)
}

/// Whether a chapter is at its last step.
fn complete(cat: &Catalog, chapter: usize, v: &dyn Fn(usize) -> Option<i64>) -> bool {
    let last = cat.chapters.get(chapter).map_or(0, |c| c.steps.len().saturating_sub(1));
    step_now(cat, chapter, v) == Some(last)
}

/// The Three Spiritual Stones' step between Step02 and Step03 as the stones' chapters say, given its step now `s`;
/// `None` outside them.
fn stones_step(cat: &Catalog, s: usize, v: &dyn Fn(usize) -> Option<i64>) -> Option<usize> {
    let st = cat.stones.as_ref()?;
    if s < st.step02 || s > st.step03 {
        return None;
    }
    let (fire, water) = (complete(cat, st.fire, v), complete(cat, st.water, v));
    Some(match (fire, water) {
        (true, true) => st.step03,
        (true, false) if Some(s) == st.srep211 => s,
        (true, false) => st.step21.unwrap_or(s),
        (false, true) => st.step22.unwrap_or(s),
        (false, false) => st.step02,
    })
}

/// Where a chapter not done rests, from `from`: the stones' step for the Door of Time between them, its `Ready` when it
/// is at `NotReady`'s and the chapter it waits for is complete (the game has moved it on).
fn rest_step(cat: &Catalog, chapter: usize, from: usize, v: &dyn Fn(usize) -> Option<i64>) -> usize {
    if cat.stones.as_ref().is_some_and(|s| s.door == chapter)
        && let Some(s) = stones_step(cat, from, v)
    {
        return s;
    }
    if from == 0
        && let Some(d) = cat.depends.iter().find(|d| d.chapter == chapter && complete(cat, d.on, v))
    {
        return d.ready;
    }
    from
}

/// Group `g`'s state from the values read: done when all of its chapters, switches and chests that matter are as done
/// has them, not done when none is, `None` while none of them is known.
#[must_use]
pub fn state(cat: &Catalog, g: usize, values: &dyn Values) -> Option<GroupState> {
    let group = cat.groups.get(g)?;
    let v = |f: usize| values.get(f);
    let (mut done, mut none, mut any) = (true, true, false);
    for s in &group.steps {
        let Some(now) = step_now(cat, s.chapter, &v) else { continue };
        any = true;
        done &= now >= s.to;
        none &= now <= rest_step(cat, s.chapter, s.from, &v);
    }
    let chests = group.chests.iter().filter_map(|&c| cat.chests.get(c)).filter(|c| c.matters).map(|c| c.flag);
    for f in group.flags.iter().copied().chain(chests) {
        let Some(x) = v(f) else { continue };
        any = true;
        done &= x != 0;
        none &= x == 0;
    }
    any.then_some(if done {
        GroupState::Done
    } else if none {
        GroupState::NotDone
    } else {
        GroupState::Part
    })
}

/// The changes that make group `g` done (or not done), from the values read: each flag only where it changes, the
/// items always (the editor gives what Link has not and takes what he has; one he has already is left).
#[must_use]
pub fn plan(cat: &Catalog, g: usize, done: bool, values: &dyn Values) -> Vec<Change> {
    let Some(group) = cat.groups.get(g) else { return Vec::new() };
    let mut p = Planned { read: values, set: Vec::new() };
    let mut items = Vec::new();
    let want = |p: &mut Planned<'_>, flag: usize, value: i64| {
        if p.get(flag) != Some(value) {
            p.set.push((flag, value));
        }
    };
    let hash_of = |chapter: usize, step: usize| -> Option<i64> {
        cat.chapters.get(chapter)?.steps.get(step).map(|s| i64::from(s.hash))
    };
    for s in &group.steps {
        let Some(ch) = cat.chapters.get(s.chapter) else { continue };
        let now = {
            let v = |f: usize| p.get(f);
            step_now(cat, s.chapter, &v)
        };
        let mut target =
            if done { now.map_or(s.to, |n| n.max(s.to)) } else { now.filter(|&n| n < s.from).unwrap_or(s.from) };
        if !done {
            let v = |f: usize| p.get(f);
            target = rest_step(cat, s.chapter, target, &v);
        }
        if let Some(h) = hash_of(s.chapter, target) {
            want(&mut p, ch.flag, h);
        }
        // the chapters that wait for this one: on to Ready when it is complete, back to NotReady from Ready when not (as
        // the game's own end of a chapter does; one further on is left as it is)
        let is_complete = target + 1 == ch.steps.len();
        for d in cat.depends.iter().filter(|d| d.on == s.chapter) {
            let ds = {
                let v = |f: usize| p.get(f);
                step_now(cat, d.chapter, &v)
            };
            let Some(flag) = cat.chapters.get(d.chapter).map(|c| c.flag) else { continue };
            if is_complete && ds == Some(0) {
                if let Some(h) = hash_of(d.chapter, d.ready) {
                    want(&mut p, flag, h);
                }
            } else if !is_complete
                && ds == Some(d.ready)
                && let Some(h) = hash_of(d.chapter, 0)
            {
                want(&mut p, flag, h);
            }
        }
    }
    let to = i64::from(done);
    for &f in &group.flags {
        want(&mut p, f, to);
    }
    for c in group.chests.iter().filter_map(|&c| cat.chests.get(c)).filter(|c| c.matters) {
        want(&mut p, c.flag, to);
        if let Some(k) = &c.key {
            items.push(Change::Item { item: k.clone(), have: done });
        }
    }
    for c in group.opens.iter().filter_map(|&c| cat.chests.get(c)) {
        want(&mut p, c.flag, to);
    }
    for r in &group.rewards {
        items.push(Change::Item { item: r.clone(), have: done });
    }
    // the Three Spiritual Stones after the stones' chapters changed (the game's: a stone's end moves it on)
    if let Some(st) = &cat.stones
        && let Some(door) = cat.chapters.get(st.door)
    {
        let v = |f: usize| p.get(f);
        if let Some(now) = step_now(cat, st.door, &v)
            && let Some(t) = stones_step(cat, now, &v).filter(|&t| t != now)
            && let Some(h) = hash_of(st.door, t)
        {
            let flag = door.flag;
            want(&mut p, flag, h);
        }
    }
    // (in the order planned: a flag planned twice takes its last value, made last)
    let mut out: Vec<Change> = p.set.into_iter().map(|(flag, value)| Change::Flag { flag, value }).collect();
    out.extend(items);
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::catalog::{Chapter, Chest, Depend, Flag, Group, GroupStep, Kind, Step, Stones};
    use crate::hash;
    use std::collections::HashMap;

    fn chapter(flag: usize, steps: &[&str]) -> Chapter {
        Chapter {
            flag,
            title: String::new(),
            steps: steps
                .iter()
                .map(|s| Step { name: (*s).into(), hash: hash(s.as_bytes()), done: String::new(), next: String::new() })
                .collect(),
        }
    }

    fn flag(name: &str, kind: Kind) -> Flag {
        Flag { key: u64::from(hash(name.as_bytes())), kind, name: name.into(), ..Flag::default() }
    }

    fn h(s: &str) -> i64 {
        i64::from(hash(s.as_bytes()))
    }

    /// Two chapters (the forest's and the fire's, which waits for it), a group for each, a switch and two chests of the
    /// forest's, one that matters and gives the bow.
    fn catalog() -> Catalog {
        let steps: &[&str] = &["NotReady", "Ready", "Step01", "Complete"];
        Catalog {
            flags: vec![
                flag("Step_SageOfForest", Kind::Enum),
                flag("Step_SageOfFire", Kind::Enum),
                flag("ForestTemple_Door", Kind::Bool),
                flag("IsTreasureBoxOpen.1", Kind::Bool),
                flag("IsTreasureBoxOpen.2", Kind::Bool),
            ],
            chapters: vec![chapter(0, steps), chapter(1, steps)],
            groups: vec![
                Group {
                    key: "forest".into(),
                    label: "Forest".into(),
                    name: String::new(),
                    side: false,
                    steps: vec![GroupStep { chapter: 0, to: 3, from: 0 }],
                    flags: vec![2],
                    chests: vec![0, 1],
                    opens: vec![],
                    rewards: vec!["Item_Hookshot".into()],
                    shown: vec![],
                },
                Group {
                    key: "fire".into(),
                    label: "Fire".into(),
                    name: String::new(),
                    side: false,
                    steps: vec![GroupStep { chapter: 1, to: 3, from: 0 }],
                    flags: vec![],
                    chests: vec![],
                    opens: vec![],
                    rewards: vec![],
                    shown: vec![],
                },
            ],
            chests: vec![
                Chest {
                    flag: 3,
                    item: "Item_Range_Bow".into(),
                    area: "ForestTemple".into(),
                    key: Some("Weapon_Range_Bow".into()),
                    matters: true,
                    gives: Vec::new(),
                },
                Chest {
                    flag: 4,
                    item: "Item_Rupee_Red".into(),
                    area: "ForestTemple".into(),
                    key: None,
                    matters: false,
                    gives: Vec::new(),
                },
            ],
            depends: vec![Depend { chapter: 1, on: 0, ready: 1 }],
            ..Catalog::default()
        }
    }

    fn values(v: &[(usize, i64)]) -> HashMap<usize, i64> {
        v.iter().copied().collect()
    }

    #[test]
    fn a_group_done_sets_its_chapter_switches_chests_and_items_and_moves_who_waits() {
        let cat = catalog();
        let read = values(&[(0, h("NotReady")), (1, h("NotReady")), (2, 0), (3, 0), (4, 0)]);
        let v = |f: usize| read.get(&f).copied();
        assert_eq!(state(&cat, 0, &v), Some(GroupState::NotDone));
        let p = plan(&cat, 0, true, &v);
        assert_eq!(
            p,
            vec![
                Change::Flag { flag: 0, value: h("Complete") },
                Change::Flag { flag: 1, value: h("Ready") },
                Change::Flag { flag: 2, value: 1 },
                Change::Flag { flag: 3, value: 1 },
                Change::Item { item: "Weapon_Range_Bow".into(), have: true },
                Change::Item { item: "Item_Hookshot".into(), have: true },
            ]
        );
        assert!(!p.iter().any(|c| matches!(c, Change::Flag { flag: 4, .. })), "a rupee chest is left");
    }

    #[test]
    fn undone_it_goes_back_and_who_waits_at_ready_goes_back_too() {
        let cat = catalog();
        let read = values(&[(0, h("Complete")), (1, h("Ready")), (2, 1), (3, 1), (4, 1)]);
        let v = |f: usize| read.get(&f).copied();
        assert_eq!(state(&cat, 0, &v), Some(GroupState::Done));
        let p = plan(&cat, 0, false, &v);
        assert_eq!(
            p[..4],
            [
                Change::Flag { flag: 0, value: h("NotReady") },
                Change::Flag { flag: 1, value: h("NotReady") },
                Change::Flag { flag: 2, value: 0 },
                Change::Flag { flag: 3, value: 0 },
            ]
        );
        let part = values(&[(0, h("Complete")), (2, 0)]);
        let v = |f: usize| part.get(&f).copied();
        assert_eq!(state(&cat, 0, &v), Some(GroupState::Part));
    }

    #[test]
    fn a_chapter_further_on_is_not_moved_back_by_done_nor_on_by_undone() {
        let cat = catalog();
        let read = values(&[(0, h("Complete")), (1, h("Step01"))]);
        let v = |f: usize| read.get(&f).copied();
        assert!(plan(&cat, 0, true, &v).iter().all(|c| !matches!(c, Change::Flag { flag: 0 | 1, .. })));
        // (the fire's undone rests at Ready: the forest it waits for is complete)
        let p = plan(&cat, 1, false, &v);
        assert_eq!(p, vec![Change::Flag { flag: 1, value: h("Ready") }]);
    }

    #[test]
    fn the_stones_move_the_door_of_time_between_step02_and_step03() {
        let steps: &[&str] = &["NotReady", "Ready", "Step01", "Step02", "Step2_1", "Srep2_1_1", "Step2_2", "Step03"];
        let mut cat = catalog();
        cat.flags.push(flag("Step_DoorOfTime", Kind::Enum));
        cat.chapters.push(chapter(5, steps));
        cat.stones = Some(Stones {
            door: 2,
            fire: 0,
            water: 1,
            step02: 3,
            step21: Some(4),
            srep211: Some(5),
            step22: Some(6),
            step03: 7,
        });
        cat.depends.clear();
        let read = values(&[(0, h("NotReady")), (1, h("Complete")), (5, h("Step02"))]);
        let v = |f: usize| read.get(&f).copied();
        let p = plan(&cat, 0, true, &v);
        assert!(p.contains(&Change::Flag { flag: 5, value: h("Step03") }), "both stones: Step03 ({p:?})");
        let read = values(&[(0, h("NotReady")), (1, h("NotReady")), (5, h("Step02"))]);
        let v = |f: usize| read.get(&f).copied();
        let p = plan(&cat, 1, true, &v);
        assert!(p.contains(&Change::Flag { flag: 5, value: h("Step2_2") }), "the Zora Sapphire's alone ({p:?})");
    }
}
