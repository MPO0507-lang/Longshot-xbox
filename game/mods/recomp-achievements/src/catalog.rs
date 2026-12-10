//! Achievement and leaderboard definitions for Longshot's Recomp Achievements set.
//!
//! Every trigger is expressed in terms of [`FlagReader`] over verified names in `game/modapi/flag-names.tsv`, so the
//! entire 60-achievement + 6-leaderboard catalog can be unit-tested offline without a game dump.

/// Read-only view of the game's flags used to evaluate achievement and leaderboard rules.
pub trait FlagReader {
    /// Reads a `bool`, `int`, `uint`, or `enum` hash flag.
    fn get(&self, name: &str) -> Option<i64>;
    /// Evaluates a `boolexp` flag from the game's `GameDataList`.
    fn evaluate(&self, name: &str) -> Option<bool>;
    /// Reads an `enum` flag's current symbolic name from the game's `GameDataList`.
    fn enum_value(&self, name: &str) -> Option<String>;
}

/// Expected flag kind for static validation against `game/modapi/flag-names.tsv`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ExpectedKind {
    /// `bool` flag (`0` or `1`).
    Bool,
    /// `int` or `uint` flag.
    Int,
    /// `enum` flag read via `enum_value`.
    Enum,
    /// `boolexp` flag evaluated via `evaluate`.
    BoolExp,
}

/// One declarative achievement rule in the catalog.
#[derive(Debug, Clone, Copy)]
pub struct AchievementRule {
    /// Stable event name matching `list.json`.
    pub event: &'static str,
    /// Whether this rule depends on `GameDataList` (`enum_value` or `evaluate`).
    pub needs_data_list: bool,
    /// Pure evaluation function returning `Some(true)` when satisfied, `Some(false)` when not satisfied,
    /// or `None` if a required flag / `GameDataList` is not readable yet.
    pub check: fn(&dyn FlagReader) -> Option<bool>,
}

/// One leaderboard rule in the catalog.
#[derive(Debug, Clone, Copy)]
pub struct LeaderboardRule {
    /// Board id matching `list.json` (`1..=6`).
    pub id: u32,
    /// Whether smaller positive values are better (times).
    pub lower_is_better: bool,
    /// Reads the current recorded best value in the board's declared integer unit (`None` when no valid record exists).
    pub read: fn(&dyn FlagReader) -> Option<i32>,
}

const CORE_SONGS: &[&str] = &[
    "IsGet.Item_Melody_ZeldaLullaby",
    "IsGet.Item_Melody_EponaSong",
    "IsGet.Item_Melody_SariaSong",
    "IsGet.Item_Melody_SunSong",
    "IsGet.Item_Melody_TimeSong",
    "IsGet.Item_Melody_StormSong",
    "IsGet.Item_Melody_ForestMinuet",
    "IsGet.Item_Melody_FireBolero",
    "IsGet.Item_Melody_WaterSerenade",
    "IsGet.Item_Melody_ShadowNocturne",
    "IsGet.Item_Melody_SpiritRequiem",
    "IsGet.Item_Melody_LightPrelude",
];

const BOTTLE_SLOTS: &[&str] = &[
    "PlayerStatus.AssignableItem.BottleInfo.BottleA.IsValid",
    "PlayerStatus.AssignableItem.BottleInfo.BottleB.IsValid",
    "PlayerStatus.AssignableItem.BottleInfo.BottleC.IsValid",
    "PlayerStatus.AssignableItem.BottleInfo.BottleD.IsValid",
    "PlayerStatus.AssignableItem.BottleInfo.BottleE.IsValid",
];

