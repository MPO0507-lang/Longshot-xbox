// The mod without its siblings (README, "Works alone / with"): the flags and the items, which it reaches, and the
// maps and the dialogs, which reach it (a shelf is laid by the maps, a keeper's sale is a talk the dialogs make). Over
// small campaigns of the tests' own: test/fixture-talk (a talk shop of the game's items), test/fixture-tier (an offer
// of a campaign tier), test/fixture (a shelf).

import type { FakeGame, Tests } from "longshot/testing";

import { absent, beside, notHere } from "./absent.ts";

const ITEMS = "system/campaign-items";
const MAPS = "system/campaign-maps";
const DIALOGS = "system/campaign-dialogs";
const NO_FLAGS = "flags is not here: keeping the campaign's flags (each reads unset, none is set) is off";
const NO_ITEMS = "items is not here: an offer of a campaign tier is off";
const NO_DIALOGS =
  'dialogs is not here: selling in a keeper\'s talk (a "talk" shop is kept and has no one to sell through) is off';

const texts = (game: FakeGame) => game.logs.map((l) => l.text);

/** A campaign of the tests' played, a save loaded, the mod started; the nut stand's sale flags made as the game's list
 *  would hold them (the fake game has no flag list). */
async function played(game: FakeGame, fixture: string): Promise<void> {
  game.addMod(fixture);
  await game.start();
  for (let n = 0; n < 240 && !texts(game).some((l) => /^shops: started$/.test(l)); n++) await game.frames(1);
  game.loadSlot(0);
  game.enterMap("test-field");
  for (let k = 0; k < 2; k++) for (const f of ["Hide", "Bought"]) game.setFlag(`:${f}0n${k}`, 0);
  game.setHeld("Item_NutBag_Small", 1);
  await game.frames(15);
}

/** The keeper's talk sold offer `k` (it took the rupees and thanked Link: its bought flag). */
async function sold(game: FakeGame, k: number): Promise<void> {
  game.setFlag(`:Bought0n${k}`, 1);
  await game.frames(15);
}

const nuts = (game: FakeGame) => game.grants.filter((g) => g.item === "Item_DekuNut").map((g) => g.count);

export default {
  "truly alone (no flags, items, maps or dialogs mod): it starts with no fault, says each once, keeps a talk shop's flags and gives what is bought":
    async (game: FakeGame, assert) => {
      absent(game, "flags", "items", "maps", "dialogs");
      await played(game, "test/fixture-talk");
      assert.equal(game.content?.error ?? null, null, String(game.content?.error));
      assert.deepEqual(notHere(game).sort(), [NO_DIALOGS, NO_FLAGS, NO_ITEMS].sort());
      assert.ok(
        texts(game).includes(
          "shops: no flags mod: a purchase is not counted (an offer's stock never runs out); an offer that requires a campaign flag is never on the shelf",
        ),
        texts(game).join(" | "),
      );
      assert.deepEqual(
        [game.flag(":Hide0n0"), game.flag(":Hide0n1")],
        [0, 1],
        "the nuts offered; the arrows wait for a campaign flag nothing sets",
      );
      await sold(game, 0);
      assert.deepEqual(nuts(game), [5], "the game's own item, given by the game's own grant");
      assert.equal(game.flag(":Bought0n0"), 0);
      await sold(game, 0);
      assert.deepEqual(nuts(game), [5, 5], "a stock of one, not counted: sold again");
      assert.equal(game.flag(":Hide0n0"), 0, "never sold out");
      assert.deepEqual(game.faults, []);
      assert.deepEqual(
        texts(game).filter((l) => /fault|rror|no playthrough/.test(l)),
        [],
      );
    },

  "without the flags mod alone: the same shop, a purchase given and not counted, said once": async (
    game: FakeGame,
    assert,
  ) => {
    absent(game, "flags");
    beside(game, "items");
    game.fakeMod(DIALOGS);
    await played(game, "test/fixture-talk");
    assert.deepEqual(notHere(game), [NO_FLAGS]);
    await sold(game, 0);
    await sold(game, 0);
    assert.deepEqual(nuts(game), [5, 5]);
    assert.deepEqual(game.faults, []);
  },

  "with the flags mod, the stock of one is counted: sold out after one purchase": async (game: FakeGame, assert) => {
    beside(game, "flags");
    beside(game, "items");
    game.fakeMod(DIALOGS);
    await played(game, "test/fixture-talk");
    assert.deepEqual(notHere(game), []);
    await sold(game, 0);
    assert.deepEqual(nuts(game), [5]);
    assert.equal(game.flag(":Hide0n0"), 1, "sold out: its answer hidden");
    assert.deepEqual(game.faults, []);
  },

  "without the items mod an offer of a campaign tier is refused by name (a shop of the game's own items sells as ever: the first test)":
    async (game: FakeGame, assert) => {
      absent(game, "items");
      beside(game, "flags");
      game.addMod("test/fixture-tier");
      await game.start();
      await game.frames(30).catch(() => undefined);
      assert.match(
        String(game.content?.error),
        /shops\/smithy\/shop\.json at offers\[0\]\.item: asks for the tier "giants-knife" \(an offer of one of the game's own items, Item_DekuNut, needs no items mod\): the items mod \([a-z/.-]+items\) is not in this game/,
      );
      assert.deepEqual(notHere(game), [NO_ITEMS]);
    },

  "with the items mod there, the offer of a tier is read": async (game: FakeGame, assert) => {
    game.fakeMod(ITEMS);
    game.fakeMod(DIALOGS);
    beside(game, "flags");
    game.addMod("test/fixture-tier");
    await game.start();
    for (let n = 0; n < 240 && !texts(game).some((l) => /^shops: started$/.test(l)); n++) await game.frames(1);
    assert.equal(game.content?.error ?? null, null, String(game.content?.error));
    assert.deepEqual(notHere(game), []);
    assert.deepEqual(game.faults, []);
  },

  "without the maps mod a shelf shop is refused by name; with it, it is read": async (game: FakeGame, assert) => {
    absent(game, "maps");
    game.addMod("test/fixture");
    await game.start();
    await game.frames(30).catch(() => undefined);
    assert.match(
      String(game.content?.error),
      /shops\/goron-stall\/shop\.json at way: asks for a shelf laid out in a campaign map \(a "talk" shop, sold in its keeper's talk, needs no maps mod\): the maps mod \([a-z/.-]+maps\) is not in this game/,
    );
  },

  "with the maps mod there, the shelf is read and kept": async (game: FakeGame, assert) => {
    game.fakeMod(MAPS);
    beside(game, "flags");
    game.addMod("test/fixture");
    await game.start();
    for (let n = 0; n < 240 && !texts(game).some((l) => /^shops: started$/.test(l)); n++) await game.frames(1);
    assert.equal(game.content?.error ?? null, null, String(game.content?.error));
    assert.ok(texts(game).includes("shops: started"));
    assert.deepEqual(game.faults, []);
  },
} satisfies Tests;
