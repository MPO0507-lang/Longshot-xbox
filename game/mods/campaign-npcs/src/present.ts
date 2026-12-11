// The NPCs in the campaign's own maps that the game's schedules cannot say yet: an NPC whose day there is plain is
// placed in the map with its day as the game's schedule (declare.ts, the package's npcs/catalog.ts `scheduledIn`) and kept by the
// game, as its own villagers; for one held by a flag (the story's states, a hider's spots), posed, or walking out, while
// Link is in its map, each NPC whose day has it there at this hour is spawned (its content copy, `:<id>`, actors.spawn) at its
// place, facing its way (a walk: its path's first point), and removed when the hour takes it elsewhere; the game
// removes it with the map. Positions are the map's own (its scene's metres), lifted as the map is and moved to its
// place among the maps it is joined to (the maps submod's places: shared/present.ts `spotNow`). One whose action there
// has a `pose` holds it: played on its body, the game's own plays of its body cancelled for it
// (actors.setAnimationRules), played again whenever its body is found in another state. One whose day moves it on
// while Link is there walks to its next place, as the game's characters walk their schedules (walks.ts: the game's
// path, its look's own walk); one whose place is a `walk` path walks it round; one leaving the map by its action's
// `out` walks there, then is gone. A map's loading screen is held (game.holdMap) until the NPCs it has at that hour are
// spawned, faced and doing their action there, so none pops in once the player sees the map.

import {
  animSlots,
  animation,
  list,
  play,
  remove,
  removed,
  setAnimationRules,
  setAnimRate,
  setPosition,
  setRotation,
  setVisible,
  spawn,
  spawned,
  stopAnimation,
} from "longshot/actors";
import player from "longshot/player";
import { holdMap, mapLoading, state as gameState, update } from "longshot/game";
import type { MapHold } from "longshot";
import * as log from "longshot/log";

import { nextFrame } from "../vendor/@longshot/campaign-lib@0.1.0/dist/data/frames.js";
import { onReactingChanged, reactingKeys, reactingNow } from "./react.ts";
import { type Action, type Npc, actionAt } from "../vendor/@longshot/campaign-lib@0.1.0/dist/npcs/npc.js";
import { scheduledIn } from "../vendor/@longshot/campaign-lib@0.1.0/dist/npcs/catalog.js";
import { copyGameName } from "../vendor/@longshot/campaign-lib@0.1.0/dist/npcs/names.js";
import { ARRIVED, type Spot, spotNow } from "../vendor/@longshot/campaign-lib@0.1.0/dist/npcs/present.js";
import { placed, walkPathOf } from "../vendor/@longshot/campaign-lib@0.1.0/dist/maps/places.js";
import { campaignMap, inMap } from "../vendor/@longshot/campaign-lib@0.1.0/dist/maps/names.js";
import { wayIn, wayOut } from "../vendor/@longshot/campaign-lib@0.1.0/dist/maps/ways.js";
import { nearestWaypoint } from "../vendor/@longshot/campaign-lib@0.1.0/dist/npcs/walk.js";
import { type Then, type Walking, lacks, nextLeg, step, walkTo } from "./walks.ts";

type V = { x: number; y: number; z: number };

/** An NPC spawned where Link is: its key in the actors' list once the game made it (null while the game keeps it asleep,
 *  far from Link), the key its spawn answered (to remove it by), its actor file once known. (Another mod finds it by
 *  its copy's name: shared/present.ts `presentNow`.) */
type Present = {
  readonly npc: Npc;
  at: V;
  pose?: string;
  /** Its pose's speed (0: held at its first frame). */
  rate?: number;
  /** A face animation it holds. */
  expression?: string;
  /** The action of its day it is at, or walking to. */
  action: Action;
  /** Its facing once there. */
  yaw: number;
  /** Its walk on, if it walks now. */
  walk: Walking | null;
  key: string | null;
  own: string | null;
  file?: string;
  asleep?: number;
  /** Where its day moved it while the game kept it asleep: gone to as it wakes (walked there, never made again there). */
  next?: Spot;
  /** The map its day took it to while the game kept it asleep (drawn, not updated): it walks out toward it as it wakes,
   *  never taken away where it stands. */
  leaving?: string;
};

