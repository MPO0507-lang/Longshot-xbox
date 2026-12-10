// The start submod's runtime: the events a new game of the campaign skips, handed to the game (longshot/rules' skips,
// under state.write) as the campaign starts, and the campaign's own beginning. A new game loads the start's map at once
// (its newGame, made by the maps' content) at the start's arrival, the game's opening opening it as a travel's arrival
// does (its arrival event hands Link his camera): once the playthrough is in play there, the campaign flag :start.begun
// says it began (shared/begun.ts, read by the systems that wait for it). A new game in another map (a Longshot that
// opens the map at the game's pick) is taken to the arrival with the game's travel first.
// The campaign runs only while it is the story played, so the original story keeps its opening and its Kokiri Forest.
// Each skip is taken back when the campaign stops. A new playthrough's first load in the start's map is held (the game's
// loading screen, game.holdMap) until its clock is at the start's hour, so it fades in at that hour, not the game's
// night first.

import { type MapHold, has } from "longshot";
import { holdMap, mapLoading, setTime, state, update } from "longshot/game";
import * as log from "longshot/log";
import { skips } from "longshot/rules";
import { save } from "longshot/storage";
import world from "longshot/world";

import { word } from "../vendor/@longshot/campaign-lib@0.1.0/dist/data/names.js";
import { MODS } from "../vendor/@longshot/campaign-lib@0.1.0/dist/data/mods.js";
import { flagsReady, setFlag } from "../vendor/@longshot/campaign-lib@0.1.0/dist/flags/client.js";

import { BEGUN, begun } from "../vendor/@longshot/campaign-lib@0.1.0/dist/start/begun.js";
import type { Start } from "@longshot/campaign-lib/start/start";

/** The maps submod: it makes the campaign's maps, each named by its word. */
export const MAPS_MOD = MODS.maps;

/** A campaign map's game name (`emberfall` → `M…_Emberfall`): the maps submod's word and the map id's words joined,
 *  each capitalised. A map joined to others is named by its group's first map: the start's map is that first one.
 *  (the maps submod's mapGameName for a group's first map: not imported, as it reads the maps' places, which only
 *  the maps submod and the campaign fill, and the maps read where the game begins from the start's file) */
export const mapName = (id: string): string =>
  `${word(MAPS_MOD)}_${id.split("-").map((w) => w.charAt(0).toUpperCase() + w.slice(1)).join("")}`;

/** The start's skips handed to the game. */
export function applyStart(start: Start): void {
  for (const event of start.skip) skips.add({ event });
  if (start.skip.length) log.info(`start: a new game skips ${start.skip.join(", ")}`);
}

/** The game's clock set to the start's hour (`hour`), once, as a new playthrough begins: through Longshot's
 *  `game.setTime` (the game's own ExecuteWmSetTime), where this game build has it; else said and left (the game's
 *  hour). True once set. */
export function setHour(start: Start): boolean {
  const hour = start.hour;
  if (hour === undefined) return false;
  // (set already under the first load's screen: holdForHour)
  if (atHour(state().timeOfDay ?? undefined, hour)) return true;
  if (!has("game.setTime")) {
    log.info(`start: the playthrough's hour (${hour}) waits for Longshot's game.setTime: the game's hour stands`);
    return false;
  }
  // (false out of play: the title, a load, a movie; the next try is the start's next frame)
  if (!setTime(hour)) {
    log.info(`start: the playthrough's hour (${hour}) not set: the game is not in play`);
    return false;
  }
  log.info(`start: a new playthrough's clock set to ${hour}`);
  return true;
}

/** Whether the clock reads `hour`, within half an hour either way (round midnight). */
export const atHour = (now: number | undefined, hour: number): boolean =>
  now !== undefined && Math.abs(((now - hour + 36) % 24) - 12) < 0.5;

/** Seconds a new playthrough's first load is held for its hour at most (the game lets a hold go after 10). */
export const HOUR_HOLD = 4;

/** A new playthrough's hour set under its first load's screen: as a map loads in a playthrough not begun yet, the
 *  loading screen is held (game.holdMap); once the load is over and Link is in the start's map, the clock is set to the
 *  start's hour (game.setTime, quietly tried each frame) and the screen let go: the map fades in at that hour. Let go
 *  at once in another map, or after HOUR_HOLD seconds if the clock is never set (setHour tries again as it begins). */
