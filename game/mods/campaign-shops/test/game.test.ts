// One of the game's own shops changed in place (shop/2, `way: "game"`), over a campaign of the tests' (test/fixture-game:
// made-up names and hashes): only what its file states reaches the game: the prices it states (rules.prices, by the
// goods, by the item, in the shop's map), the goods it sets out at a placement (a placement patch of the map's file that
// holds it: its static one, where the game's shops keep their goods, unless the offer says dynamic; its Gyaml). A goods only named keeps the game's price and place, and a shop file only naming a game shop
// declares nothing. The mod alone: no sibling in the game.

import type { FakeGame, Tests } from "longshot/testing";

import type { Json } from "../vendor/@longshot/campaign-lib@0.1.0/dist/data/read.js";
import { goodsPatches, goodsPresence, readShopFile } from "../vendor/@longshot/campaign-lib@0.1.0/dist/shops/shop.js";
import { absent } from "./absent.ts";
import { priceGameShop } from "../src/runtime.ts";

async function started(game: FakeGame): Promise<void> {
  absent(game, "flags", "items", "maps", "dialogs");
  game.addMod("test/fixture-game");
  await game.start();
  for (let n = 0; n < 240 && !game.content?.error && !game.logs.some((l) => /^shops: started$/.test(l.text)); n++)
    await game.frames(1);
  await game.frames(3);
}

