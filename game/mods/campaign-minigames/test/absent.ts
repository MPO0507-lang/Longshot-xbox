// A sibling (another system mod) that is not in the game, in a test: the mod is tested without it. The same file in
// each mod's test/ (a mod's tests import nothing outside its folder).
//
// As an inline submod of a campaign, a sibling is in the test's game only when the test adds it (game.addMod): not
// added, it is absent. As one of Longshot's system mods (the mod's id is `system/...`), the fake game starts every
// system mod the tested one names: there the build is told it has no such mod (game.systemMod(name, { absent: true })).
// Call it before the game's first frame.

import * as longshot from "longshot";
import type { FakeGame } from "longshot/testing";

/** The siblings named (`"flags"`, `"items"`) are not in this test's game. On a Longshot from before `hasMod` a mod
 *  cannot tell (every sibling is taken as there): the test is skipped, saying so. */
export function absent(game: FakeGame, ...names: string[]): void {
  if (typeof (longshot as { hasMod?: unknown }).hasMod !== "function")
    game.skip("this Longshot has no hasMod: a mod cannot tell a sibling is absent");
  if (!game.manifest.id.startsWith("system/")) return;
  for (const name of names) game.systemMod(`campaign-${name}`, { absent: true });
}

/** A sibling beside the tested mod, from its folder next to this mod's (`"flags"`: ../flags), with what its manifest
 *  asks; as a system mod the game starts it by itself. Skipped where the mod's folder is alone. */
export function beside(game: FakeGame, name: string): void {
  if (game.manifest.id.startsWith("system/")) return;
  try {
    game.addMod(`../${name}`);
  } catch (e) {
    if (/No such file|no mod\.toml/.test(String(e))) game.skip(`needs the ${name} mod beside it`);
    throw e;
  }
}

/** The lines the tested mod said of its absent siblings ("flags is not here: ... is off"). */
export const notHere = (game: FakeGame): string[] =>
  game.logs.map((l) => l.text).filter((t) => / is not here: /.test(t));
