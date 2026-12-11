// The mod without its siblings (each optional: game/campaign-lib/docs/data.md, "Living without a sibling"), over
// the tests' campaign of maps alone (test/fixture-maps-only): it reads and makes its maps and starts with no fault,
// saying once what each missing sibling switches off; a scene that asks for a missing sibling (lays a pickup, lays a
// shelf, places an item of the campaign's) is refused by name. A sibling is absent when the test does not add it
// (absent.ts, for the mod as a system mod too). On a Longshot from before `hasMod` these skip themselves.

import type { FakeGame, Tests } from "longshot/testing";

import { MODS } from "../vendor/@longshot/campaign-lib@0.1.0/dist/data/mods.js";
import { word } from "../vendor/@longshot/campaign-lib@0.1.0/dist/data/names.js";
import { sceneNodes } from "../vendor/@longshot/campaign-lib@0.1.0/dist/maps/glb.js";
import { layoutOf } from "../vendor/@longshot/campaign-lib@0.1.0/dist/maps/map.js";
import { checkTiers, laidIn, withPickups, withShelves } from "../vendor/@longshot/campaign-lib@0.1.0/dist/maps/read.js";
import { absent, notHere } from "./absent.ts";

const START = { name: "Gate", translation: [0, 0, 0], extras: { start: "Gate" } };
const node = (name: string, extras: object) => ({ name, translation: [1, 0, 1], extras });
const scene = (...nodes: unknown[]) => layoutOf("s.glb", sceneNodes({ nodes: [START, ...nodes] }));

const refused = (f: () => unknown): string => {
  try {
    f();
  } catch (e) {
    return String((e as Error).message ?? e);
  }
  return "read";
};

async function mapsOnly(game: FakeGame): Promise<string[]> {
  game.addMod("test/fixture-maps-only");
  await game.start();
  for (let n = 0; n < 240 && !game.logs.some((l) => /started$/.test(l.text)); n++) await game.frames(1);
  return game.logs.map((l) => l.text);
}

const fake = (game: FakeGame, name: keyof typeof MODS, exports: object = {}) =>
  game.fakeMod(MODS[name], { exports: exports as never });
const flagsStandIn = { all: () => ({}), set: () => true };

