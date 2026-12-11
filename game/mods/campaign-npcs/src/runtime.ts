// The NPCs' runtime for the copies the game keeps by their schedule (in a map of the game's, and in a campaign map
// where the NPC's day is plain: catalog.ts `scheduledIn`): an NPC is in one map at a time. Its copy in the map Link is
// in is taken away while its day puts it in another map (when the map loads, and when the hour moves it on). (The
// copies this mod spawns by the hour in the campaign's own maps: present.ts.)

import { despawn, list } from "longshot/actors";
import { mapLoaded, state as gameState, update } from "longshot/game";
import * as log from "longshot/log";

import { campaignMap, inMap } from "../vendor/@longshot/campaign-lib@0.1.0/dist/maps/names.js";
import { copies, scheduledIn } from "../vendor/@longshot/campaign-lib@0.1.0/dist/npcs/catalog.js";
import type { Npc } from "../vendor/@longshot/campaign-lib@0.1.0/dist/npcs/npc.js";
import { whereNow } from "../vendor/@longshot/campaign-lib@0.1.0/dist/npcs/present.js";

/** Each NPC's copy in the current map taken away while its day has it elsewhere: false while one is still to be found. */
function check(npcs: readonly Npc[], gone: Set<string>): boolean {
  let settled = true;
  const s = gameState();
  for (const npc of npcs) {
    for (const [map, id] of copies(npc)) {
      // (a campaign map's copy the game does not keep by a schedule is spawned and removed by the hour: present.ts)
      if ((campaignMap(map) && !scheduledIn(npc, map)) || !inMap(s.map, map)) continue;
      const w = whereNow(npc);
      // (its day has it in this copy's own map: it stays. Told by the map's name, not by the game map Link is in:
      // joined campaign maps are one map of the game, and its copy in one is not its copy in the other. No action
      // of its day holding now: it is nowhere, taken away here too)
      if (!w || w.map === map || gone.has(id)) continue;
      // (none yet: the map's actors are listed a frame after it loads; looked for again over the next frames)
      const here = list({ file: `:${id}` });
      if (!here.length) {
        settled = false;
        continue;
      }
      for (const a of here) despawn(a.actor, { fade: true });
      log.info(`${npc.id}: ${w.map === null ? "nowhere" : `in ${w.map}`} at this hour, not in ${map}`);
      gone.add(id);
    }
  }
  return settled;
}

/** The system's runtime started: checks at each map load and each in-game minute, and over the 2 seconds after each
 *  while a copy that should go is not listed yet. */
export function startNpcs(npcs: readonly Npc[]): void {
  const gone = new Set<string>();
  let minute = -1;
  let settled = false;
  let tries = 0;
  mapLoaded.on(() => {
    gone.clear();
    settled = false;
    tries = 0;
  });
  update.on(() => {
    const h = gameState().timeOfDay;
    const m = h === null || h === undefined ? -1 : Math.floor(h * 60);
    if (m === minute && (settled || tries >= 120)) return;
    if (m !== minute) tries = 0;
    minute = m;
    tries++;
    settled = check(npcs, gone);
  });
}
