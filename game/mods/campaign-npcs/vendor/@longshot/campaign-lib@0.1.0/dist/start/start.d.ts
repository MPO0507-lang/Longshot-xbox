import { type Json, type Versions } from "../data/read.js";
import { type Gift } from "../items/gift.js";
/** The beginning's waits (`waits`): each optional, with the default the start mod has (`WAITS`). */
export type Waits = {
    /** Seconds of play (no load) before the playthrough begins: the game's own new-game sequence is over by then. */
    readonly begin: number;
    /** Travels to the arrival tried (a new game the game opened elsewhere) before it is given up for the playthrough. */
    readonly tries: number;
    /** Seconds a new playthrough's first load is held for its hour at most (the game lets a hold go after 10). */
    readonly hour: number;
    /** Seconds a travel to the arrival waits for its map before it is given up. */
    readonly arrive: number;
};
/** The waits of a start that names none. */
export declare const WAITS: Waits;
export type Start = {
    /** The game's one-shot events skipped while the campaign is played, by the game's own names. */
    readonly skip: readonly string[];
    /** Where a new game of the campaign begins: one of its maps (by id) and an arrival point of it (by name); or one of
     *  the game's own maps (by its name, `game`) and one of its start positions (none: its first entrance), reached by
     *  the game's travel once the game's own opening is over. */
    readonly arrive?: {
        readonly map: string;
        readonly start: string;
        readonly game?: true;
    };
    /** Link's age as the playthrough begins (the game's own age switch, player.setAge): left out, the game's. */
    readonly age?: "child" | "adult";
    /** What Link is given as the playthrough begins, once: the game's items by name, the campaign's tiers by id,
     *  rupees. */
    readonly gives: readonly Gift[];
    /** The hour a new playthrough begins at (0 to 24, `9.5` half past nine): the game's clock set once it has begun. */
    readonly hour?: number;
    /** The beginning's waits, where the file changes one (`WAITS` for the rest). */
    readonly waits?: Waits;
};
/** A start's waits: the file's, the defaults where it names none. */
export declare const waitsOf: (start: Start) => Waits;
/** Whether a start begins anything of its own: an arrival, an age, gifts. */
export declare const beginsAnything: (start: Start) => boolean;
/** Version 2 (2026-12-10): an arrival in one of the game's maps, `age`, `gives`; a version 1 file reads as it is. */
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
