// A placement's rotation in the game, turned with its map: a layout gives an actor's rotation in radians (map.ts:
// content.map's `rotate`), a map's turn in its group in degrees (places.ts: a joined map turned so its seam lies on its
// neighbour's). Pure, apart from the content module so the tests and the runtime read it too.

import type { Vec3 } from "../vendor/@longshot/campaign-lib@0.1.0/dist/maps/map.js";
import { turnOf } from "../vendor/@longshot/campaign-lib@0.1.0/dist/maps/places.js";

const RAD = Math.PI / 180;

/** A point or a size as content.map takes one: a plain triple. */
export const triple = (v: readonly number[]): [number, number, number] => [v[0], v[1], v[2]];

/** A placement's heading in the game (radians about the up axis): its own yaw and its map's turn. */
export const yawIn = (id: string, rotate: Vec3 | undefined): number => (rotate?.[1] ?? 0) + turnOf(id) * RAD;

/** A placement's rotation as content.map takes it (radians about the game's X, Y and Z), turned with its map: the
 *  map's turn added to its yaw. None for a placement that is not turned in a map that is not. */
export function rotateIn(id: string, rotate: Vec3 | undefined): [number, number, number] | undefined {
  const turn = turnOf(id);
  if (!rotate) return turn ? [0, turn * RAD, 0] : undefined;
  return [rotate[0], turn ? rotate[1] + turn * RAD : rotate[1], rotate[2]];
}
