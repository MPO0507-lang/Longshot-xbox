# Mapmaking toolbox: Finale

`system/campaign-finale`: the campaign's ending, an inline submod anchored at the campaign's `data/` (it reads
`data/finale/<id>/finale.json`, format `flame.finale/1`: game/mods/campaign-finale/docs/finale.md) of whichever campaign is played.
A campaign with no finale has no credits (`finale: none`); with no campaign the mod reads nothing and says so once.
The names below (the Flame Altar, Emberfall, `AltarKindled`) are Flame of Hope's, as examples: [finale.md](docs/finale.md)
says what a campaign of your own puts in their place.

| | |
|---|---|
| entry (`src/main.tsx`, `src/credits.tsx`) | once the Flame Altar is kindled (the finale's `altar.kindled` flag, the scene `altar-kindled`'s seen flag) and the credits' `seen` flag is not set, after `credits.after` seconds the credits roll: page by page (`credits.page` seconds each) in a dark box in the middle of the screen, in the menu's language (`longshot/i18n`), the game's HUD hidden (`ui.hideGameHud`) and the controller held (`pad.intercept`); at their end both are given back and `seen` set: they roll once. The menu's title or a load in the middle stops them unseen. Its debug page (Roll the credits) shows them at once, in play: a look at the pages, which leaves `seen` alone before the altar is kindled |
| shared code (`game/campaign-lib/src/finale/finale.ts`, in the campaign's package, vendored) | the finale reader: the campaign's tests, and a title screen, read the altar's look and its lore with it |

The altar itself is not this submod's: it stands in Emberfall (`data/maps/emberfall/make.py`, `altar(12, -11)`), the
game's cold torch swapped for its burning one by the `AltarLit` flag (the placements' `presence`); Link talks to it
through an unseen NPC (`data/npcs/the-altar`, its dialog); its kindling is a scene (`data/scenes/altar-kindled`).

Permissions: `ui.hud` (the credits' box), `camera.write` (the game's HUD hidden: `ui.hideGameHud`), `input.write` (Link held still), `state.read` (the
frame, the play's mode) and `storage` (the flags submod's client hears a playthrough load). Why each: REVISIT.md.

## The other mods it reaches

- **flags** (required): `altar.kindled` is read and `credits.seen` kept there, through the shared client. Without the
  flags mod the credits never roll by themselves (the debug page still shows them, and keeps nothing).
- No other mod. What sets `altar.kindled` is not this mod's: in Flame of Hope the **scenes** mod (the kindling
  scene's `seen`), started by a talk of the **dialogs** mod; any system that sets a campaign flag will do. `altar.at`,
  `altar.look`, `map` and `lore` are for the map's own tools and a title screen: this mod's code reads none of them.

`Longshot.exe mod test game/mods/campaign-finale` runs its tests: with Flame of Hope beside it (`test/finale.test.ts`,
`test/campaign.ts`: skipped when the mod's folder is out of the campaign), and on its own with a small campaign of the
tests' (`test/fixture.test.ts`, `test/credits.test.ts` with the flags mod stood in; `test/alone.test.ts`: no campaign).
