// The maps' pieces at runtime: the parts of a map there only while a campaign flag says so (`presence` on a mesh of
// its look, a wall box, or a collection holding them: game/mods/campaign-maps/docs/map.md, Pieces). Each piece's look is drawn from its
// own file (piece-<flag>.glb beside the map's scene) and shown or hidden as its flag changes (runtime.ts draws them
// with the map's look). Its collision cannot be the map's: content.map writes the map's solids once, as its baked
// collision, and a game actor's static body is baked there too, presence or not. So while a solid piece is there, Link
// is kept out of its bounds here (put back at its nearest side, along the ground): a gate, a wall, a room's walls hold
// him; not a floor that comes (he does not stand on a piece), nor the camera, a foe or a thrown thing. Until Longshot
// writes such solids as bodies of their own that come and go (game/mods/campaign-maps/docs/map.md, Not yet).

import { LIFT, type Box, type Presence, presenceFlag } from "../vendor/@longshot/campaign-lib@0.1.0/dist/maps/map.js";

/** Link's reach from his middle along the ground (metres): how far from a piece's side he is kept. */
export const LINK_RADIUS = 0.35;
/** A piece's top under this many metres over his feet: he steps over it, or stands on it (not kept out). */
export const STEP = 0.4;
/** Link's height (metres): a piece whose bottom is over his head lets him walk under it. */
export const HEIGHT = 1.6;

/** Whether a piece of this presence is there now, by the campaign's flags (`flag`: the game's flag by its name). */
export const present = (p: Presence, flag: (name: string) => number): boolean =>
  (flag(presenceFlag(p)) !== 0) !== (p.not === true);

/**
 * Where Link at `p` (in the game) is put to be out of the solid piece `b` (of the scene, at its place: lifted by LIFT,
 * turned about the up axis by its turn): null when he is not in it (beside it, over it, under it); else the nearest
 * point outside its sides, `radius` from them, along the ground, his height as it is.
 */
export function keptOut(
  b: Box,
  p: { readonly x: number; readonly y: number; readonly z: number },
  radius = LINK_RADIUS,
): { x: number; y: number; z: number } | null {
  const feet = p.y - LIFT - b.position[1];
  const half = b.size[1] / 2;
  if (feet > half - STEP || feet + HEIGHT < -half) return null;
  const t = (-b.turn * Math.PI) / 180;
  const [c, s] = [Math.cos(t), Math.sin(t)];
  const dx = p.x - b.position[0];
  const dz = p.z - b.position[2];
  const x = c * dx + s * dz;
  const z = -s * dx + c * dz;
  const hx = b.size[0] / 2 + radius;
  const hz = b.size[2] / 2 + radius;
  if (Math.abs(x) >= hx || Math.abs(z) >= hz) return null;
  // (out by the nearer side)
  const [nx, nz] = hx - Math.abs(x) <= hz - Math.abs(z) ? [(x < 0 ? -1 : 1) * hx, z] : [x, (z < 0 ? -1 : 1) * hz];
  return { x: b.position[0] + c * nx - s * nz, y: p.y, z: b.position[2] + s * nx + c * nz };
}
