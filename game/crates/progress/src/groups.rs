//! The groups: the story's parts and the side quests, and the words that tell their flags. This table is the only part
//! written by hand (the story's order and the words: names only, no data of the game's): which flags there are, their
//! names, the chests and every text are read from the player's own files.
//!
//! A flag is a group's when its name begins with one of its areas (then `_` or `.`), or `DungeonInfo.<area>.`, or one
//! of its name's parts begins with one of its words (a boss's); else the last group of a chapter its name names
//! (`SageOfWater_EscapeFromWaterTemple` is the Water Temple's; a side quest's drops `SubEvent_`). Collectibles,
//! positional and fight words and talks are no group's ([`collectible`], [`transient`]).

/// A chapter a group moves, and the step it ends at.
#[derive(Debug, Clone, Copy)]
pub struct StepDef {
    /// The chapter's Enum (`Step_<chapter>`).
    pub chapter: &'static str,
    /// The step the group ends at (`None`: the last, `Complete`); an earlier group of the same chapter ends before it.
    pub to: Option<&'static str>,
}

/// A group of the table.
#[derive(Debug, Clone, Copy)]
pub struct GroupDef {
    /// Its key.
    pub key: &'static str,
    /// Its label in English.
    pub label: &'static str,
    /// A side quest.
    pub side: bool,
    /// The chapters it moves.
    pub steps: &'static [StepDef],
    /// Its maps' folders in `Banc/`, also its flags' first word (`ForestTemple_...`, `DungeonInfo.ForestTemple.`).
    pub areas: &'static [&'static str],
    /// Other first words of a name's parts that are its (a boss's).
    pub words: &'static [&'static str],
    /// What Link has after it that no chest of its gives (the Inventory editor's names).
    pub rewards: &'static [&'static str],
    /// First words of names shown with it but never set by its switch (a boss rush's records).
    pub shown: &'static [&'static str],
}

const fn step(chapter: &'static str) -> StepDef {
    StepDef { chapter, to: None }
}

const fn step_to(chapter: &'static str, to: &'static str) -> StepDef {
    StepDef { chapter, to: Some(to) }
}

const fn story(
    key: &'static str,
    label: &'static str,
    steps: &'static [StepDef],
    areas: &'static [&'static str],
    words: &'static [&'static str],
    rewards: &'static [&'static str],
) -> GroupDef {
    GroupDef { key, label, side: false, steps, areas, words, rewards, shown: &[] }
}

const fn side(
    key: &'static str,
    label: &'static str,
    steps: &'static [StepDef],
    areas: &'static [&'static str],
    rewards: &'static [&'static str],
) -> GroupDef {
    GroupDef { key, label, side: true, steps, areas, words: &[], rewards, shown: &[] }
}

