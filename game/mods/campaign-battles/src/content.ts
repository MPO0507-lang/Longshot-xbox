// The battles' content module: each enemy of the campaign's data/enemies a copy of its game enemy with its own life
// (declare.ts), named by this mod (`:<GameId>`: the package's battles/catalog.ts's spawnType), the encounters checked against them.

import * as log from "longshot/log";

import { MODS } from "../vendor/@longshot/campaign-lib@0.1.0/dist/data/mods.js";
import { there } from "../vendor/@longshot/campaign-lib@0.1.0/dist/data/siblings.js";
import { anchoredAtData } from "../vendor/@longshot/campaign-lib@0.1.0/dist/data/read.js";
import { readBattles } from "../vendor/@longshot/campaign-lib@0.1.0/dist/battles/catalog.js";
import { readItems } from "../vendor/@longshot/campaign-lib@0.1.0/dist/items/catalog.js";
import { declareEnemies, declareTaken } from "./declare.ts";

anchoredAtData();
// (the campaign's items too: an encounter's prize is one of their tiers, or an item of the game's. Each sibling is
// optional: what is off without it is said once here, and an encounter that asks for it is refused by name)
const items = there(MODS.items, "a prize that is an item of the campaign's") ? readItems() : [];
there(MODS.maps, "an encounter in a map of the campaign's");
const { enemies, encounters, taken } = readBattles(undefined, items);
const foes = declareEnemies(enemies);
log.info(`battles: ${Object.keys(foes).length} enemies made, ${encounters.length} encounters checked`);
// (the game's enemies taken: only the life a file states changes their actor, every one of it; attack and guard are
// the runtime's rules)
if (taken.length)
  log.info(
    `battles: ${taken.length} of the game's enemies taken, ${declareTaken(taken).length} given a life of the campaign's`,
  );
