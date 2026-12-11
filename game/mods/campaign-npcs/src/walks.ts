// The NPCs walking in the campaign's own maps (game/mods/campaign-npcs/docs/npc.md, Moves): the game walks its characters by their
// schedules in its own maps, which a mod's map cannot have yet, so here the runtime walks a copy as the game would. Its
// way: the game's own path over the map's navmesh (`nav.path`: on the game's maps, Kakariko's way down its slopes,
// played 2026-12-06; on the campaign's, the navmesh the game makes of their solids as they load, game/mods/campaign-maps/docs/map.md
// Navmesh); else a path drawn in the map (its empties `walk`, the action's `path` or `by`), where the game finds no
// whole way; else a straight line on one level. Its look's own walk or run state is played on its body (the game's plays of it held off
// while it walks: present.ts's rules), turned along its way. A talk or a scene stops it where it is, then it goes on.

import { has } from "longshot";
import { animSlots, animation, list, play, setPosition, setRotation } from "longshot/actors";
import nav from "longshot/nav";
import * as log from "longshot/log";

import type { Move } from "../vendor/@longshot/campaign-lib@0.1.0/dist/npcs/npc.js";
import { type V, along, lengthOf, nextWaypoint } from "../vendor/@longshot/campaign-lib@0.1.0/dist/npcs/walk.js";

/** What a walker does once at the end of its way. */
export type Then =
  | { readonly kind: "stand" }
  | {
      readonly kind: "round";
      readonly points: readonly V[];
      readonly closed: boolean;
      readonly i: number;
      readonly dir: 1 | -1;
    }
  | { readonly kind: "leave" };

/** A walk on: its way (null while the game's path is asked), how far along it is, its move, and what then; `look`: the
 *  walker's look (its animation set: what a missing state is known by). */
export type Walking = {
  points: V[] | null;
  d: number;
  length: number;
  readonly move: Move;
  readonly then: Then;
  readonly look?: string;
  played?: boolean;
  refused?: number;
};

/** The moves' states a look's animation set has not (the game's error once), by look and state: a walker of that look
 *  is put at its place. Another look with a state of the same name still walks. */
const missing = new Set<string>();
const lack = (move: Move, look = ""): string => `${look}/${move.play}`;

/** Frames in a row a move's state may be refused without an error (`play` answering false: the actor not animated
 *  that frame, the game out of play) before that walk is given up: the walker put at its place, its look not in
 *  question (only the game's error, thrown, says a look lacks a state). */
const REFUSALS = 30;

/** How far up or down a straight line may go when the game has no path to give (metres): a step on one floor. Farther
 *  (the kids' grotto under the town), no way is made up: the walker is put at its place. */
export const ONE_LEVEL = 0.5;

/** The way from `from` to `to`: the game's path over its navmesh where it has one, else the straight line on one level;
 *  `[to]` when there is neither (put there). Its ends are the two places themselves. */
export async function route(from: V, to: V): Promise<V[]> {
  return (await gameRoute(from, to, false)) ?? straight(from, to);
}

/** The straight line on one level from `from` to `to`, or `[to]` (put there) between two levels. */
const straight = (from: V, to: V): V[] => (Math.abs(to.y - from.y) <= ONE_LEVEL ? [from, to] : [to]);

/** The game's path over its navmesh from `from` to `to` (its ends the two places themselves), `whole`: only one that
 *  reaches `to`; null when it has none (no navmesh there, a build without `nav.path`, no such way; one that stops
 *  short on another level than `to`: `navWay`). `toItsEnd`: a way
 *  that does not reach `to` ends where the navmesh does (a way out of the map off its floor: Emberfall's hole into the
 *  kids' hideout, walked to its rim), not on at `to`. */
export async function gameRoute(from: V, to: V, whole: boolean, toItsEnd = false): Promise<V[] | null> {
  // (asked through `has`: a build without it has no path to give)
  if (!has("nav.path")) return null;
  try {
    return navWay(from, to, await nav.path(from, to), whole, toItsEnd);
  } catch (e) {
    log.warn(`npcs: the game's path from ${JSON.stringify(from)} to ${JSON.stringify(to)}: ${String(e)}`);
  }
  return null;
}

