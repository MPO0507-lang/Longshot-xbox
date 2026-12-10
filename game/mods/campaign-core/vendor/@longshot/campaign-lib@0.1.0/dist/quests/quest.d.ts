import { type Json, type Localized, type Versions } from "../data/read.js";
import { type Gift, itemName, readGift } from "../items/gift.js";
export { type Gift, itemName, readGift };
/** What a step asks for: flags set, items held (the game's by name, a campaign tier by id), rupees, and carriables
 *  brought (each put down by the step's NPC while the step is next: carriable.md). */
export type Needs = {
    readonly flags: readonly string[];
    readonly items: {
        readonly [item: string]: number;
    };
    readonly rupees: number;
    readonly brought: readonly string[];
};
/** What the game's quest log says once a step is done: what happened, and what to do next (the log's hint). */
export type Log = {
    readonly text: Localized;
    readonly next?: Localized;
};
export type Step = {
    readonly id: string;
    /** Who it is done with: an NPC of the campaign by its id, or the game's character by its name (a model); null: no one,
     *  it is done by itself as soon as all it needs is there (a web burnt: the flag its burning sets). */
    readonly npc: string | null;
    readonly needs: Needs;
    /** Whether the items and rupees it needs are taken (true) or only shown (false). */
    readonly takes: boolean;
    /** Flags that show the story has gone past it (a talk about a web, the web burnt already): once all are set while
     *  it is next, it is done with no talk (nothing taken; what it sets and gives still set and given). None: only its
     *  talk does it. */
    readonly past: readonly string[];
    readonly sets: readonly string[];
    readonly gives: readonly Gift[];
    /** Carriables handed to Link as it is done: each lies at his feet then (carriable.md). */
    readonly hands: readonly string[];
    /** Its entry in the game's quest log, once done; the last step's is the quest's, done. */
    readonly log?: Log;
};
export type Quest = {
    readonly id: string;
    readonly name: Localized;
    /** Where the game's quest log lists it: with the main story or the side events. */
    readonly kind: "main" | "side";
    /** Flags that must be set before its first step can be done. */
    readonly requires: readonly string[];
    readonly steps: readonly Step[];
};
/** Version 3 added the quest's `kind` and its steps' `log` (the game's quest log), version 4 a step's `past`, all
 *  optional: a version-2 or version-3 file is one of version 4 as it is. */
export declare const QUEST: Versions<Quest>;
export declare function readQuestFile(file: string, value: Json): Quest;
