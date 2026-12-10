# Encounter (`flame.encounter/1`)

A battle in waves: it starts when Link walks into its arena once the flags it waits for are set (or from the debug
page), each wave spawned when the one before is down, and it is won when the last one is: what it sets and gives.

The example is Flame of Hope's (its names, its flags), here in a map of the game's; a campaign of your own writes its
encounters in `data/encounters/<id>/encounter.json`.

```json
{
  "format": "flame.encounter/1",
  "id": "forge-guardian",
  "name": "The Forge's Guardian",
  "arena": { "map": "KakarikoVillage", "at": [-20, 0, 32], "radius": 6 },
  "requires": [":FlameBladeForged"],
  "waves": [
    { "foes": [{ "enemy": "Enemy_Octorok", "at": [-5, 0, 6] }, { "enemy": "grave-stalfos", "at": [5, 0, 6] }] },
    { "foes": [{ "enemy": "cinder-golem", "at": [0, 0, 9], "yaw": 180 }] }
  ],
  "sets": [":GuardianDown"],
  "gives": [{ "rupees": 100 }]
}
```

| Field | Type | | What |
|---|---|---|---|
| `id` | id, at most 40 | required | Its id, unique among the encounters (two of one id are refused): its wins are counted in the flag `:won.<id>` |
| `name` | text | required | Its name |
| `arena` | `{ map, at, radius }` | required | Where it starts: Link within `radius` metres (1 to 100, 8) of `at` in `map`; the foes' places are from `at`. `map` is a map of the campaign's by its id (lower case: `cinder-hall`) or one of the game's by its name (`KakarikoVillage`). In a campaign map, `at` is in the map's own metres (its scene's, as its Blender file has them): the mod places it where the maps mod laid the map, also when the map is joined to others (moved and turned in their one game map: the foes' places and facings are turned with it). In a game map, `at` is the game's own |
| `requires` | list of flags | none | What it waits for |
| `waves` | 1 to 8 | required | Each a list of 1 to 16 `foes`: `enemy` (the game's `Enemy_...` or a campaign enemy's id), `at` (from the arena's point), `yaw` |
| `sets` | the campaign's flags | none | Set when it is won |
| `gives` | 1 to 8 | none | `item` (`count`) and/or `rupees`, when it is won; an `item` is a tier of the campaign's items by its id, or an item of the game's by its name |
| `repeat` | true or false | false | Fought again each time Link walks back into its arena (a trial: the Cinder Hall's bone trial), its `gives` each win; false: once won, never again. After any end (won, or Link fallen) no encounter starts in that arena until he has walked out of it |

What the system does (the battles submod, `game/mods/campaign-battles/src/runtime.ts`, tested in the fake game): a foe is down when the game says it died
or takes it away; a fall (Link's life 0) or a map change loses the battle, and what is left of the foes is taken
away; one lost by a fall starts again only once Link has walked out of its arena and back in (never while he lies
there), or once the map is loaded again (he comes back, or the game puts him back after a fall or a load: it starts
where he arrives if that is inside the arena, as in a game just started). Its wins are kept with the playthrough
(`:won.<id>`); one won does not start again from its arena. Nothing starts until the playthrough's flags are read (the
first frames, and after a load until the flags mod tells them): an encounter is never started over another
playthrough's flags. Each foe is the battle's from the moment the game makes it; one the game takes away with its life
left is made again where it was. The debug page's Start works only while Link is in the arena's map. The HUD shows
the wave and the foes left (`Wave 1 / 2   2 left`).

Beside it, each optional: the flags mod (`requires`, the wins: without it a win is not kept and an encounter is
fought again), the maps mod for an arena in a map of the campaign's, the items mod for a prize that is an item of the
campaign's, the HUD mod for its line. An encounter that names a map of the campaign's, or a tier for a prize, in a
game without that mod is refused by name as the game starts (the mod's README, "Works alone / with").

**Not yet:** a battle does not shut the arena (the game's room bars are its placements'), nor play music of its own.
The HUD's line is in English, written in the mod's code (`src/ui.tsx`), not in the campaign's data. The arena's `map`
is not checked against the campaign's maps when the data is read (the battles' reader does not read them): an arena in
a map that does not exist never starts. A prize's `item` written as an id of the campaign's (lower case) is checked to
be a tier of its items; any other name is taken as an item of the game's, unchecked.

## Modelled from the game

`test/model/encounter/stalfos-room.json`: a dungeon room's two Stalfos, one after the other, a heart to show for it.

## Versions

- **1** (2026-11-30): the first.
