// A map's light (map.json `light`, game/mods/campaign-maps/docs/map.md): the light the campaign's meshes of the map (its look and its
// pieces) are lit by, as keys through the day (`hour`), each a sun or a moon (`elevation`, `azimuth`, `color`,
// `strength`) over a light from everywhere (`ambient`, `ambientStrength`); between two keys, the hour's share of each.
// One key: the same light at every hour (a cave lit by its torches). The game's own actors keep the game's light:
// this is the campaign's meshes' only (Longshot's gfx.world.setLight).

import { type At, type Json, list, number, object, optional, text } from "../data/read.ts";

/** A light as gfx.world.setLight takes it. */
export type Light = {
  readonly elevation: number;
  readonly azimuth: number;
  readonly color: string;
  readonly strength: number;
  readonly ambient: string;
  readonly ambientStrength: number;
};
/** A key of a map's light: the light at its hour. */
export type LightKey = Light & { readonly hour: number };
/** A lamp of a map (a Point light of its Blender scene: game/mods/campaign-maps/tools/export_map.py): where in the scene (the game's axes), its
 *  colour, its strength at 1 m and the metres it reaches; lit only while its campaign flag says so, with `presence`. */
export type Lamp = {
  readonly name: string;
  readonly position: readonly [number, number, number];
  readonly color: string;
  readonly strength: number;
  readonly range: number;
  readonly presence?: { readonly flag: string; readonly not?: true; readonly game?: true };
  /** Lit only from the first hour to the second by the game's clock (across midnight when the first is later: a
   *  lantern's `[18, 6]`, lit at dusk, out in the morning); left out, at every hour. */
  readonly hours?: readonly [number, number];
};
/** A lamp as gfx.world.setLamps takes it. */
export type LampAt = { readonly at: { x: number; y: number; z: number }; readonly color: string; readonly strength: number; readonly range: number };
/** How many lamps a mod lights at once (Longshot's setLamps: 8): the nearest to Link. */
export const LAMPS = 8;

const COLOR = /^#[0-9a-fA-F]{6}$/;

/** The default's numbers (Longshot's: white from above a little to the side, 0.55 over a white ambient 0.45). */
export const DEFAULT_LIGHT: Light = { elevation: 61, azimuth: 40, color: "#ffffff", strength: 0.55, ambient: "#ffffff", ambientStrength: 0.45 };

function keyOf(v: Json, at: At): LightKey {
  const o = object(v, at, ["hour", "elevation", "azimuth", "color", "strength", "ambient", "ambientStrength"]);
  const n = (name: string, min: number, max: number, def: number) => optional(o, name, at, (x, a) => number(x, a, { min, max })) ?? def;
  const c = (name: string, def: string) => (optional(o, name, at, (x, a) => text(x, a, { pattern: COLOR })) ?? def).toLowerCase();
  return {
    hour: n("hour", 0, 24, 0) % 24,
    elevation: n("elevation", -90, 90, DEFAULT_LIGHT.elevation),
    azimuth: n("azimuth", -360, 360, DEFAULT_LIGHT.azimuth),
    color: c("color", DEFAULT_LIGHT.color),
    strength: n("strength", 0, 4, DEFAULT_LIGHT.strength),
    ambient: c("ambient", DEFAULT_LIGHT.ambient),
    ambientStrength: n("ambientStrength", 0, 4, DEFAULT_LIGHT.ambientStrength),
  };
}

/** map.json's `light` read: 1 to 24 keys, by their hour (no two at the same hour). */
export function readLight(v: Json, at: At): readonly LightKey[] {
  const keys = list(v, at, { min: 1, max: 24 }).map((k, i) => keyOf(k, at.index(i)));
  const sorted = [...keys].sort((a, b) => a.hour - b.hour);
  for (let i = 1; i < sorted.length; i++) {
    if (sorted[i].hour === sorted[i - 1].hour) at.fail(`two keys at the hour ${sorted[i].hour}`);
  }
  return sorted;
}

