# Achievements (`system/achievements`)

A system mod.

57 milestones of the game, each unlocked once on this PC, with a pop-up as one is earned and a page in the Mods tab
that lists them all. The list follows the RetroAchievements base set for the N64 game, one row for each of its
achievements that a mod can see happen and in its order; only the milestones are shared: every title,
description and icon here is Longshot's own.

- **When it checks:** once a second while the game is in play, and at the next frame after an item reaches Link's pouch.
  Each check reads only the rows still locked. A save loaded counts at once: what it already holds unlocks at its first
  frame in play, so old adventures and imported saves count too.
- **Where unlocks are kept:** the mod's `global` storage, key `unlocked`, `{ <id>: <UTC time> }`: for every save and mod
  list on this PC. An achievement earned in any slot stays earned, as on consoles. An id this build does not know is
  kept, so going back a version loses nothing.
- **Debug tools:** once the Cheats mod's Enable cheats (`system/cheats:debug_tools`) has been on in a run, nothing
  unlocks for the rest of it, and the page says why. Only that switch is watched: what another mod gives Link or sets
  (a randomizer, a mod with `items.grant`) unlocks as if earned, and an unlock is never taken back.
- **The pop-up:** a HUD root at the top right for 5 seconds, each achievement just earned with its icon; more than three
  at once show as one line, "N achievements unlocked". The player may move or hide it in the Mods tab's HUD layout.
- **The page:** the mod's page in the Mods tab, under the game's own Achievement alerts row: "N of 57 unlocked", and every achievement
  with its icon, title, description and the day it was earned. Only the rows on screen are made.

## Settings and keys

- `achievement_alerts` (toggle, on): the pop-up. Kept in the profile's `settings.toml`, under the mod's id (its key frozen in `game/crates/api/tests/settings_keys.rs`).

No keys.

## API and permissions

- `longshot/items`'s `held` and `granted`, under **`items.read`**: what Link holds, and when an item arrives.
- `longshot/game`'s `state()` and `flags`, under **`state.read`**: whether the game is in play, and three of the game's
  flags (Ganon defeated, Big Poes defeated, and the step of Epona's quest, which is `Complete` once Link has escaped the ranch
  on her, not while he rides her inside it for a fee).
- `longshot/player`'s `state()`, under **`state.read`**: Link's heart containers (`maxLife`, in quarter hearts).
- `longshot/settings`, under **`settings.read`**: its own setting, and the Cheats mod's `debug_tools` (mod.toml's
  `reads`).
- `longshot/storage`'s `global`, under **`storage`**: the unlocks.
- `longshot/ui`, under **`ui.hud`** (the pop-up) and **`ui.settings`** (its page).

## Sites and hooks

None.

## The list

`src/list.ts`. A row is met when all of its conditions hold, or any of them for a bag's tiers (a bigger one counts for
the smaller). Item names are the game's own pouch names (`Longshot.exe mod data`'s items); four counts are the mod's
own: the bottles Link holds whatever is in them, the milk among them (full or half), the twelve songs learned, and Link's whole hearts.
One row (Finders Keepers) needs to know how an item came: a Hylian Shield seen arriving in this run as a chest's
or the ground's (`granted`'s reason `pickedUp`), not a shop's (`bought`); the inventory alone cannot tell.