export default {
  "a game shop changed in place: the outputs hold the goods it sets out alone, the prices it states alone; a mention changes nothing":
    async (game: FakeGame, assert) => {
      await started(game);
      assert.equal(game.content?.error ?? null, null, String(game.content?.error));
      const outputs = Object.values(game.content!.outputs).filter((o) => typeof o !== "string") as unknown as {
        target?: string;
        placements?: Json[];
        flags?: Json[];
      }[];
      const placements = outputs.filter((o) => o.placements);
      // (the game's shops keep their goods in the map's static file: an offer's placement is there unless its layer says
      // dynamic; a patch of the file without it is refused whole, in the game)
      assert.deepEqual(
        placements.map((p) => p.target),
        ["Banc/TestMarket/TestMarket_Child_Static.bcett.byml.zs"],
        "one patch: the market's static placements; nothing of the harbour, only named",
      );
      assert.deepEqual(
        placements[0].placements,
        [{ op: "set", hash: "0xa1", path: "Gyaml", value: "Shop_TestBombs" }],
        "the bombs set out at 0xa1, and nothing else",
      );
      assert.ok(
        !JSON.stringify(game.content!.outputs).includes("Shop_TestStick"),
        "the stick only named: nothing of it",
      );
      assert.deepEqual(
        outputs.filter((o) => o.flags && o.flags.length),
        [],
        "no sale flags: a game shop sells the game's way",
      );
      // (the prices: the stated ones in the market's map, as handed to the game (this build's fake game has no table of
      // prices to ask: the rules are read as made, below); the stick's none)
      const logs = game.logs.map((l) => l.text);
      // (this build's fake game has no rules.prices: the mod says the game's prices stay; with it, "2 prices handed", in
      // the map as state().map names it, with its age: rules.prices matches that name)
      assert.ok(
        logs.includes("market: 2 prices handed to the game in TestMarket_Child") ||
          logs.includes("market: this game sets no prices (rules.prices): its goods keep the game's prices"),
        logs.join(" | "),
      );
      assert.ok(
        logs.some((l) => l.startsWith("market: Shop_TestBombs at 0xa1: its price is not handed")),
        "the bombs' price, set out at 0xa1, left out and said",
      );
      assert.ok(!logs.some((l) => l.startsWith("named-only:")), "the shop only named: nothing said, nothing priced");
      assert.deepEqual(
        logs.filter((l) => /fault|rror/.test(l)),
        [],
      );
      assert.deepEqual(game.faults, []);
    },

  "a game shop's goods are set out in the map's static file, where the game's shops keep them, unless the offer says dynamic":
    (_game: FakeGame, assert) => {
      const shop = (id: string, map: string, offers: object[]) =>
        readShopFile("s.json", { format: "flame.shop/2", id, name: "S", way: "game", map, offers } as unknown as Json);
      const made = goodsPatches([
        shop("a", "TestMarket_Child", [
          { goods: "Shop_A", placement: "0xa1" },
          { goods: "Shop_B", placement: "0xb2", layer: "dynamic" },
          { goods: "Shop_C", placement: "0xc3", layer: "static" },
          { goods: "Shop_D" },
        ]),
        shop("b", "TestHarbour_Adult_Alternative", [{ goods: "Shop_E", placement: "0xe5" }]),
      ]);
      assert.deepEqual(
        made.map((p) => [p.target, p.placements.map((o) => `${o.hash} ${o.value}`)]),
        [
          ["Banc/TestMarket/TestMarket_Child_Static.bcett.byml.zs", ["0xa1 Shop_A", "0xc3 Shop_C"]],
          ["Banc/TestMarket/TestMarket_Child_Dynamic.bcett.byml.zs", ["0xb2 Shop_B"]],
          ["Banc/TestHarbour/TestHarbour_Adult_Alternative_Static.bcett.byml.zs", ["0xe5 Shop_E"]],
        ],
      );
    },

  "a game shop's prices: by each priced goods, by its item where no other offer names it, in its map (with its age, as state().map names it), at its keeper's placement; a goods only named none":
    (_game: FakeGame, assert) => {
      const shop = (offers: object[], giver?: string) =>
        readShopFile("s.json", {
          format: "flame.shop/2",
          id: "s",
          name: "S",
          way: "game",
          map: "TestMarket_Child",
          ...(giver ? { giver } : {}),
          offers,
        } as unknown as Json);
      const made: unknown[] = [];
      const add = (r: unknown) => made.push(r);
      assert.equal(
        priceGameShop(
          shop([
            { goods: "Shop_TestShield", item: "Item_TestShield", price: 5 },
            { goods: "Shop_TestBombs", placement: "0xa1", price: 12 },
            { goods: "Shop_TestStick" },
          ]),
          add,
        ),
        2,
      );
      assert.deepEqual(
        made,
        [
          { where: { item: "Shop_TestShield", map: "TestMarket_Child" }, price: 5 },
          { where: { item: "Item_TestShield", map: "TestMarket_Child" }, price: 5 },
        ],
        "the bombs set out at 0xa1: no rule by their own name (below)",
      );
      made.length = 0;
      priceGameShop(
        shop(
          [
            { goods: "Shop_A", item: "Item_Nut", price: 5 },
            { goods: "Shop_B", item: "Item_Nut", price: 9 },
          ],
          "0xa1b2",
        ),
        add,
      );
      assert.deepEqual(
        made,
        [
          { where: { item: "Shop_A", map: "TestMarket_Child", giver: "000000000000a1b2" }, price: 5 },
          { where: { item: "Shop_B", map: "TestMarket_Child", giver: "000000000000a1b2" }, price: 9 },
        ],
        "two goods of one item: by their goods alone; the keeper's placement as the game names it",
      );
      made.length = 0;
      assert.equal(priceGameShop(shop([{ goods: "Shop_TestStick" }]), add), 0);
      assert.deepEqual(made, [], "only named: no price");
      // (a variant's map is priced by its own name too: the game plays it by that name)
      priceGameShop(
        readShopFile("s.json", {
          format: "flame.shop/2",
          id: "s",
          name: "S",
          way: "game",
          map: "TestHarbour_Adult_Alternative",
          offers: [{ goods: "Shop_A", price: 1 }],
        } as unknown as Json),
        add,
      );
      assert.deepEqual(made, [{ where: { item: "Shop_A", map: "TestHarbour_Adult_Alternative" }, price: 1 }]);
    },

  "a swapped goods (an offer with a placement) gets no price rule by its own name or item: the keeper's list entry at its place keeps the game's goods' name, and such a rule would price another place whose entry has that name":
    (_game: FakeGame, assert) => {
      const shop = readShopFile("s.json", {
        format: "flame.shop/2",
        id: "s",
        name: "S",
        way: "game",
        map: "TestMarket_Child",
        offers: [
          // (the nuts' place shows bombs now: priced by an offer of the nuts, the goods its list entry still names)
          { goods: "Shop_TestBombs", item: "Item_TestBomb", placement: "0xa1", price: 12 },
          { goods: "Shop_TestNuts", price: 7 },
          // (a place of the shop whose own entry is the bombs: the game's price, never the swapped place's)
          { goods: "Shop_TestStick", item: "Item_TestBomb", price: 3 },
        ],
      } as unknown as Json);
      const made: { where: { item: string }; price: number }[] = [];
      assert.equal(
        priceGameShop(shop, (r) => made.push(r)),
        3,
      );
      assert.deepEqual(
        made.map((r) => `${r.where.item} ${r.price}`),
        ["Shop_TestNuts 7", "Shop_TestStick 3", "Item_TestBomb 3"],
        "the swapped place's goods and item priced by nothing of its own; the stick's item is its own (the swapped offer does not count as a second one)",
      );
    },

  "a game shop's goods on the shelf only under flags (requires): read with its placement, kept by the keeper as all its flags set":
    (_game: FakeGame, assert) => {
      const shop = (offers: object[]) =>
        readShopFile("s.json", {
          format: "flame.shop/2",
          id: "s",
          name: "S",
          way: "game",
          map: "TestMarket_Child",
          offers,
        } as unknown as Json);
      const s = shop([
        { goods: "Shop_A", placement: "0xa1", requires: [":Stocked", "GameFlag"] },
        { goods: "Shop_B", placement: "0xb2" },
      ]);
      assert.deepEqual(s.game?.offers[0], { goods: "Shop_A", placement: "0xa1", requires: [":Stocked", "GameFlag"] });
      const flags: { [f: string]: boolean | null } = { ":Stocked": true, GameFlag: false };
      const kept = goodsPresence([s], (f) => (f in flags ? flags[f] : false));
      assert.deepEqual(
        kept.map((k) => [k.map, k.placement, k.what]),
        [["TestMarket_Child", "00000000000000a1", "s Shop_A"]],
        "only the offer with requires",
      );
      assert.equal(kept[0].there(), false, "one flag clear: not on the shelf");
      flags.GameFlag = true;
      assert.equal(kept[0].there(), true, "all set");
      flags[":Stocked"] = null;
      assert.equal(kept[0].there(), null, "a flag not read yet: not known");
      assert.deepEqual(goodsPatches([s])[0].placements.length, 2, "requires adds no patch");
      assert.throws(
        () => shop([{ goods: "Shop_A", requires: [":Stocked"] }]),
        /offers\[0\]\.requires: wants the goods' placement/,
      );
      assert.throws(() => shop([{ goods: "Shop_A", placement: "0xa1", requires: [] }]), /offers\[0\]\.requires/);
      assert.throws(
        () => shop([{ goods: "Shop_A", placement: "0xa1", requires: ["a flag"] }]),
        /offers\[0\]\.requires\[0\]/,
      );
    },

  "a game shop's goods that require a flag: taken away as the map loads while it is clear, on the shelf at the next load once it is set":
    async (game: FakeGame, assert) => {
      game.contentData({
        placements: {
          TestMarket_Child: [{ id: "00000000000000a1", actor: "Shop_TestBombs", layer: "static", position: [1, 0, 1] }],
        },
      });
      game.setFlag("TestBombsStocked", 0);
      await started(game);
      assert.ok(
        game.logs.some((l) => l.text === "shops: 1 goods of the game's shops on the shelf by flags"),
        game.logs.map((l) => l.text).join(" | "),
      );
      const goods = () => game.actors({ file: "Shop_TestBombs" }).length;
      let n = 0;
      const market = async () => {
        game.setActor(`bombs${n++}`, { file: "Shop_TestBombs", position: { x: 1, y: 0, z: 1 } });
        game.setPlayer({ position: { x: 0, y: 0, z: 0 } });
        await game.frames(2);
        assert.equal(goods(), 1, `the goods set up (${n})`);
        game.enterMap("TestMarket_Child");
      };
      // (Link in another map first: the game lists its actors in play)
      game.enterMap("TestHarbour_Adult");
      await game.frames(5);
      await market();
      for (let k = 0; k < 240 && goods() > 0; k++) await game.frames(1);
      assert.equal(goods(), 0, "not on the shelf while its flag is clear");
      game.setFlag("TestBombsStocked", 1);
      game.enterMap("TestHarbour_Adult");
      await game.frames(5);
      await market();
      await game.frames(60);
      assert.equal(goods(), 1, "on the shelf once its flag is set");
      assert.deepEqual(game.faults, []);
    },

  "a game shop's price another mod has (prices are shared, an offer one mod's) stays the game's; the shop's others are handed":
    (_game: FakeGame, assert) => {
      const shop = readShopFile("s.json", {
        format: "flame.shop/2",
        id: "s",
        name: "S",
        way: "game",
        map: "TestMarket_Child",
        offers: [
          { goods: "Shop_TestShield", price: 5 },
          { goods: "Shop_TestBombs", price: 12 },
        ],
      } as unknown as Json);
      const made: string[] = [];
      const add = (r: { where: { item: string } }) => {
        if (r.where.item === "Shop_TestShield")
          throw new Error(
            "ClaimError: test/shops's price at the offers of Shop_TestShield in TestMarket is refused: other/prices has one there",
          );
        made.push(r.where.item);
      };
      assert.equal(priceGameShop(shop, add as never), 1);
      assert.deepEqual(made, ["Shop_TestBombs"], "the refused one alone stays the game's");
    },

  "a game shop's file: its map with its age, its keeper's placement, one goods a placement; a talk's fields refused": (
    _game: FakeGame,
    assert,
  ) => {
    const shop = (o: object) =>
      readShopFile("s.json", {
        format: "flame.shop/2",
        id: "s",
        name: "S",
        way: "game",
        map: "TestMarket_Child",
        ...o,
      } as unknown as Json);
    assert.deepEqual(shop({ giver: "0x00a1b2c3d4e5f607" }).game, {
      map: "TestMarket_Child",
      giver: "0x00a1b2c3d4e5f607",
      offers: [],
    });
    assert.deepEqual(shop({}).offers, [], "a game shop has no sale of ours");
    assert.throws(() => shop({ map: "TestMarket" }), /s\.json at map/, "the map with its age");
    assert.throws(() => shop({ greeting: "Hi" }), /s\.json at greeting: is a talk's/);
    assert.throws(
      () =>
        shop({
          offers: [
            { goods: "Shop_A", placement: "0x1" },
            { goods: "Shop_B", placement: "0x1" },
          ],
        }),
      /offers\[1\]\.placement: is offer 0's too/,
    );
    assert.throws(() => shop({ offers: [{ item: "Item_A", price: 1 }] }), /offers\[0\]\.goods: wants the game's goods/);
    assert.throws(
      () => shop({ offers: [{ goods: "Shop_A", stock: 1 }] }),
      /offers\[0\]: has no field "stock"/,
      "stock and presence: not yet (a game placement's Presence)",
    );
    // (the file of an offer's placement: static unless it says dynamic)
    assert.deepEqual(shop({ offers: [{ goods: "Shop_A", placement: "0x1", layer: "dynamic" }] }).game?.offers, [
      { goods: "Shop_A", placement: "0x1", layer: "dynamic" },
    ]);
    assert.throws(
      () => shop({ offers: [{ goods: "Shop_A", placement: "0x1", layer: "both" }] }),
      /offers\[0\]\.layer: "both" is not a map's file of placements/,
    );
    assert.throws(
      () => shop({ offers: [{ goods: "Shop_A", layer: "static" }] }),
      /offers\[0\]\.layer: is the file of the offer's placement: it has none/,
    );
    // (version 1 reads as it did; a giver is a game shop's alone)
    assert.equal(
      readShopFile("s.json", {
        format: "flame.shop/1",
        id: "s",
        name: "S",
        keeper: "smith",
        offers: [{ item: "Item_DekuNut", price: 5 }],
      } as unknown as Json).way,
      "talk",
    );
    assert.throws(
      () =>
        readShopFile("s.json", {
          format: "flame.shop/2",
          id: "s",
          name: "S",
          keeper: "smith",
          giver: "0x1",
          offers: [{ item: "Item_DekuNut", price: 5 }],
        } as unknown as Json),
      /at giver: is a game shop's/,
    );
  },
} satisfies Tests;