/** A scene node's `lamp` read (its place the node's). */
export function readLamp(name: string, position: readonly [number, number, number], v: Json, at: At, presence?: Lamp["presence"]): Lamp {
  const o = object(v, at, ["color", "strength", "range", "hours"]);
  const hours = optional(o, "hours", at, (x, a) => {
    const [from, to] = list(x, a, { min: 2, max: 2 }).map((h, i) => number(h, a.index(i), { min: 0, max: 24 }) % 24);
    if (from === to) a.fail("wants two different hours");
    return [from, to] as const;
  });
  return {
    name,
    position,
    color: text(o.color ?? "#ffffff", at.field("color"), { pattern: COLOR }).toLowerCase(),
    strength: number(o.strength ?? 1, at.field("strength"), { min: 0, max: 16 }),
    range: number(o.range ?? 10, at.field("range"), { min: 0.1, max: 100 }),
    ...(presence ? { presence } : {}),
    ...(hours ? { hours } : {}),
  };
}

/** Whether `hour` (0 to 24) is within `[from, to)`, across midnight when `from` is later. */
export function within(hours: readonly [number, number], hour: number): boolean {
  const [from, to] = hours;
  const h = ((hour % 24) + 24) % 24;
  return from < to ? h >= from && h < to : h >= from || h < to;
}

/** Whether a lamp is lit at `hour` by its hours (no hours: lit at every hour; its presence is the runtime's). */
export const litAt = (lamp: Lamp, hour: number): boolean => !lamp.hours || within(lamp.hours, hour);

/** The lamps lit now: those whose presence holds (`lit`), placed in the game (`place`), the `LAMPS` nearest `near`. */
export function lampsNear(lamps: readonly { lamp: Lamp; at: readonly [number, number, number] }[], near: { x: number; y: number; z: number } | null, lit: (l: Lamp) => boolean): LampAt[] {
  const on = lamps.filter((l) => lit(l.lamp));
  const d = (p: readonly [number, number, number]) => (near ? (p[0] - near.x) ** 2 + (p[1] - near.y) ** 2 + (p[2] - near.z) ** 2 : 0);
  return on
    .map((l) => ({ l, d: d(l.at) }))
    .sort((a, b) => a.d - b.d)
    .slice(0, LAMPS)
    .map(({ l }) => ({ at: { x: l.at[0], y: l.at[1], z: l.at[2] }, color: l.lamp.color, strength: l.lamp.strength, range: l.lamp.range }));
}

const mix = (a: number, b: number, t: number) => a + (b - a) * t;
const channel = (c: string, k: number) => parseInt(c.slice(1 + 2 * k, 3 + 2 * k), 16);
function mixColor(a: string, b: string, t: number): string {
  let out = "#";
  for (let k = 0; k < 3; k++) out += Math.round(mix(channel(a, k), channel(b, k), t)).toString(16).padStart(2, "0");
  return out;
}
/** The way from `a` to `b` around the circle (degrees), the short way. */
const turn = (a: number, b: number) => ((((b - a) % 360) + 540) % 360) - 180;

/** The light at `hour` (0 to 24): its keys' around it mixed by the hour's share between them (round the clock: the
 *  last key's runs into the first's), rounded (a quarter degree, a hundredth) so the same light comes out the same. */
export function lightAt(keys: readonly LightKey[], hour: number): Light {
  const h = (((hour % 24) + 24) % 24);
  let i = keys.length - 1;
  for (let k = 0; k < keys.length; k++) if (keys[k].hour <= h) i = k;
  const a = keys[i];
  const b = keys[(i + 1) % keys.length];
  const span = (b.hour - a.hour + 24) % 24 || 24;
  const t = keys.length === 1 ? 0 : (((h - a.hour + 24) % 24) / span);
  const q = (v: number, step: number) => Math.round(v / step) * step;
  const az = a.azimuth + turn(a.azimuth, b.azimuth) * t;
  return {
    elevation: q(mix(a.elevation, b.elevation, t), 0.25),
    azimuth: q(((az % 360) + 540) % 360 - 180, 0.25),
    color: mixColor(a.color, b.color, t),
    strength: q(mix(a.strength, b.strength, t), 0.01),
    ambient: mixColor(a.ambient, b.ambient, t),
    ambientStrength: q(mix(a.ambientStrength, b.ambientStrength, t), 0.01),
  };
}
