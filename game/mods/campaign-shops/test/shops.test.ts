// The shops submod's runtime: an offer's hide flag kept up in play, and an offer the keeper's talk sold given, once.
// The talk itself is the campaign's (its dialogs: test/shops.test.ts there).

import type { AddedFakeMod, FakeGame } from "longshot/testing";

import { FLAGS, inCampaign, itemsPage, started } from "./campaign.ts";
import { byml } from "./byml.ts";

/** The maps submod's word (Longshot's content plan: "M" and the FNV-1a 32 of its id): the campaign's maps' game names
 *  begin with it. */
const mapsWord = (() => {
  const id = "system/campaign-maps";
  let h = 0x811c9dc5;
  for (let i = 0; i < id.length; i += 1) h = Math.imul(h ^ id.charCodeAt(i), 0x01000193) >>> 0;
  return `M${h.toString(16).padStart(8, "0")}`;
})();

const POUCH_TABLE = "UI/Pouch/PouchTable/PouchTable.game__ui__PouchTable.bgyml";
const withSwordSlot = (game: FakeGame) =>
  game.romfs.add(
    POUCH_TABLE,
    byml({
      EquipmentArray: [{ BtnName: "Pa_Sword", Actor: [{ ActorShort: "Weapon_Sword_Kokiri" }] }],
      ItemArray: [
        {
          BtnName: "Pa_SlingShot",
          Actor: [{ ActorShort: "Weapon_Range_SlingShot", PouchActorShort: "Pouch_Range_SlingShot" }],
        },
        { BtnName: "Pa_Trade", Actor: [{ ActorShort: "Item_AlarmCucco" }] },
      ],
    }),
  );

