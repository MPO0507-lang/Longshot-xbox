import { At } from "../data/read.js";
import type { Item } from "../items/item.js";
import { type Encounter } from "./encounter.js";
import { type Enemy, type TakenEnemy } from "./enemy.js";
import { type Bones } from "./bones.js";
/** The battles' folders of the campaign's data (`dataDir(ENEMIES)`: `data/enemies` from the campaign). */
export declare const ENEMIES = "enemies";
export declare const ENCOUNTERS = "encounters";
/** The battles submod's id (its export: nothing yet; its content: the enemies' copies). */
export declare const BATTLES_MOD: "system/campaign-battles";
/** The campaign's enemies (`enemies`: its own and its copies), the game's enemies it takes (`taken`: changed in place),
 *  and its encounters. */
type Battles = {
    enemies: Enemy[];
    encounters: Encounter[];
    taken: TakenEnemy[];
};
/** An enemy's moves and cues against its body's clips (its `bones` file, read): a `clip` step's clip is one of them
 *  (or its rig's, which this does not read), a wait's mark and a cue's mark are marks of the clip they are about, and
 *  no move waits for the end of a clip that loops. Each of these would otherwise pass in play without a word: the clip
 *  not played, the wait over at once (or never), the cue never heard. `at` is the enemy's file. */
export declare function checkClips(e: Enemy, bones: Bones, at: At): void;
/** The campaign's enemies and encounters, read and checked together. With the campaign's `items` (read by the caller),
 *  each prize's item is checked too (`checkPrizes`). */
export declare function readBattles(read?: (file: string) => string, items?: readonly Item[]): Battles;
/** `readBattles`, a frame between its files (the runtime's start). */
export declare function readBattlesSpread(read: (file: string) => string, pause: () => Promise<void>, items?: readonly Item[]): Promise<Battles>;
/** An encounter's prizes against the campaign's items: an item written as an id of the campaign's (lower case) is one
 *  of its tiers; any other name is taken as the game's. `at` is the encounter's file. */
export declare function checkPrizes(enc: Encounter, items: readonly Item[], at: At): void;
/** What a foe is spawned as: the game's enemy, or the campaign enemy's copy (`:<id>`, made by the content part). */
export declare const spawnType: (enemy: string) => string;
/** The campaign flag that counts an encounter's wins. */
export declare const wonFlag: (enc: Encounter) => string;
export {};
