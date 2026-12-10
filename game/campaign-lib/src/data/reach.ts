// A sibling's exports reached (siblings.ts has the rest: `there`, `wants`). Apart from it because it imports
// longshot/mods, which a content module may not: a mod's entry imports this, its content module only siblings.ts.

import { load } from "longshot/mods";

import { there } from "./siblings.ts";

/** Sibling `id`'s exports, for `feature`: null when it is not in this game (said once, as `there`), or is and does
 *  not run (stopped, failed: Longshot's `load` answers null, and a refused call is taken as null too). */
export async function reach<T>(id: string, feature: string): Promise<T | null> {
  if (!there(id, feature)) return null;
  try {
    return (await load(id)) as T | null;
  } catch {
    return null;
  }
}
