// The maps' flags at runtime: an actor placed with `struck` sets its flag when it is struck, which the game shows by
// what it drops appearing at it (a tree Link rolls into drops its stick at its trunk); and every flag the maps' actors
// name (`presence`, `struck`) is kept in the game's flag of that name as the playthrough has it (the campaign's flags
// live in its save data, state/flags.ts; the game's new flags are not saved), so a placement's Presence follows it:
// the Gold Skulltula in the tree comes once the tree is struck, and is there again after a load. An actor placed with
// `gone` sets its flag when it is gone for good while Link is near (destroyed: the web over the mine's mouth burnt):
// the game removes it, and a moment after no actor of its kind is at its place, Link still in that map within GONE_NEAR
// of it (an actor far away is frozen out of range and removed too: not gone).

import actors from "longshot/actors";
import { flags, mapLoaded, mapLoading, state, update } from "longshot/game";
import * as log from "longshot/log";
import player from "longshot/player";

import { nothingKept } from "./kept.ts";
import { getFlag, setFlag } from "../vendor/@longshot/campaign-lib@0.1.0/dist/flags/client.js";
import { type CampaignMap, mapFlags } from "../vendor/@longshot/campaign-lib@0.1.0/dist/maps/read.js";
import { placed } from "../vendor/@longshot/campaign-lib@0.1.0/dist/maps/places.js";
import { shotOf } from "./eyes.ts";
import { gameName } from "./runtime.ts";

/** How near its placement (metres, along the ground) a drop appears for the actor to count as struck. */
export const STRUCK_WITHIN = 2.5;
/** Seconds after a map loaded before an actor appearing counts as a drop: its own placements appear as it loads. */
export const STRUCK_SETTLE = 1.0;
/** How near its placement an actor of its kind still counts as it (metres), how near Link must be for its removal to
 *  count as gone (metres, along the ground), and how long after the removal it is looked for again (seconds). */
export const GONE_AT = 1.5;
export const GONE_NEAR = 30;
export const GONE_AFTER = 0.5;
/** Seconds between two passes keeping the game's flags as the playthrough has them. */
const EVERY = 0.25;

/** A placement that sets a flag when struck: its map's game name, where it stands in the game, its own file, and the
 *  files it drops (null: any actor appearing at it). */
export type Strikable = {
  readonly map: string;
  readonly at: readonly [number, number, number];
  readonly actor: string;
  readonly flag: string;
  readonly drops?: readonly string[] | null;
};

/** What a placement drops: its `drops`, else its own drop parameter (Drop__DropActor, as the game's trees and pots name
 *  theirs), else null. */
function dropsOf(a: CampaignMap["layout"]["actors"][number]): readonly string[] | null {
  if (a.drops) return a.drops;
  const p = a.params?.Drop__DropActor;
  const v = typeof p === "object" && p !== null ? p.value : p;
  return typeof v === "string" && v && v !== "None" ? [v] : null;
}

/** The maps' placements with `struck`, where they are in the game. */
export function strikables(maps: readonly CampaignMap[]): Strikable[] {
  return maps.flatMap((m) =>
    m.layout.actors
      .filter((a) => a.struck)
      .map((a) => ({
        map: gameName(m.data.id),
        at: placed(m.data.id, a.position),
        actor: a.actor,
        flag: a.struck!,
        drops: dropsOf(a),
      })),
  );
}

/** The placement an actor appearing at `p` in map `map` (a game name) was dropped by: within STRUCK_WITHIN of it along
 *  the ground, one of what it drops (any actor for a placement that names none), and not one of its own kind (the
 *  placement itself, made again). */
export function struckBy(
  list: readonly Strikable[],
  map: string,
  file: string,
  p: { x: number; z: number },
): Strikable | null {
  for (const s of list) {
    if (s.map !== map || file === s.actor || (s.drops && !s.drops.includes(file))) continue;
    if (Math.hypot(p.x - s.at[0], p.z - s.at[2]) <= STRUCK_WITHIN) return s;
  }
  return null;
}

/** The maps' placements with `gone`, where they are in the game (as strikables, `flag` the `gone` one). */
export function goners(maps: readonly CampaignMap[]): Strikable[] {
  return maps.flatMap((m) =>
    m.layout.actors
      .filter((a) => a.gone)
      .map((a) => ({ map: gameName(m.data.id), at: placed(m.data.id, a.position), actor: a.actor, flag: a.gone! })),
  );
}

/** The actor of a placement's kind at its place now (its key), in the map shown. */
function standing(g: Strikable): string | null {
  const at = { x: g.at[0], y: g.at[1], z: g.at[2] };
  return (
    actors.list({ near: { position: at, within: GONE_AT }, limit: 32 }).find((a) => String(a.file) === g.actor)?.key ??
    null
  );
}

