// A placement of one of the game's own maps there only under a flag, kept at run time: the toolbox's mods give it to a
// game chest or item (pickups `appears` on a `takes`), a game shop's goods (shops `requires` on an offer with a
// `placement`) and any game placement (maps' mapedit `presence`). Longshot cannot give a game placement a flag's
// Presence yet: a placements patch `set`s only paths the placement has, and the game's placements mostly have no
// `Presence` (its docs/modding/files.md, "Placements in a map"; content.map's `presence` is for a mod's own maps). The
// Longshot addition is the toolbox's Phase C item LA-6. Until then this keeps it:
//
// - as a map loads (its loading screen held), each placement of that map not there now (its flag says so) is found
//   among the map's actors (`read.placements` gives its actor and its place; the actor of that file nearest that
//   place) and taken away (`actors.despawn`: nothing of the save is written, so it is the game's again at the next
//   load where its flag says it is there);
// - in play, four times a second, one that should go goes (a `not` flag set while Link is there: gone at once);
// - one taken away whose flag now says it is there is back at the next load of its map, as the game reads its own
//   Presence as a map loads (said once in the log).
//
// A campaign flag (`:id`) is read once the playthrough's flags are (../flags/client.ts `flagsReady`): until then the
// loading screen stays held (at most its 10 seconds), so a load never hides what its playthrough shows. A placement the
// map does not have, or whose actor is not found by its place, stays the game's, said once.

import type { MapHold } from "longshot";
import actors from "longshot/actors";
import { read } from "longshot/content";
import { holdMap, mapLoaded, mapLoading, state, update } from "longshot/game";
import * as log from "longshot/log";

import { getFlag, flagsReady } from "../flags/client.ts";
import { type Kept, type Presence, inGameMap, placementId } from "./presence.ts";

/** Whether a flag is set now: null while it is a campaign flag and the playthrough's flags are not read yet. */
export function flagSet(name: string): boolean | null {
  if (name.startsWith(":") && !flagsReady()) return null;
  return getFlag(name) !== 0;
}

/** Whether a placement is there by its presence now (null: not known yet). */
export function presentBy(p: Presence): boolean | null {
  const on = flagSet(p.flag);
  return on === null ? null : on !== (p.not === true);
}

/** How near its place (m) a placement's actor is looked for. */
const AT = 1.0;
/** Seconds between two looks in play. */
const EVERY = 0.25;
/** Seconds after which a placement asked away and still there is asked again. */
const AGAIN = 1;
/** Frames a load is held at most for the actors to be listed and the flags read (the game lets go after 10 s). */
const TRIES = 240;

type Found = { readonly actor: string; readonly position: { x: number; y: number; z: number } };

/** Keeps `kept` there only while each says so (above). `who` names the mod in its log lines. The mod listens to the
 *  map loads, holds `state.write` (the loading screen), `actors.read`, `actors.remove` and `content.read`. */
export function keepPresence(who: string, kept: readonly Kept[]): void {
  if (!kept.length) return;
  // (each map's placements, read once a map: the ids kept there to their actor and place; null while being read)
  const maps = new Map<string, Map<string, Found> | null>();
  const told = new Set<string>();
  const once = (key: string, line: string): void => {
    if (told.has(key)) return;
    told.add(key);
    log.info(`${who}: ${line}`);
  };
  let here: Kept[] = [];
  let map: string | null = null;
  // (taken away this visit: the actor asked and when (s); one still listed a second later is asked again, as the game
  // drops a despawn it could not make, out of play. Those whose flag says they are back: at the next load)
  const gone = new Map<Kept, { readonly key: string; readonly at: number }>();
  const said = new Set<Kept>();
  let clock = 0;
  let hold: MapHold | null = null;
  let tries = 0;
  let wait = 0;

  const placements = (m: string): Map<string, Found> | null => {
    if (maps.has(m)) return maps.get(m)!;
    maps.set(m, null);
    const ids = new Set(kept.filter((k) => inGameMap(m, k.map)).map((k) => placementId(k.placement)));
    read.placements(m).then(
      (all) => {
        const found = new Map<string, Found>();
        for (const p of (all ?? []) as readonly { id: string; actor: string; position: readonly [number, number, number] }[]) {
          if (ids.has(p.id)) found.set(p.id, { actor: p.actor, position: { x: p.position[0], y: p.position[1], z: p.position[2] } });
        }
        maps.set(m, found);
      },
      (e: unknown) => {
        log.warn(`${who}: ${m}'s placements not read (its placements kept by a flag stay the game's): ${String(e)}`);
        maps.set(m, new Map());
      },
    );
    return null;
  };

  /** One look: each placement of this map that should not be there taken away. Answers whether every one is settled
   *  (its flag known, its placements read, its actor found or given up). */
  const look = (giveUp: boolean): boolean => {
    if (!map || !here.length) return true;
    const found = placements(map);
    if (!found) return false;
    let settled = true;
    for (const k of here) {
      const there = k.there();
      if (there === null) {
        settled = false;
        continue;
      }
      const g = gone.get(k);
      if (g) {
        if (there) once(`back ${k.what} ${map}`, `${k.what} is there again from the next load of ${map} (its flag set while it was away)`);
        if (there || clock - g.at < AGAIN || !actors.list({ key: g.key, limit: 1 }).length) continue;
        gone.delete(k);
      }
      if (there) continue;
      const id = placementId(k.placement);
      const p = found.get(id);
      if (!p) {
        once(`none ${k.what} ${map}`, `${k.what}: ${map} has no placement ${id}: nothing kept there (check its map and id)`);
        continue;
      }
      const a = actors.list({ file: p.actor, near: { position: p.position, within: AT }, nearest: true, limit: 1 })[0];
      if (!a) {
        if (giveUp) once(`lost ${k.what} ${map}`, `${k.what}: its actor (${p.actor}) is not at its place in ${map}: it stays as the game has it`);
        else settled = false;
        continue;
      }
      if (actors.despawn(a.actor, { fade: false })) {
        gone.set(k, { key: a.key, at: clock });
        if (!said.has(k)) log.info(`${who}: ${k.what} not there in ${map} (by its flag): ${p.actor} ${id} taken away`);
        said.add(k);
      } else settled = false;
    }
    return settled;
  };

  const release = (): void => {
    hold?.release();
    hold = null;
  };
  const arrive = (m: string | null, held: boolean): void => {
    release();
    map = m;
    here = kept.filter((k) => inGameMap(m, k.map));
    gone.clear();
    said.clear();
    tries = 0;
    wait = 0;
    if (!held || !here.length) return;
    try {
      hold = holdMap();
    } catch (e) {
      log.warn(`${who}: the loading screen not held for the placements kept by a flag: ${String(e)}`);
    }
    if (look(false)) release();
  };

  mapLoading.on(() => {
    release();
    map = null;
    here = [];
  });
  mapLoaded.on((e) => arrive(e.map, true));
  // (started in a map: no load is told for it)
  arrive(state().map ?? null, false);
  update.on((e) => {
    clock += e.dt;
    if (!here.length) return;
    if (hold) {
      tries++;
      if (look(tries >= TRIES) || tries >= TRIES) release();
      return;
    }
    wait -= e.dt;
    if (wait > 0) return;
    wait = EVERY;
    const mode = state().mode;
    if (mode !== "play" && mode !== "movie") return;
    look(true);
  });
}
