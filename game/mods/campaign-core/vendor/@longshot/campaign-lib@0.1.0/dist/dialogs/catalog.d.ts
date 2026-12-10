import type { Npc } from "../npcs/npc.js";
import { type Dialog } from "./dialog.js";
/** Where the dialogs are: each NPC's folder (`dialog.json` beside its `npc.json`), as this mod reads it (`dataDir`: read
 *  when called, once a submod has said it is anchored at the data folder). */
export declare const dialogsDir: () => string;
/** A quest as the dialogs check it: its id and each step's id and NPC (the quests' own reader makes them: the campaign
 *  hands its quests over). */
export type QuestSteps = {
    readonly id: string;
    readonly steps: readonly {
        readonly id: string;
        readonly npc: string | null;
    }[];
};
/** What the dialogs are checked against: the NPCs and the quests' steps; and, when given (the dialogs submod gives
 *  them; a reader that has not read the items checks none), the campaign's items: each item a dialog names in lower
 *  case is one of their tiers. */
type Known = {
    readonly npcs: readonly Npc[];
    readonly quests: readonly QuestSteps[];
    readonly items?: readonly {
        readonly tiers: readonly {
            readonly id: string;
        }[];
    }[];
};
/** The campaign's dialogs, read and checked. `read`, `exists` and `list` are the campaign's files (a test hands its
 *  own: a dialog of its words, with no campaign to list). */
export declare function readDialogs(known: Known, read?: (file: string) => string, exists?: (file: string) => boolean, list?: (dir: string) => readonly string[]): Dialog[];
/** `readDialogs`, a frame between its dialogs (the runtime's start). */
export declare function readDialogsSpread(known: Known, read: (file: string) => string, pause: () => Promise<void>): Promise<Dialog[]>;
export {};