/// The groups, the story's in its order, then the side quests (their own chapters, never moved by the story's groups).
///
/// The split chapters' steps are read from where the game uses them: the Door of Time's Step05 is the Song of Time
/// learnt with the door still shut (the altar's event opens it, Step06, and the Master Sword ends it); `SageOfWater` to
/// Step05 is the Ice Cavern (Iron Boots, Serenade), `SageOfShadow` to `GetGlassTruth` the Bottom of the Well,
/// `SageOfSpirit` to Step03 Gerudo Fortress (the card) and to Step07_00 the child's Spirit Temple.
pub const GROUPS: &[GroupDef] = &[
    story(
        "deku_tree",
        "Deku Tree",
        &[step("Step_Meet_DekuTree"), step("Step_Get_StoneOfForest")],
        &["InsideTheDekuTree"],
        &["Gohma"],
        &["Weapon_Sword_Kokiri", "Weapon_Shield_Deku", "Item_Ocarina_Fairy", "Item_Stone_Forest"],
    ),
    story(
        "hyrule_castle",
        "Hyrule Castle",
        &[step("Step_Goto_HyruleCastle"), step_to("Step_DoorOfTime", "Step02")],
        &["HyruleCastle"],
        &[],
        &["Item_ZeldaLetter", "Item_Melody_ZeldaLullaby"],
    ),
    story(
        "dodongos_cavern",
        "Dodongo's Cavern",
        &[step("Step_Get_StoneOfFire")],
        &["DodongoCavern"],
        &["KingDodongo"],
        &["Item_Melody_SariaSong", "Item_Gauntlet_Goron", "Item_Stone_Fire"],
    ),
    GroupDef {
        key: "jabu_jabu",
        label: "Jabu-Jabu's Belly",
        side: false,
        steps: &[step("Step_Get_StoneOfWater")],
        areas: &["InsideJabuJabuBelly", "Insidejabujabu"],
        words: &["Barinade"],
        rewards: &["Item_Stone_Water"],
        // (the game's own spelling, for its lift's switches)
        shown: &["InsidejaubjabuBelly"],
    },
    story(
        "ocarina_of_time",
        "Ocarina of Time",
        &[step_to("Step_DoorOfTime", "Step05")],
        &[],
        &[],
        &["Item_Ocarina_Time", "Item_Melody_TimeSong"],
    ),
    story(
        "door_of_time",
        "Door of Time",
        &[step("Step_DoorOfTime")],
        &["DoorOfTime", "TimeTemple"],
        &["TimeTempleDoor", "TimeTemple_DeleteLightShaft"],
        &["Weapon_Sword_Master"],
    ),
    story(
        "forest_temple",
        "Forest Temple",
        &[step("Step_SageOfForest")],
        &["ForestTemple"],
        &["PhantomGanon"],
        &["Item_Hookshot", "Item_Melody_ForestMinuet", "Item_Medal_Forest", "Item_Melody_LightPrelude"],
    ),
    story(
        "fire_temple",
        "Fire Temple",
        &[step("Step_SageOfFire")],
        &["FireTemple"],
        &["Volvagia"],
        &["Armor_Adult_Goron", "Item_Melody_FireBolero", "Item_Medal_Fire"],
    ),
    story(
        "ice_cavern",
        "Ice Cavern",
        &[step_to("Step_SageOfWater", "Step05")],
        &["IceCavern"],
        &[],
        &["Armor_Adult_HeavyBoot", "Armor_Adult_Zora", "Item_Melody_WaterSerenade"],
    ),
    story(
        "water_temple",
        "Water Temple",
        &[step("Step_SageOfWater")],
        &["WaterTemple"],
        &["Morpha"],
        &["Item_Medal_Water"],
    ),
    story(
        "bottom_of_the_well",
        "Bottom of the Well",
        &[step_to("Step_SageOfShadow", "GetGlassTruth")],
        &["BottomOfTheWell"],
        &[],
        &["Item_GlassTruth"],
    ),
    story(
        "shadow_temple",
        "Shadow Temple",
        &[step("Step_SageOfShadow")],
        &["ShadowTemple"],
        &["BongoBongo"],
        &["Item_Melody_ShadowNocturne", "Item_Medal_Shadow"],
    ),
    story(
        "gerudo_fortress",
        "Gerudo Fortress",
        &[step_to("Step_SageOfSpirit", "Step03")],
        &["GerudoFortress", "GerudoValley"],
        &[],
        &["Item_Token_Gerudo"],
    ),
    story(
        "spirit_temple_child",
        "Spirit Temple (child)",
        &[step_to("Step_SageOfSpirit", "Step07_00")],
        &["DesertColossus"],
        &[],
        &["Item_Melody_SpiritRequiem", "Armor_Adult_Gauntlet_Silver"],
    ),
    story(
        "spirit_temple_adult",
        "Spirit Temple (adult)",
        &[step("Step_SageOfSpirit")],
        &["SpiritTemple"],
        &["Twinrova", "KotakeKoume"],
        &["Weapon_Shield_Mirror", "Item_Medal_Spirit"],
    ),
    story(
        "ganons_castle",
        "Ganon's Castle",
        &[step("Step_AllSage")],
        &["InsideGanonCastle", "GanonCastle"],
        &[],
        &["Item_Medal_Light", "Item_Arrow_Light"],
    ),
    story(
        "ganon",
        "Ganon",
        &[step("Step_Defeat_Ganon"), step("Step_EscapeFromCrumblingGanonCastle")],
        &["FinalBattleField", "EscapeFromCrumblingGanonCastle"],
        &["DungeonBossGanon", "DungeonBossGanondorf", "FinalBattle"],
        &[],
    ),
    side("epona", "Epona", &[step("Step_Get_Epona")], &["LonLonRanch"], &["Item_Melody_EponaSong"]),
    side(
        "biggorons_sword",
        "Biggoron's Sword",
        &[step("Step_SubEvent_GetSwordBigGoron")],
        &[],
        &["Weapon_Sword_Biggoron"],
    ),
    side("masks", "Masks", &[step("Step_SubEvent_MaskSalesman")], &[], &[]),
    side("scarecrow", "Scarecrow", &[step("Step_SubEvent_GetScarecrow")], &[], &[]),
    side("song_of_storms", "Song of Storms", &[step("Step_SubEvent_GetStormSong")], &[], &["Item_Melody_StormSong"]),
    side(
        "great_fairies",
        "Great Fairies",
        &[step("Step_Meet_GreatFairy")],
        &[],
        &[
            "Item_FairyBless_MP",
            "Item_FairyBless_MPDouble",
            "Item_FairyBless_DefenseDouble",
            "Item_DinFire",
            "Item_FaroreWind",
            "Item_NayruLove",
        ],
    ),
    side("fire_arrows", "Fire Arrows", &[step("Step_SubEvent_GetFireArrow")], &[], &["Item_Arrow_Fire"]),
    side("ice_arrows", "Ice Arrows", &[step("Step_SubEvent_GetIceArrow")], &[], &["Item_Arrow_Ice"]),
    side("gerudo_training_ground", "Gerudo Training Ground", &[], &["GerudoTrainingGround"], &[]),
    side("running_race", "Running race", &[step("Step_SubEvent_RunningRace")], &[], &[]),
    side("richard", "Richard (the dog)", &[step("Step_SubEvent_FindRichard")], &[], &[]),
    side("poe_hunting", "Poe hunting", &[step("Step_SubEvent_GhostShop")], &[], &["Item_Bottle"]),
    side("diving_game", "Diving game", &[step("Step_MiniGame_Diving")], &[], &[]),
    side("fishing", "Fishing", &[step("Step_MiniGame_Fishing")], &[], &[]),
    side("target_shooting", "Target shooting", &[step("Step_MiniGame_HitTarget")], &[], &[]),
    GroupDef {
        key: "boss_rush",
        label: "Boss rush",
        side: true,
        steps: &[step("Step_SubEvent_AllBossBattle")],
        areas: &[],
        words: &[],
        rewards: &[],
        shown: &["DreamWorld", "DreamBossStage", "Npc_Dream"],
    },
];

