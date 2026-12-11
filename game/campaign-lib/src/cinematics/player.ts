// (shared code of the cinematics submod: it runs in the mod that plays a cinematic, with that mod's permissions:
// camera.write, gfx.world, audio, actors.read, actors.write, actors.animate)
// A cinematic played in the game (cinematic.ts): the camera the cinematic's (camera.override: its eye, the point it
// looks at and its field of view, sampled between the file's frames each game frame), its props drawn (a campaign
// item's mesh, gfx.world.model), its pictures standing in the world (gfx.world.billboard, scattered round their
// emitter or along a bone of Link's, rising and flickering), and its events done as their time comes (a sound of its
// folder played, a flag set, Link's body or an NPC's (the campaign's, or one of the game's own by its actor's name, the
// nearest to the origin) playing a state held through until the next, an item's look staged). The mod
// that plays it says where its origin is, what a flag or a look is, and which mesh an item has (the hooks): the player
// knows no campaign. Skipped (`skip`: a run that leaves it out), it ends as it would have: Link put on his mark, the
// timeline's flags, poses and looks done in their order and given back as at its end, with no camera, picture or sound.

import { animSlots, animation, clearAnimationRules, list as actorList, play, pose, setAnimationRules, setPosition, setRotation } from "longshot/actors";
import audio from "longshot/audio";
import camera from "longshot/camera";
import gfx from "longshot/gfx";
import type { Actor, CameraOverride, Vec3 } from "longshot";

import type { CineEvent, Cinematic, Vec } from "./cinematic.ts";

export type CinematicHooks = {
  /** Where the origin is in the game (metres) and which way it faces (degrees about y, 0 facing +z). */
  readonly origin: { readonly at: Vec3; readonly face: number };
  /** A file of the cinematic's folder, as the playing mod reads it (`scenes/altar-kindled/strike.wav`). */
  readonly file: (name: string) => string;
  /** Link's actor, if the game lists him. */
  readonly link: () => Actor | undefined;
  /** An item's mesh (its file, as the playing mod reads it), for a prop. */
  readonly meshOf: (item: string) => string | undefined;
  /** A flag set by the timeline. */
  readonly setFlag: (name: string) => void;
  /** One of the campaign's NPCs where Link is, by its id: its actor and its key (the actors' list's), if it is there. A
   *  character of the game's own is found by the player itself (its actor's name, the nearest to the origin). */
  readonly npc?: (id: string) => { readonly actor: Actor; readonly key: string } | undefined;
  /** An item's look on Link staged (hidden, its effects scaled over `over` seconds); given back at the end. */
  readonly stageLook?: (item: string, want: { hidden?: boolean; effects?: number; over?: number }) => void;
  readonly log: (line: string) => void;
  /** Skipped: only what stays after it (Link's place, its flags, its looks given back), in its first frames. */
  readonly skip?: boolean;
};

export type Playing = {
  /** Plays `dt` seconds more; false once it is over (then stopped). */
  frame(dt: number): boolean;
  /** Stops it: the camera given back, everything it drew taken away, Link's body and the looks given back; before its
   *  end, its sounds still heard stopped too. */
  stop(): void;
  /** Skipped from here (the player's skip): the next frame ends it as it would have ended, its events not yet done
   *  (all but its sounds) done in their order. */
  skip(): void;
};

type Shape = ReturnType<typeof gfx.world.billboard>;
type Model = ReturnType<typeof gfx.world.model>;
type M = readonly number[];
type Bone = { readonly alias: string | null; readonly parent: number; readonly rotation: { yaw: number; pitch: number; roll: number }; readonly translation: Vec3 };

const RAD = Math.PI / 180;
/** How far (a fraction) a picture's size may move before its billboard is made again at its new size. */
const SIZE_STEP = 0.12;
/** At most this many billboards made in a frame (each made costs the API's time): the rest wait a frame, standing as
 *  they were. */
const MAKES = 2;
/** Metres Link is lifted to be put at his place over a step. */
const LIFT = 0.6;
/** Link's pose read every this many frames at most (each read costs 1 to 3 ms). */
const POSE_EVERY = 3;
/** A sprite's alpha set in this many steps. */
const ALPHA_STEPS = 8;

