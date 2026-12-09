// The bones clips structure, "flame.bones/1" (game/mods/campaign-battles/docs/bones.md): an enemy's moves on its own body, a Blender
// animation of bones named as the game's skeleton has them, written by game/mods/campaign-battles/tools/export_bones.py (never by hand): each
// clip the turns of the bones it moves, sampled at `fps`, played on the game enemy's bones on top of its own animation.

import { type At, type Json, type Versions, list, number, object, readFile, text } from "../data/read.ts";
import type { PosedBone } from "./enemy.ts";

export type Turn = readonly [pitch: number, yaw: number, roll: number];
export type BonesClip = {
  readonly loop: boolean;
  readonly length: number;
  readonly bones: readonly string[];
  /** Each frame a turn for each of `bones`, in its order. */
  readonly frames: readonly (readonly Turn[])[];
  readonly marks: readonly { readonly at: number; readonly name: string }[];
};
export type Bones = { readonly fps: number; readonly clips: { readonly [name: string]: BonesClip } };

function readClip(v: Json, at: At): BonesClip {
  const o = object(v, at, ["loop", "length", "bones", "frames", "marks"]);
  const bones = list(o.bones, at.field("bones"), { max: 64 }).map((b, i) => text(b, at.field("bones").index(i), { pattern: /^[ -~]{1,63}$/ }));
  const frames = list(o.frames, at.field("frames"), { min: 1, max: 3600 }).map((f, i) => {
    const row = list(f, at.field("frames").index(i), { min: bones.length, max: bones.length });
    return row.map((t, k) => {
      const [p, y, r] = list(t, at.field("frames").index(i).index(k), { min: 3, max: 3 }).map((n) => number(n, at.field("frames").index(i).index(k), { min: -720, max: 720 }));
      return [p, y, r] as const;
    });
  });
  return {
    loop: o.loop === true,
    length: number(o.length, at.field("length"), { min: 0, max: 120 }),
    bones,
    frames,
    marks: list(o.marks ?? [], at.field("marks"), { max: 32 }).map((m, i) => {
      const mo = object(m, at.field("marks").index(i), ["at", "name"]);
      return { at: number(mo.at, at.field("marks").index(i).field("at"), { min: 0, max: 120 }), name: text(mo.name, at.field("marks").index(i).field("name"), { pattern: /^[a-z][a-z0-9-]{0,31}$/ }) };
    }),
  };
}

function readBones(o: { readonly [key: string]: Json }, at: At): Bones {
  object(o, at, ["format", "fps", "clips"]);
  const c = object(o.clips, at.field("clips"), Object.keys(o.clips as object));
  const clips: { [name: string]: BonesClip } = {};
  for (const [k, v] of Object.entries(c)) clips[k] = readClip(v, at.field("clips").field(k));
  return { fps: number(o.fps, at.field("fps"), { min: 1, max: 120 }), clips };
}

export const BONES: Versions<Bones> = { structure: "bones", current: 1, migrate: {}, read: readBones };

export function readBonesFile(file: string, value: Json): Bones {
  return readFile(BONES, file, value);
}

/** The clip's pose at `t` seconds: its frames blended (each turn lerped), past its end its last frame (or round
 *  again, a looping one). */
export function sampleBones(b: Bones, c: BonesClip, t: number): PosedBone[] {
  const n = c.frames.length;
  const f = Math.max(0, c.loop && c.length > 0 ? (t % c.length) * b.fps : Math.min(t * b.fps, n - 1));
  const i = Math.min(n - 1, Math.floor(f));
  const j = Math.min(n - 1, i + 1);
  const u = f - i;
  return c.bones.map((bone, k) => {
    const a = c.frames[i][k];
    const z = c.frames[j][k];
    return { bone, turn: { pitch: a[0] + (z[0] - a[0]) * u, yaw: a[1] + (z[1] - a[1]) * u, roll: a[2] + (z[2] - a[2]) * u } };
  });
}
