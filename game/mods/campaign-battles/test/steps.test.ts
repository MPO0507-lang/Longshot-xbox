// The enemies' behaviour as data: the step runner (src/moves.ts) over a world of the test's (what it hears, who it
// hurts, its body's poses and animations), the reader's refusals of bad data (each with what is wrong and where), the
// sounds its clips' marks and its animation states cue, and an own enemy on its carrier. No campaign is read: the
// enemies are the tests' own and the models of test/model.

import type { Actor } from "longshot";
import type { FakeGame, Tests } from "longshot/testing";

import type { Json } from "../vendor/@longshot/campaign-lib@0.1.0/dist/data/read.js";
import { type Bones, readBonesFile } from "../vendor/@longshot/campaign-lib@0.1.0/dist/battles/bones.js";
import {
  DEFAULT_CARRIER,
  type Enemy,
  readEnemyFile,
} from "../vendor/@longshot/campaign-lib@0.1.0/dist/battles/enemy.js";
import { type Bone, type World, movesFor, moving, stepMoves, stopMoves } from "../src/moves.ts";
import guarding from "./model/enemy/stalfos-guard-leap.json" with { type: "json" };
import wisp from "./model/enemy/own-wisp.json" with { type: "json" };

type V = { x: number; y: number; z: number };
const DT = 1 / 60;

/** An enemy of the test's: `moves` and the rest over a plain Stalfos copy. */
const enemy = (more: { [k: string]: Json }): Enemy =>
  readEnemyFile("enemies/t/enemy.json", {
    format: "flame.enemy/2",
    id: "t",
    name: "T",
    from: "Enemy_Stalfos",
    stats: { life: 10 },
    ...more,
  } as Json);

/** A body clip of the test's: `length` seconds of one bone turning, its marks. */
const clips = (c: {
  [name: string]: { length: number; marks: { at: number; name: string }[]; loop?: boolean };
}): Bones =>
  readBonesFile("enemies/t/bones.json", {
    format: "flame.bones/1",
    fps: 10,
    clips: Object.fromEntries(
      Object.entries(c).map(([k, v]) => [
        k,
        {
          loop: v.loop === true,
          length: v.length,
          bones: ["Arm_1_R"],
          frames: Array.from({ length: Math.round(v.length * 10) + 1 }, (_, i) => [[i, 0, 0]]),
          marks: v.marks,
        },
      ]),
    ),
  } as Json);

/** A foe of the test's and the world it moves in: what happens, at what second. */
function rig(e: Enemy, opts: { link?: V; bones?: Bones; state?: string; behaviour?: () => string | null } = {}) {
  const log: string[] = [];
  let t = 0;
  const at = (what: string) => log.push(`${t.toFixed(2)} ${what}`);
  const pos: V = { x: 0, y: 0, z: 0 };
  const actor = {
    setPosition: (p: V) => Object.assign(pos, p),
    setRotation: () => true,
  } as unknown as Actor;
  const foe = { actor, position: pos };
  let guards = 0;
  const w: World & { link: V | null } = {
    link: opts.link ?? { x: 0, y: 0, z: 5 },
    hurt: (d) => at(`hurt ${d}`),
    blocks: () => false,
    sound: (n) => at(`sound ${n}`),
    models: new Map(),
    pose: (b) => at(b.length ? "pose" : "pose off"),
    clip: (n) => at(`rig ${n}`),
    state: () => opts.state ?? null,
    animate: (n) => at(`anim ${n}`),
    ...(opts.behaviour ? { behaviour: opts.behaviour } : {}),
    guard: () => {
      guards++;
      at("guard up");
      return () => at("guard down");
    },
    ...(opts.bones ? { bones: opts.bones } : {}),
  };
  const s = movesFor(e);
  const thrown: Bone[] = [];
  return {
    log,
    s,
    pos,
    w,
    foe,
    guards: () => guards,
    /** `seconds` of frames. */
    run(seconds: number) {
      for (let n = Math.round(seconds / DT); n > 0; n--) {
        t += DT;
        stepMoves(e, s, foe, DT, w, thrown);
      }
    },
  };
}

