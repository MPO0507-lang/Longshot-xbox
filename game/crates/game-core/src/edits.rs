//! The Progress pages' edits: a flag's (or a whole part's flags') new values and the gifts that go with them, made
//! together at one of Link's updates, against the save and the inventory as they are then, and the outcome told back.
//!
//! The pages run on the script's thread, which sees the inventory as last read (up to a quarter of a second old) and
//! cannot make a pouch change. An edit is queued there ([`queue`]) and made at Link's next update
//! (`debug::Tools::update`, [`apply_next`]): its gifts resolved on the inventory then (a toggle only when the item is
//! held or not as wanted, an upgrade's next size from the sizes held then), then its flags written and its gifts made,
//! or none of them when the edit cannot be made (another save, no inventory, the Debug tools gone off: [`Outcome`]).
//! What came of each edit is kept for the pages to read ([`take_outcomes`]).

use std::collections::VecDeque;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Mutex, MutexGuard, PoisonError};

use guest::GuestCtx;
use host_sys::log;

use crate::flags::{Bool64Cursor, FlagKind, GameData};
use crate::travel;

/// A flag's new value.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Write {
    /// A Bool set or cleared.
    Bool {
        /// Its name's hash.
        hash: u32,
        /// Set (else cleared).
        on: bool,
    },
    /// An Enum to a value (its name's hash).
    Enum {
        /// Its name's hash.
        hash: u32,
        /// The value.
        value: u32,
    },
    /// An Int to a value, through the game's adder from its value then.
    IntTo {
        /// Its name's hash.
        hash: u32,
        /// The value.
        value: i32,
    },
    /// An Int added to (taken from when negative, never below 0).
    IntAdd {
        /// Its name's hash.
        hash: u32,
        /// By how much.
        delta: i32,
    },
    /// A placement's switch of the 64-bit table (a Gold Skulltula, a piece of heart, a chest the table keeps).
    Bool64 {
        /// Its id.
        key: u64,
        /// Set (else cleared).
        on: bool,
    },
}

impl Write {
    /// What it writes: a Bool, an Enum, an Int (both kinds) or a 64-bit table switch, by its key.
    fn target(&self) -> (u8, u64) {
        match *self {
            Write::Bool { hash, .. } => (0, u64::from(hash)),
            Write::Enum { hash, .. } => (1, u64::from(hash)),
            Write::IntTo { hash, .. } | Write::IntAdd { hash, .. } => (2, u64::from(hash)),
            Write::Bool64 { key, .. } => (3, key),
        }
    }
}

/// A gift, given or taken back, resolved on the inventory at Link's update.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Gift {
    /// One of the Inventory editor's items had or not (`travel::INVENTORY_ITEMS`' name): changed only when it is not
    /// as wanted then.
    Have {
        /// The item.
        item: String,
        /// Had (else taken).
        have: bool,
    },
    /// An amount of a counted item (ammunition, the rupees, bottles) added, or taken when negative (never past none).
    Count {
        /// The item.
        item: String,
        /// How many.
        delta: i32,
    },
    /// An upgrade's sizes (smallest first) stepped up (the next above the biggest held) or down (the biggest held taken
    /// back) by `steps`.
    Upgrade {
        /// The sizes.
        sizes: Vec<String>,
        /// The steps, up when above 0.
        steps: i32,
    },
    /// Pieces of heart added (taken when negative): four make a heart.
    HeartPieces(i32),
    /// A dungeon item (`Item_Dungeon_<kind>_<dungeon>`) given or taken through the game's own (a small key adds to
    /// the count ever got too).
    Dungeon {
        /// The item.
        item: String,
        /// How many (a map, a compass or a boss key: given above 0, taken below).
        delta: i32,
    },
}

