// A keeper's sale, as the shops' data makes it: its offers a page at a time, and the campaign flags (the shops submod's,
// `system/campaign-shops:<id>`) its talk and the shops' runtime share: an offer hidden, bought. The talk's
// flow itself is game/mods/campaign-dialogs/src/sale.ts (the dialogs').
import { flag } from "longshot/content";
import { MODS } from "../data/mods.js";
/** Offers a question names (its fourth answer goes on, or says no). */
export const PAGE = 3;
/** The shops submod: it declares the sale flags (declareSaleFlags) and keeps them in play; the keeper's talk, made by
 *  the dialogs, names them by its id. */
export const SHOPS_MOD = MODS.shops;
/** A sale flag as another mod's content names it (`system/campaign-shops:Hide0n1`). */
export const saleFlag = (id) => `${SHOPS_MOD}:${id}`;
export const saleNames = {
    /** Kept set by the runtime while offer `k` is sold out or not on the shelf: its answer is hidden. */
    hide: (s, k) => `Hide${s}n${k}`,
    /** Set by the talk once offer `k` is paid for and the keeper has thanked Link: the runtime gives it. */
    bought: (s, k) => `Bought${s}n${k}`,
};
/** The sale flags of every offer of every shop (`shops` in the campaign's order), declared by the shops submod's
 *  content: the talk hides an offer by its hide flag and sets its bought flag once paid for. */
export function declareSaleFlags(shops) {
    let n = 0;
    shops.forEach((shop, s) => shop.offers.forEach((_, k) => {
        flag({ id: saleNames.hide(s, k), kind: "bool" });
        flag({ id: saleNames.bought(s, k), kind: "bool" });
        n += 2;
    }));
    return n;
}