/** Seconds between looks at who should be here (an NPC moves on by the hour). */
const EVERY = 0.5;
/** How near its place Link comes before an NPC the game took away is spawned there again (metres, in space: the grotto
 *  lies under the town). The game takes a character's copy once Link is some 15 to 20 m from it (seen in Emberfall:
 *  the courier 17 m away, the kids' grotto home under the town), as it does a spawn made farther: under that. */
export const RESPAWN_NEAR = 12;
/** How many times in one visit of its map an NPC is lost while Link is near (taken by the game or not made): a place
 *  the game never keeps. Then it is left until the map loads again: asking on and on wears the game's spawning out
 *  (seen: every spawn given up after such a loop). Taken while Link is away is the game's way, not counted. */
export const RESPAWN_TRIES = 3;
/** How near its place Link comes before an NPC asleep is waited for to wake (metres): the game wakes a character's copy
 *  as he comes within some 4 to 8 m (seen in Emberfall), and draws it meanwhile. */
export const WAKE_NEAR = 4;
/** Looks (EVERY) an asleep NPC is given to wake once Link is that near, before it is taken as gone and made again. */
const WAKE_LOOKS = 10;

/** The most rules `actors.setAnimationRules` keeps for one mod. */
const RULES_MAX = 16;
let rulesSaid = false;

/** The posed NPCs' rules: the game's plays of each one's body cancelled (one rule an NPC, the mod's whole list set
 *  again at each change), and of those reacting to an item shown (react.ts), body and face, in any map. Answers the
 *  keys ruled now. */
function rule(present: Iterable<Present>, was: string): string {
  const all = [...present].filter((p) => p.key);
  // (a walker's body plays its move: the game's own plays of it held off, but while a talk or a scene stops it)
  const walking = paused ? [] : all.filter((p) => p.walk);
  const reacting = reactingKeys();
  const keyed = new Map<string, { key: string; slot: number; cancel: boolean }>();
  for (const r of [
    ...all.filter((p) => p.pose && !p.walk).map((p) => ({ key: p.key!, slot: animSlots.body, cancel: true })),
    ...walking.map((p) => ({ key: p.key!, slot: animSlots.body, cancel: true })),
    ...all.filter((p) => p.expression).map((p) => ({ key: p.key!, slot: animSlots.face, cancel: true })),
    ...reacting.flatMap((key) => [animSlots.body, animSlots.face].map((slot) => ({ key, slot, cancel: true }))),
  ])
    keyed.set(`${r.key}:${r.slot}`, r);
  const rules = [...keyed.values()].sort((a, b) => (a.key + a.slot < b.key + b.slot ? -1 : 1));
  const now = rules.map((r) => `${r.key}:${r.slot}`).join(",");
  if (now === was) return was;
  // (the API keeps 16 rules a mod: past them an NPC's pose, face or walk is the game's to play over; said once)
  if (rules.length > RULES_MAX && !rulesSaid) {
    rulesSaid = true;
    log.warn(
      `npcs: ${rules.length} animation rules wanted, ${RULES_MAX} kept (actors.setAnimationRules' most): the NPCs past them are not held in their pose, face or walk`,
    );
  }
  try {
    setAnimationRules(rules.slice(0, RULES_MAX));
  } catch (e) {
    log.warn(`npcs: poses not held: ${String(e)}`);
  }
  return now;
}

/** A posed NPC's body put back in its pose when it is in another state (at its speed), and its face in its expression. */
function hold(p: Present): void {
  if ((!p.pose && !p.expression) || !p.key || p.walk || reactingNow(p.key)) return;
  try {
    const actor = list({ key: p.key })[0]?.actor;
    if (!actor) return;
    const now = animation(actor);
    if (p.pose && now?.[animSlots.body]?.name !== p.pose) {
      play(actor, animSlots.body, p.pose, { blend: 0, ...(p.rate !== undefined ? { rate: p.rate } : {}) });
      if (p.rate !== undefined) setAnimRate(actor, animSlots.body, p.rate);
    }
    if (p.expression && now?.[animSlots.face]?.name !== p.expression) play(actor, animSlots.face, p.expression);
  } catch (e) {
    log.warn(`npcs: ${p.npc.id}'s ${p.pose ?? ""} ${p.expression ?? ""}: ${String(e)}`);
  }
}

