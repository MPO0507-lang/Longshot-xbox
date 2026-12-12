// The code review's findings (2026-12-09), each with the test that failed before its fix. The first tests are the
// structure's own rules over made-up pickups and items (they run with or without the campaign beside the mod); the
// last plays the mod's own small campaign (test/fixture: the bottle by Zora's Domain's pool) in the fake game.

import type { FakeGame, Tests } from "longshot/testing";

import type { Json } from "../vendor/@longshot/campaign-lib@0.1.0/dist/data/read.js";
import { DataError } from "../vendor/@longshot/campaign-lib@0.1.0/dist/data/read.js";
import { readItemFile } from "../vendor/@longshot/campaign-lib@0.1.0/dist/items/item.js";
import * as pickup from "../vendor/@longshot/campaign-lib@0.1.0/dist/pickups/pickup.js";
import { pickupItem, readPickupFile } from "../vendor/@longshot/campaign-lib@0.1.0/dist/pickups/pickup.js";
import { beside } from "./absent.ts";
import * as declare from "../src/declare.ts";
import * as runtime from "../src/runtime.ts";

const broken = (f: () => unknown): string => {
  try {
    f();
    return "(nothing thrown)";
  } catch (e) {
    return e instanceof DataError ? e.message : `${(e as Error).name}: ${(e as Error).message}`;
  }
};

const BOTTLE = {
  format: "flame.pickup/1",
  id: "zora-bottle",
  gives: "Item_Bottle",
  name: "Empty Bottle",
  getMessage: "You got an Empty Bottle!",
  flag: "ZoraBottleTaken",
  at: { map: "ZoraDomain", position: [1.5, 0, 12], age: "child" },
};
const read = (over: object, file = "data/pickups/p/pickup.json") => ({
  file,
  pickup: readPickupFile(file, { ...BOTTLE, ...over } as Json),
});

/** A sword drawn by a mesh, a stone drawn by the game as a model of its own, and a letter that takes over a game item. */
const ITEMS = [
  {
    format: "flame.item/1",
    id: "blade",
    kind: "weapon",
    from: "Weapon_Sword_Kokiri",
    mesh: "blade.glb",
    tiers: [{ id: "blade-1", name: "Blade" }],
  },
  {
    format: "flame.item/1",
    id: "stone",
    kind: "key",
    from: "Item_Stone_Fire",
    slot: "none",
    tiers: [{ id: "stone", name: "Stone", model: { gltf: "stone.glb", from: "Item_ZeldaLetter" } }],
  },
  {
    format: "flame.item/1",
    id: "note",
    kind: "key",
    from: "Item_AlarmCucco",
    tiers: [
      { id: "note", name: "Note", takes: "Item_ZeldaLetter", model: { gltf: "note.glb", from: "Item_ZeldaLetter" } },
    ],
  },
].map((it) => readItemFile(`data/items/${it.id}/item.json`, it as unknown as Json));

export default {
  "what a pickup gives is an item of the game's or a tier there is: a tier's id written wrong is refused at the start":
    async (game: FakeGame, assert) => {
      // (a pickup that gives a tier asks for the items mod: it is in this game)
      beside(game, "items");
      await game.start();
      const tiers = new Set(["rare-metal"]);
      pickup.checkPickups([read({}), read({ id: "star-iron", gives: "rare-metal", flag: "RareMetalTaken" })], tiers);
      assert.equal(
        broken(() => pickup.checkPickups([read({ gives: "rare-metall" })], tiers)),
        "data/pickups/p/pickup.json at gives: \"rare-metall\" is no tier of the campaign's items (the game's items are named as the game names them: Item_Bottle)",
      );
      // (without the items at hand, as the maps read the pickups: only the pickups' own rules)
      pickup.checkPickups([read({ gives: "rare-metall" })]);
      assert.match(
        broken(() => pickup.checkPickups([read({}, "a.json"), read({ id: "other" }, "b.json")])),
        /^b\.json at flag: the flag "ZoraBottleTaken" is a\.json's too/,
      );
    },

  "the flag a pickup that appears lies there by is no other pickup's flag": (_game: FakeGame, assert) => {
    const iron = read({ id: "star-iron", flag: "RareMetalTaken", appears: "GuardianDown" }, "a.json");
    assert.equal(pickup.liesFlag(iron.pickup), "StarIronLies");
    pickup.checkPickups([iron, read({}, "b.json")]);
    assert.match(
      broken(() => pickup.checkPickups([iron, read({ flag: "StarIronLies" }, "b.json")])),
      /^a\.json at id: "star-iron" lies there by the flag StarIronLies, which is b\.json's too/,
    );
  },

  "a pickup that gives a tier is made of the game's item the tier is, takes over, or is built on": (
    _game: FakeGame,
    assert,
  ) => {
    const of = declare.tiersOf(ITEMS);
    assert.deepEqual(
      of.tiers,
      { "blade-1": "Weapon_Sword_Kokiri", stone: "Item_Stone_Fire", note: "Item_ZeldaLetter" },
      "a taken item's is the game's item it takes over, not the one its file is built on",
    );
    assert.deepEqual([...of.meshed], ["blade-1"], "drawn by a mesh of the campaign's");
    assert.deepEqual(Object.keys(of.models).sort(), ["note", "stone"], "drawn by the game as a model of their own");
  },

  "the pickups that lie in a tier's mesh are told to the items' looks: the copies of the tiers drawn by a mesh, no other":
    (_game: FakeGame, assert) => {
      const pickups = [
        read({ id: "old-blade", gives: "blade-1", flag: "A" }),
        read({ id: "red-stone", gives: "stone", flag: "B" }),
        read({ flag: "C" }),
      ].map((r) => r.pickup);
      assert.deepEqual(runtime.lyingAs(pickups, ITEMS), { [pickupItem(pickups[0])]: "blade-1" });
      assert.deepEqual(runtime.lyingAs([pickups[1], pickups[2]], ITEMS), {}, "none: nothing to tell");
    },

  "a pickup of a game map just taken (its copy in the pouch, its flag not yet set) is not set there again": async (
    game: FakeGame,
    assert,
  ) => {
    game.addMod("test/fixture");
    game.enterMap("ZoraDomain", { age: "child" });
    await game.start();
    for (let n = 0; n < 240 && !game.logs.some((l) => /started$/.test(l.text)); n++) await game.frames(1);
    const bottle = readPickupFile("p.json", BOTTLE as Json);
    assert.equal(runtime.liesNow(bottle, "ZoraDomain", "child"), true, "not taken: it lies there");
    // (the game's get event: the copy in the pouch, nothing taken back until it is over; a movie stands for it here,
    // as the fake game takes nothing back then either)
    game.setState({ mode: "movie" });
    game.setHeld(pickupItem(bottle), 1);
    await game.frames(2);
    assert.equal(
      runtime.liesNow(bottle, "ZoraDomain", "child"),
      false,
      "the copy is Link's: none lies there, none is set there again",
    );
    assert.equal(runtime.liesNow(bottle, "KakarikoVillage", "child"), false);
  },
} satisfies Tests;
