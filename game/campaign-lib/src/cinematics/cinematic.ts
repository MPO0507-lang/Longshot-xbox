// (shared code of the cinematics submod, system/campaign-cinematics: the mod that plays one imports it)
// A cinematic, "flame.cinematic/1" (game/mods/campaign-cinematics/README.md): an in-engine cutscene made in Blender and exported by
// tools/export_cinematic.py, each moving thing a track of keyed frames (`[t, ...values]`, mixed in a line between two
// keys: the exporter keeps only the keys the moves need). Everything in it is around its origin (an empty of the Blender file), in
// glTF's axes (metres, +y up, +z the origin's front): the mod that plays it says where the origin is in the game and
// which way it faces, so one cinematic plays at any place it fits (any altar, any torch). It holds the camera's flight
// (its eye, the point it looks at and its field of view, each frame), the props (a campaign item's mesh moved and turned,
// each frame), the pictures standing in the world (each a billboard image scattered round its emitter, or along a bone
// of Link's, sized each frame) and its timeline's events (a sound played, a flag set, Link's body playing a state, an
// item's look staged). Read with no campaign's code: the reader checks the structure on its own.

import { formatRefused } from "../data/format.ts";

export type Vec = readonly [number, number, number];

/** A camera's key: its time (seconds), its eye, the point it looks at, and its vertical field of view (degrees). */
export type CameraFrame = readonly [number, number, number, number, number, number, number, number];
/** A prop's key: its time, its place, its turn (a unit quaternion, x y z w) and its scale (0: not drawn). */
export type PropFrame = readonly [number, number, number, number, number, number, number, number, number];
/** An emitter's key: its time, its place and the size of its pictures (metres high; 0: none shown). */
export type FxFrame = readonly [number, number, number, number, number];

export type Prop = { readonly item: string; readonly frames: readonly PropFrame[] };
export type Fx = {
  /** A picture of the cinematic's folder (`spark.png`). */
  readonly image: string;
  /** How many of it, scattered within `spread` metres of the emitter (or along `along` on Link's `bone`). */
  readonly count: number;
  readonly spread: number;
  /** Metres a second each rises, for `life` seconds, then born again (0: standing). */
  readonly rise: number;
  readonly life: number;
  /** On a bone of Link's (the API's name: `weapon`, what his hand holds), spaced along `along` (metres, in the bone's
   *  axes): then the frames' place is not read, only their size. */
  readonly bone?: string;
  readonly along?: Vec;
  readonly frames: readonly FxFrame[];
};

/** Something the timeline does at `t` seconds. */
export type CineEvent =
  | { readonly t: number; readonly sound: string; readonly at?: Vec; readonly volume: number }
  | { readonly t: number; readonly set: string }
  | { readonly t: number; readonly play: string | null; readonly npc?: string }
  | { readonly t: number; readonly look: string; readonly hidden?: boolean; readonly effects?: number; readonly over?: number };

export type Cinematic = {
  /** Seconds. */
  readonly length: number;
  readonly camera: readonly CameraFrame[];
  readonly props: readonly Prop[];
  readonly fx: readonly Fx[];
  /** Where Link stands as it starts (around the origin) and which way he faces (degrees about y from the origin's
   *  front), if it puts him somewhere. */
  readonly link?: { readonly at: Vec; readonly face: number };
  /** In their time order. */
  readonly events: readonly CineEvent[];
};

type J = unknown;

/** A fault of a cinematic's file, with where in it. */
export class CinematicError extends Error {}

function fail(at: string, why: string): never {
  throw new CinematicError(`${at}: ${why}`);
}

const isObject = (v: J): v is { [k: string]: J } => typeof v === "object" && v !== null && !Array.isArray(v);

function obj(v: J, at: string, fields: readonly string[]): { [k: string]: J } {
  if (!isObject(v)) fail(at, "wants an object");
  for (const k of Object.keys(v)) if (!fields.includes(k) && !k.startsWith("x-")) fail(`${at}.${k}`, `is not a field (${fields.join(", ")})`);
  return v;
}

function num(v: J, at: string, min: number, max: number): number {
  if (typeof v !== "number" || !Number.isFinite(v) || v < min || v > max) fail(at, `wants a number from ${min} to ${max}`);
  return v;
}

function str(v: J, at: string, pattern: RegExp): string {
  if (typeof v !== "string" || !pattern.test(v)) fail(at, `wants a text matching ${pattern}`);
  return v;
}

