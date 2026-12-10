// Whether a playthrough was taken to the campaign's beginning: a campaign flag (the flags submod's, kept with the
// playthrough), set by the start submod once Link is at the start's arrival, read by the systems that wait for it (the
// campaign's NPCs spawn in its maps only from then on: the NPCs submod, game/mods/campaign-npcs/src/present.ts). Shared code of the start submod.

import { flagsKept, getFlag } from "../flags/client.ts";

import { type Start, beginsAnything } from "./start.ts";

/** The campaign flag of the beginning: set once the playthrough is at the start's arrival. */
export const BEGUN = ":start.begun";

/** Whether the playthrough is past its beginning: taken to the start's arrival, its age and gifts given (or the start
 *  begins nothing of its own). A new game
 *  has no slot until it is first saved: the flag is the playthrough's all the same. False until the flags are read.
 *  With no flags mod in the game nothing keeps the beginning: what waits for it does not wait (true). */
export function begun(start: Start): boolean {
  if (!beginsAnything(start) || !flagsKept()) return true;
  return getFlag(BEGUN) !== 0;
}
