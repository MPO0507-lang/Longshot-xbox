// An NPC's walk along a path (game/mods/campaign-npcs/docs/npc.md, Moves): where it is a distance along it and which way it faces,
// and the next leg of a round (its `walk` path, closed or there and back). The math only, shared: the runtime
// (src/walks.ts) moves the NPC's copy with it; the dialogs read where it is going (shared/present.ts `goingNow`).

export type V = { readonly x: number; readonly y: number; readonly z: number };

/** A path's length (metres): its legs' together. */
export function lengthOf(points: readonly V[]): number {
  let n = 0;
  for (let i = 1; i < points.length; i++) n += Math.hypot(points[i].x - points[i - 1].x, points[i].y - points[i - 1].y, points[i].z - points[i - 1].z);
  return n;
}

/** The way from `a` to `b` as a facing (degrees about y, as an NPC's `face`: 0 along +z, 90 along +x); null when they
 *  are one above the other. */
export function heading(a: V, b: V): number | null {
  const dx = b.x - a.x;
  const dz = b.z - a.z;
  if (Math.hypot(dx, dz) < 1e-6) return null;
  return (Math.atan2(dx, dz) * 180) / Math.PI;
}

/** Where a walker is `d` metres along `points` (before its start: its first point; past its end: its last) and the
 *  way it faces there (its leg's). */
export function along(points: readonly V[], d: number): { at: V; face: number | null } {
  if (points.length === 1) return { at: points[0], face: null };
  let left = Math.max(0, d);
  for (let i = 1; i < points.length; i++) {
    const a = points[i - 1];
    const b = points[i];
    const leg = Math.hypot(b.x - a.x, b.y - a.y, b.z - a.z);
    if (left <= leg || i === points.length - 1) {
      const k = leg > 0 ? Math.min(1, left / leg) : 1;
      return { at: { x: a.x + (b.x - a.x) * k, y: a.y + (b.y - a.y) * k, z: a.z + (b.z - a.z) * k }, face: heading(a, b) };
    }
    left -= leg;
  }
  return { at: points[points.length - 1], face: null };
}

/** A round's next waypoint after `i`, walking `dir` (1 on, -1 back): a closed round goes on round, an open one turns
 *  back at its ends (there and back, as the game's characters walk a path that is not a circuit). */
export function nextWaypoint(count: number, i: number, dir: 1 | -1, closed: boolean): { i: number; dir: 1 | -1 } {
  if (closed) return { i: (i + dir + count) % count, dir };
  const j = i + dir;
  if (j < 0 || j >= count) return { i: i - dir, dir: dir === 1 ? -1 : 1 };
  return { i: j, dir };
}

/** The waypoint of a round nearest to `p` (in the ground's plane): where a walker joining the round heads first. */
export function nearestWaypoint(points: readonly V[], p: V): number {
  let best = 0;
  for (let i = 1; i < points.length; i++) {
    if (Math.hypot(points[i].x - p.x, points[i].z - p.z) < Math.hypot(points[best].x - p.x, points[best].z - p.z)) best = i;
  }
  return best;
}
