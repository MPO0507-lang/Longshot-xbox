// The campaign's own moves for an enemy, run on top of the game enemy's own behaviour (actors.write's setters, the
// game's own way to move a character; Link hit through the game's own damage path, actors.damage, as from the foe, so
// his defense, Heart protection and the damage rules see it).
//
// A move is data (game/mods/campaign-battles/docs/enemy.md, "Moves"): a list of steps run in order, each frame as far as the next step that
// takes time. `aim` fixes the point it aims at (where Link stands), `ring` shows its telegraph on the ground, `wait`
// waits (seconds, or a mark of the clip playing, or its end), `clip`/`anim`/`pose` move its body (its own clips, a game
// animation state, bones held), `sound` plays one of its sounds, `leap` arcs it to the aimed point, `dash` rushes it at
// Link, `hit` strikes Link within a radius (his shield, up and facing the blow, takes a shieldable one), `spawn`
// throws a thing of its own at him, `guard` makes Link's hits do nothing for a while.
// When each is taken is data too: its `range`, its `every` seconds (its `first` before the first), the enemy's `pick`
// (the first ready in its list, or at random by their `odds`), the enemy's `rest` after any move.
// An enemy with a `walk` walks to Link itself between its moves: the campaign holds its place each frame (a game
// enemy's own charge, a lunge of metres in a moment, overruled), stepping it toward him at its speed until it is
// `near`, turned to him, its body in its walk's game animation. It walks once the game has made it appear (its
// behaviour past the game's `Appear`, which waits for its own animation to end: a walk played over it would hold the
// game's AI in it for good); while it walks the game's own plays of its body are cancelled (runtime.ts's rules), and
// once it stops, its body is the game's AI's again (its own waiting, its blows), so it never walks on the spot.
// Its `cues` play its sounds on its clips' marks and times, and on its game animation states' times.

import type { Actor } from "longshot";
import gfx from "longshot/gfx";

import type {
  Cue,
  Enemy,
  Impact,
  Move,
  Place,
  PosedBone,
  Step,
} from "../vendor/@longshot/campaign-lib@0.1.0/dist/battles/enemy.js";
import { type Bones, sampleBones } from "../vendor/@longshot/campaign-lib@0.1.0/dist/battles/bones.js";
import { onGround } from "../vendor/@longshot/campaign-lib@0.1.0/dist/data/ground.js";

type Model = Awaited<ReturnType<typeof gfx.model>>;
type Shape = ReturnType<typeof gfx.world.model>;
type V = { x: number; y: number; z: number };

export type Foe = {
  readonly actor: Actor;
  readonly position: V;
};
export type World = {
  readonly link: V | null;
  /** Link hit by a move of `from`: `damage` quarter hearts, through the game's own damage path. */
  hurt(damage: number, from: Actor): void;
  /** Whether Link's shield is up and faces a blow coming from `from`. */
  blocks(from: V): boolean;
  sound(name: string, at: V | null): void;
  readonly models: ReadonlyMap<string, Model>;
  /** Its rig plays this clip (`attack`), when it has a rig. */
  clip?(name: string): void;
  /** Its own body posed: these bones turned on top of its animation; none, its pose let go. */
  pose?(bones: readonly PosedBone[]): void;
  /** Its body's clips (its enemy's `bones`), once read. */
  readonly bones?: Bones;
  /** The controller's rumble (a blow felt). */
  rumble?(strength: number, seconds: number): void;
  /** Its body's game animation: the state playing now, and one asked to play (a walk's `state`, an `anim` step). */
  state?(): string | null;
  animate?(state: string): void;
  /** What the game's own behaviour does with it now (`info().behaviour`: `Appear`, `Wait`...), when known. */
  behaviour?(): string | null;
  /** Link's hits on it made nothing until the returned function is called (a `guard` step). */
  guard?(): (() => void) | null;
};

/** A shockwave spreading: its ring redrawn bigger each frame until its time is up. */
export type Wave = {
  readonly at: V;
  readonly radius: number;
  readonly time: number;
  readonly color: string;
  t: number;
  ring: Shape | null;
};

/** A move running: the step it is at, the seconds into that step, the point it aims at, its rings. */
type Run = {
  readonly m: Move;
  i: number;
  t: number;
  aim: V | null;
  /** Where it stood as it started (a leap: as it took off): where a blow of it comes from, for Link's shield. */
  from: V;
  readonly rings: { readonly shape: Shape; readonly at: Place }[];
  /** The clip a `wait` for its end waits on. */
  waiting: string | null;
  /** It moves itself (a leap, a dash): not held by its walk while it runs. */
  readonly free: boolean;
};

