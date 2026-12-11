// A chest or an item of the game's taken (`takes`) that `appears`: there in its game map only once its flag is set,
// kept at run time by the shared keeper (@longshot/campaign-lib/data/keep-presence: as its map loads, under the held
// loading screen, it is taken away while its flag is clear). Longshot cannot give a game placement a flag's Presence
// yet (the toolbox's Phase C, LA-6): when it can, this becomes a placements patch of the content module.

import { flagSet, keepPresence } from "../vendor/@longshot/campaign-lib@0.1.0/dist/data/keep-presence.js";
import type { Kept } from "../vendor/@longshot/campaign-lib@0.1.0/dist/data/presence.js";
import type { TakenPickup } from "../vendor/@longshot/campaign-lib@0.1.0/dist/pickups/pickup.js";

/** The taken pickups that wait for a flag, as the keeper takes them: there once `:<appears>` is set. */
export function takenPresence(taken: readonly TakenPickup[]): Kept[] {
  return taken.flatMap((t) =>
    t.appears === undefined
      ? []
      : [{ map: t.takes.map, placement: t.takes.placement, what: t.id, there: () => flagSet(`:${t.appears}`) }],
  );
}

/** The taken pickups that `appears` kept by their flags. How many. */
export function startPresence(taken: readonly TakenPickup[]): number {
  const kept = takenPresence(taken);
  keepPresence("pickups", kept);
  return kept.length;
}
