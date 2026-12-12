// Raised Pots' entry: reads the pots of the player's own Kokiri Forest (content.read) and keeps each one's map file,
// placement id and position for the content module's next run (content.remember). The mod ships none of them: they are
// read from the game on the player's PC, and the patch made of them at the next start is made there too.

import { read, remember } from "longshot/content";
import log from "longshot/log";

import { KEY, type Pot } from "./pots.ts";

/** The map read, as `state().map` names it. */
const MAP = "KokiriForest_Child";

void read.placements(MAP).then((placed) => {
  // (read serves the map after the mods' changes, this one's among them: from the next start a pot reads raised. A pot
  // kept before keeps the position it was first read at, so the value stays the same and nothing runs again)
  // (by file and id: the patch names a placement by both, and two map files may each have a pot of one id)
  const before = new Map(((remember.get(KEY) ?? []) as readonly Pot[]).map((p) => [`${p.file} ${p.id}`, p]));
  // (every kind of pot: Obj_Pot_A_01 and the others)
  const pots: Pot[] = (placed ?? [])
    .filter((p) => p.actor.startsWith("Obj_Pot"))
    .map((p) => before.get(`${p.file} ${p.id}`) ?? { file: p.file, id: p.id, position: p.position });
  // (set again unchanged, nothing runs again at the next start: the content module's result is kept by the value)
  remember.set(KEY, pots);
  log.info(`${pots.length} pots kept: raised from the next start`);
});