/// The actors placed in the maps that are collectibles: a Gold Skulltula, and a piece of heart lying in the world.
pub const SKULLTULA_ACTORS: &[&str] = &["Enemy_Skulltula_Gold"];
/// Pieces of heart: every placed actor whose name begins so (`Obj_Heart_Piece`, `Obj_Heart_Piece_Digging_Hole`, the
/// valley's own) or is one of [`HEART_ACTORS`].
pub const HEART_PREFIX: &str = "Obj_Heart_Piece";
/// Pieces of heart placed under other names (`HeartPieceAnchor`: a piece's map marker; one that names a reward's switch
/// is that reward's piece, read apart).
pub const HEART_ACTORS: &[&str] = &["Obj_GerudoValley_Heart_Piece", "HeartPieceAnchor"];

/// Pieces of heart and Gold Skulltulas are collectibles, not the story's: no group takes a flag whose name says one, or
/// a chest that gives one.
#[must_use]
pub fn collectible(name: &str) -> bool {
    const WORDS: [&str; 7] =
        ["HeartPiece", "Heart_Piece", "PieceOfHeart", "Skulltula_Gold", "GoldSkulltula", "Token_Gold", "Sta_Gold"];
    WORDS.iter().any(|w| name.contains(w))
}

/// The names of the flags a finished game leaves off (where Link is, a fight going on, a puzzle's reset) and the talks
/// had (`HaveTalked`: a conversation's, not progress): no group sets them. Checked on a finished save: what a dungeon's
/// names with these words hold there is off.
#[must_use]
pub fn transient(name: &str) -> bool {
    const WORDS: [&str; 19] = [
        "InBattle",
        "PlayerIs",
        "PlayerPos",
        "IsPlayerIn",
        "IsIn",
        "AreaCheck",
        "CameraInArea",
        "CorrectArea",
        "WasReset",
        "FightBegain",
        "NearThe",
        "_Near",
        "IsNear",
        "IsGoing",
        "OnLink",
        "OnPlayer",
        "_Playing",
        "IsBottom",
        "IsRightSide",
    ];
    name.starts_with("HaveTalked") || WORDS.iter().any(|w| name.contains(w))
}

