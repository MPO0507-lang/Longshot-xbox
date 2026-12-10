// A mod's way to its siblings (the other system mods): each is optional, so a mod asks here before it reaches one, and
// only here. A sibling that is not in the game switches off the features that reach it, said once in the mod's log,
// and nothing else: the rest of the mod runs as it does with it. Data that ASKS for a missing sibling's feature is
// refused by name (`wants`), never read with the field dropped.
//
//   there(MODS.hud, "the wave's line")           is it in this game? said once when not: "hud is not here: the wave's line is off"
//   await reach<Hud>(MODS.hud, "the wave's line") its exports (longshot/mods `load`), null when it is not there or not running
//                                                (in ./reach.ts: a content module may not import longshot/mods, and
//                                                this file is a content module's too)
//   wants(at, MODS.shops, "a keeper's sale")     a data file asks for it: a DataError naming the file, the field and the mod to add
//
// A mod names each sibling it reaches as an optional dependency (`"? <id> >= <version>"`), which also loads it after
// the sibling when the sibling is there. Over Longshot's `hasMod` (it answers before the sibling runs, at the content
// stage too). A Longshot from before `hasMod` cannot say: every sibling is taken as there, as when each was
// required.

import * as longshot from "longshot";
import * as log from "longshot/log";

import { MODS } from "./mods.ts";
import type { At } from "./read.ts";

/** A sibling's short name, as the log and a refusal say it (`shops` of `<owner>/<campaign>.shops`); a mod that is
 *  none of the systems: its id. */
export function nameOf(id: string): string {
  return (Object.keys(MODS) as (keyof typeof MODS)[]).find((k) => MODS[k] === id) ?? id;
}

/** Siblings a test takes as there without asking the game (`assumeSiblings`). */
let assumed: ReadonlySet<string> | "all" | null = null;

/** For a test that reads data with no game started (a reader's own test: Longshot's `hasMod` answers for a started
 *  game): these siblings are taken as there, `"all"` every one; `null` asks the game again. Never called by a mod. */
export function assumeSiblings(ids: readonly string[] | "all" | null): void {
  assumed = ids === null || ids === "all" ? ids : new Set(ids);
}

/** Whether a mod is in this game (it loads in this run), asked without a word in the log. */
export function inGame(id: string): boolean {
  if (assumed === "all" || assumed?.has(id)) return true;
  const hasMod = (longshot as { hasMod?: (id: string) => boolean }).hasMod;
  if (typeof hasMod !== "function") return true;
  try {
    return hasMod(id);
  } catch (e) {
    // (asked where it cannot be: a worker. As a Longshot that cannot say)
    if ((e as { name?: string }).name === "ContextError") return true;
    throw e;
  }
}

/** What was said: once a sibling and feature. */
const said = new Set<string>();

/** Whether sibling `id` is in this game, asked before `feature` reaches it. When it is not, said once in the log
 *  ("shops is not here: laying a shelf is off") and false: the caller leaves the feature out. */
export function there(id: string, feature: string): boolean {
  if (inGame(id)) return true;
  off(id, feature);
  return false;
}

/** The line said once: "<sibling> is not here: <feature> is off" (`feature` reads before "is off": "the wave's line",
 *  "keeping what was bought"). */
function off(id: string, feature: string): void {
  const key = `${id}\n${feature}`;
  if (said.has(key)) return;
  said.add(key);
  log.info(`${nameOf(id)} is not here: ${feature} is off`);
}

/** A data file asks, at `at`, for something of sibling `id` (`what`: "a keeper's sale", "the tier \"ember-blade-1\""):
 *  with the sibling in the game nothing happens; without it the file is refused, naming the field and the mod to add
 *  ("data/npcs/smith/npc.json at sells: asks for a keeper's sale: the shops mod (<id>) is not in this game"). */
export function wants(at: At, id: string, what: string): void {
  if (inGame(id)) return;
  at.fail(missing(id, what));
}

/** `wants`' message, for a reader that fails its own way. */
export const missing = (id: string, what: string): string => `asks for ${what}: the ${nameOf(id)} mod (${id}) is not in this game`;
