// The start submod's runtime: the events a new game of the campaign skips, handed to the game (longshot/rules' skips,
// under state.write) as the campaign starts, and the campaign's own beginning. A new game loads the start's map at once
// (its newGame, made by the maps' content) at the start's arrival, the game's opening opening it as a travel's arrival
// does (its arrival event hands Link his camera): once the playthrough is in play there, the campaign flag :start.begun
// says it began (shared/begun.ts, read by the systems that wait for it). A new game in another map (a Longshot that
// opens the map at the game's pick) is taken to the arrival with the game's travel first.
// A start may arrive in one of the game's own maps (version 2): the game's opening plays as the game has it, then its
// travel takes Link there. Its `age` is set first (the game's own age switch), and its `gives` given once Link is at
// the arrival (or, with none, once the playthrough is in play).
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
import player from "longshot/player";

import type { Item } from "../vendor/@longshot/campaign-lib@0.1.0/dist/items/item.js";
import { addRupees, giveItem } from "../vendor/@longshot/campaign-lib@0.1.0/dist/items/purse.js";

import { flagsKept, flagsReady, setFlag } from "../vendor/@longshot/campaign-lib@0.1.0/dist/flags/client.js";
import { firstMapGameName, inMap } from "../vendor/@longshot/campaign-lib@0.1.0/dist/maps/names.js";

import { BEGUN, begun } from "../vendor/@longshot/campaign-lib@0.1.0/dist/start/begun.js";
import { type Start, WAITS, beginsAnything, waitsOf } from "../vendor/@longshot/campaign-lib@0.1.0/dist/start/start.js";

/** A campaign map's game name (`emberfall` → `M…_Emberfall`), as the maps mod names it: the maps' own rule, from
 *  their shared code (`firstMapGameName`: a map joined to others is named by its group's first map, and the start's
 *  map is that first one). A start with an arrival asks for the maps mod (the reader refuses it without). */
export const mapName = firstMapGameName;

/** A game map's name without its age and variant (`KakarikoVillage_Adult_Alternative`: `KakarikoVillage`). */
const bare = (map: string): string => map.replace(/_(Alternative|MQ)$/, "").replace(/_(Child|Adult)$/, "");

/** One of the game's maps as the game's travel takes it (`world.travel`: a map `world.destinations()` lists): the name
 *  as written when a destination has it (`KakarikoVillage_Adult`, `InsideTheDekuTree`); a name without its age
 *  (`KakarikoVillage`) the destination's map of that place for `age` (Link's: the travel takes him in his age), else
 *  its other age's. A name no destination has stays as written (the travel says why it is not taken). */
export function gameTravelName(
  map: string,
  age: "child" | "adult" | null | undefined,
  destinations: readonly { readonly child: string | null; readonly adult: string | null }[],
): string {
  if (destinations.some((d) => d.child === map || d.adult === map)) return map;
  const own = (name: string | null): name is string => name !== null && bare(name) === map;
  const d = destinations.find((x) => own(x.child) || own(x.adult));
  if (!d) return map;
  const [first, second] = age === "adult" ? [d.adult, d.child] : [d.child, d.adult];
  return own(first) ? first : own(second) ? second : map;
}

/** The game's destinations (none in a Longshot without world.destinations: the names stay as written). */
function destinations(): readonly { readonly child: string | null; readonly adult: string | null }[] {
  if (!has("world.destinations")) return [];
  try {
    return world.destinations();
  } catch {
    return [];
  }
}

/** The arrival's map as the game names it to travel there: a campaign map's game name, or one of the game's maps as
 *  its travel takes it (a name without its age: the map of Link's age, `gameTravelName`). */
const travelName = (to: NonNullable<Start["arrive"]>): string =>
  to.game ? gameTravelName(to.map, state().age, destinations()) : mapName(to.map);

/** Whether the game's map Link is in (`state().map`) is the arrival's: a campaign map's game name, or one of the game's
 *  maps in either age's file. */
export const atArrival = (map: string | null | undefined, to: NonNullable<Start["arrive"]>): boolean =>
  to.game ? inMap(map ?? null, to.map) : map === mapName(to.map);

/** With no flags mod in the game nothing keeps `:start.begun`: the beginning is kept here, for the playthrough in
 *  play alone (forgotten at a load and on the title screen), so it happens once a playthrough loaded: again at each
 *  load. */
let begunHere = false;
let watched = false;

