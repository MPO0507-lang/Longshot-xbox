// The battles' runtime with no campaign but a fixture's (test/fixture-arena: an enemy with stats and a thrown thing, an
// encounter in a map of the game's, another in a map joined to another), played by the mod itself over the fake game. The playthrough's flags and the
// maps as laid are stand-ins of the flags and maps mods (as the game runs them beside it); Link, the foes and the hits
// are the fake game's. No fight is played: the foes are placed, hit and taken away by the test.

import type { FakeGame, Tests } from "longshot/testing";

import { LIFT } from "../vendor/@longshot/campaign-lib@0.1.0/dist/maps/map.js";
import { mapGameName } from "../vendor/@longshot/campaign-lib@0.1.0/dist/maps/names.js";

const FLAGS = "system/campaign-flags";
const MAPS = "system/campaign-maps";
const said = (game: FakeGame) => game.logs.map((l) => l.text);
// (a spawn is made up to a second after its ask, then a frame to make it and one to take it)
const SPAWNED = 2 * 60 + 5;
const near = (a: number, b: number, d = 0.01) => Math.abs(a - b) <= d;

/** The keep's game map: the cellar is joined to it, 40 m east of its origin and turned a quarter (as the maps mod
 *  would lay it out), so the cellar's arena (10, 0, 0) lies at (40, LIFT, -10) of the keep's game map. */
const KEEP = mapGameName("keep");
const LAID = {
  places: [
    ["keep", { game: "Keep", offset: [0, 0, 0], turn: 0, members: ["keep", "cellar"] }],
    ["cellar", { game: "Keep", offset: [40, 0, 0], turn: 90, members: ["keep", "cellar"] }],
  ],
  grounds: [],
};
const CELLAR = { x: 40, y: LIFT, z: -10 };
/** The yard's arena, in a map of the game's: as its data writes it. */
const YARD = "BruteYard";
const ARENA = { x: 60, y: 0, z: 60 };

/** The mod started over the fixture campaign, the flags and maps mods stood in: `flags` the playthrough's as the flags
 *  mod keeps them, `reset` its flags told again (as the flags mod does at each load). */
async function begin(game: FakeGame, start: { [name: string]: number } = {}) {
  const flags: { [name: string]: number } = { ...start };
  const mod = game.fakeMod(FLAGS, {
    exports: { all: () => ({ ...flags }), set: (name: string, value: number) => ((flags[name] = value), true) },
  });
  game.fakeMod(MAPS, { exports: { laid: () => LAID, music: () => false } });
  game.addMod("test/fixture-arena");
  await game.start();
  for (let n = 0; n < 240 && !said(game).some((l) => /; started$/.test(l)); n++) await game.frames(1);
  game.loadSlot(0);
  mod.emit("reset", { flags: { ...flags } });
  await game.frames(3);
  return {
    flags,
    reset(now: { [name: string]: number }) {
      for (const k of Object.keys(flags)) delete flags[k];
      Object.assign(flags, now);
      mod.emit("reset", { flags: { ...flags } });
    },
  };
}

const made = (game: FakeGame) => game.spawned.live.filter((s) => s.state === "made" && s.key);
async function until(game: FakeGame, done: () => boolean, frames: number): Promise<boolean> {
  for (let n = 0; n < frames; n++) {
    if (done()) return true;
    await game.frames(1);
  }
  return done();
}

/** Link arrived in a map, far from any arena (the map's loading told to the mods, a frame after it is entered). */
async function arrive(game: FakeGame, map: string) {
  game.enterMap(map, { timeOfDay: 9 });
  game.setPlayer({ rupees: 10, maxRupees: 500, life: 40, maxLife: 40, position: { x: 500, y: 0, z: 500 } });
  await game.frames(5);
}

/** Link walked into the yard's arena (or another's, `map` and `at`), its first wave made: the two brutes. */
async function inArena(game: FakeGame, map = YARD, at = ARENA) {
  await arrive(game, map);
  game.setPlayer({ position: at });
  if (!(await until(game, () => made(game).length === 2, SPAWNED)))
    throw new Error(`no wave of two: ${JSON.stringify(game.spawned)} ${said(game).join(" | ")}`);
  await game.frames(2);
  return made(game);
}

/** A foe killed as the game kills one: its life to 0 (the game's `died`), then taken away. */
async function kill(game: FakeGame, key: string): Promise<void> {
  game.setActor(key, { life: 0 });
  await game.frames(1);
  try {
    game.removeActor(key);
  } catch {
    // (taken away already: the battle's end takes its foes with it)
  }
}

