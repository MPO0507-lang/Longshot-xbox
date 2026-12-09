// The battles' content module: each enemy of the campaign's data/enemies a copy of its game enemy with its own life
// (declare.ts), named by this mod (`:<GameId>`: the package's battles/catalog.ts's spawnType), the encounters checked against them.

import * as log from "longshot/log";

import { anchoredAtData } from "../vendor/@longshot/campaign-lib@0.1.0/dist/data/read.js";
import { readBattles } from "../vendor/@longshot/campaign-lib@0.1.0/dist/battles/catalog.js";
import { readItems } from "../vendor/@longshot/campaign-lib@0.1.0/dist/items/catalog.js";
import { declareEnemies } from "./declare.ts";

anchoredAtData();
// (the campaign's items too: an encounter's prize is one of their tiers, or an item of the game's)
const { enemies, encounters } = readBattles(undefined, readItems());
const foes = declareEnemies(enemies);
log.info(`Mapmaking toolbox: Battles: ${Object.keys(foes).length} enemies made, ${encounters.length} encounters checked`);
