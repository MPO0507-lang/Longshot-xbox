//! The catalog made from the player's RomFS, file by file (the game's own readers: BYML, SARC, MSBT), through
//! [`Files`].
//!
//! - **Which flags there are:** `GameData/GameDataList.Product.<n>.byml.zs` (the last by name): [`Raw::from_list`].
//! - **Their names:** every file under `Event/EventFlow` and `Logic` (about 2,700), their strings hashed and matched
//!   ([`Raw::name_from`]). About a quarter of the Bools and nearly half of the Enums get one.
//! - **The areas' title cards** (`IsVisitLocation.<area>`): the rows of `RSDB/Location`.
//! - **The chapters that wait for another:** the rows of `RSDB/Challenge` (`DependFlagName`).
//! - **Chests and collectibles:** every map (`Banc/<folder>/*.bcett.byml.zs`): its `Obj_TBox...` actors, each with
//!   what it gives (`Drop__OverwriteDropActor`, else `Drop__DropActor`) and its "opened" switch,
//!   `IsTreasureBoxOpen.<placement id in decimal>` (the chest's AI names it so at run time; the one model with none is
//!   the placement's Bool64); its Gold Skulltulas and pieces of heart, each its placement's Bool64; and the pieces
//!   of heart given as rewards, each the switch its map marker names (`HeartPieceAnchor`'s
//!   `HeartPieceAnchor_GameDataPath`: a mini-game's prize, a scrub's sale, a dig).
//! - **The words:** the text archive of the player's language (`Mals/`): each chapter's quest log
//!   (`ChallengeMsg/Info_<chapter>.msbt`: `Name`, each step's label and `<step>_NextAction`), the items' names
//!   (`ActorMsg/PouchContent.msbt`, ...: `<actor>_Name`) and the areas' (`LocationMsg/Location.msbt`, by folder).

use std::collections::{BTreeMap, HashMap};

use content::byml::{Document, Node};

use crate::catalog::{
    Area, Catalog, Chapter, Chest, Collectible, Depend, Flag, Gift, Group, GroupStep, Kind, Placed, Prize, Step,
    Stones, VERSION,
};
use crate::groups::{self, GROUPS};
use crate::raw::Raw;
use crate::uses::Uses;

/// The player's RomFS as the extract reads it.
pub trait Files: Sync {
    /// A folder's entries: each its name and whether it is a folder. Empty when there is no such folder.
    fn list(&self, dir: &str) -> Vec<(String, bool)>;

    /// A file's bytes, decoded when it is a `.zs` (with the game's dictionaries), `None` when it cannot be read.
    fn read(&self, rel: &str) -> Option<Vec<u8>>;

    /// Each of `rels` read and given to `each` with its index, in their order (a file not read is skipped). The game reads
    /// several at once; the default reads one after another.
    fn read_each(&self, rels: &[String], each: &mut dyn FnMut(usize, &[u8])) {
        for (i, r) in rels.iter().enumerate() {
            if let Some(b) = self.read(r) {
                each(i, &b);
            }
        }
    }
}

/// The folders whose files the extract reads (besides the text archive), each with how many folders deep: what a cached
/// catalog's key must cover.
pub const READ_DIRS: [(&str, u32); 5] =
    [("GameData", 0), ("RSDB", 0), ("Event/EventFlow", 4), ("Logic", 4), ("Banc", 1)];

/// The places the item names are in, in the archive.
const NAME_FILES: [&str; 3] = ["ActorMsg/PouchContent.msbt", "ActorMsg/Enemy.msbt", "ActorMsg/Npc.msbt"];
/// The place names' file.
const LOCATION_FILE: &str = "LocationMsg/Location.msbt";

/// The files of `dir` and its folders (4 deep), as paths, sorted.
fn walk(files: &dyn Files, dir: &str, depth: u32, out: &mut Vec<String>) {
    for (name, is_dir) in files.list(dir) {
        let path = format!("{dir}/{name}");
        if is_dir {
            if depth < 4 {
                walk(files, &path, depth + 1, out);
            }
        } else {
            out.push(path);
        }
    }
}

/// The last file of `dir` (by name) whose name begins `stem` and ends `tail`: the highest version of a table.
fn last_of(files: &dyn Files, dir: &str, stem: &str, tail: &str) -> Option<String> {
    files
        .list(dir)
        .into_iter()
        .filter(|(n, d)| !d && n.starts_with(stem) && n.ends_with(tail))
        .map(|(n, _)| n)
        .max()
        .map(|n| format!("{dir}/{n}"))
}

/// A text archive's messages by file and label, plain (their tags left out).
#[derive(Default)]
struct Texts(HashMap<String, HashMap<String, String>>);

impl Texts {
    fn read(bytes: &[u8]) -> Texts {
        let mut out = HashMap::new();
        let Ok(members) = content::sarc::members(bytes) else { return Texts(out) };
        for m in members {
            let Some(name) = m.name_str().filter(|n| n.ends_with(".msbt")) else { continue };
            let Ok(msbt) = content::text::Msbt::read(m.data) else { continue };
            let labels = msbt
                .entries
                .iter()
                .filter_map(|e| {
                    let label = String::from_utf8_lossy(e.label.as_ref()?).into_owned();
                    let text = content::read::plain(&e.text, msbt.encoding).replace('\n', " ");
                    Some((label, text.trim().to_owned()))
                })
                .collect();
            out.insert(name.to_owned(), labels);
        }
        Texts(out)
    }

