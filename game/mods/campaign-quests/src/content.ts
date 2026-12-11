// The quests' content module: the campaign's data/quests read (each step's NPC and items checked against the
// campaign's), and each quest whose steps have their `log` declared a challenge of the game's quest log (declare.ts).

import * as log from "longshot/log";

import { MODS } from "../vendor/@longshot/campaign-lib@0.1.0/dist/data/mods.js";
import { inGame, there } from "../vendor/@longshot/campaign-lib@0.1.0/dist/data/siblings.js";
import { anchoredAtData } from "../vendor/@longshot/campaign-lib@0.1.0/dist/data/read.js";
import { readItems } from "../vendor/@longshot/campaign-lib@0.1.0/dist/items/catalog.js";
import { readSeeks } from "../vendor/@longshot/campaign-lib@0.1.0/dist/minigames/seek.js";
import { readNpcs, readTakenNpcs } from "../vendor/@longshot/campaign-lib@0.1.0/dist/npcs/catalog.js";
import { readQuests } from "../vendor/@longshot/campaign-lib@0.1.0/dist/quests/catalog.js";
import { readCarriables } from "../vendor/@longshot/campaign-lib@0.1.0/dist/quests/carriable.js";
import { declareChallenges } from "./declare.ts";

anchoredAtData();
// (each sibling is optional: what is off without it is said once here, and a quest that asks for it is refused by name
// as it is read. No items mod: the campaign's items are not read; no NPCs mod: nor its new NPCs (their "look"), while
// the characters of the game's it takes (their "takes") are: a step done with one talks through the dialogs mod)
const items = there(MODS.items, "a step that takes or gives an item of the campaign's") ? readItems() : [];
const npcs = there(MODS.npcs, "a step done with a new NPC of the campaign's")
  ? readNpcs({ seeks: inGame(MODS.minigames) ? readSeeks() : [] })
  : readTakenNpcs();
there(MODS.maps, "a carriable (it lies in a map of the campaign's)");
const quests = readQuests({ items, npcs, carriables: readCarriables() });
const challenges = declareChallenges(quests);
log.info(`quests: ${quests.length} quests checked, ${Object.keys(challenges).length} in the quest log`);
