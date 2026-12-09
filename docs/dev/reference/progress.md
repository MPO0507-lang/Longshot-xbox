# The Progress and Collectibles pages

Two pages of the Insert menu's Cheats page, shown while the Debug tools are on: **Progress** (each part of the story and
each side quest done or not done at once, or a chapter's step, a switch, a chest at a time; a page for each part, its
flags by the room, cutscene or talk the game sets them in) and **Collectibles** (the
Gold Skulltulas, pieces of heart and chests of each area, each found or not). They replace the ImGui page of #2421, made
before the mod API.

| Part | Where | What it does |
|---|---|---|
| The catalog | `game/crates/progress` (pure Rust, tested without the game) | what the pages list, made from the player's RomFS: [`extract`](#the-catalog), the groups' table (`groups.rs`), a group's state and the changes that make it done or not done (`plan.rs`) |
| The game side | `game/crates/api/src/services/progress_host.rs` | `longshot/progress-host`: the catalog made on a thread and kept in the cache, the values read, the changes made |
| The pages | `game/mods/progress` (TypeScript, `system/progress`) | the two pages, drawn in the menu's slots `progress` and `collectibles` |
| The menu | `game/mods/menu/src/layout.ts` | the Cheats page's two links, and the two pages as slot pages (`slot`) |

## The catalog

Nothing the pages show is written in the code but the groups' table (`groups.rs`: the story's order, each group's
chapters, areas and rewards, by name): every flag, name, chest, collectible and text comes from the player's own files,
read once per game version and language.