/** The log's lines that are not poses (a clip poses every frame). */
const events = (log: readonly string[]) => log.filter((l) => !l.endsWith(" pose"));
const when = (log: readonly string[], what: string) =>
  Number(log.find((l) => l.endsWith(` ${what}`))?.split(" ")[0] ?? NaN);
const near = (a: number, b: number, d = 0.03) => Math.abs(a - b) <= d;

/** What the reader says of a file, or "read". */
function why(more: { [k: string]: Json }): string {
  try {
    enemy(more);
    return "read";
  } catch (e) {
    return String((e as Error).message);
  }
}

const tests = {
  "a walker waits for the game to make it appear (its Appear waits for its own animation), then walks in its state": (
    _game: FakeGame,
    assert,
  ) => {
    let b: string | null = "Appear";
    const r = rig(enemy({ walk: { speed: 1.4, near: 1.8, state: "Walk" } }), {
      link: { x: 0, y: 0, z: 10 },
      behaviour: () => b,
    });
    r.run(1);
    assert.equal(r.pos.z, 0, "held where it appears");
    assert.equal(r.s.walking, 0);
    assert.deepEqual(events(r.log), [], "no walk played over its appearing");
    b = "Wait";
    r.run(1);
    assert.ok(near(r.pos.z, 1.4 - 1.4 / 60, 0.05), `appeared: it walks to Link at its speed: ${r.pos.z}`);
    assert.equal(r.s.walking, 1.4, "walking (the runtime holds the game's plays of its body off meanwhile)");
    assert.ok(
      events(r.log).some((l) => l.endsWith(" anim Walk")),
      "in its walk's game state",
    );
    r.w.link = { x: 0, y: 0, z: r.pos.z + 1 };
    r.run(0.1);
    assert.equal(r.s.walking, 0, "beside Link: it stands, its body the game's AI's again");
  },

  "a walker stopped is put in its standing state, not left walking on the spot; a move's own state is left": (
    _game: FakeGame,
    assert,
  ) => {
    let body: string | null = null;
    const r = rig(enemy({ walk: { speed: 1.4, near: 1.8, state: "Walk", stand: "Wait" } }), {
      link: { x: 0, y: 0, z: 10 },
    });
    r.w.state = () => body;
    r.w.animate = (n) => void (body = n);
    r.run(0.5);
    assert.equal(body, "Walk", "walking in its walk's state");
    r.w.link = { x: 0, y: 0, z: r.pos.z + 1 };
    r.run(0.1);
    assert.equal(body, "Wait", "stopped beside Link: standing");
    body = "ThrowBone";
    r.run(0.1);
    assert.equal(body, "ThrowBone", "a state of its own moves' left as it is");
  },

  "the step runner: a move's steps in order, its first after half its every, a rest after it, its telegraph shown":
    async (game: FakeGame, assert) => {
      await game.start();
      const e = enemy({
        sounds: { boom: "boom.wav" },
        moves: [
          {
            move: "stomp",
            every: 4,
            range: [0, 8],
            steps: [
              { aim: "link" },
              { ring: "aim", radius: 2 },
              { wait: 0.5 },
              { sound: "boom", at: "aim" },
              { hit: "aim", radius: 2, damage: 3 },
              { wait: 0.25 },
            ],
          },
        ],
      });
      const r = rig(e);
      // (the run's own rings: shapes a test's module draws are not the game's world's; the battle tests see them drawn)
      const rings = () => r.s.run?.rings.length ?? 0;
      r.run(1.9);
      assert.equal(events(r.log).length, 0, "nothing before its first (every / 2)");
      r.run(0.2);
      assert.ok(moving(r.s), "on");
      assert.equal(rings(), 1, "its ring shown");
      r.run(0.6);
      assert.ok(near(when(r.log, "sound boom") - when(r.log, "hurt 3"), 0), r.log.join(" | "));
      assert.ok(near(when(r.log, "sound boom"), 2.5), `the wind-up: ${r.log.join(" | ")}`);
      r.run(0.3);
      assert.ok(!moving(r.s), "done");
      assert.equal(rings(), 0, "its ring let go with the move");
      assert.ok(
        e.rest === 1.5 && r.s.pause > 1 && r.s.pause < e.rest,
        `its rest (1.5 s by default) counting down: ${r.s.pause}`,
      );
      r.w.link = { x: 0, y: 0, z: 30 };
      r.run(5);
      assert.equal(r.log.filter((l) => l.endsWith("hurt 3")).length, 1, "Link out of its range: no second");
    },

  "a clip's marks: a wait for a mark, for its end; the pose let go at its end; its cues heard on their marks": async (
    game: FakeGame,
    assert,
  ) => {
    await game.start();
    const bones = clips({
      swing: { length: 1, marks: [{ at: 0.4, name: "strike" }] },
      ready: { length: 0.5, marks: [{ at: 0.1, name: "grip" }] },
    });
    const e = enemy({
      bones: "bones.json",
      sounds: { whoosh: "whoosh.wav", grip: "grip.wav", done: "done.wav" },
      cues: { swing: [{ sound: "whoosh", mark: "strike" }], ready: [{ sound: "grip", mark: "grip" }] },
      moves: [
        {
          move: "swing",
          every: 10,
          first: 0,
          range: [0, 8],
          steps: [
            { clip: "ready" },
            { wait: "end" },
            { clip: "swing" },
            { wait: "strike" },
            { hit: "self", radius: 9, damage: 2 },
            { wait: "end" },
            { sound: "done" },
          ],
        },
      ],
    });
    const r = rig(e, { bones });
    r.run(2);
    const ev = events(r.log);
    // (times from the first frame's: a clip counts from the frame after the step that starts it)
    const ends = ev.filter((l) => l.endsWith("pose off")).map((l) => Number(l.split(" ")[0]));
    assert.ok(near(when(ev, "sound grip"), 0.1 + 2 * DT), `ready's grip mark cued: ${ev.join(" | ")}`);
    assert.ok(near(ends[0], 0.5 + 2 * DT), `ready's end: ${ev.join(" | ")}`);
    assert.ok(
      near(when(ev, "hurt 2") - ends[0], 0.4),
      `the hit at the swing's strike mark, after ready's end: ${ev.join(" | ")}`,
    );
    assert.ok(near(when(ev, "sound whoosh"), when(ev, "hurt 2")), "the whoosh on the same mark");
    assert.ok(
      near(ends[1] - ends[0], 1) && when(ev, "sound done") === ends[1],
      `after the swing's end: ${ev.join(" | ")}`,
    );
    assert.ok(
      r.log.some((l) => l.endsWith(" pose")),
      "posed while a clip plays",
    );
    assert.equal(ev.filter((l) => l.endsWith("pose off")).length, 2, "let go at each clip's end");
  },

  "a clip's cue at its very start is heard; a looping clip's cues are heard on every pass": async (
    game: FakeGame,
    assert,
  ) => {
    await game.start();
    const bones = clips({
      draw: { length: 0.5, marks: [{ at: 0, name: "pull" }] },
      sway: { length: 0.5, loop: true, marks: [{ at: 0.3, name: "creak" }] },
    });
    const e = enemy({
      bones: "bones.json",
      sounds: { pull: "pull.wav", creak: "creak.wav", first: "first.wav" },
      cues: {
        draw: [
          { sound: "pull", mark: "pull" },
          { sound: "first", at: 0 },
        ],
        sway: [{ sound: "creak", mark: "creak" }],
      },
      moves: [
        {
          move: "draw",
          every: 30,
          first: 0,
          range: [0, 8],
          steps: [{ clip: "draw" }, { wait: "end" }, { clip: "sway" }, { wait: 30 }],
        },
      ],
    });
    const r = rig(e, { bones });
    r.run(2.6);
    const heard = (name: string) =>
      r.log.filter((l) => l.endsWith(`sound ${name}`)).map((l) => Number(l.split(" ")[0]));
    assert.equal(heard("pull").length, 1, `the mark at 0 s: ${events(r.log).join(" | ")}`);
    assert.equal(heard("first").length, 1, "the cue at 0 s");
    assert.ok(near(heard("pull")[0], 2 * DT), `on the clip's first frame: ${heard("pull")}`);
    // (the sway starts as the draw ends, 0.5 s on: its creak 0.3 s into each pass of 0.5 s, four passes begun by 2.6 s)
    const creaks = heard("creak");
    assert.equal(creaks.length, 4, `each pass: ${creaks.join(" ")}`);
    assert.ok(
      creaks.every((t, i) => i === 0 || near(t - creaks[i - 1], 0.5)),
      `half a second apart: ${creaks.join(" ")}`,
    );
  },

  "an animation state's cues: each `every` seconds from `at` while it plays; an anim step plays a game state": async (
    game: FakeGame,
    assert,
  ) => {
    await game.start();
    const e = enemy({
      sounds: { step: "step.wav" },
      cues: { Walk: [{ sound: "step", at: 0.2, every: 0.5 }] },
      moves: [{ move: "taunt", every: 9, first: 0, range: [0, 8], steps: [{ anim: "Taunt" }] }],
    });
    const r = rig(e, { state: "Walk" });
    r.run(1.3);
    const steps = r.log.filter((l) => l.endsWith("sound step")).map((l) => Number(l.split(" ")[0]));
    assert.equal(steps.length, 3, r.log.join(" | "));
    assert.ok(near(steps[0], 0.2) && near(steps[1], 0.7) && near(steps[2], 1.2), steps.join(" "));
    assert.ok(
      r.log.some((l) => l.endsWith("anim Taunt")),
      "its game state asked for",
    );
  },

  "a leap arcs it onto the aimed point; a dash rushes it at Link; a guard is let down after its seconds": async (
    game: FakeGame,
    assert,
  ) => {
    await game.start();
    const e = enemy({
      moves: [
        {
          move: "jump",
          every: 20,
          first: 0,
          range: [0, 8],
          steps: [{ aim: "link" }, { leap: 0.5, height: 2 }, { guard: 0.5 }, { dash: 0.5, speed: 4 }],
        },
      ],
    });
    const r = rig(e, { link: { x: 0, y: 0, z: 6 } });
    let top = 0;
    // (its first frame starts it: the leap's half second from the next)
    for (let i = 0; i < 31; i++) {
      r.run(DT);
      top = Math.max(top, r.pos.y);
    }
    assert.ok(
      near(r.pos.z, 6, 0.05) && near(top, 2, 0.05),
      `landed on the point, 2 m up at its top: ${JSON.stringify(r.pos)} ${top}`,
    );
    r.w.link = { x: 0, y: 0, z: 10 };
    r.run(0.6);
    assert.ok(r.pos.z > 7.5 && r.pos.z <= 9.01, `dashed at Link, stopping a metre from him: ${r.pos.z}`);
    assert.equal(r.guards(), 1);
    assert.ok(near(when(r.log, "guard down") - when(r.log, "guard up"), 0.5), r.log.join(" | "));
    stopMoves(r.s);
  },

  "picking: the first ready in its list, or at random by odds (a move of odds 0 never so)": async (
    game: FakeGame,
    assert,
  ) => {
    await game.start();
    const move = (name: string, odds: number) => ({
      move: name,
      every: 1,
      first: 0,
      odds,
      range: [0, 8],
      steps: [{ sound: name }],
    });
    const sounds = { a: "a.wav", b: "b.wav" };
    const first = rig(enemy({ sounds, rest: 0, moves: [move("a", 0), move("b", 1)] }));
    first.run(0.05);
    assert.ok(first.log[0]?.endsWith("sound a"), `the first: ${first.log.join(" | ")}`);
    const random = rig(enemy({ sounds, rest: 0, pick: "random", moves: [move("a", 0), move("b", 1)] }));
    random.run(5);
    assert.ok(random.log.length >= 3 && random.log.every((l) => l.endsWith("sound b")), random.log.join(" | "));
  },

  "the reader refuses bad behaviour data, saying what and where": (_game: FakeGame, assert) => {
    const mv = (steps: Json[], more: { [k: string]: Json } = {}) => ({
      moves: [{ move: "m", every: 3, range: [0, 5], steps, ...more }],
    });
    assert.match(
      why(mv([{ wait: 1, sound: "x" }])),
      /moves\[0\]\.steps\[0\]: wants one step kind .*not wait and sound/,
    );
    assert.match(why(mv([{ jump: 1 }])), /steps\[0\]: wants one step kind of "aim", "ring"/);
    assert.match(
      why(mv([{ ring: "aim", radius: 2 }])),
      /steps\[0\]: acts at the aimed point: wants an "aim" step before it/,
    );
    assert.match(why(mv([{ sound: "roar" }])), /steps\[0\]: plays "roar": not one of its sounds/);
    assert.match(why(mv([{ clip: "swing" }])), /steps\[0\]: plays a clip of its own: wants the enemy's "bones"/);
    assert.match(why(mv([{ hit: "self", radius: 2, damage: 0 }])), /steps\[0\]\.damage: wants at least 1/);
    assert.match(why(mv([{ wait: 1 }], { range: [5, 2] })), /moves\[0\]\.range: wants its nearer distance first/);
    assert.match(why({ walk: { speed: 1, stand: "Wait" } }), /walk\.stand: goes with a state/);
    assert.match(why(mv([{ wait: 1 }], { face: "back" })), /moves\[0\]\.face: is "link", "aim" or "none"/);
    assert.match(why(mv([])), /moves\[0\]\.steps: wants at least 1 entries/);
    assert.match(
      why({ sounds: { s: "s.wav" }, cues: { Walk: [{ sound: "s", at: 0.2, mark: "x" }] } }),
      /cues\.Walk\[0\]: wants "at" .* or "mark"/,
    );
    assert.match(
      why({ cues: { Walk: [{ sound: "s", at: 0.2 }] } }),
      /cues\.Walk\[0\]\.sound: "s" is not one of its sounds/,
    );
    assert.match(why({ pick: "best" }), /pick: is "first" or "random"/);
    assert.match(why({ carrier: "Enemy_Stalchild" }), /carrier: carries an own enemy: wants "from": "own"/);
    assert.match(why({ from: "own" }), /mesh: an own enemy has no game look: wants its mesh/);
    assert.match(
      why({ from: "own", mesh: { file: "m.glb", hideBase: false } }),
      /mesh\.hideBase: an own enemy's carrier is never shown/,
    );
    assert.match(why({ from: "own", carrier: "Link", mesh: { file: "m.glb" } }), /carrier: "Link" is not of the form/);
    assert.equal(
      why({
        sounds: { s: "s.wav" },
        cues: { Walk: [{ sound: "s", at: 0.2, every: 0.5 }] },
        ...mv([{ aim: "link" }, { ring: "aim", radius: 2 }, { wait: 1 }]),
      }),
      "read",
    );
  },

  "an own enemy: carried by the default carrier unless it names one; the models read": (_game: FakeGame, assert) => {
    const w = readEnemyFile("test/model/enemy/own-wisp.json", wisp as unknown as Json);
    assert.ok(w.own);
    assert.equal(w.from, DEFAULT_CARRIER);
    assert.equal(DEFAULT_CARRIER, "Enemy_Stalfos");
    assert.equal(enemy({ from: "own", carrier: "Enemy_Keese", mesh: { file: "m.glb" } }).from, "Enemy_Keese");
    assert.ok(!enemy({}).own, "a copy of a game enemy is not its own");
    const g = readEnemyFile("test/model/enemy/stalfos-guard-leap.json", guarding as unknown as Json);
    assert.deepEqual(
      g.moves.map((m) => [m.move, m.odds, m.first]),
      [
        ["guard", 2, 1],
        ["jump-slash", 1, 3],
      ],
    );
    assert.equal(g.pick, "random");
  },
} satisfies Tests;

// (none of these reads a campaign's data: they run with the mod alone too)
export default tests;
