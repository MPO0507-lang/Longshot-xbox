import type { Localized } from "../data/read.js";
import type { Shop } from "./shop.js";
/** Offers a question names (its fourth answer goes on, or says no). */
export declare const PAGE = 3;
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
export type Sale = {
    readonly s: number;
    readonly shop: Shop;
    readonly offers: readonly SaleOffer[];
};
/** The shops submod: it declares the sale flags (declareSaleFlags) and keeps them in play; the keeper's talk, made by
 *  the dialogs, names them by its id. */
export declare const SHOPS_MOD: "system/campaign-shops";
/** A sale flag as another mod's content names it (`system/campaign-shops:Hide0n1`). */
export declare const saleFlag: (id: string) => string;
export declare const saleNames: {
    /** Kept set by the runtime while offer `k` is sold out or not on the shelf: its answer is hidden. */
    hide: (s: number, k: number) => string;
    /** Set by the talk once offer `k` is paid for and the keeper has thanked Link: the runtime gives it. */
    bought: (s: number, k: number) => string;
};
/** The sale flags of every offer of every shop (`shops` in the campaign's order), declared by the shops submod's
 *  content: the talk hides an offer by its hide flag and sets its bought flag once paid for. */
export declare function declareSaleFlags(shops: readonly Shop[]): number;