const VISIT_LOCATIONS: &[&str] = &[
    "IsVisitLocation.BottomOfTheWell",
    "IsVisitLocation.DeathMountainCrater",
    "IsVisitLocation.DeathMountainTrail",
    "IsVisitLocation.DesertColossus",
    "IsVisitLocation.DodongoCavern",
    "IsVisitLocation.DreamWorld",
    "IsVisitLocation.FireTemple",
    "IsVisitLocation.ForestTemple",
    "IsVisitLocation.GanonCastle",
    "IsVisitLocation.GerudoFortress",
    "IsVisitLocation.GerudoTrainingGround",
    "IsVisitLocation.GerudoValley",
    "IsVisitLocation.GoronCity",
    "IsVisitLocation.Graveyard",
    "IsVisitLocation.HountedWasteland",
    "IsVisitLocation.HyruleCastle",
    "IsVisitLocation.HyruleField",
    "IsVisitLocation.IceCavern",
    "IsVisitLocation.IngoRanch",
    "IsVisitLocation.InsideGanonCastle",
    "IsVisitLocation.InsideJabuJabuBelly",
    "IsVisitLocation.InsideTheDekuTree",
    "IsVisitLocation.KakarikoVillage",
    "IsVisitLocation.KokiriForest",
    "IsVisitLocation.LakeHylia",
    "IsVisitLocation.LonLonRanch",
    "IsVisitLocation.LostWood",
    "IsVisitLocation.Market",
    "IsVisitLocation.SacredForestMeadow",
    "IsVisitLocation.ShadowTemple",
    "IsVisitLocation.SpiritTemple",
    "IsVisitLocation.TimeTemple",
    "IsVisitLocation.WaterTemple",
    "IsVisitLocation.ZoraDomain",
    "IsVisitLocation.ZoraFountain",
    "IsVisitLocation.ZoraRiver",
];

fn flag_bool(r: &dyn FlagReader, name: &str) -> Option<bool> {
    r.get(name).map(|v| v != 0)
}

fn flag_ge(r: &dyn FlagReader, name: &str, min: i64) -> Option<bool> {
    r.get(name).map(|v| v >= min)
}

fn flag_enum_eq(r: &dyn FlagReader, name: &str, expected: &str) -> Option<bool> {
    r.enum_value(name).map(|v| v == expected)
}

fn all_bools(r: &dyn FlagReader, names: &[&str]) -> Option<bool> {
    let mut all = true;
    for name in names {
        if !flag_bool(r, name)? {
            all = false;
        }
    }
    Some(all)
}

fn any_bool(r: &dyn FlagReader, names: &[&str]) -> Option<bool> {
    let mut seen_any = false;
    for name in names {
        if let Some(v) = flag_bool(r, name) {
            seen_any = true;
            if v {
                return Some(true);
            }
        }
    }
    seen_any.then_some(false)
}

fn time_ms(r: &dyn FlagReader, min_flag: &str, sec_flag: &str, ms_flag: &str) -> Option<i32> {
    let min = r.get(min_flag)?;
    let sec = r.get(sec_flag)?;
    let ms = r.get(ms_flag)?;
    if min < 0 || sec < 0 || ms < 0 || sec >= 60 || ms >= 1000 {
        return None;
    }
    let total = min.checked_mul(60_000)?.checked_add(sec.checked_mul(1_000)?)?.checked_add(ms)?;
    if total <= 0 {
        return None;
    }
    i32::try_from(total).ok()
}

fn positive_i32(r: &dyn FlagReader, name: &str) -> Option<i32> {
    let v = r.get(name)?;
    (v > 0).then(|| i32::try_from(v).ok()).flatten()
}

