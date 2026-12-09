import type { Item } from "../items/item.js";
import type { Npc } from "../npcs/npc.js";
import type { Carriable } from "./carriable.js";
import { type Quest } from "./quest.js";
/** The quests' folder of the campaign's data (`dataDir(QUESTS)`: `data/quests` from the campaign). */
export declare const QUESTS = "quests";
/** The quests submod's id (its export: nothing; its content: the quests' challenges in the game's quest log). */
export declare const QUESTS_MOD: "system/campaign-quests";
/** The campaign's quests, read and checked. `read` and `list` are the campaign's files (a test hands its own). */
export declare function readQuests(known: {
    items: readonly Item[];
    npcs: readonly Npc[];
    carriables?: readonly Carriable[];
}, read?: (file: string) => string, list?: (dir: string) => readonly string[]): Quest[];
/** The campaign flag that keeps how many of a quest's steps are done. */
export declare const progressFlag: (q: Quest) => string;
