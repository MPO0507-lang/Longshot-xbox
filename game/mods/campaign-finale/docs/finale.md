# Finale (`flame.finale/1`)

The campaign's ending: one at most (`data/finale/<id>/finale.json`). It names the Flame Altar (the map it stands in,
its brazier's place, its flags, the game's objects it is made of), tells its story (`lore`, for a title screen), and
holds the credits that roll once the altar is kindled: who made the campaign, page by page. Flame of Hope's is
`data/finale/flame-altar`, the example below: its map, its flags and the game objects it names are that campaign's.

```json
{
  "format": "flame.finale/1",
  "id": "flame-altar",
  "map": "emberfall",
  "altar": {
    "at": [12, 0.5, 11],
    "lit": "AltarLit",
    "kindled": "AltarKindled",
    "look": { "cold": "Obj_CandleStick_A_02", "lit": "Obj_CandleStick_A_01", "grass": "Obj_Plant_Grass_A_01", "stone": "CmnTex_Rock_Goron_Block_T_Alb" }
  },
  "lore": { "title": { "en": "The Last Fire", "fr": "Le Dernier Feu" }, "text": { "en": "Long ago a flame burned...", "fr": "..." } },
  "credits": {
    "after": 1.5,
    "page": 5,
    "seen": "CreditsSeen",
    "pages": [{ "title": { "en": "Made by", "fr": "Créée par" }, "lines": ["MagicBean"] }]
  }
}
```

## Fields

| Field | Type | | What |
|---|---|---|---|
| `format` | `"flame.finale/1"` | required | The structure and its version |
| `id` | id, at most 32 | required | Its id |
| `map` | a campaign map's id | required | The map the altar stands in |
| `altar.at` | `[x, y, z]` | required | Its brazier, in the map's own metres (as an NPC's `go`: y up, Blender's (x, y) is (x, -z)) |
| `altar.lit` | a campaign flag's id | required | Set once its flame burns: what the map's placements' `presence` follows (the cold brazier `!AltarLit`, the burning one `AltarLit`). The kindling scene's shot sets it (`sets`) |
| `altar.kindled` | a campaign flag's id | required | Set once the kindling is over (the scene's `seen`): the quest's last step waits for it, the credits roll after it. Not `lit` |
| `altar.look` | `{ cold, lit, grass, stone }`, the game's names | required | What it is made of, the game's own by name: its brazier cold and lit (actors), the grass round it (an actor), its stone (a texture). The map's make.py lays them; a title screen draws the altar with them |
| `lore` | `{ title, text }`, each a text (or `{ en, fr, … }`, at most 200 characters, `\n` a line break) | required | The altar's story, as a title screen tells it |
| `credits.after` | seconds, 0 to 30 | 1 | How long after `kindled` the credits start |
| `credits.page` | seconds, 1 to 20 | 5 | Each page's |
| `credits.seen` | a campaign flag's id | required | Set once they have rolled to their end: they roll once. Not one of the altar's |
| `credits.pages` | 1 to 20 `{ title, lines }` | required | Each page: its heading and 1 to 12 lines under it (texts, or `{ en, fr, … }`): names as the campaign's README and mod.toml give them, never an address |

## In a campaign of your own

- **One folder, `data/finale/<id>/finale.json`**, its `id` any id of yours. A second finale is refused.
- **What rolls the credits is one flag**, `altar.kindled`: any campaign flag your story sets at its end (a scene's
  `seen`, a talk's `does.set`, a quest step's `sets`). `credits.seen` is a flag of this structure's own: name it, and
  nothing else sets it. Both are ids without the `:` (letters, digits and `_`).
- **The "altar" is the place your story ends at**: `map`, `altar.at`, `altar.lit` and `altar.look` are required by the
  format and read by the map's own tools and a later title screen, not by the mod's code. Give the map and place of
  your ending, a flag for `lit` (another one than `kindled`) and four names of the game's (any actors and a texture of
  your own game's: they are not checked against the game here).
- **The pages**: a heading and 1 to 12 lines each, not wrapped: keep a line short enough for the screen (about 60
  characters). Each text is one string, or one per language with its English (`{ "en": ..., "fr": ... }`), shown in
  the menu's language. No address (an e-mail, a link) in the credits.
- **It needs the flags mod** beside it; the credits roll in any map, `credits.after` seconds after the flag is set,
  in play only.
- **To see your pages without playing to the end**: the mod's debug page (the menu's Mods tab, the finale mod, Open
  debug page), **Roll the credits**, in play. Before the altar is kindled it only shows them.
- A mistake in the file is said as the game starts and by the mod's tests (`mod test`), naming the field; `mod check`
  does not read a campaign's data.

## What the systems do with it

| Part | Status |
|---|---|
| Read and checked at the start (its flags each its own, the game's names) | Done: `game/campaign-lib/src/finale/finale.ts` (the finale submod's shared code); tested (game/mods/campaign-finale/test) |
| The credits: once `kindled` is set and `seen` is not, after `after`, page by page in a dark box in the middle of the screen (`ui.hud`, its heading above its lines, in the menu's language), the game's HUD hidden (`ui.hideGameHud`) and the controller held (`pad.intercept`); at their end all given back and `seen` set. Stopped unseen by a load or the title | Done: `game/mods/campaign-finale/src/credits.tsx`; tested (game/mods/campaign-finale/test) |
| The altar in its map: the brazier cold or burning by `lit`, the grass round it | The map's own: `data/maps/emberfall/make.py` (`altar(12, -11)`); the names there are `look`'s |
| The altar's talk, its kindling | An unseen NPC's dialog (`data/npcs/the-altar`, game/mods/campaign-npcs/docs/npc.md's `unseen`) sets the scene's `starts`; the scene (`data/scenes/altar-kindled`, game/mods/campaign-scenes/docs/scene.md's `link` and `sets`) |

## Modelled from the game

| Model | What it says |
|---|---|
| `test/model/finale/dodongo-torches.json` (at the campaign's root) | A cave's two cold torches lit by a fire carried to them, a door opening once they burn, then a page of thanks: the same parts, in a made-up map |

**Not yet:** a title screen reading `lore` and `look` (the altar drawn lit behind the title); the credits' own music;
ember motes drawn round the lit brazier (the game's burning torch has its own flame).

## Versions

- **1** (2026-12-05): the first.
