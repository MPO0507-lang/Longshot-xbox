// The maps' gimmicks at runtime (shared/gimmicks.ts, data/maps/gimmicks.json):
// - `on`: each placement's own flag is set by its actor's tree once it is on (a floor switch pressed, a torch lit: the
//   game's own actor, its tree a copy that also sets the flag, made by maps/content.ts), and kept with the playthrough
//   as the campaign's (`:<own>`: the game's new flags are not saved). The placements' `on` flag is set once each of its
//   placements' own is. A torch lit before is lit again each time its map is entered (the game puts its torches out
//   with their room): the `lights` rule of its actor, the game's own fire at its flame for a moment.
// - `lit`: a torch lit while one of the campaign's flags is set, by the same rule: as the flag is set while Link is in
//   its map, and each time its map is entered while the flag is set. One actor, lit or not: no lit twin pops in.
// - `shot`: a slingshot seed Link looses (the game's seed, made when he aims, taken away when it breaks; loosed when
//   his ammo goes down while it is in the sling, as items/shots.ts tells a shot) sets the flag of the first placement
//   with `shot` it was aimed at, in the map he is in: his line of sight (the seed flies to its middle) within `near` of
//   its middle (`lift` over its feet). The game tells no hit where its seed does nothing (a web takes no seed), so the aim is what counts.
// - `falls`: a placement placed where it rests (a chest on the grotto's floor) is held up at its `hangs` mark (stuck to
//   the roof in a web) until its flag is set (the web shot or burnt), then falls under gravity to its place; once down
//   its `landed` flag is set, kept with the playthrough, and it is left where the game places it. The game's chest is a
//   fixed body (actors.setPosition does not move it), so it is carried: the gimmicks' `falls` rule's carrier (the
//   game's small rock, a moving body) is made hidden over the mark as its map loads (the loading screen held), the
//   placement bound to its bone (actors.attach), and the carrier is moved; down, the placement is let go and the
//   carrier taken away. (A motion made in code, not in Blender: a fall is no animation of the actor's, REVISIT.md.)

import type { Actor, ActorInfo, MapHold } from "longshot";
import actors from "longshot/actors";
import camera from "longshot/camera";
import { flags, holdMap, mapLoaded, mapLoading, state, update } from "longshot/game";
import items from "longshot/items";
import * as log from "longshot/log";

import { nothingKept } from "./kept.ts";
import { getFlag, setFlag } from "../vendor/@longshot/campaign-lib@0.1.0/dist/flags/client.js";
import {
  type FallRule,
  type Gimmicks,
  type LightRule,
  type OnPart,
  aimedAt,
  onGroups,
  onParts,
} from "../vendor/@longshot/campaign-lib@0.1.0/dist/maps/gimmicks.js";
import { placed, turnOf, turned } from "../vendor/@longshot/campaign-lib@0.1.0/dist/maps/places.js";
import type { CampaignMap } from "../vendor/@longshot/campaign-lib@0.1.0/dist/maps/read.js";
import { gameName } from "./runtime.ts";

/** Seconds between two passes over the `on` flags. */
const EVERY = 0.25;
/** Seconds after a map is in play before its torches are lit again (its actors made and settled). */
const SETTLE = 0.5;
/** Seconds a torch is given to catch before it is lit once more; how many times at most. */
const CATCH = 1.5;
const TRIES = 3;

/** A torch the campaign lights: where it stands in the game, its map, how high its flame is (the rule's lift, by its
 *  size), how, and the flag that says it burns (a part's
 *  own, or a `lit` placement's) with, for a part, the game flag its tree sets once it burns. */
export type Torch = {
  readonly map: string;
  readonly at: readonly [number, number, number];
  readonly lift: number;
  readonly rule: LightRule;
  readonly flag: string;
  readonly told?: string;
};

/** The torches the campaign lights again: the `on` parts whose actor has a `lights` rule, and every `lit` placement
 *  (one whose actor has no rule throws, naming it). */
