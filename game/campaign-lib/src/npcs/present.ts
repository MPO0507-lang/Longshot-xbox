// Where the NPCs are now, for any mod: where an NPC's day has it at this hour, its spot when that is the campaign map
// Link is in, and its copy there as the game lists it. The NPCs submod spawns the copies in the campaign's maps
// (src/present.ts); another mod (the campaign's dialogs, scenes, minigames) finds them here by their names
// (`system/campaign-npcs:<copy>`, names.ts), each call a plain read of the game's state and actors: nothing at
// import, no state of its own. Shared code.

import { list } from "longshot/actors";
import { state as gameState } from "longshot/game";
import player from "longshot/player";

import { placed, turnOf, walkPathOf } from "../maps/places.ts";
import { campaignMap, inMap } from "../maps/names.ts";
import { copies } from "./catalog.ts";
import { copyRef, sharingSchedule } from "./names.ts";
import { type Action, type Npc, actionAt } from "./npc.ts";

type V = { x: number; y: number; z: number };

/** An NPC in the map Link is in, its copy there in the game: its key in the actors' list, and its spot (in a campaign
 *  map, where its day puts it now; in a map of the game's, where its copy stands). */
export type Present = {
  readonly npc: Npc;
  readonly at: V;
  readonly key: string | null;
};

/** Where the NPC's day puts it now, when that is the campaign map Link is in: the place and its facing (a walk: its
 *  path's first point), its copy's id, the pose it holds there. Positions are the map's own, lifted and moved to its
 *  place among the maps it is joined to (the maps' places: `setPlaces` once they are read), its facing turned as the
 *  map is there (as declare.ts turns a scheduled copy's). */
export function spotNow(
  npc: Npc,
  hour: number,
  map: string | null,
): Spot | null {
  const a = actionAt(npc, hour);
  if (!a || !campaignMap(a.map) || !inMap(map, a.map)) return null;
  // (a drawn path: the map's own, by name; one the map does not draw puts the NPC nowhere)
  const drawn = "path" in a ? walkPathOf(a.map, a.path) : null;
  if ("path" in a && !drawn) return null;
  const points = "walk" in a ? a.walk : drawn ? drawn.points : null;
  const p = placed(a.map, "go" in a ? a.go : points![0]);
  const held = "go" in a ? { ...(a.pose ? { pose: a.pose } : {}), ...(a.pose && a.rate !== undefined ? { rate: a.rate } : {}), ...(a.expression ? { expression: a.expression } : {}) } : {};
  const round = points ? { round: { points: points.map((w) => v(placed(a.map, w))), closed: "walk" in a ? a.closed : drawn!.closed } } : {};
  const by = "go" in a && a.by ? walkPathOf(a.map, a.by) : null;
  const via = by ? { via: by.points.map((w) => v(placed(a.map, w))) } : {};
  return { at: { x: p[0], y: p[1], z: p[2] }, yaw: ("go" in a ? (a.face ?? 0) : 0) + turnOf(a.map), copy: copies(npc).get(a.map)!, action: a, ...held, ...round, ...via };
}

const v = (p: readonly number[]): V => ({ x: p[0], y: p[1], z: p[2] });

/** Where an NPC's action puts it in Link's map: its place (a walk: its path's first point) and facing, its copy's id,
 *  the pose it holds there, and a walk's round (its points placed, closed or there and back). */
export type Spot = {
  at: V;
  yaw: number;
  copy: string;
  action: Action;
  pose?: string;
  rate?: number;
  expression?: string;
  round?: { points: V[]; closed: boolean };
  /** A path drawn in the map it walks along on its way here (the action's `by`), placed. */
  via?: V[];
};

/** How near its place an NPC's copy stands once it has got there (metres, in the ground's plane): farther, it is on
 *  its way (`goingNow`). */
export const ARRIVED = 0.5;

/** The action of its day the NPC is on its way to, by its id, in the campaign map Link is in: walking to its place
 *  (its copy not there yet), or walking its round (a `walk` path, with its look's move); null when it stands at its
 *  place, has no id there, or is not here. A dialog's `going` reads it (game/mods/campaign-dialogs/docs/dialog.md). */
export function goingNow(npc: Npc): string | null {
  const s = gameState();
  const spot = spotNow(npc, s.timeOfDay ?? 12, s.map);
  if (!spot?.action.id) return null;
  if (spot.round) return npc.moves?.[spot.action.gait] ? spot.action.id : null;
  const p = listed(npc, s.map, spot.copy)?.position;
  if (!p) return null;
  return Math.hypot(p.x - spot.at.x, p.z - spot.at.z) > ARRIVED ? spot.action.id : null;
}

