// A keeper's sale in its talk (src/sale.ts) says its shop's own lines: the words are the shop's data (a shop's
// `lines`, game/mods/campaign-shops/docs/shop.md), each in the campaign's languages, the shops' built-in line for each it does not
// give. None is written in the dialogs' code. Game-free: the ops and labels `saleOps` makes of a made-up shop.

import type { FakeGame, Tests } from "longshot/testing";

import type { Json, Localized } from "../vendor/@longshot/campaign-lib@0.1.0/dist/data/read.js";
import { readShopFile } from "../vendor/@longshot/campaign-lib@0.1.0/dist/shops/shop.js";
import { saleOf } from "../vendor/@longshot/campaign-lib@0.1.0/dist/shops/catalog.js";
import { type Labels, saleOps } from "../src/sale.ts";

const STALL = {
  format: "flame.shop/1",
  id: "stall",
  name: "Stall",
  keeper: "keeper",
  offers: [{ item: "Item_DekuNut", name: { en: "Deku Nuts", de: "Deku-Nüsse" }, count: 5, price: 15 }],
};

/** The sale's labels by what they are (`shop_stall_<what>`), and its answers' texts in the order they were asked. */
function made(over: object): { labels: Labels; answers: Localized[] } {
  const shop = readShopFile("data/shops/stall/shop.json", { ...STALL, ...over } as unknown as Json);
  const labels: Labels = {};
  const answers: Localized[] = [];
  saleOps(saleOf([], [shop], 0), "EventFlowMsg/Test_Talk", labels, (texts) => {
    answers.push(...texts);
    return answers.length - texts.length;
  });
  return { labels, answers };
}

export default {
  "a keeper says its shop's own lines, in every language the shop writes: the price's with the offer's name and price in":
    (_game: FakeGame, assert) => {
      const { labels, answers } = made({
        lines: {
          ask: { en: "What do you need?", de: "Was brauchst du?" },
          price: { en: "{price} rupees for {item}. Deal?", de: "{price} Rubine für {item}. Abgemacht?" },
          yes: { en: "Deal", de: "Abgemacht" },
          thanks: "Much obliged.",
        },
      });
      assert.equal((labels.shop_stall_ask_0 as { [l: string]: string }).en, "What do you need?");
      assert.equal((labels.shop_stall_ask_0 as { [l: string]: string }).de, "Was brauchst du?");
      assert.deepEqual(
        labels.shop_stall_price_0,
        {
          en: "15 rupees for Deku Nuts x5. Deal?",
          de: "15 Rubine für Deku-Nüsse x5. Abgemacht?",
          fr: "15 rupees for Deku Nuts x5. Deal?",
        },
        "its own price line, the offer's name in each language; a language it does not write falls back to English",
      );
      assert.equal(
        (labels.shop_stall_thanks as { [l: string]: string }).de,
        "Much obliged.",
        "a line written once is said so in every language",
      );
      assert.equal(
        (labels.shop_stall_bye as { [l: string]: string }).fr,
        "Reviens quand tu veux !",
        "a line it does not give: the built-in one",
      );
      assert.deepEqual(
        answers.map((a) => (a as { [l: string]: string }).de),
        ["Abgemacht", "Don't buy", "Deku-Nüsse x5", "Nothing"],
        "the answers: its own yes, the built-in no and nothing (English where German is not written), the offer",
      );
    },

  "a shop that gives no line says the built-in ones, in English and French": (_game: FakeGame, assert) => {
    const { labels, answers } = made({
      offers: [{ item: "Item_DekuNut", name: { en: "Deku Nuts", fr: "Noix Mojo" }, count: 5, price: 15 }],
    });
    assert.deepEqual(labels.shop_stall_ask_0, { en: "What will it be?", fr: "Qu'est-ce qui te ferait plaisir ?" });
    assert.deepEqual(labels.shop_stall_price_0, {
      en: "Deku Nuts x5: 15 rupees. Buy it?",
      fr: "Noix Mojo x5 : 15 rubis. Tu le prends ?",
    });
    assert.deepEqual(labels.shop_stall_thanks, { en: "Thank you!", fr: "Merci !" });
    assert.deepEqual(labels.shop_stall_declined, { en: "Maybe next time.", fr: "Une autre fois, peut-être." });
    assert.deepEqual(labels.shop_stall_short, {
      en: "You don't have enough rupees!",
      fr: "Tu n'as pas assez de rubis !",
    });
    assert.deepEqual(labels.shop_stall_full, {
      en: "You can't carry any more of that.",
      fr: "Tu ne peux pas en porter plus.",
    });
    assert.deepEqual(labels.shop_stall_bye, { en: "Come again!", fr: "Reviens quand tu veux !" });
    assert.deepEqual(answers, [
      { en: "Buy", fr: "Acheter" },
      { en: "Don't buy", fr: "Ne pas acheter" },
      { en: "Deku Nuts x5", fr: "Noix Mojo x5" },
      { en: "Nothing", fr: "Rien" },
    ]);
  },
} satisfies Tests;
