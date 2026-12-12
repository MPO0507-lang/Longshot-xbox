// The mod without its siblings (each optional: game/campaign-lib/docs/data.md, "Living without a sibling"), over
// the tests' small campaigns: it starts with no fault and says once what each missing sibling switches off; a
// minigame that asks for a missing sibling (a round in a map of the campaign's without the maps mod, a prize that is a
// tier of the campaign's without the items mod) is refused by name. A sibling is absent when the test does not add it
// (absent.ts, for the mod as a system mod too). On a Longshot from before `hasMod` these skip themselves.

import type { FakeGame, Tests } from "longshot/testing";

import { MODS } from "../vendor/@longshot/campaign-lib@0.1.0/dist/data/mods.js";
import { absent, notHere } from "./absent.ts";

const said = (game: FakeGame) => game.logs.map((l) => l.text);
const fake = (game: FakeGame, name: keyof typeof MODS, exports: object = {}) =>
  game.fakeMod(MODS[name], { exports: exports as never });
const FLAGS = { all: () => ({}), set: () => true };
const LAID = { laid: () => ({ places: [], grounds: [] }), music: () => false };
const HUD = { show: () => true };

/** The mod over a campaign of the tests', started; what its start threw (a data file refused), from the file's name
 *  on, "" when it started. */
async function over(game: FakeGame, fixture: string): Promise<string> {
  game.addMod(`test/${fixture}`);
  let threw = "";
  try {
    await game.start();
    for (let n = 0; n < 240 && !said(game).includes("minigames: started"); n++) await game.frames(1);
  } catch (e) {
    threw = String(e);
  }
  return threw.replace(/^.*?(?=minigames\/)/s, "").replace(/ \(at DataError[\s\S]*$/, "");
}

/** What the start threw is the refusal's beginning (the fake game cuts a thrown message short): the file, the field
 *  and what it asks for. */
function refusedAs(assert: { ok(v: unknown, m?: string): void }, threw: string, refusal: string): void {
  assert.ok(threw.length >= 80 && refusal.startsWith(threw), `"${threw}" is not the beginning of "${refusal}"`);
}

export default {
  "with no maps mod: a round in a map of the campaign's is refused by name": async (game: FakeGame, assert) => {
    absent(game, "maps");
    fake(game, "flags", FLAGS);
    fake(game, "hud", HUD);
    fake(game, "items");
    // (test/fixture's dive is played in "ember-mine", a map of its campaign's)
    refusedAs(
      assert,
      await over(game, "fixture"),
      `minigames/ember-pool-dive/minigame.json at map: asks for a round in the campaign map "ember-mine" (one in a map of the game's own, ZoraDomain, needs no maps mod): the maps mod (${MODS.maps}) is not in this game`,
    );
  },

  "with no maps mod and rounds measured from Link: it starts, a round is played with no music of its own (said once)":
    async (game: FakeGame, assert) => {
      absent(game, "maps");
      fake(game, "flags", FLAGS);
      fake(game, "hud", HUD);
      fake(game, "items");
      assert.equal(await over(game, "fixture-rounds"), "");
      assert.deepEqual(notHere(game), [
        "maps is not here: a round in a map of the campaign's, and a round's music is off",
      ]);
      assert.ok(said(game).includes("minigames: started"), said(game).join(" | "));
      assert.deepEqual(
        said(game).filter((l) => /laid no map|fault|rror/.test(l)),
        [],
      );
      assert.deepEqual(game.faults, []);
    },

  "with no items mod: a prize of the game's own or rupees reads; a prize that is a tier of the campaign's is refused by name":
    async (game: FakeGame, assert) => {
      absent(game, "items");
      fake(game, "flags", FLAGS);
      fake(game, "hud", HUD);
      fake(game, "maps", LAID);
      refusedAs(
        assert,
        await over(game, "fixture-tier"),
        `minigames/prize/minigame.json at prizes[1].item: asks for the tier "smith-blade-1" (a prize of the game's own, Item_Heart, or rupees, needs no items mod): the items mod (${MODS.items}) is not in this game`,
      );
    },

  "with no items mod and prizes of the game's own: it starts (the campaign's items are not read), said once": async (
    game: FakeGame,
    assert,
  ) => {
    absent(game, "items");
    fake(game, "flags", FLAGS);
    fake(game, "hud", HUD);
    fake(game, "maps", LAID);
    assert.equal(await over(game, "fixture-rounds"), "");
    assert.deepEqual(notHere(game), ["items is not here: a prize that is an item of the campaign's is off"]);
    assert.deepEqual(game.faults, []);
  },

  "with no HUD mod: it starts and plays the same, the clock's line not shown (said once)": async (
    game: FakeGame,
    assert,
  ) => {
    absent(game, "hud");
    fake(game, "flags", FLAGS);
    fake(game, "items");
    fake(game, "maps", LAID);
    assert.equal(await over(game, "fixture-rounds"), "");
    game.enterMap("test-yard", { timeOfDay: 9 });
    await game.frames(120);
    assert.equal(notHere(game).filter((l) => l.startsWith("hud ")).length, 1, notHere(game).join(" | "));
    assert.deepEqual(
      notHere(game).filter((l) => !l.startsWith("hud ")),
      [],
    );
    assert.deepEqual(game.faults, []);
  },

  "with no flags mod: it starts; wins and prizes owed are kept nowhere, and the seeks are off (each said once)": async (
    game: FakeGame,
    assert,
  ) => {
    absent(game, "flags");
    fake(game, "hud", HUD);
    fake(game, "items");
    fake(game, "maps", LAID);
    assert.equal(await over(game, "fixture-rounds"), "");
    game.enterMap("test-yard", { timeOfDay: 9 });
    game.setPlayer({ rupees: 50, maxRupees: 99, position: { x: 100, y: 0, z: 100 } });
    await game.frames(240);
    assert.deepEqual(notHere(game), [
      "flags is not here: keeping the campaign's flags (each reads unset, none is set) is off",
    ]);
    assert.deepEqual(
      said(game).filter((l) => /^seeks: no flags mod/.test(l)),
      ["seeks: no flags mod keeps a hider's spot nor who is found: the seeks are off"],
    );
    assert.deepEqual(
      said(game).filter((l) => / hides at spot /.test(l)),
      [],
      "no spot picked over and over",
    );
    assert.deepEqual(
      said(game).filter((l) => /does not answer|fault|rror/.test(l)),
      [],
    );
    assert.deepEqual(game.faults, []);
  },

  "truly alone (no flags, HUD, items or maps mod): it reads its campaign's minigames and seeks and starts with no fault":
    async (game: FakeGame, assert) => {
      absent(game, "flags", "hud", "items", "maps");
      assert.equal(await over(game, "fixture-rounds"), "");
      game.enterMap("test-yard", { timeOfDay: 9 });
      await game.frames(120);
      assert.ok(said(game).includes("minigames: started"), said(game).join(" | "));
      for (const sibling of ["flags", "items", "maps"])
        assert.ok(
          notHere(game).some((l) => l.startsWith(`${sibling} is not here: `)),
          `${sibling}: ${notHere(game).join(" | ")}`,
        );
      assert.deepEqual(
        said(game).filter((l) => /does not answer|fault|rror/.test(l)),
        [],
      );
      assert.deepEqual(game.faults, []);
    },
} satisfies Tests;
