// A start in one of the game's own maps (test/fixture-game, start/2): the game's opening plays as the game has it, Link
// is made the start's age, the game's travel takes him to the game map's start position, and he is given what the
// start names, once. No map of the campaign's: no maps mod. A version 1 file reads as it did.

import type { FakeGame, Tests } from "longshot/testing";

import { BEGIN_AFTER, atArrival, hereIn, startBeginning } from "../src/runtime.ts";
import { readStartFile } from "../vendor/@longshot/campaign-lib@0.1.0/dist/start/start.js";
import type { Json } from "@longshot/campaign-lib/data/read";

const FLAGS = "system/campaign-flags";
const AFTER = Math.ceil(BEGIN_AFTER * 60) + 60;
const said = (game: FakeGame) => game.logs.map((l) => l.text);

export default {
  "start/2 reads an arrival in a game map, an age and gifts; a version 1 file reads as it did": (_game: FakeGame, assert) => {
    const s = readStartFile("start.json", { format: "flame.start/2", arrive: "TestHarbour:StartPos_Dock", age: "adult", gives: [{ item: "Item_Bottle" }, { rupees: 50 }] } as unknown as Json);
    assert.deepEqual(s.arrive, { map: "TestHarbour", start: "StartPos_Dock", game: true });
    assert.equal(s.age, "adult");
    assert.deepEqual(s.gives, [{ item: "Item_Bottle", count: 1, rupees: 0 }, { count: 1, rupees: 50 }]);
    assert.deepEqual(readStartFile("start.json", { format: "flame.start/2", arrive: "TestHarbour" } as unknown as Json).arrive, { map: "TestHarbour", start: "", game: true }, "no start position: its first entrance");
    assert.throws(() => readStartFile("start.json", { format: "flame.start/2", age: "old" } as unknown as Json), /age.*"child" or "adult"/);
    const v1 = readStartFile("start.json", { format: "flame.start/1", skip: ["Opening_Introduction"] } as unknown as Json);
    assert.deepEqual(v1, { skip: ["Opening_Introduction"], gives: [] }, "a version 1 start: nothing more");
    // (in the game map: either age's file, and not one whose name only begins the same)
    const to = { map: "TestHarbour", start: "", game: true as const };
    assert.equal(atArrival("TestHarbour_Adult", to), true);
    assert.equal(atArrival("TestHarbourside", to), false);
  },

  "a new game is made adult, taken to the game map's start position, and given the start's gifts, once": async (game: FakeGame, assert) => {
    // (the game's age switch and travel are the real game's: stood in here, as they answer; the real ones are
    // Longshot's, tested there)
    const kept: { [name: string]: number } = {};
    const flags = game.fakeMod(FLAGS, { exports: { all: () => ({ ...kept }), set: (name: string, value: number) => ((kept[name] = value), true) } });
    await game.start();
    game.enterMap("TestVillage", { age: "child", timeOfDay: 9 });
    // (the flags mod tells its flags as a playthrough begins)
    flags.emit("reset", { flags: {} });
    const asked: string[] = [];
    const start = readStartFile("start.json", { format: "flame.start/2", arrive: "TestHarbour:StartPos_Dock", age: "adult", gives: [{ item: "Item_Bottle" }, { rupees: 50 }] } as unknown as Json);
    startBeginning(
      start,
      async (map, arrival, _within, inGameMap) => {
        asked.push(`travel ${map}:${arrival}${inGameMap ? " (the game's)" : ""}`);
        game.enterMap(`${map}_Adult`, { age: "adult", timeOfDay: 9 });
        return true;
      },
      hereIn(start),
      [],
      {
        setAge: async (age) => {
          asked.push(`age ${age}`);
          game.enterMap("TestVillage_Adult", { age, timeOfDay: 9 });
          return { done: true };
        },
        give: (s) => asked.push(`give ${s.gives.map((g) => (g.item ? `${g.count} ${g.item}` : `${g.rupees} rupees`)).join(", ")}`),
      },
    );
    for (let n = 0; n < 60 && asked.length < 3; n++) await game.frames(30);
    assert.deepEqual(asked, ["age adult", "travel TestHarbour:StartPos_Dock (the game's)", "give 1 Item_Bottle, 50 rupees"]);
    // (the test's own copy of the runtime: the flags client it imports was loaded before the flags mod was stood in, so
    // the beginning is kept for this sitting, as with no flags mod; the beginning with the flags mod: beginning.test.ts)
    // (once: more play asks nothing more)
    await game.frames(AFTER * 2);
    assert.equal(asked.length, 3, asked.join(" | "));
    assert.deepEqual(game.faults, []);
  },

  "a start with gifts and no arrival gives them once in play; Link already its age is not switched": async (game: FakeGame, assert) => {
    await game.start();
    game.enterMap("TestVillage", { age: "child", timeOfDay: 9 });
    const asked: string[] = [];
    const start = readStartFile("start.json", { format: "flame.start/2", age: "child", gives: [{ item: "Item_Bottle", count: 2 }] } as unknown as Json);
    startBeginning(start, async () => (asked.push("travel"), true), hereIn(start), [], {
      setAge: async (age) => (asked.push(`age ${age}`), { done: true }),
      give: (s) => asked.push(`give ${s.gives.map((g) => `${g.count} ${g.item}`).join(", ")}`),
    });
    await game.frames(AFTER * 3);
    assert.deepEqual(asked, ["give 2 Item_Bottle"]);
    assert.deepEqual(game.faults, []);
  },

  "the start in a game map plays with no maps mod: the mod alone reads it and starts": async (game: FakeGame, assert) => {
    game.addMod("test/fixture-game");
    await game.start();
    for (let n = 0; n < 240 && !said(game).some((t) => /started$/.test(t)); n++) await game.frames(1);
    assert.ok(said(game).includes("start: started"), said(game).join(" | "));
    assert.equal(said(game).filter((t) => /maps mod/.test(t)).length, 0, "no maps mod asked for");
    assert.deepEqual(game.faults, []);
  },
} satisfies Tests;
