import { type Json, type Localized, type Versions } from "../data/read.js";
import { type Gift } from "../items/gift.js";
type Point = readonly [number, number, number];
/** A place a hider may stand: a campaign map's (its id), in the map's own metres, facing `face` degrees about y. */
export type Spot = {
    readonly map: string;
    readonly at: Point;
    readonly face: number;
};
export type Hider = {
    readonly npc: string;
    readonly found: string;
};
export type Seek = {
    readonly id: string;
    readonly name: Localized;
    readonly requires: readonly string[];
    /** Items Link has, each at least that many (a campaign tier or a later one of its item, the game's by name), before
     *  it begins: as a talk's `has`. */
    readonly has: {
        readonly [item: string]: number;
    };
    readonly hiders: readonly Hider[];
    /** How its hiders get to their spots and back (with their look's `moves`: npc.md). */
    readonly gait: "walk" | "run";
    readonly spots: readonly Spot[];
    readonly gives: readonly Gift[];
    readonly sets: readonly string[];
};
export declare const SEEK: Versions<Seek>;
export declare function readSeekFile(file: string, value: Json): Seek;
/** The folder of the campaign's seeks, in its data folder (`dataDir(SEEKS)` reads it). */
export declare const SEEKS = "seeks";
/** The campaign's seeks, read: ids each once. (Their hiders checked against the NPCs where those are read.) */
export declare function readSeeks(read?: (file: string) => string): Seek[];
/** A seek's flags are named of its id and each hider's, their `-` written `_`, joined by `_`: two seeks whose ids and
 *  hiders spell the same name (`kids` + `old-rook`, `kids-old` + `rook`) would share a hider's spot and hide flags, one
 *  seek's pick placing the other's hider. Refused, naming both. `seen` holds the names so far, each with its file. */
export declare function checkFlagNames(s: Seek, file: string, seen: Map<string, string>): void;
/** The campaign flag (its id, no `:`) set while `npc` hides at the seek's spot `k`: its day's action there holds. */
export declare const hideFlag: (seek: string, npc: string, k: number) => string;
/** The campaign flag keeping the spot picked for `npc` this playthrough: its index + 1 (0: not picked yet). */
export declare const spotFlag: (seek: string, npc: string) => string;
/** The campaign flag set once every hider is found and the seek has given. */
export declare const doneFlag: (seek: string) => string;
export {};
