// The shops' content module: every offer's sale flags (its hide and bought flags), which the keepers' talks name by
// this mod's id, declared at the game's start.

import * as log from "longshot/log";

import { anchoredAtData } from "../vendor/@longshot/campaign-lib@0.1.0/dist/data/read.js";
import { readItems } from "../vendor/@longshot/campaign-lib@0.1.0/dist/items/catalog.js";
import { readShops } from "../vendor/@longshot/campaign-lib@0.1.0/dist/shops/catalog.js";
import { declareSaleFlags } from "../vendor/@longshot/campaign-lib@0.1.0/dist/shops/sale.js";

anchoredAtData();
const shops = readShops(readItems());
log.info(`Mapmaking toolbox: Shops: ${shops.length} shops, ${declareSaleFlags(shops)} sale flags`);