/** Whether the playthrough is past its beginning: the campaign flag where the flags mod keeps it, else what this
 *  sitting saw. */
function past(start: Start): boolean {
  if (flagsKept()) return begun(start);
  if (!watched) {
    watched = true;
    save.loaded.on(() => {
      begunHere = false;
    });
    log.info("start: no flags mod keeps the beginning: it plays again at each load");
  }
  if (state().mode === "title") begunHere = false;
  return begunHere;
}

/** The beginning marked: the campaign flag set (false: not kept yet, tried again), or kept here with no flags mod. */
function mark(): boolean {
  if (flagsKept()) return setFlag(BEGUN, 1);
  begunHere = true;
  return true;
}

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

/** Seconds a new playthrough's first load is held for its hour at most (the game lets a hold go after 10), in a start
 *  that names no other (`waits.hour`). */
export const HOUR_HOLD = WAITS.hour;

/** A new playthrough's hour set under its first load's screen: as a map loads in a playthrough not begun yet, the
 *  loading screen is held (game.holdMap); once the load is over and Link is in the start's map, the clock is set to the
 *  start's hour (game.setTime, quietly tried each frame) and the screen let go: the map fades in at that hour. Let go
 *  at once in another map, or after the start's `waits.hour` seconds if the clock is never set (setHour tries again as
 *  it begins). */
export function holdForHour(start: Start): void {
  const hour = start.hour;
  const hold = waitsOf(start).hour;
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
    if (past(start)) return;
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
    if (!atArrival(s.map, to)) return letGo();
    // (a saved playthrough loaded: its flags reach this mod's copy a few frames after the load began, so the hold taken
    // at mapLoading is let go here, its clock left as it was saved; until they are read nothing says whether it began:
    // the clock is left, and the hold let go after HOUR_HOLD)
    if (past(start)) return letGo();
    if (!flagsReady()) return waited >= hold ? letGo() : undefined;
    if (setTime(hour)) {
      log.info(`start: a new playthrough's clock set to ${hour} (under its first load)`);
      return letGo();
    }
    if (waited >= hold) {
      log.info(`start: the playthrough's hour (${hour}) not set under its first load: let go`);
      letGo();
    }
  });
}

/** Seconds of play (no load) before Link is taken to the beginning: the game's own new-game sequence (its opening's
 *  events, skipped, and the second load after them) is over by then. A start's own: `waits.begin`. */
export const BEGIN_AFTER = WAITS.begin;

/** Whether a frame is one Link may be taken to the campaign's beginning in: in play (not loading, not on the title
 *  screen, not in a movie), in a playthrough not taken there yet, after `played` seconds of play of BEGIN_AFTER. */
export const beginningDue = (
  s: { readonly mode: string; readonly loading: boolean },
  begun: boolean,
  played: number,
  after: number = BEGIN_AFTER,
): boolean => !begun && s.mode === "play" && !s.loading && played >= after;

/** What the beginning asks the game for, where a test stands in for the game's own: Link's age switched (the game's
 *  player.setAge), the start's gifts given (`give`). */
export type BeginHooks = {
  readonly setAge?: (age: "child" | "adult") => Promise<{ readonly done: boolean; readonly why?: string | null }>;
  readonly give?: (start: Start) => void;
};

/** Begin each new playthrough at the start's arrival, once: in the start's map (`here`, the campaign map Link is in)
 *  it is there already, the game's opening having opened the map there; else `go`, the maps system's way to a map's
 *  arrival (true once Link is there), takes him. One that fails is tried again after more play, `waits.tries` times, then said
 *  and left: the player is where the game put him (for that playthrough: another one, a load or a new game, is tried
 *  anew). It begins once the flag that says so is kept: while the playthrough's flags are not read (the first frames,
 *  a load's, a flags mod that does not answer) it waits, and nothing is said or set. */
