// The enemy structure, "flame.enemy/3" (game/mods/campaign-battles/docs/enemy.md): an enemy of the campaign, a copy of a game enemy (its
// behaviour) with stats of its own, or one of its own on a carrier (`"from": "own"`: a game enemy used only for its
// life, its hit box and its damage events, its look hidden under the campaign's mesh). How it fights is data: its walk,
// its moves (each a list of steps the battles submod's src/moves.ts runs in order), when each is taken, its sounds and
// the sounds its clips and animations cue. Or (`takes`, version 3) one of the game's enemies changed in place, every one
// of it in every map: only the stats the file states; a file that only names it changes nothing.

import { At, GAME_NAME, ID, type Json, type Localized, type Versions, list, localized, number, object, optional, path, readFile, text } from "../data/read.ts";

export type Stats = {
  /** Its life in quarter hearts. */
  readonly life: number;
  /** Its hits on Link, times this. */
  readonly attack: number;
  /** Link's hits on it, times this (below 1: it takes less). */
  readonly guard: number;
};

export type { Mesh } from "../rigs/rig.ts";
import type { Mesh } from "../rigs/rig.ts";

/** The game enemy an own enemy (`"from": "own"`) is carried by when its data names none: Link's sword hurts it (a
 *  game run, 2026-12-04: the Stalfos takes its hits; the Moblin never does), it stays by day (the Stalchild burrows back
 *  into the ground by day and the game takes it away: a game run, 2026-12-08), it is of a man's size, and its look is
 *  hidden under the enemy's mesh. */
export const DEFAULT_CARRIER = "Enemy_Stalfos";

/** A bone of the game enemy's model turned on top of its own animation (`actors.setPose`, mode add): its name as
 *  `actors.pose` gives it (`Arm_1_R`), the turn in degrees in its own axes. */
export type PosedBone = { readonly bone: string; readonly turn: { readonly pitch: number; readonly yaw: number; readonly roll: number } };

/** A blow felt where it lands: a shockwave `ring` spreading over the ground to `radius` metres in `time` seconds
 *  (`color`), and/or the controller's `rumble` (its strength, 0 to 1, for `seconds`). */
export type Impact = {
  readonly ring?: { readonly radius: number; readonly time: number; readonly color: string };
  readonly rumble?: { readonly strength: number; readonly seconds: number };
};

/** Where a step acts: on the foe itself, or at the point its move aimed at (an `aim` step: where Link stood). */
export type Place = "self" | "aim";

/** One step of a move, run in order (game/mods/campaign-battles/docs/enemy.md, "Steps"). */
export type Step =
  /** The point the move aims at fixed: where Link stands now (on the ground under him, once the navmesh answers). */
  | { readonly step: "aim" }
  /** A ring shown on the ground (the blow's telegraph) until the move ends; a `hit` flashes it. */
  | { readonly step: "ring"; readonly at: Place; readonly radius: number; readonly color: string }
  /** Seconds waited; or until the clip playing passes its mark of that name; or until it ends (`"end"`). */
  | { readonly step: "wait"; readonly seconds?: number; readonly mark?: string }
  /** A game animation state played on its body (`actors.play`: the Stalfos's `Walk`). */
  | { readonly step: "anim"; readonly state: string }
  /** A clip of its own played: its rig's (a mesh of parts), else its `bones`'s on its game body. */
  | { readonly step: "clip"; readonly clip: string }
  /** Bones of its game body turned on top of its animation and held; an empty list lets them go. */
  | { readonly step: "pose"; readonly bones: readonly PosedBone[] }
  /** One of its sounds played on it, or at the aimed point. */
  | { readonly step: "sound"; readonly sound: string; readonly at: Place }
  /** It leaps to the aimed point in an arc: `time` seconds in the air, `height` metres up. */
  | { readonly step: "leap"; readonly time: number; readonly height: number }
  /** It dashes toward Link at `speed` m/s for `seconds` (stopping at its walk's `near`, or a metre). */
  | { readonly step: "dash"; readonly speed: number; readonly seconds: number }
  /** Link within `radius` metres of the place (and 2.5 m of its height) is hit `damage` quarter hearts, unless his
   *  shield takes it (a shieldable blow); `impact` felt there. */
  | { readonly step: "hit"; readonly at: Place; readonly radius: number; readonly damage: number; readonly shieldable: boolean; readonly impact?: Impact }
  /** A thing of its own thrown at Link: `mesh` (a `.glb` of its folder) from `from` ([right, up, forward] metres of
   *  the foe), straight at where he is at `speed` m/s for `reach` metres, spinning; it hits him within `radius`. */
  | { readonly step: "spawn"; readonly mesh: string; readonly from: readonly [number, number, number]; readonly speed: number; readonly reach: number; readonly radius: number; readonly damage: number; readonly shieldable: boolean }
  /** For `seconds`, Link's hits on it do nothing (its guard up: `rules.damageDealt` on its type, then let go). */
  | { readonly step: "guard"; readonly seconds: number };

