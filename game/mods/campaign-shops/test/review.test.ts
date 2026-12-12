// The code review's findings (2026-12-09), each with the test that failed before its fix, and a keeper's own lines
// (a shop's `lines`: the words of its sale are the shop's data now, not the dialogs' code). The first tests are the
// structure's rules over made-up shops (they run with or without the campaign beside the mod); the last plays Flame
// of Hope's forge on the debug page (campaign.ts: skipped when the mod is tested alone).

import type { FakeGame, Tests } from "longshot/testing";

import type { Json } from "../vendor/@longshot/campaign-lib@0.1.0/dist/data/read.js";
import { DataError } from "../vendor/@longshot/campaign-lib@0.1.0/dist/data/read.js";
import * as sale from "../vendor/@longshot/campaign-lib@0.1.0/dist/shops/sale.js";
import { type Shop, readShopFile } from "../vendor/@longshot/campaign-lib@0.1.0/dist/shops/shop.js";
import { inCampaign, itemsPage, started } from "./campaign.ts";
import * as runtime from "../src/runtime.ts";

const broken = (f: () => unknown): string => {
  try {
    f();
    return "(nothing thrown)";
  } catch (e) {
    return e instanceof DataError ? e.message : `${(e as Error).name}: ${(e as Error).message}`;
  }
};

const STALL = {
  format: "flame.shop/1",
  id: "stall",
  name: "Stall",
  keeper: "keeper",
  offers: [{ item: "Item_DekuNut", count: 5, price: 15 }],
};
const shop = (over: object, file = "data/shops/stall/shop.json"): Shop =>
  readShopFile(file, { ...STALL, ...over } as unknown as Json);
const SHELF = {
  way: "shelf",
  keeper: "Npc_Goron_011_Shop_Child",
  offers: [{ item: "Item_Bomb", goods: "Shop_BombBundle_01", slot: 4, price: 25 }],
};

/** The maps submod's word (Longshot's content plan: "M" and the FNV-1a 32 of its id): the campaign's maps' game names
 *  begin with it. */
const mapsWord = (() => {
  const id = "system/campaign-maps";
  let h = 0x811c9dc5;
  for (let i = 0; i < id.length; i += 1) h = Math.imul(h ^ id.charCodeAt(i), 0x01000193) >>> 0;
  return `M${h.toString(16).padStart(8, "0")}`;
})();