function arr(v: J, at: string, min: number, max: number): readonly J[] {
  if (!Array.isArray(v) || v.length < min || v.length > max) fail(at, `wants a list of ${min} to ${max}`);
  return v;
}

function nums<T extends readonly number[]>(v: J, at: string, n: number): T {
  return arr(v, at, n, n).map((x, i) => num(x, `${at}[${i}]`, -1e5, 1e5)) as unknown as T;
}

/** A track: 1 to 4096 keys of a time and `n` numbers, the first at 0 s, each later than the one before, none past
 *  `length` (after the last, its values hold). Checked in one tight loop, the place of a fault written only when there
 *  is one: the game stops a mod whose script runs over its few milliseconds in a frame. */
function frames<T extends readonly number[]>(v: J, at: string, n: number, length: number): readonly T[] {
  const list = arr(v, at, 1, 4096);
  let last = -1;
  for (let i = 0; i < list.length; i++) {
    const f = list[i];
    if (!Array.isArray(f) || f.length !== n + 1) fail(`${at}[${i}]`, `wants a list of a time and ${n} numbers`);
    for (let k = 0; k <= n; k++) {
      const x = f[k];
      if (typeof x !== "number" || !(x >= -1e5 && x <= 1e5)) fail(`${at}[${i}][${k}]`, "wants a number from -100000 to 100000");
    }
    const t = f[0] as number;
    if (i === 0 ? t !== 0 : t <= last) fail(`${at}[${i}][0]`, i === 0 ? "the first key is at 0 s" : "each key later than the one before");
    if (t > length + 1e-3) fail(`${at}[${i}][0]`, `is past the cinematic's length (${length} s)`);
    last = t;
  }
  return list as unknown as readonly T[];
}

/** A file of the cinematic's own folder (`strike.wav`). */
const FILE = /^[a-z0-9_][a-z0-9_.-]*\/?[a-z0-9_.-]*$/;
const NAME = /^[A-Za-z][A-Za-z0-9_.-]{0,63}$/;
const ID = /^[a-z][a-z0-9]*(-[a-z0-9]+)*$/;
/** An NPC a `play` names: one of the campaign's by its id, or a character of the game's by its actor's name. */
const NPC = /^([a-z][a-z0-9]*(-[a-z0-9]+)*|[A-Z][A-Za-z0-9_]{0,63})$/;

function file(v: J, at: string, ext: readonly string[]): string {
  const f = str(v, at, FILE);
  if (f.split("/").some((p) => p === "." || p === "..") || !ext.some((e) => f.endsWith(e))) fail(at, `wants a ${ext.join(" or ")} file of the cinematic's folder`);
  return f;
}

function readEvent(v: J, at: string, length: number): CineEvent {
  const o = obj(v, at, ["t", "sound", "at", "volume", "set", "play", "npc", "look", "hidden", "effects", "over"]);
  const t = num(o.t, `${at}.t`, 0, length);
  const kinds = ["sound", "set", "play", "look"].filter((k) => k in o);
  if (kinds.length !== 1) fail(at, 'wants one of "sound", "set", "play" or "look"');
  // (a field of another kind of event does nothing here: a mistake, said)
  const own: { [kind: string]: readonly string[] } = { sound: ["at", "volume"], set: [], play: ["npc"], look: ["hidden", "effects", "over"] };
  for (const k of Object.keys(o)) {
    if (k !== "t" && k !== kinds[0] && !k.startsWith("x-") && !own[kinds[0]].includes(k)) fail(`${at}.${k}`, `is not a field of a "${kinds[0]}" event`);
  }
  if (kinds[0] === "sound") {
    return {
      t,
      sound: file(o.sound, `${at}.sound`, [".wav", ".ogg"]),
      ...(o.at !== undefined ? { at: nums<Vec>(o.at, `${at}.at`, 3) } : {}),
      volume: o.volume === undefined ? 1 : num(o.volume, `${at}.volume`, 0, 2),
    };
  }
  if (kinds[0] === "set") return { t, set: str(o.set, `${at}.set`, NAME) };
  if (kinds[0] === "play") {
    // (an NPC's body (version 2): one of the campaign's by its id, or a character of the game's own by its actor's name)
    const npc = o.npc === undefined ? undefined : str(o.npc, `${at}.npc`, NPC);
    return { t, play: o.play === null ? null : str(o.play, `${at}.play`, NAME), ...(npc !== undefined ? { npc } : {}) };
  }
  const hidden = o.hidden === undefined ? undefined : typeof o.hidden === "boolean" ? o.hidden : fail(`${at}.hidden`, "is true or false");
  const effects = o.effects === undefined ? undefined : num(o.effects, `${at}.effects`, 0.2, 5);
  if (hidden === undefined && effects === undefined) fail(at, 'a look wants "hidden", "effects" or both');
  return {
    t,
    look: str(o.look, `${at}.look`, ID),
    ...(hidden !== undefined ? { hidden } : {}),
    ...(effects !== undefined ? { effects } : {}),
    ...(o.over !== undefined ? { over: num(o.over, `${at}.over`, 0, 30) } : {}),
  };
}