/** A move of the campaign's own, run by the battles system on top of the game enemy's own (src/moves.ts). */
export type Move = {
  /** Its name (the debug page's, a log's). */
  readonly move: string;
  /** Seconds between two of it, and before its first; how far Link may be (metres) for it to start. */
  readonly every: number;
  readonly first: number;
  readonly range: readonly [number, number];
  /** Its weight when the enemy picks among its ready moves at random (`pick`); a move with 0 is never picked so. */
  readonly odds: number;
  /** Who it turns to while it runs: Link, the aimed point, or neither. */
  readonly face: "link" | "aim" | "none";
  readonly steps: readonly Step[];
};

/** A sound a clip or an animation state cues: at `at` seconds into it (again each `every` seconds while it plays),
 *  or at its mark of that name (a clip of its `bones`). */
export type Cue = { readonly sound: string; readonly at?: number; readonly mark?: string; readonly every?: number };

export type Enemy = {
  readonly id: string;
  readonly name: Localized;
  /** The game's enemy it is a copy of: its behaviour, its attacks, its collision (`Enemy_Stalfos`); for an own
   *  enemy, its carrier. */
  readonly from: string;
  /** One of the campaign's own (`"from": "own"`): its game enemy (`from`) only carries it, its look hidden. */
  readonly own: boolean;
  readonly stats: Stats;
  readonly mesh?: Mesh;
  /** Its sounds by name (`.wav` or `.ogg` files of its folder: `sounds/step.wav`), played on it: a rig clip's marks name them; `hurt` and
   *  `death` play when it is hit and when it falls (an enemy without a rig); its moves' `sound` steps and its cues play the others. */
  readonly sounds: { readonly [name: string]: string };
  readonly moves: readonly Move[];
  /** How it picks a move when more than one is ready: the first in its list, or at random by their odds. */
  readonly pick: "first" | "random";
  /** Seconds it rests after any move. */
  readonly rest: number;
  /** Sounds its clips and animation states cue, by the clip's or the state's name. */
  readonly cues: { readonly [clipOrState: string]: readonly Cue[] };
  /** Its own body's clips (a Blender animation of bones named as the game's skeleton has them: `bones.json`,
   *  flame.bones/1, written by game/mods/campaign-battles/tools/export_bones.py), which its `clip` steps play. */
  readonly bones?: string;
  /** It walks to Link itself, the campaign holding its place each frame (the game enemy's own way of moving
   *  overruled): `speed` metres a second, stopping `near` metres from him. */
  readonly walk?: Walk;
};
/** How it walks: `speed` m/s, stopping `near` m from Link; `state`, the game animation its body plays meanwhile (the
 *  game's own, by its state's name: the Stalfos's `Walk`), and `stand`, the one it is put in once it stops (the
 *  Stalfos's guard stance: the game's AI, its one-shot behaviours cut short by the walk, may not play its own again); a rig
 *  plays its own `walk` clip. */
export type Walk = { readonly speed: number; readonly near: number; readonly state?: string; readonly stand?: string };

