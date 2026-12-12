// What the battles' readers refuse, each with its file and its place: a clip, a mark or a wait a move or a cue names
// that the enemy's body clips do not have (the catalog's `checkClips`, over the bones file), values that are not what
// the structure wants where a bare error used to come, two encounters of one id; and a version 1 file's ground slam,
// read as the same move with or without a rig.

import type { FakeGame, Tests } from "longshot/testing";

import { At, DataError, type Json } from "../vendor/@longshot/campaign-lib@0.1.0/dist/data/read.js";
import { type Bones, readBonesFile } from "../vendor/@longshot/campaign-lib@0.1.0/dist/battles/bones.js";
import { checkClips, checkPrizes } from "../vendor/@longshot/campaign-lib@0.1.0/dist/battles/catalog.js";
import { readEncounterFile } from "../vendor/@longshot/campaign-lib@0.1.0/dist/battles/encounter.js";
import { readItemFile } from "../vendor/@longshot/campaign-lib@0.1.0/dist/items/item.js";
import sword from "./fixture/data/items/biggoron-sword/item.json" with { type: "json" };
import { type Enemy, readEnemyFile } from "../vendor/@longshot/campaign-lib@0.1.0/dist/battles/enemy.js";

const FILE = "enemies/t/enemy.json";
const enemy = (more: { [k: string]: Json }): Enemy =>
  readEnemyFile(FILE, {
    format: "flame.enemy/2",
    id: "t",
    name: "T",
    from: "Enemy_Stalfos",
    stats: { life: 10 },
    ...more,
  } as Json);

/** The enemy's body clips: `swing` (a mark `strike`), `ready`, and `sway`, which loops. */
const BONES: Bones = readBonesFile("enemies/t/bones.json", {
  format: "flame.bones/1",
  fps: 10,
  clips: {
    swing: {
      length: 0.1,
      bones: ["Arm_1_R"],
      frames: [[[0, 0, 0]], [[9, 0, 0]]],
      marks: [{ at: 0.05, name: "strike" }],
    },
    ready: { length: 0.1, bones: ["Arm_1_R"], frames: [[[0, 0, 0]], [[9, 0, 0]]] },
    sway: { loop: true, length: 0.1, bones: ["Arm_1_R"], frames: [[[0, 0, 0]], [[9, 0, 0]]] },
  },
} as Json);

/** What is said of a read, as a data file's fault (its file and place first), or "read". */
function said(read: () => unknown): string {
  try {
    read();
    return "read";
  } catch (e) {
    return e instanceof DataError ? e.message : `not a data fault: ${String(e)}`;
  }
}
const mv = (steps: Json[], more: { [k: string]: Json } = {}) => ({
  bones: "bones.json",
  moves: [{ move: "m", every: 3, range: [0, 5], steps }],
  ...more,
});
const clips = (more: { [k: string]: Json }) => said(() => checkClips(enemy(more), BONES, new At(FILE)));