/// The gifts of an edit merged, so each item is changed once: counts, steps and pieces summed, an item had or not by
/// its last say. (The game makes a pouch change after the call that asks for it: two changes of one item at one update
/// would each start from the count before both.)
#[must_use]
pub fn merged(gifts: Vec<Gift>) -> Vec<Gift> {
    let mut out: Vec<Gift> = Vec::new();
    for g in gifts {
        let same = out.iter_mut().find(|o| match (&**o, &g) {
            (Gift::Have { item: a, .. }, Gift::Have { item: b, .. })
            | (Gift::Count { item: a, .. }, Gift::Count { item: b, .. })
            | (Gift::Dungeon { item: a, .. }, Gift::Dungeon { item: b, .. }) => a == b,
            (Gift::Upgrade { sizes: a, .. }, Gift::Upgrade { sizes: b, .. }) => a == b,
            (Gift::HeartPieces(_), Gift::HeartPieces(_)) => true,
            _ => false,
        });
        match (same, g) {
            (Some(Gift::Have { have, .. }), Gift::Have { have: h, .. }) => *have = h,
            (
                Some(Gift::Count { delta, .. } | Gift::Dungeon { delta, .. }),
                Gift::Count { delta: d, .. } | Gift::Dungeon { delta: d, .. },
            )
            | (Some(Gift::Upgrade { steps: delta, .. }), Gift::Upgrade { steps: d, .. })
            | (Some(Gift::HeartPieces(delta)), Gift::HeartPieces(d)) => *delta = delta.saturating_add(d),
            (_, g) => out.push(g),
        }
    }
    out.retain(|g| {
        !matches!(
            g,
            Gift::Count { delta: 0, .. }
                | Gift::Dungeon { delta: 0, .. }
                | Gift::Upgrade { steps: 0, .. }
                | Gift::HeartPieces(0)
        )
    });
    out
}

/// The writes of an edit with each flag written once, by its last value (a flag planned twice takes its last).
#[must_use]
pub fn last_writes(writes: Vec<Write>) -> Vec<Write> {
    let mut out: Vec<Write> = Vec::new();
    for w in writes {
        match out.iter().position(|o| o.target() == w.target()) {
            Some(i) => out[i] = w,
            None => out.push(w),
        }
    }
    out
}

/// What came of an edit.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Outcome {
    /// Made: its flags written, its gifts asked of the game (`missed` of them it could not make).
    Applied {
        /// The gifts the game could not make (an item it has no place for, a count it refused).
        missed: u32,
    },
    /// Not made, none of it: why.
    Refused(String),
}

/// An edit waiting for Link's update.
#[derive(Debug)]
struct Edit {
    id: u64,
    /// The save it was asked of: another one at Link's update refuses it.
    data: GameData,
    writes: Vec<Write>,
    gifts: Vec<Gift>,
}

/// The most edits waiting: past it, [`queue`] refuses.
const WAITING_MOST: usize = 64;
/// The most outcomes kept for the pages: the oldest go past it.
const OUTCOMES_MOST: usize = 256;

static WAITING: Mutex<VecDeque<Edit>> = Mutex::new(VecDeque::new());
static OUTCOMES: Mutex<VecDeque<(u64, Outcome)>> = Mutex::new(VecDeque::new());
static NEXT: AtomicU64 = AtomicU64::new(1);

fn lock<T>(m: &Mutex<T>) -> MutexGuard<'_, T> {
    m.lock().unwrap_or_else(PoisonError::into_inner)
}

fn told(id: u64, outcome: Outcome) {
    let mut o = lock(&OUTCOMES);
    if o.len() >= OUTCOMES_MOST {
        o.pop_front();
    }
    o.push_back((id, outcome));
}

/// An edit of save `data` queued for Link's next update: its id (its outcome's, [`take_outcomes`]), `None` when too
/// many wait or it changes nothing.
pub fn queue(data: GameData, writes: Vec<Write>, gifts: Vec<Gift>) -> Option<u64> {
    let (writes, gifts) = (last_writes(writes), merged(gifts));
    if writes.is_empty() && gifts.is_empty() {
        return None;
    }
    let mut q = lock(&WAITING);
    if q.len() >= WAITING_MOST {
        return None;
    }
    let id = NEXT.fetch_add(1, Ordering::Relaxed);
    q.push_back(Edit { id, data, writes, gifts });
    Some(id)
}