- **Which flags there are:** `GameData/GameDataList.Product.<n>.byml.zs`, the last by name (slot 0's keys only).
- **Their names:** the strings of every file under `Event/EventFlow` and `Logic` (about 2,700), hashed (murmur3, as the
  game hashes a flag's name) and matched against the list. About a quarter of the Bools and nearly half of the Enums get
  one; the story's chapters (`Step_<chapter>`, Enums) are among them.
- **Where the game uses each flag** (`uses.rs`, read in the same pass): a logic file (`.ainb`, named for its room's
  prefab: `ForestTemple_Level_Room_12_Prefab_<hex>`) names a flag in a node's `GameDataName` input; a node that sets it
  (`TriggerGameDataSet...`) is followed up its `IsDrive` input to what drives it (a chest's logic, Link entering the
  room or reaching a spot, an event, a switch, a lock), up to 6 nodes back. An event flow names it in its strings: a
  cutscene's (`Dm_<area>_<id>`), a talk's (`Npc_<who>`), another event's (`flows` lists them). A prefab's copies are
  one place (`GerudoFortress_Common_Level_CarpenterSet_01_7087`: `GerudoFortress_CarpenterSet_01`). A flag's `home` is
  where it is set (its own area's places first: the first part of its name; the place most of those sets are in),
  else a room of its area that reads it, else a flow that names it (a cutscene before a talk before another event),
  else a logic that reads it; `by` what sets it there, `also` up to four other places. The pages group a part's flags
  by `home`, not by the words of their names (a flag "Appear Treasure Chest" sits with its room, not with the chests):
  the areas seen (`IsVisitLocation.<area>`, set by the title card) first, its chests, its rooms in order (by number or
  letter), its other places, cutscenes and events, its talks in one section, the flags no file uses, the boss's last.
- **The areas' title cards:** `IsVisitLocation.<area>` for each row of `RSDB/Location`.
- **The chapters that wait for another:** `RSDB/Challenge`'s `DependFlagName` (the game moves such a chapter from
  `NotReady` to `Ready` when the other is complete; a group done or undone moves it the same way).
- **Chests and collectibles:** every map, `Banc/<area>/*.bcett.byml.zs`: its `Obj_TBox...` actors, each with what it gives
  (`Drop__OverwriteDropActor`, else `Drop__DropActor`; `gives`: one of the Inventory editor's items, an amount of rupees
  or ammunition by the game's words for it, a piece of heart, its dungeon's small key (`Item_Dungeon_SmallKey_<area>`,
  given as the game's own event gives it: the keys held and the keys ever got), or its `IsGetMap`, `IsGetCompass` or
  `IsGetBossKey`) and its "opened" switch `IsTreasureBoxOpen.<placement id>` (the
  one chest model with none has its placement's Bool64); its Gold Skulltulas and pieces of heart lying in the world, each
  its placement's Bool64. A chest matters to the story when it gives one of the Inventory editor's items or a dungeon's
  key, map or compass. The game's 36 pieces of heart are the maps' `HeartPieceAnchor` markers: one beside each piece
  lying in the world, each heart chest, and each reward (a mini-game's, a scrub's, the frogs'), whose
  `HeartPieceAnchor_GameDataPath` names the reward's Bool switch; Collectibles counts the three kinds.
- **The prizes no chest gives:** a mini-game's or a reward's switch and what it gives (the cuccos' bottle, the scales,
  the quivers, bullet, bomb, stick and nut bags, the Skulltula House's wallets and Stone of Agony), a table in
  `groups.rs` (`PRIZES`) read from the event flows that hand them over; only the items the Inventory editor gives.
- **The words:** the text archive of the player's language (`Mals/<code>.Product.<n>.sarc.zs`): each chapter's quest log
  (`ChallengeMsg/Info_<chapter>.msbt`: its title, each step's words and what to do next), the items' names
  (`ActorMsg/PouchContent.msbt`, ...) and the areas' (`LocationMsg/Location.msbt`, by folder; a dungeon's group is named
  as its area).

The game makes it on a thread of its own the first time the pages ask for it (the menu open with the Debug tools on),
its files read on 8 threads (about a second; a reader waits rather than read more than 32 files past the one taken next,
so a slow file holds few in memory), and keeps it in the game folder's `cache/progress/catalog-<code>.json`, its first
line the key it was made for: the GameDataList's and the archive's names and sizes, every other file the extract reads
(`READ_DIRS`: their paths and sizes, from the RomFS's index, no file read), the Inventory editor's items and the
catalog's `VERSION` (raise it with any change to what the extract finds), so a game update or a mod that changes a map
makes it again. A later start, or another language, reads its own file. A catalog is whole or none: an event flow, a
logic file or a map that cannot be read or understood fails it, naming the file, and nothing is kept.

`catalog()` gives the script its catalog in one call, which a callback's 5 ms of CPU must hold: the flags as columns
(`name`, `kind` as one letter each, `home`; an object for each of some 3,000 flags made the call cost about 15 ms on the
3900X, against 2 ms as columns), a chest's gifts as whether it has any (`gives: true`), and no keys. What sets each flag
and its other places (`by`, `also`) are `uses(flags)`, which a section of the pages asks for its own flags when the
player opens it.

## Values and changes

`values()` reads every listed flag as `game.flags` does (a Bool64 from the save's sorted list, its entry's place kept), a
chapter's as its step's index, and each group's state (not done, part done, done: its chapters, switches and chests that
matter as done has them, or none of them), and the edits waiting and why the last one was refused. A change asked counts
as made until its edit is made or refused, a save is loaded, or 30 s have passed.

The pages never poll. The acquire phase's step (`progress_host_step`, after the Mods tab's) looks every 15 frames while
a page of a holder of `progress.host` watches (`watch(true)`, counted) and the Insert menu is open with the Debug tools
on: its first look starts the catalog, and each fires `progressHost.changed` when the state (ready, reading, a save
played, the Debug tools), an edit's outcome or a value moved since the holders were last told or read them; once more
as the Debug tools are turned off, to tell it. The values it reads there are outside the scripts' budget; nothing is
read with the menu shut.

### Edits

Each change (`set`, `group`) is one **edit** (`game_core::edits`): its writes and its gifts together, queued and made
at Link's next update, one an update, beside the Debug tools' actions, on the save and the inventory as they are then.
It is made whole or not at all: refused (`values().refused` says why) when another save is played by then, when an item
it gives cannot be read, or when a write fails; turning the Debug tools off, or no save, drops the edits waiting. A gift
is resolved when it is made, not when it is asked, so two quick changes to one item never read a stale count:

| Kind | Written through |
|---|---|
| Bool | the game's Bool setter (`GameData::set_bool_queued`): the live value and the save's copy, taken at its next update |
| Enum (a chapter's step) | the game's Enum setter (`set_enum_queued`), the step's name's hash |
| Int | the game's Int adder (`add_int_queued`), the difference from the value it will have |
| Bool64 | in place (`set_bool64`): the game has no setter for the kind, and its own writes are in place too. Only an entry the save has: the game adds one the first time the placement's map loads, so a collectible never met cannot be set yet |
| A gift (an item had, an amount, an upgrade's next size, pieces of heart, a dungeon's small key) | the inventory as the Inventory pages change it, at the edit's update: an item had only when it is not had already (and taken only when it is), an amount within its cap, the upgrade's tiers held then, a small key to the keys held and the keys ever got |

A group done moves its chapters on to the step it ends at (never back from a later one), sets its switches, opens its
chests that matter and the overworld chests that give one of its rewards, gives what each switch that changes stands
for and its rewards (each once: a reward a chest of the same edit gives is not given again; a counted reward, a bottle,
only as the part becomes done or a done part is undone); not done, it undoes the same (never on from an earlier step). The Three Spiritual Stones move the Door of Time's chapter between its
Step02 and Step03 as each stone's chapter is done.

A chest's or a collectible's row ticked gives what it holds, and unticked takes it back: its item (as the Inventory
pages give it), its amount (rupees, ammunition, a Gold Skulltula's token, in the Inventory pages' steps), a piece of
heart (the Debug tools' `HEART_PIECE_ACTION`: four make a heart, Link's most life 4 more in quarters; one taken from
none takes a heart back and leaves three), or its dungeon's key, map, compass or boss key. A prize's switch ticked
gives its prize the same way, an upgrade's (a quiver, a bag) the next size up, and unticked takes it (the biggest size
held) back. Only as the switch turns: ticking a row already ticked gives nothing. Edits are made only while the Debug
tools are on.

A placement's Bool64 is in a save only once the game has made its entry (the first time its map loads, or it is
collected), and the game has no setter that adds one: until then its row says it is not in this save yet.

Progress's search field finds the parts, side quests and flags a word is in (their names, the title of the section
their row is under, the names of the items a prize gives), from an index made a slice a frame (`SEARCH_STEP` things) so the script stays within its time. A part's page and
another flags' page have the same field over their own rows (`pageScope`, `scoped`: the index's things on the page, each
under its section there), and Collectibles one over its rows (`collectiblesIndex`: an unnamed placement too, which
Progress's index leaves out), of the kinds picked. Each page keeps its own query.

Changes are made only while a save is played (`state().play`: the game in play or paused).

The menu's Progress and Collectibles links show only while `system/progress` runs (layout.ts `withMod`, looked at each
frame the menu is open): switched off in the Mods tab or stopped by its faults, the links go, and a page of it open says
so, its Back leaving it.

## Tests

- `cargo test -p progress`: the hash, the list's reader, the extract over a RomFS of the tests' own, the plans.
- `cargo test -p game-core edits`: an edit made whole or refused, its gifts on the live inventory.
- `cargo test -p api progress_host`: the edits asked and their outcomes, the cache's key and file, the ordered reads.
- `game/mods/progress/test/`: the rows from a catalog of the tests' own, and the pages in the menu's slots
  (`cargo test -p modtool`).
- `game/mods/menu/test/text-keys.test.ts`: the new links and pages translated.