/// Whether one of `name`'s parts (split at `_`, `.`, `[` and `]`) begins with `w` at a part's start.
fn has_part(name: &str, w: &str) -> bool {
    let b = name.as_bytes();
    let sep = |c: u8| matches!(c, b'_' | b'.' | b'[' | b']');
    let mut i = 0;
    while i < b.len() {
        if b[i..].starts_with(w.as_bytes()) {
            return true;
        }
        while i < b.len() && !sep(b[i]) {
            i += 1;
        }
        while i < b.len() && sep(b[i]) {
            i += 1;
        }
    }
    false
}

/// `name` begins with `word`, then `_`, `.` or its end.
fn begins_with_word(name: &str, word: &str) -> bool {
    name.strip_prefix(word).is_some_and(|rest| rest.is_empty() || rest.starts_with(['_', '.']))
}

/// A kept switch's group by its name: the first whose area or word it begins with; else the last group of a chapter its
/// name names (`SageOfWater_EscapeFromWaterTemple` is the Water Temple's, not the Ice Cavern's). An area's title card
/// seen (`IsVisitLocation.<area>`) is its dungeon's group's. `None`: no group's.
#[must_use]
pub fn group_of(name: &str) -> Option<usize> {
    if collectible(name) || transient(name) {
        return None;
    }
    if let Some(area) = name.strip_prefix("IsVisitLocation.") {
        return GROUPS.iter().position(|g| g.areas.contains(&area));
    }
    for (i, g) in GROUPS.iter().enumerate() {
        for area in g.areas {
            if begins_with_word(name, area) || name.starts_with(&format!("DungeonInfo.{area}.")) {
                return Some(i);
            }
        }
        if g.words.iter().any(|w| has_part(name, w)) {
            return Some(i);
        }
    }
    for (i, g) in GROUPS.iter().enumerate().rev() {
        for s in g.steps {
            let word = s.chapter.trim_start_matches("Step_");
            if name.contains(word) {
                return Some(i);
            }
            // (GetSwordBigGoron_...: a side quest's)
            if let Some(w) = word.strip_prefix("SubEvent_")
                && name.contains(w)
            {
                return Some(i);
            }
        }
    }
    None
}

/// The group whose maps' folder or shown words a name begins with (its rooms' state, a boss rush's records): its flags
/// listed with it, left as they are by its switch.
#[must_use]
pub fn shown_group(name: &str) -> Option<usize> {
    GROUPS.iter().position(|g| g.areas.iter().chain(g.shown).any(|w| begins_with_word(name, w)))
}

/// The group whose maps are in the `Banc/` folder `folder`.
#[must_use]
pub fn group_of_area(folder: &str) -> Option<usize> {
    GROUPS.iter().position(|g| g.areas.contains(&folder))
}

/// The Inventory editor's item (one had or not) a chest's drop is (`game_core::travel::INVENTORY_ITEMS`' spelling):
/// the drop itself, or `Item_X` as `Weapon_X`, `Armor_Adult_X` or `Armor_Child_X` (a chest gives `Item_Range_Bow`, the
/// editor knows `Weapon_Range_Bow`). `items` is the editor's list.
#[must_use]
pub fn chest_key(drop: &str, items: &[&str]) -> Option<String> {
    let mut spellings = vec![drop.to_owned()];
    if let Some(rest) = drop.strip_prefix("Item_") {
        for p in ["Weapon_", "Armor_Adult_", "Armor_Child_"] {
            spellings.push(format!("{p}{rest}"));
        }
    }
    spellings.into_iter().find(|s| items.contains(&s.as_str()))
}

/// The rupees, in the Inventory editor's list (`game_core::travel::RUPEE_ITEM`).
pub const RUPEES: &str = "PlayerStatus.CurrentRupee";