const rules: Tests = {
  "a keeper's own lines are its shop's data: each in the campaign's languages, the built-in one for each it does not give":
    (_game: FakeGame, assert) => {
      const own = shop({
        lines: { ask: { en: "What do you need?", de: "Was brauchst du?" }, thanks: "Much obliged." },
      });
      assert.deepEqual(own.lines, {
        ask: { en: "What do you need?", de: "Was brauchst du?" },
        thanks: "Much obliged.",
      });
      const lines = sale.saleLines(own);
      assert.deepEqual(
        [lines.ask, lines.thanks],
        [{ en: "What do you need?", de: "Was brauchst du?" }, "Much obliged."],
        "its own",
      );
      assert.deepEqual(lines.bye, { en: "Come again!", fr: "Reviens quand tu veux !" }, "not given: the built-in line");
      assert.equal(shop({}).lines, undefined, "none given: none kept");
      assert.deepEqual(sale.saleLines(shop({})), sale.DEFAULT_LINES, "a shop that gives none says the built-in ones");
      assert.deepEqual(Object.keys(sale.DEFAULT_LINES).sort(), [
        "ask",
        "bye",
        "declined",
        "full",
        "more",
        "no",
        "nothing",
        "price",
        "short",
        "thanks",
        "yes",
      ]);
      // (the languages a sale is said in: English first, then the others its texts are written in, as they come)
      assert.deepEqual(sale.saleLanguages([...Object.values(lines), own.greeting, "Deku Nuts"]), ["en", "de", "fr"]);
      assert.deepEqual(
        sale.saleLanguages([...Object.values(sale.DEFAULT_LINES), undefined, { en: "Nuts", fr: "Noix" }]),
        ["en", "fr"],
      );
    },

  "a shelf shop's id too long for its flags' names is refused by its reader, naming the id and the limit": (
    _game: FakeGame,
    assert,
  ) => {
    // (a shelf's goods are there by a campaign flag named after the shop, OnShelf<Id><offer>: a content flag's name is
    // 24 characters at most, which Longshot's content stage says without naming the shop)
    assert.equal(
      broken(() => shop({ ...SHELF, id: "kakariko-potion-shop", map: "emberfall" })),
      'data/shops/stall/shop.json at id: "kakariko-potion-shop" is too long for a shelf shop: its flags\' names (OnShelfKakarikoPotionShop0, 26 characters) are 24 at most, so 16 letters and digits besides the dashes',
    );
    const many = {
      ...SHELF,
      map: "emberfall",
      offers: Array.from({ length: 12 }, (_, k) => ({ ...SHELF.offers[0], slot: k + 1 })),
    };
    assert.match(
      broken(() => shop({ ...many, id: "abcdefghij-klmnop" })),
      /OnShelfAbcdefghijKlmnop11, 25 characters\) are 24 at most, so 15 letters/,
      "an offer past the tenth takes a digit more",
    );
    // (the ids that fit keep their flags' names: a saved game holds them)
    assert.equal(shop({ ...SHELF, id: "goron-stall", map: "emberfall" }).id, "goron-stall");
    assert.equal(
      shop({ ...SHELF, id: "abcdefghij-klmnop", map: "emberfall" }).id,
      "abcdefghij-klmnop",
      "16 letters, one offer: 24",
    );
    // (a talk or a game shop has no shelf flags: its longer id stays allowed)
    assert.equal(shop({ id: "kakariko-potion-shop" }).id, "kakariko-potion-shop");
  },

  "a line that is wrong says where and why": (_game: FakeGame, assert) => {
    assert.match(
      broken(() => shop({ lines: { hello: "Hi" } })),
      /^data\/shops\/stall\/shop\.json at lines: has no field "hello" \(it has ask, more, nothing, price, yes, no, thanks, declined, short, full, bye\)/,
    );
    assert.equal(
      broken(() => shop({ lines: { price: "{item}. Buy it?" } })),
      "data/shops/stall/shop.json at lines.price: wants {item} and {price}, where the offer's name and its price go",
    );
    assert.equal(
      broken(() => shop({ lines: { price: { en: "{item}: {price} rupees?", fr: "{item} ?" } } })),
      'data/shops/stall/shop.json at lines.price: wants {item} and {price}, where the offer\'s name and its price go (in "fr")',
    );
    assert.match(
      broken(() => shop({ lines: { thanks: { fr: "Merci" } } })),
      /lines\.thanks: wants its English text/,
    );
    assert.match(
      broken(() => shop({ lines: { ask: "word ".repeat(40) } })),
      /^data\/shops\/stall\/shop\.json at lines\.ask: /,
      "a line said in the message box must fit it",
    );
    assert.equal(
      broken(() => shop({ ...SHELF, map: "emberfall", lines: { thanks: "Thanks" } })),
      "data/shops/stall/shop.json at lines: are a talk's: a shelf's keeper says the game's own lines",
    );
  },

  "several shelves kept by the same shopkeeper of the game's, each in its map: the one of the map Link is in": async (
    game: FakeGame,
    assert,
  ) => {
    const village = shop({ ...SHELF, id: "village-stall", map: "emberfall" });
    const mine = shop({ ...SHELF, id: "mine-stall", map: "ember-mine" });
    assert.equal(runtime.shelfOf([village, mine], `${mapsWord}_EmberMine`)?.id, "mine-stall");
    assert.equal(runtime.shelfOf([village, mine], `${mapsWord}_Emberfall`)?.id, "village-stall");
    assert.equal(
      runtime.shelfOf([village, mine], `${mapsWord}_Joined`)?.id,
      "village-stall",
      "a map named after its group's first: the first, as with one shelf",
    );
    assert.equal(runtime.shelfOf([], `${mapsWord}_Emberfall`), null);
    // (in the fake game: Link by the keeper in the mine)
    await game.start();
    game.enterMap(`${mapsWord}_EmberMine`);
    game.setPlayer({ position: { x: 0, y: 0, z: 0 } });
    game.setActor("keeper", { file: "Npc_Goron_011_Shop_Child", position: { x: 2, y: 0, z: 0 } });
    await game.frames(3);
    assert.equal(
      runtime.shelfHere([village, mine], game.state().map)?.id,
      "mine-stall",
      "the mine's shelf, not the first of the campaign's",
    );
    game.enterMap("KakarikoVillage");
    await game.frames(3);
    assert.equal(runtime.shelfHere([village, mine], game.state().map), null, "none in a map of the game's own");
  },
};

export default {
  ...rules,
  ...inCampaign({
    "the debug page's lines follow the game while it is open: what Link holds puts an offer on the shelf": async (
      game: FakeGame,
      assert,
    ) => {
      await game.start();
      await started(game);
      game.loadSlot(0);
      game.enterMap("test-field");
      await game.frames(4);
      await itemsPage(game);
      const nuts = () =>
        game.ui
          .findAll({ kind: "Text" })
          .map((n) => String((n as { text?: string }).text ?? ""))
          .find((x) => x.startsWith("Deku Nuts")) ?? "";
      assert.match(nuts(), /Link has nothing to carry it \(needs Item_NutBag_Small\)$/, "no nut bag: not offered");
      game.setHeld("Item_NutBag_Small", 1);
      await game.frames(30);
      assert.match(nuts(), /, offered$/, "the bag held: the open page says offered");
    },
  }),
} satisfies Tests;
