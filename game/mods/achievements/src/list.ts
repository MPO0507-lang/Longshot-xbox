// The achievements, one row each, in the order of the RetroAchievements base set for the N64 game: the 57 of its 97
// that a mod can see happen (the 40 others, and why: README.md, "Not tracked yet"). Only the milestones are
// shared: every title, description and icon is Longshot's own.
//
// A row is met when all of its conditions hold (`all`), or any of them (`any`: a bag's tiers, where the bigger one
// counts too). A condition is an item Link holds (`held`, by the game's own pouch names, `Longshot.exe mod data`'s
// items), a flag of the game (`longshot/game`'s flags, by the game's own names), a quest's step
// having reached its `Complete` (`quest`, by the step flag's name), or one of four counts this mod makes
// itself: `bottles` (every bottle Link holds, whatever is in it), `milk` (the bottles of milk among them), `songs`
// (the twelve songs learned) and `hearts` (Link's whole heart containers, from `longshot/player`'s `maxLife`). `atLeast` is 1 when left out. `got` is an item seen arriving this run, for that
// `reason` (`longshot/items`' `granted`: `pickedUp` for a chest's or the ground's, not a shop's `bought`), for a
// milestone the inventory alone cannot tell.
//
// Icons: images/<id>.png once unlocked, images/<id>_locked.png before (scripts/make_achievement_icons.py draws them).

export type Condition =
  | { item: string; atLeast?: number }
  | { flag: string; atLeast?: number }
  | { quest: string }
  | { count: "bottles" | "milk" | "songs" | "hearts"; atLeast?: number }
  | { got: string[]; reason: string };

export type Achievement = { id: string; title: string; description: string } &
  ({ all: Condition[] } | { any: Condition[] });

