import { type Json, type Versions } from "../data/read.js";
export type Start = {
    /** The game's one-shot events skipped while the campaign is played, by the game's own names. */
    readonly skip: readonly string[];
    /** Where a new game of the campaign begins: one of its maps (by id) and an arrival point of it (by name). */
    readonly arrive?: {
        readonly map: string;
        readonly start: string;
    };
    /** The hour a new playthrough begins at (0 to 24, `9.5` half past nine): the game's clock set once it has begun. */
    readonly hour?: number;
};
export declare const START: Versions<Start>;
export declare function readStartFile(file: string, value: Json): Start;
/** The folder of the campaign's start, in its data folder (`dataDir(START_DIR)`: `data/start` from the campaign's root,
 *  `start` from the start submod, anchored at the data folder). */
export declare const START_DIR = "start";
/** The start's file, where the reading mod finds it. */
export declare const startFile: () => string;
/** The campaign's start, read through `read`: none (nothing skipped, the game's own start) when it has no
 *  `data/start/start.json`. */
export declare function readStart(read?: (file: string) => string): Start;
