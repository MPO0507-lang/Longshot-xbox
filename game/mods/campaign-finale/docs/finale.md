# Finale (`flame.finale/3`)

The campaign's ending: one at most (`data/finale/<id>/finale.json`). It names the flag its credits wait for (`when`:
any flag the campaign's story sets at its end, or one of the game's own story flags) and holds the credits that roll
once it is set: who made the campaign, page by page. The example is Flame of Hope's (`data/finale/flame-altar`): its
flag `:AltarKindled` is set at the end of the scene that kindles its altar; a campaign of your own names any flag of
its own, or the game's flag of a point of the game's story (its credits then roll when the player reaches it).

```json
{
  "format": "flame.finale/3",
  "id": "flame-altar",
  "when": ":AltarKindled",
  "credits": {
    "after": 1.5,
    "page": 5,
    "seen": ":CreditsSeen",
    "style": { "title": "#ffb347", "line": "#ffffff", "box": "#000000c8" },
    "pages": [{ "title": { "en": "Made by", "fr": "Créée par" }, "lines": ["MagicBean"] }]
  }
}
```

## Fields

| Field | Type | | What |
|---|---|---|---|
| `format` | `"finale/3"`, or with a prefix (`"flame.finale/3"`) | required | The structure and its version |
| `id` | id, at most 32 | required | Its id |
| `when` | a flag | required | The flag the credits wait for: once it is set (any value but 0) and `credits.seen` is not, they roll. The campaign's own (`:AltarKindled`: whatever sets a campaign flag will do, a scene's `seen`, a talk's `does.set`, a quest step's `sets`), or one of the game's by its name, without the `:` (a point of the game's story, as Longshot's flag list names it): only read, nothing of the game's is written |
| `credits.after` | seconds, 0 to 30 | 1 | How long after `when` is set the credits start |
| `credits.page` | seconds, 1 to 20 | 5 | Each page's |
| `credits.seen` | a campaign flag (`:id`) | required | Set once they have rolled to their end: they roll once. Not `when`. The campaign's own: the finale writes no flag of the game's |
| `credits.pages` | 1 to 20 `{ title, lines }` | required | Each page: its heading and 1 to 12 lines under it (texts, or `{ en, fr, … }`): names as the campaign's README and mod.toml give them, never an address |
| `credits.style` | `{ title, line, box }`, each optional | the colours beside | The credits' colours, `#rrggbb` or `#rrggbbaa`: a page's heading (`#ffb347`), its lines (`#ffffff`), the box behind them (`#000000c8`) |

## In a campaign of your own

- **One folder, `data/finale/<id>/finale.json`**, its `id` any id of yours. A second finale is refused.
- **What rolls the credits is one flag**, `when`: any campaign flag your story sets at its end (`:` and an id), or
  one of the game's own by its name (no `:`): the credits then roll when the game's story reaches that point in your
  campaign's playthrough. A game flag is only read; nothing of the game's story changes. `credits.seen` is a flag of
  this structure's own (`:` and an id: letters, digits and `_`): name it, and nothing else sets it.
- **Where and how your story ends is not this structure's**: the place, the objects, the talk and the scene of your
  ending are your map's, your NPCs' and your scenes' data. (Version 1 required one campaign's altar here; see
  Versions.)
- **The pages**: a heading and 1 to 12 lines each, not wrapped: keep a line short enough for the screen (about 60
  characters). Each text is one string, or one per language with its English (`{ "en": ..., "fr": ... }`), shown in
  the menu's language. No address (an e-mail, a link) in the credits.
- **The flags mod is optional**: with it the credits roll in any map, `credits.after` seconds after the flag is set,
  in play only, once. Without it nothing keeps them seen: the credits roll from the debug page only (a game flag's
  `when` too, or they would roll again at every frame it is set), and nothing is kept (the mod's log says so once).
- **To see your pages without playing to the end**: the mod's debug page (the menu's Mods tab, the finale mod, Open
  debug page), **Roll the credits**, in play. Before `when` is set it only shows them.
- A mistake in the file is said as the game starts and by the mod's tests (`mod test`), naming the field; `mod check`
  does not read a campaign's data.

## What the systems do with it

| Part | Status |
|---|---|
| Read and checked at the start (its two flags not the same one, its colours) | Done: `game/campaign-lib/src/finale/finale.ts` (the finale submod's shared code); tested (game/mods/campaign-finale/test) |
| The credits: once `when` is set and `seen` is not, after `after`, page by page in a dark box in the middle of the screen (`ui.hud`, its heading above its lines, in the menu's language), the game's HUD hidden (`ui.hideGameHud`) and the controller held (`pad.intercept`); at their end all given back and `seen` set. Stopped unseen by a load or the title | Done: `game/mods/campaign-finale/src/credits.tsx`; tested (game/mods/campaign-finale/test) |

In Flame of Hope the ending is its Flame Altar, none of it this structure's: the altar stands in its map
(`data/maps/emberfall`, its make.py; the map.json's `x-altar` note names the game's objects it is made of), Link
talks to it through an unseen NPC (`data/npcs/the-altar`, whose `x-lore` note keeps the altar's story for a title
screen), and its kindling is a scene (`data/scenes/altar-kindled`) whose `seen` flag is the finale's `when`.

## Modelled from the game

| Model | What it says |
|---|---|
| `test/model/finale/dodongo-torches.json` (at the campaign's root) | A cave's cold torches lit by a fire carried to them open a door: the flag of the door open is the ending's, then a page of thanks |

**Not yet:** the credits' own music; the game's own ending (its credits played, skipped or its texts changed).

## Versions

- **3** (2026-12-10): `when` may be one of the game's own flags; flags are written as every structure writes them,
  the campaign's with their `:` (`":AltarKindled"`), the game's by their names. A version 2 file reads as it was,
  migrated: its two ids are the campaign's flags of those ids (`"AltarKindled"` is `":AltarKindled"`).
- **2** (2026-12-10): the credits roll on any campaign flag (`when`); their colours are the file's (`credits.style`).
  The altar left the format (`map`, `altar.at`, `altar.lit`, `altar.kindled`, `altar.look`, `lore`): it was one
  campaign's, and no code read it but the flag.
- **1** (2026-12-05): the first. A version 1 file reads still, migrated as it is read: its `altar.kindled` is `when`,
  the rest of `altar`, `map` and `lore` are left out (keep them, if you use them, as notes in your map's and NPC's
  data, as Flame of Hope does).
