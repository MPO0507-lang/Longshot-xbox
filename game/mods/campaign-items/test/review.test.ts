// The code review's findings (2026-12-09), each with the test that failed before its fix. The first tests are the
// structure's and the runtime's own rules, over made-up items (they run with or without the campaign beside the mod);
// the others play Flame of Hope's items in the fake game (campaign.ts: skipped when the mod is tested alone).

import type { FakeGame, Tests } from "longshot/testing";

import type { Json } from "../vendor/@longshot/campaign-lib@0.1.0/dist/data/read.js";
import { DataError } from "../vendor/@longshot/campaign-lib@0.1.0/dist/data/read.js";
import * as catalog from "../vendor/@longshot/campaign-lib@0.1.0/dist/items/catalog.js";
import { ITEMS_MOD, tierGameName, wordOf } from "../vendor/@longshot/campaign-lib@0.1.0/dist/items/catalog.js";
import { type Item, checkCatalog, readItemFile } from "../vendor/@longshot/campaign-lib@0.1.0/dist/items/item.js";
import { byml } from "./byml.ts";
import { inCampaign, started } from "./campaign.ts";
import { AURA_TONGUES } from "../src/flames.ts";
import { CHARGE } from "../src/halo.ts";
import { NEAR_MOST } from "../src/look.ts";
import { blocked } from "../src/runtime.ts";
import { stage, stageFrame, staged } from "../src/stage.ts";

const readItem = (file: string, value: unknown): Item => readItemFile(file, value as Json);

/** What `fn` threw: a DataError's message, or another error's name and message. */
function broken(fn: () => unknown): string {
  try {
    fn();
  } catch (e) {
    return e instanceof DataError ? e.message : `${(e as Error).name}: ${(e as Error).message}`;
  }
  return "(nothing thrown)";
}

const BLADE = {
  format: "flame.item/1",
  id: "test-blade",
  kind: "weapon",
  from: "Weapon_Sword_Kokiri",
  tiers: [
    { id: "test-blade-1", name: "Test Blade" },
    { id: "test-blade-2", name: "Better" },
  ],
};
/** The game's own knife as a tier, and a blade whose second tier costs it (by the tier's id). */
const KNIFE = {
  format: "flame.item/1",
  id: "knife",
  kind: "weapon",
  from: "Item_Sword_Giant",
  slot: "none",
  tiers: [{ id: "giants-knife", game: "Item_Sword_Giant" }],
};
const COSTS_KNIFE = {
  ...BLADE,
  tiers: [BLADE.tiers[0], { ...BLADE.tiers[1], upgrade: { cost: { items: { "giants-knife": 1 } } } }],
};
/** The same, its two tiers the game's own swords (items the fake game knows without a content stage). */
const SWORDS_COST_KNIFE = {
  ...BLADE,
  tiers: [
    { id: "test-blade-1", game: "Item_Sword_Kokiri" },
    { id: "test-blade-2", game: "Item_Sword_Master", upgrade: { cost: { items: { "giants-knife": 1 } } } },
  ],
};

const POUCH_TABLE = "UI/Pouch/PouchTable/PouchTable.game__ui__PouchTable.bgyml";
const withSwordSlot = (game: FakeGame) =>
  game.romfs.add(
    POUCH_TABLE,
    byml({
      ItemArray: [
        { BtnName: "Pa_Sword", Actor: [{ ActorShort: "Weapon_Sword_Kokiri" }] },
        {
          BtnName: "Pa_SlingShot",
          Actor: [{ ActorShort: "Weapon_Range_SlingShot", PouchActorShort: "Pouch_Range_SlingShot" }],
        },
      ],
    }),
  );

/** The campaign played, Link at the origin of a field. */
async function inField(game: FakeGame): Promise<void> {
  withSwordSlot(game);
  await game.start();
  await started(game);
  game.loadSlot(0);
  game.enterMap("test-field");
  game.setPlayer({ position: { x: 0, y: 0, z: 0 } });
  await game.frames(2);
}