/** The drawn paths an NPC's day names that its map does not draw: said once each. */
const unknownPaths = new Set<string>();

/** Whether a talk, a scene or the menu stops the walkers now (the rules let the game's own plays of their bodies through). */
let paused = false;

/** An NPC's body given back to the game once it stands (its move's state removed: `stopAnimation`). */
function still(key: string, id: string): void {
  const actor = list({ key })[0]?.actor;
  if (!actor) return;
  try {
    stopAnimation(actor, animSlots.body);
  } catch (e) {
    log.warn(`npcs: ${id}'s walk not stopped: ${String(e)}`);
  }
}

/** An NPC's action's own animation at its place (`animation`, its look's state), played once the game lists it, as
 *  the game's schedules play theirs at a place: not held, the game's behaviour its own after it. `play` answering false
 *  (outside play: a menu, a scene; or the actor not animated that frame) is asked again the next frame: while the game
 *  is out of play without counting, in play up to REFUSALS frames. A state its look has not (thrown), or refused on
 *  and on in play, is said once. `still`: whether it is still that NPC's action there (else nothing more is asked). */
const notDone = new Set<string>();
const REFUSALS = 30;
/** Frames an animation is asked again for while the game is out of play (a long scene): a minute. */
const OUT_OF_PLAY = 3600;
export function doing(
  key: string,
  name: string,
  id: string,
  still: () => boolean = () => true,
  tries = 0,
  refused = 0,
): void {
  if (!still()) return;
  const again = (t: number, r: number) => void nextFrame().then(() => doing(key, name, id, still, t, r));
  const actor = list({ key })[0]?.actor;
  if (!actor) {
    if (tries < 30) again(tries + 1, refused);
    return;
  }
  let why: string | null = null;
  try {
    if (!play(actor, animSlots.body, name)) {
      const inPlay = gameState().mode === "play";
      if (inPlay ? refused + 1 < REFUSALS : tries < OUT_OF_PLAY)
        return again(tries + 1, inPlay ? refused + 1 : refused);
      why = "not played";
    }
  } catch (e) {
    why = String(e);
  }
  if (why === null) return;
  if (!notDone.has(`${id}/${name}`)) log.warn(`npcs: ${id}'s ${name}: ${why}`);
  notDone.add(`${id}/${name}`);
}

/** An NPC turned to its facing (degrees about y), once the game lists it (a frame after its spawn, or a few). */
function face(key: string, yaw: number, tries = 0): void {
  const actor = list({ key })[0]?.actor;
  if (!actor) {
    if (tries < 30) void nextFrame().then(() => face(key, yaw, tries + 1));
    return;
  }
  try {
    setRotation(actor, { yaw, pitch: 0, roll: 0 });
  } catch (e) {
    log.warn(`npcs: ${key} not turned to ${yaw}: ${String(e)}`);
  }
}

/** An unseen NPC's body hidden, once the game lists it and takes the write (a frame after its spawn, or a few). */
function unsee(key: string, id: string, tries = 0): void {
  const actor = list({ key })[0]?.actor;
  let done = false;
  try {
    done = !!actor && setVisible(actor, false);
  } catch (e) {
    log.warn(`npcs: ${id} not hidden: ${String(e)}`);
    return;
  }
  if (done) log.info(`npcs: ${id} unseen`);
  else if (tries < 60) void nextFrame().then(() => unsee(key, id, tries + 1));
  else log.warn(`npcs: ${id}'s body could not be hidden`);
}

/** The runtime started: `here()` the NPCs spawned in Link's map now (another mod's: shared/present.ts `presentNow`).
 *  `ready()`: whether the playthrough is where it stays (a new one is taken to the start's arrival once it is in play, a second load of the map: NPCs spawned before
 *  it would be spawned twice). `copyType`: a copy as `actors.spawn` names it, this mod's own content (`:<id>`; a test
 *  running the runtime from outside the mod names it in full). */