| # | Achievement | Description | Unlocks when Link holds |
|---|---|---|---|
| 1 | **Kokiri's Emerald** | Free the Great Deku Tree from its curse. | `Item_Stone_Forest` |
| 2 | **An Audience with the Princess** | Meet the princess and learn the royal family's song. | `Item_Melody_ZeldaLullaby` |
| 3 | **Strong Grip** | Cheer up Darunia and receive his gift. | `Item_Gauntlet_Goron` or `Armor_Adult_Gauntlet_Silver` or `Armor_Adult_Gauntlet_Gold` |
| 4 | **Goron's Ruby** | Clear Dodongo's Cavern for the Gorons. | `Item_Stone_Fire` |
| 5 | **Zora's Sapphire** | Rescue Princess Ruto from Lord Jabu-Jabu. | `Item_Stone_Water` |
| 6 | **The Royal Ocarina** | Catch the royal family's treasure as the princess flees the castle. | `Item_Ocarina_Time` |
| 7 | **Blade of Evil's Bane** | Draw the Master Sword and wake seven years later. | `Weapon_Sword_Master` |
| 8 | **Saddle Up** | Ride Epona across Hyrule Field. | quest step `Step_Get_Epona` is `Complete` |
| 9 | **Forest Temple** | Complete the Forest Temple and receive the Forest Medallion. | `Item_Medal_Forest` |
| 10 | **Fire Temple** | Complete the Fire Temple and receive the Fire Medallion. | `Item_Medal_Fire` |
| 11 | **Heavy Footsteps** | Get the Iron Boots. | `Armor_Adult_HeavyBoot` |
| 12 | **Gills Included** | Get the Zora Tunic. | `Armor_Adult_Zora` |
| 13 | **Water Temple** | Complete the Water Temple and receive the Water Medallion. | `Item_Medal_Water` |
| 14 | **Shadow Temple** | Complete the Shadow Temple and receive the Shadow Medallion. | `Item_Medal_Shadow` |
| 15 | **Honorary Gerudo** | Earn the Gerudo's Card. | `Item_Token_Gerudo` |
| 16 | **Biggest Deku Nut Bag** | Get your second Deku Nut capacity upgrade. | `Item_NutBag_Large` |
| 17 | **Silver Strength** | Find the Silver Gauntlets in the Spirit Temple. | `Armor_Adult_Gauntlet_Silver` or `Armor_Adult_Gauntlet_Gold` |
| 18 | **Spirit Temple** | Complete the Spirit Temple and receive the Spirit Medallion. | `Item_Medal_Spirit` |
| 19 | **Arrows of Light** | Meet the princess once more and receive the Light Arrow. | `Item_Arrow_Light` |
| 20 | **The Evil King Sealed** | Defeat Ganon. | flag `DefeatedEnemyNum.Enemy_DungeonBoss_Ganon` |
| 21 | **Big Bullet Bag** | Win your first Bullet Bag upgrade at a target range. | `Item_BulletBag_Medium` or `Item_BulletBag_Large` |
| 22 | **Fresh from the Farm** | Fill a bottle with milk. | milk (counted) |
| 23 | **Biggest Bullet Bag** | Win your second Bullet Bag upgrade at a target range. | `Item_BulletBag_Large` |
| 24 | **Big Deku Stick Bag** | Get your first Deku Stick capacity upgrade. | `Item_StickBag_Medium` or `Item_StickBag_Large` |
| 25 | **Finders Keepers** | Find a Hylian Shield without paying for it. | `Weapon_Shield_Hylian` arriving `pickedUp` (a chest's or the ground's, not bought) |
| 26 | **Big Bomb Bag** | Win your first Bomb Bag upgrade. | `Item_BombBag_Medium` or `Item_BombBag_Large` |
| 27 | **Biggest Bomb Bag** | Win your second Bomb Bag upgrade. | `Item_BombBag_Large` |
| 28 | **Fuse on Wheels** | Get some Bombchus. | `Item_Bombchu` |
| 29 | **Din's Fire** | Receive Din's Fire. | `Item_DinFire` |
| 30 | **Big Deku Nut Bag** | Get your first Deku Nut capacity upgrade. | `Item_NutBag_Medium` or `Item_NutBag_Large` |
| 31 | **Plant It and See** | Get a Magic Bean. | `Item_MagicBean` |
| 32 | **Deep Diver** | Win the Silver Scale in Zora's Domain. | `Item_Scale_Silver` or `Item_Scale_Gold` |
| 33 | **Farore's Wind** | Receive Farore's Wind. | `Item_FaroreWind` |
| 34 | **Biggest Deku Stick Bag** | Get your second Deku Stick capacity upgrade. | `Item_StickBag_Large` |
| 35 | **Seeing Through Lies** | Finish the mask shop's errands and earn the Mask of Truth. | `Armor_Child_Mask_Truth` |
| 36 | **Grappling Hook** | Get the Hookshot. | `Item_Hookshot` or `Item_Longshot` |
| 37 | **A Song of Your Own** | Teach the scarecrow a tune, and hear it played back. | `Item_Melody_ScarecrowSong` |
| 38 | **Ghost Buster** | Defeat ten Big Poes. | flag `DefeatedEnemyNum.Enemy_Poe_Big` ≥ 10 |
| 39 | **Bottled Up** | Hold all five bottles. | bottles (counted) ≥ 5 |
| 40 | **Big Quiver** | Win your first quiver upgrade. | `Item_Quiver_Medium` or `Item_Quiver_Large` |
| 41 | **Fireproof** | Get the Goron Tunic. | `Armor_Adult_Goron` |
| 42 | **Flaming Arrows** | Get the Fire Arrow. | `Item_Arrow_Fire` |
| 43 | **Eye for the Hidden** | Get the Lens of Truth. | `Item_GlassTruth` |
| 44 | **A Blade That Won't Break** | Get Biggoron's Sword. | `Weapon_Sword_Biggoron` |
| 45 | **Biggest Quiver** | Win your second quiver upgrade. | `Item_Quiver_Large` |
| 46 | **Frozen Arrows** | Clear the Gerudo Training Ground and claim its prize. | `Item_Arrow_Ice` |
| 47 | **Crystal Barrier** | Receive Nayru's Love. | `Item_NayruLove` |
| 48 | **Maestro** | Learn all twelve songs. | songs (counted) ≥ 12 |
| 49 | **Heart of a Hero** | Grow to all twenty hearts. | hearts ≥ 20 |
| 50 | **Tough as Stone** | Halve the damage you take. | `Item_FairyBless_DefenseDouble` |
| 51 | **Spider Hunter** | Collect 10 Gold Skulltula Tokens. | `Item_Token_Gold` ≥ 10 |
| 52 | **Spider Tracker** | Collect 20 Gold Skulltula Tokens. | `Item_Token_Gold` ≥ 20 |
| 53 | **Spider Stalker** | Collect 30 Gold Skulltula Tokens. | `Item_Token_Gold` ≥ 30 |
| 54 | **Spider Slayer** | Collect 40 Gold Skulltula Tokens. | `Item_Token_Gold` ≥ 40 |
| 55 | **Spider Bane** | Collect 50 Gold Skulltula Tokens. | `Item_Token_Gold` ≥ 50 |
| 56 | **Curse Lifted** | Collect all 100 Gold Skulltula Tokens. | `Item_Token_Gold` ≥ 100 |
| 57 | **Deeper Diver** | Land a big fish as an adult and win the Golden Scale. | `Item_Scale_Gold` |