    fn get(&self, file: &str, label: &str) -> Option<&str> {
        self.0.get(file)?.get(label).map(String::as_str).filter(|t| !t.is_empty())
    }

    /// An item's name: `<actor>_Name` in the name files, or under its other spellings (`Weapon_X` as `Item_X`).
    fn item(&self, actor: &str) -> Option<String> {
        let mut spellings = vec![actor.to_owned()];
        for p in ["Weapon_", "Armor_Adult_", "Armor_Child_"] {
            if let Some(rest) = actor.strip_prefix(p) {
                spellings.push(format!("Item_{rest}"));
            }
        }
        spellings
            .iter()
            .find_map(|s| NAME_FILES.iter().find_map(|f| self.get(f, &format!("{s}_Name"))))
            .map(str::to_owned)
    }
}

/// A placed actor of a map.
struct Actor {
    gyaml: String,
    id: u64,
    drop: Option<String>,
    /// A piece of heart's map marker: the switch of the reward it marks (none: a piece lying there, or a chest's).
    reward: Option<String>,
}

/// A map file's actors (its `Actors` list): each one's actor name, placement id and drop. `None` when the file is not a
/// map the extract can read (a map with no actors is an empty list).
fn actors(bytes: &[u8]) -> Option<Vec<Actor>> {
    let doc = Document::read(bytes).ok()?;
    let Some(list) = doc.root.as_ref().and_then(|r| r.get("Actors")).and_then(Node::as_array) else {
        return Some(Vec::new());
    };
    let list = list
        .iter()
        .filter_map(|a| {
            let gyaml = a.get("Gyaml")?.text()?.to_owned();
            let id = match a.get("Hash")? {
                Node::UInt64(v) => *v,
                Node::Int64(v) => *v as u64,
                _ => return None,
            };
            let dynamic = a.get("Dynamic");
            let drop = dynamic
                .and_then(|d| d.get("Drop__OverwriteDropActor").or_else(|| d.get("Drop__DropActor")))
                .and_then(Node::text)
                .filter(|t| !t.is_empty())
                .map(str::to_owned);
            let reward = dynamic
                .and_then(|d| d.get("HeartPieceAnchor_GameDataPath"))
                .and_then(Node::text)
                .filter(|t| !t.is_empty())
                .map(str::to_owned);
            Some(Actor { gyaml, id, drop, reward })
        })
        .collect();
    Some(list)
}

/// The files of `rels` not read, or not understood: `Err` naming them (the first few), so that a catalog missing some of
/// the game's files is never taken for a whole one (nor kept in the cache).
fn all_read(what: &str, rels: &[String], got: &[bool]) -> Result<(), String> {
    let missed: Vec<&str> = rels.iter().zip(got).filter(|(_, g)| !**g).map(|(r, _)| r.as_str()).collect();
    if missed.is_empty() {
        return Ok(());
    }
    let more = if missed.len() > 3 { format!(" and {} more", missed.len() - 3) } else { String::new() };
    Err(format!(
        "{} of the game's {what} were not read: {}{more}",
        missed.len(),
        missed[..missed.len().min(3)].join(", ")
    ))
}

/// What the extract keeps while it reads: the raw flags, and the catalog's flags made of those the pages need.
struct Made {
    raw: Raw,
    flags: Vec<Flag>,
    of_raw: HashMap<usize, usize>,
    chapters: Vec<Chapter>,
    chapter_of: HashMap<usize, usize>,
}

impl Made {
    /// Raw flag `i` in the catalog: its index there.
    fn refer(&mut self, i: usize) -> usize {
        if let Some(&f) = self.of_raw.get(&i) {
            return f;
        }
        let r = &self.raw.flags[i];
        let f = self.flags.len();
        self.flags.push(Flag { key: r.key, kind: r.kind, name: r.name.clone().unwrap_or_default(), ..Flag::default() });
        self.of_raw.insert(i, f);
        f
    }

    /// What a chest of `folder` that drops `drop` gives (its Inventory editor's item `key`, when it is one): the item
    /// had, an amount of a counted one, a piece of heart, or its dungeon's small key, map, compass or boss key (the
    /// dungeon of the chest's area: `DungeonInfo.<folder>.`).
    fn gives(&mut self, drop: &str, folder: &str, key: Option<&str>, inventory: &[&str]) -> Vec<Gift> {
        let shield =
            drop.strip_prefix("TBox_").map(|rest| format!("Weapon_{rest}")).filter(|s| inventory.contains(&s.as_str()));
        if let Some(item) = key.filter(|k| !groups::COUNTED.contains(k)).map(str::to_owned).or(shield) {
            return vec![Gift::Have { item }];
        }
        if let Some((item, n)) = groups::chest_amount(drop).filter(|(i, _)| inventory.contains(i)) {
            return vec![Gift::Count { item: item.to_owned(), n }];
        }
        if drop.starts_with(groups::HEART_PREFIX) {
            return vec![Gift::HeartPiece];
        }
        let Some((end, counted)) = groups::chest_dungeon(drop) else { return Vec::new() };
        let name = format!("DungeonInfo.{folder}.{end}");
        // (a dungeon this game has: its flag is in the save's list; given by the game's own event's path)
        if self.raw.find_name(if counted { Kind::Int } else { Kind::Bool }, &name).is_none() {
            return Vec::new();
        }
        vec![Gift::Dungeon { item: format!("{drop}_{folder}") }]
    }

