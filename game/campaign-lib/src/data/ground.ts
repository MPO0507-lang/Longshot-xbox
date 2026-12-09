// The walkable ground under a spot, from the game's navmesh (longshot/nav: nav.closest, the point its own characters
// could stand on). For what the campaign puts in the world at a spot of its data or of the moment (an enemy spawned, a
// leap's landing): the spot's own height may be a guess, or in the air.

import { has } from "longshot";
import nav from "longshot/nav";

export type Spot = { readonly x: number; readonly y: number; readonly z: number };

/**
 * `spot` on the navmesh: the closest walkable point within `radius` metres, looked for from `lift` metres above it (so
 * a spot a little under the ground finds the ground over it). `spot` as it is when this game has no navmesh query
 * (`has("nav.closest")`), when no navmesh is that near, or when the query fails.
 */
export async function onGround(spot: Spot, radius = 4, lift = 1): Promise<Spot> {
  if (!has("nav.closest")) return spot;
  try {
    const p = await nav.closest({ x: spot.x, y: spot.y + lift, z: spot.z }, { radius });
    return p ? p.position : spot;
  } catch {
    return spot;
  }
}
