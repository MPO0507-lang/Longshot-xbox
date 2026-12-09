// Where each campaign map is in the game. Maps joined by seams (map.json's `joins`, the scene's `join` boxes) are one
// map of the game, laid side by side as if made as one: each member moved so its seam box lies on its neighbour's (the
// Ember Mine's south seam on Emberfall's north one), their arrivals, actors and solids one map's, every look drawn at
// once. Walking over a seam changes nothing in the game; the runtime knows which campaign map Link is in by where he
// is (`memberAt`). A map joined to none is a map of its own, as before.
//
// Pure (no longshot/* import): the content stage and the runtime both work it out from the same layouts, and the
// systems placing things in a map (NPCs, arenas) ask `placed` once the maps are read (`setPlaces`).

import { type Box, type Layout, type MapData, type Vec3, lifted } from "./map.ts";

/** The game's id of a map: its words, each capitalised (`ember-mine` → `EmberMine`). */
export const gameId = (id: string): string => id.split("-").map((w) => w[0].toUpperCase() + w.slice(1)).join("");

/** Where a campaign map is: the game map it is part of (the game id of its group's first map), how far its scene is
 *  moved in it (metres, the scene's axes, after its turn), how far it is turned about the up axis through its origin
 *  (degrees, as an actor's yaw), and the group's maps. */
export type Place = { readonly game: string; readonly offset: Vec3; readonly turn: number; readonly members: readonly string[] };

/** `p` turned about the up axis by `deg` (as an actor's yaw: 90 takes +z to +x). */
export function turned(p: Vec3, deg: number): Vec3 {
  if (!deg) return p;
  const t = (deg * Math.PI) / 180;
  const [c, s] = [Math.cos(t), Math.sin(t)];
  return [p[0] * c + p[2] * s, p[1], p[2] * c - p[0] * s];
}

/** An angle in degrees wrapped to -180 up to 180. */
const wrap = (d: number): number => ((((d + 180) % 360) + 360) % 360) - 180;

/** How much wider one seam may be than the other (metres) and still meet. */
export const SEAM_SLACK = 0.5;

type MapOf = { readonly data: MapData; readonly layout: Layout };

/** Each map's place: the maps grouped by their seams, each group laid out from its first map (`first` when it is in
 *  the group, else the group's first by id), its neighbours moved so the seams meet. A seam named in map.json without
 *  its box on both sides, or two arrivals of one name in a group, throws, naming the maps. */
export function placesOf(maps: readonly MapOf[], first?: string): Map<string, Place> {
  const byId = new Map(maps.map((m) => [m.data.id, m] as const));
  const next = new Map<string, Set<string>>();
  const link = (a: string, b: string) => {
    if (!byId.has(a) || !byId.has(b) || a === b) return;
    (next.get(a) ?? next.set(a, new Set()).get(a)!).add(b);
    (next.get(b) ?? next.set(b, new Set()).get(b)!).add(a);
  };
  for (const m of maps) for (const j of [...m.data.joins, ...m.layout.joins.map((x) => x.to)]) link(m.data.id, j);
  const out = new Map<string, Place>();
  const ids = [...byId.keys()].sort();
  for (const id of ids) {
    if (out.has(id)) continue;
    // (the group: every map reached over seams)
    const group: string[] = [];
    const seen = new Set([id]);
    for (let todo = [id]; todo.length; ) {
      const a = todo.shift()!;
      group.push(a);
      for (const b of [...(next.get(a) ?? [])].sort()) if (!seen.has(b)) (seen.add(b), todo.push(b));
    }
    group.sort();
    const root = first && group.includes(first) ? first : group[0];
    // (each member turned so its seam box lies along its neighbour's, on the other side of it from the neighbour's
    // ground, then moved so the two boxes' middles meet: the seam is the attach point, its turn the way it faces)
    const offsets = new Map<string, Vec3>([[root, [0, 0, 0]]]);
    const turns = new Map<string, number>([[root, 0]]);
    for (let todo = [root]; todo.length; ) {
      const a = todo.shift()!;
      for (const b of [...(next.get(a) ?? [])].sort()) {
        if (offsets.has(b)) continue;
        const from = byId.get(a)!.layout.joins.find((j) => j.to === b);
        const back = byId.get(b)!.layout.joins.find((j) => j.to === a);
        if (!from || !back) {
          throw new Error(`data/maps: ${a} and ${b} are joined, but ${!from ? a : b} has no seam box to ${!from ? b : a} (an object with the custom property join)`);
        }
        if (Math.abs(from.size[0] - back.size[0]) > SEAM_SLACK) {
          throw new Error(`data/maps: ${a}'s seam to ${b} is ${from.size[0].toFixed(2)} m wide and ${b}'s back ${back.size[0].toFixed(2)} m: a seam's two boxes are as wide (their x, across)`);
        }
        const ta = turns.get(a)!;
        const oa = offsets.get(a)!;
        const world = (p: Vec3, t: number, o: Vec3): Vec3 => {
          const r = turned(p, t);
          return [r[0] + o[0], r[1] + o[1], r[2] + o[2]];
        };
        // (the seam's way across, out of a's ground: the side of the seam a's middle is not on)
        const middle = (id: string): Vec3 => {
          const e = extent(id, byId.get(id)!.layout, { turn: 0, offset: [0, 0, 0] });
          return e ? [(e.x0 + e.x1) / 2, 0, (e.z0 + e.z1) / 2] : [0, 0, 0];
        };
        const side = (seam: Box, p: Vec3): number => {
          const n = turned([0, 0, 1], seam.turn);
          return Math.sign((p[0] - seam.position[0]) * n[0] + (p[2] - seam.position[2]) * n[2]) || 1;
        };
        // (b's seam along a's: its turn, or that and a half turn: the one that puts b's ground on the far side)
        let tb = wrap(ta + from.turn - back.turn);
        const sa = side(from, middle(a));
        const sb = side(back, middle(b));
        // (a's middle on side sa of its seam (its normal turned by ta); b's on sb of its own (turned by tb): opposite
        // sides once in the game when sa === sb, the normals then facing opposite ways)
        if (sa !== -sb) tb = wrap(tb + 180);
        const pa = world(from.position, ta, oa);
        const pb = turned(back.position, tb);
        offsets.set(b, [pa[0] - pb[0], pa[1] - pb[1], pa[2] - pb[2]]);
        turns.set(b, tb);
        todo.push(b);
      }
    }
    const names = new Map<string, string>();
    for (const m of group) {
      for (const s of byId.get(m)!.layout.starts) {
        const other = names.get(s.name);
        if (other && other !== m) throw new Error(`data/maps: ${other} and ${m} are one map of the game (joined), and both have an arrival named ${s.name}`);
        names.set(s.name, m);
      }
    }
    // (its first map first: a new game arrives at the group's first arrival point)
    const members = [root, ...group.filter((g) => g !== root)];
    for (const m of group) out.set(m, { game: gameId(root), offset: offsets.get(m)!, turn: turns.get(m)!, members });
  }
  return out;
}

