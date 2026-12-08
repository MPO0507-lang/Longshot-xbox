# Achievements

On Windows builds with native pause-menu support, open **Achievements** between **Items** and **System**. Other builds can use the **Achievements** button under **System** when the game supports pause buttons and a slot is available.

In the pause browser, **All** opens by default and shows locked achievements in gray. The All button shows your overall unlock count. **All**, **Unlocked** and **Locked** each have three columns for Green, Blue and Red Rupee achievements. The large Rupee below **Toast Settings** changes from gray to gold when you earn the final award. Tracked counts appear beside achievements in their columns. Select an achievement to read its requirements in the details panel above the lists. Named rewards, specific discoveries, and secret challenges show a spoiler-free hint while locked and reveal their requirements when earned.

The catalog and toast settings are also available under Insert → Mods → Built in → Achievements. **Enable achievements** is the first checkbox in Insert → Gameplay. It is off by default and saved per profile. Turning it off hides the pause-menu entry, the built-in Mods entry and its settings, and stops new unlocks and toasts. Previously earned achievements are kept. If you enable the native tab after the game has already built its stock pause layout, the tab uses fallback artwork until the game rebuilds that layout. Restarting the game loads the native artwork on the next pause.

- **Green Rupee** awards normal progression, such as acquiring a new tool.
- **Blue Rupee** awards side activities and milestones, such as finding a particular Great Fairy or reaching 10 hearts.
- **Red Rupee** awards whole sets and maximum totals, such as finding all six Great Fairies or collecting all 100 Gold Skulltula Tokens.
- **Gold Rupee** is the final award for earning every Green, Blue and Red achievement in the base catalog.

Use the four preview buttons there to try the unlock cards in the game's HUD. Previews never award achievements. Unlocks from a loaded save are grouped as its progress becomes available. Each rupee tier gets one toast with the achievement name or a count for that tier. Gold gets its own card after the regular unlocks.

The Settings section on the Achievements page controls unlock pop-ups, HUD corner, size, display duration, animation, and whether to show the description. Toasts stay inside the fitted game picture and use the centred 16:9 area in the centred Ultrawide menus modes. Small uses the original size, Middle is 125%, and Big is 150%. Preview buttons use the same presentation settings and work even when unlock pop-ups are off.

General firsts, milestones, and collection totals stay visible while locked. Tracked collection goals show their counts. The details panel adds **(Mod Achievement)** to the end of titles from outside the built-in catalog. A locked secret still shows its hidden title.

## Add an achievement from a mod