/** Whether an actor appearing is a drop: not Link's own ammunition, which the game makes at his hand as he readies a
 *  shot (the slingshot aimed beside a tree is no strike), nor an actor the maps make themselves (`own`, by file: a heavy
 *  rock's grip, a torch's fire, a fall's carrier). */
export function isDrop(file: string, type: string, own: ReadonlySet<string>): boolean {
  return shotOf(file, type) === null && !own.has(file);
}

/** The flags' runtime: `own`, the files of the actors the maps make themselves (never a drop). */
export function startStruck(maps: readonly CampaignMap[], own: ReadonlySet<string> = new Set()): void {
  const list = strikables(maps);
  const gone = goners(maps);
  const ids = mapFlags(maps);
  if (!ids.length) return;
  const write = (id: string, v: number): void => {
    try {
      if (flags.get(`:${id}`) !== v) flags.set(`:${id}`, v);
    } catch {
      // (a flag the game does not have: no map names it then)
    }
  };
  for (const s of list) {
    log.info(
      `maps: ${s.actor} watched in ${s.map} at ${s.at.map((v) => v.toFixed(2)).join(",")}: ${s.flag} set once it is struck`,
    );
    if (!s.drops)
      log.warn(
        `maps: ${s.actor} in ${s.map} names no drops: any actor appearing at it sets ${s.flag} (drops = [...] in its scene object)`,
      );
  }
  // (seconds since the map loaded, or changed: its own placements appear as it loads, and are no drop)
  let since = STRUCK_SETTLE;
  let shown: string | null = state().map;
  if (list.length) {
    const loaded = (): void => {
      since = 0;
    };
    mapLoading.on(loaded);
    mapLoaded.on(loaded);
    actors.spawned.on((e) => {
      const g = state();
      // (a map whose load was not told yet this frame: its actors are told first)
      if (g.map !== shown) {
        shown = g.map;
        since = 0;
      }
      if (g.loading || since < STRUCK_SETTLE || !isDrop(e.file, e.type, own)) return;
      const info = actors.info(e.actor);
      const map = g.map;
      if (!info?.position || !map) return;
      const s = struckBy(list, map, e.file, info.position);
      if (!s || getFlag(`:${s.flag}`) !== 0) return;
      if (!setFlag(`:${s.flag}`, 1) && !nothingKept())
        log.warn(`maps: ${s.actor} struck with no playthrough to keep ${s.flag} in`);
      write(s.flag, 1);
      log.info(`maps: ${s.actor} struck (it dropped ${e.file}): ${s.flag} set`);
    });
  }
  // (a removal looked at again a moment after: the actor is gone when none of its kind is back at its place)
  // (the actors standing at the placements, by key: refreshed each pass, so a removal says which placement it was)
  const pending: { g: Strikable; t: number }[] = [];
  const at = new Map<string, Strikable>();
  for (const g of gone)
    log.info(
      `maps: ${g.actor} watched in ${g.map} at ${g.at.map((v) => v.toFixed(2)).join(",")}: ${g.flag} set once it is gone`,
    );
  if (gone.length) {
    actors.removed.on((e) => {
      const g = at.get(e.key);
      at.delete(e.key);
      if (g && getFlag(`:${g.flag}`) === 0 && !state().loading && !pending.some((x) => x.g === g))
        pending.push({ g, t: GONE_AFTER });
    });
  }
  const keep = (): void => {
    const map = state().map;
    for (const g of gone) {
      if (g.map !== map || getFlag(`:${g.flag}`) !== 0) continue;
      const key = standing(g);
      if (key) at.set(key, g);
    }
  };
  const look = (dt: number): void => {
    for (let i = pending.length - 1; i >= 0; i--) {
      const x = pending[i];
      x.t -= dt;
      if (x.t > 0) continue;
      pending.splice(i, 1);
      const s = state();
      const link = player.state()?.position;
      if (s.map !== x.g.map || s.loading || !link || Math.hypot(link.x - x.g.at[0], link.z - x.g.at[2]) > GONE_NEAR)
        continue;
      if (standing(x.g)) continue;
      if (!setFlag(`:${x.g.flag}`, 1) && !nothingKept())
        log.warn(`maps: ${x.g.actor} gone with no playthrough to keep ${x.g.flag} in`);
      write(x.g.flag, 1);
      log.info(`maps: ${x.g.actor} gone: ${x.g.flag} set`);
    }
  };
  let wait = 0;
  update.on((e) => {
    if (since < STRUCK_SETTLE) since += e.dt;
    if (pending.length) look(e.dt);
    // (the game's flags are the playthrough's: none on the title screen)
    if (state().mode !== "play") return;
    wait -= e.dt;
    if (wait > 0) return;
    wait = EVERY;
    for (const id of ids) write(id, getFlag(`:${id}`) ? 1 : 0);
    if (gone.length) keep();
  });
}