/** The NPCs in the map Link is in now, each whose copy the game lists there: in a campaign map, the copy the NPCs
 *  submod spawned or the game keeps by its schedule; in a map of the game's, the copy scheduled there, while the NPC's
 *  day has it in that map (an NPC stood in one of the game's maps talks, hosts and is found as in the campaign's own).
 *  Awake ones only: the game keeps a copy far from Link asleep, out of its list. */
export function presentNow(npcs: readonly Npc[]): Present[] {
  const s = gameState();
  if (!s.map) return [];
  const hour = s.timeOfDay ?? 12;
  const out: Present[] = [];
  for (const npc of npcs) {
    // (a taken character: the game's own actor, where the game has it now)
    if (npc.takes) {
      const a = takenHere(npc);
      const p = a?.position;
      if (a && p) out.push({ npc, at: { x: p.x, y: p.y, z: p.z }, key: a.key });
      continue;
    }
    const spot = spotNow(npc, hour, s.map);
    if (spot) {
      const a = listed(npc, s.map, spot.copy);
      if (a) out.push({ npc, at: spot.at, key: a.key });
      continue;
    }
    // (a map of the game's: the game walks its copy by its schedule, so it is where the game has it)
    const now = actionAt(npc, hour);
    if (!now || campaignMap(now.map) || !inMap(s.map, now.map)) continue;
    const a = listed(npc, s.map, copies(npc).get(now.map));
    const p = a?.position;
    if (a && p) out.push({ npc, at: { x: p.x, y: p.y, z: p.z }, key: a.key });
  }
  return out;
}

/** Whether the game's map (`state().map`: `KakarikoVillage_Child`) is the file a taken character is placed in: its
 *  map, of its age (a map with one file for both ages is named alone). */
export const takenIn = (npc: Npc, game: string | null): boolean =>
  !!npc.takes && game !== null && (game === npc.takes.map || game === `${npc.takes.map}_${npc.age === "child" ? "Child" : "Adult"}`);

/** A taken character as the game lists it in the map Link is in: the actor of its file there, or of a variant that
 *  shares its schedule file (`sharingSchedule`: its day and talk are theirs too, the Kokiri keeper's `_ShortStock`);
 *  the nearest to Link when the map places more than one (the list names no placement), or null (another map, the
 *  other age, asleep far from Link, or gone by the game's own story). */
export function takenHere(npc: Npc) {
  const s = gameState();
  if (!takenIn(npc, s.map)) return null;
  const all = sharingSchedule(npc.takes!.actor).flatMap((file) => list({ file, limit: 8 }));
  const p = all.length > 1 ? player.state()?.position : undefined;
  if (!p) return all[0] ?? null;
  const far = (a: (typeof all)[number]): number => (a.position ? Math.hypot(a.position.x - p.x, a.position.z - p.z) : Infinity);
  return all.reduce((best, a) => (far(a) < far(best) ? a : best));
}

/** The NPC's copy the game lists in the game map `map`: the one named first (`first`: its action's map's) when it is
 *  listed, else any of its copies whose map is that game map. Joined campaign maps are one map of the game, and an NPC
 *  has a copy for each: the one standing there may be another member's (a hider at a spot of the second member; one
 *  walked over a seam, still the copy it was), so every copy of that game map is looked for, never the first alone. */
function listed(npc: Npc, map: string | null, first?: string) {
  const mine = [...copies(npc)].filter(([m]) => inMap(map, m)).map(([, id]) => id);
  for (const id of first !== undefined && mine.includes(first) ? [first, ...mine.filter((x) => x !== first)] : mine) {
    const a = list({ file: copyRef(id), limit: 1 })[0];
    if (a) return a;
  }
  return null;
}

/** The NPC's copy in the map Link is in (a game map's, scheduled there, or a campaign map's, spawned), as listed this
 *  frame, or null: of its copies there (joined campaign maps are one game map), its action's map's first. */
export function copyHere(npc: Npc) {
  if (npc.takes) return takenHere(npc);
  const s = gameState();
  const hour = s.timeOfDay;
  const a = hour === null || hour === undefined ? null : actionAt(npc, hour);
  return listed(npc, s.map, a ? copies(npc).get(a.map) : undefined);
}

/** Where the NPC is at this hour, by its day: the map and what it does there; `map` null when no action of its day
 *  holds (nowhere); null with no clock. */
export function whereNow(npc: Npc): { map: string | null; doing: string } | null {
  const hour = gameState().timeOfDay;
  if (hour === null || hour === undefined) return null;
  const a = actionAt(npc, hour);
  if (!a) return { map: null, doing: "nowhere: no action of its day holds now" };
  return { map: a.map, doing: "own" in a ? "its own day (the game's)" : "go" in a ? (a.pose ?? a.animation ?? "standing") : "walking" };
}
