// A rigged enemy on screen: each part of its rig a model following the enemy (gfx.world.model + follow: the game
// moves it with the enemy, its offset and turn from the enemy's facing), posed every frame from the clip it plays:
// `walk` while it moves (faster as it runs), `attack` while the game's behaviour for it attacks, `hit` when it is hit,
// `death` once it falls (held), `idle` otherwise (`walk`, `attack` and `idle` are chosen here, in stepRig; the others
// are played by the system that knows: playClip); 0.15 s blends from one clip to the next. A clip's marks play the
// enemy's sounds of their names on it.

import gfx from "longshot/gfx";

import type { Mesh } from "./rig.ts";
import { mix, place, sample } from "./pose.ts";
import type { Pose, Rig } from "./rig.ts";

type Model = Awaited<ReturnType<typeof gfx.model>>;
type Shape = ReturnType<typeof gfx.world.model>;
type Actor = Parameters<Shape["follow"]>[0];

const BLEND = 0.15;
/** Its speed (metres a second) the walk clip was keyed for: faster, it plays faster. */
const WALK = 1.6;

export type Rigged = {
  readonly rig: Rig;
  readonly mesh: Mesh;
  readonly shapes: Shape[];
  clip: string;
  t: number;
  rate: number;
  /** What it showed when the clip changed, faded out over BLEND. */
  from: Pose[] | null;
  fade: number;
  shown: Pose[];
  dead: boolean;
};

/** Its parts made, following the actor, in their rest pose. Null when a part's model is not loaded. */
export function rigOn(actor: Actor, rig: Rig, mesh: Mesh, models: ReadonlyMap<string, Model>): Rigged | null {
  if (rig.parts.some((p) => !models.has(p.file))) return null;
  const r: Rigged = { rig, mesh, shapes: [], clip: "idle", t: 0, rate: 1, from: null, fade: 0, shown: rig.parts.map((p) => p.rest), dead: false };
  for (const p of rig.parts) {
    const { at, rotation } = place(p.rest, mesh.scale, mesh.yaw, mesh.offset);
    const s = gfx.world.model(models.get(p.file)!, at, { ...rotation, scale: mesh.scale });
    s.follow(actor);
    r.shapes.push(s);
  }
  return r;
}

export function releaseRig(r: Rigged): void {
  for (const s of r.shapes) s.release();
  r.shapes.length = 0;
}

/** Plays a clip from its start (a clip it lacks: nothing changes). */
export function playClip(r: Rigged, clip: string, rate = 1): void {
  // (a clip of its own: `clips` is a plain object, and a name such as "constructor" is not one of its clips)
  if (!Object.hasOwn(r.rig.clips, clip) || r.dead) return;
  if (clip === "death") r.dead = true;
  r.from = r.shown;
  r.fade = BLEND;
  r.clip = clip;
  r.t = 0;
  r.rate = rate;
}

const once = (r: Rigged): boolean => !r.rig.clips[r.clip].loop;

/** One frame: the clip chosen from what the enemy does, moved on by `dt`, its marks' sounds told to `sound`, its
 *  parts posed. */
export function stepRig(r: Rigged, dt: number, a: { speed: number | null; behaviour: string | null }, sound: (name: string) => void): void {
  const clip = r.rig.clips[r.clip];
  const busy = once(r) && (r.dead || r.t < clip.length);
  if (!busy) {
    const moving = (a.speed ?? 0) > 0.4;
    if (a.behaviour && /attack/i.test(a.behaviour) && r.rig.clips.attack) playClip(r, "attack");
    else if (moving && r.rig.clips.walk) {
      const rate = Math.min(1.8, Math.max(0.6, (a.speed ?? WALK) / WALK));
      if (r.clip !== "walk") playClip(r, "walk", rate);
      else r.rate = rate;
    } else if (r.clip !== "idle") playClip(r, "idle");
  }
  const c = r.rig.clips[r.clip];
  const before = r.t;
  r.t += dt * r.rate;
  for (const m of c.marks) {
    const crossed = c.loop && c.length > 0
      ? Math.floor((r.t - m.at) / c.length) > Math.floor((before - m.at) / c.length) || (before === 0 && m.at === 0)
      : (before < m.at || (before === 0 && m.at === 0)) && r.t >= m.at;
    if (crossed) sound(m.name);
  }
  let poses = sample(c, r.rig.fps, r.t);
  if (r.from && r.fade > 0) {
    r.fade = Math.max(0, r.fade - dt);
    const u = 1 - r.fade / BLEND;
    const from = r.from;
    poses = poses.map((p, i) => mix(from[i], p, u));
    if (r.fade === 0) r.from = null;
  }
  r.shown = poses;
  poses.forEach((p, i) => {
    const { at, rotation } = place(p, r.mesh.scale, r.mesh.yaw, r.mesh.offset);
    r.shapes[i]?.moveTo(at);
    r.shapes[i]?.setRotation(rotation);
  });
}