/** The way `gameRoute` makes of the game's answer `r` to `nav.path(from, to)` (null: no way). A whole path ends at
 *  `to`. One that stops short is walked to where the navmesh ends, then on to `to` only when that is a step on one
 *  level from there: farther (a grotto under the town) there is no way, and the walker is put at its place, never
 *  walked through the ground. */
export function navWay(
  from: V,
  to: V,
  r: { readonly points: readonly V[]; readonly complete: boolean } | null,
  whole: boolean,
  toItsEnd: boolean,
): V[] | null {
  if (!r || r.points.length < 2 || !(r.complete || whole === false)) return null;
  if (r.complete) return [from, ...r.points.slice(1, -1), to];
  const way = [from, ...r.points.slice(1)];
  if (toItsEnd) return way;
  const end = r.points[r.points.length - 1];
  return straight(end, to).length === 2 ? [...way, to] : null;
}

/** A leaving walker's way toward its way out of the map (`to`, an exit's place), never put there: the game's path as far
 *  as the navmesh goes toward it; where the navmesh has no face near it (an exit off the floor: Emberfall's hole into the
 *  kids' hideout, its box down the shaft), to the navmesh's point closest to it on the walker's own level (the hole's
 *  rim, not the shaft's floor), looked for no farther than the walker itself is; with none, straight on its own level
 *  toward it. Gone at its end, never at once: a way out is never a single point. */
export async function wayOutOf(from: V, to: V): Promise<V[]> {
  const at = [to.x, to.y, to.z].map((v) => v.toFixed(1)).join(",");
  const way = await gameRoute(from, to, false, true);
  if (way) {
    log.info(`npcs: a way out toward ${at} by the navmesh (${way.length} points)`);
    return way;
  }
  // (its own level's point under or over the way out: the navmesh's point nearest it is the rim it walks to, not the
  // shaft's floor below, which the game's navmesh also has (seen: Emberfall's hole, its point 3.5 m down))
  const level = { x: to.x, y: from.y, z: to.z };
  if (has("nav.closest")) {
    try {
      // (looked for a metre at a time back from it toward the walker, near each look only: the first point found on its
      // own level is the edge it walks to)
      const d = Math.hypot(level.x - from.x, level.z - from.z);
      let near: { position: V } | null = null;
      for (let k = 0; k <= Math.ceil(d) && !near; k++) {
        const f = d > 0 ? Math.min(1, k / d) : 1;
        const probe = { x: level.x + (from.x - level.x) * f, y: from.y, z: level.z + (from.z - level.z) * f };
        const got = await nav.closest(probe, { radius: 1.5 });
        if (got && Math.abs(got.position.y - from.y) <= ONE_LEVEL) near = got;
      }
      if (near) {
        const edge = { x: near.position.x, y: near.position.y, z: near.position.z };
        log.info(
          `npcs: a way out toward ${at}: to the navmesh's nearest point ${[edge.x, edge.y, edge.z].map((v) => v.toFixed(1)).join(",")}`,
        );
        return (await gameRoute(from, edge, true)) ?? straight(from, edge);
      }
    } catch (e) {
      log.warn(`npcs: the navmesh's point nearest ${at}: ${String(e)}`);
    }
  }
  log.info(`npcs: a way out toward ${at} straight on its level`);
  return straight(from, level);
}

/** The way along a drawn path (`via`, the map's own: its way where the navmesh finds none) from `from` to `to`: on at
 *  its end nearest to `from`, off at its other. */
export function viaPath(from: V, via: readonly V[], to: V): V[] {
  const d = (a: V, b: V) => Math.hypot(a.x - b.x, a.z - b.z);
  const ps = d(from, via[0]) <= d(from, via[via.length - 1]) ? [...via] : [...via].reverse();
  return [from, ...ps, to];
}

