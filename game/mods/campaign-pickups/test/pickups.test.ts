// A pickup at a place of one of the game's own maps (`at`, game/mods/campaign-pickups/docs/pickup.md): read and checked, set there by the
// runtime while Link is in that map at that age, until it is taken; one that `appears` only once its flag is.

import type { FakeGame, Tests } from "longshot/testing";

import type { Json } from "../vendor/@longshot/campaign-lib@0.1.0/dist/data/read.js";
import { atHere, pickupItem, readPickupFile } from "../vendor/@longshot/campaign-lib@0.1.0/dist/pickups/pickup.js";
import { inCampaign, started, storedFlags } from "./campaign.ts";

const broken = (f: () => unknown): string => {
  try {
    f();
    return "read";
  } catch (e) {
    return String((e as Error).message);
  }
};

const bottle = {
  format: "flame.pickup/1",
  id: "zora-bottle",
  gives: "Item_Bottle",
  name: { en: "Empty Bottle" },
  getMessage: { en: "You got an Empty Bottle!" },
  flag: "ZoraBottleTaken",
  at: { map: "ZoraDomain", position: [1.5, 0, 12], age: "child" },
};

const until = async (game: FakeGame, done: () => boolean, frames = 240): Promise<boolean> => {
  for (let n = 0; n < frames && !done(); n++) await game.frames(1);
  return done();
};

/** The bottle's copy as the game has it: asked for or in the map. */
const lying = (game: FakeGame) =>
  game.spawned.live.filter((s) => s.type === pickupItem(readPickupFile("p.json", bottle as Json)));

export default inCampaign({
  "a pickup's place in a game map reads: its map, where, the age (both when left out)": (_game: FakeGame, assert) => {
    const p = readPickupFile("p.json", bottle as Json);
    assert.deepEqual(p.at, { map: "ZoraDomain", position: [1.5, 0, 12], age: "child" });
    const both = readPickupFile("p.json", { ...bottle, at: { map: "ZoraDomain", position: [0, 0, 0] } } as Json);
    assert.equal(both.at?.age, "both");
    assert.ok(atHere(p.at!, "ZoraDomain_Child", "child"), "the game's name of the map's child version");
    assert.ok(!atHere(p.at!, "ZoraDomain", "adult"), "an adult there: not his age");
    assert.ok(!atHere(p.at!, "KakarikoVillage", "child"), "another map");
  },

  "a pickup's place says why it is wrong": (_game: FakeGame, assert) => {
    assert.match(
      broken(() => readPickupFile("p.json", { ...bottle, at: { map: "emberfall", position: [0, 0, 0] } } as Json)),
      /one of the campaign's maps/,
    );
    assert.match(
      broken(() => readPickupFile("p.json", { ...bottle, at: { map: "ZoraDomain", position: [0, 0] } } as Json)),
      /at\.position: wants at least 3/,
    );
    assert.match(
      broken(() =>
        readPickupFile("p.json", { ...bottle, at: { map: "ZoraDomain", position: [0, 0, 0], age: "old" } } as Json),
      ),
      /"child", "adult" or "both"/,
    );
    assert.match(
      broken(() =>
        readPickupFile("p.json", { ...bottle, at: { map: "ZoraDomain", position: [0, 0, 0], where: 1 } } as Json),
      ),
      /where/,
    );
  },

  "the bottle lies in Zora's Domain while the child is there, until it is taken": async (game: FakeGame, assert) => {
    game.enterMap("KakarikoVillage", { age: "child" });
    await game.start();
    await started(game);
    await game.frames(30);
    assert.equal(lying(game).length, 0, "not in another map");
    game.enterMap("ZoraDomain", { age: "child" });
    assert.ok(await until(game, () => lying(game).some((s) => s.state === "made")), JSON.stringify(game.spawned));
    const [b] = lying(game);
    assert.ok(
      Math.abs(b.position.x - 5.5) < 1e-3 &&
        Math.abs(b.position.y - 103.9) < 1e-3 &&
        Math.abs(b.position.z + 26.5) < 1e-3,
      JSON.stringify(b.position),
    );
    await game.frames(30);
    assert.equal(lying(game).length, 1, "set there once");
    // (taken: the game's get event leaves the copy in the pouch, the game removes the copy lying there; the runtime
    // gives the bottle for it and sets the flag)
    game.removeActor(b.testKey);
    game.setHeld(pickupItem(readPickupFile("p.json", bottle as Json)), 1);
    assert.ok(await until(game, () => storedFlags(game).ZoraBottleTaken === 1), JSON.stringify(storedFlags(game)));
    assert.ok(await until(game, () => lying(game).length === 0), "not set there again once taken");
    game.enterMap("KakarikoVillage", { age: "child" });
    await game.frames(30);
    game.enterMap("ZoraDomain", { age: "child" });
    await game.frames(60);
    assert.equal(lying(game).length, 0, "never again once taken");
  },

  "the Star Iron lies as its own model (the tier's, Zelda's Letter's material): the copy drawn in it, not the stone it is built on":
    async (game: FakeGame, assert) => {
      await game.start();
      await started(game);
      type Def = {
        id?: string;
        model?: string;
        add?: { ref: string; from: string }[];
        gltf?: string;
        from?: string;
        skin?: { [t: string]: unknown };
      };
      const decls = (game.content!.plan as { decls: { kind: string; def: Def }[] }).decls;
      const made = decls.find((d) => d.kind === "item" && d.def.id === "StarIron")?.def;
      const look = decls.find((d) => d.kind === "model" && d.def.id === "StarIron")?.def;
      assert.ok(look?.gltf?.endsWith("items/rare-metal/rare-metal-game.glb"), `its Blender model: ${look?.gltf}`);
      assert.equal(look?.from, "Item_ZeldaLetter");
      assert.equal(Object.keys(look?.skin ?? {}).length, 5, "the letter's five textures its own");
      assert.ok(made?.model, "the copy drawn as that model");
      assert.deepEqual(
        made?.add?.map((a) => a.ref),
        ["PouchContentRef"],
        "no ModelInfoRef from the stone it is built on",
      );
    },

  "the adult does not find the child's bottle": async (game: FakeGame, assert) => {
    game.enterMap("ZoraDomain", { age: "adult" });
    await game.start();
    await started(game);
    await game.frames(60);
    assert.equal(lying(game).length, 0);
  },
} satisfies Tests);
