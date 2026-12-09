import type { Quest, Step } from "./quest.js";
/** Its name in the game: the campaign's word and the quest's id. */
export declare const challengeName: (q: Quest) => string;
/** Its progress flag in the game. */
export declare const challengeFlag: (q: Quest) => string;
/** A step's value and label in the game. */
export declare const stepValue: (s: Step) => string;
export declare const NOT_READY = "NotReady";
export declare const READY = "Ready";
export declare const COMPLETE = "Complete";
/** Whether the quest is in the game's quest log: each of its steps has its `log`. */
export declare const logged: (q: Quest) => boolean;
/** The flag's values, in the game's order. */
export declare const challengeValues: (q: Quest) => string[];
/** The value for `done` steps done: `Ready` before the first (what the game's challenge system gives a challenge as a
 *  game loads; `NotReady` from there leaves the next step's banner and entry out), the last step done after,
 *  complete at the end. */
export declare function challengeValue(q: Quest, done: number): string;
/** What a quest's flag should be now: its value's name and hash. */
export declare function wanted(q: Quest, done: number): {
    value: string;
    hash: number;
};
/** Whether a quest's flag at `now` (a value's hash) is behind `value`: the flag is set only then. A hash that is none
 *  of its values is behind. */
export declare function behind(q: Quest, now: unknown, value: string): boolean;
