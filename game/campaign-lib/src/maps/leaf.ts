// A grotto's way out into another map: a map of its own holding a game grotto (the kids' hideout under Emberfall),
// whose bean leaf rises up its rail into an exit's box at the shaft's top. The game's way out of a grotto warps Link to
// the hole's exit in the same map; in a grotto of its own map there is none, so the maps end the game's way out black
// at the shaft's top (the maps' content: a flow patch on the game's grotto flow, while LEAF_LEAVES is set) and the
// exit's load follows (the maps' runtime sets the flag in such a map).

import type { CampaignMap } from "./read.js";
import type { Box, Vec3 } from "./map.js";

/** The flag (the maps submod's content flag) a grotto's way out reads: set while Link is in a map whose leaf rises into
 *  an exit. */
export const LEAF_LEAVES = "LeafLeaves";

/** Whether the scene's point `p` is inside the scene's box `b` (turned about the up axis by its turn). */
function within(b: Box, p: Vec3): boolean {
  const t = (-b.turn * Math.PI) / 180;
  const dx = p[0] - b.position[0];
  const dz = p[2] - b.position[2];
  const x = Math.cos(t) * dx + Math.sin(t) * dz;
  const z = -Math.sin(t) * dx + Math.cos(t) * dz;
  return Math.abs(x) <= b.size[0] / 2 && Math.abs(p[1] - b.position[1]) <= b.size[1] / 2 && Math.abs(z) <= b.size[2] / 2;
}

/** Whether a map has a game bean leaf (`Obj_Plant_MagicBeanLeaf_*`) whose rail's last point (where it rises to) is in
 *  one of its exits' boxes. */
export function leafLeaves(m: CampaignMap): boolean {
  return m.layout.actors.some((a) => {
    if (!a.actor.startsWith("Obj_Plant_MagicBeanLeaf_") || !a.rail?.length) return false;
    const r = a.rail[a.rail.length - 1];
    const top: Vec3 = [a.position[0] + r[0], a.position[1] + r[1], a.position[2] + r[2]];
    return m.layout.exits.some((x) => within(x, top));
  });
}