export const ACHIEVEMENTS: readonly Achievement[] = [
  { id: "stone_forest", title: "Kokiri's Emerald", description: "Free the Great Deku Tree from its curse.", all: [{ item: "Item_Stone_Forest" }] },
  { id: "song_lullaby", title: "An Audience with the Princess", description: "Meet the princess and learn the royal family's song.", all: [{ item: "Item_Melody_ZeldaLullaby" }] },
  { id: "goron_bracelet", title: "Strong Grip", description: "Cheer up Darunia and receive his gift.", any: [{ item: "Item_Gauntlet_Goron" }, { item: "Armor_Adult_Gauntlet_Silver" }, { item: "Armor_Adult_Gauntlet_Gold" }] },
  { id: "stone_fire", title: "Goron's Ruby", description: "Clear Dodongo's Cavern for the Gorons.", all: [{ item: "Item_Stone_Fire" }] },
  { id: "stone_water", title: "Zora's Sapphire", description: "Rescue Princess Ruto from Lord Jabu-Jabu.", all: [{ item: "Item_Stone_Water" }] },
  { id: "royal_ocarina", title: "The Royal Ocarina", description: "Catch the royal family's treasure as the princess flees the castle.", all: [{ item: "Item_Ocarina_Time" }] },
  { id: "master_sword", title: "Blade of Evil's Bane", description: "Draw the Master Sword and wake seven years later.", all: [{ item: "Weapon_Sword_Master" }] },
  { id: "ride_epona", title: "Saddle Up", description: "Ride Epona across Hyrule Field.", all: [{ quest: "Step_Get_Epona" }] },
  { id: "temple_forest", title: "Forest Temple", description: "Complete the Forest Temple and receive the Forest Medallion.", all: [{ item: "Item_Medal_Forest" }] },
  { id: "temple_fire", title: "Fire Temple", description: "Complete the Fire Temple and receive the Fire Medallion.", all: [{ item: "Item_Medal_Fire" }] },
  { id: "iron_boots", title: "Heavy Footsteps", description: "Get the Iron Boots.", all: [{ item: "Armor_Adult_HeavyBoot" }] },
  { id: "zora_tunic", title: "Gills Included", description: "Get the Zora Tunic.", all: [{ item: "Armor_Adult_Zora" }] },
  { id: "temple_water", title: "Water Temple", description: "Complete the Water Temple and receive the Water Medallion.", all: [{ item: "Item_Medal_Water" }] },
  { id: "temple_shadow", title: "Shadow Temple", description: "Complete the Shadow Temple and receive the Shadow Medallion.", all: [{ item: "Item_Medal_Shadow" }] },
  { id: "gerudo_card", title: "Honorary Gerudo", description: "Earn the Gerudo's Card.", all: [{ item: "Item_Token_Gerudo" }] },
  { id: "deku_nuts_biggest", title: "Biggest Deku Nut Bag", description: "Get your second Deku Nut capacity upgrade.", all: [{ item: "Item_NutBag_Large" }] },
  { id: "silver_gauntlets", title: "Silver Strength", description: "Find the Silver Gauntlets in the Spirit Temple.", any: [{ item: "Armor_Adult_Gauntlet_Silver" }, { item: "Armor_Adult_Gauntlet_Gold" }] },
  { id: "temple_spirit", title: "Spirit Temple", description: "Complete the Spirit Temple and receive the Spirit Medallion.", all: [{ item: "Item_Medal_Spirit" }] },
  { id: "light_arrow", title: "Arrows of Light", description: "Meet the princess once more and receive the Light Arrow.", all: [{ item: "Item_Arrow_Light" }] },
  { id: "ganon", title: "The Evil King Sealed", description: "Defeat Ganon.", all: [{ flag: "DefeatedEnemyNum.Enemy_DungeonBoss_Ganon" }] },
  { id: "bullet_bag_big", title: "Big Bullet Bag", description: "Win your first Bullet Bag upgrade at a target range.", any: [{ item: "Item_BulletBag_Medium" }, { item: "Item_BulletBag_Large" }] },
  { id: "milk", title: "Fresh from the Farm", description: "Fill a bottle with milk.", all: [{ count: "milk" }] },
  { id: "bullet_bag_biggest", title: "Biggest Bullet Bag", description: "Win your second Bullet Bag upgrade at a target range.", all: [{ item: "Item_BulletBag_Large" }] },
  { id: "deku_sticks_big", title: "Big Deku Stick Bag", description: "Get your first Deku Stick capacity upgrade.", any: [{ item: "Item_StickBag_Medium" }, { item: "Item_StickBag_Large" }] },
  { id: "hylian_shield_free", title: "Finders Keepers", description: "Find a Hylian Shield without paying for it.", all: [{ got: ["Weapon_Shield_Hylian"], reason: "pickedUp" }] },
  { id: "bomb_bag_big", title: "Big Bomb Bag", description: "Win your first Bomb Bag upgrade.", any: [{ item: "Item_BombBag_Medium" }, { item: "Item_BombBag_Large" }] },
  { id: "bomb_bag_biggest", title: "Biggest Bomb Bag", description: "Win your second Bomb Bag upgrade.", all: [{ item: "Item_BombBag_Large" }] },
  { id: "bombchus", title: "Fuse on Wheels", description: "Get some Bombchus.", all: [{ item: "Item_Bombchu" }] },
  { id: "dins_fire", title: "Din's Fire", description: "Receive Din's Fire.", all: [{ item: "Item_DinFire" }] },
  { id: "deku_nuts_big", title: "Big Deku Nut Bag", description: "Get your first Deku Nut capacity upgrade.", any: [{ item: "Item_NutBag_Medium" }, { item: "Item_NutBag_Large" }] },
  { id: "magic_bean", title: "Plant It and See", description: "Get a Magic Bean.", all: [{ item: "Item_MagicBean" }] },
  { id: "silver_scale", title: "Deep Diver", description: "Win the Silver Scale in Zora's Domain.", any: [{ item: "Item_Scale_Silver" }, { item: "Item_Scale_Gold" }] },
  { id: "farores_wind", title: "Farore's Wind", description: "Receive Farore's Wind.", all: [{ item: "Item_FaroreWind" }] },
  { id: "deku_sticks_biggest", title: "Biggest Deku Stick Bag", description: "Get your second Deku Stick capacity upgrade.", all: [{ item: "Item_StickBag_Large" }] },
  { id: "mask_of_truth", title: "Seeing Through Lies", description: "Finish the mask shop's errands and earn the Mask of Truth.", all: [{ item: "Armor_Child_Mask_Truth" }] },
  { id: "hookshot", title: "Grappling Hook", description: "Get the Hookshot.", any: [{ item: "Item_Hookshot" }, { item: "Item_Longshot" }] },
  { id: "scarecrow_song", title: "A Song of Your Own", description: "Teach the scarecrow a tune, and hear it played back.", all: [{ item: "Item_Melody_ScarecrowSong" }] },
  { id: "big_poes", title: "Ghost Buster", description: "Defeat ten Big Poes.", all: [{ flag: "DefeatedEnemyNum.Enemy_Poe_Big", atLeast: 10 }] },
  { id: "all_bottles", title: "Bottled Up", description: "Hold all five bottles.", all: [{ count: "bottles", atLeast: 5 }] },
  { id: "quiver_big", title: "Big Quiver", description: "Win your first quiver upgrade.", any: [{ item: "Item_Quiver_Medium" }, { item: "Item_Quiver_Large" }] },
  { id: "goron_tunic", title: "Fireproof", description: "Get the Goron Tunic.", all: [{ item: "Armor_Adult_Goron" }] },
  { id: "fire_arrow", title: "Flaming Arrows", description: "Get the Fire Arrow.", all: [{ item: "Item_Arrow_Fire" }] },
  { id: "lens_of_truth", title: "Eye for the Hidden", description: "Get the Lens of Truth.", all: [{ item: "Item_GlassTruth" }] },
  { id: "biggoron_sword", title: "A Blade That Won't Break", description: "Get Biggoron's Sword.", all: [{ item: "Weapon_Sword_Biggoron" }] },
  { id: "quiver_biggest", title: "Biggest Quiver", description: "Win your second quiver upgrade.", all: [{ item: "Item_Quiver_Large" }] },
  { id: "ice_arrow", title: "Frozen Arrows", description: "Clear the Gerudo Training Ground and claim its prize.", all: [{ item: "Item_Arrow_Ice" }] },
  { id: "nayrus_love", title: "Crystal Barrier", description: "Receive Nayru's Love.", all: [{ item: "Item_NayruLove" }] },
  { id: "all_songs", title: "Maestro", description: "Learn all twelve songs.", all: [{ count: "songs", atLeast: 12 }] },
  { id: "hearts_20", title: "Heart of a Hero", description: "Grow to all twenty hearts.", all: [{ count: "hearts", atLeast: 20 }] },
  { id: "double_defense", title: "Tough as Stone", description: "Halve the damage you take.", all: [{ item: "Item_FairyBless_DefenseDouble" }] },
  { id: "skulltula_10", title: "Spider Hunter", description: "Collect 10 Gold Skulltula Tokens.", all: [{ item: "Item_Token_Gold", atLeast: 10 }] },
  { id: "skulltula_20", title: "Spider Tracker", description: "Collect 20 Gold Skulltula Tokens.", all: [{ item: "Item_Token_Gold", atLeast: 20 }] },
  { id: "skulltula_30", title: "Spider Stalker", description: "Collect 30 Gold Skulltula Tokens.", all: [{ item: "Item_Token_Gold", atLeast: 30 }] },
  { id: "skulltula_40", title: "Spider Slayer", description: "Collect 40 Gold Skulltula Tokens.", all: [{ item: "Item_Token_Gold", atLeast: 40 }] },
  { id: "skulltula_50", title: "Spider Bane", description: "Collect 50 Gold Skulltula Tokens.", all: [{ item: "Item_Token_Gold", atLeast: 50 }] },
  { id: "skulltula_100", title: "Curse Lifted", description: "Collect all 100 Gold Skulltula Tokens.", all: [{ item: "Item_Token_Gold", atLeast: 100 }] },
  { id: "golden_scale", title: "Deeper Diver", description: "Land a big fish as an adult and win the Golden Scale.", all: [{ item: "Item_Scale_Gold" }] },
];

