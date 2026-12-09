// The quests' content module: the campaign's data/quests read (each step's NPC and items checked against the
// campaign's), and each quest whose steps have their `log` declared a challenge of the game's quest log (declare.ts).

import * as log from "longshot/log";

import { anchoredAtData } from "../vendor/@longshot/campaign-lib@0.1.0/dist/data/read.js";
import { readItems } from "../vendor/@longshot/campaign-lib@0.1.0/dist/items/catalog.js";
import { readSeeks } from "../vendor/@longshot/campaign-lib@0.1.0/dist/minigames/seek.js";
import { readNpcs } from "../vendor/@longshot/campaign-lib@0.1.0/dist/npcs/catalog.js";
import { readQuests } from "../vendor/@longshot/campaign-lib@0.1.0/dist/quests/catalog.js";
import { readCarriables } from "../vendor/@longshot/campaign-lib@0.1.0/dist/quests/carriable.js";
import { declareChallenges } from "./declare.ts";

anchoredAtData();
const quests = readQuests({ items: readItems(), npcs: readNpcs({ seeks: readSeeks() }), carriables: readCarriables() });
const challenges = declareChallenges(quests);
log.info(`Mapmaking toolbox: Quests: ${quests.length} quests checked, ${Object.keys(challenges).length} in the quest log`);
