// With no flags mod in the game (it is optional: game/campaign-lib/docs/data.md, "Living without a sibling")
// nothing of the maps stays done: a chest opened, a switch pressed, a torch lit, a thing struck or gone each read unset
// again. Said once here; the places that would set a flag ask this, and say nothing more.

import * as log from "longshot/log";

import { flagsKept } from "../vendor/@longshot/campaign-lib@0.1.0/dist/flags/client.js";

let said = false;

/** Whether nothing is kept (no flags mod in this game), said once in the maps' log. */
export function nothingKept(): boolean {
  if (flagsKept()) return false;
  if (!said) {
    said = true;
    log.info(
      "maps: no flags mod keeps the maps' flags: a chest opened, a switch pressed, a torch lit, a thing struck or gone is not kept",
    );
  }
  return true;
}
