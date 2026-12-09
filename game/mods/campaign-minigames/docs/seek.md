# Seek (`flame.seek/1`)

A game of hide-and-seek: NPCs of the campaign hide all over its maps once the flags it waits for are set, each new
playthrough at spots picked among the seek's hand-placed ones, and Link finds each by talking to it. All found: what
it gives and sets.

The example is Flame of Hope's (its three kids, its maps, the Flame Blade `ember-blade-2`): a campaign of your own
writes its seeks in `data/seeks/<id>/seek.json`, its hiders NPCs of its own (the NPCs mod places them).

```json
{
  "format": "flame.seek/1",
  "id": "kids",
  "name": { "en": "Hide-and-Seek", "fr": "Cache-cache" },
  "has": { "ember-blade-2": 1 },
  "hiders": [
    { "npc": "kid-rook", "found": ":found-rook" },
    { "npc": "kid-wisp", "found": ":found-wisp" }
  ],
  "spots": [
    { "map": "emberfall", "at": [-3.6, 0, -5.3], "face": 180, "x-where": "behind the two pots by the well" },
    { "map": "ember-mine", "at": [-15.6, 0.3, -2.0], "face": 90, "x-where": "behind the boulder" },
    { "map": "cinder-hall", "at": [13.9, 0.1, 0], "face": 270, "x-where": "behind the east pillar" }
  ],
  "sets": [":KidsFound"]
}
```

| Field | Type | | What |
|---|---|---|---|
| `requires` | list of flags | none | Flags it waits for: the spots are picked once these are all set (and its `has` held) |
| `has` | items, each at least that many | none | What Link carries before it begins (the kids': the Flame Blade, `ember-blade-2`), as a talk's [`has`](../../campaign-dialogs/docs/dialog.md): a campaign tier by id, a later tier of its item counting too (the Sunfire Blade is the Flame Blade forged further), or the game's item by name. An item asks no flag of its own: prefer it to a flag a step sets only to say Link got it |
| `hiders` | 1 to 8 | required | Each an `npc` of the campaign ([npc](../../campaign-npcs/docs/npc.md), once each) and its `found` flag (a campaign flag, `:id`, its own: no other hider's): the NPC's [dialog](../../campaign-dialogs/docs/dialog.md) sets it when Link talks to it at its spot (found = talked to) |
| `gait` | `"walk"` or `"run"` | `"walk"` | How its hiders get to their spots and home again once found: with their look's `moves` ([npc](../../campaign-npcs/docs/npc.md#moves)), in a campaign map Link is in, they walk or run there; their spot's action is named `hide` (a dialog's `at` or `going`) |
| `spots` | 1 to 64, at least one a hider | required | Each a campaign map's id (`map`), `at` in that map's own metres, `face` (degrees about y, 0); `x-where` says what hides it |
| `gives` | 1 to 8 | none | `item` (`count`) and/or `rupees`, once all are found: given at once, with no scene. For the game's item-get, the last hider's dialog gives it in its talk (the kids' `found-last`: a trigger that waits for the other hiders' `found` flags) |
| `sets` | the campaign's flags | none | Set once all are found |

A hider's [day](../../campaign-npcs/docs/npc.md#an-action) names the seek: `{ "hide": "kids" }`, once, besides its own places.

What the system does (`game/mods/campaign-minigames/src/seeks.ts`, the minigames submod's, `game/campaign-lib/src/npcs/catalog.ts`, tested in the fake game):

- Once its `requires` are set and Link has what it `has` (`holdsOrBetter`, the items submod's), each hider is given a spot of its own (none twice), picked at random and kept with the
  playthrough (`:Spot_<seek>_<npc>`, the spot's number + 1): a new playthrough picks again.
- The NPCs system adds one action a spot to the hider's day, after its own, each held while the spot's flag
  (`:Hides_<seek>_<npc>_<k>`) is set: the seek sets it for the hider's spot until its `found` flag is set, so the NPC
  stands at its spot, then goes back to its day.
- All `found` flags set: it gives and sets, once (`:Seek_<seek>_done`). Nothing is picked or given until the
  playthrough's flags are read (the first frames, after a load), so its gifts are never given twice.
- Its flags are named of the seek's id and each hider's, their `-` written `_`: two seeks whose ids and hiders spell
  the same name (`kids` + `old-rook`, `kids-old` + `rook`) are refused when the data is read.
- The game puts a character's copy to sleep once Link is some 15 to 20 m from it, and wakes it when he comes back; a
  copy the game takes away for good (made where it has not loaded the map round Link) is made again once he comes
  within 12 m of its place, at most 3 times a visit of the map when it is lost while he is near
  (`game/mods/campaign-npcs/src/present.ts`).

**Not yet:** a hider is found by its words only (not by being seen, caught or carried back), and its spot is picked
among all of the seek's (no spot of a hider's own). No hint of where they are (a count of those left shows nowhere but
in their words).

## Modelled from the game

`test/model/seek/loose-cuccos.json` (in the Flame of Hope repository's root, with the campaign's own tests): the
village's cucco keeper's seven loose cuccos, a bottle for them all.

## Versions

- **1** (2026-12-04): the first.