/** A cinematic's file, read and checked (`file` names it in a fault). */
export function readCinematic(file_: string, v: J): Cinematic {
  // (its top may name its JSON Schema, for an editor: read by nothing, as in every structure's file)
  const o = obj(v, file_, ["$schema", "format", "length", "camera", "props", "fx", "link", "events"]);
  if (o.$schema !== undefined && typeof o.$schema !== "string") fail(`${file_}.$schema`, "wants its JSON Schema's address, a text");
  // (a prefix before it or not, as every structure's format: ../data/format.ts)
  // (version 2 added a `play`'s `npc`: a version 1 file reads as it is)
  const refused = formatRefused(o.format, "cinematic", 1) && formatRefused(o.format, "cinematic", 2);
  if (refused) fail(`${file_}.format`, refused);
  const length = num(o.length, `${file_}.length`, 0.1, 120);
  const camera = frames<CameraFrame>(o.camera, `${file_}.camera`, 7, length);
  for (let i = 0; i < camera.length; i++) {
    const f = camera[i];
    const dx = f[1] - f[4], dy = f[2] - f[5], dz = f[3] - f[6];
    if (dx * dx + dy * dy + dz * dz < 1e-4) fail(`${file_}.camera[${i}]`, "looks at its own eye");
    if (f[7] < 5 || f[7] > 140) fail(`${file_}.camera[${i}][7]`, "a field of view of 5 to 140 degrees");
  }
  const props = arr(o.props ?? [], `${file_}.props`, 0, 8).map((p, i) => {
    const a = `${file_}.props[${i}]`;
    const q = obj(p, a, ["item", "frames"]);
    return { item: str(q.item, `${a}.item`, ID), frames: frames<PropFrame>(q.frames, `${a}.frames`, 8, length) };
  });
  const fx = arr(o.fx ?? [], `${file_}.fx`, 0, 16).map((x, i) => {
    const a = `${file_}.fx[${i}]`;
    const q = obj(x, a, ["image", "count", "spread", "rise", "life", "bone", "along", "frames"]);
    if (q.along !== undefined && q.bone === undefined) fail(`${a}.along`, 'is along a bone of Link\'s: wants its "bone"');
    return {
      image: file(q.image, `${a}.image`, [".png"]),
      count: Math.round(num(q.count ?? 1, `${a}.count`, 1, 32)),
      spread: num(q.spread ?? 0, `${a}.spread`, 0, 5),
      rise: num(q.rise ?? 0, `${a}.rise`, 0, 10),
      life: num(q.life ?? 1, `${a}.life`, 0.1, 10),
      ...(q.bone !== undefined ? { bone: str(q.bone, `${a}.bone`, /^[A-Za-z]{1,16}$/), along: q.along === undefined ? ([0, 0, 0.5] as const) : nums<Vec>(q.along, `${a}.along`, 3) } : {}),
      frames: frames<FxFrame>(q.frames, `${a}.frames`, 4, length),
    };
  });
  let link: Cinematic["link"];
  if (o.link !== undefined) {
    const l = obj(o.link, `${file_}.link`, ["at", "face"]);
    link = { at: nums<Vec>(l.at, `${file_}.link.at`, 3), face: num(l.face ?? 0, `${file_}.link.face`, -360, 360) };
  }
  const events = arr(o.events ?? [], `${file_}.events`, 0, 64).map((e, i) => readEvent(e, `${file_}.events[${i}]`, length));
  events.forEach((e, i) => {
    if (i > 0 && e.t < events[i - 1].t) fail(`${file_}.events[${i}].t`, "is before the event before it: the events go in their time order");
  });
  return { length, camera, props, fx, ...(link ? { link } : {}), events };
}