export default {
  "with no pickups mod: the maps are made, no pickup is read or laid (said once), and a scene that lays one is refused by name":
    async (game: FakeGame, assert) => {
      absent(game, "pickups");
      fake(game, "flags", flagsStandIn);
      fake(game, "items");
      fake(game, "shops");
      const logs = await mapsOnly(game);
      assert.equal(game.content?.error ?? null, null);
      assert.deepEqual(notHere(game), ["pickups is not here: laying a pickup in a map is off"]);
      assert.ok(logs.includes("maps: started"), logs.join(" | "));
      assert.deepEqual(laidIn().pickups, [], "none read");
      assert.equal(
        refused(() => withPickups("s.glb", scene(node("Bottle", { pickup: "zora-bottle" })), [])),
        `s.glb: lays the pickup zora-bottle: asks for a pickup laid in a map (an empty with the custom property pickup): the pickups mod (${MODS.pickups}) is not in this game`,
      );
      assert.equal(
        refused(() => withPickups("s.glb", scene(node("Rock", { actor: "Obj_Rock_A_01" })), [])),
        "read",
        "a scene that lays none reads as before",
      );
      assert.deepEqual(game.faults, []);
    },

  "with no shops mod: the maps are made, no shelf is laid (said once), and a scene that lays one is refused by name":
    async (game: FakeGame, assert) => {
      absent(game, "shops");
      fake(game, "flags", flagsStandIn);
      fake(game, "items");
      fake(game, "pickups");
      const logs = await mapsOnly(game);
      assert.equal(game.content?.error ?? null, null);
      assert.deepEqual(notHere(game), ["shops is not here: laying a shelf shop in a map is off"]);
      assert.ok(logs.includes("maps: started"), logs.join(" | "));
      assert.equal(
        refused(() => withShelves("s.glb", "hall", scene(node("Keeper", { shelf: "goron-stall" })), [])),
        `s.glb: lays the shelf goron-stall: asks for a shelf shop laid in a map (an empty with the custom property shelf): the shops mod (${MODS.shops}) is not in this game`,
      );
      assert.deepEqual(game.faults, []);
    },

  "with no items mod: the maps are made with the game's own items; a scene that places an item of the campaign's is refused by name":
    async (game: FakeGame, assert) => {
      absent(game, "items");
      fake(game, "flags", flagsStandIn);
      fake(game, "pickups");
      fake(game, "shops");
      const logs = await mapsOnly(game);
      assert.equal(game.content?.error ?? null, null);
      assert.deepEqual(notHere(game), ["items is not here: placing an item of the campaign's in a map is off"]);
      assert.ok(logs.includes("maps: started"), logs.join(" | "));
      const tier = `Item_${word(MODS.items)}_EmberBlade2`;
      assert.match(
        refused(() => checkTiers("s.glb", scene(node("Chest", { actor: "Obj_TBox_A_01", params: { Drop: tier } })))),
        new RegExp(
          `^s\\.glb: places Obj_TBox_A_01 with the campaign item ${tier}: asks for an item of the campaign's .*: the items mod \\(${MODS.items.replace(/[/.]/g, "\\$&")}\\) is not in this game$`,
        ),
      );
      assert.match(
        refused(() => checkTiers("s.glb", scene(node("Blade", { actor: tier })))),
        /the items mod/,
        "the item lying there itself",
      );
      assert.equal(
        refused(() =>
          checkTiers("s.glb", scene(node("Chest", { actor: "Obj_TBox_A_01", params: { Drop: "Item_Bottle" } }))),
        ),
        "read",
        "one of the game's own needs no items mod",
      );
      assert.deepEqual(game.faults, []);
    },

  "with no flags mod: the maps are made and start; nothing of them is kept (the flags' line, once)": async (
    game: FakeGame,
    assert,
  ) => {
    absent(game, "flags");
    fake(game, "items");
    fake(game, "pickups");
    fake(game, "shops");
    const logs = await mapsOnly(game);
    game.enterMap("Field", { timeOfDay: 9 });
    await game.frames(120);
    assert.equal(game.content?.error ?? null, null);
    assert.deepEqual(notHere(game), [
      "flags is not here: keeping the campaign's flags (each reads unset, none is set) is off",
    ]);
    assert.ok(logs.includes("maps: started"), logs.join(" | "));
    assert.deepEqual(
      game.logs.map((l) => l.text).filter((l) => /does not answer|fault|rror/.test(l)),
      [],
    );
    assert.deepEqual(game.faults, []);
  },

  "truly alone (no flags, items, pickups or shops mod): its maps are read, made and started with no fault, each line said once":
    async (game: FakeGame, assert) => {
      absent(game, "flags", "items", "pickups", "shops");
      const logs = await mapsOnly(game);
      game.enterMap("Field", { timeOfDay: 9 });
      await game.frames(120);
      assert.equal(game.content?.error ?? null, null);
      assert.ok(logs.includes("maps: 1 maps read, 1 made; 0 pickups, 0 shelves laid"), logs.join(" | "));
      assert.ok(logs.includes("maps: started"), logs.join(" | "));
      assert.deepEqual([...notHere(game)].sort(), [
        "flags is not here: keeping the campaign's flags (each reads unset, none is set) is off",
        "items is not here: placing an item of the campaign's in a map is off",
        "pickups is not here: laying a pickup in a map is off",
        "shops is not here: laying a shelf shop in a map is off",
      ]);
      assert.deepEqual(
        game.logs.map((l) => l.text).filter((l) => /does not answer|fault|rror|not read/.test(l)),
        [],
      );
      assert.deepEqual(game.faults, []);
    },
} satisfies Tests;
