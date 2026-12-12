// The mod without its siblings (each optional: game/campaign-lib/docs/data.md, "Living without a sibling"), over
// the tests' small campaigns: it starts with no fault and says once what each missing sibling switches off; an
// encounter that asks for a missing sibling (an arena in a map of the campaign's without the maps mod, a prize that is
// a tier of the campaign's without the items mod) is refused by name. A sibling is absent when the test does not add
// it (absent.ts, for the mod as a system mod too). On a Longshot from before `hasMod` these skip themselves.

import type { FakeGame, Tests } from "longshot/testing";

import { MODS } from "../vendor/@longshot/campaign-lib@0.1.0/dist/data/mods.js";
import { absent, notHere } from "./absent.ts";

const said = (game: FakeGame) => game.logs.map((l) => l.text);
const fake = (game: FakeGame, name: keyof typeof MODS, exports: object = {}) =>
  game.fakeMod(MODS[name], { exports: exports as never });
const FLAGS = { all: () => ({}), set: () => true };
const LAID = { laid: () => null, music: () => false };
const HUD = { show: () => true };

/** What the content module refused, from the file's name on (the error's own tail, where it was thrown, left out). */
const refusal = (game: FakeGame): string =>
  String(game.content?.error ?? "")
    .replace(/^.*?(?=encounters\/)/, "")
    .replace(/ \(at DataError .*$/, "");

/** The mod over a campaign of the tests', started (its entry's last line said, or its content module refused). */
async function over(game: FakeGame, fixture: string): Promise<void> {
  game.addMod(`test/${fixture}`);
  await game.start();
  await game.frames(1).catch(() => {});
  for (let n = 0; n < 240 && !game.content?.error && !said(game).some((l) => /; started$/.test(l)); n++)
    await game.frames(1).catch(() => {});
}

export default {
  "with no maps mod: an encounter in a map of the game's own is read and watched; one in a map of the campaign's is refused by name":
    async (game: FakeGame, assert) => {
      absent(game, "maps");
      fake(game, "flags", FLAGS);
      fake(game, "hud", HUD);
      fake(game, "items");
      // (test/fixture-arena has an arena in "cellar", a map of its campaign's)
      await over(game, "fixture-arena");
      assert.equal(
        refusal(game),
        `encounters/cellar-brutes/encounter.json at arena.map: asks for an arena in the campaign map "cellar" (one in a map of the game's own, KakarikoVillage, needs no maps mod): the maps mod (${MODS.maps}) is not in this game`,
      );
      assert.deepEqual(notHere(game), ["maps is not here: an encounter in a map of the campaign's is off"]);
    },

  "with no maps mod and no arena in a map of the campaign's: it starts, and says once what is off": async (
    game: FakeGame,
    assert,
  ) => {
    absent(game, "maps");
    fake(game, "flags", FLAGS);
    fake(game, "hud", HUD);
    fake(game, "items");
    await over(game, "fixture");
    assert.equal(game.content?.error ?? null, null);
    assert.deepEqual(notHere(game), ["maps is not here: an encounter in a map of the campaign's is off"]);
    assert.ok(said(game).includes("battles: 1 enemies, 1 encounters; started"), said(game).join(" | "));
    assert.deepEqual(game.faults, []);
  },

  "with no items mod: a prize of the game's own or rupees reads; a prize that is a tier of the campaign's is refused by name":
    async (game: FakeGame, assert) => {
      absent(game, "items");
      fake(game, "flags", FLAGS);
      fake(game, "hud", HUD);
      fake(game, "maps", LAID);
      await over(game, "fixture-tier");
      assert.equal(
        refusal(game),
        `encounters/prize/encounter.json at gives[1].item: asks for the tier "smith-blade-1" (a prize of the game's own, Item_Heart, or rupees, needs no items mod): the items mod (${MODS.items}) is not in this game`,
      );
      assert.deepEqual(notHere(game), ["items is not here: a prize that is an item of the campaign's is off"]);
    },

  "with no items mod and a prize of the game's own: it starts (the campaign's items are not read), said once": async (
    game: FakeGame,
    assert,
  ) => {
    absent(game, "items");
    fake(game, "flags", FLAGS);
    fake(game, "hud", HUD);
    fake(game, "maps", LAID);
    // (test/fixture gives Item_Heart)
    await over(game, "fixture");
    assert.equal(game.content?.error ?? null, null);
    assert.deepEqual(notHere(game), ["items is not here: a prize that is an item of the campaign's is off"]);
    assert.ok(said(game).includes("battles: 1 enemies, 1 encounters; started"), said(game).join(" | "));
    assert.deepEqual(game.faults, []);
  },

  "with no HUD mod: it starts and plays the same, its wave's line not shown (said once)": async (
    game: FakeGame,
    assert,
  ) => {
    absent(game, "hud");
    fake(game, "flags", FLAGS);
    fake(game, "items");
    fake(game, "maps", LAID);
    await over(game, "fixture");
    game.enterMap("Field", { timeOfDay: 9 });
    await game.frames(120);
    assert.equal(game.content?.error ?? null, null);
    assert.deepEqual(notHere(game).filter((l) => l.startsWith("hud ")).length, 1, notHere(game).join(" | "));
    assert.deepEqual(
      notHere(game).filter((l) => !l.startsWith("hud ")),
      [],
    );
    assert.deepEqual(game.faults, []);
  },

  "with no flags mod: it starts; nothing waits for the flags, and a win is kept nowhere (the flags' line, once)":
    async (game: FakeGame, assert) => {
      absent(game, "flags");
      fake(game, "hud", HUD);
      fake(game, "items");
      fake(game, "maps", LAID);
      await over(game, "fixture");
      game.enterMap("Field", { timeOfDay: 9 });
      await game.frames(120);
      assert.equal(game.content?.error ?? null, null);
      assert.deepEqual(notHere(game), [
        "flags is not here: keeping the campaign's flags (each reads unset, none is set) is off",
      ]);
      assert.deepEqual(
        said(game).filter((l) => /does not answer|fault|rror/.test(l)),
        [],
      );
      assert.deepEqual(game.faults, []);
    },

  "truly alone (no flags, HUD, items or maps mod): it reads its campaign's enemies and encounters and starts with no fault":
    async (game: FakeGame, assert) => {
      absent(game, "flags", "hud", "items", "maps");
      await over(game, "fixture");
      game.enterMap("Field", { timeOfDay: 9 });
      await game.frames(120);
      assert.equal(game.content?.error ?? null, null);
      assert.ok(said(game).includes("battles: 1 enemies, 1 encounters; started"), said(game).join(" | "));
      for (const sibling of ["flags", "hud", "items", "maps"])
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