/** One of the game's enemies taken (`takes`, version 3): every one of it, in every map, while the campaign is played.
 *  Each stat present changes that part of it, a stat absent stays the game's; with `takes` alone nothing changes. */
export type TakenEnemy = {
  readonly id: string;
  /** The game's enemy (`Enemy_Octorok`). */
  readonly takes: string;
  /** The stats the file states, each in place of the game's: its life (its actor's MaxLife, every one of it), its
   *  hits on Link times `attack`, Link's hits on it times `guard`. */
  readonly stats: Partial<Stats>;
};

/** An enemy file: one of the campaign's (`enemy`), or one of the game's taken (`taken`). */
export type EnemyFile = { readonly enemy: Enemy } | { readonly taken: TakenEnemy };

const GAME_ENEMY = /^Enemy_[A-Za-z0-9_]{1,56}$/;
/** What a taken enemy may say (the rest is the game's own: its look, its moves, its name). */
const TAKEN_FIELDS = ["format", "id", "takes", "stats"];

function readTaken(o: { readonly [key: string]: Json }, at: At): TakenEnemy {
  for (const k of Object.keys(o)) {
    if (TAKEN_FIELDS.includes(k) || k.startsWith("x-")) continue;
    if (k === "from" || k === "carrier") at.field(k).fail("a taken enemy is the game's own: one of its own (a copy), placed apart, is an enemy without takes");
    at.field(k).fail("is not yet for one of the game's enemies taken (its look, moves, sounds and name stay the game's): only its stats");
  }
  const takes = text(o.takes, at.field("takes"), { pattern: GAME_ENEMY });
  const s = o.stats === undefined ? {} : object(o.stats, at.field("stats"), ["life", "attack", "guard"]);
  const sa = at.field("stats");
  const life = optional(s, "life", sa, (x, a) => number(x, a, { min: 1, max: 4000, whole: true }));
  const attack = optional(s, "attack", sa, (x, a) => number(x, a, { min: 0, max: 10 }));
  const guard = optional(s, "guard", sa, (x, a) => number(x, a, { min: 0, max: 10 }));
  return {
    id: text(o.id, at.field("id"), { pattern: ID, max: 20 }),
    takes,
    stats: { ...(life !== undefined ? { life } : {}), ...(attack !== undefined ? { attack } : {}), ...(guard !== undefined ? { guard } : {}) },
  };
}

const NAME = /^[a-z][a-z0-9-]{0,31}$/;
/** The keys of a value that should be an object of free names (sounds, cues): none for one that is not, which `object`
 *  then refuses with its place (`Object.keys(null)` throws a bare TypeError, with no file). */
export const keysOf = (v: Json | undefined): string[] => (v !== null && typeof v === "object" && !Array.isArray(v) ? Object.keys(v) : []);
const bool = (x: Json, a: At): boolean => (typeof x === "boolean" ? x : a.fail("wants true or false"));

function readMesh(v: Json, at: At): Mesh {
  const o = object(v, at, ["file", "rig", "scale", "yaw", "offset", "hideBase"]);
  const file = optional(o, "file", at, (x, a) => path(x, a, [".glb"]));
  const rig = optional(o, "rig", at, (x, a) => path(x, a, ["rig.json"]));
  if ((file === undefined) === (rig === undefined)) at.fail('wants a "file" (one mesh) or a "rig" (parts and clips), not both');
  const off = optional(o, "offset", at, (x, a) => list(x, a, { min: 3, max: 3 }).map((n, i) => number(n, a.index(i), { min: -50, max: 50 })));
  return {
    ...(file !== undefined ? { file } : {}),
    ...(rig !== undefined ? { rig } : {}),
    scale: optional(o, "scale", at, (x, a) => number(x, a, { min: 0.01, max: 100 })) ?? 1,
    yaw: optional(o, "yaw", at, (x, a) => number(x, a, { min: -360, max: 360 })) ?? 0,
    offset: (off as [number, number, number] | undefined) ?? [0, 0, 0],
    hideBase: optional(o, "hideBase", at, bool) ?? true,
  };
}