/// All 60 achievements (50 main + 10 bonus), in the same order as `list.json`.
pub const ACHIEVEMENTS: &[AchievementRule] = &[
    // ---- 1. Story & Progression (14) ----
    AchievementRule {
        event: "story_deku_tree",
        needs_data_list: true,
        check: |r| flag_enum_eq(r, "Step_Get_StoneOfForest", "Complete"),
    },
    AchievementRule {
        event: "story_hyrule_castle",
        needs_data_list: true,
        check: |r| flag_enum_eq(r, "Step_Goto_HyruleCastle", "Complete"),
    },
    AchievementRule {
        event: "story_dodongo",
        needs_data_list: true,
        check: |r| flag_enum_eq(r, "Step_Get_StoneOfFire", "Complete"),
    },
    AchievementRule {
        event: "story_jabu_jabu",
        needs_data_list: true,
        check: |r| flag_enum_eq(r, "Step_Get_StoneOfWater", "Complete"),
    },
    AchievementRule {
        event: "story_master_sword",
        needs_data_list: true,
        check: |r| flag_enum_eq(r, "Step_DoorOfTime", "Complete"),
    },
    AchievementRule {
        event: "story_forest_temple",
        needs_data_list: true,
        check: |r| flag_enum_eq(r, "Step_SageOfForest", "Complete"),
    },
    AchievementRule {
        event: "story_fire_temple",
        needs_data_list: true,
        check: |r| flag_enum_eq(r, "Step_SageOfFire", "Complete"),
    },
    AchievementRule {
        event: "story_ice_cavern",
        needs_data_list: false,
        check: |r| flag_bool(r, "IsGet.Armor_Adult_HeavyBoot"),
    },
    AchievementRule {
        event: "story_water_temple",
        needs_data_list: true,
        check: |r| flag_enum_eq(r, "Step_SageOfWater", "Complete"),
    },
    AchievementRule {
        event: "story_bottom_of_well",
        needs_data_list: true,
        check: |r| flag_enum_eq(r, "Step_SubEvent_GetGlassTruth", "Complete"),
    },
    AchievementRule {
        event: "story_shadow_temple",
        needs_data_list: true,
        check: |r| flag_enum_eq(r, "Step_SageOfShadow", "Complete"),
    },
    AchievementRule {
        event: "story_spirit_temple",
        needs_data_list: true,
        check: |r| flag_enum_eq(r, "Step_SageOfSpirit", "Complete"),
    },
    AchievementRule {
        event: "story_tower_escape",
        needs_data_list: true,
        check: |r| flag_enum_eq(r, "Step_EscapeFromCrumblingGanonCastle", "Complete"),
    },
    AchievementRule {
        event: "story_ganon",
        needs_data_list: true,
        check: |r| flag_enum_eq(r, "Step_Defeat_Ganon", "Complete"),
    },
    // ---- 2. Side Quests & Companions (11) ----
    AchievementRule {
        event: "quest_epona",
        needs_data_list: true,
        check: |r| flag_enum_eq(r, "Step_Get_Epona", "Complete"),
    },
    AchievementRule {
        event: "quest_biggoron",
        needs_data_list: true,
        check: |r| flag_enum_eq(r, "Step_SubEvent_GetSwordBigGoron", "Complete"),
    },
    AchievementRule {
        event: "quest_masks",
        needs_data_list: true,
        check: |r| flag_enum_eq(r, "Step_SubEvent_MaskSalesman", "Complete"),
    },
    AchievementRule {
        event: "quest_scarecrow",
        needs_data_list: true,
        check: |r| r.evaluate("SubEvent_GetScarecrow_IsCompleted_Exp"),
    },
    AchievementRule {
        event: "quest_richard",
        needs_data_list: true,
        check: |r| flag_enum_eq(r, "Step_SubEvent_FindRichard", "Complete"),
    },
    AchievementRule {
        event: "quest_cucco_roundup",
        needs_data_list: false,
        check: |r| flag_bool(r, "MiniGame_CatchCucco_IsCompleted"),
    },
    AchievementRule {
        event: "quest_great_fairy_magic",
        needs_data_list: true,
        check: |r| r.evaluate("Meet_GreatFairy_IsAfter_GetFairyBreath_Exp"),
    },
    AchievementRule {
        event: "quest_big_poes",
        needs_data_list: true,
        check: |r| flag_enum_eq(r, "Step_SubEvent_GhostShop", "Complete"),
    },
    AchievementRule {
        event: "quest_gerudo_card",
        needs_data_list: false,
        check: |r| flag_bool(r, "IsGet.Item_Token_Gerudo"),
    },
    AchievementRule {
        event: "quest_sun_song",
        needs_data_list: true,
        check: |r| flag_enum_eq(r, "Step_SubEvent_GetMelodySun", "Complete"),
    },
    AchievementRule { event: "quest_all_songs", needs_data_list: false, check: |r| all_bools(r, CORE_SONGS) },
    // ---- 3. Minigames & Skill Trials (9) ----
    AchievementRule {
        event: "minigame_dampe_race",
        needs_data_list: true,
        check: |r| {
            let cleared = r.evaluate("MiniGame_DampeRace_IsClearLeastOnce")?;
            if !cleared {
                return Some(false);
            }
            let ms = time_ms(
                r,
                "MiniGame_DampeRace_BestTime_Minutes",
                "MiniGame_DampeRace_BestTime_Second",
                "MiniGame_DampeRace_BestTime_MilliSecond",
            )?;
            Some(ms <= 60_000)
        },
    },
    AchievementRule {
        event: "minigame_horse_race",
        needs_data_list: true,
        check: |r| flag_enum_eq(r, "Step_MiniGame_HorseRace", "Complete"),
    },
    AchievementRule {
        event: "minigame_horseback_archery",
        needs_data_list: false,
        check: |r| flag_ge(r, "MiniGame_HorsebackArchery_BestScore", 1500),
    },
    AchievementRule {
        event: "minigame_shooting_both",
        needs_data_list: false,
        check: |r| {
            all_bools(r, &["MiniGame_HitTarget_HrlCity_FirstTimeClear", "MiniGame_HitTarget_Kakariko_FirstTimeClear"])
        },
    },
    AchievementRule {
        event: "minigame_bombchu_bowling",
        needs_data_list: false,
        check: |r| flag_bool(r, "MiniGame_BombchuBowling_ClearFirstTime"),
    },
    AchievementRule {
        event: "minigame_frogs",
        needs_data_list: true,
        check: |r| flag_enum_eq(r, "Step_MiniGame_FrogTenors", "Complete"),
    },
    AchievementRule {
        event: "minigame_diving",
        needs_data_list: false,
        check: |r| flag_bool(r, "HavePlayedEvent.MiniGame_Diving_Clear"),
    },
    AchievementRule {
        event: "minigame_skull_kid",
        needs_data_list: true,
        check: |r| flag_enum_eq(r, "Step_Minigame_SkullKidSession", "Complete"),
    },
    AchievementRule {
        event: "minigame_treasure_shop",
        needs_data_list: false,
        check: |r| flag_bool(r, "HavePlayedEvent.MiniGame_ChoiceTreasure_OpenClearTreasureBox"),
    },
    // ---- 4. Collection, Gear & Exploration (16) ----
    AchievementRule {
        event: "collect_skulltula_10",
        needs_data_list: false,
        check: |r| flag_ge(r, "PouchData.Item_Token_Gold.StockNum", 10),
    },
    AchievementRule {
        event: "collect_skulltula_20",
        needs_data_list: false,
        check: |r| flag_bool(r, "IsGet.Item_AgonyStone"),
    },
    AchievementRule {
        event: "collect_skulltula_50",
        needs_data_list: false,
        check: |r| flag_ge(r, "PouchData.Item_Token_Gold.StockNum", 50),
    },
    AchievementRule {
        event: "collect_skulltula_100",
        needs_data_list: true,
        check: |r| r.evaluate("KakarikoVillage_GatheringTokenGold_Collect100Tokens"),
    },
    AchievementRule {
        event: "collect_all_hearts",
        needs_data_list: false,
        check: |r| flag_ge(r, "PlayerStatus.MaxLife", 80),
    },
    AchievementRule { event: "collect_all_bottles", needs_data_list: false, check: |r| all_bools(r, BOTTLE_SLOTS) },
    AchievementRule {
        event: "collect_goddess_spells",
        needs_data_list: false,
        check: |r| all_bools(r, &["IsGet.Item_DinFire", "IsGet.Item_FaroreWind", "IsGet.Item_NayruLove"]),
    },
    AchievementRule {
        event: "collect_elemental_arrows",
        needs_data_list: false,
        check: |r| all_bools(r, &["IsGet.Item_Arrow_Fire", "IsGet.Item_Arrow_Ice", "IsGet.Item_Arrow_Light"]),
    },
    AchievementRule {
        event: "collect_tunics_boots",
        needs_data_list: false,
        check: |r| {
            all_bools(
                r,
                &[
                    "IsGet.Armor_Adult_Goron",
                    "IsGet.Armor_Adult_Zora",
                    "IsGet.Armor_Adult_HeavyBoot",
                    "IsGet.Armor_Adult_HoverBoot",
                ],
            )
        },
    },
    AchievementRule {
        event: "collect_gold_gauntlets",
        needs_data_list: false,
        check: |r| flag_bool(r, "IsGet.Armor_Adult_Gauntlet_Gold"),
    },
    AchievementRule {
        event: "collect_gold_scale",
        needs_data_list: false,
        check: |r| flag_bool(r, "IsGet.Item_Scale_Gold"),
    },
    AchievementRule {
        event: "collect_double_defense",
        needs_data_list: false,
        check: |r| flag_bool(r, "PlayerStatus.IsDefenseUP"),
    },
    AchievementRule {
        event: "collect_giants_wallet",
        needs_data_list: false,
        check: |r| flag_bool(r, "IsGet.Item_Wallet_Large"),
    },
    AchievementRule {
        event: "collect_temple_relics",
        needs_data_list: false,
        check: |r| all_bools(r, &["IsGet.Item_Hammer", "IsGet.Item_Longshot", "IsGet.Weapon_Shield_Mirror"]),
    },
    AchievementRule {
        event: "explore_all_locations",
        needs_data_list: false,
        check: |r| all_bools(r, VISIT_LOCATIONS),
    },
    AchievementRule {
        event: "dream_boss_rush",
        needs_data_list: true,
        check: |r| {
            if flag_bool(r, "DreamBossStage_HaveRecordedTime_BossRush") == Some(true) {
                return Some(true);
            }
            flag_enum_eq(r, "Step_SubEvent_AllBossBattle", "Complete")
        },
    },
    // ---- 5. Bonus (10) ----
    AchievementRule {
        event: "bonus_cucco_swarm",
        needs_data_list: false,
        check: |r| any_bool(r, &["Cucco_IsAngry", "HavePlayedEvent.DmF_SY_CuccoAngry"]),
    },
    AchievementRule {
        event: "bonus_castle_guard",
        needs_data_list: false,
        check: |r| flag_bool(r, "HavePlayedEvent.HyruleCastle_ImperialSoldier_Retaliation"),
    },
    AchievementRule {
        event: "bonus_sink_hat",
        needs_data_list: false,
        check: |r| flag_bool(r, "HavePlayedEvent.Minigame_Fishing_SinkHat"),
    },
    AchievementRule {
        event: "bonus_sinking_lure",
        needs_data_list: false,
        check: |r| {
            any_bool(
                r,
                &["MiniGame_Fishing_RecordWithSinkingLure_Adult", "MiniGame_Fishing_RecordWithSinkingLure_Child"],
            )
        },
    },
    AchievementRule {
        event: "bonus_hylian_loach",
        needs_data_list: false,
        check: |r| flag_bool(r, "MiniGame_Fishing_IsCatchLoach"),
    },
    AchievementRule {
        event: "bonus_cow_milk",
        needs_data_list: false,
        check: |r| flag_bool(r, "Animal_Cow_HaveTalked"),
    },
    AchievementRule {
        event: "bonus_super_cuccos",
        needs_data_list: false,
        check: |r| flag_bool(r, "IsClear_Minigame_FindOutCucco"),
    },
    AchievementRule {
        event: "bonus_running_man",
        needs_data_list: true,
        check: |r| flag_enum_eq(r, "Step_SubEvent_RunningRace", "Complete"),
    },
    AchievementRule {
        event: "bonus_iron_knuckles",
        needs_data_list: false,
        check: |r| {
            let b = flag_ge(r, "DefeatedEnemyNum.Enemy_IronKnuckle_Black", 1)?;
            let s = flag_ge(r, "DefeatedEnemyNum.Enemy_IronKnuckle_Silver", 1)?;
            let w = flag_ge(r, "DefeatedEnemyNum.Enemy_IronKnuckle_White", 1)?;
            Some(b && s && w)
        },
    },
    AchievementRule {
        event: "bonus_boss_rush_master",
        needs_data_list: false,
        check: |r| {
            all_bools(
                r,
                &["DreamBossStage_HaveRecordedTime_BossRush_01", "DreamBossStage_HaveRecordedTime_BossRush_02"],
            )
        },
    },
];