/** The twelve songs, as the pouch names them (a song learned reads 1). */
export const SONGS: readonly string[] = [
  "Item_Melody_ZeldaLullaby",
  "Item_Melody_EponaSong",
  "Item_Melody_SariaSong",
  "Item_Melody_SunSong",
  "Item_Melody_TimeSong",
  "Item_Melody_StormSong",
  "Item_Melody_ForestMinuet",
  "Item_Melody_FireBolero",
  "Item_Melody_WaterSerenade",
  "Item_Melody_ShadowNocturne",
  "Item_Melody_SpiritRequiem",
  "Item_Melody_LightPrelude"
];

/** The bottles, one pouch name for each thing a bottle can hold: Link's bottles are the sum of their counts. */
export const BOTTLES: readonly string[] = [
  "Item_Bottle",
  "Item_Bottle_RedPotion",
  "Item_Bottle_GreenPotion",
  "Item_Bottle_BluePotion",
  "Item_Bottle_BlueFire",
  "Item_Bottle_Fish",
  "Item_Bottle_Letter",
  "Item_Bottle_BigPoe",
  "Item_Bottle_Poe",
  "Item_Bottle_Bug",
  "Item_Bottle_Fairy",
  "Item_Bottle_Milk",
  "Item_Bottle_HalfMilk"
];

/** The milk among the bottles: a full bottle and a half one. */
export const MILK: readonly string[] = ["Item_Bottle_Milk", "Item_Bottle_HalfMilk"];
