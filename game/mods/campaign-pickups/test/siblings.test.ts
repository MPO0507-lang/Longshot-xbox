// The mod without its siblings (README, "Works alone / with"): the flags and the items, each optional. Over small
// campaigns of the tests' own: test/fixture (a bottle, the game's own item, at a place of a game map) and
// test/fixture-tier (a pickup that gives a tier of the campaign's items, drawn by a mesh).

import type { FakeGame, Tests } from "longshot/testing";

import type { Json } from "../vendor/@longshot/campaign-lib@0.1.0/dist/data/read.js";
import { pickupItem, readPickupFile } from "../vendor/@longshot/campaign-lib@0.1.0/dist/pickups/pickup.js";

import { absent, beside, notHere } from "./absent.ts";

const ITEMS = "system/campaign-items";
const NO_FLAGS = "flags is not here: keeping the campaign's flags (each reads unset, none is set) is off";
const NO_ITEMS = "items is not here: a pickup that gives a campaign tier, and a tier's look on one lying is off";

const BOTTLE = pickupItem(
  readPickupFile("p.json", {
    format: "pickup/1",
    id: "zora-bottle",
    gives: "Item_Bottle",
    name: "Empty Bottle",
    getMessage: "You got it!",
    flag: "ZoraBottleTaken",
  } as Json),
);

const until = async (game: FakeGame, done: () => boolean, frames = 240): Promise<boolean> => {
  for (let n = 0; n < frames && !done(); n++) await game.frames(1);
  return done();
};
const lying = (game: FakeGame) => game.spawned.live.filter((s) => s.type === BOTTLE);
const texts = (game: FakeGame) => game.logs.map((l) => l.text);

/** A campaign of the tests' played, the child in Zora's Domain, the mod started. */
async function played(game: FakeGame, fixture: string): Promise<void> {
  game.addMod(fixture);
  game.enterMap("ZoraDomain", { age: "child" });
  await game.start();
  await until(game, () => texts(game).some((l) => /^pickups: started$/.test(l)));
}

/** The bottle taken as the game takes one: the copy lying there gone, one in Link's pouch; the runtime gives the
 *  bottle for it. */
async function take(game: FakeGame): Promise<void> {
  const [b] = lying(game);
  game.removeActor(b.testKey);
  game.setHeld(BOTTLE, 1);
  await until(game, () => game.grants.some((g) => g.item === "Item_Bottle"));
  await game.frames(30);
}

export default {
  "without the items mod: it starts with no fault, says so once, and a pickup of the game's own item lies there and is taken as ever":
    async (game: FakeGame, assert) => {
      absent(game, "items");
      beside(game, "flags");
      await played(game, "test/fixture");
      assert.equal(game.content?.error ?? null, null, String(game.content?.error));
      assert.deepEqual(notHere(game), [NO_ITEMS]);
      assert.ok(await until(game, () => lying(game).some((s) => s.state === "made")), "the bottle lies there");
      await take(game);
      assert.ok(
        game.grants.some((g) => g.item === "Item_Bottle"),
        JSON.stringify(game.grants),
      );
      assert.equal(lying(game).length, 0, "taken, and kept as taken by the flags");
      assert.deepEqual(game.faults, []);
      assert.deepEqual(
        texts(game).filter((l) => /fault|rror/.test(l)),
        [],
      );
    },

  "without the items mod, a pickup that gives a tier of the campaign's is refused by name; with it, it is read": async (
    game: FakeGame,
    assert,
  ) => {
    absent(game, "items");
    game.addMod("test/fixture-tier");
    await game.start();
    await game.frames(30).catch(() => undefined);
    assert.match(
      String(game.content?.error),
      /pickups\/old-blade\/pickup\.json at gives: asks for the tier "blade-1" \(a pickup of one of the game's own items, Item_Bottle, needs no items mod\): the items mod \([a-z/.-]+items\) is not in this game/,
    );
    assert.deepEqual(Object.keys(game.content?.names ?? {}), [], "no pickup made of a refused file");
  },

  "with the items mod there, the same pickup is read, and the items' looks are told what lies; the items mod refusing is said, not a fault of this mod's":
    async (game: FakeGame, assert) => {
      beside(game, "flags");
      let told: unknown = null;
      // (a stand-in for the items mod: it is in the game, and refuses the second time)
      game.fakeMod(ITEMS, {
        exports: {
          lieAs: (map: unknown) => {
            told = map;
            throw new Error("not now");
          },
        },
      });
      await played(game, "test/fixture-tier");
      await game.frames(10);
      assert.equal(game.content?.error ?? null, null, String(game.content?.error));
      assert.deepEqual(notHere(game), []);
      assert.deepEqual(
        Object.values((told ?? {}) as object),
        ["blade-1"],
        "the copy that lies in the tier's mesh, told to the items",
      );
      assert.ok(
        texts(game).some((l) => /^pickups: the items' looks not told what lies: /.test(l)),
        texts(game).join(" | "),
      );
      assert.deepEqual(game.faults, []);
    },

  "without the flags mod: a pickup taken is given and does not lie there again at once; nothing keeps it as taken, so it lies there again after a load":
    async (game: FakeGame, assert) => {
      absent(game, "flags");
      beside(game, "items");
      await played(game, "test/fixture");
      assert.deepEqual(notHere(game), [NO_FLAGS]);
      assert.ok(
        texts(game).includes("pickups: no flags mod: a pickup taken lies there again after a load"),
        texts(game).join(" | "),
      );
      assert.ok(await until(game, () => lying(game).some((s) => s.state === "made")), "the bottle lies there");
      game.saveGame(0);
      await take(game);
      assert.ok(game.grants.some((g) => g.item === "Item_Bottle"));
      assert.equal(lying(game).length, 0, "not set there again at once");
      assert.ok(
        texts(game).some((l) => /^pickups: zora-bottle taken: Item_Bottle given \(ZoraBottleTaken is not kept/.test(l)),
        texts(game).join(" | "),
      );
      game.reload();
      assert.ok(
        await until(game, () => lying(game).some((s) => s.state === "made")),
        "after a load it lies there again",
      );
      assert.deepEqual(game.faults, []);
    },

  "truly alone (no flags mod, no items mod): it starts with no fault, says each once, and its pickup of a game item lies there and is taken":
    async (game: FakeGame, assert) => {
      absent(game, "flags", "items");
      await played(game, "test/fixture");
      assert.equal(game.content?.error ?? null, null, String(game.content?.error));
      assert.deepEqual(notHere(game).sort(), [NO_FLAGS, NO_ITEMS].sort());
      assert.ok(await until(game, () => lying(game).some((s) => s.state === "made")), "the bottle lies there");
      await take(game);
      assert.ok(
        game.grants.some((g) => g.item === "Item_Bottle"),
        JSON.stringify(game.grants),
      );
      assert.equal(lying(game).length, 0);
      assert.deepEqual(game.faults, []);
      assert.deepEqual(
        texts(game).filter((l) => /fault|rror/.test(l)),
        [],
      );
    },
} satisfies Tests;
