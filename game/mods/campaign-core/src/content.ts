// The campaign's content module, run once at the game's start over the campaign's data (data/: each asset a folder of
// its own, its JSON beside its files): it declares nothing (each system's content part is its submod's, mods/), it
// checks the systems against each other (the NPCs against the shops, minigames and seeks; the scenes against the NPCs
// and maps) and says what the campaign has. Each system is optional: the checks run for the ones that are in the game.

import { anchoredAtData } from "../vendor/@longshot/campaign-lib@0.1.0/dist/data/read.js";
import * as log from "longshot/log";

import { readItems } from "../vendor/@longshot/campaign-lib@0.1.0/dist/items/catalog.js";
import { readShops } from "../vendor/@longshot/campaign-lib@0.1.0/dist/shops/catalog.js";
import { readMinigames } from "../vendor/@longshot/campaign-lib@0.1.0/dist/minigames/catalog.js";
import { checkSeeks, readNpcs, readTakenNpcs } from "../vendor/@longshot/campaign-lib@0.1.0/dist/npcs/catalog.js";
import { readSeeks } from "../vendor/@longshot/campaign-lib@0.1.0/dist/minigames/seek.js";
import { readQuests } from "../vendor/@longshot/campaign-lib@0.1.0/dist/quests/catalog.js";
import { logged } from "../vendor/@longshot/campaign-lib@0.1.0/dist/quests/challenge.js";
import { MODS } from "../vendor/@longshot/campaign-lib@0.1.0/dist/data/mods.js";
import { inGame, there } from "../vendor/@longshot/campaign-lib@0.1.0/dist/data/siblings.js";
import { laidIn, readMaps } from "../vendor/@longshot/campaign-lib@0.1.0/dist/maps/read.js";
import { readScenes } from "../vendor/@longshot/campaign-lib@0.1.0/dist/scenes/scene.js";

anchoredAtData();

// (each system is an optional mod: its data is read, and checked against the others', only when it is in the game. What
// is not checked without it is said once; a file that asks for a missing system is refused by its own reader)
const has = (id: string, what: string): boolean => there(id, `the cross-check of ${what}`);
const items = has(MODS.items, "the items") ? readItems() : [];
const shops = has(MODS.shops, "the shops") ? readShops(items) : [];
// (the minigames are played by the minigames submod, game/mods/campaign-minigames: read here for the NPCs' checks)
const minigames = has(MODS.minigames, "the minigames and seeks") ? readMinigames(items) : [];
const seeks = inGame(MODS.minigames) ? readSeeks() : [];
// (the NPCs are made by the NPCs submod, game/mods/campaign-npcs: read here for the quests and scenes, and checked against the
// shops and minigames their talks name, where those are there)
// (a character of the game's taken, `takes`, talks through the dialogs mod and does a quest's step with or without the
// NPCs mod: without it, those are read and checked here all the same, one NPC a schedule file)
const npcs = has(MODS.npcs, "the NPCs")
  ? readNpcs({ ...(inGame(MODS.shops) ? { shops } : {}), ...(inGame(MODS.minigames) ? { minigames } : {}), seeks })
  : inGame(MODS.dialogs) || inGame(MODS.quests)
    ? readTakenNpcs()
    : [];
if (inGame(MODS.npcs)) checkSeeks(seeks, npcs);
// (the quests' challenges are made by the quests submod, game/mods/campaign-quests: read here for the count)
const quests = has(MODS.quests, "the quests") ? readQuests({ items, npcs }) : [];
// (the pickups are made by the pickups submod, game/mods/campaign-pickups; the maps by the maps submod, game/mods/campaign-maps; the scenes played
// by the scenes submod, game/mods/campaign-scenes: read here for the scenes' checks, their NPCs and maps the campaign's)
const { pickups, shops: shelves } = laidIn();
const maps = has(MODS.maps, "the maps") ? readMaps(pickups, shelves) : [];
const scenes = has(MODS.scenes, "the scenes")
  ? readScenes(undefined, {
      ...(inGame(MODS.npcs) ? { npcs: npcs.map((n) => n.id) } : {}),
      ...(inGame(MODS.maps) ? { maps: maps.map((m) => m.data.id) } : {}),
    })
  : [];
log.info(
  `campaign: ${items.length} items read; ${shops.length} shops, ${minigames.length} minigames checked; ${npcs.length} NPCs checked (${npcs.filter((n) => n.takes).length} of the game's taken); ${quests.length} quests checked, ${quests.filter(logged).length} in the quest log; ${maps.length} maps, ${pickups.length} pickups read; ${scenes.length} scenes checked`,
);