export default {
  "a move's clip, its wait's mark and a cue's mark are the bones file's: one it lacks is refused, with what it has": (
    _game: FakeGame,
    assert,
  ) => {
    assert.equal(
      clips(mv([{ clip: "ready" }, { wait: "end" }, { clip: "swing" }, { wait: "strike" }, { wait: "end" }])),
      "read",
      "the clips and marks it has",
    );
    assert.match(
      clips(mv([{ clip: "swnig" }])),
      /^enemies\/t\/enemy\.json at moves\[0\]\.steps\[0\]\.clip: "swnig" is not a clip of enemies\/t\/bones\.json \(it has swing, ready, sway\)/,
    );
    assert.match(
      clips(mv([{ clip: "swing" }, { wait: "stirke" }])),
      /moves\[0\]\.steps\[1\]\.wait: "stirke" is not a mark of its clip "swing" \(it has strike\)/,
    );
    assert.match(
      clips(mv([{ clip: "ready" }, { wait: "strike" }])),
      /steps\[1\]\.wait: "strike" is not a mark of its clip "ready" \(it has none\)/,
      "the mark of another clip",
    );
    assert.match(
      clips(mv([{ clip: "sway" }, { wait: "end" }])),
      /steps\[1\]\.wait: waits for the end of "sway", which loops/,
    );
    const cued = (cues: Json) => clips({ bones: "bones.json", sounds: { s: "s.wav" }, cues });
    assert.equal(
      cued({ swing: [{ sound: "s", mark: "strike" }], Walk: [{ sound: "s", at: 0.2 }] }),
      "read",
      "a clip's mark, a game state's time",
    );
    assert.match(
      cued({ swing: [{ sound: "s", mark: "stirke" }] }),
      /cues\.swing\[0\]\.mark: "stirke" is not a mark of the clip "swing"/,
    );
    assert.match(
      cued({ Walk: [{ sound: "s", mark: "strike" }] }),
      /cues\.Walk\[0\]\.mark: a mark is a clip's of enemies\/t\/bones\.json: it has no clip "Walk"/,
    );
    // (an enemy with a rig too: a clip its bones lack is its rig's, which no wait can wait on)
    const rigged = { mesh: { rig: "rig.json" } };
    assert.equal(
      clips(mv([{ clip: "attack" }, { wait: 0.5 }], rigged)),
      "read",
      "its rig's clip, waited for in seconds",
    );
    assert.match(
      clips(mv([{ clip: "attack" }, { wait: "end" }], rigged)),
      /steps\[1\]\.wait: waits on a clip of its rig/,
    );
  },

  "a wait on a clip wants the enemy's bones and a clip step before it: it would pass at once": (
    _game: FakeGame,
    assert,
  ) => {
    const read = (more: { [k: string]: Json }) => said(() => enemy(more));
    assert.match(
      read({
        mesh: { rig: "rig.json" },
        moves: [{ move: "m", every: 3, range: [0, 5], steps: [{ clip: "attack" }, { wait: "slam" }] }],
      }),
      /moves\[0\]\.steps\[1\]: waits on a clip \("slam"\): wants the enemy's "bones"/,
    );
    assert.match(
      read(mv([{ wait: "end" }, { clip: "swing" }])),
      /moves\[0\]\.steps\[0\]: waits on a clip \("end"\): wants a "clip" step before it/,
    );
    assert.equal(read(mv([{ clip: "swing" }, { wait: "end" }])), "read");
  },

  "sounds, cues or clips that are not an object are the file's fault, said with its place": (
    _game: FakeGame,
    assert,
  ) => {
    assert.match(
      said(() => enemy({ sounds: null })),
      /^enemies\/t\/enemy\.json at sounds: wants an object/,
    );
    assert.match(
      said(() => enemy({ cues: null })),
      /^enemies\/t\/enemy\.json at cues: wants an object/,
    );
    assert.match(
      said(() => enemy({ cues: [] })),
      /at cues: wants an object/,
    );
    assert.match(
      said(() => readBonesFile("enemies/t/bones.json", { format: "flame.bones/1", fps: 10 } as Json)),
      /^enemies\/t\/bones\.json at clips: wants an object/,
    );
    assert.match(
      said(() => readBonesFile("enemies/t/bones.json", { format: "flame.bones/1", fps: 10, clips: null } as Json)),
      /at clips: wants an object/,
    );
  },

  "a version 1 ground slam reads with no rig (its slam sound as it strikes) and with one (its rig's attack clip)": (
    _game: FakeGame,
    assert,
  ) => {
    const v1 = (more: { [k: string]: Json }) =>
      readEnemyFile(FILE, {
        format: "flame.enemy/1",
        id: "t",
        name: "T",
        from: "Enemy_Stalfos",
        stats: { life: 10 },
        moves: [{ move: "ground-slam", every: 4, range: [0, 3], damage: 4 }],
        ...more,
      } as Json);
    const kinds = (e: Enemy) => e.moves[0].steps.map((s) => s.step);
    assert.deepEqual(kinds(v1({})), ["ring", "wait", "hit", "wait"], "no rig, no slam sound: the blow alone");
    assert.deepEqual(
      kinds(v1({ sounds: { slam: "slam.wav" } })),
      ["ring", "wait", "sound", "hit", "wait"],
      "no rig: its slam sound as it strikes",
    );
    assert.deepEqual(
      kinds(v1({ mesh: { rig: "rig.json" }, sounds: { slam: "slam.wav" } })),
      ["ring", "clip", "wait", "hit", "wait"],
      "a rig: its attack clip, whose own mark plays the slam",
    );
  },

  "a prize written as an id of the campaign's is one of its items' tiers; any other name is the game's": (
    _game: FakeGame,
    assert,
  ) => {
    const items = [readItemFile("items/biggoron-sword/item.json", sword as unknown as Json)];
    const tier = items[0].tiers[0].id;
    const prizes = (gives: Json) =>
      said(() =>
        checkPrizes(
          readEncounterFile("encounters/e/encounter.json", {
            format: "flame.encounter/1",
            id: "e",
            name: "E",
            arena: { map: "TestVillage", at: [0, 0, 0] },
            waves: [{ foes: [{ enemy: "Enemy_Octorok", at: [0, 0, 4] }] }],
            gives,
          } as Json),
          items,
          new At("encounters/e/encounter.json"),
        ),
      );
    assert.equal(
      prizes([{ item: tier }, { item: "Item_Heart" }, { rupees: 20 }]),
      "read",
      "a tier, an item of the game's, rupees",
    );
    assert.match(
      prizes([{ rupees: 5 }, { item: "bigoron-sword" }]),
      /^encounters\/e\/encounter\.json at gives\[1\]\.item: "bigoron-sword" is no tier of the campaign's items/,
    );
  },

  "two encounters of one id are refused: they would count their wins in one flag": async (game: FakeGame, assert) => {
    game.addMod("test/fixture-twins");
    await game.start();
    // (the content module says it, which is what stops the game's start; the entry, reading the same data, fails too)
    await game.frames(30).catch(() => {});
    assert.match(
      String(game.content?.error ?? ""),
      /encounters\/two\/encounter\.json at id: the id "the-same" is encounters\/one\/encounter\.json's too/,
    );
  },
} satisfies Tests;