export function torches(maps: readonly CampaignMap[], g: Gimmicks, parts: readonly OnPart[]): Torch[] {
  const rule = (actor: string) => g.lights?.find((r) => r.actor === actor);
  const out: Torch[] = [];
  for (const p of parts) {
    const m = maps.find((x) => x.data.id === p.map)!;
    const a = m.layout.actors[p.index]!;
    const r = rule(a.actor);
    if (r)
      out.push({
        map: gameName(m.data.id),
        at: placed(m.data.id, a.position),
        lift: r.lift * (a.scale?.[1] ?? 1),
        rule: r,
        flag: p.part,
        told: p.part,
      });
  }
  for (const m of maps) {
    for (const a of m.layout.actors) {
      if (!a.lit) continue;
      const r = rule(a.actor);
      if (!r)
        throw new Error(
          `maps/${m.data.id}: ${a.actor} is placed with lit = "${a.lit}", and maps/gimmicks.json has no "lights" rule for it`,
        );
      out.push({
        map: gameName(m.data.id),
        at: placed(m.data.id, a.position),
        lift: r.lift * (a.scale?.[1] ?? 1),
        rule: r,
        flag: a.lit,
      });
    }
  }
  return out;
}

/** A placement with `shot`, where it is in the game; `up` its own up axis, as long as it is tall (turned and sized with
 *  it: a web laid flat under a roof has its middle along it, not over its feet; one half the size, half as far),
 *  straight up when left out. */
export type Target = {
  readonly map: string;
  readonly at: readonly [number, number, number];
  readonly flag: string;
  readonly up?: readonly [number, number, number];
};

/** The up axis of a placement turned by `rotate` (a layout's: radians about the game's X, then Y, then Z, as map.ts
 *  reads the empty's `rotate` in degrees). */
export function upOf(rotate: readonly [number, number, number] | undefined): [number, number, number] {
  if (!rotate) return [0, 1, 0];
  const [a, b, c] = rotate;
  // (Rx: (0, 1, 0) → (0, cos a, sin a); then Ry; then Rz)
  let [x, y, z] = [0, Math.cos(a), Math.sin(a)];
  [x, z] = [x * Math.cos(b) + z * Math.sin(b), -x * Math.sin(b) + z * Math.cos(b)];
  [x, y] = [x * Math.cos(c) - y * Math.sin(c), x * Math.sin(c) + y * Math.cos(c)];
  const r = (v: number) => (Math.abs(v) < 1e-9 ? 0 : v);
  return [r(x), r(y), r(z)];
}

export function targets(maps: readonly CampaignMap[]): Target[] {
  return maps.flatMap((m) =>
    m.layout.actors
      .filter((a) => a.shot)
      .map((a) => ({
        map: gameName(m.data.id),
        at: placed(m.data.id, a.position),
        flag: a.shot!,
        ...(a.rotate || a.scale
          ? {
              up: turned(
                upOf(a.rotate).map((v) => v * (a.scale?.[1] ?? 1)) as [number, number, number],
                turnOf(m.data.id),
              ),
            }
          : {}),
      })),
  );
}

/** The flag a shot along `eye` → `look` in map `map` sets: the nearest target aimed at whose flag is not set yet. */
export function shotTarget(
  list: readonly Target[],
  map: string,
  eye: { x: number; y: number; z: number },
  look: { x: number; y: number; z: number },
  near: number,
  far: number,
  isSet: (flag: string) => boolean,
  lift = 0.5,
): Target | null {
  let best: Target | null = null;
  let bestD = Infinity;
  for (const t of list) {
    if (t.map !== map || isSet(t.flag)) continue;
    // (its middle: `lift` along its up axis from its feet)
    const up = t.up ?? [0, 1, 0];
    const at = { x: t.at[0] + up[0] * lift, y: t.at[1] + up[1] * lift, z: t.at[2] + up[2] * lift };
    if (!aimedAt(eye, look, at, near, far, 0)) continue;
    const d = Math.hypot(at.x - eye.x, at.y - eye.y, at.z - eye.z);
    if (d < bestD) {
      best = t;
      bestD = d;
    }
  }
  return best;
}

