//! A group's state from the flags' values, and the changes that make it done or not done.
//!
//! Done, a group's chapters go to the step it ends at (not back from a later one), its kept switches are set, the
//! chests that matter to the story are opened, the overworld's chests that give one of its rewards opened, and its
//! rewards given. Not done, the same are undone: its chapters back to the step an earlier group of theirs ends at (not
//! on from an earlier one). The chapters that wait for one of its chapters follow, as the game's own end of a chapter
//! moves them, and so does the Three Spiritual Stones' step.
//!
//! **Gifts.** Every switch a plan or a row's edit changes gives what it stands for (ticked) or takes it back (unticked),
//! the same way for both ([`gifts_of`]): a chest's content, a prize, a Gold Skulltula's token, a piece of heart. A
//! group's own rewards come after, but for one a chest or a prize of the plan gives already; a counted one (a bottle)
//! only as the group crosses Done (given as it becomes done, taken back as a done group is undone), so asking again
//! gives nothing more.

use crate::catalog::{Catalog, Collectible, Gift, Kind};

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
    /// A gift given (else taken back).
    Gift {
        /// The gift.
        gift: Gift,
        /// Given (else taken back).
        give: bool,
    },
}

/// The bottle, the one reward that is counted (a group's reward given twice would be a second bottle).
pub const BOTTLE: &str = "Item_Bottle";

/// What flag `i`'s switch stands for, given as it is set and taken back as it is cleared: its chest's content, its
/// prize's, a Gold Skulltula's token, a piece of heart. Empty for anything else.
#[must_use]
pub fn gifts_of(cat: &Catalog, i: usize) -> Vec<Gift> {
    if !matches!(cat.flags.get(i).map(|f| f.kind), Some(Kind::Bool | Kind::Bool64)) {
        return Vec::new();
    }
    if let Some(c) = cat.chests.iter().find(|c| c.flag == i) {
        return c.gives.clone();
    }
    if let Some(p) = cat.prizes.iter().find(|p| p.flag == i) {
        return p.gives.clone();
    }
    let placed = cat.areas.iter().flat_map(|a| &a.placed).find(|p| p.flag == i);
    match placed.map(|p| p.kind) {
        Some(Collectible::Skulltula) => vec![Gift::Count { item: "Item_Token_Gold".into(), n: 1 }],
        Some(Collectible::Heart) => vec![Gift::HeartPiece],
        None => Vec::new(),
    }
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

/// The changes that make group `g` done (or not done), from the values read: each flag only where it changes, with
/// what it stands for ([`gifts_of`]); then the group's rewards, but for one those gifts hold already, and a counted one
/// only as the group crosses Done (the editor gives an item Link has not and takes one he has; one as wanted is left).
#[must_use]
pub fn plan(cat: &Catalog, g: usize, done: bool, values: &dyn Values) -> Vec<Change> {
    let Some(group) = cat.groups.get(g) else { return Vec::new() };
    let before = state(cat, g, values);
    let mut p = Planned { read: values, set: Vec::new() };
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
    }
    for c in group.opens.iter().filter_map(|&c| cat.chests.get(c)) {
        want(&mut p, c.flag, to);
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
    let mut set: Vec<(usize, i64)> = Vec::new();
    for (flag, value) in p.set {
        set.retain(|&(f, _)| f != flag);
        set.push((flag, value));
    }
    let mut out: Vec<Change> = set.iter().map(|&(flag, value)| Change::Flag { flag, value }).collect();
    // (what each switch changed stands for: the same gifts as its row's edit)
    let mut gifts: Vec<Change> = Vec::new();
    for &(flag, value) in &set {
        let was = values.get(flag);
        if was.is_some_and(|w| (w != 0) == (value != 0)) {
            continue;
        }
        gifts.extend(gifts_of(cat, flag).into_iter().map(|gift| Change::Gift { gift, give: value != 0 }));
    }
    let given = |item: &str, gifts: &[Change]| {
        gifts.iter().any(|c| matches!(c, Change::Gift { gift: Gift::Have { item: i }, .. } if i == item))
    };
    let crosses = if done { before != Some(GroupState::Done) } else { before == Some(GroupState::Done) };
    for r in &group.rewards {
        if given(r, &gifts) || (r == BOTTLE && !crosses) {
            continue;
        }
        gifts.push(Change::Gift { gift: Gift::Have { item: r.clone() }, give: done });
    }
    out.extend(gifts);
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
                    gives: vec![Gift::Have { item: "Weapon_Range_Bow".into() }],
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
                Change::Gift { gift: Gift::Have { item: "Weapon_Range_Bow".into() }, give: true },
                Change::Gift { gift: Gift::Have { item: "Item_Hookshot".into() }, give: true },
            ]
        );
        assert!(!p.iter().any(|c| matches!(c, Change::Flag { flag: 4, .. })), "a rupee chest is left");
    }

    #[test]
    fn a_whole_part_gives_what_its_switches_stand_for_and_a_bottle_only_as_it_crosses_done() {
        let mut cat = catalog();
        let scale = Gift::Upgrade { items: vec!["Item_Scale_Silver".into(), "Item_Scale_Gold".into()] };
        cat.prizes.push(crate::catalog::Prize { flag: 2, gives: vec![scale.clone()] });
        cat.groups[0].rewards.push(BOTTLE.into());
        let bottle = |give| Change::Gift { gift: Gift::Have { item: BOTTLE.into() }, give };
        let prize = |give| Change::Gift { gift: scale.clone(), give };
        let read = values(&[(0, h("NotReady")), (1, h("NotReady")), (2, 0), (3, 0), (4, 0)]);
        let v = |f: usize| read.get(&f).copied();
        let p = plan(&cat, 0, true, &v);
        assert!(p.contains(&prize(true)), "the prize's switch set gives its prize, as its row does ({p:?})");
        assert_eq!(p.iter().filter(|c| **c == bottle(true)).count(), 1, "the bottle, once");
        // (done already: asked again, neither the prize nor a second bottle)
        let read = values(&[(0, h("Complete")), (1, h("Ready")), (2, 1), (3, 1), (4, 1)]);
        let v = |f: usize| read.get(&f).copied();
        let p = plan(&cat, 0, true, &v);
        assert!(!p.contains(&prize(true)) && !p.contains(&bottle(true)), "{p:?}");
        // (undone from done: the prize and the bottle taken back)
        let p = plan(&cat, 0, false, &v);
        assert!(p.contains(&prize(false)) && p.contains(&bottle(false)), "{p:?}");
        // (undone from part done: no bottle taken, one the group never gave)
        let read = values(&[(0, h("Complete")), (1, h("Ready")), (2, 0), (3, 1), (4, 1)]);
        let v = |f: usize| read.get(&f).copied();
        assert_eq!(state(&cat, 0, &v), Some(GroupState::Part));
        assert!(!plan(&cat, 0, false, &v).contains(&bottle(false)));
    }

    #[test]
    fn a_reward_a_chest_of_the_plan_gives_is_given_once() {
        let mut cat = catalog();
        cat.groups[0].rewards.push("Weapon_Range_Bow".into());
        let read = values(&[(0, h("NotReady")), (1, h("NotReady")), (2, 0), (3, 0), (4, 0)]);
        let v = |f: usize| read.get(&f).copied();
        let p = plan(&cat, 0, true, &v);
        let bows = p
            .iter()
            .filter(|c| matches!(c, Change::Gift { gift: Gift::Have { item }, .. } if item == "Weapon_Range_Bow"));
        assert_eq!(bows.count(), 1, "{p:?}");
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
