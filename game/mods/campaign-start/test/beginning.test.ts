// The beginning with a small campaign of its own (test/fixture-arrive: a start with an arrival and an hour) and a
// stand-in for the flags mod, so each case of the flags is played: kept, already begun, not answering. No map is made:
// the test enters the start's game map by its name.

import type { FakeGame, Tests } from "longshot/testing";

import { BEGIN_AFTER, mapName } from "../src/runtime.ts";

const FLAGS = "system/campaign-flags";
const MAPS = "system/campaign-maps";
const BEGUN = ":start.begun";
const AFTER = Math.ceil(BEGIN_AFTER * 60) + 60;

/** The start mod over the fixture campaign, the flags mod stood in by `flags` (what it keeps; null: it answers
 *  nothing, as a flags mod that stopped). `enter`: a playthrough in play in a map (a new game, or a load), the flags
 *  mod telling its flags again as it does at each change of playthrough. */
async function withStart(
  game: FakeGame,
  flags: { [name: string]: number } | null,
): Promise<(map: string, timeOfDay: number) => void> {
  game.addMod("test/fixture-arrive");
  // (the maps mod stood in: an arrival asks for it; it makes no map here)
  game.fakeMod(MAPS, { exports: {} });
  const mod = game.fakeMod(FLAGS, {
    exports: {
      all: () => {
        if (!flags) throw new Error("stopped");
        return { ...flags };
      },
      set: (name: string, value: number) => (flags ? ((flags[name] = value), true) : false),
    },
  });
  await game.start();
  for (let n = 0; n < 240 && !game.logs.some((l) => /started$/.test(l.text)); n++) await game.frames(1);
  return (map, timeOfDay) => {
    game.enterMap(map, { timeOfDay });
    if (flags) mod.emit("reset", { flags: { ...flags } });
  };
}

const begins = (game: FakeGame) =>
  game.logs.filter((l) => l.text.startsWith("start: a new playthrough begins")).map((l) => l.text);
const clockSet = (game: FakeGame) =>
  game.logs.filter((l) => l.text.startsWith("start: a new playthrough's clock")).length;

export default {
  "a new game opened in the start's map begins there: the flag kept by the flags mod, said once, the clock at the start's hour":
    async (game: FakeGame, assert) => {
      const kept: { [name: string]: number } = {};
      const enter = await withStart(game, kept);
      enter(mapName("field"), 3);
      await game.frames(AFTER);
      assert.deepEqual(begins(game), ["start: a new playthrough begins in field at Gate (opened there)"]);
      assert.deepEqual(kept, { [BEGUN]: 1 });
      assert.ok(Math.abs((game.state().timeOfDay ?? -1) - 9) < 0.5, `the clock reads 9: ${game.state().timeOfDay}`);
      assert.deepEqual(game.faults, []);
    },

  "a playthrough already begun is left as it is: nothing said, its clock kept": async (game: FakeGame, assert) => {
    const enter = await withStart(game, { [BEGUN]: 1 });
    enter(mapName("field"), 21);
    await game.frames(AFTER);
    assert.deepEqual(begins(game), []);
    assert.equal(clockSet(game), 0);
    assert.ok(Math.abs((game.state().timeOfDay ?? -1) - 21) < 0.5, `the evening stays: ${game.state().timeOfDay}`);
  },

  "with the flags mod not answering, the beginning waits: nothing is said each frame, and the clock is left": async (
    game: FakeGame,
    assert,
  ) => {
    const enter = await withStart(game, null);
    enter(mapName("field"), 3);
    await game.frames(AFTER + 240);
    assert.deepEqual(begins(game), [], "not said begun: nothing keeps that it did");
    assert.equal(clockSet(game), 0, "a playthrough that may be an old one: its clock is not set");
    assert.ok(Math.abs((game.state().timeOfDay ?? -1) - 3) < 1, `the clock runs on from 3: ${game.state().timeOfDay}`);
    assert.deepEqual(game.faults, []);
  },

  "a beginning given up in one playthrough is tried again in the next (the title screen between)": async (
    game: FakeGame,
    assert,
  ) => {
    const kept: { [name: string]: number } = {};
    const enter = await withStart(game, kept);
    // (opened in another map: the travel to the start's map is refused, the fixture has no map made; given up)
    const refused = () => game.logs.filter((l) => /^start: field:Gate: /.test(l.text)).length;
    enter("Elsewhere", 3);
    await game.frames(AFTER);
    assert.equal(refused(), 1, game.logs.map((l) => l.text).join(" | "));
    await game.frames(AFTER);
    assert.equal(refused(), 1, "given up for this playthrough: not asked again");
    game.toTitle();
    await game.frames(3);
    enter("Elsewhere", 3);
    await game.frames(AFTER);
    assert.equal(refused(), 2, "another playthrough: tried again");
    assert.deepEqual(begins(game), []);
    // (and one that opens in the start's map begins there, whatever was given up before)
    game.toTitle();
    await game.frames(3);
    enter(mapName("field"), 3);
    await game.frames(AFTER);
    assert.deepEqual(begins(game), ["start: a new playthrough begins in field at Gate (opened there)"]);
    assert.deepEqual(kept, { [BEGUN]: 1 });
  },
} satisfies Tests;
