import { offerItem, tierOf } from "../items/catalog.js";
export { offerItem, tierOf };
import type { Item } from "../items/item.js";
import type { Localized } from "../data/read.js";
import { type Offer, type Shop } from "./shop.js";
import type { Sale } from "./sale.js";
/** The folder of the campaign's shops, in its data folder (`dataDir(SHOPS)` reads it). */
export declare const SHOPS = "shops";
/** The shops, read and checked against the campaign's items (`read` a file's text: `files.textSync` in the content
 *  stage). */
export declare function readShops(items: readonly Item[], read?: (file: string) => string): Shop[];
/** A tier of the campaign's items by its id. */
/** The campaign flag that counts an offer's purchases (an offer with a stock): its id, without the `:`. */
export declare const soldFlag: (shop: Shop, k: number) => string;
/** What a keeper calls an offer: its own name, a tier's name, else the game's name made readable (`Item_DekuNut`:
 *  "Deku Nut"). */
export declare function offerName(items: readonly Item[], o: Offer): Localized;
/** A keeper's shop as its talk sells it (`s`: its place among the campaign's shops). */
export declare function saleOf(items: readonly Item[], shops: readonly Shop[], s: number): Sale;