/// What a chest's drop gives that is an amount of a counted item (rupees, ammunition), by the drop's name: the
/// editor's item and how many (the game's own words for them: "Three Deku Nuts", "Five Bombs").
#[must_use]
pub fn chest_amount(drop: &str) -> Option<(&'static str, i32)> {
    Some(match drop {
        "TBox_Rupee_Green" => (RUPEES, 1),
        "TBox_Rupee_Blue" => (RUPEES, 5),
        "TBox_Rupee_Red" => (RUPEES, 20),
        "TBox_Rupee_Purple" => (RUPEES, 50),
        "TBox_Rupee_Gold" => (RUPEES, 200),
        "TBox_DekuNutBundle" => ("Item_DekuNut", 3),
        "Item_DekuStickBundle_Small" => ("Item_DekuStick", 3),
        "Item_BombBundle_Small" => ("Item_Bomb", 5),
        "Item_BombchuBundle_Small" => ("Item_Bombchu", 5),
        "TBox_ArrowBundle_Medium" => ("Item_Arrow_Normal", 10),
        "TBox_ArrowBundle_Large" => ("Item_Arrow_Normal", 30),
        _ => return None,
    })
}

/// What a chest's drop of a dungeon's gives: its `DungeonInfo.<dungeon>.` flag's name's end and its kind (a small key
/// counted, the others had).
#[must_use]
pub fn chest_dungeon(drop: &str) -> Option<(&'static str, bool)> {
    Some(match drop {
        "Item_Dungeon_SmallKey" => ("SmallKeyNum", true),
        "Item_Dungeon_BossKey" => ("IsGetBossKey", false),
        "Item_Dungeon_Map" => ("IsGetMap", false),
        "Item_Dungeon_Compass" => ("IsGetCompass", false),
        _ => return None,
    })
}

/// What a prize gives: one of the Inventory editor's items had, an amount of a counted one (a bottle: one more), or the
/// next of an upgrade's sizes.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PrizeOf {
    /// An item, had.
    Have(&'static str),
    /// An amount of a counted item.
    Count(&'static str, i32),
    /// The next size above the one Link has, of these in order (the game's flows give the next one, whichever).
    Upgrade(&'static [&'static str]),
}

/// The quivers, smallest first.
pub const QUIVERS: &[&str] = &["Item_Quiver_Small", "Item_Quiver_Medium", "Item_Quiver_Large"];
/// The Deku Seed bullet bags.
pub const BULLET_BAGS: &[&str] = &["Item_BulletBag_Small", "Item_BulletBag_Medium", "Item_BulletBag_Large"];
/// The bomb bags.
pub const BOMB_BAGS: &[&str] = &["Item_BombBag_Small", "Item_BombBag_Medium", "Item_BombBag_Large"];
/// What holds Deku Sticks.
pub const STICK_BAGS: &[&str] = &["Item_StickBag_Small", "Item_StickBag_Medium", "Item_StickBag_Large"];
/// What holds Deku Nuts.
pub const NUT_BAGS: &[&str] = &["Item_NutBag_Small", "Item_NutBag_Medium", "Item_NutBag_Large"];

/// The prizes no chest gives: a switch the game sets as it hands an item over (a mini-game won, a reward of tokens), and
/// what it gives. Read from the event flows: the switch set next to the hand-over of the item (`NpcCommon_HandOver_*`'s
/// `ReveiveItem`, `GetInEvent_*`'s `ActorName`, the Skulltula House's `TakenRewardActor`). Ticked, its row gives it;
/// unticked, takes it back. Left out: the consumables' bundles (Bombchu Bowling's first prize, the 40 tokens'), and the
/// pieces of heart (the maps' markers name those: `HeartPieceAnchor`).
pub const PRIZES: &[(&str, PrizeOf)] = &[
    // (the cucco lady's, Talon's: a bottle, empty or with milk in it)
    ("MiniGame_CatchCucco_IsCompleted", PrizeOf::Count("Item_Bottle", 1)),
    ("IsClear_Minigame_FindOutCucco", PrizeOf::Count("Item_Bottle", 1)),
    ("MiniGame_Diving_Cleared", PrizeOf::Have("Item_Scale_Silver")),
    ("MiniGame_Fishing_GetGoldScale", PrizeOf::Have("Item_Scale_Gold")),
    ("MiniGame_HitTarget_HrlCity_Get_BulletBag", PrizeOf::Upgrade(BULLET_BAGS)),
    ("LostWood_HitTargetOfDekuScrub_FirstClear", PrizeOf::Upgrade(BULLET_BAGS)),
    ("MiniGame_HitTarget_Kakariko_Get_Quiver", PrizeOf::Upgrade(QUIVERS)),
    ("MiniGame_HorseBackArchery_Get_Quiver", PrizeOf::Upgrade(QUIVERS)),
    // (the second win's: the first gives Bombchus, the third the piece of heart)
    ("MiniGame_BombchuBowling_ClearSecondTime", PrizeOf::Upgrade(BOMB_BAGS)),
    ("GoronCity_GetBombBag_fromGoron006", PrizeOf::Upgrade(BOMB_BAGS)),
    ("LostWood_ScrubForestStage_SkullMaskEventLaunched", PrizeOf::Upgrade(STICK_BAGS)),
    ("LostWood_ScrubForestStage_TrueMaskEventLaunched", PrizeOf::Upgrade(NUT_BAGS)),
    ("KakarikoVillage_GatheringTokenGold_GetReward10", PrizeOf::Have("Item_Wallet_Medium")),
    ("KakarikoVillage_GatheringTokenGold_GetReward20", PrizeOf::Have("Item_AgonyStone")),
    ("KakarikoVillage_GatheringTokenGold_GetReward30", PrizeOf::Have("Item_Wallet_Large")),
];

