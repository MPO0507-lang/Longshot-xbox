// The mod's entry: the window and its companions (main.tsx, set up as it loads), and what other mods call, the
// manifest's exports (a library's entry is a .ts module: `mod types --lib` writes mod.d.ts from it).

import "./main.tsx";
import { guard } from "longshot/mods";
import { now } from "longshot/time";
import { brokenWhy, loaded, totalsNow } from "./shared.ts";

/** For other mods (an achievements mod): done and all of each kind of line (chests, Pieces of Heart, Gold Skulltulas,
 *  story steps...), in the whole game and area by area as the window lists them, and the story's current chapter (0 the
 *  first); null with no save loaded, an error when Progress's catalogue cannot be read. The game's values read last,
 *  at most 3 s old: a call reads the game again when they are older (about a millisecond, counted to the caller), else
 *  starts a read (one a second at most, whatever the calls), whose change of a count the event "changed" tells. Needs
 *  the caller's state.read (PermissionError without it). `heart` counts the bosses' Heart Containers with the Pieces
 *  of Heart. */
export function totals(): Promise<{ chapter: number; all: Record<string, { done: number; total: number }>;
  areas: Record<string, Record<string, { done: number; total: number }>> } | null> {
  return guardedTotals();
}

/** When a call last started a read (longshot/time's clock, ms): a mod that calls every frame does not make Progress
 *  read the game every frame */
let startedAt = -Infinity;
const START_EVERY_MS = 1000;

/** (the counts are the save's: the caller's state.read checked by the host) */
const guardedTotals = guard("state.read", async () => {
  const c = await loaded;
  // (not "no save": the caller's promise rejects with why, a ModCallError threw)
  if (!c)
    throw new Error(`system/progress: its catalogue cannot be read: ${brokenWhy()}`);
  const start = now() - startedAt >= START_EVERY_MS;
  if (start)
    startedAt = now();
  return totalsNow(c, start);
});
