// The game maps' placements an edit keeps there only under a flag (data/mapedits, docs/mapedit.md `presence`): kept at
// run time by the shared keeper (@longshot/campaign-lib/data/keep-presence: as the map loads, under the held loading
// screen, a placement whose flag says it is not there is taken away). Longshot cannot give a game placement a flag's
// Presence yet (the toolbox's Phase C, LA-6): when it can, this becomes ops of the edit's placement patch.

import { keepPresence, presentBy } from "../vendor/@longshot/campaign-lib@0.1.0/dist/data/keep-presence.js";
import { type MapEdit, presenceOf } from "../vendor/@longshot/campaign-lib@0.1.0/dist/maps/mapedit.js";

/** The edits' placements kept by their flags. How many. */
export function startPresence(edits: readonly MapEdit[]): number {
  const kept = presenceOf(edits, presentBy);
  keepPresence("maps", kept);
  return kept.length;
}