/// The edits waiting.
#[must_use]
pub fn waiting() -> usize {
    lock(&WAITING).len()
}

/// Every edit waiting dropped, none of it made: told as refused for `why` (the Debug tools gone off, no save).
pub fn drop_all(why: &str) {
    let dropped: Vec<u64> = lock(&WAITING).drain(..).map(|e| e.id).collect();
    for id in dropped {
        told(id, Outcome::Refused(why.to_owned()));
    }
}

/// The outcomes since the last take, oldest first.
pub fn take_outcomes() -> Vec<(u64, Outcome)> {
    lock(&OUTCOMES).drain(..).collect()
}

/// The next edit waiting made (Link's update, `debug::Tools::update`): its flags and its gifts, or none of it.
pub(crate) fn apply_next(g: &mut GuestCtx<'_>) {
    let Some(edit) = lock(&WAITING).pop_front() else { return };
    let outcome = apply(g, &edit);
    if let Outcome::Refused(why) = &outcome {
        log::info(&format!("progress: edit {} not made: {why}", edit.id));
    }
    told(edit.id, outcome);
}

fn apply(g: &mut GuestCtx<'_>, edit: &Edit) -> Outcome {
    let Some(mgr) = GameData::current().filter(|&m| m == edit.data) else {
        return Outcome::Refused("the save it was made for is no longer played".into());
    };
    // (every item a gift names readable now: else nothing is made, flags included)
    let unreadable = edit.gifts.iter().flat_map(names).find(|n| travel::item_count(g, n).is_none());
    if let Some(n) = unreadable {
        return Outcome::Refused(format!("the inventory cannot be read now ({n})"));
    }
    for w in &edit.writes {
        if let Err(why) = write(g, mgr, w) {
            return Outcome::Refused(why);
        }
    }
    let missed = edit.gifts.iter().filter(|gift| !give(g, mgr, gift)).count();
    Outcome::Applied { missed: u32::try_from(missed).unwrap_or(u32::MAX) }
}

/// The items gift `g` reads (a dungeon item is a flag: none).
fn names(g: &Gift) -> Vec<&str> {
    match g {
        Gift::Have { item, .. } | Gift::Count { item, .. } => vec![item.as_str()],
        Gift::Upgrade { sizes, .. } => sizes.iter().map(String::as_str).collect(),
        Gift::HeartPieces(_) | Gift::Dungeon { .. } => Vec::new(),
    }
}

fn write(g: &mut GuestCtx<'_>, mgr: GameData, w: &Write) -> Result<(), String> {
    let ok = match *w {
        Write::Bool { hash, on } => mgr.set_bool_queued(g, hash, on).is_ok(),
        Write::Enum { hash, value } => mgr.set_enum_queued(g, hash, value).is_ok(),
        Write::IntTo { hash, value } => match mgr.number(FlagKind::Int, hash) {
            Some(n) => {
                let d = i64::from(value) - n;
                d == 0 || i32::try_from(d).is_ok_and(|d| mgr.add_int_queued(g, hash, d).is_ok())
            }
            None => false,
        },
        Write::IntAdd { hash, delta } => match mgr.number(FlagKind::Int, hash) {
            Some(n) => {
                let d = (n + i64::from(delta)).max(0) - n;
                d == 0 || i32::try_from(d).is_ok_and(|d| mgr.add_int_queued(g, hash, d).is_ok())
            }
            None => false,
        },
        Write::Bool64 { key, on } => mgr.set_bool64(key, on, &mut Bool64Cursor::default()).is_ok(),
    };
    if ok { Ok(()) } else { Err(format!("a flag could not be written ({:016x})", w.target().1)) }
}

