// The rig structure, "flame.rig/1" (game/campaign-lib/docs/rig.md): an enemy's mesh as parts (each its own glTF, turning about its
// joint) and its clips, every part's place and turn sampled at `fps`. Written by game/campaign-lib/tools/export_rig.py from a Blender
// file; read here, then played by src/rigs/animate.ts.

import { type At, type Json, type Versions, list, number, object, optional, path, readFile, text } from "../data/read.ts";

/** A part's place (metres, from the rig's origin; glTF's axes: +y up, front +z) and turn (a unit quaternion). */
export type Pose = readonly [x: number, y: number, z: number, qx: number, qy: number, qz: number, qw: number];
export type Mark = { readonly at: number; readonly name: string };
export type Clip = { readonly loop: boolean; readonly length: number; readonly frames: readonly (readonly Pose[])[]; readonly marks: readonly Mark[] };
export type Part = { readonly name: string; readonly file: string; readonly rest: Pose };
export type Rig = { readonly fps: number; readonly parts: readonly Part[]; readonly clips: { readonly [name: string]: Clip } };

const NAME = /^[a-z][a-z0-9-]{0,31}$/;

/** A pose that is seven plain numbers in range, checked without the path of each (thousands of them in a rig: the
 *  game gives a callback 5 ms); `null` sends it to the full check, which says where it is wrong. */
function quickPose(v: Json): Pose | null {
  if (!Array.isArray(v) || v.length !== 7) return null;
  for (const n of v) if (typeof n !== "number" || !Number.isFinite(n) || n < -1000 || n > 1000) return null;
  const q = Math.hypot(v[3] as number, v[4] as number, v[5] as number, v[6] as number);
  return Math.abs(q - 1) > 0.01 ? null : (v as unknown as Pose);
}

function pose(v: Json, at: At | (() => At)): Pose {
  const quick = quickPose(v);
  if (quick) return quick;
  const a = typeof at === "function" ? at() : at;
  const l = list(v, a, { min: 7, max: 7 }).map((n, i) => number(n, a.index(i), { min: -1000, max: 1000 }));
  const q = Math.hypot(l[3], l[4], l[5], l[6]);
  if (Math.abs(q - 1) > 0.01) a.fail(`its turn is not a unit quaternion (length ${q.toFixed(3)})`);
  return l as unknown as Pose;
}

function readRig(o: { readonly [key: string]: Json }, at: At): Rig {
  object(o, at, ["format", "fps", "parts", "clips"]);
  const fps = number(o.fps, at.field("fps"), { min: 1, max: 60 });
  // (16: each part is a world shape: a few rigged enemies stay well inside a mod's shapes)
  const parts = list(o.parts, at.field("parts"), { min: 1, max: 16 }).map((p, i) => {
    const pa = at.field("parts").index(i);
    const po = object(p, pa, ["name", "file", "rest"]);
    return { name: text(po.name, pa.field("name"), { pattern: NAME }), file: path(po.file, pa.field("file"), [".glb"]), rest: pose(po.rest, pa.field("rest")) };
  });
  const names = new Set(parts.map((p) => p.name));
  if (names.size !== parts.length) at.field("parts").fail("names a part twice");
  const co = object(o.clips, at.field("clips"), Object.keys((o.clips ?? {}) as object));
  const clips: { [name: string]: Clip } = {};
  for (const [name, c] of Object.entries(co)) {
    const ca = at.field("clips").field(name);
    if (!NAME.test(name)) ca.fail("is not a clip name (lower case words with -)");
    const cl = object(c, ca, ["loop", "length", "frames", "marks"]);
    if (typeof cl.loop !== "boolean") ca.field("loop").fail("wants true or false");
    const length = number(cl.length, ca.field("length"), { min: 0, max: 60 });
    const frames = list(cl.frames, ca.field("frames"), { min: 1, max: 3600 }).map((f, k) => {
      if (!Array.isArray(f) || f.length !== parts.length) list(f, ca.field("frames").index(k), { min: parts.length, max: parts.length });
      return (f as readonly Json[]).map((p, j) => pose(p, () => ca.field("frames").index(k).index(j)));
    });
    if (Math.abs((frames.length - 1) / fps - length) > 1.5 / fps) ca.fail(`${frames.length} frames at ${fps} a second is not ${length} s`);
    const marks = (optional(cl, "marks", ca, (x, a) => list(x, a, { max: 32 })) ?? []).map((m, k) => {
      const ma = ca.field("marks").index(k);
      const mo = object(m, ma, ["at", "name"]);
      return { at: number(mo.at, ma.field("at"), { min: 0, max: length }), name: text(mo.name, ma.field("name"), { pattern: NAME }) };
    });
    clips[name] = { loop: cl.loop as boolean, length, frames, marks };
  }
  if (!clips.idle) at.field("clips").fail('wants an "idle" clip (what it plays when nothing else is)');
  return { fps, parts, clips };
}

export const RIG: Versions<Rig> = { structure: "rig", current: 1, migrate: {}, read: readRig };

export function readRigFile(file: string, value: Json): Rig {
  return readFile(RIG, file, value);
}

/** A look drawn over an actor: a glTF of the campaign's, or a rig played by its clips. */
export type Mesh = {
  /** A glTF 2.0 file of the campaign in its folder (`model.glb`), made in Blender: base colours, its rest pose. Or: */
  readonly file?: string;
  /** A rig of the campaign in its folder (`rig.json`, flame.rig/1): its parts, played by its clips. */
  readonly rig?: string;
  readonly scale: number;
  /** Degrees about y, to face where the enemy faces. */
  readonly yaw: number;
  /** From the enemy's place, metres. */
  readonly offset: readonly [number, number, number];
  /** Whether the game's own look is hidden under it. */
  readonly hideBase: boolean;
};
