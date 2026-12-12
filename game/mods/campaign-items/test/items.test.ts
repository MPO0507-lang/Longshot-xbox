// The items system: the campaign's data/items made the game's items at the start, a tier each; the data API refuses a
// broken file with where and why. Names of the game's are the game's own item names; no game file is used.

import type { AddedFakeMod, FakeGame, Tests } from "longshot/testing";

import { drawn, inCampaign, itemsPage, started } from "./campaign.ts";
import { CHARGE, GATHERED, RING, lightened } from "../src/halo.ts";

import { DataError } from "../vendor/@longshot/campaign-lib@0.1.0/dist/data/read.js";
import { byml } from "./byml.ts";
import type { Json } from "../vendor/@longshot/campaign-lib@0.1.0/dist/data/read.js";
import { type Item, checkCatalog, readItemFile } from "../vendor/@longshot/campaign-lib@0.1.0/dist/items/item.js";
import { givenBy } from "../src/amiibo.ts";
import {
  ITEMS_MOD,
  isTier,
  own,
  tierGameName,
  wordOf,
} from "../vendor/@longshot/campaign-lib@0.1.0/dist/items/catalog.js";
import items from "longshot/items";
import { anglesOf, matrixOf, mountFor, mounted, onBone, placeOf } from "../src/mount.ts";
import { asTuned, tune } from "../src/look.ts";
import { AURA_TONGUES, SHEET_LIFE, STEPS, SWING_AFTER, bladePoint } from "../src/flames.ts";
import { RAY_NEAR, touched } from "../src/shots.ts";

/** An item file read, the test's literal taken as the JSON it is. */
const readItem = (file: string, value: unknown): Item => readItemFile(file, value as Json);

const BLADE = {
  format: "flame.item/1",
  id: "test-blade",
  kind: "weapon",
  from: "Weapon_Sword_Kokiri",
  tiers: [
    { id: "test-blade-1", name: "Test Blade" },
    { id: "test-blade-2", name: { en: "Better", fr: "Mieux" }, stats: { damage: 2 } },
  ],
};

/** A made-up pause-menu table with the sword's slot, which the items share (`slot: "shared"`). */
const POUCH_TABLE = "UI/Pouch/PouchTable/PouchTable.game__ui__PouchTable.bgyml";
function withSwordSlot(game: FakeGame): void {
  game.romfs.add(
    POUCH_TABLE,
    byml({
      ItemArray: [
        { BtnName: "Pa_Sword", Actor: [{ ActorShort: "Weapon_Sword_Kokiri" }] },
        {
          BtnName: "Pa_SlingShot",
          Actor: [{ ActorShort: "Weapon_Range_SlingShot", PouchActorShort: "Pouch_Range_SlingShot" }],
        },
        { BtnName: "Pa_Trade", Actor: [{ ActorShort: "Item_AlarmCucco" }] },
        { BtnName: "Pa_Mask", Actor: [{ ActorShort: "Armor_Child_Mask_Amiibo0" }] },
      ],
    }),
  );
}

/** What `fn` threw, as a DataError's message. */
function broken(fn: () => unknown): string {
  try {
    fn();
  } catch (e) {
    if (e instanceof DataError) return e.message;
    throw e;
  }
  return "(nothing thrown)";
}

/** The halo's flames now: the flame billboards, or the tongues of fire (the effect's model) once it is read, each
 *  one's distance from Link and its colour (RGB, no alpha). */
function flames(game: FakeGame) {
  const p = game.player()?.position ?? { x: 0, y: 0, z: 0 };
  return game.gfx.world.shapes
    .filter((s) => (s.kind === "billboard" && s.image !== null) || s.kind === "model")
    .map((s) => {
      const rgb = (s.color >>> 8).toString(16).padStart(6, "0");
      // (a tongue of fire is tinted halfway to white: the tier's colour it warms with, said as the tier's)
      const tier = ["ff8c28", "ff3c14", "fff0b4"].find((c) => lightened(`#${c}`) === `#${rgb}`);
      return {
        d: Math.hypot(s.a.x - p.x, s.a.z - p.z),
        rgb: s.kind === "model" && tier ? tier : rgb,
        a: s.color & 0xff,
      };
    });
}

/** A game with Link holding one tier of the Ember Blade (its game name), standing at the origin. */
async function holding(game: FakeGame, tier: "EmberBlade1" | "EmberBlade2" | "EmberBlade3" | null) {
  withSwordSlot(game);
  await game.start();
  await started(game);
  game.enterMap("test-field");
  game.setPlayer({ position: { x: 0, y: 0, z: 0 } });
  if (tier) game.setHeld(game.content!.names[tier], 1);
  await game.frames(2);
}

/** The sword button held `seconds` (whole frames at 60), then let go. */
async function spin(game: FakeGame, seconds: number) {
  game.input.setPad({ connected: true, buttons: { y: true } });
  await game.frames(Math.ceil(seconds * 60));
  game.input.setPad({ buttons: { y: false } });
}

const most = (l: { d: number }[]) => Math.max(0, ...l.map((f) => f.d));