/// The size an upgrade goes to: from `level` (0 none, else the biggest held's place plus 1) by `steps`, within its
/// `sizes`.
#[must_use]
pub fn upgrade_level(level: usize, sizes: usize, steps: i32) -> usize {
    let to = i64::try_from(level).unwrap_or(0) + i64::from(steps);
    usize::try_from(to.clamp(0, i64::try_from(sizes).unwrap_or(0))).unwrap_or(0)
}

/// Pieces of heart moved by `n` from `held` (0 to 3) with most life `most` (in quarters): the change of the pieces
/// held and of the most life. Four pieces make a heart; one taken from none takes a heart back and leaves three; the
/// most life never goes below the 3 hearts Link starts with (the pieces then go to none).
#[must_use]
pub fn heart_move(held: i32, most: i64, n: i32) -> (i32, i64) {
    let total = held.saturating_add(n);
    let (mut hearts, mut left) = (total.div_euclid(4), total.rem_euclid(4));
    let floor = -i32::try_from((most - 12).max(0) / 4).unwrap_or(i32::MAX);
    if hearts < floor {
        (hearts, left) = (floor, 0);
    }
    (left - held, i64::from(hearts) * 4)
}

/// Gift `gift` made: whether the game took it (one already as wanted counts as made).
fn give(g: &mut GuestCtx<'_>, mgr: GameData, gift: &Gift) -> bool {
    let place = |name: &str| travel::INVENTORY_ITEMS.iter().position(|n| *n == name);
    let held = |g: &mut GuestCtx<'_>, name: &str| travel::item_count(g, name).is_some_and(|c| c > 0);
    let toggle = |g: &mut GuestCtx<'_>, i: usize| crate::debug::inventory_edit(g, i, crate::debug::INVENTORY_TOGGLE);
    match gift {
        Gift::Have { item, have } => {
            let Some(i) = place(item) else { return false };
            if held(g, item) != *have {
                toggle(g, i);
            }
            true
        }
        Gift::Count { item, delta } => count(g, mgr, item, *delta),
        Gift::Upgrade { sizes, steps } => {
            let top = sizes.iter().rposition(|s| held(g, s));
            let level = top.map_or(0, |t| t + 1);
            let to = upgrade_level(level, sizes.len(), *steps);
            if to > level {
                // (the size wanted alone, as the Inventory's tiered rows give it)
                if let Some(i) = place(&sizes[to - 1]) {
                    toggle(g, i);
                }
            } else {
                for s in sizes.iter().skip(to) {
                    if held(g, s)
                        && let Some(i) = place(s)
                    {
                        toggle(g, i);
                    }
                }
            }
            true
        }
        Gift::HeartPieces(n) => {
            const PIECE: &str = "Obj_Heart_Piece";
            let Some(have) = travel::pouch_count(g, PIECE) else { return false };
            let most = mgr.number(FlagKind::Int, crate::layout::travel::PLAYER_MAX_LIFE).unwrap_or(0);
            let (pieces, life) = heart_move(have, most, *n);
            let life_ok = life == 0
                || i32::try_from(life)
                    .is_ok_and(|l| mgr.add_int_queued(g, crate::layout::travel::PLAYER_MAX_LIFE, l).is_ok());
            life_ok && (pieces == 0 || travel::pouch_add(g, PIECE, pieces).is_some())
        }
        Gift::Dungeon { item, delta } => crate::items::dungeon_move(item, *delta).is_some_and(|r| r.is_ok()),
    }
}

