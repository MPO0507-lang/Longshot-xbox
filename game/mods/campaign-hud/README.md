# Mapmaking toolbox: HUD

`system/campaign-hud`, a Mapmaking toolbox mod (`game/mods/campaign-hud`): the one place the campaign's lines
are drawn over the game. They sit in the top-right corner, one under the other in the order they came, each on one
line in a dark box: a battle's wave and the foes left, a dive round's count and clock (Flame of Hope's two; any mod
may say its own).

It reads no data: it has no `anchor`, no content module and no file of a campaign's, so it works the same in any
campaign, and installed on its own (it then draws nothing until a mod says a line).

The other submods never mount on the HUD themselves. They say their line through this mod's export, `show(id, text)`,
with its shared client:

```ts
import { hudLine } from "@longshot/campaign-lib/hud/client";

hudLine("battle", "Wave 1 / 2   2 left"); // shown, or changed in place
hudLine("battle", null);                  // taken away
```

`hudLine` sends only a change, so calling it every frame is fine. A line said before the HUD has started is sent again
each frame until the HUD takes it. A mod that uses it names `system/campaign-hud` in its dependencies as an
optional one (`"? system/campaign-hud >= 0.1.0"`) and asks for `state.read` (the client waits on
`game.update`).

**Its code** is in `.src/`, with its comments: edit it there, then run `python3 -I tools/vendor.py` at the campaign's
root, which writes `src/` (what ships, what the game loads and the tests import) from it without the comments,
then formatted (`mod format`). Never edit `src/` by hand. A `src/` file named on this page is the same file in `.src/`.

## Works alone / with

The HUD reaches no other mod and reads no flag: alone it starts and draws nothing until a mod says a line.

| Who | What it adds | Without it |
|---|---|---|
| a mod that says a line (battles: a wave; minigames: a round's clock) | its line in the corner | nothing drawn |
| this mod, for those mods | the lines over the game | the mod runs the same and its lines are not shown: nothing is sent, and its log says once `hud is not here: its lines over the game is off`. (A HUD that is in the game and stopped by a fault: a line is tried for 10 s, then once a change) |

What `show` does with a line (`src/lines.ts`):

- **A line is the mod's that said it.** It is kept by the calling mod and that mod's own `id`, so two mods that both
  say `"clock"` each have a line, and neither changes or takes away the other's. An id need only be unique in its mod.
- **One line each.** A text's line breaks become spaces and it is cut at 80 characters; no text (`null`, `""`) takes
  the line away.
- **At most 8 lines at once.** One more is not shown (said once in the log); the lines there still change.
- **A mod that stops** (turned off, stopped by its faults) cannot take its lines away: they go at the next line any mod
  says or takes away. A mod should take its line away itself when what it shows ends (a battle won, a save loaded).

A mod calling the export itself, without the client:

```ts
import { load } from "longshot/mods";

const hud = await load<{ show(id: string, text: string | null): void }>("system/campaign-hud");
await hud?.show("clock", "40 s");
```

The player may move the lines to another corner or hide them: they are one HUD root, named "Campaign" in the Mods
tab's HUD layout (`mount`'s `title` in `src/main.tsx`: no campaign's name, since the mod is any campaign's and a mod
cannot read the played campaign's title). They are 64 px down from the corner, under the game's rupees, which the pause
menu keeps up.

Permission: `ui.hud`. Its tests (`test/hud.test.ts`) drive it from two other mods, `test/teller` (the shared client)
and `test/other` (the export itself, a line by the teller's id), as submods would. A system with no HUD in the game:
the flags mod's `test/siblings.test.ts`, with the same `test/teller`; this mod's `test/siblings.test.ts` is a system
with no flags mod (the flags' `test/user`).