/// The counted items of the editor's list: a chest that gives one of these gives an amount, not a thing Link has or not
/// (no chest of the story's).
pub const COUNTED: &[&str] = &[
    "Item_DekuStick",
    "Item_DekuNut",
    "Item_Bomb",
    "Item_Bombchu",
    "Item_DekuSeed",
    "Item_Arrow_Normal",
    "Item_MagicBean",
    "Item_Token_Gold",
    "Item_Bottle",
];

#[cfg(test)]
mod tests {
    use super::*;

    fn named(name: &str) -> Option<&'static str> {
        group_of(name).map(|g| GROUPS[g].key)
    }

    #[test]
    fn a_flag_goes_to_its_area_its_words_or_its_chapter() {
        assert_eq!(named("ForestTemple_OpenDoor_01"), Some("forest_temple"));
        assert_eq!(named("DungeonInfo.ForestTemple.IsGetMap"), Some("forest_temple"));
        assert_eq!(named("ForestTempleX_Door"), None, "a word, not a beginning");
        assert_eq!(named("HavePlayedEvent.Dm_PhantomGanon_Start"), Some("forest_temple"), "the boss's word");
        assert_eq!(named("SageOfWater_EscapeFromWaterTemple"), Some("water_temple"), "the chapter's last group");
        assert_eq!(
            named("GetSwordBigGoron_TalkedToKing"),
            Some("biggorons_sword"),
            "a side quest's, without SubEvent_"
        );
        assert_eq!(named("IsVisitLocation.ForestTemple"), Some("forest_temple"));
        assert_eq!(named("IsVisitLocation.KokiriForest"), None, "an overworld area's title card");
    }

    #[test]
    fn collectibles_places_fights_and_talks_are_no_groups() {
        assert_eq!(named("ForestTemple_HeartPiece_01"), None);
        assert_eq!(named("ForestTemple_IsInBattle"), None);
        assert_eq!(named("HaveTalked_ForestTemple_Saria"), None);
        assert_eq!(shown_group("ForestTemple_IsInBattle").map(|g| GROUPS[g].key), Some("forest_temple"));
        assert_eq!(shown_group("DreamWorld_Record_Gohma").map(|g| GROUPS[g].key), Some("boss_rush"));
    }

    #[test]
    fn a_chests_drop_is_spelled_as_the_inventory_editor_spells_it() {
        let items = ["Weapon_Range_Bow", "Item_Hookshot", "Armor_Adult_HeavyBoot"];
        assert_eq!(chest_key("Item_Range_Bow", &items).as_deref(), Some("Weapon_Range_Bow"));
        assert_eq!(chest_key("Item_Hookshot", &items).as_deref(), Some("Item_Hookshot"));
        assert_eq!(chest_key("Item_HeavyBoot", &items).as_deref(), Some("Armor_Adult_HeavyBoot"));
        assert_eq!(chest_key("Item_Rupee_Red", &items), None);
    }

    #[test]
    fn every_groups_key_is_its_own_and_its_rewards_are_the_editors() {
        let mut keys: Vec<_> = GROUPS.iter().map(|g| g.key).collect();
        keys.sort_unstable();
        keys.dedup();
        assert_eq!(keys.len(), GROUPS.len());
        assert!(GROUPS.iter().all(|g| g.steps.len() <= 2));
    }
}