/** Metres a second, each second: the pull a placement falls by. */
export const GRAVITY = 9.8;
/** How near its place (metres) the game's actor of a fall is looked for. */
const FALLER_NEAR = 1.0;

const xyz = (p: readonly number[]): string => p.map((v) => v.toFixed(2)).join(",");

/** A placement with `falls`, where it is in the game: held at `roof` (its `hangs` mark), resting at `floor` (its place). */
export type Faller = {
  readonly map: string;
  readonly actor: string;
  readonly roof: readonly [number, number, number];
  readonly floor: readonly [number, number, number];
  readonly flag: string;
  readonly landed: string;
};

export function fallers(maps: readonly CampaignMap[]): Faller[] {
  return maps.flatMap((m) =>
    m.layout.actors
      .filter((a) => a.falls)
      .map((a) => ({
        map: gameName(m.data.id),
        actor: a.actor,
        roof: placed(m.data.id, m.layout.actors[a.falls!.from].position),
        floor: placed(m.data.id, a.position),
        flag: a.falls!.flag,
        landed: a.falls!.landed,
      })),
  );
}

/** Where a fall is `t` seconds after it was let go: straight down under GRAVITY (along the line from its roof to its
 *  floor mark, the mark not under it), and whether it is down. */
export function fallAt(f: Pick<Faller, "roof" | "floor">, t: number): { at: [number, number, number]; down: boolean } {
  const drop = f.roof[1] - f.floor[1];
  const fallen = (GRAVITY * t * t) / 2;
  if (drop <= 0 || fallen >= drop) return { at: [...f.floor] as [number, number, number], down: true };
  const k = fallen / drop;
  return {
    at: [f.roof[0] + (f.floor[0] - f.roof[0]) * k, f.roof[1] - fallen, f.roof[2] + (f.floor[2] - f.roof[2]) * k],
    down: false,
  };
}

/** Whether every part of an `on` flag is on, each read by `get` (its own flag). */
export function allOn(parts: readonly OnPart[], get: (part: string) => number | null): boolean {
  return parts.length > 0 && parts.every((p) => get(p.part) === 1);
}