let places = new Map<string, Place>();

/** The walk paths drawn in each campaign map (map.ts `walks`), by map then name: set with the places. */
let walkPaths = new Map<string, Map<string, { readonly points: readonly Vec3[]; readonly closed: boolean }>>();

/** The maps' walk paths set (the maps submod's layouts, or its `laid` handed over). */
export function setWalkPaths(paths: readonly (readonly [string, readonly { readonly name: string; readonly points: readonly Vec3[]; readonly closed: boolean }[]])[]): void {
  walkPaths = new Map(paths.map(([map, ws]) => [map, new Map(ws.map((w) => [w.name, { points: w.points, closed: w.closed }] as const))] as const));
}

/** Each map's walk paths, as `setWalkPaths` takes them. */
export const walksOf = (maps: readonly MapOf[]) => maps.map((m) => [m.data.id, m.layout.walks ?? []] as const);

/** A walk path drawn in campaign map `map` (its own metres, as an NPC's `go`), or null. */
export function walkPathOf(map: string, name: string): { readonly points: readonly Vec3[]; readonly closed: boolean } | null {
  return walkPaths.get(map)?.get(name) ?? null;
}

/** The places the maps were laid out in (the content stage's and the runtime's, from the same maps). */
export function setPlaces(p: Map<string, Place>): void {
  places = p;
}

/** A map's place; a map not laid out yet is a map of its own. */
export const placeOf = (id: string): Place => places.get(id) ?? { game: gameId(id), offset: [0, 0, 0], turn: 0, members: [id] };

/** How far a map is turned in its group (degrees about the up axis, as an actor's yaw): added to every heading of it. */
export const turnOf = (id: string): number => placeOf(id).turn;

/** A point of a map's scene in the game: lifted as every campaign map is, turned and moved by its place in its group. */
export function placed(id: string, p: Vec3): Vec3 {
  const { offset: o, turn } = placeOf(id);
  const l = lifted(turned(p, turn));
  return [l[0] + o[0], l[1] + o[1], l[2] + o[2]];
}

/** Where a campaign map's scene origin is in the game (lifted, moved by its place); `null` for a map not laid out
 *  (a game map, or one the campaign does not have). */
export function originOf(id: string): Vec3 | null {
  return places.has(id) ? placed(id, [0, 0, 0]) : null;
}

/** A box of a map's scene moved to its place (not lifted: the scene's own height). */
export function movedBox<B extends Box>(id: string, b: B, place: { readonly turn: number; readonly offset: Vec3 } = placeOf(id)): B {
  const { offset: o, turn } = place;
  const p = turned(b.position, turn);
  return { ...b, position: [p[0] + o[0], p[1] + o[1], p[2] + o[2]], turn: turn ? wrap(b.turn + turn) : b.turn };
}

/** The ground a map covers in its group (the scene's axes, moved): its solids' extent across, x and z. */
export function extent(id: string, layout: Layout, place?: { readonly turn: number; readonly offset: Vec3 }): { x0: number; x1: number; z0: number; z1: number } | null {
  if (!layout.solids.length) return null;
  const e = { x0: Infinity, x1: -Infinity, z0: Infinity, z1: -Infinity };
  for (const s of layout.solids) {
    const b = movedBox(id, s, place);
    // (a turned box: its widest reach either way)
    const r = b.turn ? Math.hypot(b.size[0], b.size[2]) / 2 : 0;
    const hx = r || b.size[0] / 2;
    const hz = r || b.size[2] / 2;
    e.x0 = Math.min(e.x0, b.position[0] - hx);
    e.x1 = Math.max(e.x1, b.position[0] + hx);
    e.z0 = Math.min(e.z0, b.position[2] - hz);
    e.z1 = Math.max(e.z1, b.position[2] + hz);
  }
  return e;
}

/** Which of a group's maps a point of the game is in (x and z): the map whose ground holds it, the nearest centre's
 *  where two do (their seam), null where none does. */
export function memberAt(maps: readonly MapOf[], game: { x: number; z: number }): string | null {
  let best: string | null = null;
  let bestD = Infinity;
  for (const m of maps) {
    const e = extent(m.data.id, m.layout);
    if (!e || game.x < e.x0 || game.x > e.x1 || game.z < e.z0 || game.z > e.z1) continue;
    const d = Math.hypot(game.x - (e.x0 + e.x1) / 2, game.z - (e.z0 + e.z1) / 2);
    if (d < bestD) (best = m.data.id, bestD = d);
  }
  return best;
}
