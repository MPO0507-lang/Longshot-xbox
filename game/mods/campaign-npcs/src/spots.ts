// A spot of an NPC's day between the data and the game. The data's spots are the map's own (a campaign map: its
// scene's metres; a game map: the game's). The game has a campaign map lifted, and moved and turned to its place among
// the maps it is joined to (the maps' places: the package's maps/places.ts), so a spot read from the game (where an
// actor stands, where Link is) is brought back to the map's own before it is compared with the data or written as its
// line. A game map's spots are the game's as they are.

import { LIFT } from "../vendor/@longshot/campaign-lib@0.1.0/dist/maps/map.js";
import { campaignMap } from "../vendor/@longshot/campaign-lib@0.1.0/dist/maps/names.js";
import { placeOf, placed, turned } from "../vendor/@longshot/campaign-lib@0.1.0/dist/maps/places.js";
import type { Point } from "../vendor/@longshot/campaign-lib@0.1.0/dist/npcs/npc.js";

/** A spot of the data's (`map`'s own) where the game has it. */
export const toGame = (map: string, p: Point): Point => (campaignMap(map) ? placed(map, p) : p);

/** A spot of the game's in `map`'s own metres, as the data writes it: `toGame` undone. */
export function fromGame(map: string, p: Point): Point {
  if (!campaignMap(map)) return p;
  const { offset: o, turn } = placeOf(map);
  return turned([p[0] - o[0], p[1] - o[1] - LIFT, p[2] - o[2]], -turn);
}