    /// The chapter of the Enum named `name`, made once: `None` when this game has no such Enum.
    fn chapter(&mut self, name: &str) -> Option<usize> {
        let i = self.raw.find_name(Kind::Enum, name)?;
        if let Some(&c) = self.chapter_of.get(&i) {
            return Some(c);
        }
        if self.raw.flags[i].values.is_empty() {
            return None;
        }
        self.raw.set_name(i, name);
        let flag = self.refer(i);
        let steps = self.raw.flags[i]
            .values
            .iter()
            .map(|v| Step {
                name: v.clone(),
                hash: crate::hash(v.as_bytes()),
                done: String::new(),
                next: String::new(),
            })
            .collect();
        let c = self.chapters.len();
        self.chapters.push(Chapter { flag, title: String::new(), steps });
        self.flags[flag].chapter = Some(c);
        self.chapter_of.insert(i, c);
        Some(c)
    }
}

/// The catalog from the player's RomFS: `archive` is the text archive of the player's language (`Mals/...sarc.zs`, none:
/// no words), `inventory` the Inventory editor's items (`game_core::travel::INVENTORY_ITEMS`). With it, the lines to log
/// (what was found, what was not). `Err` when the game's list of flags cannot be read, or one of its event flows, logic
/// files or maps: a catalog is whole or none.
pub fn extract(files: &dyn Files, archive: Option<&str>, inventory: &[&str]) -> Result<(Catalog, Vec<String>), String> {
    let mut notes = Vec::new();
    let list = last_of(files, "GameData", "GameDataList.Product.", ".byml.zs").ok_or("no GameData/GameDataList")?;
    let raw = files.read(&list).and_then(|b| Raw::from_list(&b)).ok_or_else(|| format!("{list} was not read"))?;
    let mut m =
        Made { raw, flags: Vec::new(), of_raw: HashMap::new(), chapters: Vec::new(), chapter_of: HashMap::new() };

    // the names, from the event flows' and logic's strings
    let mut named = Vec::new();
    walk(files, "Event/EventFlow", 0, &mut named);
    walk(files, "Logic", 0, &mut named);
    named.sort();
    // (and where each flag is used: the logic files' sets and reads, the flows' names)
    let mut uses = Uses::default();
    let mut hits = Vec::new();
    let mut got = vec![false; named.len()];
    files.read_each(&named, &mut |k, b| {
        got[k] = true;
        hits.clear();
        m.raw.name_from_with(b, &mut hits);
        uses.file(&m.raw, &named[k], b, &hits);
    });
    all_read("event flows and logic files", &named, &got)?;
    notes.push(format!(
        "{} flags of a slot's save, {} named from {} files",
        m.raw.flags.len(),
        m.raw.named,
        named.len()
    ));

    // the areas' title cards seen: IsVisitLocation.<location> for each row of RSDB/Location
    let mut visits = 0;
    if let Some(rows) = last_of(files, "RSDB", "Location.", ".rstbl.byml.zs").and_then(|p| files.read(&p)) {
        const ROW: &[u8] = b"Work/Location/";
        let mut i = 0;
        while let Some(at) = rows[i..].windows(ROW.len()).position(|w| w == ROW) {
            let start = i + at + ROW.len();
            let end = rows[start..].iter().take(61).position(|&c| c == b'.').map(|n| start + n);
            if let Some(end) = end.filter(|&e| e > start)
                && let Ok(loc) = std::str::from_utf8(&rows[start..end])
            {
                let name = format!("IsVisitLocation.{loc}");
                if let Some(f) = m.raw.find_name(Kind::Bool, &name) {
                    visits += usize::from(m.raw.set_name(f, &name));
                }
            }
            i = start;
        }
    }
    notes.push(format!("{visits} areas' title cards (IsVisitLocation)"));

    // the prizes' switches, named now so that they are listed where their names put them (taken into the catalog last)
    let mut prized: Vec<(usize, groups::PrizeOf)> = Vec::new();
    for &(name, of) in groups::PRIZES {
        let item = match of {
            groups::PrizeOf::Have(i) | groups::PrizeOf::Count(i, _) => i,
            groups::PrizeOf::Upgrade(tiers) => tiers[0],
        };
        match m.raw.find_name(Kind::Bool, name) {
            Some(rf) if inventory.contains(&item) => {
                m.raw.set_name(rf, name);
                prized.push((rf, of));
            }
            Some(_) => notes.push(format!("the prize of {name}, {item}, is not one the Inventory editor gives")),
            None => notes.push(format!("the prize of {name} has no such switch")),
        }
    }

    // the groups' chapters: the step each ends at, the step an earlier group of the same chapter ends at
    let mut groups: Vec<Group> = Vec::new();
    for def in GROUPS {
        let mut steps: Vec<GroupStep> = Vec::new();
        for s in def.steps {
            let Some(c) = m.chapter(s.chapter) else {
                notes.push(format!("{}'s chapter {} is not in this game's data", def.label, s.chapter));
                continue;
            };
            let len = m.chapters[c].steps.len();
            let to = s.to.and_then(|t| m.chapters[c].steps.iter().position(|v| v.name == t)).unwrap_or(len - 1);
            let from = groups
                .iter()
                .flat_map(|g| &g.steps)
                .filter(|p| p.chapter == c && p.to < to)
                .map(|p| p.to)
                .max()
                .unwrap_or(0);
            steps.push(GroupStep { chapter: c, to, from });
        }
        groups.push(Group {
            key: def.key.to_owned(),
            label: def.label.to_owned(),
            name: String::new(),
            side: def.side,
            steps,
            flags: Vec::new(),
            chests: Vec::new(),
            opens: Vec::new(),
            rewards: def.rewards.iter().map(|r| (*r).to_owned()).collect(),
            shown: Vec::new(),
        });
    }

    // the Three Spiritual Stones' steps
    let stones = (|| {
        let door = m.chapter("Step_DoorOfTime")?;
        let fire = m.chapter("Step_Get_StoneOfFire")?;
        let water = m.chapter("Step_Get_StoneOfWater")?;
        let at = |n: &str| m.chapters[door].steps.iter().position(|s| s.name == n);
        Some(Stones {
            door,
            fire,
            water,
            step02: at("Step02")?,
            step21: at("Step2_1"),
            srep211: at("Srep2_1_1"),
            step22: at("Step2_2"),
            step03: at("Step03")?,
        })
    })();

    // the chapters that wait for another (RSDB/Challenge: each row's __RowId Work/Challenge/<chapter>.<...> and its
    // DependFlagName <chapter>_IsCompleted_Exp)
    let mut depends = Vec::new();
    if let Some(bytes) = last_of(files, "RSDB", "Challenge.", ".rstbl.byml.zs").and_then(|p| files.read(&p))
        && let Ok(doc) = Document::read(&bytes)
        && let Some(rows) = doc.root.as_ref().and_then(Node::as_array)
    {
        for row in rows {
            let id = row.get("__RowId").and_then(Node::text).and_then(|t| t.strip_prefix("Work/Challenge/"));
            let dep = row.get("DependFlagName").and_then(Node::text).and_then(|t| t.strip_suffix("_IsCompleted_Exp"));
            let (Some(id), Some(dep)) = (id, dep) else { continue };
            let Some((name, _)) = id.split_once('.') else { continue };
            let (Some(c), Some(on)) = (m.chapter(&format!("Step_{name}")), m.chapter(&format!("Step_{dep}"))) else {
                continue;
            };
            if let Some(ready) = m.chapters[c].steps.iter().position(|s| s.name == "Ready").filter(|&r| r > 0) {
                depends.push(Depend { chapter: c, on, ready });
            }
        }
    }
    notes.push(format!("{} chapters wait for another (RSDB/Challenge)", depends.len()));

    // each group's kept switches, by name
    let mut owned = vec![false; m.raw.flags.len()];
    for (i, own) in owned.iter_mut().enumerate() {
        let r = &m.raw.flags[i];
        if r.kind != Kind::Bool || !r.kept() {
            continue;
        }
        let Some(g) = r.name.as_deref().and_then(groups::group_of) else { continue };
        let f = m.refer(i);
        groups[g].flags.push(f);
        *own = true;
    }
    for &i in m.chapter_of.keys() {
        owned[i] = true;
    }

    // every map's chests and collectibles: a chest is its folder's group's, or the overworld's
    let mut maps = Vec::new();
    for (folder, is_dir) in files.list("Banc") {
        if !is_dir {
            continue;
        }
        for (name, d) in files.list(&format!("Banc/{folder}")) {
            if !d && name.ends_with(".bcett.byml.zs") {
                maps.push((folder.clone(), name));
            }
        }
    }
    maps.sort();
    let rels: Vec<String> = maps.iter().map(|(f, n)| format!("Banc/{f}/{n}")).collect();
    let mut chests: Vec<Chest> = Vec::new();
    let mut areas: BTreeMap<String, Area> = BTreeMap::new();
    let mut seen = std::collections::HashSet::new();
    let mut rewards = std::collections::HashSet::new();
    let mut found: Vec<(usize, Vec<Actor>)> = Vec::new();
    let mut got = vec![false; rels.len()];
    files.read_each(&rels, &mut |i, b| {
        if let Some(list) = actors(b) {
            got[i] = true;
            found.push((i, list));
        }
    });
    all_read("maps", &rels, &got)?;
    for (i, list) in found {
        let (folder, file) = &maps[i];
        let map = file.split('.').next().unwrap_or(file);
        let map = map.strip_suffix("_Dynamic").or_else(|| map.strip_suffix("_Static")).unwrap_or(map);
        let area = areas.entry(folder.clone()).or_insert_with(|| Area {
            folder: folder.clone(),
            name: String::new(),
            chests: Vec::new(),
            placed: Vec::new(),
        });
        for a in list {
            // (an actor in two maps' files, its Dynamic and Static or a child's and an adult's: once)
            if !seen.insert(a.id) {
                continue;
            }
            if a.gyaml.starts_with("Obj_TBox") {
                let name = format!("IsTreasureBoxOpen.{}", a.id);
                let raw_flag = match m.raw.find_name(Kind::Bool, &name) {
                    Some(f) => {
                        m.raw.set_name(f, &name);
                        Some(f)
                    }
                    None => m.raw.find(Kind::Bool64, a.id),
                };
                let Some(rf) = raw_flag else { continue };
                let flag = m.refer(rf);
                owned[rf] = true;
                let key = a.drop.as_deref().and_then(|d| groups::chest_key(d, inventory));
                let matters = !a.drop.as_deref().is_some_and(groups::collectible)
                    && (key.as_deref().is_some_and(|k| !groups::COUNTED.contains(&k))
                        || a.drop.as_deref().is_some_and(|d| d.starts_with("Item_Dungeon_")));
                let gives = a.drop.as_deref().map_or_else(Vec::new, |d| m.gives(d, folder, key.as_deref(), inventory));
                let c = chests.len();
                chests.push(Chest {
                    flag,
                    item: a.drop.unwrap_or_default(),
                    area: folder.clone(),
                    key,
                    matters,
                    gives,
                });
                area.chests.push(c);
                if let Some(g) = groups::group_of_area(folder) {
                    groups[g].chests.push(c);
                }
                continue;
            }
            // (a reward's piece of heart: the switch its marker names, a Bool; once, though markers of a child's and
            // an adult's map may name the same)
            if let Some(name) = a.reward.as_deref() {
                let Some(rf) = m.raw.find_name(Kind::Bool, name) else {
                    notes.push(format!("the piece of heart of {name} has no such switch"));
                    continue;
                };
                m.raw.set_name(rf, name);
                let flag = m.refer(rf);
                owned[rf] = true;
                if rewards.insert(flag) {
                    area.placed.push(Placed { flag, kind: Collectible::Heart, map: map.to_owned() });
                }
                continue;
            }
            let kind = if groups::SKULLTULA_ACTORS.contains(&a.gyaml.as_str()) {
                Collectible::Skulltula
            } else if a.gyaml.starts_with(groups::HEART_PREFIX) || groups::HEART_ACTORS.contains(&a.gyaml.as_str()) {
                Collectible::Heart
            } else {
                continue;
            };
            let Some(rf) = m.raw.find(Kind::Bool64, a.id) else { continue };
            let flag = m.refer(rf);
            owned[rf] = true;
            area.placed.push(Placed { flag, kind, map: map.to_owned() });
        }
    }
    // an overworld chest that gives a group's reward opens with it (the first group that names it)
    for (c, chest) in chests.iter().enumerate() {
        if groups::group_of_area(&chest.area).is_some() {
            continue;
        }
        let Some(key) = &chest.key else { continue };
        if let Some(g) = groups.iter().position(|g| g.rewards.contains(key)) {
            groups[g].opens.push(c);
        }
    }

    // the rest of each group's named flags: listed with it, left as they are by its switch
    let mut shown = 0;
    for (i, &own) in owned.iter().enumerate() {
        let r = &m.raw.flags[i];
        if own || r.kind == Kind::Bool64 {
            continue;
        }
        let Some(name) = r.name.as_deref() else { continue };
        if name.starts_with("HaveTalked") || name.starts_with("IsVisitLocation.") {
            continue;
        }
        let Some(g) = groups::shown_group(name) else { continue };
        let f = m.refer(i);
        groups[g].shown.push(f);
        shown += 1;
    }
    notes.push(format!("{shown} flags shown with their groups, left as they are (rooms, fights, records)"));

    // the words, in the player's language
    let texts = archive.and_then(|a| files.read(a)).map(|b| Texts::read(&b)).unwrap_or_default();
    let mut worded = 0;
    for ch in &mut m.chapters {
        let name = m.flags[ch.flag].name.trim_start_matches("Step_").to_owned();
        let file = format!("ChallengeMsg/Info_{name}.msbt");
        if !texts.0.contains_key(&file) {
            continue;
        }
        worded += 1;
        ch.title = texts.get(&file, "Name").unwrap_or_default().to_owned();
        for s in &mut ch.steps {
            s.done = texts.get(&file, &s.name).unwrap_or_default().to_owned();
            s.next = texts.get(&file, &format!("{}_NextAction", s.name)).unwrap_or_default().to_owned();
        }
    }
    notes.push(format!("the quest log's words for {worded} chapters ({})", archive.unwrap_or("no text archive")));
    let mut items = BTreeMap::new();
    let prize_items = prized.iter().flat_map(|(_, of)| match *of {
        groups::PrizeOf::Have(i) | groups::PrizeOf::Count(i, _) => vec![i.to_owned()],
        groups::PrizeOf::Upgrade(tiers) => tiers.iter().map(|&t| t.to_owned()).collect(),
    });
    let wanted = groups
        .iter()
        .flat_map(|g| g.rewards.iter().cloned())
        .chain(chests.iter().map(|c| c.item.clone()))
        .chain(prize_items);
    for item in wanted {
        if item.is_empty() || items.contains_key(&item) {
            continue;
        }
        if let Some(n) = texts.item(&item) {
            items.insert(item, n);
        }
    }
    for a in areas.values_mut() {
        a.name = texts.get(LOCATION_FILE, &a.folder).unwrap_or(&a.folder).to_owned();
    }
    // (a dungeon's group named as its area is, in the player's language: when it is the only group of that area)
    for (g, def) in groups.iter_mut().zip(GROUPS) {
        if let Some(&first) = def.areas.first()
            && GROUPS.iter().filter(|o| o.areas.first() == Some(&first)).count() == 1
            && let Some(n) = texts.get(LOCATION_FILE, first)
        {
            g.name = n.to_owned();
        }
    }
    // the areas with something to collect: the groups' first, in the story's order, then the rest by folder
    let mut ordered: Vec<Area> = Vec::new();
    for def in GROUPS {
        for &f in def.areas {
            if let Some(a) = areas.remove(f) {
                ordered.push(a);
            }
        }
    }
    ordered.extend(areas.into_values());
    ordered.retain(|a| !a.chests.is_empty() || !a.placed.is_empty());

    let (sk, hp) = ordered.iter().flat_map(|a| &a.placed).fold((0, 0), |(s, h), p| match p.kind {
        Collectible::Skulltula => (s + 1, h),
        Collectible::Heart => (s, h + 1),
    });
    notes.push(format!(
        "{} groups; {} chests in {} areas, {} of them matter to the story; {sk} Gold Skulltulas, {hp} pieces of heart ({} of them rewards, and {} in chests)",
        groups.len(),
        chests.len(),
        ordered.len(),
        chests.iter().filter(|c| c.matters).count(),
        rewards.len(),
        chests.iter().filter(|c| c.gives.contains(&Gift::HeartPiece)).count(),
    ));
    // every other named flag (not a Bool64: a chest's or a collectible's, written in place): listed apart, by hand
    let mut rest = Vec::new();
    for i in 0..m.raw.flags.len() {
        let r = &m.raw.flags[i];
        if r.kind == Kind::Bool64 || m.of_raw.contains_key(&i) {
            continue;
        }
        let Some(name) = r.name.as_deref() else { continue };
        if name.starts_with("IsTreasureBoxOpen.") || groups::collectible(name) {
            continue;
        }
        rest.push(m.refer(i));
    }
    notes.push(format!("{} other named flags, by hand", rest.len()));
    let mut homed = 0;
    for (&i, &f) in &m.of_raw {
        let area = m.raw.flags[i].name.as_deref().and_then(|n| n.split(['_', '.']).next()).unwrap_or_default();
        if let Some((home, by, also)) = uses.home(i, area) {
            let flag = &mut m.flags[f];
            (flag.home, flag.by, flag.also) = (Some(home), by, also);
            homed += 1;
        }
    }
    notes.push(format!(
        "{homed} of {} flags placed where the game uses them, at {} places",
        m.flags.len(),
        uses.places.len()
    ));
    let prizes: Vec<Prize> = prized
        .into_iter()
        .map(|(rf, of)| Prize {
            flag: m.refer(rf),
            gives: vec![match of {
                groups::PrizeOf::Have(item) => Gift::Have { item: item.to_owned() },
                groups::PrizeOf::Count(item, n) => Gift::Count { item: item.to_owned(), n },
                groups::PrizeOf::Upgrade(tiers) => {
                    Gift::Upgrade { items: tiers.iter().map(|&t| t.to_owned()).collect() }
                }
            }],
        })
        .collect();
    notes.push(format!("{} prizes no chest gives (a mini-game's, a reward of tokens)", prizes.len()));
    let mut flags = m.flags;
    // (the names found after a flag was taken into the catalog: a chest's, a chapter's)
    for (&i, &f) in &m.of_raw {
        if let Some(n) = &m.raw.flags[i].name {
            flags[f].name.clone_from(n);
        }
    }
    Ok((
        Catalog {
            version: VERSION,
            language: archive.unwrap_or_default().to_owned(),
            flags,
            chapters: m.chapters,
            groups,
            chests,
            areas: ordered,
            depends,
            stones,
            items,
            rest,
            places: uses.places,
            flows: uses.flows,
            prizes,
        },
        notes,
    ))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::raw::tests::{h, list};
    use content::byml::Dict;

    /// A RomFS in memory, its files already decoded.
    #[derive(Default)]
    struct Mem(BTreeMap<String, Vec<u8>>);

    impl Files for Mem {
        fn list(&self, dir: &str) -> Vec<(String, bool)> {
            let prefix = format!("{dir}/");
            let mut out: Vec<(String, bool)> = Vec::new();
            for p in self.0.keys() {
                let Some(rest) = p.strip_prefix(&prefix) else { continue };
                let entry = match rest.split_once('/') {
                    Some((d, _)) => (d.to_owned(), true),
                    None => (rest.to_owned(), false),
                };
                if !out.contains(&entry) {
                    out.push(entry);
                }
            }
            out
        }
        fn read(&self, rel: &str) -> Option<Vec<u8>> {
            self.0.get(rel).cloned()
        }
    }

    fn map(actors: &[(&str, u64, Option<&str>)]) -> Vec<u8> {
        let list = actors
            .iter()
            .map(|&(g, id, drop)| {
                let mut d = Dict::new();
                d.insert("Gyaml", Node::string(g));
                d.insert("Hash", Node::UInt64(id));
                if let Some(drop) = drop {
                    // (a heart's map marker names its reward's switch; any other actor, its drop)
                    let key = if g == "HeartPieceAnchor" { "HeartPieceAnchor_GameDataPath" } else { "Drop__DropActor" };
                    let mut dy = Dict::new();
                    dy.insert(key, Node::string(drop));
                    d.insert("Dynamic", Node::Dict(dy));
                }
                Node::Dict(d)
            })
            .collect();
        let mut root = Dict::new();
        root.insert("Actors", Node::Array(list));
        Document { big_endian: false, version: 7, root: Some(Node::Dict(root)) }.write().unwrap()
    }

    fn romfs() -> Mem {
        let steps: &[&str] = &["NotReady", "Ready", "Step01", "Complete"];
        let mut fs = Mem::default();
        fs.0.insert(
            "GameData/GameDataList.Product.100.byml.zs".into(),
            list(&[
                (Kind::Enum, h("Step_SageOfForest"), 0, 0, steps),
                (Kind::Enum, h("Step_SageOfFire"), 0, 0, steps),
                (Kind::Bool, h("ForestTemple_OpenDoor"), 0, 0, &[]),
                (Kind::Bool, h("ForestTemple_IsInBattle"), 0, 1, &[]),
                (Kind::Bool, h("IsTreasureBoxOpen.77"), 0, 0, &[]),
                (Kind::Bool, h("IsTreasureBoxOpen.78"), 0, 0, &[]),
                (Kind::Bool, h("IsTreasureBoxOpen.79"), 0, 0, &[]),
                (Kind::Bool, h("IsTreasureBoxOpen.80"), 0, 0, &[]),
                (Kind::Int, h("DungeonInfo.ForestTemple.SmallKeyNum"), 0, 0, &[]),
                (Kind::Bool, h("IsVisitLocation.ForestTemple"), 0, 0, &[]),
                (Kind::Bool, h("SomeTown_EventSeen"), 0, 0, &[]),
                (Kind::Bool, h("SomeTown_NeverNamed"), 0, 0, &[]),
                (Kind::Bool, h("MiniGame_Fish_GetHeartPiece"), 0, 0, &[]),
                (Kind::Bool, h("MiniGame_Diving_Cleared"), 0, 0, &[]),
                (Kind::Bool, h("MiniGame_HitTarget_Kakariko_Get_Quiver"), 0, 0, &[]),
                (Kind::Bool64, 0x99, 0, 0, &[]),
                (Kind::Bool64, 0x9a, 0, 0, &[]),
            ]),
        );
        fs.0.insert(
            "Event/EventFlow/Dm.bfevfl".into(),
            b"ForestTemple_OpenDoor SageOfForest_IsAfter_Step01 ForestTemple_IsInBattle SomeTown_EventSeen".to_vec(),
        );
        fs.0.insert("Logic/A/B.ainb".into(), b"..SageOfFire_IsCompleted_Exp..".to_vec());
        fs.0.insert(
            "RSDB/Location.Product.100.rstbl.byml.zs".into(),
            b"..Work/Location/ForestTemple.game__location__Location.gyml..".to_vec(),
        );
        let mut row = Dict::new();
        row.insert("__RowId", Node::string("Work/Challenge/SageOfFire.game__challenge__Challenge.gyml"));
        row.insert("DependFlagName", Node::string("SageOfForest_IsCompleted_Exp"));
        fs.0.insert(
            "RSDB/Challenge.Product.100.rstbl.byml.zs".into(),
            Document { big_endian: false, version: 7, root: Some(Node::Array(vec![Node::Dict(row)])) }.write().unwrap(),
        );
        fs.0.insert(
            "Banc/ForestTemple/ForestTemple_Dynamic.bcett.byml.zs".into(),
            map(&[
                ("Obj_TBox_A_01", 77, Some("Item_Range_Bow")),
                ("Obj_TBox_A_01", 78, Some("Item_Rupee_Red")),
                ("Obj_TBox_A_01", 79, Some("Item_Dungeon_SmallKey")),
                ("Obj_TBox_A_01", 80, Some("TBox_Rupee_Red")),
                ("Enemy_Skulltula_Gold", 0x99, None),
            ]),
        );
        fs.0.insert(
            "Banc/KokiriForest/KokiriForest_Child_Dynamic.bcett.byml.zs".into(),
            map(&[
                ("Obj_Heart_Piece", 0x9a, None),
                ("Enemy_Skulltula_Gold", 0x9b, None),
                ("HeartPieceAnchor", 0x9c, None),
                ("HeartPieceAnchor", 0x9d, Some("MiniGame_Fish_GetHeartPiece")),
                ("HeartPieceAnchor", 0x9f, Some("MiniGame_NoSuchSwitch_GetHeartPiece")),
            ]),
        );
        fs.0.insert(
            "Banc/KokiriForest/KokiriForest_Child_Static.bcett.byml.zs".into(),
            map(&[("HeartPieceAnchor", 0x9e, Some("MiniGame_Fish_GetHeartPiece"))]),
        );
        fs
    }

    #[test]
    fn the_catalog_names_groups_chests_and_collectibles() {
        let fs = romfs();
        let (cat, notes) = extract(&fs, None, &["Weapon_Range_Bow", groups::RUPEES, "Item_Scale_Silver"]).unwrap();
        assert!(notes.iter().any(|n| n.contains("1 areas' title cards")), "{notes:?}");
        let forest = cat.groups.iter().find(|g| g.key == "forest_temple").unwrap();
        let names = |fs: &[usize]| fs.iter().map(|&f| cat.flags[f].name.clone()).collect::<Vec<_>>();
        assert_eq!(names(&forest.flags), ["ForestTemple_OpenDoor", "IsVisitLocation.ForestTemple"]);
        assert_eq!(names(&forest.shown), ["ForestTemple_IsInBattle"], "a fight's: shown, not set");
        assert_eq!(forest.chests.len(), 4);
        let bow = &cat.chests[forest.chests[0]];
        assert_eq!((bow.key.as_deref(), bow.matters), (Some("Weapon_Range_Bow"), true));
        assert_eq!(cat.flags[bow.flag].name, "IsTreasureBoxOpen.77");
        assert!(!cat.chests[forest.chests[1]].matters, "rupees do not matter to the story");
        // (what each gives when its row is ticked: the item, its dungeon's small key, an amount of rupees)
        assert_eq!(bow.gives, [Gift::Have { item: "Weapon_Range_Bow".into() }]);
        assert!(cat.chests[forest.chests[1]].gives.is_empty(), "a drop of no known amount gives nothing");
        let key = &cat.chests[forest.chests[2]];
        assert!(key.matters);
        // (the game's own small key: the count held and the count ever got, as its event gives it)
        assert_eq!(key.gives, [Gift::Dungeon { item: "Item_Dungeon_SmallKey_ForestTemple".into() }]);
        assert_eq!(cat.chests[forest.chests[3]].gives, [Gift::Count { item: groups::RUPEES.into(), n: 20 }]);
        let ch = &cat.chapters[forest.steps[0].chapter];
        assert_eq!((cat.flags[ch.flag].name.as_str(), forest.steps[0].to), ("Step_SageOfForest", 3));
        assert_eq!(cat.depends.len(), 1, "the fire waits for the forest");
        assert_eq!(cat.areas.iter().map(|a| a.folder.as_str()).collect::<Vec<_>>(), ["ForestTemple", "KokiriForest"]);
        let kokiri = &cat.areas[1];
        assert_eq!(kokiri.placed.len(), 2, "a skulltula with no flag in the list is left, and a marker with no reward");
        assert_eq!((kokiri.placed[0].kind, kokiri.placed[0].map.as_str()), (Collectible::Heart, "KokiriForest_Child"));
        // (a reward's piece of heart: the switch its marker names, once though two maps' markers name it)
        let reward = &kokiri.placed[1];
        assert_eq!(
            (reward.kind, cat.flags[reward.flag].name.as_str()),
            (Collectible::Heart, "MiniGame_Fish_GetHeartPiece")
        );
        assert!(
            notes.iter().any(|n| n.contains("MiniGame_NoSuchSwitch_GetHeartPiece has no such switch")),
            "{notes:?}"
        );
        assert!(
            notes.iter().any(|n| n.contains("2 pieces of heart (1 of them rewards, and 0 in chests)")),
            "{notes:?}"
        );
        assert_eq!(cat.areas[0].placed[0].kind, Collectible::Skulltula);
        let mut rest = names(&cat.rest);
        rest.sort();
        assert_eq!(rest, ["SomeTown_EventSeen"], "no group's, named: listed apart; unnamed: left");
        let diving = cat.groups.iter().find(|g| g.key == "diving_game").unwrap();
        assert!(
            names(&diving.flags).iter().any(|n| n == "MiniGame_Diving_Cleared"),
            "a prize's switch stays with its game"
        );
        // (a prize no chest gives: its switch named by the table, what it gives; one the editor cannot give, left)
        assert_eq!(cat.prizes.len(), 1, "{notes:?}");
        assert_eq!(cat.flags[cat.prizes[0].flag].name, "MiniGame_Diving_Cleared");
        assert_eq!(cat.prizes[0].gives, [Gift::Have { item: "Item_Scale_Silver".into() }]);
        assert!(notes.iter().any(|n| n.contains("Get_Quiver, Item_Quiver_Small, is not one")), "{notes:?}");
        // (where the game uses them: the flow that names them, its file's name)
        let door = forest.flags[0];
        assert_eq!(cat.flags[door].home.map(|p| cat.places[p].as_str()), Some("Dm"), "named by Event/EventFlow/Dm");
        assert_eq!(cat.flags[bow.flag].home, None, "a chest's flag no file names");
        let back = Catalog::from_json(&cat.to_json()).unwrap();
        assert_eq!(back, cat, "the cache gives the same catalog back");
    }

    #[test]
    fn no_list_no_catalog() {
        assert!(extract(&Mem::default(), None, &[]).is_err());
    }

    #[test]
    fn a_map_not_read_is_no_catalog_and_named() {
        let mut fs = romfs();
        fs.0.insert("Banc/Broken/Broken_Dynamic.bcett.byml.zs".into(), b"not a map".to_vec());
        let err = extract(&fs, None, &[]).unwrap_err();
        assert!(err.contains("1 of the game's maps") && err.contains("Banc/Broken/Broken_Dynamic"), "{err}");
    }
}