function mul(a: M, b: M): number[] {
  const out: number[] = [];
  for (let r = 0; r < 3; r++) for (let c = 0; c < 3; c++) out.push(a[r * 3] * b[c] + a[r * 3 + 1] * b[3 + c] + a[r * 3 + 2] * b[6 + c]);
  return out;
}
const ry = (d: number): M => [Math.cos(d * RAD), 0, Math.sin(d * RAD), 0, 1, 0, -Math.sin(d * RAD), 0, Math.cos(d * RAD)];
const rx = (d: number): M => [1, 0, 0, 0, Math.cos(d * RAD), -Math.sin(d * RAD), 0, Math.sin(d * RAD), Math.cos(d * RAD)];
const rz = (d: number): M => [Math.cos(d * RAD), -Math.sin(d * RAD), 0, Math.sin(d * RAD), Math.cos(d * RAD), 0, 0, 0, 1];
/** The game's yaw, pitch and roll as a matrix (R = Ry(yaw) Rx(-pitch) Rz(roll)), and back. */
const matrixOf = (r: { yaw: number; pitch: number; roll: number }): M => mul(mul(ry(r.yaw), rx(-r.pitch)), rz(r.roll));
function anglesOf(m: M): { yaw: number; pitch: number; roll: number } {
  const s = Math.max(-1, Math.min(1, m[5]));
  if (Math.abs(s) > 0.99999) return { yaw: Math.atan2(-m[6], m[0]) / RAD, pitch: Math.asin(s) / RAD, roll: 0 };
  return { yaw: Math.atan2(m[2], m[8]) / RAD, pitch: Math.asin(s) / RAD, roll: Math.atan2(m[3], m[4]) / RAD };
}
/** A unit quaternion (x y z w) as a matrix. */
function quatMatrix(x: number, y: number, z: number, w: number): M {
  return [
    1 - 2 * (y * y + z * z), 2 * (x * y - z * w), 2 * (x * z + y * w),
    2 * (x * y + z * w), 1 - 2 * (x * x + z * z), 2 * (y * z - x * w),
    2 * (x * z - y * w), 2 * (y * z + x * w), 1 - 2 * (x * x + y * y),
  ];
}
const apply = (m: M, v: Vec3): Vec3 => ({ x: m[0] * v.x + m[1] * v.y + m[2] * v.z, y: m[3] * v.x + m[4] * v.y + m[5] * v.z, z: m[6] * v.x + m[7] * v.y + m[8] * v.z });
const add = (a: Vec3, b: Vec3): Vec3 => ({ x: a.x + b.x, y: a.y + b.y, z: a.z + b.z });

/** The point `along` (metres, in the bone's axes) of Link's bone named `alias`, in his own space (his feet). */
function onBone(bones: readonly Bone[], alias: string, along: Vec3): Vec3 | undefined {
  let i = bones.findIndex((b) => b.alias === alias);
  if (i < 0) return undefined;
  const chain: Bone[] = [];
  for (let n = 0; i >= 0 && n < bones.length; n++, i = bones[i].parent) chain.unshift(bones[i]);
  let m: M = [1, 0, 0, 0, 1, 0, 0, 0, 1];
  let t: Vec3 = { x: 0, y: 0, z: 0 };
  for (const b of chain) {
    t = add(t, apply(m, b.translation));
    m = mul(m, matrixOf(b.rotation));
  }
  return add(t, apply(m, along));
}

/** A track's values at `t` seconds (its time left out: `[0]` is the first value), mixed in a line between the two keys
 *  around it; before the first and after the last, that key's. */
function sample<T extends readonly number[]>(frames: readonly T[], t: number): number[] {
  let lo = 0;
  let hi = frames.length - 1;
  if (t >= frames[hi][0]) return frames[hi].slice(1);
  if (t <= frames[0][0]) return frames[0].slice(1);
  while (hi - lo > 1) {
    const mid = (lo + hi) >> 1;
    if (frames[mid][0] <= t) lo = mid;
    else hi = mid;
  }
  const a = frames[lo];
  const b = frames[hi];
  const k = (t - a[0]) / (b[0] - a[0]);
  const out: number[] = [];
  for (let n = 1; n < a.length; n++) out.push(a[n] + (b[n] - a[n]) * k);
  return out;
}