export function startGimmicks(maps: readonly CampaignMap[], g: Gimmicks): void {
  const parts = onParts(maps, g);
  const groups = onGroups(parts);
  const list = targets(maps);
  const lamps = torches(maps, g, parts);
  const falls = fallers(maps);
  if (!groups.size && !list.length && !lamps.length && !falls.length) return;
  const read = (id: string): number | null => {
    try {
      return flags.get(`:${id}`);
    } catch {
      return null;
    }
  };
  const write = (id: string, v: number): void => {
    try {
      if (flags.get(`:${id}`) !== v) flags.set(`:${id}`, v);
    } catch {
      // (a flag the game does not have: its placement's tree was not made)
    }
  };
  const set = (id: string, why: string): void => {
    // (no flags mod: the flag would read unset again at once, and be set again each pass)
    if (nothingKept()) return;
    if (!setFlag(`:${id}`, 1)) log.warn(`maps: ${why} with no playthrough to keep ${id} in`);
    write(id, 1);
    log.info(`maps: ${why}: ${id} set`);
  };
  for (const [flag, ps] of groups) {
    const where = [...new Set(ps.map((p) => gameName(p.map)))].join(",");
    log.info(
      `maps: ${flag} set once ${ps.length === 1 ? "its placement is" : `its ${ps.length} placements are`} on, in ${where}`,
    );
  }
  for (const t of list)
    log.info(`maps: ${t.flag} set by a shot at ${t.at.map((v) => v.toFixed(2)).join(",")} in ${t.map}`);
  if (lamps.length)
    log.info(
      `maps: ${lamps.length} torch(es) lit by the campaign (${[...new Set(lamps.map((t) => t.flag))].join(", ")})`,
    );
  for (const f of falls)
    log.info(
      `maps: ${f.actor} in ${f.map} falls once ${f.flag} is set, from ${xyz(f.roof)} to ${xyz(f.floor)}; ${f.landed} once down`,
    );

  // (each fall of the map Link is in: its placement bound to a carrier (`bound` once the game took the attachment, which
  // it takes in play only), and once let go the seconds since)
  const fallRule: FallRule | undefined = g.falls;
  type Carry = { actor: Actor; carrier: string | null; t: number | null; bound: boolean };
  const carrying = new Map<Faller, Carry>();
  // (the tries to hang each fall up in this visit of its map, in play: its actor may be made after the load; three at
  // most. A try outside play is not counted: the game makes and binds nothing then, and it is tried again in play)
  const tries = new Map<Faller, number>();
  const inPlay = (): boolean => state().mode === "play";
  const near = (f: Faller): ActorInfo | undefined =>
    actors
      .list({ near: { position: { x: f.floor[0], y: f.floor[1], z: f.floor[2] }, within: FALLER_NEAR }, limit: 32 })
      .find((a) => a.file === f.actor);
  const carrierOf = (c: Carry): ActorInfo | undefined => (c.carrier ? actors.list({ key: c.carrier })[0] : undefined);
  const drop = (f: Faller, c: Carry, why: string): void => {
    actors.detach(c.actor);
    if (c.carrier) actors.remove(c.carrier);
    carrying.delete(f);
    log.info(`maps: ${f.actor} let go (${why})`);
  };
  // (the placement bound to its carrier, hidden: in play only, as the game takes an attachment)
  const bind = (f: Faller, c: Carry): void => {
    const carrier = carrierOf(c);
    if (!carrier || !fallRule) {
      carrying.delete(f);
      log.warn(`maps: ${f.actor} not hung up: its ${fallRule?.carrier ?? "carrier"} is gone; it stays on its floor`);
      return;
    }
    actors.setVisible(carrier.actor, false);
    if (
      !actors.attach(c.actor, carrier.actor, {
        bone: fallRule.bone,
        offset: { x: 0, y: -fallRule.above, z: 0 },
        mode: "position",
      })
    ) {
      actors.remove(carrier.key);
      carrying.delete(f);
      log.warn(`maps: ${f.actor} not hung up: not bound to the ${fallRule.carrier}; it stays on its floor`);
      return;
    }
    c.bound = true;
    log.info(`maps: ${f.actor} hung up at ${xyz(f.roof)} until ${f.flag} is set`);
  };
  // (hung up at its mark: the carrier made over the mark, hidden, the placement bound to it. Asked at the map's load,
  // behind its loading screen, the game is not in play yet: the carrier is made if the game makes it then, and the
  // placement bound to it at the first frame in play (an attachment outside play is refused); nothing said until a try
  // in play fails)
  const hang = async (f: Faller): Promise<void> => {
    if (!fallRule || carrying.has(f) || (tries.get(f) ?? 0) >= 3) return;
    const a = near(f);
    if (!a) return;
    const early = !inPlay();
    if (!early) tries.set(f, (tries.get(f) ?? 0) + 1);
    const c: Carry = { actor: a.actor, carrier: null, t: null, bound: false };
    carrying.set(f, c);
    let key: string | null = null;
    try {
      key = await actors.spawn({
        type: fallRule.carrier,
        position: { x: f.roof[0], y: f.roof[1] + fallRule.above, z: f.roof[2] },
      });
    } catch (e) {
      // (refused: too many of the mod's actors at once, a type the game has not; said below, it stays on its floor)
      log.warn(`maps: ${fallRule.carrier} for ${f.actor} not made: ${String(e)}`);
    }
    if (carrying.get(f) !== c) {
      if (key !== null) actors.remove(String(key));
      return;
    }
    const carrier = key === null ? undefined : actors.list({ key: String(key) })[0];
    if (!carrier) {
      carrying.delete(f);
      // (asked outside play: tried again at the first frame in play)
      if (early) return;
      log.warn(`maps: ${f.actor} not hung up: the game made no ${fallRule.carrier}; it stays on its floor`);
      return;
    }
    c.carrier = carrier.key;
    if (inPlay()) bind(f, c);
  };
  // (each frame: the carriers held at their marks, or moved down once let go; down, the placement let go)
  const fallFrame = (dt: number): void => {
    if (!fallRule) return;
    for (const [f, c] of carrying) {
      // (made behind the loading screen: bound now, at the first frame in play)
      if (!c.bound) {
        if (c.carrier) bind(f, c);
        if (!c.bound) continue;
      }
      const carrier = carrierOf(c);
      if (!carrier) continue;
      if (c.t === null && getFlag(`:${f.flag}`)) {
        c.t = 0;
        log.info(`maps: ${f.flag} set: ${f.actor} falls`);
      }
      let at: readonly number[] = f.roof;
      if (c.t !== null) {
        c.t += dt;
        const fall = fallAt(f, c.t);
        at = fall.at;
        if (fall.down) {
          drop(f, c, "down");
          set(f.landed, `${f.actor} down`);
          continue;
        }
      }
      actors.setPosition(carrier.actor, { x: at[0], y: at[1] + fallRule.above, z: at[2] });
      actors.setVelocity(carrier.actor, { x: 0, y: 0, z: 0 });
    }
  };
  // (a map loaded: each of its falls not landed is hung up behind the loading screen)
  if (falls.length && fallRule) {
    mapLoading.on(() => {
      carrying.clear();
      tries.clear();
    });
    mapLoaded.on((e) => {
      const here = falls.filter((f) => f.map === e.map && !getFlag(`:${f.landed}`));
      if (!here.length) return;
      let h: MapHold | null = null;
      try {
        h = holdMap();
      } catch (err) {
        log.warn(`maps: the loading screen not held for the falls: ${String(err)}`);
      }
      void Promise.all(here.map((f) => hang(f))).finally(() => h?.release());
    });
  } else if (falls.length) {
    log.warn("maps: placements with falls, but the gimmicks file has no falls rule: they stay on their floor");
  }

  // (a torch lit: the game's fire at its flame for a moment; a part is lit again until its tree tells it burns)
  const lighting = new Map<Torch, { tries: number; wait: number }>();
  const light = (t: Torch): void => {
    const at = { x: t.at[0], y: t.at[1] + t.lift, z: t.at[2] };
    void actors.spawn({ type: t.rule.fire, position: at }).then(
      (key) => {
        if (key === null) return;
        let left = t.rule.seconds;
        const u = update.on((e) => {
          left -= e.dt;
          if (left > 0) return;
          u.off();
          actors.remove(String(key));
        });
      },
      (e) => log.warn(`maps: ${t.flag}'s torch: its fire not made (${e})`),
    );
  };
  const kindle = (t: Torch): void => {
    if (!lighting.has(t)) lighting.set(t, { tries: 0, wait: SETTLE });
  };

  // (the map Link was in at the last pass: entering one, its torches that burn are lit again)
  let shown: string | null = null;
  // (the `lit` flags as last seen, each torch's: one set while Link is in its map lights it)
  const was = new Map<Torch, boolean>();
  let wait = 0;
  const onPass = (dt: number): void => {
    const map = state().map ?? null;
    if (map !== shown) {
      shown = map;
      lighting.clear();
      for (const t of lamps) {
        const on = getFlag(`:${t.flag}`) !== 0;
        was.set(t, on);
        if (t.map !== map) continue;
        // (the game's torch is out again with its room: its tree tells once it catches)
        if (t.told) write(t.told, 0);
        if (on) kindle(t);
      }
    }
    // (a part's own, once its tree set it: kept with the playthrough)
    for (const p of parts) if (getFlag(`:${p.part}`) === 0 && read(p.part) === 1) set(p.part, `${p.recipe.actor} on`);
    for (const [flag, ps] of groups) {
      if (getFlag(`:${flag}`) !== 0) continue;
      if (allOn(ps, (part) => getFlag(`:${part}`)))
        set(flag, ps.length === 1 ? `${ps[0].recipe.actor} on` : `all ${ps.length} on`);
    }
    for (const t of lamps) {
      if (t.told || t.map !== map) continue;
      const on = getFlag(`:${t.flag}`) !== 0;
      if (on && !was.get(t)) kindle(t);
      was.set(t, on);
    }
    for (const [t, l] of lighting) {
      l.wait -= dt;
      if (l.wait > 0) continue;
      if ((t.told && read(t.told) === 1) || l.tries >= TRIES) {
        if (t.told && read(t.told) === 1)
          log.info(`maps: ${t.flag}'s torch lit again (${l.tries === 1 ? "one fire" : `${l.tries} fires`})`);
        if (l.tries >= TRIES && t.told && read(t.told) !== 1)
          log.info(`maps: ${t.flag}'s torch told nothing after ${TRIES} fires (burning still, or not there)`);
        lighting.delete(t);
        continue;
      }
      if (!t.told) log.info(`maps: ${t.flag}'s torch lit`);
      light(t);
      l.tries++;
      l.wait = t.told ? CATCH : Infinity;
      if (!t.told && l.tries >= 1) lighting.delete(t);
    }
  };

  // (a load, even of the same map (a save loaded where Link is), puts its torches out: entered again at the next pass)
  mapLoading.on(() => {
    shown = null;
  });

  // (the seeds in the sling, by key, and the camera's line of sight as each was loosed (null until then): the aim is
  // read as the seed leaves, the camera turning back from the aim before it lands; the ammo Link had at the last frame)
  type Sight = { position: { x: number; y: number; z: number }; target: { x: number; y: number; z: number } };
  const seeds = new Map<string, Sight | null>();
  const sight = (): Sight | null => {
    const c = camera.state();
    return c ? { position: { ...c.position }, target: { ...c.target } } : null;
  };
  let ammo: number | null = null;
  const rule = g.shot;
  if (rule && list.length) {
    actors.spawned.on((e) => {
      if (e.file === rule.seed) seeds.set(e.key, null);
    });
    actors.removed.on((e) => {
      const was = seeds.get(e.key);
      if (was === undefined) return;
      seeds.delete(e.key);
      const n = items.held(rule.ammo);
      const cam = was ?? (n !== null && ammo !== null && n < ammo ? sight() : null);
      const loosed = cam !== null;
      const map = state().map;
      if (!loosed || !cam || !map) return;
      const t = shotTarget(
        list,
        map,
        cam.position,
        cam.target,
        rule.near,
        rule.far,
        (f) => getFlag(`:${f}`) !== 0,
        rule.lift,
      );
      if (t) set(t.flag, "a shot at it");
    });
    mapLoading.on(() => {
      seeds.clear();
      ammo = null;
    });
  }

  // (whether the last frame was in play: the first frame in play after a load hangs its falls up at once, not a pass
  // later)
  let playing = false;
  update.on((e) => {
    if (state().mode !== "play") {
      playing = false;
      return;
    }
    const entered = !playing;
    playing = true;
    if (rule && seeds.size) {
      const n = items.held(rule.ammo);
      if (n !== null && ammo !== null && n < ammo) for (const [k, v] of seeds) if (v === null) seeds.set(k, sight());
      ammo = n;
    } else if (rule) {
      ammo = items.held(rule.ammo);
    }
    if (entered && falls.length && fallRule)
      for (const f of falls) if (f.map === state().map && !carrying.has(f) && !getFlag(`:${f.landed}`)) void hang(f);
    if (carrying.size) fallFrame(e.dt);
    if (!groups.size && !lamps.length && !falls.length) return;
    wait -= e.dt;
    if (wait > 0) return;
    onPass(EVERY - wait);
    wait = EVERY;
    // (a fall of this map not hung up yet: its actor made after the load)
    if (falls.length && fallRule)
      for (const f of falls) if (f.map === state().map && !carrying.has(f) && !getFlag(`:${f.landed}`)) void hang(f);
  });
}