/// All 6 leaderboards, in the same order as `list.json`.
pub const LEADERBOARDS: &[LeaderboardRule] = &[
    LeaderboardRule { id: 1, lower_is_better: false, read: |r| positive_i32(r, "MiniGame_HorsebackArchery_BestScore") },
    LeaderboardRule {
        id: 2,
        lower_is_better: true,
        read: |r| {
            if r.evaluate("MiniGame_DampeRace_IsClearLeastOnce") != Some(true) {
                return None;
            }
            time_ms(
                r,
                "MiniGame_DampeRace_BestTime_Minutes",
                "MiniGame_DampeRace_BestTime_Second",
                "MiniGame_DampeRace_BestTime_MilliSecond",
            )
        },
    },
    LeaderboardRule {
        id: 3,
        lower_is_better: true,
        read: |r| {
            time_ms(
                r,
                "MiniGame_HorseRace_BestTime_Minutes",
                "MiniGame_HorseRace_BestTime_Second",
                "MiniGame_HorseRace_BestTime_MiliSecond",
            )
        },
    },
    LeaderboardRule {
        id: 4,
        lower_is_better: false,
        read: |r| positive_i32(r, "MiniGame_Fishing_RecordFishSize_Adult"),
    },
    LeaderboardRule {
        id: 5,
        lower_is_better: false,
        read: |r| positive_i32(r, "MiniGame_Fishing_RecordFishSize_Child"),
    },
    LeaderboardRule {
        id: 6,
        lower_is_better: false,
        read: |r| positive_i32(r, "Minigame_SkullKidSession_MaxRallyCount"),
    },
];