export function startBeginning(
  start: Start,
  go: (map: string, arrival: string, within?: number, game?: boolean) => Promise<boolean>,
  here: () => string | undefined = () => undefined,
  campaign: readonly Item[] = [],
  hooks: BeginHooks = {},
): void {
  const makeAge = hooks.setAge ?? ((age) => player.setAge(age));
  const gifts = hooks.give ?? ((s: Start) => give(s, campaign));
  if (!beginsAnything(start)) return;
  const to = start.arrive;
  const { begin: BEGIN, tries: TRIES, arrive: WITHIN } = waitsOf(start);
  let busy = false;
  let played = 0;
  let tries = 0;
  let ageTries = 0;
  // (another playthrough: what was given up in the one before is tried again)
  save.loaded.on(() => {
    tries = 0;
    ageTries = 0;
  });
  const at = (where: string) => (to ? `${to.map}${to.start ? ` at ${to.start}` : ""}${where}` : where);
  /** The beginning marked, its hour set and its gifts given: once a playthrough (false: not kept yet, tried again). */
  const began = (where: string): boolean => {
    if (!mark()) return false;
    setHour(start);
    gifts(start);
    log.info(`start: a new playthrough begins${to ? ` in ${at(where)}` : ""}`);
    return true;
  };
  update.on((e) => {
    const s = state();
    if (s.mode !== "play" || s.loading) played = 0;
    else played += e.dt;
    if (busy || !flagsReady() || !beginningDue(s, past(start), played, BEGIN)) return;
    // (its age first: the game's own switch reloads the map, and the arrival is reached in that age)
    if (start.age && s.age && s.age !== start.age && ageTries < TRIES) {
      if (!has("player.setAge")) {
        ageTries = TRIES;
        log.warn(`start: this Longshot switches no age (player.setAge): Link begins ${s.age}`);
        return;
      }
      busy = true;
      ageTries += 1;
      void makeAge(start.age).then(
        (r) => {
          busy = false;
          played = 0;
          if (r.done) log.info(`start: Link made ${start.age} as the playthrough begins`);
          else
            log.warn(
              `start: Link not made ${start.age} (${r.why ?? "?"})${ageTries >= TRIES ? `: given up after ${TRIES} tries` : ""}`,
            );
        },
        (err: unknown) => {
          busy = false;
          ageTries = TRIES;
          log.warn(`start: Link not made ${start.age}: ${String(err)}`);
        },
      );
      return;
    }
    if (!to) {
      began("");
      return;
    }
    if (here() === to.map) {
      // (not kept: no playthrough to keep it in yet; tried again the next frame)
      began(" (opened there)");
      return;
    }
    if (tries >= TRIES) return;
    busy = true;
    tries += 1;
    void go(to.map, to.start, WITHIN, to.game === true).then(
      (there) => {
        busy = false;
        played = 0;
        if (there) {
          // (not kept: Link is in the start's map now, where the next frames set it)
          began("");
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

/** What a start gives as a playthrough begins (`gives`): each item granted (a campaign tier by the game name its item
 *  made), each rupee gift added; said in the log. */
export function give(start: Start, campaign: readonly Item[]): void {
  if (!start.gives.length) return;
  for (const g of start.gives) {
    try {
      if (g.item) giveItem(campaign, g.item, g.count);
      if (g.rupees) addRupees(g.rupees);
    } catch (e) {
      log.warn(`start: ${g.item ?? `${g.rupees} rupees`} not given: ${String(e)}`);
    }
  }
  log.info(
    `start: given as the playthrough begins: ${start.gives.map((g) => [g.item ? `${g.count} ${g.item}` : "", g.rupees ? `${g.rupees} rupees` : ""].filter(Boolean).join(" and ")).join(", ")}`,
  );
}

/** Seconds a travel to the beginning waits for its map before it is given up, in a start that names no other
 *  (`waits.arrive`). */
const ARRIVE_WITHIN = WAITS.arrive;

/** Link taken to a map's arrival through the game's own travel (its arrival there: his place, his facing, his
 *  camera): true once that map is in play. */
export async function travelTo(
  map: string,
  arrival: string,
  within: number = ARRIVE_WITHIN,
  game = false,
): Promise<boolean> {
  const to = { map, start: arrival, ...(game ? { game: true as const } : {}) };
  const name = travelName(to);
  const r = await world.travel(name, arrival ? { start: arrival } : {});
  if (!r.done) {
    log.warn(`start: ${map}:${arrival}: not taken (${r.why ?? "?"})`);
    return false;
  }
  return new Promise<boolean>((done) => {
    let waited = 0;
    const sub = update.on((e) => {
      const s = state();
      waited += e.dt;
      const there = atArrival(s.map, to) && s.mode === "play" && !s.loading;
      if (!there && waited < within) return;
      sub.off();
      done(there);
    });
  });
}

/** The campaign map Link is in, when it is the start's (the game names it by its maps submod's word). */
export const hereIn = (start: Start) => (): string | undefined =>
  start.arrive && atArrival(state().map, start.arrive) ? start.arrive.map : undefined;
