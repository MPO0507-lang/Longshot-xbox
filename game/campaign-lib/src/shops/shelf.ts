// A shelf shop (`way: "shelf"`, game/mods/campaign-shops/docs/shop.md): the game's own shop, its keeper behind the counter and its goods
// set out on the shelf behind, laid in a campaign map's scene (an empty `shelf = "<shop>"` where the keeper stands,
// one `shelf = "<shop>/<k>"` where offer k's goods sit: the maps submod places them, game/campaign-lib/src/maps/read.ts) as
// the game's maps place their shops (Goron City's, the Kokiri Shop): the keeper linked to each of its goods
// (`ForSale`) and to the two anchors its talk walks to, each goods with its index in the keeper's list
// (`ShopItemIndex`) and its tag. Link talks to the keeper and the game's DisplayShop sells: the goods looked at one by
// one, each asked about, bought with the game's own checks and item get. What is the campaign's: each goods there only
// while its offer is on the shelf (its flag below, the placement's Presence), a sold-out board once its stock is gone,
// the offer's price (rules.prices), and its purchases counted with the playthrough (shops/src/runtime.ts).

import files from "../data/files.ts";

import { type Json, assetFiles, dataDir, parsed } from "../data/read.ts";
import { type Shop, readShopFile } from "./shop.ts";

/** The game's own pieces of a shop, by name. */
export const SHELF = {
  /** Where the keeper stands in its talk, a step out from its place (Goron City's: 0.25 m). */
  anchor: "AnchorAction1",
  /** Where Link is walked to before the keeper, as the game's shops have it (2 m out from the keeper). */
  stand: "DestinationAnchor",
  /** The game's "Sold out" board, set where a sold-out offer's goods were (the Kokiri Shop's). */
  soldOut: "Shop_Board_SoldOut",
} as const;

/** How far out the keeper's anchor and Link's stand are from the keeper (metres, along its facing): Goron City's. */
export const ANCHOR_OUT = 0.25;
export const STAND_OUT = 2.0;
/** A tag is set behind its goods and a little lower (Goron City's: 0.1 m back, 0.02 m down). */
export const TAG_BACK = 0.1;
export const TAG_DOWN = 0.02;

/** A shop's id as a flag's part: `goron-stall` is `GoronStall`. */
const part = (id: string): string => id.split("-").map((w) => w[0].toUpperCase() + w.slice(1)).join("");

/** The campaign flag offer `k`'s goods (and tag) are on the shelf by: kept by the shops' runtime while the offer is
 *  offered (its flags set, what carries it held, not sold out). */
export const shelfFlag = (shop: Shop, k: number): string => `OnShelf${part(shop.id)}${k}`;

/** The campaign flag the sold-out board of offer `k` (an offer with a stock) is there by. */
export const soldOutFlag = (shop: Shop, k: number): string => `SoldOut${part(shop.id)}${k}`;

/** Where an empty of a map's scene lays a shelf: its keeper (`goron-stall`) or offer k's goods (`goron-stall/0`). */
export type ShelfSpot = { readonly shop: string; readonly offer: number | null };

/** An empty's `shelf` property read: null when it is not a shelf's spot. */
export function shelfSpot(v: string): ShelfSpot | null {
  const m = /^([a-z][a-z0-9]*(?:-[a-z0-9]+)*)(?:\/(\d{1,2}))?$/.exec(v);
  if (!m) return null;
  return { shop: m[1], offer: m[2] === undefined ? null : Number(m[2]) };
}

/** The shelf shops of the campaign. */
export const shelves = (shops: readonly Shop[]): Shop[] => shops.filter((s) => s.way === "shelf");

/** The campaign's shops as the maps read them, to lay the shelves out (`read` a file's text: `files.textSync` in the
 *  content stage): read through the data API, not checked against the campaign's items (the shops' own content stage
 *  does that; the maps need only who stands where). */
export function readShopsForMaps(read: (file: string) => string = files.textSync): Shop[] {
  return assetFiles(files.list, dataDir("shops"), "shop").map((file) => readShopFile(file, parsed(file, read(file))));
}
