// The items' content module: every tier of the campaign's data/items made an item of the game, at the game's start.

import * as log from "longshot/log";

import { anchoredAtData } from "../vendor/@longshot/campaign-lib@0.1.0/dist/data/read.js";
import { declareItems, readItems } from "./declare.ts";

anchoredAtData();
const items = readItems();
const made = declareItems(items);
log.info(`Mapmaking toolbox: Items: ${items.length} items, ${Object.keys(made).length} tiers made`);
