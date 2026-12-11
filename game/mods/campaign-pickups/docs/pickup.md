# Pickup (`flame.pickup/2`)

An item of the game's lying in one of the campaign's maps, or at a place of one of the game's own maps (`at`), taken
the way a piece of heart is: the game's Take prompt,
Link's item-get pose with the item raised in his hands and the game's flash, and the get box with the campaign's own
words. Flame of Hope's three, the examples of this page: the Goron's Bracelet lies before Bolder in the Goron Chamber;
the Star Iron (its rare metal, a tier of its items) in the Cinder Hall's arena once its guardian falls; an Empty Bottle
by the pool of Zora's Domain, a map of the game's. Another campaign writes its own in
`data/pickups/<id>/pickup.json`, with the same fields. A
campaign map lays it with an empty whose custom property is `pickup = "<id>"` ([map](../../campaign-maps/docs/map.md)); in one of the game's own
maps, its `at` says where. A chest or an item **the game placed** is changed where it is with `takes`
([below](#a-chest-or-an-item-of-the-games-takes)).

```json
{
  "format": "flame.pickup/1",
  "id": "zora-bottle",
  "gives": "Item_Bottle",
  "name": { "en": "Empty Bottle", "fr": "Flacon vide" },
  "getMessage": { "en": "You got an Empty Bottle!\nSomeone by the pool must have lost it." },
  "flag": "ZoraBottleTaken",
  "at": { "map": "ZoraDomain", "position": [5.5, 103.9, -26.5], "age": "child" }
}
```

```json
{
  "format": "flame.pickup/1",
  "id": "goron-bracelet",
  "gives": "Item_Gauntlet_Goron",
  "name": { "en": "Goron's Bracelet", "fr": "Bracelet Goron" },
  "getMessage": { "en": "You got the Goron's Bracelet!\nNow you can pull up bomb flowers." },
  "description": { "en": "A Goron's bracelet. With it you can pull up bomb flowers." },
  "flag": "BraceletTaken"
}
```

## Fields

| Field | Type | | What |
|---|---|---|---|
| `format` | `"pickup/1"`, a prefix before it or not | required | The structure and its version: bare, with the toolbox's word (`"flame.pickup/1"`, as in these pages) or with your campaign's own prefix ([the format's prefix](../../../campaign-lib/docs/data.md#the-formats-prefix)) |
| `id` | id, at most 24 | required | Its id: a map's `pickup` names it; the game item made of it is `Obj_<word>_<Id>` (`Obj_M7ca6e111_GoronBracelet`) |
| `gives` | the game's item name, or a tier's id | required | What Link gets: the game's item (`Item_Gauntlet_Goron`, a capital first, as the game names its own), or a tier of the campaign's (`rare-metal`, data/items; a lower-case name that is no tier is refused at the start, and so is any tier when the items mod is not in the game: [README](../README.md#works-alone--with)): its model lies there and rises in his hands (a tier drawn by a `mesh` has it drawn over the copy, lying and raised: the pickups tell the items submod; a tier drawn as a `model` lies as that model) |
| `appears` | a campaign flag's id | none | It lies there only once this flag is set (`GuardianDown`: as the guardian falls, the map's Presence following its own flag `<Id>Lies`, kept by the runtime; no other pickup's `flag` may be that name); without it, from the start |
| `name` | text | required | The item's name in the get box's title and the pouch |
| `getMessage` | text | required | The get box's words: broken into the message box's lines (46 characters each) at word boundaries, refused if it takes more than its 3 lines |
| `description` | text | none | Its caption |
| `flag` | a campaign flag's id | required | Set once it is taken: it is no longer in the map (its placement's Presence), and a quest's step may need it (`:BraceletTaken`). One pickup a flag |
| `at` | `{ map, position, age? }` | none | Where it lies in one of the game's own maps: `map` the game map's name (`ZoraDomain`, a capital first; the campaign's own maps lay it with an empty instead, and an empty naming a pickup with `at` is refused: one place a pickup), `position` `[x, y, z]` in the map's units (as `player.state().position` gives it standing there), `age` `"child"`, `"adult"` or `"both"` (the default): the version of the map, Link's age there. It lies there only while the campaign is played |

## A chest or an item of the game's (`takes`)

A file that `takes` one of the game's chests or freestanding items changes it where the game placed it, in every
playthrough of the campaign: **only what the file states changes**, and a file with `takes` alone changes nothing (it
names the chest, and the chest stays the game's).

```json
{
  "format": "flame.pickup/2",
  "id": "forest-chest",
  "takes": { "map": "KokiriForest", "placement": "0x00a1b2c3d4e5f607" },
  "gives": "rare-metal",
  "flag": "ForestChestOpened"
}
```

| Field | | What |
|---|---|---|
| `takes` | required | `map`: the game map it is in (`KokiriForest`, a capital first); `placement`: its placement's id, 16 hex digits (`0x` before them or not) |
| `gives` | none: the game's own | What it gives in place of the game's item: an item of the game's (`Item_Bomb`) or a tier of the campaign's (`rare-metal`, which needs the items mod, as above) |
| `name`, `getMessage`, `description` | none: the given item's own | The get box's title, words and caption, the campaign's: with `gives` only, and `name` with `getMessage` |
| `flag` | none | A campaign flag set once the place is checked (the chest opened, the item taken): a quest's step may need it. A chest's is set as the game's own switch for it goes from 0 to 1 ([below](#when-a-taken-chests-flag-is-set)) |
| `appears` | none: there as the game has it | A campaign flag's id (`ChestShown`, not its own `flag`): the chest or item is there only once that flag is set ([below](#there-only-once-a-flag-is-set-appears)) |
| `at` | refused | It is where the game placed it |

What each does:

- `gives` is the game's own **reward** for that place (Longshot's `rules.rewards`, by `<map>/<placement>`): the game
  sets the chest's drop up with it as the map loads, and no code of the campaign's runs as it is opened. Without words
  of ours the item itself is given, with its own get box (a tier's are the tier's, from data/items). With `name` and
  `getMessage` it is given through a copy of the piece of heart made for it (as a pickup lying in a map is), its get
  box ours; once out of the get event the copy is taken back and the item given (`items.grant`, keyed
  `pickup:<id>`).
- The change is that placement's, in the campaign's playthroughs only (the submod runs only while the campaign is
  played). The rewards are set as the submod starts: a chest already set up keeps its item until its map is loaded
  again.
- The game's rewards are **shared by several mods, a place one mod's** (Longshot's claim `items.rewards`): your
  campaign's minigame prizes or another mod's chests may be rewards beside these. A place another mod already has,
  or every place while a randomizer holds the rewards alone (`items.rewards` in its manifest's `claims`), keeps the
  game's own there, and the log says so (`pickups: <id> keeps the game's own at ...`, with Longshot's reason naming
  the other mod). On a Longshot from before the shared claim, rewards were one mod's at a time: a second rewarding
  mod's are all refused that way.
- Its opened state is the game's own (the chest's flag in the save), as for any chest of the game's.
- Only a place the save keeps by its id is matched: a chest, a piece of heart, a small key, a collectible. One the game
  sets back by itself (a pot, grass, a rupee that comes back) is never matched: its `gives` changes nothing.
- One file a placement: a second file taking the same `placement` is refused by name.
- **Not yet seen in the game.** The fake game's tests pass, but in a run of Longshot v4.1.0-163 (2026-12-10) two
  Kokiri Forest chests taken this way still gave the game's own item. Longshot lists a reward changing a chest's item
  as not yet confirmed in a run (its `docs/dev/reference/items.md`). Until a Longshot release confirms it, check your
  chest in the game before you rely on it.

### When a taken chest's flag is set

The game keeps whether one of its chests is open in a switch of its own, `IsTreasureBoxOpen.<the chest's placement id,
in decimal>` (`0x00a1b2c3d4e5f607` is `IsTreasureBoxOpen.45514025410622983`): 0 until it is opened, then 1, in every
save for every chest. A Longshot up to v4.1.0-163 fires no `items.checked` for a chest (it reads only the save's
`Bool64bitKey` places, which a chest's opening does not change), so the submod reads that switch itself, for each
taken chest with a `flag`, four times a second:

- the switch going from 0 to 1 while Link plays or is in an event (`state().mode` `play` or `movie`: the chest's own
  opening event included) sets the flag, once;
- in any other mode (the title screen, a pause, a map's load), and when a save is loaded, nothing is compared: the
  next look in play reads the switches anew. A save's load writes its switches in those modes (from the title, or
  from the pause menu while Link's update is stopped), so a save loaded with the chest already open sets nothing: the
  flag is the campaign's playthrough's, set when its chest was opened in it;
- a place that is no chest (a piece of heart, a collectible) has no such switch: its flag is set by `items.checked`
  alone, as before.

A Longshot that also fires `items.checked` for a chest (its fix reads the same switch: the check names the chest's
`<map>/<placement>`) sets the same flag at the same opening: it is set once, whichever comes first, and the log may
say `opened` twice. The rule is the game's, the same for every chest it placed, so nothing is written per chest: the
`placement` in `takes` is all it needs. Seen in the game: one of Mido's house's chests' switch went from 0 to 1 as it
was opened (2026-12-10), and another team checked the rule on 105 chests.

### There only once a flag is set (`appears`)

```json
{ "format": "flame.pickup/2", "id": "grove-chest", "takes": { "map": "KokiriForest", "placement": "0x00a1b2c3d4e5f607" },
  "appears": "GroveCleared" }
```

The chest is in its map only once the campaign's flag `GroveCleared` is set (a quest's step, a battle won). Longshot
cannot yet give one of the game's placements a flag's Presence (a placements patch sets only what a placement has:
the toolbox's Phase C item LA-6), so the pickups mod keeps it at run time, with the shared keeper
(`game/campaign-lib/src/data/keep-presence.ts`):

- as a map with such a placement loads, the loading screen is held; the map's placements are read
  (`read.placements`: the placement's actor and place), and while the flag is clear the actor of that file nearest
  that place (within 1 m) is taken away (`actors.despawn`, nothing written in the save). The log says
  `pickups: <id> not there in <map> (by its flag): <actor> <placement> taken away`;
- the flag read is the playthrough's: until the flags mod has given it (just after a load) the screen stays held, so
  nothing is taken away on an unread flag;
- **the flag set while Link is in that map**: the chest is there from the next load of the map (as the game reads
  its own Presence as a map loads), said once in the log. It does not pop in under his eyes;
- with `flag` too, the chest is opened as any chest once it is there;
- without the flags mod, a campaign flag reads unset: the chest never appears;
- a placement the map does not have, or whose actor is not found at its place, stays the game's, said once.

### Change a game chest's contents, step by step

1. **Find the chest's placement id.** Run `Longshot.exe mod catalog --maps <GameMap>`: its `game/maps/<map>.json`, on
   your PC, lists each placement's actor, place and `hash` (the same 16 hex digits). A chest is an `Obj_TBox_*`
   actor; pick it by its place (stand by it in the game and read `player.state().position`). A mod listening to
   `items.checked` hears the same id as the chest is opened (`<map>/<id>`).
2. **Write the file** `data/pickups/<id>/pickup.json` with `takes` and `gives` (and, if you want the get box in your
   words, `name` and `getMessage`; a `flag` if a quest waits for it).
3. **Start the campaign** (a new game, or load before entering that map): the log says
   `pickups: 1 of the game's give another thing: <map>/<placement> <gives>`. Open the chest: Link holds up what you
   gave, and the get box says its words or yours.
4. **To undo it**, delete the file (a file with `takes` alone is the same as none).

To change what one of the game's chests drops to another of **the game's actors** without a reward (a placement
parameter, per map), the maps submod's `mapedit` sets `Dynamic/Drop__DropActor` ([mapedit](../../campaign-maps/docs/mapedit.md)).

## What the systems do with it

| Part | Status |
|---|---|
| Read and checked at the start (ids and flags each once; a lies flag no other's; what it gives a tier there is or a game item; a map's `pickup` one of them) | Done: `game/campaign-lib/src/pickups/pickup.ts` (`checkPickups`), `game/mods/campaign-maps/src/content.ts`; tested (`game/mods/campaign-pickups/test/review.test.ts`). A mistake is said as the game starts, in its log (`mod check` does not read a campaign's data) |
| Made an item of the game's (`content.item`): a copy of the piece of heart (`Obj_Heart_Piece`: it lies on the ground, the game's Take and item-get event) with the given item's pouch entry, model and get animations (`add` of its `PouchContentRef`, `ModelInfoRef`, `ASInfoRef`, `ASRef`, `AnimationRef`: the piece of heart's own animations hold another model away from Link's hands), and the texts under the copy's name (the get box reads them by it). A pickup that gives a tier is made of the game's item that tier is, takes over or is built on | Done: `game/mods/campaign-pickups/src/declare.ts` (the content module, `src/content.ts`); in the game (2026-12-03), the bracelet rises over Link with the game's flash and the box says its words |
| In a game map (`at`): the game's maps cannot be given a flag's Presence (`content.place` has none), so the runtime sets it there itself: spawned (`actors.spawn`) while Link is in that map at that age, it is not taken (its flag not set, and its copy not in Link's pouch: the game's get event leaves the copy there until it is over, and none is set in its place meanwhile) and its `appears` flag (if any) is set; taken away (`remove`) when one of them no longer holds; the game removes it with its map, and it is spawned again at the next visit while it should lie there. Only the campaign's playthrough has it: the submod runs only while the campaign is played | Done: `game/mods/campaign-pickups/src/runtime.ts` (`keepPlaced`); tested in the fake game (`game/mods/campaign-pickups/test/pickups.test.ts`); **not yet played** |
| One of the game's taken that `appears`: taken away as its map loads (behind the held loading screen) while its flag is clear, there from the next load once it is set | Done: `game/mods/campaign-pickups/src/presence.ts` with `game/campaign-lib/src/data/keep-presence.ts`; tested in the fake game (`game/mods/campaign-pickups/test/presence.test.ts`) |
| One of the game's taken (`takes`): its `gives` the game's reward for its place (`rules.rewards`, needs `state.write`), through a copy when it has our words; its `flag` set on the place's check (`items.checked`), and for a chest as its own switch goes from 0 to 1 in a map (`watchOpened`, `lookOpened`; not for a save loaded with it open); nothing for a file with `takes` alone | Done: `game/mods/campaign-pickups/src/takes.ts`, the copy in `src/declare.ts`; tested in the fake game (`game/mods/campaign-pickups/test/takes.test.ts`: the outputs and the reward table hold only what the files state; the switch 0 to 1 sets the flag, set at the start or while a map loads it does not) |
| Taken: the get event leaves the copy in the pouch; in play, out of the event, the copy is taken back (`items.remove`), the game's item given (`items.grant`, keyed `pickup:<id>`: once) and the flag set | Done: `game/mods/campaign-pickups/src/runtime.ts`; tested in the fake game (the campaign's `test/quests.test.ts`); in the game, the bracelet held, `BraceletTaken` set, the quest moved on |

## Modelled from the game

| Model | What it says |
|---|---|
| `test/model/pickup/letter-in-a-bottle.json` (the campaign's own `test/model/`) | The bottle with a letter lying in the lake (`Item_Bottle_Letter`), found as a freestanding item |

**Not yet:**

- **`appears` on one of the game's** (`takes`) is kept at run time (above): it appears at the next load of its map,
  not the moment its flag is set, and the game's actor is there for the load's own frames before it is taken away
  (behind the loading screen). A real Presence (Longshot's placements patch adding `Presence`, Phase C LA-6) would be
  the game's own; the file stays the same.
- A chest's own words (the game's get box for its item) are the given item's or ours; the chest's own opening (its
  camera, its fanfare) is the game's.

- The game's own freestanding items (a piece of heart, a small key) keep their taken state with the game's own flag of
  the placement; a pickup's is the campaign's flag, kept with the playthrough.
- The copy is a heart piece's copy: its get event is the heart piece's (no count of pieces is shown: the given item's
  pouch entry replaces it). An item the game gives only from a chest or a character may play differently; each new
  `gives` wants a game run.

## Versions

- **2** (2026-12-10): `takes`, one of the game's chests or items changed where it is (only what the file states).
  A version-1 file reads as it did; a file with `takes` says `pickup/2`. 2026-12-11: `appears` with `takes` (it was
  refused; optional: a file without it reads as before).

- **1** (2026-12-03): the first. `at` (2026-12-04): a place of a game map, a field added (files without it read as
  before). 2026-12-09 (the code review; no field changed): refused at the start, in words: a `gives` in lower case
  that is no tier, a lies flag that is another pickup's flag, a file that is not JSON.