const models = (game: FakeGame) => game.gfx.world.shapes.filter((s) => s.kind === "model");

const rules: Tests = {
  "the looks take an actor for a tier only by the very name the items submod made: not another mod's that ends alike (a pickup's copy)":
    (_game: FakeGame, assert) => {
      const it = readItem("data/items/test-blade/item.json", BLADE);
      const tier = it.tiers[1];
      assert.ok(catalog.isTierOf(it, tierGameName(it, tier), tier), `the item made of it: ${tierGameName(it, tier)}`);
      assert.ok(
        !catalog.isTierOf(it, `Obj_${wordOf("system/campaign-pickups")}_TestBlade2`, tier),
        "a pickup's copy named alike (a pickup of id test-blade-2) is not the tier",
      );
      assert.ok(!catalog.isTierOf(it, "Weapon_Sword_TestBlade2", tier), "nor an actor of the game's that ends alike");
      assert.ok(tierGameName(it, tier).includes(`_${wordOf(ITEMS_MOD)}_`));
      const knife = readItem("data/items/knife/item.json", KNIFE);
      assert.ok(
        catalog.isTierOf(knife, "Item_Sword_Giant", knife.tiers[0]),
        "a tier that is the game's own item: that item",
      );
    },

  "an upgrade's cost names the game's items or the campaign's tiers: another lower-case name is refused at the start": (
    _game: FakeGame,
    assert,
  ) => {
    const knife = readItem("data/items/knife/item.json", KNIFE);
    const blade = readItem("data/items/test-blade/item.json", COSTS_KNIFE);
    checkCatalog([
      { file: "data/items/knife/item.json", item: knife },
      { file: "data/items/test-blade/item.json", item: blade },
    ]);
    assert.equal(
      broken(() => checkCatalog([{ file: "data/items/test-blade/item.json", item: blade }])),
      "data/items/test-blade/item.json at tiers[1].upgrade.cost.items: \"giants-knife\" is no tier of the campaign's items (the game's items are named as the game names them: Item_DekuNut)",
    );
  },

  "two tiers whose ids are one name in the game (x-1 and x1) are refused": (_game: FakeGame, assert) => {
    const a = readItem("data/items/a/item.json", { ...BLADE, id: "a", tiers: [{ id: "edge-1", name: "A" }] });
    const b = readItem("data/items/b/item.json", { ...BLADE, id: "b", tiers: [{ id: "edge1", name: "B" }] });
    assert.match(
      broken(() =>
        checkCatalog([
          { file: "data/items/a/item.json", item: a },
          { file: "data/items/b/item.json", item: b },
        ]),
      ),
      /b\/item\.json at tiers\[0\]\.id: "edge1" is Edge1 in the game, as data\/items\/a\/item\.json's "edge-1" is/,
    );
  },

  "every file an item names is checked: its show's sound, a shot's mesh and its ice rig too": (
    _game: FakeGame,
    assert,
  ) => {
    const it = readItem("data/items/sling/item.json", {
      format: "flame.item/1",
      id: "sling",
      kind: "tool",
      from: "Item_AlarmCucco",
      slot: "own",
      use: "own",
      shown: "shine.wav",
      tiers: [
        {
          id: "sling-1",
          name: "Sling",
          mesh: "sling.glb",
          shot: { actor: "Shootable_DekuSeed", mesh: "pellet.glb", freeze: 2, ice: { rig: "ice/rig.json" } },
        },
      ],
    });
    assert.deepEqual(catalog.namedFiles(it).sort(), [
      "data/items/sling/ice/rig.json",
      "data/items/sling/pellet.glb",
      "data/items/sling/shine.wav",
      "data/items/sling/sling.glb",
    ]);
  },

  "what is no object where a map is written is said with the file and the place": (_game: FakeGame, assert) => {
    const tier = (over: object) => ({ ...BLADE, tiers: [BLADE.tiers[0], { ...BLADE.tiers[1], ...over }] });
    assert.equal(
      broken(() => readItem("a.json", tier({ upgrade: { cost: { items: null } } }))),
      "a.json at tiers[1].upgrade.cost.items: wants an object",
    );
    assert.equal(
      broken(() => readItem("b.json", tier({ animations: null }))),
      "b.json at tiers[1].animations: wants an object",
    );
    assert.equal(
      broken(() => readItem("c.json", tier({ model: { gltf: "m.glb", from: "Item_ZeldaLetter", skin: null } }))),
      "c.json at tiers[1].model.skin: wants an object",
    );
  },

  "a scene's staging of a look: eased to what is asked and given back; what is no number is not kept": (
    _game: FakeGame,
    assert,
  ) => {
    stage("staged-blade", { hidden: true, effects: 2, over: 1 });
    stageFrame(0.5);
    assert.deepEqual(
      staged("staged-blade"),
      { hidden: true, effects: 1.5, target: 2, rate: 1 },
      "halfway there after half its time",
    );
    stage("staged-blade", { effects: Number.NaN, over: Number.NaN } as { effects: number; over: number });
    stage("staged-blade", { hidden: "no" } as unknown as { hidden: boolean });
    stageFrame(0.5);
    assert.equal(
      staged("staged-blade").effects,
      2,
      "a scale that is no number asked: the one before it kept, and reached",
    );
    assert.equal(staged("staged-blade").hidden, true);
    stage("staged-blade", { hidden: false, effects: 1 });
    stageFrame(0.016);
    assert.deepEqual(
      staged("staged-blade"),
      { hidden: false, effects: 1 },
      "given back: as it is when no scene stages it",
    );
  },

  "a tier that is the game's own item has no model of the campaign's: said, not left out without a word": (
    _game: FakeGame,
    assert,
  ) => {
    assert.match(
      broken(() =>
        readItem("k.json", {
          ...KNIFE,
          tiers: [{ ...KNIFE.tiers[0], model: { gltf: "k.glb", from: "Item_ZeldaLetter" } }],
        }),
      ),
      /^k\.json at tiers\[0\]\.model: a tier that is the game's Item_Sword_Giant is drawn as the game draws it/,
    );
  },
};