/** A walk begun from `from` to `to`: straight when `via` is empty (a round's leg: drawn straight between its own
 *  points); else its way asked of the game, the walker waiting where it is meanwhile: the game's path over the
 *  navmesh, or, where it has no whole one, along the drawn path (`via`) the map has for it. */
export function walkTo(
  from: V,
  to: V,
  move: Move,
  then: Then,
  still: () => boolean,
  via?: readonly V[],
  look?: string,
): Walking {
  const w: Walking = { points: null, d: 0, length: 0, move, then, ...(look !== undefined ? { look } : {}) };
  if (via && !via.length) {
    w.points = [from, to];
    w.length = lengthOf(w.points);
    return w;
  }
  const at = [to.x, to.y, to.z].map((v) => v.toFixed(1)).join(",");
  const way = via
    ? gameRoute(from, to, true).then((p) => {
        log.info(`npcs: a walk to ${at} ${p ? `by the navmesh (${p.length} points)` : "by its drawn path"}`);
        return p ?? viaPath(from, via, to);
      })
    : then.kind === "leave"
      ? wayOutOf(from, to)
      : gameRoute(from, to, false).then((p) => {
          log.info(`npcs: a walk to ${at} ${p ? `by the navmesh (${p.length} points)` : "straight or put there"}`);
          return p ?? straight(from, to);
        });
  void way.then((points) => {
    if (!still()) return;
    w.points = points;
    w.length = lengthOf(points);
  });
  return w;
}

/** The round's next leg from where its walker is (its waypoint `then.i` reached). */
export function nextLeg(then: Then & { kind: "round" }): { from: V; to: V; then: Then } {
  const n = nextWaypoint(then.points.length, then.i, then.dir, then.closed);
  return { from: then.points[then.i], to: then.points[n.i], then: { ...then, i: n.i, dir: n.dir } };
}

/** Whether a move's state was found missing on this look (the walker put at its place, a round not walked). */
export const lacks = (move: Move, look?: string): boolean => missing.has(lack(move, look));

/** One frame of a walk on the actor `key`: moved along its way and turned, its move's state kept on its body. Answers
 *  true once at its end. */
export function step(key: string, w: Walking, dt: number): boolean {
  if (!w.points) return false;
  const actor = list({ key })[0]?.actor;
  if (!actor) return false;
  const state = lack(w.move, w.look);
  // (a look without that state: at its place at once, as before walking; said once)
  w.d = missing.has(state) ? w.length : Math.min(w.length, w.d + w.move.speed * dt);
  const { at, face } = along(w.points, w.d);
  try {
    setPosition(actor, at);
    if (face !== null) setRotation(actor, { yaw: face, pitch: 0, roll: 0 });
  } catch (e) {
    // (the game would not move it this frame: this walk ends at its place; its look's move is not in question)
    log.warn(`npcs: ${key}'s walk: ${String(e)}: put at its place`);
    w.d = w.length;
    return true;
  }
  // (played as each walk starts, and again whenever the body is found in another state)
  if (!missing.has(state) && (!w.played || animation(actor)?.[animSlots.body]?.name !== w.move.play)) {
    try {
      // (the game refuses a state its look has not: thrown, and the look known to lack it. Answered false, it could
      // not play it this frame (the actor not animated just then, the game out of play): asked again the next, and
      // refused on and on, this walk alone ends at its place)
      if (play(actor, animSlots.body, w.move.play)) {
        w.played = true;
        w.refused = 0;
      } else if ((w.refused = (w.refused ?? 0) + 1) >= REFUSALS) {
        log.warn(`npcs: ${key}'s walk: ${w.move.play} not played for ${REFUSALS} frames: put at its place`);
        w.d = w.length;
      }
    } catch (e) {
      missing.add(state);
      log.warn(`npcs: ${key}'s walk: ${String(e)}: put at its place`);
      w.d = w.length;
    }
  }
  return w.d >= w.length;
}
