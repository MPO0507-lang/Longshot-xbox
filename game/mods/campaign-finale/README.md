# Mapmaking toolbox: Finale

`system/campaign-finale`: a campaign's ending, an inline submod anchored at the campaign's `data/` (it reads
`data/finale/<id>/finale.json`, format `flame.finale/3`: [docs/finale.md](docs/finale.md)) of whichever campaign is
played. A campaign with no finale has no credits (`finale: none`); with no campaign the mod reads nothing and says so
once. It holds nothing of one campaign: the flag the credits wait for, their pages and their colours are the file's.

| | |
|---|---|
| entry (`src/main.tsx`, `src/credits.tsx`) | once the finale's flag is set (`when`: a campaign flag or one of the game's own; Flame of Hope's is `:AltarKindled`, its kindling scene's seen flag) and the credits' `seen` flag is not, after `credits.after` seconds the credits roll: page by page (`credits.page` seconds each) in a box in the middle of the screen (the file's `credits.style` colours), in the menu's language (`longshot/i18n`), the game's HUD hidden (`ui.hideGameHud`) and the controller held (`pad.intercept`); at their end both are given back and `seen` set: they roll once. The menu's title or a load in the middle stops them unseen. Its debug page, "Finale" (Roll the credits), shows them at once, in play: a look at the pages, which leaves `seen` alone before `when` is set |
| shared code (`game/campaign-lib/src/finale/finale.ts`, in the campaign's package, vendored) | the finale reader (version 2; a version 1 file is migrated as it is read) |

Permissions: `ui.hud` (the credits' box), `camera.write` (the game's HUD hidden: `ui.hideGameHud`), `input.write` (Link held still), `state.read` (the
frame, the play's mode) and `storage` (the flags submod's client hears a playthrough load). Why each: REVISIT.md.

**Its code** is in `.src/`, with its comments: edit it there, then run `python3 -I tools/vendor.py` at the campaign's
root, which writes `src/` (what ships, what the game loads and the tests import) from it without the comments,
then formatted (`mod format`). Never edit `src/` by hand. A `src/` file named on this page is the same file in `.src/`.

## Works alone / with

Its one sibling is optional (`"? <flags id> >= 0.1.0"` in `mod.toml`): the mod starts without it.

| Sibling | What it adds | Without it |
|---|---|---|
| none (truly alone) | The credits read and checked, rolled from the debug page | - |
| **flags** | `when` read and `credits.seen` kept, through the shared client: the credits roll by themselves at the campaign's ending, once | No campaign flag is ever set: the credits roll from the debug page only, and nothing is kept. Said once: `finale: no flags mod keeps <when>: the credits roll from the debug page only` |

It reaches no other mod. What sets `when` is not this mod's: in Flame of Hope the **scenes** mod (the kindling
scene's `seen`), started by a talk of the **dialogs** mod; any system that sets a campaign flag will do. A flags mod
that is in the game and stopped (a fault): the credits wait.

`Longshot.exe mod test game/mods/campaign-finale` runs its tests: with Flame of Hope beside it (`test/finale.test.ts`,
`test/campaign.ts`: skipped when the mod's folder is out of the campaign), and on its own with a small campaign of the
tests' (`test/fixture.test.ts`, `test/credits.test.ts` with the flags mod stood in; `test/siblings.test.ts`: no flags
mod; `test/alone.test.ts`: no campaign).
