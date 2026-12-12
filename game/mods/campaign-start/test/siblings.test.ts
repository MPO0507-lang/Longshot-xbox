// The mod without its siblings (each optional: game/campaign-lib/docs/data.md, "Living without a sibling"), over
// the tests' small campaigns: with no flags mod the beginning is kept nowhere and plays again at each load; with no
// maps mod a start that names an arrival is refused by name, and one that names none plays; truly alone, it skips the
// opening. A sibling is absent when the test does not add it (a `game.fakeMod` stand-in counts as there; absent.ts, for
// the mod as a system mod too). On a Longshot from before `hasMod` every sibling is taken as there: these skip
// themselves.

import type { FakeGame, Tests } from "longshot/testing";

import { BEGIN_AFTER, mapName } from "../src/runtime.ts";
import { absent } from "./absent.ts";

const MAPS = "system/campaign-maps";
const AFTER = Math.ceil(BEGIN_AFTER * 60) + 60;

const texts = (game: FakeGame) => game.logs.map((l) => l.text);
const begins = (game: FakeGame) => texts(game).filter((l) => l.startsWith("start: a new playthrough begins"));

async function started(game: FakeGame): Promise<void> {
  await game.start();
  for (let n = 0; n < 240 && !texts(game).some((l) => /started$/.test(l)); n++) await game.frames(1);
}

export default {
  "with no flags mod the beginning is kept nowhere: it begins once a playthrough, the clock set, and again at each load; said once":
    async (game: FakeGame, assert) => {
      absent(game, "flags");
      game.addMod("test/fixture-arrive");
      game.fakeMod(MAPS, { exports: {} });
      await started(game);
      game.enterMap(mapName("field"), { timeOfDay: 3 });
      await game.frames(AFTER * 2);
      assert.deepEqual(
        begins(game),
        ["start: a new playthrough begins in field at Gate (opened there)"],
        "once, not each frame",
      );
      assert.ok(Math.abs((game.state().timeOfDay ?? -1) - 9) < 0.5, `the clock reads 9: ${game.state().timeOfDay}`);
      game.saveGame(0);
      game.reload();
      await game.frames(AFTER);
      assert.equal(begins(game).length, 2, "after a load: nothing kept that it began");
      const lines = texts(game);
      assert.deepEqual(
        lines.filter((l) => /is not here/.test(l)),
        ["flags is not here: keeping the campaign's flags (each reads unset, none is set) is off"],
      );
      assert.deepEqual(
        lines.filter((l) => /no flags mod keeps/.test(l)),
        ["start: no flags mod keeps the beginning: it plays again at each load"],
      );
      assert.deepEqual(
        lines.filter((l) => /does not answer/.test(l)),
        [],
      );
      assert.deepEqual(game.faults, []);
    },

  "with no maps mod a start that names an arrival is refused, naming the field and the mod to add": async (
    game: FakeGame,
    assert,
  ) => {
    absent(game, "maps");
    game.addMod("test/fixture-arrive");
    let said = "";
    try {
      await game.start();
      await game.frames(30);
    } catch (e) {
      said = String(e);
    }
    said += game.faults.map((f) => String((f as { message?: string }).message ?? f)).join(" | ");
    assert.match(
      said,
      /start\/start\.json at arrive: asks for an arrival in the campaign map "field": the maps mod \(system\/campaign-maps\) is not in this game/,
    );
  },

  "with no maps mod a start that names no arrival plays: its skips handed to the game": async (
    game: FakeGame,
    assert,
  ) => {
    absent(game, "maps");
    game.addMod("test/fixture");
    game.fakeMod("system/campaign-flags", { exports: { all: () => ({}), set: () => true } });
    await started(game);
    assert.ok([...game.skips].length > 0, "the fixture's skips");
    assert.ok(texts(game).includes("start: started"));
    assert.deepEqual(game.faults, []);
  },

  "truly alone (no flags mod, no maps mod): it starts with no fault and skips what its campaign's start names": async (
    game: FakeGame,
    assert,
  ) => {
    absent(game, "flags", "maps");
    game.addMod("test/fixture");
    await started(game);
    game.enterMap("Field", { timeOfDay: 3 });
    await game.frames(AFTER);
    assert.ok([...game.skips].length > 0, "the fixture's skips");
    assert.ok(texts(game).includes("start: started"), texts(game).join(" | "));
    assert.deepEqual(begins(game), [], "no arrival: nothing begins");
    assert.deepEqual(
      texts(game).filter((l) => /fault|rror/.test(l)),
      [],
    );
    assert.deepEqual(game.faults, []);
  },
} satisfies Tests;
