// Modelling the game (the campaign's AGENTS.md): the items structure saying one of the game's own items as it is. The
// rest of the campaign's models are its own tests' (test/model.test.ts at the campaign's root).

import type { FakeGame, Tests } from "longshot/testing";

import biggoronSword from "./model/item/biggoron-sword.json" with { type: "json" };
import fairyKidMask from "./model/item/fairy-kid-mask.json" with { type: "json" };
import princessMask from "./model/item/princess-mask.json" with { type: "json" };
import type { Json } from "../vendor/@longshot/campaign-lib@0.1.0/dist/data/read.js";
import { readItemFile } from "../vendor/@longshot/campaign-lib@0.1.0/dist/items/item.js";
import { blocked, tierOf } from "../src/runtime.ts";
import { checkCatalog } from "../vendor/@longshot/campaign-lib@0.1.0/dist/items/item.js";
import { givenBy } from "../src/amiibo.ts";
import { own } from "../vendor/@longshot/campaign-lib@0.1.0/dist/items/catalog.js";
import { holdsOrBetter } from "../vendor/@longshot/campaign-lib@0.1.0/dist/items/purse.js";
import { inCampaign, started } from "./campaign.ts";

const item = () => readItemFile("test/model/item/biggoron-sword.json", biggoronSword as Json);

export default inCampaign({
  "item: the Biggoron's Sword, the Giant's Knife traded up for the Claim Check": async (game: FakeGame, assert) => {
    const it = item();
    assert.deepEqual(
      it.tiers.map((t) => t.game),
      ["Item_Sword_Giant", "Item_Sword_Biggoron"],
      "the game's own items",
    );
    await game.start();
    await started(game);
    game.enterMap("test-field");
    game.setPlayer({ rupees: 0 });
    game.setHeld("Item_Sword_Giant", 1);
    await game.frames(2);
    assert.equal(tierOf(it), 0, "Link has the knife");
    assert.equal(blocked(it, 1), "needs 1 Item_ClaimCheck (has 0)");
    game.setHeld("Item_ClaimCheck", 1);
    await game.frames(2);
    assert.equal(blocked(it, 1), null, "the Claim Check is all the sword takes (the upgrade itself: items.test.ts)");
    // (traded up, the knife is gone: a talk's or a seek's `has` of the knife holds on with the sword, not the other way)
    const [knife, sword] = it.tiers.map((t) => t.id);
    game.setHeld("Item_Sword_Giant", 0);
    game.setHeld("Item_Sword_Biggoron", 1);
    await game.frames(2);
    assert.deepEqual(
      [holdsOrBetter([it], knife), holdsOrBetter([it], sword)],
      [1, 1],
      "the sword counts as the knife or better",
    );
    game.setHeld("Item_Sword_Giant", 1);
    game.setHeld("Item_Sword_Biggoron", 0);
    await game.frames(2);
    assert.deepEqual([holdsOrBetter([it], knife), holdsOrBetter([it], sword)], [1, 0], "the knife is not the sword");
    assert.equal(holdsOrBetter([it], "Item_ClaimCheck"), 1, "the game's item by name, as it is");
  },

  "item: the game's amiibo masks, the Fairy-Kid Mask for a Link figure and the Princess Mask for a Zelda one": (
    _game: FakeGame,
    assert,
  ) => {
    const masks = [
      readItemFile("test/model/item/fairy-kid-mask.json", fairyKidMask as Json),
      readItemFile("test/model/item/princess-mask.json", princessMask as Json),
    ];
    checkCatalog(masks.map((item) => ({ file: `test/model/item/${item.id}.json`, item })));
    // (figures' models as the amiibo lists write them: Link - Ocarina of Time, Toon Link, Zelda, Sheik (Zelda's character))
    const gives = (id: string) => {
      const got = givenBy(masks, id.slice(0, 8));
      return got && own(got.item.tiers[0]);
    };
    assert.deepEqual(
      ["01000000034b0902", "0100010000160002", "0101000003560902", "0101010000170002", "1f02000000280002"].map(gives),
      [
        "Armor_Child_Mask_Amiibo0",
        "Armor_Child_Mask_Amiibo0",
        "Armor_Child_Mask_Amiibo1",
        "Armor_Child_Mask_Amiibo1",
        undefined,
      ],
      "each figure its mask, the game's own (given as the Tux Mask is: items.test.ts)",
    );
  },
}) satisfies Tests;