/** The sounds loaded, by their file as the playing mod reads it: loaded once for every play of every cinematic, and kept
 *  (a mod may hold 64 sounds: one loaded again at each play would use them up, and the cinematics after go silent;
 *  released at a play's end, its sounds still ringing would be cut). */
const loaded = new Map<string, ReturnType<typeof audio.load>>();
function soundOf(path: string): ReturnType<typeof audio.load> {
  let s = loaded.get(path);
  if (!s) loaded.set(path, (s = audio.load(path)));
  return s;
}

/** A cinematic started: the camera taken now; each `frame` plays on. A start that fails gives the camera back. */
/** How far from a cinematic's origin a character of the game's it names is looked for, in metres. */
export const NPC_NEAR = 60;

export function playCinematic(c: Cinematic, hooks: CinematicHooks): Playing {
  // (skipped: the game's camera stays)
  const view = hooks.skip === true ? null : camera.override();
  try {
    return playOn(c, hooks, view);
  } catch (e) {
    try {
      view?.release();
    } catch {
      // (given back already)
    }
    throw e;
  }
}

function playOn(c: Cinematic, hooks: CinematicHooks, view: CameraOverride | null): Playing {
  const turn = ry(hooks.origin.face);
  /** A point around the origin, in the game. */
  const here = (p: readonly number[]): Vec3 => add(hooks.origin.at, apply(turn, { x: p[0], y: p[1], z: p[2] }));
  let skipping = hooks.skip === true;
  let t = 0;
  let next = 0;
  /** The bodies held (Link's, and each NPC's by its key, as the cinematic names it), as last handed to the game. */
  let linkHeld = false;
  const npcsHeld = new Map<string, string>();
  /** Each held NPC's actor and the state its body played before the cinematic held it (null: none, or not read), asked
   *  of it again as it is given back: the game's behaviour of a character does not always ask for its own state again
   *  (a game NPC stood in the cinematic's last state, or its waiting one, until talked to). */
  const npcsBefore = new Map<string, { actor: Actor; state: string | null }>();
  let ruled = "[]";
  let over = false;
  const looks = new Set<string>();
  const voices: ReturnType<typeof audio.play>[] = [];

  // (the props: each drawn once its mesh is read)
  const props: { shape: Model | null; frames: Cinematic["props"][number]["frames"] }[] = (skipping ? [] : c.props).map((p) => {
    const made: { shape: Model | null; frames: typeof p.frames } = { shape: null, frames: p.frames };
    const mesh = hooks.meshOf(p.item);
    if (!mesh) hooks.log(`cinematics: the prop ${p.item} has no mesh`);
    else {
      gfx
        .model(mesh)
        .then((m) => {
          if (!over) made.shape = gfx.world.model(m, hooks.origin.at, { scale: 0.001, occlude: "hide" });
        })
        .catch((e: unknown) => hooks.log(`cinematics: the prop ${p.item}'s mesh ${mesh}: ${String(e)}`));
    }
    return made;
  });
  // (the pictures: each emitter's billboards, placed each frame; a billboard's size is its own once made, so one is
  // made again at its new size when that has changed by more than SIZE_STEP, and none stands while its size is 0)
  const link0 = hooks.link();
  type Sprite = { shape: Shape | null; made: number; off: Vec3; k: number; phase: number; alpha: number; styled: Shape | null };
  const fx = (skipping ? [] : c.fx).map((x) => ({
    x,
    sprites: Array.from({ length: x.count }, (_, k): Sprite => {
      const a = k * 2.39996;
      const d = x.spread * Math.sqrt((k + 0.5) / x.count);
      return { shape: null, made: 0, off: { x: Math.cos(a) * d, y: (((k * 37) % 11) / 11) * x.spread * 0.3, z: Math.sin(a) * d }, k: (k + 0.5) / x.count, phase: (k * 0.618) % 1, alpha: -1, styled: null };
    }),
  }));
  let makes = 0;
  let bones: readonly Bone[] | null | undefined;
  let poseAge = 0;
  /** The sprite's billboard at `size` metres high, standing at `at`: made again when its size has moved enough. */
  const sized = (x: (typeof fx)[number]["x"], g: Sprite, size: number, at: Vec3): Shape | null => {
    if (size < 0.02) {
      g.shape?.release();
      g.shape = null;
      return null;
    }
    if ((!g.shape || Math.abs(size - g.made) / g.made > SIZE_STEP) && makes < MAKES) {
      makes++;
      g.shape?.release();
      g.shape = gfx.world.billboard(at, { image: hooks.file(x.image), size, occlude: "hide" });
      if (x.bone && link0) g.shape.follow(link0);
      g.made = size;
    } else g.shape?.moveTo(at);
    return g.shape;
  };

  // (Link put where the cinematic starts him, in its first frames. setPosition moves his character controller, which a
  // step's edge stops (the altar's dais): so he is lifted first, then moved across above the ground and let down)
  const mark = c.link ? here(c.link.at) : null;
  let put = 0;
  let putFrames = 0;
  if (mark && link0) {
    try {
      const now = actorList({ type: "Player", limit: 1 })[0]?.position;
      if (now && Math.hypot(now.x - mark.x, now.z - mark.z) > 0.15) {
        if (setPosition(link0, { x: now.x, y: Math.max(now.y, mark.y) + LIFT, z: now.z })) put = 1;
        else hooks.log("cinematics: Link not put at his place");
      }
      if (!setRotation(link0, { yaw: hooks.origin.face + c.link!.face, pitch: 0, roll: 0 })) hooks.log("cinematics: Link not turned (the game turns him itself)");
    } catch (e) {
      // (the start fails: over, so a prop whose mesh is still being read is not drawn after it)
      over = true;
      throw e;
    }
  }
  /** One frame of putting Link: lifted (a frame later), then across, then let down; false once done. */
  const putting = (): boolean => {
    if (put === 0 || !mark || !link0) return false;
    putFrames++;
    if (put === 1 && putFrames >= 4) {
      if (!setPosition(link0, { x: mark.x, y: mark.y + LIFT / 2, z: mark.z })) hooks.log("cinematics: Link not put at his place");
      put = 2;
    } else if (put === 2 && putFrames >= 8) {
      // (put again on his mark a few frames: the move across left him its speed, and he would slide on)
      setPosition(link0, mark);
      if (putFrames >= 18) put = 0;
    }
    return put !== 0;
  };

  /** The game's own plays of the held bodies cancelled (Link's, the NPCs'), or every body given back. */
  const rule = () => {
    const rules = [
      ...(linkHeld ? [{ type: "Player", slot: animSlots.body, cancel: true }] : []),
      ...[...npcsHeld.values()].map((key) => ({ key, slot: animSlots.body, cancel: true })),
    ];
    const now = JSON.stringify(rules);
    if (now === ruled) return;
    try {
      if (rules.length) setAnimationRules(rules);
      else clearAnimationRules();
      ruled = now;
    } catch (e) {
      hooks.log(`cinematics: the bodies ${rules.length ? "not held" : "not given back"}: ${String(e)}`);
    }
  };

  /** The state an actor's body plays now (null: none, or not read: a Longshot without actors.animation). */
  const bodyState = (actor: Actor): string | null => {
    try {
      return animation(actor)?.find((x) => x.slot === animSlots.body)?.name ?? null;
    } catch {
      return null;
    }
  };

  /** NPC `npc`'s body given back (its rules cleared already): the state it played before the cinematic asked for again. */
  const giveBack = (npc: string) => {
    const was = npcsBefore.get(npc);
    npcsBefore.delete(npc);
    if (!was?.state) return;
    try {
      if (!play(was.actor, animSlots.body, was.state)) hooks.log(`cinematics: ${npc}'s own ${was.state} not played again now`);
    } catch (err) {
      hooks.log(`cinematics: ${npc}'s own ${was.state}: ${String(err)}`);
    }
  };

  /** An NPC the cinematic names: one of the campaign's by its id (the playing mod's), or one of the game's own by its
   *  actor's name, the nearest to the origin within NPC_NEAR metres. */
  const npcOf = (who: string): { actor: Actor; key: string } | undefined => {
    if (!/^[A-Z]/.test(who)) return hooks.npc?.(who);
    const found = actorList({ file: who, near: { position: hooks.origin.at, within: NPC_NEAR }, nearest: true, limit: 1 })[0];
    return found ? { actor: found.actor, key: found.key } : undefined;
  };

  const fire = (e: CineEvent) => {
    if ("sound" in e) {
      let s: ReturnType<typeof audio.load>;
      try {
        s = soundOf(hooks.file(e.sound));
      } catch (err) {
        hooks.log(`cinematics: the sound ${e.sound}: ${String(err)}`);
        return;
      }
      voices.push(e.at ? audio.playAt(s, here(e.at as Vec), { volume: e.volume, near: 4, far: 60 }) : audio.play(s, { volume: e.volume }));
    } else if ("set" in e) {
      hooks.setFlag(e.set);
      hooks.log(`cinematics: ${e.set} set`);
    } else if ("play" in e && e.npc !== undefined) {
      if (!e.play) {
        npcsHeld.delete(e.npc);
        rule();
        return giveBack(e.npc);
      }
      const n = npcOf(e.npc);
      if (!n) return hooks.log(`cinematics: ${e.npc} is not here: its ${e.play} not played`);
      // (what it played before: read once, as it is first held)
      if (!npcsBefore.has(e.npc)) npcsBefore.set(e.npc, { actor: n.actor, state: bodyState(n.actor) });
      npcsHeld.set(e.npc, n.key);
      rule();
      try {
        if (!play(n.actor, animSlots.body, e.play)) hooks.log(`cinematics: ${e.npc}'s ${e.play} not played now`);
      } catch (err) {
        hooks.log(`cinematics: ${e.npc}'s ${e.play}: ${String(err)}`);
      }
    } else if ("play" in e) {
      const l = hooks.link();
      linkHeld = e.play !== null;
      rule();
      if (!e.play) return;
      try {
        if (l && !play(l, animSlots.body, e.play)) hooks.log(`cinematics: Link's ${e.play} not played now`);
      } catch (err) {
        hooks.log(`cinematics: Link's ${e.play}: ${String(err)}`);
      }
    } else if (hooks.stageLook) {
      looks.add(e.look);
      hooks.stageLook(e.look, { ...(e.hidden !== undefined ? { hidden: e.hidden } : {}), ...(e.effects !== undefined ? { effects: e.effects } : {}), over: e.over ?? 0 });
    }
  };

  /** Its sounds still heard cut off (skipped, or stopped before its end). */
  const hush = () => {
    for (const v of voices) {
      try {
        v.stop();
      } catch {
        // (over already)
      }
    }
    voices.length = 0;
  };

  const stop = () => {
    if (over) return;
    over = true;
    try {
      view?.release();
    } catch {
      // (given back already)
    }
    for (const p of props) p.shape?.release();
    for (const f of fx) for (const s of f.sprites) s.shape?.release();
    linkHeld = false;
    npcsHeld.clear();
    rule();
    for (const npc of [...npcsBefore.keys()]) giveBack(npc);
    for (const item of looks) hooks.stageLook?.(item, { hidden: false, effects: 1, over: 0.5 });
  };

  const draw = () => {
    if (!view) return;
    makes = 0;
    const cam = sample(c.camera, t);
    view.setPosition(here(cam));
    view.setTarget(here(cam.slice(3, 6)));
    view.setFov(cam[6]);
    for (const p of props) {
      if (!p.shape) continue;
      const s = sample(p.frames, t);
      const q = Math.hypot(s[3], s[4], s[5], s[6]) || 1;
      p.shape.moveTo(here(s));
      p.shape.setRotation(anglesOf(mul(turn, quatMatrix(s[3] / q, s[4] / q, s[5] / q, s[6] / q))));
      p.shape.setScale(Math.max(0.001, s[7]));
    }
    // (Link's pose: read at most every POSE_EVERY frames, the sprites following him meanwhile)
    poseAge++;
    for (const { x, sprites } of fx) {
      const s = sample(x.frames, t);
      const size = s[3];
      // (an emitter showing nothing: its sprites taken away once, and no work for it)
      if (size < 0.02) {
        for (const g of sprites) if (g.shape) {
          g.shape.release();
          g.shape = null;
        }
        continue;
      }
      for (const g of sprites) {
        const life = x.rise > 0 ? (t / x.life + g.phase) % 1 : 0;
        const flick = 1 + 0.12 * Math.sin(t * 17 + g.phase * 40) + 0.06 * Math.sin(t * 37 + g.phase * 13);
        // (a sprite's size is its track's: made again only when that moves; a rising one fades by its alpha)
        const want = size;
        let at: Vec3 | undefined;
        if (x.bone) {
          if (bones === undefined || poseAge >= POSE_EVERY) {
            poseAge = 0;
            const l = hooks.link();
            bones = l ? ((pose(l) as readonly Bone[] | null) ?? null) : null;
          }
          const along = x.along ?? [0, 0, 0.5];
          const len = Math.hypot(...along) || 1;
          const k = g.k + (x.rise * x.life * life) / len;
          at = bones ? onBone(bones, x.bone, { x: along[0] * k + g.off.x * 0.3, y: along[1] * k + g.off.y * 0.3, z: along[2] * k + g.off.z * 0.3 }) : undefined;
        } else {
          const up = x.rise * x.life * life;
          at = here([s[0] + g.off.x * (1 + life), s[1] + g.off.y + up, s[2] + g.off.z * (1 + life)]);
        }
        const shape = at ? sized(x, g, want, at) : null;
        // (flickering by its alpha; a rising one fading as it goes)
        const alpha = Math.max(0, Math.min(1, (x.rise > 0 ? Math.min(1, 2.5 * (1 - life)) * (1 - 0.5 * life) : 1) * (0.85 + 0.15 * (flick - 1) / 0.18)));
        // (its alpha set only when it has moved by a step: each call is the API's time)
        const step = Math.round(alpha * ALPHA_STEPS);
        if (shape && (step !== g.alpha || shape !== g.styled)) {
          g.alpha = step;
          g.styled = shape;
          shape.setStyle({ color: `#ffffff${Math.round((255 * step) / ALPHA_STEPS).toString(16).padStart(2, "0")}` });
        }
      }
    }
  };

  // (its sounds, each loaded once before it plays: one a frame, the timeline held at its start until all are, as a
  // load costs the API a few milliseconds)
  const toLoad = skipping ? [] : [...new Set(c.events.flatMap((e) => ("sound" in e ? [e.sound] : [])))];
  return {
    frame(dt: number): boolean {
      if (over) return false;
      if (skipping) {
        // (Link put as at its start, then every event not yet done but its sounds done in its order, and ended as
        // at its end)
        if (putting()) return true;
        for (const e of c.events.slice(next)) if (!("sound" in e)) fire(e);
        next = c.events.length;
        t = c.length;
        stop();
        return false;
      }
      // (its first frames: Link put, its sounds loaded, the timeline held at its start meanwhile)
      const name = toLoad.shift();
      if (name !== undefined) {
        try {
          soundOf(hooks.file(name));
        } catch (err) {
          hooks.log(`cinematics: the sound ${name}: ${String(err)}`);
        }
      }
      if (putting() || toLoad.length > 0) {
        draw();
        return true;
      }
      t += dt;
      while (next < c.events.length && c.events[next].t <= t) fire(c.events[next++]);
      if (t >= c.length) {
        stop();
        return false;
      }
      draw();
      return true;
    },
    // (stopped from outside, before its end: a map loading, the game out of play. Its sounds stop with it; at its own
    //  end they ring out)
    stop() {
      if (!over) hush();
      stop();
    },
    skip() {
      if (over || skipping) return;
      skipping = true;
      hush();
    },
  };
}