/// A counted item moved by `delta` at once: the rupees through the game's Int adder within the wallet, bottles taken
/// from their slots, the rest through the pouch (an add of ammunition gives its bag first; a removal is cut to what is
/// held).
fn count(g: &mut GuestCtx<'_>, mgr: GameData, item: &str, delta: i32) -> bool {
    if delta == 0 {
        return true;
    }
    if item == travel::RUPEE_ITEM {
        let (Some(cap), Some(have)) = (travel::rupee_cap(), travel::rupee_balance()) else { return false };
        let to = (have + delta).clamp(0, cap);
        return to == have || mgr.add_int_queued(g, crate::layout::player::FLAG_RUPEES, to - have).is_ok();
    }
    if item == travel::BOTTLE_ITEM && delta < 0 {
        // (the slots: the game's pouch can't take a bottle away)
        let _ = travel::bottles_remove(g, -delta);
        return true;
    }
    travel::pouch_add(g, item, delta).is_some()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn gifts_of_one_item_are_made_once() {
        let m = merged(vec![
            Gift::HeartPieces(1),
            Gift::Have { item: "Item_Bow".into(), have: true },
            Gift::Count { item: "Item_Bottle".into(), delta: 1 },
            Gift::HeartPieces(1),
            Gift::Count { item: "Item_Bottle".into(), delta: 1 },
            Gift::Have { item: "Item_Bow".into(), have: false },
            Gift::Upgrade { sizes: vec!["A".into(), "B".into()], steps: 1 },
            Gift::Upgrade { sizes: vec!["A".into(), "B".into()], steps: -1 },
        ]);
        assert_eq!(
            m,
            vec![
                Gift::HeartPieces(2),
                Gift::Have { item: "Item_Bow".into(), have: false },
                Gift::Count { item: "Item_Bottle".into(), delta: 2 },
            ],
            "summed, the last say kept, what adds to nothing left out"
        );
    }

    #[test]
    fn a_flag_written_twice_keeps_its_last_value() {
        let w = last_writes(vec![
            Write::Bool { hash: 1, on: true },
            Write::IntTo { hash: 1, value: 3 },
            Write::Bool { hash: 1, on: false },
            Write::IntAdd { hash: 1, delta: 2 },
        ]);
        assert_eq!(
            w,
            vec![Write::Bool { hash: 1, on: false }, Write::IntAdd { hash: 1, delta: 2 }],
            "a Bool and an Int apart"
        );
    }

    #[test]
    fn pieces_of_heart_make_hearts_and_never_take_the_first_three() {
        assert_eq!(heart_move(3, 12, 1), (-3, 4), "a fourth makes a heart");
        assert_eq!(heart_move(1, 12, 1), (1, 0));
        assert_eq!(heart_move(0, 16, -1), (3, -4), "one from none takes a heart back, leaves three");
        assert_eq!(heart_move(0, 12, -1), (0, 0), "never below three hearts");
        assert_eq!(heart_move(2, 12, -1), (-1, 0));
        assert_eq!(heart_move(2, 12, 7), (-1, 8), "nine pieces: two hearts and one over");
        assert_eq!(heart_move(1, 20, -10), (-1, -8), "two hearts back of the two over three, the pieces gone");
    }

    #[test]
    fn an_upgrade_steps_within_its_sizes() {
        assert_eq!(upgrade_level(0, 3, 1), 1);
        assert_eq!(upgrade_level(3, 3, 1), 3, "the biggest held: no further");
        assert_eq!(upgrade_level(2, 3, -1), 1);
        assert_eq!(upgrade_level(0, 3, -1), 0);
        assert_eq!(upgrade_level(1, 3, 2), 3);
    }

    #[test]
    fn an_edit_that_changes_nothing_is_not_queued_and_a_drop_tells_each_refused() {
        let data = GameData::at(0x1000);
        assert_eq!(queue(data, Vec::new(), vec![Gift::HeartPieces(1), Gift::HeartPieces(-1)]), None);
        let a = queue(data, vec![Write::Bool { hash: 7, on: true }], Vec::new()).expect("queued");
        let b = queue(data, Vec::new(), vec![Gift::HeartPieces(1)]).expect("queued");
        assert_eq!(waiting(), 2);
        drop_all("the Debug tools went off");
        assert_eq!(waiting(), 0);
        let told = take_outcomes();
        for id in [a, b] {
            assert!(told.contains(&(id, Outcome::Refused("the Debug tools went off".into()))), "{told:?}");
        }
    }
}