export default {
  ...rules,
  ...inCampaign({
    "an upgrade that costs a tier which is the game's own item counts the game's item": async (
      game: FakeGame,
      assert,
    ) => {
      await inField(game);
      const knife = readItem("data/items/knife/item.json", KNIFE);
      const blade = readItem("data/items/test-blade/item.json", SWORDS_COST_KNIFE);
      const all = [knife, blade];
      game.setHeld("Item_Sword_Kokiri", 1);
      await game.frames(2);
      assert.equal(blocked(blade, 1, all), "needs 1 giants-knife (has 0)");
      game.setHeld("Item_Sword_Giant", 1);
      await game.frames(2);
      assert.equal(blocked(blade, 1, all), null, "the knife held: the game's own item, by the tier's id");
    },

    "the sword button held out of play (the pause menu) gathers no flames, and none burst when it is let go": async (
      game: FakeGame,
      assert,
    ) => {
      await inField(game);
      game.setHeld(game.content!.names.EmberBlade1, 1);
      await game.frames(2);
      game.setState({ mode: "paused" });
      game.input.setPad({ connected: true, buttons: { y: true } });
      await game.frames(Math.ceil(CHARGE * 60) + 5);
      assert.equal(game.gfx.world.shapes.length, 0, "nothing gathers round Link while the game is paused");
      game.input.setPad({ buttons: { y: false } });
      await game.frames(5);
      assert.equal(game.gfx.world.shapes.length, 0, "no burst");
      // (a charge begun in play and play left with the button down: the gathered flames go out)
      game.setState({ mode: "play" });
      await game.frames(2);
      game.input.setPad({ buttons: { y: true } });
      await game.frames(30);
      assert.ok(game.gfx.world.shapes.length > 0, "gathering in play");
      game.setState({ mode: "movie" });
      await game.frames(3);
      assert.equal(game.gfx.world.shapes.length, 0, "play left: gone");
    },

    "in a crowded place the blade is still drawn on Link: the actors nearest him are looked at, not the first to appear":
      async (game: FakeGame, assert) => {
        await inField(game);
        // (more of the place's own actors within reach than the looks take, there before the sword)
        for (let k = 0; k < NEAR_MOST + 6; k++)
          game.setActor(`pot${k}`, {
            file: "Obj_Pot_A_01",
            type: "Pot",
            position: { x: 3 * Math.cos(k), y: 0, z: 3 * Math.sin(k) },
          });
        await game.frames(2);
        game.setActor("sword", {
          file: game.content!.names.EmberBlade1,
          position: { x: 0.3, y: 0.8, z: 0.1 },
          rotation: { yaw: 30, pitch: 10, roll: 0 },
        });
        await game.frames(300);
        assert.equal(models(game).filter((m) => m.follow !== null).length, 1, "the blade drawn over the sword");
      },

    "the game's slingshot hidden under the Frost Slingshot's look is shown again once Link no longer has it": async (
      game: FakeGame,
      assert,
    ) => {
      await inField(game);
      game.setActor("sling", {
        file: "Weapon_Range_SlingShot",
        visible: true,
        position: { x: 0.2, y: 0.8, z: 0.1 },
        rotation: { yaw: 0, pitch: 0, roll: 0 },
      });
      game.setHeld(game.content!.names.FrostSlingshot2, 1);
      await game.frames(300);
      const sling = () => game.actors({ file: "Weapon_Range_SlingShot" })[0];
      assert.equal(models(game).length, 1, "the Frost Slingshot's mesh over the game's slingshot");
      assert.equal(sling().visible, false, "the game's own hidden under it");
      game.setHeld(game.content!.names.FrostSlingshot2, 0);
      await game.frames(5);
      assert.equal(models(game).length, 0, "the mesh gone with the tier");
      assert.equal(sling().visible, true, "the game's slingshot shown again");
    },

    "with no Link (the title screen) no look is kept": async (game: FakeGame, assert) => {
      await inField(game);
      game.setActor("sword", {
        file: game.content!.names.EmberBlade1,
        position: { x: 0.3, y: 0.8, z: 0.1 },
        rotation: { yaw: 30, pitch: 10, roll: 0 },
      });
      await game.frames(300);
      assert.equal(models(game).length, 1);
      game.setPlayer(null);
      await game.frames(3);
      assert.equal(models(game).length, 0, "let go, not kept until he is back");
    },

    "the blade's fire sits by the mount its look is drawn by: fitted, both move": async (game: FakeGame, assert) => {
      // (another mod fits the look through the items' export, at the test's sign: test/fitter)
      game.addMod("test/fitter");
      await inField(game);
      const file = game.content!.names.EmberBlade3;
      game.setHeld(file, 1);
      game.setActor("sword", { file, position: { x: 0.3, y: 0.8, z: 0.1 }, rotation: { yaw: 0, pitch: 0, roll: 0 } });
      await game.frames(300);
      const on = () => models(game).filter((m) => m.follow !== null);
      assert.equal(on().length, 1 + AURA_TONGUES);
      // (the tip's tongue: the farthest up the blade, 0.5 m along the sword's +z with the blade's mount, pitch -90)
      const tip = () => Math.max(...on().map((m) => m.a.z));
      assert.ok(Math.abs(tip() - 0.5) < 1e-6, `the tip's tongue 0.5 m up the blade: ${tip()}`);
      game.setPlayer({ rupees: 777 });
      await game.frames(10);
      assert.ok(
        on().some((m) => Math.abs(m.a.z + 0.3) < 1e-6 && m.a.x === 0),
        "the look moved 0.3 m down the sword",
      );
      assert.ok(Math.abs(tip() - 0.2) < 1e-6, `and its fire with it: ${tip()}`);
    },
  }),
} satisfies Tests;
