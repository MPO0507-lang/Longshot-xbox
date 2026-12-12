// A chest or an item the game placed that `appears` (pickup/2 `takes`, docs/pickup.md): there in its game map only once
// its flag is set. The reader (`appears` on a `takes` read; its own flag refused), and the mod over a campaign of the
// tests' (test/fixture-appears, a made-up map and placement): as the map loads with the flag clear the game's chest is
// taken away; once the flag is set, the next load leaves it there; a map without it, nothing.

import type { AddedFakeMod, FakeGame, Tests } from "longshot/testing";

import type { Json } from "../vendor/@longshot/campaign-lib@0.1.0/dist/data/read.js";
import { readTakenPickupFile } from "../vendor/@longshot/campaign-lib@0.1.0/dist/pickups/pickup.js";

import { takenPresence } from "../src/presence.ts";

import { absent, beside } from "./absent.ts";

const FILE = "pickups/chest/pickup.json";
const TAKES = { map: "FakeForest", placement: "0x00A1B2C3D4E5F607" };
const ID = "00a1b2c3d4e5f607";
const CHEST = "Obj_TBox_Test_01";
const AT = { x: 4, y: 1, z: -3 };
const texts = (game: FakeGame) => game.logs.map((l) => l.text);
const until = async (game: FakeGame, done: () => boolean, frames = 240): Promise<boolean> => {
  for (let n = 0; n < frames && !done(); n++) await game.frames(1);
  return done();
};
const chestThere = (game: FakeGame): boolean => game.actors({ file: CHEST }).length > 0;

/** The map's placements as read.placements answers them, and the chest the game set up there (with a pot beside it,
 *  of another file, that nothing touches). */
function forest(game: FakeGame): void {
  game.contentData({
    placements: {
      FakeForest_Child: [
        { id: ID, actor: CHEST, layer: "dynamic", position: [AT.x, AT.y, AT.z] },
        { id: "0000000000000abc", actor: "Obj_Pot_Test_01", layer: "dynamic", position: [AT.x + 0.3, AT.y, AT.z] },
      ],
    },
  });
  game.setActor("chest", { file: CHEST, position: AT });
  game.setActor("pot", { file: "Obj_Pot_Test_01", position: { x: AT.x + 0.3, y: AT.y, z: AT.z } });
  // (Link there: the game deletes a despawned actor at his next update)
  game.setPlayer({ position: { x: 0, y: 1, z: 0 } });
}

export default {
  "appears on a takes: read, kept by the keeper as a flag of the campaign's; its own flag refused": (
    _game: FakeGame,
    assert,
  ) => {
    const t = readTakenPickupFile(FILE, {
      format: "pickup/2",
      id: "chest",
      takes: TAKES,
      appears: "ChestShown",
    } as unknown as Json);
    assert.deepEqual(t, { id: "chest", takes: { map: "FakeForest", placement: ID }, appears: "ChestShown" });
    const kept = takenPresence([t]);
    assert.deepEqual(
      kept.map((k) => [k.map, k.placement, k.what]),
      [["FakeForest", ID, "chest"]],
    );
    assert.equal(
      takenPresence([readTakenPickupFile(FILE, { format: "pickup/2", id: "chest", takes: TAKES } as unknown as Json)])
        .length,
      0,
      "no appears: nothing kept",
    );
    assert.throws(
      () =>
        readTakenPickupFile(FILE, {
          format: "pickup/2",
          id: "chest",
          takes: TAKES,
          flag: "ChestShown",
          appears: "ChestShown",
        } as unknown as Json),
      /at appears: "ChestShown" is its own flag/,
    );
    assert.throws(
      () =>
        readTakenPickupFile(FILE, {
          format: "pickup/2",
          id: "chest",
          takes: TAKES,
          appears: ":ChestShown",
        } as unknown as Json),
      /at appears/,
      "a campaign flag's id, as a pickup's own appears",
    );
  },

  "a game chest that appears: taken away as its map loads while its flag is clear; there at the next load once it is set":
    async (game: FakeGame, assert) => {
      absent(game, "items");
      beside(game, "flags");
      game.addMod("test/fixture-appears");
      forest(game);
      game.enterMap("FakeForest_Child", { age: "child" });
      await game.start();
      assert.ok(
        await until(game, () => texts(game).includes("pickups: started") || !!game.content?.error),
        String(game.content?.error),
      );
      assert.ok(
        await until(game, () => !chestThere(game)),
        `the chest taken away: ${texts(game)
          .filter((l) => /pickups/.test(l))
          .join(" | ")}`,
      );
      assert.ok(
        texts(game).includes(
          `pickups: hidden-chest not there in FakeForest_Child (by its flag): ${CHEST} ${ID} taken away`,
        ),
        texts(game).join(" | "),
      );
      assert.equal(game.actors({ file: "Obj_Pot_Test_01" }).length, 1, "the pot beside it stays");
      // (the flag set: the chest is the game's again from the next load of its map, as the game reads its own Presence)
      // (a playthrough where the flag is set, loaded: as a quest's step would have set it)
      (game.mod("system/campaign-flags") as AddedFakeMod).seedStorage(
        "save",
        { flags: { ChestShown: 1 } },
        { slot: 0 },
      );
      game.loadSlot(0);
      await game.frames(10);
      game.enterMap("FakeLake_Child", { age: "child" });
      await game.frames(5);
      forest(game);
      await game.frames(2);
      game.enterMap("FakeForest_Child", { age: "child" });
      await game.frames(30);
      assert.ok(chestThere(game), "there once its flag is set");
      assert.deepEqual(game.faults, []);
    },

  "without the flags mod the chest never appears (its flag reads unset), and a map without it is left alone": async (
    game: FakeGame,
    assert,
  ) => {
    absent(game, "items", "flags");
    game.addMod("test/fixture-appears");
    game.setActor("other", { file: CHEST, position: AT });
    game.contentData({ placements: { FakeLake_Child: [{ id: ID, actor: CHEST, position: [AT.x, AT.y, AT.z] }] } });
    game.enterMap("FakeLake_Child", { age: "child" });
    await game.start();
    assert.ok(
      await until(game, () => texts(game).includes("pickups: started") || !!game.content?.error),
      String(game.content?.error),
    );
    await game.frames(30);
    assert.ok(chestThere(game), "another map's chest of the same file and id: not this pickup's map, left alone");
    // (the fake game keeps its actors across maps: the lake's goes with its map, as the game's would)
    game.removeActor("other");
    await game.frames(2);
    forest(game);
    await game.frames(2);
    assert.ok(chestThere(game), "the forest's chest set up");
    game.enterMap("FakeForest_Child", { age: "child" });
    assert.ok(await until(game, () => !chestThere(game)), "in its map: taken away");
    assert.deepEqual(game.faults, []);
  },
} satisfies Tests;
