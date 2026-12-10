// The campaign's content module, run once at the game's start over the campaign's data (data/: each asset a folder of
// its own, its JSON beside its files): it declares nothing (each system's content part is its submod's, mods/), it
// checks the systems against each other (the NPCs against the shops, minigames and seeks; the scenes against the NPCs
// and maps) and says what the campaign has.

import { anchoredAtData } from "../vendor/@longshot/campaign-lib@0.1.0/dist/data/read.js";
import * as log from "longshot/log";

import { readItems } from "../vendor/@longshot/campaign-lib@0.1.0/dist/items/catalog.js";
import { readShops } from "../vendor/@longshot/campaign-lib@0.1.0/dist/shops/catalog.js";
import { readMinigames } from "../vendor/@longshot/campaign-lib@0.1.0/dist/minigames/catalog.js";
import { checkSeeks, readNpcs } from "../vendor/@longshot/campaign-lib@0.1.0/dist/npcs/catalog.js";
import { readSeeks } from "../vendor/@longshot/campaign-lib@0.1.0/dist/minigames/seek.js";
import { readQuests } from "../vendor/@longshot/campaign-lib@0.1.0/dist/quests/catalog.js";
import { logged } from "../vendor/@longshot/campaign-lib@0.1.0/dist/quests/challenge.js";
import { readMaps } from "../vendor/@longshot/campaign-lib@0.1.0/dist/maps/read.js";
import { readPickups } from "../vendor/@longshot/campaign-lib@0.1.0/dist/pickups/pickup.js";
import { readScenes } from "../vendor/@longshot/campaign-lib@0.1.0/dist/scenes/scene.js";

anchoredAtData();

const items = readItems();
const shops = readShops(items);
// (the minigames are played by the minigames submod, game/mods/campaign-minigames: read here for the NPCs' checks)
const minigames = readMinigames(items);
const seeks = readSeeks();
// (the NPCs are made by the NPCs submod, game/mods/campaign-npcs: read here for the quests and scenes, and checked against the
// shops and minigames their talks name)
const npcs = readNpcs({ shops, minigames, seeks });
checkSeeks(seeks, npcs);
// (the quests' challenges are made by the quests submod, game/mods/campaign-quests: read here for the count)
const quests = readQuests({ items, npcs });
// (the pickups are made by the pickups submod, game/mods/campaign-pickups; the maps by the maps submod, game/mods/campaign-maps; the scenes played
// by the scenes submod, game/mods/campaign-scenes: read here for the scenes' checks, their NPCs and maps the campaign's)
const pickups = readPickups();
const maps = readMaps(pickups, shops);
const scenes = readScenes(undefined, { npcs: npcs.map((n) => n.id), maps: maps.map((m) => m.data.id) });
log.info(`campaign: ${items.length} items read; ${shops.length} shops, ${minigames.length} minigames checked; ${npcs.length} NPCs checked; ${quests.length} quests checked, ${quests.filter(logged).length} in the quest log; ${maps.length} maps, ${pickups.length} pickups read; ${scenes.length} scenes checked`);
