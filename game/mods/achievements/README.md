# Achievements (`system/achievements`)

A system mod.

51 milestones of the game, each unlocked once on this PC, with a pop-up as one is earned and a page in the Mods tab
that lists them all. The list follows the RetroAchievements base set for the N64 game, one row for each of its
achievements that the game side can see happen and in its order; only the milestones are shared: every title,
description and icon here is Longshot's own.

- **When it checks:** once a second while the game is in play, and at the next frame after an item reaches Link's pouch.
  Each check reads only the rows still locked. A save loaded counts at once: what it already holds unlocks at its first
  frame in play, so old adventures and imported saves count too.
- **Where unlocks are kept:** the mod's `global` storage, key `unlocked`, `{ <id>: <UTC time> }`: for every save and mod
  list on this PC. An achievement earned in any slot stays earned, as on consoles. An id this build does not know is
  kept, so going back a version loses nothing.
- **Debug tools:** once the Cheats mod's Enable cheats (`system/cheats:debug_tools`) has been on in a run, nothing
  unlocks for the rest of it, and the page says why.
- **The pop-up:** a HUD root at the top right for 5 seconds, each achievement just earned with its icon; more than three
  at once show as one line, "N achievements unlocked". The player may move or hide it in the Mods tab's HUD layout.
- **The page:** the mod's page in the Mods tab, under the game's own Achievement alerts row: "N of 51 unlocked", and every achievement
  with its icon, title, description and the day it was earned. Only the rows on screen are made.

## Settings and keys

- `achievement_alerts` (toggle, on): the pop-up. Kept in the profile's `settings.toml`, under the mod's id (its key frozen in `tests/test_menu_ini_keys.py`).

No keys.

## API and permissions

- `longshot/items`'s `held` and `granted`, under **`items.read`**: what Link holds, and when an item arrives.
- `longshot/game`'s `state()` and `flags`, under **`state.read`**: whether the game is in play, and three of the game's
  flags (Ganon defeated, Big Poes defeated, Link's heart containers).
- `longshot/settings`, under **`settings.read`**: its own setting, and the Cheats mod's `debug_tools` (mod.toml's
  `reads`).
- `longshot/storage`'s `global`, under **`storage`**: the unlocks.
- `longshot/ui`, under **`ui.hud`** (the pop-up) and **`ui.settings`** (its page).

## Sites and hooks

None.

## The list

`src/list.ts`. A row is met when all of its conditions hold, or any of them for a bag's tiers (a bigger one counts for
the smaller). Item names are the game's own pouch names (`Longshot.exe mod data`'s items); three counts are the mod's
own: the bottles Link holds whatever is in them, the milk among them (full or half), and the twelve songs learned.

