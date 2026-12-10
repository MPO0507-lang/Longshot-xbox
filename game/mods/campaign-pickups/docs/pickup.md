# Pickup (`flame.pickup/1`)

An item of the game's lying in one of the campaign's maps, or at a place of one of the game's own maps (`at`), taken
the way a piece of heart is: the game's Take prompt,
Link's item-get pose with the item raised in his hands and the game's flash, and the get box with the campaign's own
words. Flame of Hope's three, the examples of this page: the Goron's Bracelet lies before Bolder in the Goron Chamber;
the Star Iron (its rare metal, a tier of its items) in the Cinder Hall's arena once its guardian falls; an Empty Bottle
by the pool of Zora's Domain, a map of the game's. Another campaign writes its own in
`data/pickups/<id>/pickup.json`, with the same fields. A
campaign map lays it with an empty whose custom property is `pickup = "<id>"` ([map](../../campaign-maps/docs/map.md)); in one of the game's own
maps, its `at` says where:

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

## What the systems do with it

| Part | Status |
|---|---|
| Read and checked at the start (ids and flags each once; a lies flag no other's; what it gives a tier there is or a game item; a map's `pickup` one of them) | Done: `game/campaign-lib/src/pickups/pickup.ts` (`checkPickups`), `game/mods/campaign-maps/src/content.ts`; tested (`game/mods/campaign-pickups/test/review.test.ts`). A mistake is said as the game starts, in its log (`mod check` does not read a campaign's data) |
| Made an item of the game's (`content.item`): a copy of the piece of heart (`Obj_Heart_Piece`: it lies on the ground, the game's Take and item-get event) with the given item's pouch entry, model and get animations (`add` of its `PouchContentRef`, `ModelInfoRef`, `ASInfoRef`, `ASRef`, `AnimationRef`: the piece of heart's own animations hold another model away from Link's hands), and the texts under the copy's name (the get box reads them by it). A pickup that gives a tier is made of the game's item that tier is, takes over or is built on | Done: `game/mods/campaign-pickups/src/declare.ts` (the content module, `src/content.ts`); in the game (2026-12-03), the bracelet rises over Link with the game's flash and the box says its words |
| In a game map (`at`): the game's maps cannot be given a flag's Presence (`content.place` has none), so the runtime sets it there itself: spawned (`actors.spawn`) while Link is in that map at that age, it is not taken (its flag not set, and its copy not in Link's pouch: the game's get event leaves the copy there until it is over, and none is set in its place meanwhile) and its `appears` flag (if any) is set; taken away (`remove`) when one of them no longer holds; the game removes it with its map, and it is spawned again at the next visit while it should lie there. Only the campaign's playthrough has it: the submod runs only while the campaign is played | Done: `game/mods/campaign-pickups/src/runtime.ts` (`keepPlaced`); tested in the fake game (`game/mods/campaign-pickups/test/pickups.test.ts`); **not yet played** |
| Taken: the get event leaves the copy in the pouch; in play, out of the event, the copy is taken back (`items.remove`), the game's item given (`items.grant`, keyed `pickup:<id>`: once) and the flag set | Done: `game/mods/campaign-pickups/src/runtime.ts`; tested in the fake game (the campaign's `test/quests.test.ts`); in the game, the bracelet held, `BraceletTaken` set, the quest moved on |

## Modelled from the game

| Model | What it says |
|---|---|
| `test/model/pickup/letter-in-a-bottle.json` (the campaign's own `test/model/`) | The bottle with a letter lying in the lake (`Item_Bottle_Letter`), found as a freestanding item |

**Not yet:**

- The game's own freestanding items (a piece of heart, a small key) keep their taken state with the game's own flag of
  the placement; a pickup's is the campaign's flag, kept with the playthrough.
- The copy is a heart piece's copy: its get event is the heart piece's (no count of pieces is shown: the given item's
  pouch entry replaces it). An item the game gives only from a chest or a character may play differently; each new
  `gives` wants a game run.

## Versions

- **1** (2026-12-03): the first. `at` (2026-12-04): a place of a game map, a field added (files without it read as
  before). 2026-12-09 (the code review; no field changed): refused at the start, in words: a `gives` in lower case
  that is no tier, a lies flag that is another pickup's flag, a file that is not JSON.