export default inCampaign({
  "the runtime hides what is not on the shelf yet, and gives what the talk sold, once": async (
    game: FakeGame,
    assert,
  ) => {
    withSwordSlot(game);
    await game.start();
    await started(game);
    game.loadSlot(0);
    game.enterMap("test-field");
    game.setPlayer({ rupees: 20 });
    // (the fake game has no flag list: the forge's flags made as the game's list would hold them)
    for (let k = 0; k < 4; k++) for (const f of ["Hide", "Bought"]) game.setFlag(`:${f}0n${k}`, 0);
    await game.frames(15);
    const hidden = () => [0, 1, 2].map((k) => game.flag(`:Hide0n${k}`));
    assert.deepEqual(
      hidden(),
      [1, 1, 1],
      "nothing Link can carry: no nut bag, no bow, no bomb bag (and no forged blade)",
    );
    for (const n of ["Item_NutBag_Small", "Weapon_Range_Bow", "Item_BombBag_Small"]) game.setHeld(n, 1);
    await game.frames(15);
    assert.deepEqual(hidden(), [0, 0, 1], "the bombs wait for :FlameBladeForged");
    // (a playthrough where the Flame Blade is forged: its campaign flag kept by the flags submod, loaded)
    (game.mod(FLAGS) as AddedFakeMod).seedStorage("save", { flags: { FlameBladeForged: 1 } }, { slot: 1 });
    game.loadSlot(1);
    for (let k = 0; k < 4; k++) for (const f of ["Hide", "Bought"]) game.setFlag(`:${f}0n${k}`, 0);
    for (const n of ["Item_NutBag_Small", "Weapon_Range_Bow", "Item_BombBag_Small"]) game.setHeld(n, 1);
    await game.frames(15);
    assert.deepEqual(hidden(), [0, 0, 0], "the bombs on the shelf once the Flame Blade is forged");
    // (the talk took the rupees and thanked Link: its bought flag)
    game.setFlag(":Bought0n0", 1);
    await game.frames(10);
    const nuts = () => game.grants.filter((g) => g.item === "Item_DekuNut");
    assert.deepEqual(
      nuts().map((g) => g.count),
      [5],
      JSON.stringify(game.grants),
    );
    assert.equal(game.flag(":Bought0n0"), 0, "the flag let go for the next purchase");
    assert.equal(game.player()?.rupees, 20, "the runtime takes no rupees: the talk did");
    await game.frames(10);
    assert.equal(nuts().length, 1, "given once: the flag stays up only until the runtime sees it");
  },

  // (fake only: the keeper is the test's actor. The fake game of this build has no table of prices to ask (priceFor):
  // the prices handed over are read in the log)
  "a shelf: each goods there while offered, its prices handed to the game at the keeper, a purchase there counted": {
    fake: true,
    run: async (game: FakeGame, assert) => {
      withSwordSlot(game);
      await game.start();
      await started(game);
      game.loadSlot(0);
      // (Emberfall, a campaign map: its game name begins with the maps submod's word)
      const map = `${mapsWord}_Emberfall`;
      game.enterMap(map);
      game.setPlayer({ rupees: 100, position: { x: -14, y: 100, z: 9 } });
      await game.frames(15);
      const stored = () =>
        ((game.mod(FLAGS) as AddedFakeMod).storedData("save")?.flags ?? {}) as { [id: string]: number };
      const onShelf = () => [0, 1, 2].map((k) => stored()[`OnShelfGoronStall${k}`] ?? 0);
      assert.deepEqual(onShelf(), [0, 1, 1], "no bomb bag: the bombs are not set out; the potion and the heart are");
      game.setHeld("Item_BombBag_Small", 1);
      await game.frames(15);
      assert.deepEqual(onShelf(), [1, 1, 1], "the bomb bag held: the bombs on the shelf");
      // (no keeper near Link yet: the game's prices stand)
      // (the prices: handed to the game where the build has rules.prices, else the goods' own)
      const priced = () => game.logs.find((l) => l.text.startsWith("goron-stall: "))?.text ?? "";
      assert.equal(priced(), "");
      game.setActor("keeper", { file: "Npc_Goron_011_Shop_Child", position: { x: -16, y: 100, z: 9 } });
      await game.frames(15);
      assert.ok(
        [
          `goron-stall: 6 prices handed to the game in ${map}`,
          `goron-stall: the goods ask the game's own prices in ${map} (this build has no rules.prices)`,
        ].includes(priced()),
        `Link at the keeper, in the stall's map: each offer's price by its goods and by its item (each sold by one offer): ${priced()}`,
      );
      // (the game's item get of a purchase at the shelf: the potion's stock of one gone)
      game.takeItem("Item_Bottle_RedPotion", 1, "bought");
      await game.frames(15);
      assert.equal(stored()["sold.goron-stall.1"], 1, JSON.stringify(stored()));
      assert.equal(stored().OnShelfGoronStall1 ?? 0, 0, "sold out: off the shelf");
      assert.equal(stored().SoldOutGoronStall1, 1, "its sold-out board set out");
      // (a potion bought away from the shelf is not the shelf's)
      game.removeActor("keeper");
      await game.frames(15);
      game.takeItem("Item_Bomb", 5, "bought");
      await game.frames(5);
      assert.equal(stored()["sold.goron-stall.0"] ?? 0, 0, "the bombs have no stock to count anyway");
      assert.equal(game.player()?.rupees, 100, "the runtime takes no rupees: the game's shop does");
    },
  },

  "the debug page lists each offer and whether it is offered": async (game: FakeGame, assert) => {
    withSwordSlot(game);
    await game.start();
    await started(game);
    game.loadSlot(0);
    game.enterMap("test-field");
    await game.frames(4);
    await itemsPage(game);
    assert.equal(game.ui.debugPage()?.title, "Mapmaking toolbox: Shops", JSON.stringify(game.ui.debugPage()));
    const texts = game.ui.findAll({ kind: "Text" }).map((n) => String((n as { text?: string }).text ?? ""));
    assert.ok(
      texts.some((x) => /rupees.*not on the shelf yet/.test(x)),
      texts.join(" | "),
    );
  },
});
