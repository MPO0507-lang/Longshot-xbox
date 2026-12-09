# Edits of the game's maps

This page is part of the maps submod (`system/campaign-maps`): an edit of a game map is its data, its content
part applies it. The edit is made in Blender with the catalog submod's tool ([its docs](../../../campaign-tools/catalog/docs/catalog.md),
"Edit a game map").

An edit changes one of the game's own maps where the game has it (`KakarikoVillage_Child`): a placement moved, turned,
sized or made another actor, removed, or a new one added. Only the changes are the campaign's; the game's terrain,
collision, baked light and every other placement stay the game's, read from the player's game. One folder an edit:

    data/mapedits/<id>/mapedit.json     (schema: ../schemas/mapedit.schema.json)

```json
{
  "format": "flame.mapedit/1",
  "id": "kakariko-market",
  "map": "KakarikoVillage_Child",
  "static": [],
  "dynamic": [
    { "op": "remove", "hash": "0x1a2b3c4d5e6f7081" },
    { "op": "set", "hash": "0x0fedcba987654321", "path": "Translate", "value": [-40.7, 99.2, 71.7] },
    { "op": "add", "hash": "0x9f3c2a1b4d5e6f70", "x-name": "MarketPot",
      "value": { "Gyaml": "Obj_Pot_A_01", "Translate": [1, 3, -2], "Rotate": [0, 0, 0], "Scale": [1, 1, 1] } }
  ]
}
```

- `map`: the game map, as `Longshot.exe mod data --lists maps` names it (its age and variant in the name).
- `static`, `dynamic`: the changes to that map's `_Static` and `_Dynamic` placement files, each an op of Longshot's
  placement patch (Longshot's `docs/modding/files.md`, "Placements in a map"), a placement named by its 64-bit
  `Hash` (`"0x"` and hex digits):
  - `remove`: the placement taken out;
  - `set` with `path` `Translate`, `Rotate` (radians, X then Y then Z) or `Scale` (three numbers, the game's space: Y
    up, metres) or `Gyaml` (another actor): that of the placement changed;
  - `add`: a new placement, its `Gyaml` and its `Translate`, `Rotate` and `Scale`. Its `hash` is the campaign's own,
    never one of the map's (the tool makes it of the campaign's id, the edit's and the object's name).
- `x-` fields are notes (the tool keeps a new placement's object name in `x-name`), never read.

The maps submod's content part gives each layer's ops to `longshot/content`'s `patch` (needs `content.patch`), so it
applies, conflicts and is logged as a patch file of the mod would: an op the player's map does not take (a hash it has
not) is left out and named in the log. The log says each edit: `maps: kakariko-market changes the game's
KakarikoVillage_Child: 0 static, 3 dynamic`.

The edit is the game map's, everywhere the campaign is played: every visit to that map has it.

**A map of the campaign's own made of a game map.** With `"as": "<Id>"` (a capital, then letters and digits:
`OldKakariko`), the edit makes a map of the campaign's own of the game map's files (Longshot's `content.map` `from`:
its placements, collision, navmesh and baked light copied under its own name on the player's PC) and applies its
changes there; the game's map stays as it is. Its ops still name the game map's hashes (the tool's export is the same):
Longshot moves the copy's baked bodies with them, then gives the copy's placements hashes of their own, so a chest
opened in the copy is not opened in the game's map. An edit with `as` and no op is a plain copy. The log names it:
`maps: kakariko-old makes M<word>_OldKakariko, a copy of the game's KakarikoVillage_Child: 0 static, 3 dynamic`; that
name is what `world.travel` takes, its arrivals the game map's.

## Not yet

- **The baked collision of an edited actor, seen in the game.** The game bakes a static actor's body (a house's
  walls, a fence, a torch) into the map's compounds, so an edit that removes or moves one would leave its body where
  it was. Longshot (`feat/campaigns`, 2026-12-08: `docs/modding/files.md`, "Its collision follows") now moves the
  baked bodies with the edit, removed or moved, on the player's PC; walking through the old place and into the new
  one is still to be tried in a game run. An actor **added** gets no baked body: one that makes its own (a box, a
  pot, a chest) is solid, one the game only bakes (a wall piece) is not yet.
- **A map made with `as`** needs a Longshot whose `content.map` takes `from` (2026-12-09: its branch `feat/map-from`,
  not yet in `feat/campaigns`). On a Longshot without it the content stage stops and names the edit
  (`data/mapedits/<id>: "as": ... asks for a copy of the game's <map>, which this Longshot did not make`): leave `as`
  out until then. It is not yet tried in a game run either (which of the copied files the game needs). Exits and
  seams of the campaign's maps to it, and arrivals of its own, are not yet.
- A placement's parameters (`Dynamic`: a chest's drop, a door's flag) changed by the tool: write a `set` of its path
  by hand (`"path": "Dynamic/Drop__DropActor"`); the reader takes only the five paths above yet.