### Not tracked yet

The set's other 40, by what each would need:

- **Boss fights fought a certain way** (20): before an attack, without being hit, without an item or a healing fairy,
  with three hearts, against a timer; the game finished with every map, compass and boss key, or with none. The API
  reports what most need (`actors.died`, `actors.damaged`, Link's hearts and equipment); each is added once a game run
  has shown its signal.
- **Side quests and minigames with no item of their own** (18): Rise and Shine!!, Who Let the Dogs Out, Troublemaker,
  Super Cucco Catching, You Can Be a Star, Catch Me If You Can, Cuccos' Revenge, Walking on a Tightrope, You Spin Me
  Round, Last Breath, Lifestyle and Stones, Ghost Chaser, Jump Over, Kiss That Frog, The Fabulous Froggish Tenors, Wind
  Runner, Mischievous Hero, Accomplished Angler. This version has their people and minigames (their texts are in the
  game's messages). All but four (Walking on a Tightrope, Last Breath, Lifestyle and Stones, Kiss That Frog) have flags
  in Longshot's list of the game's flag names ([flag-names.md](../../../docs/modding/flag-names.md)); each is added once
  a game run has shown when its flag turns on.
- **Probably not in this version** (2): Money Solves Everything (no text about paying the castle's gate guard), and
  Fishing Lessons as RetroAchievements words it (this version weighs its fish in centimetres, not pounds).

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
