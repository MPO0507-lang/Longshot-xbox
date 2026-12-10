// The maps as laid out, for the mods that place things in them or ask where Link is (the NPCs, the scenes, the
// minigames, the campaign root): the maps submod reads and lays them out once and hands this over (its export `laid`,
// plain values: each map's place, each map's ground), instead of each mod parsing every map's scene again (four parses
// at once ran past the 5 ms a callback may, and a mod whose start faulted placed nothing).

import { reach } from "../data/reach.ts";

import { MAPS_MOD, mapGameName } from "./names.ts";
import type { WalkPath } from "./map.ts";
import { type Place, extent, placeOf, setPlaces, setWalkPaths, walksOf } from "./places.ts";
import type { CampaignMap } from "./read.ts";
import { type Ways, setWays, waysOf } from "./ways.ts";

/** A map's ground: where its solids reach, in its game map (x and z, metres). */
export type Ground = { readonly id: string; readonly x0: number; readonly x1: number; readonly z0: number; readonly z1: number };

/** The maps as laid out: each map's place (places.ts), each map's ground (`whereLaid`), in the maps' order. */
export type Laid = {
  readonly places: readonly (readonly [string, Place])[];
  readonly grounds: readonly Ground[];
  /** Each map's walk paths (map.ts `walks`), for the NPCs. */
  readonly walks?: readonly (readonly [string, readonly WalkPath[]])[];
  /** Each map's exits, arrivals and seams, placed (ways.ts), for an NPC going between maps. */
  readonly ways?: readonly (readonly [string, Ways])[];
};

/** The maps submod's export, as another mod calls it. */
export type MapsLib = {
  laid(): Promise<Laid | null>;
  /** A music in the map's music's place (a minigame's round), null for the map's own (main.tsx `music`). */
  music(file: string | null): Promise<boolean>;
};

/** What the maps submod hands over, once its places are set (`setPlaces`). */
export function laidOf(maps: readonly CampaignMap[]): Laid {
  const places = maps.map((m) => [m.data.id, placeOf(m.data.id)] as const);
  const grounds: Ground[] = [];
  for (const m of maps) {
    const e = extent(m.data.id, m.layout);
    if (e) grounds.push({ id: m.data.id, ...e });
  }
  return { places, grounds, walks: walksOf(maps), ways: waysOf(maps) };
}

/** The maps as the maps submod laid them, set as this mod's places (`placed`, `mapGameName`...): null when the maps
 *  submod is not in this game (said once, for `feature`: what the caller then leaves out), is not running, or read no
 *  map. An entry's call (it reaches the maps mod's exports). */
export async function useMapsLaid(feature = "placing things in the campaign's maps"): Promise<Laid | null> {
  const lib = await reach<MapsLib>(MAPS_MOD, feature);
  const l = lib ? await lib.laid() : null;
  if (l) setPlaces(new Map(l.places));
  if (l) setWalkPaths(l.walks ?? []);
  if (l) setWays(l.ways ?? []);
  return l;
}

/** The campaign map Link is in (as names.ts's `whereIs`, from the maps as laid): the one of the game map `map` whose
 *  ground holds `at`, the nearest centre's where two do, its group's first where none does or `at` is not known. */
export function whereLaid(l: Laid, map: string | null | undefined, at?: { x: number; z: number } | null): string | undefined {
  if (!map) return undefined;
  const group = l.places.filter(([id]) => mapGameName(id) === map).map(([id]) => id);
  if (!group.length) return undefined;
  const first = placeOf(group[0]).members[0];
  if (group.length < 2 || !at) return first;
  let best: string | null = null;
  let bestD = Infinity;
  for (const g of l.grounds) {
    if (!group.includes(g.id) || at.x < g.x0 || at.x > g.x1 || at.z < g.z0 || at.z > g.z1) continue;
    const d = Math.hypot(at.x - (g.x0 + g.x1) / 2, at.z - (g.z0 + g.z1) / 2);
    if (d < bestD) (best = g.id, bestD = d);
  }
  return best ?? first;
}