export type Moves = {
  readonly cool: number[];
  pause: number;
  run: Run | null;
  /** Where the campaign holds a walking enemy (null until its first frame), and how fast it walks now. */
  held: V | null;
  walking: number;
  /** The clip of its body playing (a `clip` step's, of its `bones`), seconds into it. */
  body: { readonly clip: string; t: number } | null;
  /** Its game animation state as last seen, seconds into it (its cues). */
  state: { readonly name: string; t: number } | null;
  /** Its blows' shockwaves still spreading (a hit's `impact`). */
  readonly waves: Wave[];
  /** Its guard let down (a `guard` step's), and the seconds it is still up. */
  unguard: (() => void) | null;
  guarding: number;
};
/** A thing thrown (a `spawn` step's), flying: `damage` is what it does to Link, its enemy's attack counted in. */
export type Bone = {
  readonly shape: Shape;
  pos: V;
  readonly dir: V;
  readonly speed: number;
  left: number;
  spin: number;
  readonly radius: number;
  readonly damage: number;
  readonly shieldable: boolean;
  readonly yaw: number;
  readonly from: Actor;
};

const FLASH = "#ffd060";
const flat = (a: V, b: V) => Math.hypot(a.x - b.x, a.z - b.z);
const yawTo = (a: V, b: V) => (Math.atan2(b.x - a.x, b.z - a.z) * 180) / Math.PI;

export const movesFor = (e: Enemy): Moves => ({
  cool: e.moves.map((m) => m.first),
  pause: 0,
  run: null,
  held: null,
  walking: 0,
  body: null,
  state: null,
  waves: [],
  unguard: null,
  guarding: 0,
});

/** Whether one of its moves is on (the clip player can leave it be). */
export const moving = (s: Moves): boolean => s.run !== null;

/** The body clip on: its pose at its time given to the body; let go at its end (a looping one plays on). */
function playBody(e: Enemy, s: Moves, dt: number, w: World): void {
  const b = s.body;
  const c = b && w.bones?.clips[b.clip];
  if (!b || !c || !w.bones) return;
  // (its first frame counts from before its start: a cue or a mark at 0 s is heard, as a state's is)
  const before = b.t > 0 ? b.t : -1;
  b.t += dt;
  if (c.loop && c.length > 0) {
    // (a looping clip's cues are heard on each pass: its time round its length, the pass's end and the next one's
    //  start both heard on the frame that goes round)
    const from = before < 0 ? -1 : before % c.length;
    const to = b.t % c.length;
    if (before >= 0 && Math.floor(b.t / c.length) > Math.floor(before / c.length)) {
      cue(e.cues[b.clip], from, c.length, c.marks, w);
      cue(e.cues[b.clip], -1, to, c.marks, w);
    } else cue(e.cues[b.clip], from, to, c.marks, w);
  } else cue(e.cues[b.clip], before, b.t, c.marks, w);
  if (!c.loop && b.t >= c.length) {
    s.body = null;
    w.pose?.([]);
    return;
  }
  w.pose?.(sampleBones(w.bones, c, b.t));
}

/** Its cues of a clip or a state that fall in (before, now]: each sound once, or each `every` seconds from its time. */
function cue(
  cues: readonly Cue[] | undefined,
  before: number,
  now: number,
  marks: readonly { at: number; name: string }[],
  w: World,
): void {
  if (!cues) return;
  for (const c of cues) {
    const at = c.at ?? marks.find((m) => m.name === c.mark)?.at;
    if (at === undefined) continue;
    if (!c.every) {
      if (at > before && at <= now) w.sound(c.sound, null);
      continue;
    }
    // (the first time past `before`, then each `every`, up to `now`)
    let k = Math.max(0, Math.floor((before - at) / c.every) + 1);
    for (let t = at + k * c.every; t <= now; t = at + ++k * c.every) if (t > before) w.sound(c.sound, null);
  }
}

/** Its game animation state followed: a new one counted from 0, its cues played as it goes. */
function followState(e: Enemy, s: Moves, dt: number, w: World): void {
  if (!w.state || !Object.keys(e.cues).length) return;
  const name = w.state();
  if (!name) {
    s.state = null;
    return;
  }
  if (s.state?.name !== name) {
    s.state = { name, t: 0 };
    cue(e.cues[name], -1, 0, [], w);
    return;
  }
  const before = s.state.t;
  s.state.t += dt;
  cue(e.cues[name], before, s.state.t, [], w);
}

