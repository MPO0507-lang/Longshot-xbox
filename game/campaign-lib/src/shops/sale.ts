// A keeper's sale, as the shops' data makes it: its offers a page at a time, and the campaign flags (the shops submod's,
// `system/campaign-shops:<id>`) its talk and the shops' runtime share: an offer hidden, bought. The talk's
// flow itself is game/mods/campaign-dialogs/src/sale.ts (the dialogs').

import { flag } from "longshot/content";

import type { Localized } from "../data/read.ts";
import type { SaleLine, Shop } from "./shop.ts";
import { MODS } from "../data/mods.ts";

/** What a keeper says in its sale when its shop's data gives no line of its own (a shop's `lines`, shop.ts): the
 *  built-in words, in English and French. `{item}` and `{price}`: the offer's name and its price. */
export const DEFAULT_LINES: { readonly [line in SaleLine]: Localized } = {
  ask: { en: "What will it be?", fr: "Qu'est-ce qui te ferait plaisir ?" },
  more: { en: "Something else", fr: "Autre chose" },
  nothing: { en: "Nothing", fr: "Rien" },
  price: { en: "{item}: {price} rupees. Buy it?", fr: "{item} : {price} rubis. Tu le prends ?" },
  yes: { en: "Buy", fr: "Acheter" },
  no: { en: "Don't buy", fr: "Ne pas acheter" },
  thanks: { en: "Thank you!", fr: "Merci !" },
  declined: { en: "Maybe next time.", fr: "Une autre fois, peut-être." },
  short: { en: "You don't have enough rupees!", fr: "Tu n'as pas assez de rubis !" },
  full: { en: "You can't carry any more of that.", fr: "Tu ne peux pas en porter plus." },
  bye: { en: "Come again!", fr: "Reviens quand tu veux !" },
};

/** A keeper's lines in its sale: its shop's own, the built-in for each it does not give. */
export const saleLines = (shop: Shop): { readonly [line in SaleLine]: Localized } => ({ ...DEFAULT_LINES, ...shop.lines });

/** The languages a sale is said in: English first (the one the others fall back to), then every other language one of
 *  its texts is written in (its lines, its greeting, its offers' names), in the order they come. Each text of the
 *  sale is made in all of them, a text not written in one said in English there. */
export function saleLanguages(texts: readonly (Localized | undefined)[]): string[] {
  const out = ["en"];
  for (const t of texts) {
    if (t === undefined || typeof t === "string") continue;
    for (const lang of Object.keys(t)) if (!out.includes(lang)) out.push(lang);
  }
  return out;
}
/** Offers a question names (its fourth answer goes on, or says no). */
export const PAGE = 3;

/** One offer as the talk says it. */
export type SaleOffer = {
  /** What the keeper calls it. */
  readonly name: Localized;
  /** The game's name of the item, for the pouch's check; `null` for a tier of the campaign's (no check: a tier is
   *  given whole). */
  readonly gameItem: string | null;
  readonly price: number;
  readonly count: number;
};

/** A keeper's shop as its talk sells it: `s`, the shop's place among the campaign's (its flags' number). */
export type Sale = { readonly s: number; readonly shop: Shop; readonly offers: readonly SaleOffer[] };

/** The shops submod: it declares the sale flags (declareSaleFlags) and keeps them in play; the keeper's talk, made by
 *  the dialogs, names them by its id. */
export const SHOPS_MOD = MODS.shops;

/** A sale flag as another mod's content names it (`system/campaign-shops:Hide0n1`). */
export const saleFlag = (id: string): string => `${SHOPS_MOD}:${id}`;

export const saleNames = {
  /** Kept set by the runtime while offer `k` is sold out or not on the shelf: its answer is hidden. */
  hide: (s: number, k: number): string => `Hide${s}n${k}`,
  /** Set by the talk once offer `k` is paid for and the keeper has thanked Link: the runtime gives it. */
  bought: (s: number, k: number): string => `Bought${s}n${k}`,
};

/** The sale flags of every offer of every shop (`shops` in the campaign's order), declared by the shops submod's
 *  content: the talk hides an offer by its hide flag and sets its bought flag once paid for. */
export function declareSaleFlags(shops: readonly Shop[]): number {
  let n = 0;
  // (a game shop has no sale of ours: its offers are the game's, changed in place)
  shops.forEach((shop, s) =>
    shop.offers.forEach((_, k) => {
      flag({ id: saleNames.hide(s, k), kind: "bool" });
      flag({ id: saleNames.bought(s, k), kind: "bool" });
      n += 2;
    }),
  );
  return n;
}