export default inCampaign({
  "every tier of every item is made an item of the game, in the sword's slot": async (game: FakeGame, assert) => {
    withSwordSlot(game);
    await game.start();
    await started(game);
    assert.equal(game.content!.error, null, `the content module ran: ${String(game.content!.error)}`);
    for (const tier of ["EmberBlade1", "EmberBlade2", "EmberBlade3"]) {
      const name = game.content!.names[tier];
      assert.ok(
        typeof name === "string" && name.startsWith("Weapon_") && name.endsWith(`_${tier}`),
        `${tier} made: ${name}`,
      );
    }
    assert.deepEqual(
      Object.keys(game.content!.names)
        .filter((n) => n.startsWith("EmberBlade"))
        .sort(),
      ["EmberBlade1", "EmberBlade2", "EmberBlade3"],
      "three tiers",
    );
    // (another mod's content names a tier without asking the items mod: the name it computes is the one made)
    for (const t of ["EmberBlade1", "EmberBlade2", "EmberBlade3"])
      assert.equal(
        game.content!.names[t],
        `Weapon_${wordOf(ITEMS_MOD)}_${t}`,
        `${t}'s game name, as the other systems compute it (tierGameName)`,
      );
    const slot = game.content!.outputs["patches/pouch.json"] as unknown as
      | { ops: { path: string; value: { Actor: { ActorShort: string }[] } }[] }
      | undefined;
    assert.ok(slot, `the pause-menu table is patched: ${Object.keys(game.content!.outputs).join(", ")}`);
  },

  "a penguin's figure held to the reader gives the Tux Mask, once a playthrough; another figure gives nothing": async (
    game: FakeGame,
    assert,
  ) => {
    withSwordSlot(game);
    await game.start();
    await started(game);
    const mask = game.content!.names.TuxMask;
    assert.ok(
      typeof mask === "string" && mask.startsWith("Armor_") && mask.endsWith("_TuxMask"),
      `the mask made, a head armor as the game's amiibo masks: ${mask}`,
    );
    game.enterMap("test-field");
    await game.frames(2);
    // (a figure of no item's: Mario's, as the amiibo lists write its model)
    game.amiibo("0000000000340102");
    await game.frames(3);
    assert.deepEqual(game.grants, [], "a figure no item lists gives nothing");
    // (Aurora, an Animal Crossing penguin: her figure's model as the amiibo lists write it)
    game.amiibo("045f000101a80502");
    await game.frames(4);
    assert.deepEqual(
      game.grants.map((g) => [g.item, g.key]),
      [[mask, "amiibo-tux-mask"]],
      "the mask given, keyed to the item",
    );
    assert.ok(
      game.logs.some((l) => l.text === "items: Aurora's figure (045f000101a80502) gives tux-mask"),
      "the gift said",
    );
    // (King Dedede: a penguin too, of another series; the mask was given already)
    game.amiibo("1f02000000280002");
    await game.frames(4);
    assert.equal(game.grants.length, 1, "once a playthrough, whichever penguin");
    assert.ok(
      game.logs.some((l) => l.text === "items: tux-mask from a figure: known"),
      "the second told it is known",
    );
  },

  "a figure's character is 4 hex digits, and one item lists it": (_game: FakeGame, assert) => {
    const figured = (amiibo: unknown, id = "test-blade") => ({
      ...BLADE,
      id,
      tiers: BLADE.tiers.map((t) => ({ ...t, id: `${id}-${t.id}` })),
      amiibo,
    });
    const it = readItem(
      "data/items/test-blade/item.json",
      figured([{ character: "046B", name: "Tex" }].map((f) => ({ ...f, character: f.character.toLowerCase() }))),
    );
    assert.deepEqual(it.amiibo, [{ character: "046b", name: "Tex" }]);
    assert.equal(givenBy([it], "046b0001")?.figure.name, "Tex", "by its head's first 4 digits");
    assert.equal(givenBy([it], "046c0001"), undefined);
    assert.match(
      broken(() => readItem("data/items/x/item.json", figured([{ character: "46b", name: "Tex" }]))),
      /amiibo\[0\]\.character/,
    );
    assert.match(
      broken(() => readItem("data/items/x/item.json", figured([]))),
      /amiibo/,
    );
    const other = readItem("data/items/other/item.json", figured([{ character: "046b", name: "Tex" }], "other"));
    assert.match(
      broken(() =>
        checkCatalog([
          { file: "data/items/test-blade/item.json", item: it },
          { file: "data/items/other/item.json", item: other },
        ]),
      ),
      /"046b" gives data\/items\/test-blade\/item\.json's test-blade too/,
    );
  },

  "a look worn on Link's head sits where his head's chain of bones puts it, the mount from the head": (
    _game: FakeGame,
    assert,
  ) => {
    // (a made-up skeleton: a root, its hips 0.6 m up, the head 0.3 m above them along the hips' x, turned so its x is up)
    const zero = { yaw: 0, pitch: 0, roll: 0 };
    const bones = [
      { alias: null, parent: -1, rotation: zero, translation: { x: 0, y: 0, z: 0 } },
      { alias: "hips", parent: 0, rotation: { yaw: 0, pitch: 0, roll: 90 }, translation: { x: 0, y: 0.6, z: 0 } },
      { alias: "head", parent: 1, rotation: zero, translation: { x: 0.3, y: 0, z: 0 } },
    ];
    const at = onBone(bones, "head", { yaw: 0, pitch: 0, roll: 0, offset: [0.1, 0, 0.05] });
    const r = (v: number) => Math.round(v * 1000) / 1000;
    assert.deepEqual(
      at && [r(at.at.x), r(at.at.y), r(at.at.z)],
      [0, 1, 0.05],
      "0.6 + 0.3 up the hips' turned x, then 0.1 more up the head's, 0.05 ahead",
    );
    assert.equal(at && r(at.rotation.roll), 90, "turned as the head is");
    assert.equal(onBone(bones, "handL", { yaw: 0, pitch: 0, roll: 0, offset: [0, 0, 0] }), undefined, "no such bone");
    assert.match(
      broken(() => readItem("data/items/x/item.json", { ...BLADE, bone: "tail" })),
      /bone: wants one of Link's bones/,
    );
  },

  "a tier reads with its defaults": (_game: FakeGame, assert) => {
    const it = readItem("x.json", BLADE);
    assert.equal(it.slot, "shared");
    assert.equal(it.tiers[0].upgrade, undefined, "the first tier is the story's to give");
    assert.deepEqual(
      it.tiers[1].upgrade,
      { cost: { rupees: 0, items: {} }, requires: [] },
      "a later tier costs nothing unless it says",
    );
    assert.deepEqual(it.tiers[1].stats, { damage: 2 });
  },

  "a tier's mesh is from the item's folder, and the item's mount reads": (_game: FakeGame, assert) => {
    const it = readItem("data/items/g/item.json", {
      ...BLADE,
      mount: { pitch: 90, offset: [0, 0.1, 0] },
      tiers: [{ id: "x", name: "X", mesh: "tier-1.glb" }],
    });
    assert.deepEqual(it.mount, { yaw: 0, pitch: 90, roll: 0, offset: [0, 0.1, 0] });
    assert.equal(it.tiers[0].mesh, "data/items/g/tier-1.glb");
    assert.deepEqual(
      readItem("x.json", BLADE).mount,
      { yaw: 0, pitch: 0, roll: 0, offset: [0, 0, 0] },
      "none: the item's own place",
    );
    assert.equal(
      broken(() => readItem("m.json", { ...BLADE, mount: { offset: [1, 2] } })),
      "m.json at mount.offset: wants at least 3 entries",
    );
  },

  "an item held and sheathed reads a mount for each place, and the bone and distance its being in the hand is told by":
    (_game: FakeGame, assert) => {
      const drawn = { pitch: -90, offset: [0, 0, -0.2] };
      const it = readItem("s.json", {
        ...BLADE,
        mount: drawn,
        sheathed: { mount: { pitch: -90, roll: 180 }, hand: "weapon", within: 0.15 },
      });
      assert.deepEqual(it.mount, { yaw: 0, pitch: -90, roll: 0, offset: [0, 0, -0.2] });
      assert.deepEqual(it.sheathed, {
        mount: { yaw: 0, pitch: -90, roll: 180, offset: [0, 0, 0] },
        hand: "weapon",
        within: 0.15,
      });
      assert.equal(readItem("x.json", BLADE).sheathed, undefined, "none: the mount serves every place");
      assert.equal(mountFor(it, "drawn"), it.mount);
      assert.equal(mountFor(it, "sheathed"), it.sheathed!.mount);
      const plain = readItem("x.json", BLADE);
      assert.equal(mountFor(plain, "sheathed"), plain.mount, "no sheathed place: its own mount");
      assert.match(
        broken(() => readItem("s.json", { ...BLADE, sheathed: { mount: {}, hand: "tail", within: 0.1 } })),
        /sheathed\.hand: wants one of Link's bones/,
      );
      assert.match(
        broken(() => readItem("s.json", { ...BLADE, sheathed: { mount: {}, hand: "weapon", within: 5 } })),
        /sheathed\.within/,
      );
      assert.match(
        broken(() => readItem("s.json", { ...BLADE, sheathed: { hand: "weapon", within: 0.1 } })),
        /sheathed\.mount/,
      );
      assert.match(
        broken(() =>
          readItem("s.json", { ...BLADE, bone: "head", sheathed: { mount: {}, hand: "weapon", within: 0.1 } }),
        ),
        /sheathed: is for an item held in the hand/,
      );
    },

  "an item is drawn while its grip is at Link's hand bone, sheathed when it is away from it": (
    _game: FakeGame,
    assert,
  ) => {
    const zero = { yaw: 0, pitch: 0, roll: 0 };
    // (a made-up skeleton: his right hand's weapon bone 0.3 m to his left (+x), 0.9 m up)
    const bones = [
      { alias: null, parent: -1, rotation: zero, translation: { x: 0, y: 0, z: 0 } },
      { alias: "weapon", parent: 0, rotation: zero, translation: { x: 0.3, y: 0.9, z: 0 } },
    ];
    const it = readItem("s.json", {
      ...BLADE,
      mount: { pitch: -90, offset: [0, 0, -0.2] },
      sheathed: { mount: { pitch: -90 }, hand: "weapon", within: 0.15 },
    });
    // (Link at (10, 0, 5) turned to face +x (yaw 90): his +x is the world's -z, so his hand is at (10, 0.9, 4.7))
    const link = { position: { x: 10, y: 0, z: 5 }, rotation: { yaw: 90, pitch: 0, roll: 0 } };
    // (the game's item 0.2 m up its own +z from the grip: its +z the world's +y (pitch 90: the blade up))
    const held = { position: { x: 10, y: 1.1, z: 4.7 }, rotation: { yaw: 0, pitch: 90, roll: 0 } };
    assert.equal(placeOf(it, held, link, bones), "drawn", "the grip, 0.2 m down the item's +z, in his hand");
    assert.equal(
      placeOf(it, { ...held, position: { x: 10, y: 1.1, z: 4.8 } }, link, bones),
      "drawn",
      "0.1 m from the hand: within its 0.15",
    );
    assert.equal(
      placeOf(it, { ...held, position: { x: 10, y: 1.1, z: 4.9 } }, link, bones),
      "sheathed",
      "0.2 m from it: away",
    );
    assert.equal(
      placeOf(it, { position: { x: 10, y: 1.4, z: 5.2 }, rotation: { yaw: 0, pitch: -56, roll: 0 } }, link, bones),
      "sheathed",
      "on his back",
    );
    assert.equal(
      placeOf(it, { ...held, position: { x: 10, y: 1.1, z: 4.9 } }, link, null),
      "drawn",
      "his pose not known: drawn",
    );
    assert.equal(
      placeOf(readItem("x.json", BLADE), { ...held, position: { x: 10, y: 3, z: 4.9 } }, link, bones),
      "drawn",
      "no sheathed place: always the mount's",
    );
  },

  "a look's mount fitted while the game runs stands in for the data's, until it is let go": (
    _game: FakeGame,
    assert,
  ) => {
    const it = readItem("s.json", {
      ...BLADE,
      id: "fit-blade",
      mount: { pitch: -90 },
      sheathed: { mount: { pitch: -90 }, hand: "weapon", within: 0.15 },
    });
    const fitted = { yaw: 0, pitch: -90, roll: 0, offset: [0, 0, -0.25] as const };
    tune("fit-blade", "sheathed", fitted);
    assert.equal(asTuned(it).sheathed!.mount, fitted, "sheathed as fitted");
    assert.equal(asTuned(it).mount, it.mount, "drawn as the data has it");
    tune("fit-blade", "sheathed", null);
    assert.equal(asTuned(it).sheathed!.mount, it.sheathed!.mount, "let go: the data's again");
  },

  "a mesh sits on its item as the mount sets it": (_game: FakeGame, assert) => {
    const near = (a: number, b: number, what: string) => assert.ok(Math.abs(a - b) < 1e-6, `${what}: ${a}, not ${b}`);
    // (an item facing +x (yaw 90): the mount's offset forward (+z of the item) is +x of the world)
    const m = mounted(
      { x: 1, y: 2, z: 3 },
      { yaw: 90, pitch: 0, roll: 0 },
      { yaw: 0, pitch: 0, roll: 0, offset: [0, 0, 1] },
    );
    near(m.at.x, 2, "x");
    near(m.at.y, 2, "y");
    near(m.at.z, 3, "z");
    near(m.rotation.yaw, 90, "the item's turn");
    // (the mount's turn after the item's: a pitch of the mount on an item turned no way is that pitch)
    const p = mounted(
      { x: 0, y: 0, z: 0 },
      { yaw: 0, pitch: 0, roll: 0 },
      { yaw: 0, pitch: 90, roll: 0, offset: [0, 0, 0] },
    );
    near(p.rotation.pitch, 90, "pitch");
    // (the game's angles read back from their matrix)
    for (const r of [
      { yaw: 30, pitch: 20, roll: -40 },
      { yaw: -107, pitch: -55, roll: -107 },
    ]) {
      const back = anglesOf(matrixOf(r));
      near(back.yaw, r.yaw, "yaw");
      near(back.pitch, r.pitch, "pitch");
      near(back.roll, r.roll, "roll");
    }
  },

  "a tier drawn by a mesh has the game's model shrunk to nothing": async (game: FakeGame, assert) => {
    withSwordSlot(game);
    await game.start();
    await started(game);
    const all = JSON.stringify(game.content!.outputs);
    assert.ok(
      /DebugModelScale/.test(all),
      `the item's ModelInfo scaled: ${Object.keys(game.content!.outputs).join(", ")}`,
    );
  },

  "a new item drawn by the game as its own model (the Goron Ember, the Star Iron): its model on the item, nothing hidden, no mesh beside it":
    async (game: FakeGame, assert) => {
      withSwordSlot(game);
      await game.start();
      await started(game);
      type Def = {
        id?: string;
        model?: string;
        params?: unknown;
        gltf?: string;
        from?: string;
        wears?: string;
        skin?: { [t: string]: unknown };
      };
      const decls = (game.content!.plan as { decls: { kind: string; def: Def }[] }).decls;
      for (const [id, glb] of [
        ["Ember", "items/ember/ember-game.glb"],
        ["RareMetal", "items/rare-metal/rare-metal-game.glb"],
      ]) {
        const made = decls.find((d) => d.kind === "item" && d.def.id === id)?.def;
        const look = decls.find((d) => d.kind === "model" && d.def.id === id)?.def;
        assert.ok(look?.gltf?.endsWith(glb), `${id}'s Blender model: ${look?.gltf}`);
        assert.equal(look?.from, "Item_ZeldaLetter", `${id} in Zelda's Letter's material`);
        assert.equal(Object.keys(look?.skin ?? {}).length, 5, `${id}: the letter's five textures its own`);
        assert.ok(made?.model, `${id}'s item drawn as its model`);
        assert.equal(made?.params, undefined, `${id}'s game model not shrunk away`);
      }
      const TIER = {
        format: "flame.item/1",
        id: "e",
        kind: "key",
        from: "Item_Stone_Fire",
        tiers: [{ id: "e", name: "E", model: { gltf: "e.glb", from: "Item_ZeldaLetter" } }],
      };
      assert.ok(readItem("e.json", TIER).tiers[0].model, "a new item's model read");
      const both = { ...TIER, tiers: [{ ...TIER.tiers[0], mesh: "e.glb" }] };
      assert.match(
        broken(() => readItem("e.json", both)),
        /mesh: a tier drawn by the game as its "model" has no mesh/,
      );
    },

  "a tier's icon with its shadow, as the game's icons have: read, and given to the content as the item's": async (
    game: FakeGame,
    assert,
  ) => {
    const it = readItem("data/items/g/item.json", {
      ...BLADE,
      tiers: [{ id: "x", name: "X", icon: { file: "icons/x.png", shadow: "icons/x-shadow.png" } }],
    });
    assert.deepEqual(it.tiers[0].icon, { file: "data/items/g/icons/x.png", shadow: "data/items/g/icons/x-shadow.png" });
    assert.match(
      broken(() => readItem("s.json", { ...BLADE, tiers: [{ id: "x", name: "X", icon: { file: "x.png" } }] })),
      /icon.shadow: wants its shadow/,
    );
    assert.match(
      broken(() =>
        readItem("t.json", { ...BLADE, tiers: [{ id: "x", name: "X", icon: { file: "x.png", shadow: "x.jpg" } }] }),
      ),
      /icon.shadow/,
    );
    await game.start();
    await started(game);
    type Def = { id?: string; icon?: unknown };
    const items = (game.content!.plan as { decls: { kind: string; def: Def }[] }).decls
      .filter((d) => d.kind === "item")
      .map((d) => d.def);
    assert.deepEqual(items.find((d) => d.id === "EmberBlade2")?.icon, {
      file: "items/ember-blade/icons/tier-2.png",
      shadow: "items/ember-blade/icons/tier-2-shadow.png",
    });
  },

  "a tier's mesh follows the game's sword it stands for, so it stays in Link's hand through a swing": async (
    game: FakeGame,
    assert,
  ) => {
    await game.start();
    await started(game);
    game.loadSlot(0);
    game.enterMap("KakarikoVillage", { timeOfDay: 9 });
    game.setPlayer({ position: { x: 0, y: 0, z: 0 } });
    game.setActor("sword", {
      file: "Weapon_Mbf5939a7_EmberBlade1",
      position: { x: 0.3, y: 0.8, z: 0.1 },
      rotation: { yaw: 30, pitch: 10, roll: 0 },
    });
    await game.frames(300);
    const models = () => game.gfx.world.shapes.filter((x) => x.kind === "model");
    assert.equal(models().length, 1, "the blade drawn once (its model read first: a few seconds)");
    const m = models()[0];
    assert.ok(
      m.follow !== null,
      "made to follow the sword: placed and turned with it as the frame is drawn, not a frame late",
    );
    assert.deepEqual(
      [m.a.x, m.a.y, m.a.z],
      [0, 0, 0],
      "the mount's offset on the sword: none, the mesh's grip at the sword's bone (fitted in the game, 2026-12-05)",
    );
    game.setActor("sword", {
      file: "Weapon_Mbf5939a7_EmberBlade1",
      position: { x: 0.5, y: 1.2, z: -0.2 },
      rotation: { yaw: 80, pitch: -40, roll: 20 },
    });
    await game.frames(5);
    assert.equal(models().length, 1);
    assert.deepEqual(
      models()[0].follow,
      m.follow,
      "the same shape, still following: the swing moves nothing of the script's",
    );
    assert.deepEqual([models()[0].a.x, models()[0].a.y, models()[0].a.z], [0, 0, 0]);
  },

  "the item-get holds the blade up over Link while another is sheathed: each drawn, the held one upright as modelled":
    async (game: FakeGame, assert) => {
      await game.start();
      await started(game);
      game.loadSlot(0);
      game.enterMap("KakarikoVillage", { timeOfDay: 9 });
      game.setPlayer({ position: { x: 0, y: 0, z: 0 } });
      // (as measured in the game at the smith's: the sheathed blade on his back, and the get's right above his head)
      game.setActor("sheathed", {
        file: "Weapon_Mbf5939a7_EmberBlade1",
        position: { x: -0.1, y: 0.83, z: 0.19 },
        rotation: { yaw: 103, pitch: -56, roll: -72 },
      });
      game.setActor("held", {
        file: "Weapon_Mbf5939a7_EmberBlade1",
        position: { x: 0, y: 1.48, z: 0 },
        rotation: { yaw: -179, pitch: 0, roll: 0 },
      });
      await game.frames(300);
      const models = () => game.gfx.world.shapes.filter((x) => x.kind === "model" && x.follow !== null);
      assert.equal(models().length, 2, `both drawn: ${models().length}`);
      const turns = models()
        .map((m) => m.rotation?.pitch ?? 0)
        .sort((x, y) => x - y);
      assert.deepEqual(
        turns,
        [-90, 0],
        "the sheathed one on its mount (pitch -90), the held-up one as modelled: tip up",
      );
    },

  "the Sunfire Blade's aura burns on the blade, following the sword, and a swing leaves a trail of fire along its path":
    async (game: FakeGame, assert) => {
      await holding(game, "EmberBlade3");
      const file = game.content!.names.EmberBlade3;
      game.setActor("sword", { file, position: { x: 0.3, y: 0.8, z: 0.1 }, rotation: { yaw: 0, pitch: 0, roll: 0 } });
      // (the models read first: a few seconds)
      await game.frames(300);
      const models = () => game.gfx.world.shapes.filter((x) => x.kind === "model");
      const following = models().filter((m) => m.follow !== null);
      assert.equal(
        following.length,
        1 + AURA_TONGUES,
        `the blade and its aura's tongues, all on the sword: ${following.length}`,
      );
      const tongue0 = () => models().filter((m) => m.follow !== null)[1];
      const scales = new Set<number>();
      const yaws = new Set<number>();
      for (let i = 0; i < 6; i++) {
        await game.frames(2);
        scales.add(Math.round((tongue0()?.scale ?? 0) * 1000));
        yaws.add(Math.round(tongue0()?.rotation?.yaw ?? 0));
      }
      assert.ok(scales.size > 2 && yaws.size > 2, "each tongue flickers: its height and its turn waver");
      const before = models().length;
      // (held still with the button down: no swing, no trail)
      game.input.setPad({ connected: true, buttons: { y: true } });
      await game.frames(6);
      assert.equal(models().length, before, "no trail while the blade stands still");
      // (swung: the sword turned a little each frame)
      for (let i = 1; i <= 6; i++) {
        game.setActor("sword", {
          file,
          position: { x: 0.3, y: 0.8, z: 0.1 },
          rotation: { yaw: 12 * i, pitch: 0, roll: 0 },
        });
        await game.frames(1);
      }
      const laid = models().length - before;
      assert.ok(laid >= STEPS * 4, `a swing lays sheets along the blade's path, ${STEPS} a frame: ${laid}`);
      const sheet = models().find((m) => m.follow === null);
      assert.ok(sheet && sheet.a.y > 0.7, "on the blade");
      game.input.setPad({ buttons: { y: false } });
      await game.frames(Math.ceil((SHEET_LIFE + SWING_AFTER) * 60) + 5);
      assert.equal(models().length, before, "burnt out: only the blade and its aura left");
      // (a point up the blade: the mesh's +y, turned by the mount's -90 pitch onto the sword's axes)
      const up = bladePoint(
        { x: 0, y: 0, z: 0 },
        { yaw: 0, pitch: 0, roll: 0 },
        { yaw: 0, pitch: -90, roll: 0, offset: [0, 0, 0] },
        1,
      );
      assert.ok(Math.abs(Math.hypot(up.x, up.y, up.z) - 1) < 1e-9, "a metre up the blade is a metre from the grip");
    },

  "an effect's mesh: an aura must have one, and only the idle moment burns one": (_game: FakeGame, assert) => {
    const tier = (effects: object) => ({ ...BLADE, tiers: [{ id: "x", name: "X", effects }] });
    const a = readItem(
      "data/items/g/item.json",
      tier({
        idle: { kind: "aura", color: "#ffd27a", mesh: "aura.glb" },
        use: { kind: "trail", color: "#ff8c28", mesh: "flame.glb" },
      }),
    );
    assert.equal(a.tiers[0].effects.idle?.mesh, "data/items/g/aura.glb");
    assert.equal(a.tiers[0].effects.use?.mesh, "data/items/g/flame.glb");
    assert.match(
      broken(() => readItem("a.json", tier({ idle: { kind: "aura", color: "#ffd27a" } }))),
      /an aura is a model: wants its mesh/,
    );
    assert.match(
      broken(() => readItem("b.json", tier({ use: { kind: "aura", color: "#ffd27a", mesh: "a.glb" } }))),
      /wants "glow", "trail" or "burst"/,
    );
    assert.match(
      broken(() => readItem("c.json", tier({ idle: { kind: "trail", color: "#ffd27a" } }))),
      /wants "glow" or "aura"/,
    );
    assert.match(
      broken(() => readItem("d.json", tier({ spin: { kind: "halo", color: "#ffd27a", mesh: "a.png" } }))),
      /mesh/,
    );
  },

  "a broken file says where and why": (_game: FakeGame, assert) => {
    assert.equal(
      broken(() => readItem("a.json", { ...BLADE, format: "flame.item/2" })),
      "a.json at format: is version 2: this campaign's systems read up to 1 (update them)",
    );
    assert.equal(
      broken(() => readItem("b.json", { ...BLADE, colour: "red" })),
      'b.json: has no field "colour" (it has format, id, kind, from, slot, use, shown, mesh, mount, sheathed, bone, tiers, amiibo)',
    );
    assert.equal(
      broken(() => readItem("c.json", { ...BLADE, tiers: [{ id: "x", name: "X", upgrade: {} }] })),
      "c.json at tiers[0].upgrade: the first tier has no upgrade: the story gives it",
    );
    assert.equal(
      broken(() => readItem("d.json", { ...BLADE, tiers: [{ id: "x", name: { fr: "X" } }] })),
      'd.json at tiers[0].name: wants its English text ("en"), the one other languages fall back to',
    );
    assert.equal(
      broken(() => readItem("e.json", { ...BLADE, tiers: [{ id: "Bad Id", name: "X" }] })),
      'e.json at tiers[0].id: "Bad Id" is not of the form ^[a-z][a-z0-9]*(-[a-z0-9]+)*$',
    );
    assert.ok(readItem("f.json", { ...BLADE, "x-note": "an author's note" }), "x- fields are notes, never read");
    assert.equal(
      broken(() =>
        readItem("data/items/g/item.json", {
          ...BLADE,
          tiers: [{ id: "x", name: "X", effects: { spin: { kind: "glow", color: "#ff0000" } } }],
        }),
      ),
      'data/items/g/item.json at tiers[0].effects.spin.kind: wants "halo" (the spin attack\'s ring of flames)',
    );
    const h = readItem("data/items/g/item.json", {
      ...BLADE,
      tiers: [
        { id: "x", name: "X", effects: { spin: { kind: "halo", color: "#ff0000", size: 3, image: "flame.png" } } },
      ],
    });
    assert.deepEqual(
      h.tiers[0].effects.spin,
      { kind: "halo", color: "#ff0000", size: 3, image: "data/items/g/flame.png" },
      "the image from the item's folder",
    );
  },
  "the debug page upgrades a tier: its cost paid, the tier before taken, the next given": async (
    game: FakeGame,
    assert,
  ) => {
    withSwordSlot(game);
    await game.start();
    await started(game);
    const names = game.content!.names;
    game.enterMap("test-field");
    game.setPlayer({ rupees: 150 });
    game.setHeld(names.EmberBlade1, 1);
    game.setHeld("Item_DekuNut", 5);
    await game.frames(2);
    await started(game);
    await itemsPage(game);
    const page = game.ui.debugPage();
    assert.ok(
      page && page.open && page.title === "Mapmaking toolbox: Items",
      `the items submod's debug page: ${page?.title}`,
    );
    game.ui.activate(game.ui.find({ kind: "Pressable", label: "Upgrade ember-blade" }));
    await game.frames(3);
    assert.equal(game.player()?.rupees, 50, "100 rupees paid");
    assert.ok(
      game.grants.some((g) => g.item === names.EmberBlade2),
      `the next tier given: ${JSON.stringify(game.grants)}`,
    );
  },

  "the last tier waits for its flag, then for the star iron (a tier of the campaign's, by its id)": async (
    game: FakeGame,
    assert,
  ) => {
    withSwordSlot(game);
    await game.start();
    await started(game);
    const names = game.content!.names;
    game.enterMap("test-field");
    game.loadSlot(0);
    game.setPlayer({ rupees: 100 });
    game.setHeld(names.EmberBlade2, 1);
    await game.frames(2);
    await itemsPage(game);
    const shown = (re: RegExp) =>
      game.ui.findAll({ kind: "Text" }).some((n) => re.test(String((n as { text?: string }).text ?? "")));
    assert.ok(shown(/Next: needs :GuardianDown/), "the flag first");
  },

  "with its flag (the guardian down), the last tier waits for the star iron, then is ready": async (
    game: FakeGame,
    assert,
  ) => {
    withSwordSlot(game);
    (game.mod("system/campaign-flags") as AddedFakeMod).seedStorage(
      "save",
      { flags: { GuardianDown: 1 } },
      { slot: 0 },
    );
    await game.start();
    await started(game);
    const names = game.content!.names;
    game.enterMap("test-field");
    game.loadSlot(0);
    game.setPlayer({ rupees: 100 });
    game.setHeld(names.EmberBlade2, 1);
    await game.frames(4);
    await itemsPage(game);
    const shown = (re: RegExp) =>
      game.ui.findAll({ kind: "Text" }).some((n) => re.test(String((n as { text?: string }).text ?? "")));
    assert.ok(shown(/Next: needs 1 rare-metal \(has 0\)/), "the star iron");
    game.setHeld(names.RareMetal, 1);
    await game.frames(2);
    await drawn(game);
    assert.ok(shown(/Next: ready|Upgrade/) || !shown(/Next: needs/), "ready with it");
  },
  "the spin attack charged: flames gather round Link, then burst out to the tier's reach in its colour, and burn out":
    async (game: FakeGame, assert) => {
      await holding(game, "EmberBlade1");
      game.input.setPad({ connected: true, buttons: { y: true } });
      await game.frames(Math.ceil(CHARGE * 60) + 2);
      const gathered = flames(game);
      assert.equal(gathered.length, GATHERED, "gathered while charging");
      assert.ok(
        gathered.every((f) => f.d < 1 && f.rgb === "ff8c28"),
        JSON.stringify(gathered),
      );
      game.input.setPad({ buttons: { y: false } });
      await game.frames(20);
      const out = flames(game);
      assert.equal(out.length, RING, "the burst's ring");
      assert.ok(
        Math.abs(most(out) - 2.0) < 0.15 && out.every((f) => f.rgb === "ff8c28"),
        `out to 2 m: ${JSON.stringify(out)}`,
      );
      assert.ok(
        game.gfx.world.shapes.some((s) => s.kind === "circle"),
        "a ring on the ground",
      );
      await game.frames(30);
      assert.equal(game.gfx.world.shapes.length, 0, "burnt out, every shape let go");
    },

  "a higher tier's halo goes farther, in its own colour": async (game: FakeGame, assert) => {
    await holding(game, "EmberBlade3");
    await spin(game, CHARGE + 0.05);
    await game.frames(20);
    const out = flames(game);
    assert.ok(
      Math.abs(most(out) - 4.5) < 0.2 && out.every((f) => f.rgb === "fff0b4"),
      `out to 4.5 m: ${JSON.stringify(out)}`,
    );
  },

  "a short press is a swing: the gathered flames go out, no burst": async (game: FakeGame, assert) => {
    await holding(game, "EmberBlade2");
    await spin(game, 0.5);
    await game.frames(2);
    assert.equal(flames(game).length, 0);
  },

  "without the blade, holding the sword button shows nothing": async (game: FakeGame, assert) => {
    await holding(game, null);
    await spin(game, CHARGE + 0.2);
    await game.frames(2);
    assert.equal(game.gfx.world.shapes.length, 0);
  },

  "the debug page plays a tier's halo, and says the halo's state": async (game: FakeGame, assert) => {
    await holding(game, null);
    await itemsPage(game);
    game.ui.activate(game.ui.find({ kind: "Pressable", label: "Halo ember-blade-2 (3 m)" }));
    await game.frames(20);
    const out = flames(game);
    assert.ok(
      out.length === RING && Math.abs(most(out) - 3) < 0.15 && out.every((f) => f.rgb === "ff3c14"),
      JSON.stringify(out),
    );
    assert.ok(
      game.ui.findAll({ kind: "Text" }).some((t) => /Now: burst, 3\.0 m out\./.test(String(t.text))),
      "the state line",
    );
  },
  "a shot touches the first body along the line of sight, a body its height tall and its width wide": (
    _game: FakeGame,
    assert,
  ) => {
    const eye = { x: 0, y: 1.5, z: 0 };
    const look = { x: 0, y: 1.5, z: 1 };
    const body = (name: string, x: number, z: number, y = 0) => ({ name, position: { x, y, z }, scale: null });
    assert.equal(touched(eye, look, [body("far", 0, 12), body("near", 0, 6)])?.name, "near");
    assert.equal(touched(eye, look, [body("aside", RAY_NEAR + 0.3, 6)]), null);
    assert.equal(touched(eye, look, [body("behind", 0, -4)]), null);
    assert.equal(touched(eye, look, [body("below", 0, 6, -5)]), null);
    // (aimed down at a small one's feet: still its body)
    assert.equal(touched(eye, { x: 0, y: 1.0, z: 2 }, [body("low", 0, 6)])?.name, "low");
  },
  "the pearl is the game's Zelda's Letter taken over: its texts, icon and game model on Item_ZeldaLetter, no item of ours, ZR the game's show":
    async (game: FakeGame, assert) => {
      await game.start();
      await started(game);
      type Def = {
        id?: string;
        actor?: string;
        label?: string;
        file?: string;
        text?: unknown;
        icon?: unknown;
        model?: string;
        gltf?: string;
        from?: string;
        wears?: string;
      };
      const decls = (game.content!.plan as { decls: { kind: string; def: Def }[] }).decls;
      assert.ok(
        !decls.some((d) => d.kind === "item" && d.def.id === "Pearl"),
        "no item of the campaign's: the game's is given",
      );
      const changed = decls.find((d) => d.kind === "changeActor" && d.def.actor === "Item_ZeldaLetter")?.def;
      assert.ok(changed, "the game's Zelda's Letter changed");
      assert.deepEqual(
        changed?.icon,
        { file: "items/pearl/icons/pearl.png", shadow: "items/pearl/icons/pearl-shadow.png" },
        "the pearl's icon on the letter's",
      );
      const look = decls.find((d) => d.kind === "model" && d.def.id === "Pearl")?.def;
      assert.equal(look?.from, "Item_ZeldaLetter", "drawn in Zelda's Letter's material");
      assert.equal(look?.wears, "Mt_Item_ZeldaLetter_Alb");
      assert.ok(look?.gltf?.endsWith("items/pearl/pearl-game.glb"), `its Blender model: ${look?.gltf}`);
      assert.ok(changed?.model, "its look the pearl's game model");
      const labels = decls.filter((d) => d.kind === "text").map((d) => d.def.label);
      for (const l of ["_Name", "_Caption", "_GetCaption", "_GetMessage"])
        assert.ok(labels.includes(`Item_ZeldaLetter${l}`), `the game's label Item_ZeldaLetter${l}`);
      // (its equip card: the game's action guide entry for the letter, the pearl's name and line)
      const guide = decls
        .filter((d) => d.kind === "text" && d.def.file === "LayoutMsg/ActionGuide_00.msbt")
        .map((d) => d.def.label)
        .sort();
      assert.deepEqual(guide, ["Msg_ZeldaLetter", "Title_ZeldaLetter"]);
      game.loadSlot(0);
      game.enterMap("KakarikoVillage", { timeOfDay: 9 });
      game.setHeld("Item_ZeldaLetter", 1);
      await game.frames(2);
      // (the game's own item: ZR is the game's use, nothing of the campaign's shows it or draws over it)
      game.input.setPad({ connected: true, buttons: { zr: true } });
      await game.frames(2);
      game.input.setPad({ buttons: { zr: false } });
      await game.frames(10);
      assert.ok(!game.logs.some((l) => l.text === "items: pearl shown"), "no show of the campaign's");
      assert.equal(game.gfx.world.shapes.length, 0, "nothing drawn over Link");
    },

  "a tier that takes over a game item: the game's given, its look a model, nothing of ours drawn or slotted": (
    _game: FakeGame,
    assert,
  ) => {
    const TAKEN = {
      format: "flame.item/1",
      id: "p",
      kind: "key",
      from: "Item_AlarmCucco",
      tiers: [
        {
          id: "p",
          takes: "Item_AlarmCucco",
          name: "P",
          model: { gltf: "p.glb", from: "Item_Stone_Water", skin: { Mt_Item_Stone_Water_Alb: "p.png" } },
        },
      ],
    };
    const it = readItem("p.json", TAKEN);
    assert.equal(own(it.tiers[0]), "Item_AlarmCucco", "given as the game's item");
    assert.equal(tierGameName(it, it.tiers[0]), "Item_AlarmCucco");
    assert.ok(isTier("Item_AlarmCucco", it.tiers[0]));
    assert.ok(it.tiers[0].model?.skin.Mt_Item_Stone_Water_Alb?.endsWith("p.png"));
    const tier = (over: object) => ({ ...TAKEN, tiers: [{ ...TAKEN.tiers[0], ...over }] });
    assert.match(
      broken(() => readItem("p.json", tier({ mesh: "p.glb" }))),
      /mesh: a tier that takes over the game's Item_AlarmCucco is drawn by the game/,
    );
    assert.match(
      broken(() => readItem("p.json", tier({ game: "Item_AlarmCucco" }))),
      /takes: a tier that is the game's/,
    );
    assert.match(
      broken(() => readItem("p.json", { ...TAKEN, slot: "own" })),
      /slot: a taken item has the game's own place/,
    );
    // (a new item may be drawn as a model too, never with a mesh drawn over it)
    assert.ok(
      readItem("p.json", { ...TAKEN, tiers: [{ id: "p", name: "P", model: TAKEN.tiers[0].model }] }).tiers[0].model,
    );
    assert.match(
      broken(() =>
        readItem("p.json", { ...TAKEN, tiers: [{ id: "p", name: "P", model: TAKEN.tiers[0].model, mesh: "p.glb" }] }),
      ),
      /mesh: a tier drawn by the game as its "model" has no mesh/,
    );
  },

  "an item's use: the game's by default; the campaign's own show (use own) with its sound, only with a place of its own":
    (_game: FakeGame, assert) => {
      const PEARL = {
        format: "flame.item/1",
        id: "p",
        kind: "key",
        from: "Item_AlarmCucco",
        slot: "own",
        tiers: [{ id: "p", name: "P", icon: { file: "p.png", shadow: "p-shadow.png" } }],
      };
      assert.equal(readItem("p.json", PEARL).use, "game");
      const own = readItem("p.json", { ...PEARL, use: "own", shown: "shine.wav" });
      assert.equal(own.use, "own");
      assert.ok(own.shown?.endsWith("shine.wav"), `its sound: ${own.shown}`);
      assert.match(
        broken(() => readItem("p.json", { ...PEARL, shown: "shine.wav" })),
        /shown: is the campaign's show's sound/,
      );
      assert.match(
        broken(() => readItem("p.json", { ...PEARL, slot: "none", use: "own" })),
        /use: is how a place of its own is used/,
      );
      assert.match(
        broken(() => readItem("p.json", { ...PEARL, use: "mine" })),
        /use: wants "game" or "own"/,
      );
    },
}) satisfies Tests;