export function holdForHour(start: Start): void {
  const hour = start.hour;
  const to = start.arrive;
  if (hour === undefined || !to || !has("game.setTime") || !has("game.holdMap")) return;
  let held: MapHold | null = null;
  let waited = 0;
  const letGo = () => {
    held?.release();
    held = null;
  };
  mapLoading.on(() => {
    letGo();
    if (begun(start)) return;
    try {
      held = holdMap();
      waited = 0;
    } catch (e: unknown) {
      log.warn(`start: the first load's screen not held for the hour: ${String(e)}`);
    }
  });
  update.on((e) => {
    if (!held) return;
    const s = state();
    if (s.loading || s.mode === "loading" || s.mode === "title") return;
    waited += e.dt;
    if (s.map !== mapName(to.map)) return letGo();
    // (a saved playthrough loaded: its flags reach this mod's copy a few frames after the load began, so the hold taken
    // at mapLoading is let go here, its clock left as it was saved; until they are read nothing says whether it began:
    // the clock is left, and the hold let go after HOUR_HOLD)
    if (begun(start)) return letGo();
    if (!flagsReady()) return waited >= HOUR_HOLD ? letGo() : undefined;
    if (setTime(hour)) {
      log.info(`start: a new playthrough's clock set to ${hour} (under its first load)`);
      return letGo();
    }
    if (waited >= HOUR_HOLD) {
      log.info(`start: the playthrough's hour (${hour}) not set under its first load: let go`);
      letGo();
    }
  });
}

/** Seconds of play (no load) before Link is taken to the beginning: the game's own new-game sequence (its opening's
 *  events, skipped, and the second load after them) is over by then. */
export const BEGIN_AFTER = 2;

/** Tries before the beginning is given up (each after another BEGIN_AFTER of play). */
const TRIES = 5;

/** Whether a frame is one Link may be taken to the campaign's beginning in: in play (not loading, not on the title
 *  screen, not in a movie), in a playthrough not taken there yet, after `played` seconds of play of BEGIN_AFTER. */
export const beginningDue = (s: { readonly mode: string; readonly loading: boolean }, begun: boolean, played: number): boolean =>
  !begun && s.mode === "play" && !s.loading && played >= BEGIN_AFTER;

/** Begin each new playthrough at the start's arrival, once: in the start's map (`here`, the campaign map Link is in)
 *  it is there already, the game's opening having opened the map there; else `go`, the maps system's way to a map's
 *  arrival (true once Link is there), takes him. One that fails is tried again after more play, TRIES times, then said
 *  and left: the player is where the game put him (for that playthrough: another one, a load or a new game, is tried
 *  anew). It begins once the flag that says so is kept: while the playthrough's flags are not read (the first frames,
 *  a load's, a flags mod that does not answer) it waits, and nothing is said or set. */
export function startBeginning(
  start: Start,
  go: (map: string, arrival: string) => Promise<boolean>,
  here: () => string | undefined = () => undefined,
): void {
  const to = start.arrive;
  if (!to) return;
  let busy = false;
  let played = 0;
  let tries = 0;
  // (another playthrough: what was given up in the one before is tried again)
  save.loaded.on(() => {
    tries = 0;
  });
  update.on((e) => {
    const s = state();
    if (s.mode !== "play" || s.loading) played = 0;
    else played += e.dt;
    if (busy || !flagsReady() || !beginningDue(s, begun(start), played)) return;
    if (here() === to.map) {
      // (not kept: no playthrough to keep it in yet; tried again the next frame)
      if (!setFlag(BEGUN, 1)) return;
      setHour(start);
      log.info(`start: a new playthrough begins in ${to.map} at ${to.start} (opened there)`);
      return;
    }
    if (tries >= TRIES) return;
    busy = true;
    tries += 1;
    void go(to.map, to.start).then(
      (there) => {
        busy = false;
        played = 0;
        if (there) {
          // (not kept: Link is in the start's map now, where the next frames set it)
          if (!setFlag(BEGUN, 1)) return;
          setHour(start);
          log.info(`start: a new playthrough begins in ${to.map} at ${to.start}`);
        } else if (tries >= TRIES) {
          log.warn(`start: ${to.map}:${to.start}: not reached in ${TRIES} tries: Link stays where the game began`);
        }
      },
      (err: unknown) => {
        // (refused outright, as a map the campaign did not make: given up for this playthrough)
        busy = false;
        tries = TRIES;
        log.warn(`start: ${to.map}:${to.start}: ${String(err)}`);
      },
    );
  });
}

/** Seconds a travel to the beginning waits for its map before it is given up. */
const ARRIVE_WITHIN = 30;

/** Link taken to a map's arrival through the game's own travel (its arrival there: his place, his facing, his
 *  camera): true once that map is in play. */
export async function travelTo(map: string, arrival: string): Promise<boolean> {
  const name = mapName(map);
  const r = await world.travel(name, { start: arrival });
  if (!r.done) {
    log.warn(`start: ${map}:${arrival}: not taken (${r.why ?? "?"})`);
    return false;
  }
  return new Promise<boolean>((done) => {
    let waited = 0;
    const sub = update.on((e) => {
      const s = state();
      waited += e.dt;
      const there = s.map === name && s.mode === "play" && !s.loading;
      if (!there && waited < ARRIVE_WITHIN) return;
      sub.off();
      done(there);
    });
  });
}

/** The campaign map Link is in, when it is the start's (the game names it by its maps submod's word). */
export const hereIn = (start: Start) => (): string | undefined =>
  start.arrive && state().map === mapName(start.arrive.map) ? start.arrive.map : undefined;