| # | Achievement | Description | Unlocks when Link holds |
|---|---|---|---|
| 1 | **Kokiri's Emerald** | Free the Great Deku Tree from its curse. | `Item_Stone_Forest` |
| 2 | **An Audience with the Princess** | Meet Princess Zelda and learn the royal family's song. | `Item_Melody_ZeldaLullaby` |
| 3 | **Strong Grip** | Cheer up Darunia and receive his gift. | `Item_Gauntlet_Goron` or `Armor_Adult_Gauntlet_Silver` or `Armor_Adult_Gauntlet_Gold` |
| 4 | **Goron's Ruby** | Clear Dodongo's Cavern for the Gorons. | `Item_Stone_Fire` |
| 5 | **Zora's Sapphire** | Rescue Princess Ruto from Lord Jabu-Jabu. | `Item_Stone_Water` |
| 6 | **Ocarina of Time** | Catch the royal family's treasure as Zelda flees the castle. | `Item_Ocarina_Time` |
| 7 | **Blade of Evil's Bane** | Draw the Master Sword and wake seven years later. | `Weapon_Sword_Master` |
| 8 | **Saddle Up** | Ride Epona across Hyrule Field. | flag `GetEpona_IsRideEpona` or flag `Get_Epona_RidingEpona` |
| 9 | **Forest Temple** | Complete the Forest Temple and receive the Forest Medallion. | `Item_Medal_Forest` |
| 10 | **Fire Temple** | Complete the Fire Temple and receive the Fire Medallion. | `Item_Medal_Fire` |
| 11 | **Heavy Footsteps** | Get the Iron Boots. | `Armor_Adult_HeavyBoot` |
| 12 | **Gills Included** | Get the Zora Tunic. | `Armor_Adult_Zora` |
| 13 | **Water Temple** | Complete the Water Temple and receive the Water Medallion. | `Item_Medal_Water` |
| 14 | **Shadow Temple** | Complete the Shadow Temple and receive the Shadow Medallion. | `Item_Medal_Shadow` |
| 15 | **Honorary Gerudo** | Earn the Gerudo's Card. | `Item_Token_Gerudo` |
| 16 | **Silver Strength** | Find the Silver Gauntlets in the Spirit Temple. | `Armor_Adult_Gauntlet_Silver` or `Armor_Adult_Gauntlet_Gold` |
| 17 | **Spirit Temple** | Complete the Spirit Temple and receive the Spirit Medallion. | `Item_Medal_Spirit` |
| 18 | **Arrows of Light** | Meet Princess Zelda once more and receive the Light Arrow. | `Item_Arrow_Light` |
| 19 | **The Evil King Sealed** | Defeat Ganon. | flag `DefeatedEnemyNum.Enemy_DungeonBoss_Ganon` |
| 20 | **Big Bullet Bag** | Win your first Bullet Bag upgrade at a target range. | `Item_BulletBag_Medium` or `Item_BulletBag_Large` |
| 21 | **Fresh from the Farm** | Fill a bottle with milk. | milk (counted) |
| 22 | **Biggest Bullet Bag** | Win your second Bullet Bag upgrade at a target range. | `Item_BulletBag_Large` |
| 23 | **Big Bomb Bag** | Win your first Bomb Bag upgrade. | `Item_BombBag_Medium` or `Item_BombBag_Large` |
| 24 | **Biggest Bomb Bag** | Win your second Bomb Bag upgrade. | `Item_BombBag_Large` |
| 25 | **Fuse on Wheels** | Get some Bombchus. | `Item_Bombchu` |
| 26 | **Din's Fire** | Receive Din's Fire. | `Item_DinFire` |
| 27 | **Plant It and See** | Get a Magic Bean. | `Item_MagicBean` |
| 28 | **Deep Diver** | Win the Silver Scale in Zora's Domain. | `Item_Scale_Silver` or `Item_Scale_Gold` |
| 29 | **Farore's Wind** | Receive Farore's Wind. | `Item_FaroreWind` |
| 30 | **Seeing Through Lies** | Finish the mask shop's errands and earn the Mask of Truth. | `Armor_Child_Mask_Truth` |
| 31 | **Grappling Hook** | Get the Hookshot. | `Item_Hookshot` or `Item_Longshot` |
| 32 | **Ghost Buster** | Defeat ten Big Poes. | flag `DefeatedEnemyNum.Enemy_Poe_Big` ≥ 10 |
| 33 | **Bottled Up** | Hold all five bottles. | bottles (counted) ≥ 5 |
| 34 | **Big Quiver** | Win your first quiver upgrade. | `Item_Quiver_Medium` or `Item_Quiver_Large` |
| 35 | **Fireproof** | Get the Goron Tunic. | `Armor_Adult_Goron` |
| 36 | **Flaming Arrows** | Get the Fire Arrow. | `Item_Arrow_Fire` |
| 37 | **Eye for the Hidden** | Get the Lens of Truth. | `Item_GlassTruth` |
| 38 | **A Blade That Won't Break** | Get Biggoron's Sword. | `Weapon_Sword_Biggoron` |
| 39 | **Biggest Quiver** | Win your second quiver upgrade. | `Item_Quiver_Large` |
| 40 | **Frozen Arrows** | Clear the Gerudo Training Ground and claim its prize. | `Item_Arrow_Ice` |
| 41 | **Crystal Barrier** | Receive Nayru's Love. | `Item_NayruLove` |
| 42 | **Maestro** | Learn all twelve songs. | songs (counted) ≥ 12 |
| 43 | **Heart of a Hero** | Grow to all twenty hearts. | flag `PlayerStatus.MaxLife` ≥ 80 |
| 44 | **Tough as Stone** | Halve the damage you take. | `Item_FairyBless_DefenseDouble` |
| 45 | **Spider Hunter** | Collect 10 Gold Skulltula Tokens. | `Item_Token_Gold` ≥ 10 |
| 46 | **Spider Tracker** | Collect 20 Gold Skulltula Tokens. | `Item_Token_Gold` ≥ 20 |
| 47 | **Spider Stalker** | Collect 30 Gold Skulltula Tokens. | `Item_Token_Gold` ≥ 30 |
| 48 | **Spider Slayer** | Collect 40 Gold Skulltula Tokens. | `Item_Token_Gold` ≥ 40 |
| 49 | **Spider Bane** | Collect 50 Gold Skulltula Tokens. | `Item_Token_Gold` ≥ 50 |
| 50 | **Curse Lifted** | Collect all 100 Gold Skulltula Tokens. | `Item_Token_Gold` ≥ 100 |
| 51 | **Deeper Diver** | Land a big fish as an adult and win the Golden Scale. | `Item_Scale_Gold` |

### Not tracked yet

The set's other 46 each need a signal this list does not read yet: bosses fought a certain way (20: before an attack,
without being hit, without an item or a healing fairy, with three hearts, against a timer; the game finished with every
map, compass and boss key, or with none), side quests and minigames with no item of their own (21), capacity upgrades
for Deku Sticks and Deku Nuts (4), and the Hylian Shield gotten for free (1). Main's API now reports most of what they
need (`actors.died` and `actors.damaged`, `items.granted`'s reason, `items.checked`, `game.songPlayed`, quest steps by
`flags.enumValue`); each one is added once a game run has shown its signal.

## Icons

`images/<id>.png` (unlocked) and `images/<id>_locked.png`, 128 x 128 RGBA, drawn by `scripts/make_achievement_icons.py`
from plain shapes: [images/PROVENANCE.txt](images/PROVENANCE.txt).

## Testing

```sh
Longshot.exe mod test game/mods/achievements
```

`test/achievements.test.tsx`, in the fake game: the list, what unlocks when (a save's items, an item as it arrives, the
bag tiers, the counts, the flags), nothing while Enable cheats has been on, the unlocks kept across a restart, the
pop-up and the page.
