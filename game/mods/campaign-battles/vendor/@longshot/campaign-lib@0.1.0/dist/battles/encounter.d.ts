import { type Json, type Localized, type Versions } from "../data/read.js";
import { type Gift, readGift } from "../items/gift.js";
export { type Gift, readGift };
export type Foe = {
    readonly enemy: string;
    readonly at: readonly [number, number, number];
    readonly yaw: number;
};
export type Wave = {
    readonly foes: readonly Foe[];
};
export type Encounter = {
    readonly id: string;
    readonly name: Localized;
    /** Where it starts: Link within `radius` metres of `at` in `map`. Foes' `at` are from this point. */
    readonly arena: {
        readonly map: string;
        readonly at: readonly [number, number, number];
        readonly radius: number;
    };
    readonly requires: readonly string[];
    readonly waves: readonly Wave[];
    readonly sets: readonly string[];
    readonly gives: readonly Gift[];
    /** Fought again each time Link walks back into its arena (a trial), its `gives` each win; otherwise once won, done. */
    readonly repeat: boolean;
};
export declare const ENCOUNTER: Versions<Encounter>;
export declare function readEncounterFile(file: string, value: Json): Encounter;