const range = (v: Json, at: At): [number, number] => {
  const [a, b] = list(v, at, { min: 2, max: 2 }).map((n, i) => number(n, at.index(i), { min: 0, max: 60 }));
  if (a >= b) at.fail("wants its nearer distance first");
  return [a, b];
};

function readImpact(v: Json, at: At): Impact {
  const o = object(v, at, ["ring", "rumble"]);
  const ring = optional(o, "ring", at, (x, a) => {
    const r = object(x, a, ["radius", "time", "color"]);
    return {
      radius: number(r.radius, a.field("radius"), { min: 0.5, max: 20 }),
      time: optional(r, "time", a, (y, b) => number(y, b, { min: 0.05, max: 3 })) ?? 0.35,
      color: optional(r, "color", a, (y, b) => text(y, b, { pattern: /^#[0-9a-fA-F]{6}$/ })) ?? "#e8d9b0",
    };
  });
  const rumble = optional(o, "rumble", at, (x, a) => {
    const r = object(x, a, ["strength", "seconds"]);
    return {
      strength: optional(r, "strength", a, (y, b) => number(y, b, { min: 0, max: 1 })) ?? 0.5,
      seconds: optional(r, "seconds", a, (y, b) => number(y, b, { min: 0.01, max: 2 })) ?? 0.2,
    };
  });
  if (!ring && !rumble) at.fail('does nothing: wants a "ring", a "rumble" or both');
  return { ...(ring ? { ring } : {}), ...(rumble ? { rumble } : {}) };
}

const place = (o: { readonly [k: string]: Json }, at: At, fallback: Place): Place =>
  optional(o, "at", at, (x, a) => (x === "self" || x === "aim" ? x : a.fail('is "self" (the foe) or "aim" (the aimed point)'))) ?? fallback;
const damage = (o: { readonly [k: string]: Json }, at: At) => number(o.damage, at.field("damage"), { min: 1, max: 80, whole: true });
const shieldable = (o: { readonly [k: string]: Json }, at: At) => optional(o, "shieldable", at, bool) ?? true;

/** The steps a move may take, each read from its own object: `{ "<kind>": <its main value>, ...its fields }`. */
const STEPS = ["aim", "ring", "wait", "anim", "clip", "pose", "sound", "leap", "dash", "hit", "spawn", "guard"] as const;

function readStep(v: Json, at: At): Step {
  if (v === null || typeof v !== "object" || Array.isArray(v)) at.fail("wants a step: an object");
  const kinds = STEPS.filter((k) => k in (v as object));
  if (kinds.length !== 1) at.fail(`wants one step kind of ${STEPS.map((k) => `"${k}"`).join(", ")}${kinds.length ? `, not ${kinds.join(" and ")}` : ""}`);
  const kind = kinds[0];
  const o = v as { readonly [k: string]: Json };
  switch (kind) {
    case "aim":
      object(o, at, ["aim"]);
      if (o.aim !== "link") at.field("aim").fail('is "link" (where Link stands)');
      return { step: "aim" };
    case "ring":
      object(o, at, ["ring", "radius", "color"]);
      return {
        step: "ring",
        at: o.ring === "self" || o.ring === "aim" ? o.ring : at.field("ring").fail('is "self" (round the foe) or "aim" (the aimed point)'),
        radius: number(o.radius, at.field("radius"), { min: 0.5, max: 20 }),
        color: optional(o, "color", at, (x, a) => text(x, a, { pattern: /^#[0-9a-fA-F]{6}$/ })) ?? "#ff5a1f",
      };
    case "wait":
      object(o, at, ["wait"]);
      if (typeof o.wait === "number") return { step: "wait", seconds: number(o.wait, at.field("wait"), { min: 0, max: 30 }) };
      return { step: "wait", mark: text(o.wait, at.field("wait"), { pattern: NAME }) };
    case "anim":
      object(o, at, ["anim"]);
      return { step: "anim", state: text(o.anim, at.field("anim"), { pattern: GAME_NAME }) };
    case "clip":
      object(o, at, ["clip"]);
      return { step: "clip", clip: text(o.clip, at.field("clip"), { pattern: NAME }) };
    case "pose":
      object(o, at, ["pose"]);
      return {
        step: "pose",
        bones: list(o.pose, at.field("pose"), { max: 32 }).map((b, i) => {
          const a = at.field("pose").index(i);
          const bo = object(b, a, ["bone", "turn"]);
          const [pitch, yaw, roll] = list(bo.turn, a.field("turn"), { min: 3, max: 3 }).map((n, k) => number(n, a.field("turn").index(k), { min: -720, max: 720 }));
          return { bone: text(bo.bone, a.field("bone"), { pattern: /^[ -~]{1,63}$/ }), turn: { pitch, yaw, roll } };
        }),
      };
    case "sound":
      object(o, at, ["sound", "at"]);
      return { step: "sound", sound: text(o.sound, at.field("sound"), { pattern: NAME }), at: place(o, at, "self") };
    case "leap": {
      object(o, at, ["leap", "height"]);
      return { step: "leap", time: number(o.leap, at.field("leap"), { min: 0.2, max: 3 }), height: optional(o, "height", at, (x, a) => number(x, a, { min: 0, max: 20 })) ?? 3 };
    }
    case "dash":
      object(o, at, ["dash", "speed"]);
      return { step: "dash", seconds: number(o.dash, at.field("dash"), { min: 0.05, max: 5 }), speed: number(o.speed, at.field("speed"), { min: 0.5, max: 30 }) };
    case "hit": {
      object(o, at, ["hit", "radius", "damage", "shieldable", "impact"]);
      const impact = optional(o, "impact", at, readImpact);
      return {
        step: "hit",
        at: o.hit === "self" || o.hit === "aim" ? o.hit : at.field("hit").fail('is "self" (round the foe) or "aim" (the aimed point)'),
        radius: number(o.radius, at.field("radius"), { min: 0.3, max: 20 }),
        damage: damage(o, at),
        shieldable: shieldable(o, at),
        ...(impact ? { impact } : {}),
      };
    }
    case "spawn": {
      object(o, at, ["spawn", "from", "speed", "reach", "radius", "damage", "shieldable"]);
      const from = optional(o, "from", at, (x, a) => list(x, a, { min: 3, max: 3 }).map((n, i) => number(n, a.index(i), { min: -10, max: 10 })));
      return {
        step: "spawn",
        mesh: path(o.spawn, at.field("spawn"), [".glb"]),
        from: (from as [number, number, number] | undefined) ?? [0, 1.3, 0],
        speed: number(o.speed, at.field("speed"), { min: 1, max: 60 }),
        reach: number(o.reach, at.field("reach"), { min: 1, max: 80 }),
        radius: number(o.radius, at.field("radius"), { min: 0.2, max: 5 }),
        damage: damage(o, at),
        shieldable: shieldable(o, at),
      };
    }
    case "guard":
      object(o, at, ["guard"]);
      return { step: "guard", seconds: number(o.guard, at.field("guard"), { min: 0.1, max: 10 }) };
  }
}

function readMove(v: Json, at: At): Move {
  const o = object(v, at, ["move", "every", "first", "range", "odds", "face", "steps"]);
  const every = number(o.every, at.field("every"), { min: 1, max: 120 });
  const steps = list(o.steps, at.field("steps"), { min: 1, max: 32 }).map((s, i) => readStep(s, at.field("steps").index(i)));
  const aims = steps.findIndex((s) => s.step === "aim");
  steps.forEach((s, i) => {
    const needsAim = (s.step === "ring" || s.step === "hit" || s.step === "sound") && s.at === "aim";
    if ((needsAim || s.step === "leap") && (aims < 0 || aims > i)) at.field("steps").index(i).fail('acts at the aimed point: wants an "aim" step before it');
  });
  const face = optional(o, "face", at, (x, a) => (x === "link" || x === "aim" || x === "none" ? x : a.fail('is "link", "aim" or "none"'))) ?? "link";
  return {
    move: text(o.move, at.field("move"), { pattern: NAME }),
    every,
    first: optional(o, "first", at, (x, a) => number(x, a, { min: 0, max: 120 })) ?? every / 2,
    range: range(o.range, at.field("range")),
    odds: optional(o, "odds", at, (x, a) => number(x, a, { min: 0, max: 100 })) ?? 1,
    face,
    steps,
  };
}

function readCues(v: Json, at: At): { [name: string]: Cue[] } {
  const o = object(v, at, keysOf(v));
  const out: { [name: string]: Cue[] } = {};
  for (const [name, l] of Object.entries(o)) {
    const a = at.field(name);
    if (!GAME_NAME.test(name) && !NAME.test(name)) a.fail("is not a clip's or an animation state's name");
    out[name] = list(l, a, { min: 1, max: 16 }).map((c, i) => {
      const ca = a.index(i);
      const co = object(c, ca, ["sound", "at", "mark", "every"]);
      const t = optional(co, "at", ca, (x, b) => number(x, b, { min: 0, max: 60 }));
      const mark = optional(co, "mark", ca, (x, b) => text(x, b, { pattern: NAME }));
      if ((t === undefined) === (mark === undefined)) ca.fail('wants "at" (seconds into it) or "mark" (its mark), one of the two');
      const every = optional(co, "every", ca, (x, b) => number(x, b, { min: 0.1, max: 60 }));
      return { sound: text(co.sound, ca.field("sound"), { pattern: NAME }), ...(t !== undefined ? { at: t } : {}), ...(mark ? { mark } : {}), ...(every ? { every } : {}) };
    });
  }
  return out;
}

function readEnemy(o: { readonly [key: string]: Json }, at: At): Enemy {
  object(o, at, ["format", "id", "name", "from", "carrier", "stats", "mesh", "sounds", "moves", "pick", "rest", "cues", "walk", "bones"]);
  const bones = optional(o, "bones", at, (x, a) => path(x, a, ["bones.json"]));
  const walk = optional(o, "walk", at, (x, a) => {
    const w = object(x, a, ["speed", "near", "state", "stand"]);
    const state = optional(w, "state", a, (y, b) => text(y, b, { pattern: GAME_NAME }));
    const stand = optional(w, "stand", a, (y, b) => text(y, b, { pattern: GAME_NAME }));
    if (stand !== undefined && state === undefined) a.field("stand").fail("goes with a state: the body stands in it once its walk's state stops");
    return {
      speed: number(w.speed, a.field("speed"), { min: 0.2, max: 10 }),
      near: optional(w, "near", a, (y, b) => number(y, b, { min: 0.5, max: 20 })) ?? 2,
      ...(state !== undefined ? { state } : {}),
      ...(stand !== undefined ? { stand } : {}),
    };
  });
  const s = object(o.stats ?? at.field("stats").fail("wants its stats"), at.field("stats"), ["life", "attack", "guard"]);
  const mesh = optional(o, "mesh", at, readMesh);
  const so = optional(o, "sounds", at, (x, a) => object(x, a, keysOf(x))) ?? {};
  if (Object.keys(so).length > 16) at.field("sounds").fail("wants at most 16 sounds");
  const sounds: { [name: string]: string } = {};
  for (const [k, f] of Object.entries(so)) {
    if (!NAME.test(k)) at.field("sounds").field(k).fail("is not a sound name (lower case words with -)");
    sounds[k] = path(f, at.field("sounds").field(k), [".wav", ".ogg"]);
  }
  const moves = (optional(o, "moves", at, (x, a) => list(x, a, { max: 8 })) ?? []).map((m, i) => readMove(m, at.field("moves").index(i)));
  moves.forEach((m, i) =>
    m.steps.forEach((st, k) => {
      const a = at.field("moves").index(i).field("steps").index(k);
      if (st.step === "clip" && !bones && !mesh?.rig) a.fail('plays a clip of its own: wants the enemy\'s "bones" (its game body\'s clips) or a mesh "rig"');
      if (st.step === "sound" && !sounds[st.sound]) a.fail(`plays "${st.sound}": not one of its sounds`);
      // (a wait on a clip, its mark or its end, is a wait on a clip of its `bones` a step before it started: with none
      //  it would pass at once, the move's timing gone without a word; a rig's clip is waited for in seconds)
      if (st.step === "wait" && st.mark !== undefined) {
        if (!bones) a.fail(`waits on a clip ("${st.mark}"): wants the enemy's "bones" (a rig's clip is waited for in seconds)`);
        if (!m.steps.slice(0, k).some((x) => x.step === "clip")) a.fail(`waits on a clip ("${st.mark}"): wants a "clip" step before it`);
      }
    }),
  );
  const cues = optional(o, "cues", at, readCues) ?? {};
  for (const [name, l] of Object.entries(cues)) l.forEach((c, i) => {
    if (!sounds[c.sound]) at.field("cues").field(name).index(i).field("sound").fail(`"${c.sound}" is not one of its sounds`);
    if (c.mark && !bones) at.field("cues").field(name).index(i).field("mark").fail('a mark is a clip\'s of its "bones": wants them');
  });
  // (an own enemy: its game enemy only carries it, and has no look of its own: its mesh is all there is of it)
  const own = o.from === "own";
  if (!own && o.carrier !== undefined) at.field("carrier").fail('carries an own enemy: wants "from": "own"');
  if (own && !mesh) at.field("mesh").fail('an own enemy has no game look: wants its mesh ("from": "own")');
  if (own && mesh && !mesh.hideBase) at.field("mesh").field("hideBase").fail("an own enemy's carrier is never shown: leave it true");
  const from = own
    ? (optional(o, "carrier", at, (x, a) => text(x, a, { pattern: /^Enemy_[A-Za-z0-9_]{1,56}$/ })) ?? DEFAULT_CARRIER)
    : text(o.from, at.field("from"), { pattern: /^Enemy_[A-Za-z0-9_]{1,56}$/ });
  return {
    id: text(o.id, at.field("id"), { pattern: ID, max: 20 }),
    name: localized(o.name ?? at.field("name").fail("wants its name"), at.field("name")),
    from,
    own,
    stats: {
      life: number(s.life, at.field("stats").field("life"), { min: 1, max: 4000, whole: true }),
      attack: optional(s, "attack", at.field("stats"), (x, a) => number(x, a, { min: 0, max: 10 })) ?? 1,
      guard: optional(s, "guard", at.field("stats"), (x, a) => number(x, a, { min: 0, max: 10 })) ?? 1,
    },
    ...(mesh ? { mesh } : {}),
    sounds,
    moves,
    pick: optional(o, "pick", at, (x, a) => (x === "first" || x === "random" ? x : a.fail('is "first" or "random"'))) ?? "first",
    rest: optional(o, "rest", at, (x, a) => number(x, a, { min: 0, max: 30 })) ?? 1.5,
    cues,
    ...(walk ? { walk } : {}),
    ...(bones ? { bones } : {}),
  };
}

/** Version 1's moves (a kind each: leap-slam, ground-slam, bone-throw, their fields) as version 2's steps: the same
 *  moves, step by step. */
function migrateV1(v: { readonly [key: string]: Json }): { readonly [key: string]: Json } {
  const moves = v.moves;
  if (!Array.isArray(moves)) return v;
  // (a sound step only for a sound it has: version 1 played its moves' sounds when they were there)
  const has = (name: string) => v.sounds !== null && typeof v.sounds === "object" && !Array.isArray(v.sounds) && name in v.sounds;
  const sound = (name: string, at?: "aim"): Json[] => (has(name) ? [{ sound: name, ...(at ? { at } : {}) }] : []);
  const mesh = v.mesh;
  const rigged = mesh !== null && typeof mesh === "object" && !Array.isArray(mesh) && (mesh as { readonly [k: string]: Json }).rig !== undefined;
  const out = moves.map((m) => {
    if (m === null || typeof m !== "object" || Array.isArray(m)) return m;
    const o = m as { readonly [k: string]: Json };
    const windup = typeof o.windup === "number" ? o.windup : 0.5;
    const hit = (at: "self" | "aim", radius: number): { [k: string]: Json } => ({
      hit: at, radius, damage: o.damage ?? null, ...(o.shieldable !== undefined ? { shieldable: o.shieldable } : {}), ...(o.impact !== undefined ? { impact: o.impact } : {}),
    });
    const head: Json[] = o.clip !== undefined ? [{ clip: o.clip }] : [];
    let steps: Json[];
    switch (o.move) {
      case "leap-slam": {
        const radius = typeof o.radius === "number" ? o.radius : 2.5;
        steps = [...head, { aim: "link" }, { ring: "aim", radius }, { wait: windup }, ...sound("leap"), { leap: typeof o.time === "number" ? o.time : 0.7, height: typeof o.height === "number" ? o.height : 3 }, ...sound("land", "aim"), hit("aim", radius), { wait: 0.25 }];
        break;
      }
      case "ground-slam": {
        const radius = typeof o.radius === "number" ? o.radius : 3;
        // (version 1 played the rig's attack clip when the enemy had a rig, whose own mark plays the slam; with none it
        //  played the enemy's `slam` sound as it struck: a `clip` step with no rig would not read)
        steps = [{ ring: "self", radius }, ...(rigged ? [{ clip: "attack" }] : []), { wait: windup }, ...(rigged ? [] : sound("slam")), hit("self", radius), { wait: 0.25 }];
        break;
      }
      case "bone-throw":
        steps = [...head, { wait: windup }, { spawn: o.mesh ?? null, speed: typeof o.speed === "number" ? o.speed : 10, reach: (Array.isArray(o.range) && typeof o.range[1] === "number" ? o.range[1] : 10) + 4, radius: typeof o.radius === "number" ? o.radius : 0.9, damage: o.damage ?? null, ...(o.shieldable !== undefined ? { shieldable: o.shieldable } : {}) }, ...sound("throw")];
        break;
      default:
        return m;
    }
    return { move: o.move ?? null, every: o.every ?? null, range: o.range ?? null, face: o.move === "leap-slam" ? "aim" : "link", steps };
  });
  return { ...v, moves: out };
}

// (3: `takes`, one of the game's enemies changed in place; a version-2 file reads as it did)
export const ENEMY: Versions<EnemyFile> = {
  structure: "enemy",
  current: 3,
  migrate: { 1: migrateV1, 2: (v) => v },
  read: (o, at) => ("takes" in o ? { taken: readTaken(o, at) } : { enemy: readEnemy(o, at) }),
};

/** Either kind of enemy file. */
export function readEnemyEntry(file: string, value: Json): EnemyFile {
  return readFile(ENEMY, file, value);
}

/** An enemy of the campaign's (one that takes one of the game's is refused: `readTakenEnemyFile`). */
export function readEnemyFile(file: string, value: Json): Enemy {
  const r = readEnemyEntry(file, value);
  if ("taken" in r) return new At(file).field("takes").fail("takes one of the game's enemies: not an enemy of the campaign's");
  return r.enemy;
}

/** One of the game's enemies taken (`takes`). */
export function readTakenEnemyFile(file: string, value: Json): TakenEnemy {
  const r = readEnemyEntry(file, value);
  if ("enemy" in r) return new At(file).field("takes").fail("wants the game's enemy it takes");
  return r.taken;
}

/** Whether a name is the game's enemy (`Enemy_Octorok`) rather than one of the campaign's (`cinder-golem`). */
export const isGameEnemy = (name: string): boolean => GAME_NAME.test(name) && name.startsWith("Enemy_");

/** The meshes an enemy's moves throw (their `spawn` steps), to read before a battle. */
export const thrown = (e: Enemy): string[] => [...new Set(e.moves.flatMap((m) => m.steps.flatMap((s) => (s.step === "spawn" ? [s.mesh] : []))))];