export function startCampaignNpcs(
  npcs: readonly Npc[],
  ready: () => boolean = () => true,
  copyType: (copy: string) => string = (copy) => `:${copy}`,
): { here(): readonly Present[] } {
  const present = new Map<string, Present>();
  // (the NPCs the game took away itself or gave up: spawned again once Link comes near their place from away, a few
  // times a visit of the map)
  const lost = new Map<string, { at: V; away: boolean }>();
  const tries = new Map<string, number>();
  const linkNear = (at: V): boolean => {
    const l = player.state()?.position;
    return !!l && Math.hypot(l.x - at.x, l.y - at.y, l.z - at.z) <= RESPAWN_NEAR;
  };
  const lose = (id: string, at: V, failed: boolean): void => {
    const near = linkNear(at);
    if (failed || near) tries.set(id, (tries.get(id) ?? 0) + 1);
    lost.set(id, { at, away: !near });
  };
  let wait = 0;
  let held: MapHold | null = null;
  const holdScreen = (): MapHold | null => {
    try {
      return holdMap();
    } catch (e: unknown) {
      log.warn(`npcs: the loading screen not held: ${String(e)}`);
      return null;
    }
  };
  // (the first look's spawns of a load: the screen let go once each is in, faced and doing its action there)
  let spawning: Promise<unknown>[] = [];
  const letGo = (): void => {
    const h = held;
    held = null;
    if (!h) return;
    const all = spawning;
    spawning = [];
    // (let go whatever became of the spawns: one that failed never keeps the screen up)
    void Promise.allSettled(all)
      .then(() => nextFrame())
      .then(() => h.release());
  };
  /** Each NPC's action at the last look while Link stayed in this map: one whose day takes it here from another map
   *  while Link watches walks in from the way it came (never made at its place). */
  const prev = new Map<string, Action>();
  const moveOf = (npc: Npc, a: Action) => npc.moves?.[a.gait];
  const here = (key: string, or: V): V => {
    const p = list({ key })[0]?.position;
    return p ? { x: p.x, y: p.y, z: p.z } : or;
  };
  /** A walk begun on `p` (its walk replaced): `still` while it is its walk. */
  const begin = (p: Present, from: V, to: V, then: Then, via?: readonly V[]): void => {
    const move = moveOf(p.npc, p.action);
    if (!move) return;
    const w: Walking = walkTo(from, to, move, then, () => p.walk === w, via, p.npc.look);
    p.walk = w;
    ruled = rule(present.values(), ruled);
  };
  /** A round joined from `from`: to its nearest waypoint first. */
  const round = (p: Present, from: V, r: NonNullable<Spot["round"]>): void => {
    const i = nearestWaypoint(r.points, from);
    // (onto the round and along it: straight, between its drawn points)
    begin(p, from, r.points[i], { kind: "round", points: r.points, closed: r.closed, i, dir: 1 }, []);
  };
  /** Its day moved it on while it is here: it walks to its new place (or joins its round). */
  /** Its day takes it to the map `to`: it walks out by its way toward that map (its action's `out`, else the map's exit
   *  or seam to it), then is gone. */
  const walkOut = (p: Present, to: string) => {
    if (!p.key) return;
    const out = p.action.out ? placed(p.action.map, p.action.out) : wayOut(p.action.map, to);
    if (!out) return;
    log.info(`npcs: ${p.npc.id} walks out of the map, toward ${to}`);
    begin(p, here(p.key, p.at), { x: out[0], y: out[1], z: out[2] }, { kind: "leave" });
  };
  const walkOn = (p: Present, spot: Spot): void => {
    const from = here(p.key!, p.at);
    Object.assign(p, {
      at: spot.at,
      yaw: spot.yaw,
      pose: spot.pose,
      rate: spot.rate,
      expression: spot.expression,
      action: spot.action,
    });
    log.info(
      `npcs: ${p.npc.id} ${spot.round ? "walks its round" : "walks to its next place"}${spot.action.id ? ` (${spot.action.id})` : ""}`,
    );
    if (spot.round) round(p, from, spot.round);
    else begin(p, from, spot.at, { kind: "stand" }, spot.via);
  };
  /** Its day moved it on with no way to walk there (an unseen one; or the same place, what it does there changed): the
   *  same actor, never made again. Its pose, face and animation changed where it stands; an unseen one put at its new
   *  place (nothing seen moves); a visible one stays where it is (checkMoves wants a move for any other: never a jump). */
  const settle = (p: Present, spot: Spot): void => {
    const from = here(p.key!, p.at);
    const away = Math.hypot(from.x - spot.at.x, from.z - spot.at.z) > ARRIVED;
    const stays = away && !p.npc.unseen;
    // (its place is the new one even when it stays: asked once, not again each look)
    Object.assign(p, {
      at: spot.at,
      yaw: spot.yaw,
      pose: spot.pose,
      rate: spot.rate,
      expression: spot.expression,
      action: spot.action,
      walk: null,
    });
    if (stays)
      log.warn(`npcs: ${p.npc.id} has no move to its next place (${spot.action.id ?? "?"}): it stays where it is`);
    const actor = list({ key: p.key! })[0]?.actor;
    if (away && p.npc.unseen && actor) {
      try {
        setPosition(actor, spot.at);
      } catch (e) {
        log.warn(`npcs: ${p.npc.id} not moved to its next place: ${String(e)}`);
      }
    }
    face(p.key!, spot.yaw);
    log.info(
      `npcs: ${p.npc.id} ${away && p.npc.unseen ? "moved unseen" : "changes what it does in place"}${spot.action.id ? ` (${spot.action.id})` : ""}`,
    );
    ruled = rule(present.values(), ruled);
    if (!p.pose && "go" in spot.action && spot.action.animation) {
      const key = p.key!;
      doing(key, spot.action.animation, p.npc.id, () => p.key === key && p.action === spot.action && !p.walk);
    }
    hold(p);
  };
  /** At the end of its way: on round, gone out of the map, or standing at its place. */
  const arrive = (id: string, p: Present): void => {
    const t = p.walk!.then;
    if (t.kind === "round" && !lacks(p.walk!.move, p.npc.look)) {
      const leg = nextLeg(t);
      begin(p, leg.from, leg.to, leg.then, []);
      return;
    }
    if (t.kind === "leave") {
      // (out of the map: gone, walked or not)
      if (p.own) remove(p.own);
      present.delete(id);
      log.info(`npcs: ${id} left the map`);
    } else {
      p.walk = null;
      if (p.key) face(p.key, p.yaw);
      log.info(`npcs: ${id} at its place`);
      // (its action's own animation once there, as the game's schedules play theirs at a place: not held, the game's
      // behaviour its own after it; a pose is held. None: its move's state taken off its body, the game's behaviour
      // playing its own standing again; else the walk's state stays on, its own motion carrying it on past its place:
      // Bolder on the mine's terrace, 2026-12-08)
      if (p.key && !p.pose && "go" in p.action && p.action.animation) {
        const key = p.key;
        const action = p.action;
        doing(key, p.action.animation, id, () => p.key === key && p.action === action && !p.walk);
      } else if (p.key && !p.pose) still(p.key, id);
      hold(p);
    }
    ruled = rule(present.values(), ruled);
  };
  // (each frame: the walkers moved on; held where they are while the game is not in play: a talk, a scene, the menu)
  update.on((e) => {
    const s = gameState();
    const stop = s.mode !== "play" || s.loading;
    if (stop !== paused) {
      paused = stop;
      ruled = rule(present.values(), ruled);
    }
    if (stop) return;
    const dt = Math.min(0.1, Math.max(0, e.dt));
    // (one reacting to an item shown stands and reacts, as a talk stops it: its walk goes on once it is done)
    for (const [id, p] of [...present])
      if (p.walk && p.key && !reactingNow(p.key) && step(p.key, p.walk, dt)) arrive(id, p);
  });
  // (the game stops updating a character's copy some 15 to 20 m from Link: the list says it removed, and lists it
  // again under a new key when it wakes as he comes back; kept meanwhile, asleep)
  removed.on((e) => {
    for (const p of present.values()) {
      if (p.key !== e.key) continue;
      p.key = null;
      // (the event's file is empty when the game could not read it: the one known is kept, to match it as it wakes)
      p.file = e.file || p.file;
      p.asleep = 0;
      log.info(`npcs: ${p.npc.id} asleep (${p.file ?? "its file unknown"})`);
      ruled = rule(present.values(), ruled);
    }
  });
  spawned.on((e) => {
    for (const p of present.values()) {
      if (p.key !== null || p.asleep === undefined || !p.file || e.file !== p.file) continue;
      p.key = e.key;
      p.asleep = undefined;
      log.info(`npcs: ${p.npc.id} awake`);
      // (woken under a new key: a new body, shown again)
      if (p.npc.unseen) unsee(e.key, p.npc.id);
      ruled = rule(present.values(), ruled);
      // (its day moved it on while it slept: it goes there now, the same actor; or out of the map)
      const next = p.next;
      p.next = undefined;
      const leaving = p.leaving;
      p.leaving = undefined;
      if (leaving) walkOut(p, leaving);
      else if (next && moveOf(p.npc, next.action) && !p.npc.unseen) walkOn(p, next);
      else if (next) settle(p, next);
    }
  });
  let ruled = "";
  // (an NPC reacting to an item shown, or done reacting: the rules set again at once, the pose put back)
  onReactingChanged(() => {
    ruled = rule(present.values(), ruled);
    for (const p of present.values()) hold(p);
  });
  // (the game takes its map's actors with it; asked anyway, as a test's fake game keeps them)
  mapLoading.on(() => {
    for (const p of present.values()) if (p.own) remove(p.own);
    present.clear();
    prev.clear();
    lost.clear();
    tries.clear();
    ruled = rule([], ruled);
    // (the loading screen kept up until this map's NPCs are in it: let go once the first look's spawns are in; the
    // game lets it go after 10 s at most)
    held?.release();
    held = holdScreen();
    wait = 0;
  });
  update.on((e) => {
    const s = gameState();
    // (a look each half second; a held load's first at once, the frame its load is over: no game time passes under
    // an event or the scene's pause)
    if (held && !s.loading && s.mode !== "loading") wait = 0;
    wait -= e.dt;
    if (wait > 0) return;
    wait = EVERY;
    // (in play; and once a held load is over, also under its arrival's event or pause: a map entered by an entrance
    // plays the game's walk-in first and its screen goes with it, so the map's NPCs are placed before it shows)
    if (s.loading || s.mode === "loading" || (s.mode !== "play" && !held)) return;
    // (the campaign not begun: no NPC of its to place, the screen let go)
    if (!ready()) return letGo();
    const hour = s.timeOfDay ?? 12;
    for (const npc of npcs) {
      // (null: no action of its day holds now, so it is nowhere: one here goes, taken away)
      const a = actionAt(npc, hour);
      const before = prev.get(npc.id);
      if (a) prev.set(npc.id, a);
      else prev.delete(npc.id);
      // (placed in its map with its schedule: the game's own, nothing spawned. One this runtime spawned here, whose
      // day has moved it on to such a map, still goes: walked out or taken away below, as for any other map)
      const scheduled = !!a && campaignMap(a.map) && scheduledIn(npc, a.map);
      if (scheduled && !present.has(npc.id)) continue;
      const spot = scheduled ? null : spotNow(npc, hour, s.map);
      if (
        !spot &&
        a &&
        "path" in a &&
        inMap(s.map, a.map) &&
        !walkPathOf(a.map, a.path) &&
        !unknownPaths.has(`${a.map}/${a.path}`)
      ) {
        unknownPaths.add(`${a.map}/${a.path}`);
        log.warn(`npcs: ${npc.id}: ${a.map} draws no path ${a.path} (its empties walk = "${a.path}/<k>"): not there`);
      }
      const was = present.get(npc.id);
      const same =
        was &&
        spot &&
        was.at.x === spot.at.x &&
        was.at.y === spot.at.y &&
        was.at.z === spot.at.z &&
        was.pose === spot.pose &&
        was.rate === spot.rate &&
        was.expression === spot.expression &&
        was.action === spot.action;
      if (same && was.asleep !== undefined) {
        // (asleep: given a few looks to wake once Link is near, then taken as gone: made again, a few times a visit)
        const l = player.state()?.position;
        const near = !!l && Math.hypot(l.x - was.at.x, l.y - was.at.y, l.z - was.at.z) <= WAKE_NEAR;
        if (!near || ++was.asleep < WAKE_LOOKS) continue;
        if (was.own) remove(was.own);
        present.delete(npc.id);
        const n = (tries.get(npc.id) ?? 0) + 1;
        tries.set(npc.id, n);
        if (n > RESPAWN_TRIES) {
          lost.set(npc.id, { at: was.at, away: false });
          continue;
        }
        log.info(`npcs: ${npc.id} taken away by the game: made again`);
      } else if (same && was.key && was.walk?.then.kind === "leave") {
        // (on its way out, its day brought back to the place it left: it walks back there, the same actor)
        if (moveOf(npc, spot.action) && !npc.unseen) walkOn(was, spot);
        else settle(was, spot);
        continue;
      } else if (same) {
        hold(was);
        continue;
      } else if (was?.walk?.then.kind === "leave" && !spot) {
        // (on its way out of the map: it goes. Its day bringing it back here before it is gone, it walks back to its
        // place, the same actor, below)
        continue;
      } else if (was?.key && spot && moveOf(npc, spot.action) && !npc.unseen) {
        walkOn(was, spot);
        continue;
      } else if (was?.key && spot) {
        // (no move there, or unseen: the same actor, changed in place)
        settle(was, spot);
        continue;
      } else if (was && was.key === null && was.asleep !== undefined && spot) {
        // (asleep, the game keeping it: its next place kept for its waking, never made again there; one Link stands
        // by that never wakes was taken by the game for good: made again at its new place, a few times a visit, as
        // one whose day has not moved)
        was.next = spot;
        const l = player.state()?.position;
        const near = !!l && Math.hypot(l.x - was.at.x, l.y - was.at.y, l.z - was.at.z) <= WAKE_NEAR;
        if (!near || ++was.asleep < WAKE_LOOKS) continue;
        if (was.own) remove(was.own);
        present.delete(npc.id);
        const n = (tries.get(npc.id) ?? 0) + 1;
        tries.set(npc.id, n);
        if (n > RESPAWN_TRIES) {
          lost.set(npc.id, { at: spot.at, away: false });
          continue;
        }
        log.info(`npcs: ${npc.id} taken away by the game: made again`);
      } else if (
        a &&
        was?.key &&
        !spot &&
        moveOf(npc, was.action) &&
        !npc.unseen &&
        (was.action.out || wayOut(was.action.map, a.map))
      ) {
        // (its day takes it to another map: it walks out by its way toward that map (its action's `out`, else the
        // map's exit or seam to it), then is gone)
        walkOut(was, a.map);
        continue;
      } else if (
        a &&
        was &&
        was.key === null &&
        was.asleep !== undefined &&
        !spot &&
        moveOf(npc, was.action) &&
        !npc.unseen &&
        (was.action.out || wayOut(was.action.map, a.map))
      ) {
        // (asleep, the game keeping it (drawn where it stands, some 10 m from Link): taken away there it would vanish
        // before his eyes. It walks out as it wakes; one Link stands by that never wakes goes after a few looks)
        if (was.leaving !== a.map) {
          was.leaving = a.map;
          log.info(`npcs: ${npc.id} asleep: walks out toward ${a.map} as it wakes`);
        }
        const l = player.state()?.position;
        const near = !!l && Math.hypot(l.x - was.at.x, l.y - was.at.y, l.z - was.at.z) <= WAKE_NEAR;
        if (!near || ++was.asleep < WAKE_LOOKS) continue;
        if (was.own) remove(was.own);
        present.delete(npc.id);
      } else if (was) {
        if (was.own) remove(was.own);
        present.delete(npc.id);
      }
      if (!spot) {
        lost.delete(npc.id);
        continue;
      }
      const l = lost.get(npc.id);
      // (a lost NPC whose day moved it on: spawned at its new place at once)
      if (l && (l.at.x !== spot.at.x || l.at.y !== spot.at.y || l.at.z !== spot.at.z)) {
        lost.delete(npc.id);
        tries.delete(npc.id);
      } else if (l) {
        const near = linkNear(spot.at);
        if (!near) l.away = true;
        if (!near || !l.away || (tries.get(npc.id) ?? 0) >= RESPAWN_TRIES) continue;
        lost.delete(npc.id);
      }
      const entry: Present = {
        npc,
        at: spot.at,
        ...(spot.pose ? { pose: spot.pose } : {}),
        ...(spot.rate !== undefined ? { rate: spot.rate } : {}),
        ...(spot.expression ? { expression: spot.expression } : {}),
        action: spot.action,
        yaw: spot.yaw,
        walk: null,
        key: null,
        own: null,
        // (its actor file, as the game lists it: known before the game says, to match its copy as it wakes)
        file: copyGameName(spot.copy),
      };
      present.set(npc.id, entry);
      // (come from another map while Link is here: in by the way from that map, walking to its place)
      const inBy =
        before &&
        before.map !== spot.action.map &&
        !inMap(s.map, before.map) &&
        !spot.round &&
        moveOf(npc, spot.action) &&
        !npc.unseen
          ? wayIn(spot.action.map, before.map)
          : null;
      const from = inBy ? { x: inBy[0], y: inBy[1], z: inBy[2] } : spot.at;
      if (inBy) log.info(`npcs: ${npc.id} comes in from ${before!.map}`);
      // (the game's refusal of the ask itself (too many at once, a co-op room, a copy the content has not): as a spawn
      // it did not make, asked again later; the other NPCs and the loading screen go on)
      const ask = (): Promise<string | null> => {
        try {
          return spawn({ type: copyType(spot.copy), position: from, rotation: { yaw: spot.yaw } }).catch(
            (e: unknown) => {
              log.warn(`npcs: ${npc.id}: its spawn failed: ${String(e)}`);
              return null;
            },
          );
        } catch (e) {
          log.warn(`npcs: ${npc.id}: not spawned: ${String(e)}`);
          return Promise.resolve(null);
        }
      };
      const made = ask().then((key) => {
        if (present.get(npc.id) !== entry) {
          if (key) remove(key);
          return;
        }
        entry.key = key;
        entry.own = key;
        // (its facing set again once it is in the game: the spawn's own rotation is not kept by every NPC's look, the
        // child Goron turned back to -180 whatever it asked; plan's framework issues)
        if (key) face(key, spot.yaw);
        if (key && npc.unseen) unsee(key, npc.id);
        // (standing at its place from its spawn: its action's own animation there, as once it walks there)
        if (key && inBy) begin(entry, from, spot.at, { kind: "stand" }, spot.via);
        else if (key && !spot.pose && !spot.round && "go" in spot.action && spot.action.animation && !npc.unseen)
          doing(
            key,
            spot.action.animation,
            npc.id,
            () => entry.key === key && entry.action === spot.action && !entry.walk,
          );
        // (a `walk` path: round it, from its first point)
        if (key && spot.round && moveOf(npc, spot.action) && !npc.unseen) round(entry, spot.at, spot.round);
        ruled = rule(present.values(), ruled);
        if (key) log.info(`npcs: ${npc.id} here, at ${spot.at.x},${spot.at.y},${spot.at.z}`);
        else {
          // (asked again later, as one the game took away)
          log.warn(`npcs: ${npc.id}: the game did not spawn its copy :${spot.copy}`);
          present.delete(npc.id);
          lose(npc.id, spot.at, true);
        }
      });
      if (held) spawning.push(made);
    }
    // (one taken away: its rule goes with it)
    ruled = rule(present.values(), ruled);
    letGo();
  });
  return { here: () => [...present.values()].filter((p) => p.key !== null) };
}