/** A blow felt at `at`: its impact's shockwave set spreading, the controller rumbled. */
function impact(s: Moves, i: Impact | undefined, at: V, w: World): void {
  if (!i) return;
  if (i.ring) s.waves.push({ at, radius: i.ring.radius, time: i.ring.time, color: i.ring.color, t: 0, ring: null });
  if (i.rumble) w.rumble?.(i.rumble.strength, i.rumble.seconds);
}

/** The shockwaves spread on: each ring redrawn at its radius by now (fading out as it goes), let go at its time. */
function spread(s: Moves, dt: number): void {
  for (let k = s.waves.length - 1; k >= 0; k--) {
    const v = s.waves[k];
    v.t += dt;
    v.ring?.release();
    v.ring = null;
    if (v.t >= v.time) {
      s.waves.splice(k, 1);
      continue;
    }
    const u = v.t / v.time;
    v.ring = gfx.world.circle({ x: v.at.x, y: v.at.y + 0.06, z: v.at.z }, Math.max(0.1, v.radius * Math.sqrt(u)), {
      color: v.color,
      width: Math.max(1, 8 * (1 - u)),
      occlude: "none",
    });
  }
}

function endRun(s: Moves): void {
  for (const r of s.run?.rings ?? []) r.shape.release();
  s.run = null;
}

export function stopMoves(s: Moves): void {
  endRun(s);
  s.walking = 0;
  s.body = null;
  s.state = null;
  for (const v of s.waves) v.ring?.release();
  s.waves.length = 0;
  s.unguard?.();
  s.unguard = null;
  s.guarding = 0;
}

const PLACED = 3;
/** The game's behaviour of a foe made to appear: it waits for its own animation, so the walk waits for it to end. */
export const APPEARING = "Appear";

/** A walking enemy's frame: held where the campaign has it, stepped toward Link while he is farther than `near` and
 *  no move is on, turned to him. A move that moves it itself (a leap, a dash) leaves it where it takes it. */
function walk(e: Enemy, s: Moves, foe: Foe, dt: number, w: World): void {
  const wk = e.walk;
  if (!wk) return;
  // (more than 3 m from where it is held in a frame: placed there, by the game or a test, not a step or a charge of its
  // own, which come a metre a frame at most: held there from now on)
  if (
    !s.held ||
    s.run?.free ||
    Math.hypot(foe.position.x - s.held.x, foe.position.y - s.held.y, foe.position.z - s.held.z) > PLACED
  ) {
    s.held = { ...foe.position };
    s.walking = 0;
    return;
  }
  s.walking = 0;
  const l = w.link;
  if (l && w.behaviour?.() === APPEARING) {
    foe.actor.setPosition(s.held);
    return;
  }
  if (l) {
    const d = flat(s.held, l);
    if (!moving(s) && d > wk.near) {
      const step = Math.min(wk.speed * dt, d - wk.near);
      s.held = {
        x: s.held.x + ((l.x - s.held.x) / d) * step,
        y: s.held.y,
        z: s.held.z + ((l.z - s.held.z) / d) * step,
      };
      s.walking = wk.speed;
      // (the game's AI plays its own states while it stands; walked by the campaign, its walk is played again)
      if (wk.state && w.state?.() !== wk.state) w.animate?.(wk.state);
    }
    // (stopped: out of its walk's state into its standing one, not walking on the spot; a move's own state is left)
    if (!s.walking && wk.stand && wk.state && w.state?.() === wk.state) w.animate?.(wk.stand);
    if (!moving(s)) foe.actor.setRotation({ yaw: yawTo(s.held, l), pitch: 0, roll: 0 });
  }
  foe.actor.setPosition(s.held);
}

/** Which of its moves starts now: the ready ones in Link's range, the first of them or one at random by their odds. */
function pick(e: Enemy, s: Moves, d: number): number {
  const ready = e.moves.flatMap((m, k) => (s.cool[k] === 0 && d >= m.range[0] && d <= m.range[1] ? [k] : []));
  if (!ready.length) return -1;
  if (e.pick === "first") return ready[0];
  const odds = ready.filter((k) => e.moves[k].odds > 0);
  const total = odds.reduce((n, k) => n + e.moves[k].odds, 0);
  if (total <= 0) return -1;
  let r = Math.random() * total;
  for (const k of odds) if ((r -= e.moves[k].odds) < 0) return k;
  return odds[odds.length - 1];
}

