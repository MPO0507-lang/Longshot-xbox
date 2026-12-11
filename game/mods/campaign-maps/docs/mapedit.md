# Edits of the game's maps

This page is part of the maps submod (`system/campaign-maps`): an edit of a game map is its data, its content
part applies it. The edit is made in Blender with the catalog submod's tool ([its docs](../../../campaign-tools/catalog/docs/catalog.md),
"Edit a game map").

An edit changes one of the game's own maps where the game has it (`KakarikoVillage_Child`): a placement moved, turned,
sized or made another actor, a parameter of it changed (what a chest holds, the flag a door opens by), removed, or a
new one added. Only the changes are the campaign's; the game's terrain,
collision, baked light and every other placement stay the game's, read from the player's game. One folder an edit:

    data/mapedits/<id>/mapedit.json     (schema: ../schemas/mapedit.schema.json)

```json
{
  "format": "flame.mapedit/2",
  "id": "kakariko-market",
  "map": "KakarikoVillage_Child",
  "static": [],
  "dynamic": [
    { "op": "remove", "hash": "0x1a2b3c4d5e6f7081" },
    { "op": "set", "hash": "0x0fedcba987654321", "path": "Translate", "value": [-40.7, 99.2, 71.7] },
    { "op": "set", "hash": "0x1234567890abcdef", "path": "Dynamic/Drop__DropActor", "value": "Obj_Rupee_Blue" },
    { "op": "add", "hash": "0x9f3c2a1b4d5e6f70", "x-name": "MarketPot",
      "value": { "Gyaml": "Obj_Pot_A_01", "Translate": [1, 3, -2], "Rotate": [0, 0, 0], "Scale": [1, 1, 1],
                 "Dynamic": { "Drop__DropActor": "Obj_Rupee_Red" } } }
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
  - `set` with `path` `Dynamic/<key>`: one of the placement's **parameters** (its `Dynamic`, as the game writes it:
    `Drop__DropActor`, what a chest or a pot gives; a door's or a chest's flag) set to `value`, a text, a number or
    `true`/`false`. A number keeps the type the game's value has; `"type"` (`bool`, `int`, `uint`, `float`, `int64`,
    `uint64`, `double`, `string`) names another. A parameter the placement does not have is not added: the op is left
    out and named in the log, as an unknown hash is;
  - `add`: a new placement, its `Gyaml` and its `Translate`, `Rotate` and `Scale`, and its parameters in `Dynamic` (a
    key to a value; left out, the actor's defaults). In an added placement's `Dynamic` a whole number is written as an
    int, another as a float. Its `hash` is the campaign's own, never one of the map's (the tool makes it of the
    campaign's id, the edit's and the object's name).
- `x-` fields are notes (the tool keeps a new placement's object name in `x-name`), never read.

The maps submod's content part gives each layer's ops to `longshot/content`'s `patch` (needs `content.patch`), so it
applies, conflicts and is logged as a patch file of the mod would: an op the player's map does not take (a hash it has
not) is left out and named in the log. The log says each edit: `maps: kakariko-market changes the game's
KakarikoVillage_Child: 0 static, 3 dynamic`.

The edit is the game map's, everywhere the campaign is played: every visit to that map has it. **Only what the file
states changes**: an edit that names a map and lists no op declares nothing (no patch, the map stays the game's), and a
placement or a parameter no op names stays the game's. Version 1 (`mapedit/1`, no parameters) reads as it did; a file
that sets a parameter says `mapedit/2`, so a maps submod too old to read it refuses it by its version.

**A game chest's contents, in place.** Find the chest's `Hash` and layer (`Longshot.exe mod catalog --maps
<GameMap>` writes `game/maps/<map>.json` on your PC, each placement with its actor, `hash`, layer and place; in
Blender the catalog's "Edit a game map" names each empty `<actor>#<hash>`) and set its drop in that layer:

```json
{ "format": "mapedit/2", "id": "forest-chest", "map": "<GameMap>_Child",
  "dynamic": [ { "op": "set", "hash": "<its hash>", "path": "Dynamic/Drop__DropActor", "value": "Obj_Rupee_Red" } ] }
```

That changes that one chest, in that map, to another of the game's actors.

**A placement there by a flag (`presence`).** A list of the game map's placements, each there only while a flag is
set (or, with `"not": true`, while it is clear): a chest only once a room is cleared, a gate gone once a quest opens
it, a character's prop there for one chapter.

```json
{ "format": "mapedit/2", "id": "grove-gate", "map": "<GameMap>_Child",
  "presence": [
    { "hash": "<a chest's hash>", "flag": ":GroveCleared" },
    { "hash": "<a gate's hash>", "flag": ":GroveGateOpen", "not": true }
  ] }
```

- `hash`: the placement, as in the ops (either layer: the placement is found by its id). `flag`: `":Name"` a flag of
  the campaign's (the flags mod keeps it), else one of the game's by its name. `not`: there while the flag is clear.
- One flag a placement; not on a placement the same edit removes; not with `as` (a copy's placements have ids of their
  own): each refused at the start, by name.
- **Kept at run time**, as Longshot cannot give one of the game's placements a flag's Presence yet (a placements
  patch sets only what a placement has; the toolbox's Phase C item LA-6). As the map loads, its loading screen held
  (until the playthrough's flags are read, so nothing goes on an unread flag), the placement's actor (its file at its
  place, from `read.placements`) is taken away while its flag says it is not there (`actors.despawn`: nothing of the
  save written). In play, one whose flag comes to say "not there" (a gate opened while Link watches) is taken away
  then; one whose flag comes to say "there" is there from the next load of its map, as the game reads its own
  Presence as a map loads (said once in the log). The log: `maps: <id> <hash> not there in <map> (by its flag):
  <actor> <id> taken away`.
- A placement the map does not have, or whose actor is not found at its place (within 1 m), stays the game's, said
  once. An actor whose body the game baked into the map (a wall piece) keeps that body when it is taken away: use it
  for actors that make their own (a chest, a pot, a character, a door that moves).
- The maps submod needs `content.read`, `actors.remove` and `state.write` for it (its manifest has them). The format
  stays `mapedit/2` (an optional field, 2026-12-11).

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
- A placement's parameters (`Dynamic`) written by the catalog's Blender tool: write a `set` of its path by hand (above);
  the tool writes the placement's place, turn, size and actor only.
- **Music or ambient of a game map.** A campaign map's `music` plays while Link is in it, but a game map's own music
  cannot be held down by a mod in this Longshot (`audio.setGroupVolume` and `audio.duck` are Preview, `has()` false:
  Longshot's `docs/modding/audio.md`, "The game's own sounds"), so a music of ours would play over the game's. A game
  stream can be replaced everywhere it plays (`longshot/content`'s `sound`, `docs/modding/content.md`, "Sounds"), which
  is not one map's. Waits for Longshot.
- **Presence** of a game placement as the game's own (a `Presence` the game reads as the map loads, with no frame of the
  actor there first): `presence` above keeps it at run time until Longshot's placements patch can add one (LA-6).
  The campaign maps' gimmicks (`on`, `struck`, `gone`, `lit`, `eye`) on a game placement: campaign maps only.