Use the [public registration API](../../../docs/modding/mods-together.md#registering-achievements) to add your own Green, Blue or Red Rupee achievements and report their progress. Gold follows the built-in catalog.

## Add a built-in achievement

Use this workflow for a pull request to Longshot's base code. Mod authors cannot assign the private base-game
marker. An existing mod achievement becomes eligible for Gold only when a merged PR adds a built-in definition.
The new definition can credit existing players by checking saved game progress against its own requirements.

1. Add a row to `baseCatalog` or to the relevant built-in group in [src/catalog.ts](src/catalog.ts). Choose a unique, permanent ID and a Green, Blue or Red tier. Earned awards use that ID across saves. The system mod marks each built-in entry for Gold automatically and reserves `get-every-achievement` for Gold itself.
2. Reuse an existing metric where possible. For acquisition awards, prefer a saved chest or reward check and use the same ID for alternate legitimate sources. Use `track` for a visible count and `hidden` for entries that would reveal a reward or discovery. Collection totals should count each distinct member once.
3. Add the title and description under the same ID in [strings/en.json](strings/en.json) and update the [translations](strings/). Add a spoiler-free hint for hidden entries. A hint can suggest where to look without naming the reward, exact location or solution.
4. Verify a fresh unlock and retroactive credit where the save keeps the evidence. Verify that inventory-only grants leave awards locked when they require a saved reward flag. Keep reward checks on the existing events and one-second timer. If the milestone affects a completion total, verify the count and check that Gold still awards last.

Run these from the checkout root with the builder for your Longshot version.

```sh
Longshot.exe mod check game/mods/achievements
Longshot.exe mod test game/mods/achievements
```

For a live check, use a copied save and load the checkout's system mods with
[`HOS_SYSTEM_MODS_DIR`](../../../docs/modding/system-mods.md#working-on-a-system-mod-hos_system_mods_dir).

## How tracking works

The mod reads the active save through Longshot’s Mod API. Chest rewards use the opened flag for the original placement. The mod finds the chest IDs in the player's map files on Longshot's data reader, once per start, then checks only the matching placements. Story equipment and songs use their reward, quest or teaching flags. The Deku Shield, Hylian Shield, Goron Tunic, and Zora Tunic each count if the save has a matching reward flag, a purchase recorded by the mod, or the item in the inventory. The inventory fallback credits shop equipment already owned in older saves.

Saved flags also cover fairy visits, bean plots, Fairy Thoughts and bottle quest rewards. The first mask sale reads the
mask-trading quest’s first sale step and all later steps. The Mask of Truth requires the quest’s completed step. The
Giant’s Knife reads the saved acquisition record for either the intact or broken blade. Completing the Biggoron
Sword quest also earns the Knife achievement and satisfies its equipment entry in that save. A profile that
already earned the Biggoron Sword receives the Knife achievement on its next progress check. Collection totals
count each required member once. Skulltula milestones count distinct saved Gold Skulltula placement flags in the
active save.

Maximum hearts come from Link’s maximum life, at four life units per heart. The first boss container uses the dungeon pickup flags. For Pieces of Heart, the mod reads the map markers and uses either the linked pickup or chest flag or the saved quest reward flag. Each piece counts once, including in an existing save. The first piece and first assembled container unlock at one and four saved pieces. If the save exposes three piece rewards, the mod can recover the fourth when every boss pickup flag is readable, normal-world maximum health accounts for one extra container, and the game reports four pieces collected with an empty piece meter.

The mod checks saved progress after save loads, map loads, relevant item grants and completed placement checks. A one-second check in active play catches saved changes that have no matching event. Progress counters follow the loaded save. A temporarily unavailable read keeps the last value from that save. Changing a filter keeps the existing columns where the tier has rows in both views. Qualifying milestones can unlock retroactively.

Each of the 25 individual rematches has a Green achievement for its first clear in the main world. The mod uses saved defeat flags, cleared rooms or the quest steps that follow a boss fight, so an existing save earns the same credit. Picking up a boss's Heart Container still counts toward the separate first-container achievement.

Each individual Hall of Fallen Foes rematch and each of the three gauntlets has a Blue achievement for the Gold time target and a Red achievement for the Master time target. Both individual rematch entries stay hidden until the profile earns the corresponding Green story clear. The details compare the active save's best time with the target in minutes and whole seconds. The medal check uses the full recorded time. Existing eligible best times qualify when a save loads. The mod also refreshes times when play returns to the Hall.

Target sources are the [boss medal table](https://gamewith.ai/legend-of-zelda-ocarina-of-time/en/bosses),
the [Stalfos variants](https://gamewith.ai/legend-of-zelda-ocarina-of-time/en/bosses/stalfos),
the [Iron Knuckle variants](https://gamewith.ai/legend-of-zelda-ocarina-of-time/en/bosses/iron-knuckle),
and the [gauntlet target times](https://gamewith.ai/legend-of-zelda-ocarina-of-time/en/articles/hall-of-fallen-foes).

Once earned, an achievement’s ID is stored in the mod’s profile data and shared across saves in that profile. Repeated checks keep that ID earned and award it once. Gold follows all Green, Blue, and Red entries marked internally when the built-in catalog is created, including when loading a save completes several in one batch. The marker belongs to the original definitions. An external achievement cannot opt in by declaring a field or reusing an ID. On startup, Gold is retracted if the profile is missing any achievement in the current base catalog. It unlocks again after the missing base achievements are earned. The older prototype’s migration also rechecks the six-fountain award.
