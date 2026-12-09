// The ways between the campaign's maps, for an NPC going from one map to another (the user's rule, 2026-12-08: an NPC
// walks out of the map it is in by its way toward the other, and walks into the other from the way it came, as the
// game's villagers leave and enter by their doors). Each map's exits (a loading zone to another map's arrival), its
// arrivals and its seams (a joined map's box), placed in the game. The maps submod reads them with the maps and hands
// them over (laid.ts); `setWays` keeps them for this mod. Shared code.

import type { CampaignMap } from "./read.ts";
import type { Vec3 } from "./map.ts";
import { placed } from "./places.ts";

/** A map's ways, placed in the game: where each exit, arrival and seam is on its ground. */
export type Ways = {
  readonly exits: readonly { readonly to: string; readonly start: string; readonly at: Vec3 }[];
  readonly arrivals: readonly { readonly name: string; readonly at: Vec3 }[];
  readonly seams: readonly { readonly to: string; readonly at: Vec3 }[];
};

/** A box's place on its ground (its centre, at its bottom). */
const ground = (b: { readonly position: Vec3; readonly size: Vec3 }): Vec3 => [b.position[0], b.position[1] - b.size[1] / 2, b.position[2]];

/** Each map's ways, its places set (`setPlaces`) first. */
export function waysOf(maps: readonly CampaignMap[]): (readonly [string, Ways])[] {
  return maps.map((m) => [
    m.data.id,
    {
      exits: m.layout.exits.map((e) => ({ to: e.to, start: e.start, at: placed(m.data.id, ground(e)) })),
      arrivals: m.layout.starts.map((s) => ({ name: s.name, at: placed(m.data.id, s.position) })),
      seams: m.layout.joins.map((j) => ({ to: j.to, at: placed(m.data.id, ground(j)) })),
    },
  ] as const);
}

let ways = new Map<string, Ways>();

/** The maps' ways, as the maps submod laid them. */
export function setWays(w: readonly (readonly [string, Ways])[]): void {
  ways = new Map(w);
}

/** The maps a map's exits and seams lead to. */
const next = (m: string): string[] => {
  const w = ways.get(m);
  return w ? [...w.exits.map((e) => e.to), ...w.seams.map((s) => s.to)] : [];
};

/** The maps on the shortest way from `from` to `to`, both ends in it, `next` giving the maps each one leads to; null
 *  when there is none. (A kid found in the mine goes home to the hideout through Emberfall: out of the mine toward
 *  Emberfall first.) */
export function shortestWay(next: (map: string) => readonly string[], from: string, to: string): string[] | null {
  if (from === to) return [from];
  const back = new Map<string, string>([[from, from]]);
  const queue = [from];
  while (queue.length) {
    const m = queue.shift()!;
    for (const n of next(m)) {
      if (back.has(n)) continue;
      back.set(n, m);
      if (n === to) {
        const way = [to];
        for (let k = to; k !== from; ) way.unshift((k = back.get(k)!));
        return way;
      }
      queue.push(n);
    }
  }
  return null;
}

/** The maps on the shortest way between two campaign maps over their exits and seams. */
const mapsBetween = (from: string, to: string): string[] | null => shortestWay(next, from, to);

/** Where an NPC leaves `from` toward `to`: its exit to the next map on the way there, else its seam to it, else null
 *  (no way between them). */
export function wayOut(from: string, to: string): Vec3 | null {
  const w = ways.get(from);
  const hop = mapsBetween(from, to)?.[1];
  if (!w || !hop) return null;
  return w.exits.find((e) => e.to === hop)?.at ?? w.seams.find((s) => s.to === hop)?.at ?? null;
}

/** Where an NPC comes into `to` from `from` (by the map before `to` on the way from `from`, when they do not join): the
 *  arrival that map's exit to it names, else its seam to that map, else its arrival named after that map
 *  (`FromEmberMine`), else null. */
export function wayIn(to: string, far: string): Vec3 | null {
  const w = ways.get(to);
  const way = mapsBetween(far, to);
  if (!w || !way || way.length < 2) return null;
  const from = way[way.length - 2];
  const start = ways.get(from)?.exits.find((e) => e.to === to)?.start;
  const named = `From${from.split("-").map((s) => s[0].toUpperCase() + s.slice(1)).join("")}`;
  return (
    (start ? w.arrivals.find((a) => a.name === start)?.at : undefined) ??
    w.seams.find((s) => s.to === from)?.at ??
    w.arrivals.find((a) => a.name === named)?.at ??
    null
  );
}