export default {
  "an arena in a map joined to another starts where that map lies, its foes placed and turned with it": async (
    game: FakeGame,
    assert,
  ) => {
    await begin(game);
    const foes = await inArena(game, KEEP, CELLAR);
    // (the foes' places are from the arena's point, 4 m along the cellar's own +z: turned a quarter, the game's +x)
    const at = foes.map((s) => [s.position.x, s.position.y, s.position.z]).sort((a, b) => b[2] - a[2]);
    assert.ok(
      near(at[0][0], 44) && near(at[0][1], LIFT) && near(at[0][2], -10),
      `the first where the map lies: ${JSON.stringify(at)}`,
    );
    assert.ok(near(at[1][0], 44) && near(at[1][2], -12), `the second: ${JSON.stringify(at)}`);
    assert.ok(
      foes.every((s) => near(s.rotation.yaw, 90)),
      `facing as the map is turned: ${JSON.stringify(foes.map((s) => s.rotation))}`,
    );
  },

  "two foes of one enemy, and one made again, are ruled once: its attack and its guard are not multiplied by themselves":
    async (game: FakeGame, assert) => {
      await begin(game);
      const [a, b] = await inArena(game);
      // (the game's own blow of a brute, 4 quarter hearts: times its attack, 2, once)
      assert.equal(
        game.damage({ hit: 4, sourceKind: "other", source: a.testKey, owner: a.testKey }).hit,
        8,
        "its blow doubled, not quadrupled",
      );
      game.setActor(b.testKey, { life: 20, maxLife: 20 });
      await game.frames(1);
      assert.equal(
        game.damage({ target: b.testKey, hit: 8, sourceKind: "player" }).hit,
        4,
        "Link's hit halved, not quartered",
      );
      // (the game takes one away with its life left: made again where it was, with the rules its type has already)
      game.removeActor(a.testKey);
      assert.ok(
        await until(game, () => made(game).length === 2 && !made(game).some((s) => s.testKey === a.testKey), SPAWNED),
        "made again",
      );
      await game.frames(3);
      const again = made(game).find((s) => s.testKey !== b.testKey)!;
      assert.equal(
        game.damage({ hit: 4, sourceKind: "other", source: again.testKey, owner: again.testKey }).hit,
        8,
        "made again: still doubled once",
      );
    },

  "a thing an enemy throws hits with its attack too": async (game: FakeGame, assert) => {
    await begin(game);
    await inArena(game);
    const hits = () =>
      game.actorWrites.map((w) => w as { key?: string; damage?: number }).filter((w) => w.damage !== undefined);
    assert.ok(await until(game, () => hits().length > 0, 4 * 60), `a rock lands on Link: ${said(game).join(" | ")}`);
    assert.deepEqual([...new Set(hits().map((w) => w.damage))], [4], "its damage 2, times the brute's attack 2");
  },

  "no encounter starts over flags not read yet: after a load, the playthrough before's flags are not this one's":
    async (game: FakeGame, assert) => {
      const { reset } = await begin(game);
      await arrive(game, YARD);
      // (another playthrough loaded, Link in the arena: until the flags mod tells its flags, the copy is the old one's,
      //  where the encounter is not won)
      game.loadSlot(1);
      game.setPlayer({ position: ARENA });
      await game.frames(SPAWNED);
      assert.equal(
        game.spawned.live.length,
        0,
        `nothing started over the flags of the playthrough before: ${said(game).join(" | ")}`,
      );
      // (this playthrough won it already: it never starts)
      reset({ ":won.yard-brutes": 1 });
      await game.frames(SPAWNED);
      assert.equal(game.spawned.live.length, 0, "won in this playthrough: not again");
      // (and one that has not: it starts once its flags are read)
      game.loadSlot(2);
      reset({});
      assert.ok(await until(game, () => made(game).length === 2, SPAWNED), "not won here: it starts");
    },

  "each foe is the battle's from the moment it is made: killed at once, it is counted; the next wave, then the win and its prize":
    async (game: FakeGame, assert) => {
      const { flags } = await begin(game);
      await arrive(game, YARD);
      game.setPlayer({ position: ARENA });
      // (a foe killed the frame it is made, whether the others of its wave are made yet or still on their way: the fake
      //  game makes a wave's foes in one frame, the game each as its actor loads)
      assert.ok(await until(game, () => made(game).length >= 1, SPAWNED), "one made");
      const early = made(game).length === 1 && game.spawned.live.length === 2;
      for (const s of made(game)) await kill(game, s.testKey);
      for (let wave = 0; wave < 3 && (flags[":YardDone"] ?? 0) === 0; wave++) {
        await until(game, () => made(game).length > 0 && game.spawned.live.every((s) => s.state !== "asked"), SPAWNED);
        for (const s of made(game)) await kill(game, s.testKey);
        await game.frames(3);
      }
      assert.equal(
        flags[":YardDone"],
        1,
        `won, every foe down (the first killed ${early ? "before" : "as"} the second was made): ${said(game).join(" | ")}`,
      );
      assert.equal(game.player()?.rupees, 15, "its prize given");
    },

  "the debug page starts no encounter while Link is in another map than its arena's": async (
    game: FakeGame,
    assert,
  ) => {
    await begin(game);
    await arrive(game, "OtherTown");
    game.setPlayer({ position: ARENA });
    game.ui.openDebug(game.manifest.id);
    await game.frames(2);
    for (let n = 0; n < 120 && game.ui.pending; n++) await game.frames(1);
    const start = game.ui.findAll({ kind: "Pressable", label: "Start yard-brutes" });
    assert.equal(start.length, 1, "its row on the page");
    try {
      game.ui.activate(start[0]);
    } catch {
      // (a disabled button is not pressed)
    }
    await game.frames(SPAWNED);
    assert.equal(game.spawned.live.length, 0, "no foe made at the arena's place in another map");
  },

  "lost by a fall, the map loaded again: it starts where Link arrives, as in a game just started": async (
    game: FakeGame,
    assert,
  ) => {
    await begin(game);
    await inArena(game);
    game.setPlayer({ life: 0 });
    await game.frames(5);
    assert.equal(game.spawned.live.length, 0, "lost: the foes taken away");
    // (the game loads the map again and puts Link back in it, here inside the arena)
    game.setState({ mode: "loading" });
    await game.frames(3);
    game.enterMap(YARD, { timeOfDay: 9 });
    game.setPlayer({ life: 40, maxLife: 40, position: ARENA });
    await game.frames(3);
    assert.ok(await until(game, () => made(game).length === 2, SPAWNED), "it starts again where he arrives");
  },
} satisfies Tests;
