// The shops' content module: every offer's sale flags (its hide and bought flags), which the keepers' talks name by
// this mod's id, declared at the game's start; and the goods a game shop sets out in place of the game's (`way:
// "game"`, an offer's `placement`), each a placement patch of its map: only what the file states.

import { patch } from "longshot/content";
import * as log from "longshot/log";

import { anchoredAtData } from "../vendor/@longshot/campaign-lib@0.1.0/dist/data/read.js";
import { there } from "../vendor/@longshot/campaign-lib@0.1.0/dist/data/siblings.js";
import { ITEMS_MOD, readItems } from "../vendor/@longshot/campaign-lib@0.1.0/dist/items/catalog.js";
import { readShops } from "../vendor/@longshot/campaign-lib@0.1.0/dist/shops/catalog.js";
import { TIERS } from "./off.ts";
import { declareSaleFlags } from "../vendor/@longshot/campaign-lib@0.1.0/dist/shops/sale.js";
import { goodsPatches } from "../vendor/@longshot/campaign-lib@0.1.0/dist/shops/shop.js";

anchoredAtData();
// (the campaign's items are read for the offers of a tier: with no items mod in the game no tier is made, so none is
// read, and an offer of one is refused by name)
const shops = readShops(there(ITEMS_MOD, TIERS) ? readItems() : []);
const goods = goodsPatches(shops);
for (const p of goods) patch(p);
log.info(
  `Mapmaking toolbox: Shops: ${shops.length} shops, ${declareSaleFlags(shops)} sale flags${goods.length ? `, goods set out in ${goods.reduce((n, p) => n + p.placements.length, 0)} of the game's places` : ""}`,
);