export function stepMoves(e: Enemy, s: Moves, foe: Foe, dt: number, w: World, bones: Bone[]): void {
  for (let i = 0; i < s.cool.length; i++) s.cool[i] = Math.max(0, s.cool[i] - dt);
  if (s.guarding > 0 && (s.guarding -= dt) <= 0) {
    s.unguard?.();
    s.unguard = null;
  }
  playBody(e, s, dt, w);
  followState(e, s, dt, w);
  spread(s, dt);
  walk(e, s, foe, dt, w);
  if (s.run) return runSteps(e, s, s.run, foe, dt, w, bones);
  s.pause = Math.max(0, s.pause - dt);
  if (s.pause > 0 || !w.link) return;
  const i = pick(e, s, flat(foe.position, w.link));
  if (i < 0) return;
  const m = e.moves[i];
  s.cool[i] = m.every;
  s.run = {
    m,
    i: 0,
    t: 0,
    aim: null,
    from: { ...(s.held ?? foe.position) },
    rings: [],
    waiting: null,
    free: m.steps.some((x) => x.step === "leap" || x.step === "dash"),
  };
  // (its first steps at once, up to one that takes time: that one counts from the next frame)
  runSteps(e, s, s.run, foe, 0, w, bones);
}

/** The move run on: its instant steps one after the other, a step that takes time given this frame's seconds. */
function runSteps(e: Enemy, s: Moves, r: Run, foe: Foe, dt: number, w: World, bones: Bone[]): void {
  const here = () => s.held ?? foe.position;
  if (r.m.face !== "none" && !(r.free && r.m.steps[r.i]?.step === "leap")) {
    const to = r.m.face === "aim" && r.aim ? r.aim : w.link;
    // (not once it stands on it: landed on the aimed point, it keeps the facing it landed with)
    if (to && flat(here(), to) > 0.2) foe.actor.setRotation({ yaw: yawTo(here(), to), pitch: 0, roll: 0 });
  }
  let left = dt;
  while (s.run === r) {
    const st = r.m.steps[r.i];
    if (!st) {
      endRun(s);
      s.pause = e.rest;
      return;
    }
    if (!step(e, s, r, st, foe, left, w, bones)) return;
    r.i++;
    r.t = 0;
    r.waiting = null;
    left = 0;
  }
}

