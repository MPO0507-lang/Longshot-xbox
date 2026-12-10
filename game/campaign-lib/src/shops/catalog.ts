// The shops system's catalog: the campaign's data/shops, read through the data API, with each offer's item resolved
// against the campaign's items (a tier by its id) or taken as the game's (an item by its name).

import files from "../data/files.ts";

import { MODS } from "../data/mods.ts";
import { At, type Json, assetFiles, dataDir, parsed } from "../data/read.ts";
import { wants } from "../data/siblings.ts";
import { offerItem, own, tierOf } from "../items/catalog.ts";
export { offerItem, tierOf };
import type { Item } from "../items/item.ts";
import type { Localized } from "../data/read.ts";
import { type Offer, type Shop, readShopFile } from "./shop.ts";
import type { Sale } from "./sale.ts";

/** The folder of the campaign's shops, in its data folder (`dataDir(SHOPS)` reads it). */
export const SHOPS = "shops";

const shopFiles = (): string[] => assetFiles(files.list, dataDir(SHOPS), "shop");

/** The shops, read and checked against the campaign's items (`read` a file's text: `files.textSync` in the content
 *  stage). */
export function readShops(items: readonly Item[], read: (file: string) => string = files.textSync): Shop[] {
  return checked(shopFiles().map((file) => ({ file, shop: readShopFile(file, parsed(file, read(file))) })), items);
}

function checked(read: { file: string; shop: Shop }[], items: readonly Item[]): Shop[] {
  const ids = new Map<string, string>();
  for (const { file, shop } of read) {
    const other = ids.get(shop.id);
    if (other) new At(file).field("id").fail(`the id "${shop.id}" is ${other}'s too`);
    ids.set(shop.id, file);
    // (what a shop asks of another system mod: a shelf is laid out in a campaign map by the maps mod, an offer of a
    // tier is an item the items mod makes. Without that mod in the game the shop is refused by name, never read with
    // the offer dropped; a talk shop of the game's own items asks for neither)
    if (shop.way === "shelf") wants(new At(file).field("way"), MODS.maps, `a shelf laid out in a campaign map (a "talk" shop, sold in its keeper's talk, needs no maps mod)`);
    shop.offers.forEach((o, i) => {
      if (/^[a-z]/.test(o.item)) wants(new At(file).field("offers").index(i).field("item"), MODS.items, `the tier "${o.item}" (an offer of one of the game's own items, Item_DekuNut, needs no items mod)`);
      if (/^[a-z]/.test(o.item) && !tierOf(items, o.item)) new At(file).field("offers").index(i).field("item").fail(`"${o.item}" is no tier of the campaign's items`);
    });
  }
  return read.map((r) => r.shop);
}

/** The campaign flag that counts an offer's purchases (an offer with a stock): its id, without the `:`. */
export const soldFlag = (shop: Shop, k: number): string => `sold.${shop.id}.${k}`;

/** What a keeper calls an offer: its own name, a tier's name, else the game's name made readable (`Item_DekuNut`:
 *  "Deku Nut"). */
export function offerName(items: readonly Item[], o: Offer): Localized {
  return o.name ?? tierOf(items, o.item)?.name ?? o.item.replace(/^[A-Za-z]+_/, "").replace(/_/g, " ").replace(/([a-z])([A-Z])/g, "$1 $2");
}

/** A keeper's shop as its talk sells it (`s`: its place among the campaign's shops). */
export function saleOf(items: readonly Item[], shops: readonly Shop[], s: number): Sale {
  const shop = shops[s];
  return {
    s,
    shop,
    offers: shop.offers.map((o) => ({ name: offerName(items, o), gameItem: tierOf(items, o.item) ? null : o.item, price: o.price, count: o.count })),
  };
}