/// Every flag name referenced by this catalog and its expected kind, for validation against `flag-names.tsv`.
#[cfg(test)]
pub fn referenced_flags() -> Vec<(&'static str, ExpectedKind)> {
    use ExpectedKind::{Bool, BoolExp, Enum, Int};
    let mut out = vec![
        ("Step_Get_StoneOfForest", Enum),
        ("Step_Goto_HyruleCastle", Enum),
        ("Step_Get_StoneOfFire", Enum),
        ("Step_Get_StoneOfWater", Enum),
        ("Step_DoorOfTime", Enum),
        ("Step_SageOfForest", Enum),
        ("Step_SageOfFire", Enum),
        ("IsGet.Armor_Adult_HeavyBoot", Bool),
        ("Step_SageOfWater", Enum),
        ("Step_SubEvent_GetGlassTruth", Enum),
        ("Step_SageOfShadow", Enum),
        ("Step_SageOfSpirit", Enum),
        ("Step_EscapeFromCrumblingGanonCastle", Enum),
        ("Step_Defeat_Ganon", Enum),
        ("Step_Get_Epona", Enum),
        ("Step_SubEvent_GetSwordBigGoron", Enum),
        ("Step_SubEvent_MaskSalesman", Enum),
        ("SubEvent_GetScarecrow_IsCompleted_Exp", BoolExp),
        ("Step_SubEvent_FindRichard", Enum),
        ("MiniGame_CatchCucco_IsCompleted", Bool),
        ("Meet_GreatFairy_IsAfter_GetFairyBreath_Exp", BoolExp),
        ("Step_SubEvent_GhostShop", Enum),
        ("IsGet.Item_Token_Gerudo", Bool),
        ("Step_SubEvent_GetMelodySun", Enum),
        ("MiniGame_DampeRace_IsClearLeastOnce", BoolExp),
        ("MiniGame_DampeRace_BestTime_Minutes", Int),
        ("MiniGame_DampeRace_BestTime_Second", Int),
        ("MiniGame_DampeRace_BestTime_MilliSecond", Int),
        ("Step_MiniGame_HorseRace", Enum),
        ("MiniGame_HorseRace_BestTime_Minutes", Int),
        ("MiniGame_HorseRace_BestTime_Second", Int),
        ("MiniGame_HorseRace_BestTime_MiliSecond", Int),
        ("MiniGame_HorsebackArchery_BestScore", Int),
        ("MiniGame_HitTarget_HrlCity_FirstTimeClear", Bool),
        ("MiniGame_HitTarget_Kakariko_FirstTimeClear", Bool),
        ("MiniGame_BombchuBowling_ClearFirstTime", Bool),
        ("Step_MiniGame_FrogTenors", Enum),
        ("HavePlayedEvent.MiniGame_Diving_Clear", Bool),
        ("Step_Minigame_SkullKidSession", Enum),
        ("Minigame_SkullKidSession_MaxRallyCount", Int),
        ("HavePlayedEvent.MiniGame_ChoiceTreasure_OpenClearTreasureBox", Bool),
        ("PouchData.Item_Token_Gold.StockNum", Int),
        ("IsGet.Item_AgonyStone", Bool),
        ("KakarikoVillage_GatheringTokenGold_Collect100Tokens", BoolExp),
        ("PlayerStatus.MaxLife", Int),
        ("IsGet.Item_DinFire", Bool),
        ("IsGet.Item_FaroreWind", Bool),
        ("IsGet.Item_NayruLove", Bool),
        ("IsGet.Item_Arrow_Fire", Bool),
        ("IsGet.Item_Arrow_Ice", Bool),
        ("IsGet.Item_Arrow_Light", Bool),
        ("IsGet.Armor_Adult_Goron", Bool),
        ("IsGet.Armor_Adult_Zora", Bool),
        ("IsGet.Armor_Adult_HoverBoot", Bool),
        ("IsGet.Armor_Adult_Gauntlet_Gold", Bool),
        ("IsGet.Item_Scale_Gold", Bool),
        ("PlayerStatus.IsDefenseUP", Bool),
        ("IsGet.Item_Wallet_Large", Bool),
        ("IsGet.Item_Hammer", Bool),
        ("IsGet.Item_Longshot", Bool),
        ("IsGet.Weapon_Shield_Mirror", Bool),
        ("DreamBossStage_HaveRecordedTime_BossRush", Bool),
        ("Step_SubEvent_AllBossBattle", Enum),
        ("Cucco_IsAngry", Bool),
        ("HavePlayedEvent.DmF_SY_CuccoAngry", Bool),
        ("HavePlayedEvent.HyruleCastle_ImperialSoldier_Retaliation", Bool),
        ("HavePlayedEvent.Minigame_Fishing_SinkHat", Bool),
        ("MiniGame_Fishing_RecordWithSinkingLure_Adult", Bool),
        ("MiniGame_Fishing_RecordWithSinkingLure_Child", Bool),
        ("MiniGame_Fishing_IsCatchLoach", Bool),
        ("MiniGame_Fishing_RecordFishSize_Adult", Int),
        ("MiniGame_Fishing_RecordFishSize_Child", Int),
        ("Animal_Cow_HaveTalked", Bool),
        ("IsClear_Minigame_FindOutCucco", Bool),
        ("Step_SubEvent_RunningRace", Enum),
        ("DefeatedEnemyNum.Enemy_IronKnuckle_Black", Int),
        ("DefeatedEnemyNum.Enemy_IronKnuckle_Silver", Int),
        ("DefeatedEnemyNum.Enemy_IronKnuckle_White", Int),
        ("DreamBossStage_HaveRecordedTime_BossRush_01", Bool),
        ("DreamBossStage_HaveRecordedTime_BossRush_02", Bool),
    ];
    out.extend(CORE_SONGS.iter().map(|&n| (n, Bool)));
    out.extend(BOTTLE_SLOTS.iter().map(|&n| (n, Bool)));
    out.extend(VISIT_LOCATIONS.iter().map(|&n| (n, Bool)));
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::{BTreeMap, BTreeSet};
    use std::path::Path;

    #[derive(Default)]
    struct FakeFlags {
        nums: BTreeMap<String, i64>,
        exps: BTreeMap<String, bool>,
        enums: BTreeMap<String, String>,
    }

    impl FlagReader for FakeFlags {
        fn get(&self, name: &str) -> Option<i64> {
            self.nums.get(name).copied()
        }

        fn evaluate(&self, name: &str) -> Option<bool> {
            self.exps.get(name).copied()
        }

        fn enum_value(&self, name: &str) -> Option<String> {
            self.enums.get(name).cloned()
        }
    }

    #[test]
    fn every_referenced_flag_exists_in_longshots_flag_names_tsv() {
        let tsv_path = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../modapi/flag-names.tsv");
        let text = std::fs::read_to_string(&tsv_path).expect("flag-names.tsv must exist");
        let mut table = BTreeMap::new();
        for line in text.lines() {
            if line.is_empty() || line.starts_with('#') {
                continue;
            }
            let mut cols = line.split('\t');
            let Some(name) = cols.next() else { continue };
            let Some(kind) = cols.next() else { continue };
            table.insert(name, kind);
        }

        for (name, expected) in referenced_flags() {
            let actual = table.get(name).unwrap_or_else(|| panic!("missing flag in flag-names.tsv: {name}"));
            let ok = match expected {
                ExpectedKind::Bool => *actual == "bool",
                ExpectedKind::Int => matches!(*actual, "int" | "uint"),
                ExpectedKind::Enum => *actual == "enum",
                ExpectedKind::BoolExp => *actual == "boolexp",
            };
            assert!(ok, "flag {name} has kind {actual:?}, expected {expected:?}");
        }
    }

    #[test]
    fn catalog_matches_shipped_list_json_one_to_one() {
        let json_path = Path::new(env!("CARGO_MANIFEST_DIR")).join("list.json");
        let text = std::fs::read_to_string(&json_path).expect("list.json must exist");
        let doc: serde_json::Value = serde_json::from_str(&text).expect("list.json must be valid JSON");
        assert_eq!(doc["format"], 1);
        assert_eq!(doc["source"], "events");

        let json_events: Vec<&str> = doc["achievements"]
            .as_array()
            .unwrap()
            .iter()
            .map(|a| {
                let pts = a["points"].as_u64().unwrap();
                assert!(matches!(pts, 5 | 10 | 25 | 50), "invalid points {pts} for {}", a["title"]);
                a["event"].as_str().unwrap()
            })
            .collect();
        let code_events: Vec<&str> = ACHIEVEMENTS.iter().map(|a| a.event).collect();
        assert_eq!(json_events, code_events);
        assert_eq!(code_events.len(), 60);
        assert_eq!(code_events.iter().collect::<BTreeSet<_>>().len(), 60, "duplicate event names");

        let json_boards: Vec<u32> = doc["leaderboards"]
            .as_array()
            .unwrap()
            .iter()
            .map(|b| u32::try_from(b["id"].as_u64().unwrap()).unwrap())
            .collect();
        let code_boards: Vec<u32> = LEADERBOARDS.iter().map(|b| b.id).collect();
        assert_eq!(json_boards, code_boards);
        assert_eq!(code_boards.len(), 6);
    }

    #[test]
    fn dampe_race_checks_time_threshold_and_leaderboard_value() {
        let mut flags = FakeFlags::default();
        flags.exps.insert("MiniGame_DampeRace_IsClearLeastOnce".into(), true);
        flags.nums.insert("MiniGame_DampeRace_BestTime_Minutes".into(), 1);
        flags.nums.insert("MiniGame_DampeRace_BestTime_Second".into(), 5);
        flags.nums.insert("MiniGame_DampeRace_BestTime_MilliSecond".into(), 250);
        let rule = ACHIEVEMENTS.iter().find(|a| a.event == "minigame_dampe_race").unwrap();
        assert_eq!((rule.check)(&flags), Some(false));
        assert_eq!((LEADERBOARDS[1].read)(&flags), Some(65_250));

        flags.nums.insert("MiniGame_DampeRace_BestTime_Minutes".into(), 0);
        flags.nums.insert("MiniGame_DampeRace_BestTime_Second".into(), 58);
        flags.nums.insert("MiniGame_DampeRace_BestTime_MilliSecond".into(), 400);
        assert_eq!((rule.check)(&flags), Some(true));
        assert_eq!((LEADERBOARDS[1].read)(&flags), Some(58_400));
    }

    #[test]
    fn all_rules_return_true_when_every_referenced_flag_is_satisfied() {
        let mut flags = FakeFlags::default();
        for (name, kind) in referenced_flags() {
            match kind {
                ExpectedKind::Bool => {
                    flags.nums.insert(name.to_owned(), 1);
                }
                ExpectedKind::Int => {
                    let val = match name {
                        "MiniGame_DampeRace_BestTime_Minutes" | "MiniGame_HorseRace_BestTime_Minutes" => 0,
                        "MiniGame_DampeRace_BestTime_Second" | "MiniGame_HorseRace_BestTime_Second" => 45,
                        "MiniGame_DampeRace_BestTime_MilliSecond" | "MiniGame_HorseRace_BestTime_MiliSecond" => 100,
                        _ => 2000,
                    };
                    flags.nums.insert(name.to_owned(), val);
                }
                ExpectedKind::Enum => {
                    flags.enums.insert(name.to_owned(), "Complete".to_owned());
                }
                ExpectedKind::BoolExp => {
                    flags.exps.insert(name.to_owned(), true);
                }
            }
        }
        for rule in ACHIEVEMENTS {
            assert_eq!((rule.check)(&flags), Some(true), "rule {} did not trigger", rule.event);
        }
        for board in LEADERBOARDS {
            assert!((board.read)(&flags).is_some(), "leaderboard #{} did not read", board.id);
        }
    }
}