/** One step: done (true), or still taking its time (false). */
function step(e: Enemy, s: Moves, r: Run, st: Step, foe: Foe, dt: number, w: World, bones: Bone[]): boolean {
  const here = () => s.held ?? foe.position;
  const at = (p: Place): V | null => (p === "self" ? here() : r.aim);
  switch (st.step) {
    case "aim": {
      if (!w.link) return true;
      const to = { ...w.link };
      r.aim = to;
      // (where Link stood may be in the air, a jump or a ledge's edge: the point on the ground under it, once the
      //  navmesh answers, its rings moved there; not once the move has used it)
      void onGround(to).then((g) => {
        if (s.run !== r || r.aim !== to || r.m.steps.slice(0, r.i).some((x) => x.step === "leap" || x.step === "hit"))
          return;
        r.aim = { x: g.x, y: g.y, z: g.z };
        for (const ring of r.rings) if (ring.at === "aim") ring.shape.moveTo({ x: g.x, y: g.y + 0.05, z: g.z });
      });
      return true;
    }
    case "ring": {
      const p = at(st.at);
      if (p)
        r.rings.push({
          shape: gfx.world.circle({ x: p.x, y: p.y + 0.05, z: p.z }, st.radius, {
            color: st.color,
            width: 4,
            occlude: "none",
          }),
          at: st.at,
        });
      return true;
    }
    case "wait": {
      r.t += dt;
      if (st.seconds !== undefined) return r.t >= st.seconds;
      const b = s.body;
      const c = b && w.bones?.clips[b.clip];
      if (!b || !c) return true;
      if (st.mark === "end") {
        r.waiting ??= b.clip;
        return b.clip !== r.waiting;
      }
      const mark = c.marks.find((m) => m.name === st.mark);
      return !mark || b.t >= mark.at;
    }
    case "anim":
      w.animate?.(st.state);
      return true;
    case "clip":
      if (w.bones?.clips[st.clip]) s.body = { clip: st.clip, t: 0 };
      else w.clip?.(st.clip);
      return true;
    case "pose":
      w.pose?.(st.bones);
      return true;
    case "sound":
      w.sound(st.sound, st.at === "aim" ? r.aim : null);
      return true;
    case "leap": {
      const to = r.aim;
      if (!to) return true;
      if (r.t === 0 && dt === 0) r.from = { ...foe.position };
      r.t += dt;
      const u = Math.min(1, r.t / st.time);
      const lift = 4 * st.height * u * (1 - u);
      foe.actor.setPosition({
        x: r.from.x + (to.x - r.from.x) * u,
        y: r.from.y + (to.y - r.from.y) * u + lift,
        z: r.from.z + (to.z - r.from.z) * u,
      });
      return u >= 1;
    }
    case "dash": {
      r.t += dt;
      const l = w.link;
      if (l) {
        const p = foe.position;
        const d = flat(p, l);
        const stop = e.walk?.near ?? 1;
        const go = Math.min(st.speed * dt, Math.max(0, d - stop));
        if (go > 0) foe.actor.setPosition({ x: p.x + ((l.x - p.x) / d) * go, y: p.y, z: p.z + ((l.z - p.z) / d) * go });
      }
      return r.t >= st.seconds;
    }
    case "hit": {
      const p = at(st.at);
      if (!p) return true;
      impact(s, st.impact, p, w);
      if (w.link && flat(w.link, p) <= st.radius && Math.abs(w.link.y - p.y) < 2.5) {
        // (the blow comes from the foe: round it, from where it stands; at the aimed point, from where it leapt)
        const from = st.at === "self" ? p : r.from;
        if (st.shieldable && w.blocks(from)) w.sound("blocked", w.link);
        else w.hurt(st.damage, foe.actor);
      }
      for (const ring of r.rings) if (ring.at === st.at) ring.shape.setStyle({ color: FLASH });
      return true;
    }
    case "spawn": {
      const model = w.models.get(st.mesh);
      const l = w.link;
      if (!model || !l) return true;
      const p = foe.position;
      // (its own axes: forward toward Link, as it faces him; right, up)
      const n0 = flat(p, l) || 1;
      const f = { x: (l.x - p.x) / n0, z: (l.z - p.z) / n0 };
      const [rt, up, fw] = st.from;
      const from = { x: p.x + f.x * fw - f.z * rt, y: p.y + up, z: p.z + f.z * fw + f.x * rt };
      const target = { x: l.x, y: l.y + 0.9, z: l.z };
      const n = Math.hypot(target.x - from.x, target.y - from.y, target.z - from.z) || 1;
      const dir = { x: (target.x - from.x) / n, y: (target.y - from.y) / n, z: (target.z - from.z) / n };
      const yaw = yawTo(from, target);
      const shape = gfx.world.model(model, from, { yaw });
      // (its hit is the enemy's: times its attack here, as a `hit` step's is where it is dealt; the thing flies on by
      //  itself, with no enemy to ask once it lands)
      const damage = Math.max(0, Math.round(st.damage * e.stats.attack));
      bones.push({
        shape,
        pos: from,
        dir,
        speed: st.speed,
        left: st.reach,
        spin: 0,
        radius: st.radius,
        damage,
        shieldable: st.shieldable,
        yaw,
        from: foe.actor,
      });
      return true;
    }
    case "guard": {
      s.unguard?.();
      s.unguard = w.guard?.() ?? null;
      s.guarding = st.seconds;
      return true;
    }
  }
}

/** The thrown bones flown on: a bone that passes within its radius of Link hits him (and clacks there), or his shield
 *  when it is up and faces the bone (a shieldable one: it clacks off it, no hit); one that has flown its distance is
 *  let go. */
export function stepBones(bones: Bone[], dt: number, w: World, clack: (at: V) => void): void {
  for (let i = bones.length - 1; i >= 0; i--) {
    const b = bones[i];
    const step = b.speed * dt;
    b.pos = { x: b.pos.x + b.dir.x * step, y: b.pos.y + b.dir.y * step, z: b.pos.z + b.dir.z * step };
    b.left -= step;
    b.spin = (b.spin + 900 * dt) % 360;
    b.shape.moveTo(b.pos);
    b.shape.setRotation({ yaw: b.yaw, pitch: 0, roll: b.spin - 180 });
    const l = w.link;
    const hit = l !== null && Math.hypot(b.pos.x - l.x, b.pos.y - (l.y + 0.9), b.pos.z - l.z) <= b.radius;
    if (hit) {
      // (where it came from: back along its flight)
      const back = { x: b.pos.x - b.dir.x * 2, y: b.pos.y, z: b.pos.z - b.dir.z * 2 };
      if (!(b.shieldable && w.blocks(back))) w.hurt(b.damage, b.from);
      clack(b.pos);
    }
    if (hit || b.left <= 0) {
      b.shape.release();
      bones.splice(i, 1);
    }
  }
}
