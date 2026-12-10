import type { WalkPath } from "./map.js";
import { type Place } from "./places.js";
import type { CampaignMap } from "./read.js";
import { type Ways } from "./ways.js";
/** A map's ground: where its solids reach, in its game map (x and z, metres). */
export type Ground = {
    readonly id: string;
    readonly x0: number;
    readonly x1: number;
    readonly z0: number;
    readonly z1: number;
};
/** The maps as laid out: each map's place (places.ts), each map's ground (`whereLaid`), in the maps' order. */
export type Laid = {
    readonly places: readonly (readonly [string, Place])[];
    readonly grounds: readonly Ground[];
    /** Each map's walk paths (map.ts `walks`), for the NPCs. */
    readonly walks?: readonly (readonly [string, readonly WalkPath[]])[];
    /** Each map's exits, arrivals and seams, placed (ways.ts), for an NPC going between maps. */
    readonly ways?: readonly (readonly [string, Ways])[];
};
/** The maps submod's export, as another mod calls it. */
export type MapsLib = {
    laid(): Promise<Laid | null>;
    /** A music in the map's music's place (a minigame's round), null for the map's own (main.tsx `music`). */
    music(file: string | null): Promise<boolean>;
};
/** What the maps submod hands over, once its places are set (`setPlaces`). */
export declare function laidOf(maps: readonly CampaignMap[]): Laid;
/** The maps as the maps submod laid them, set as this mod's places (`placed`, `mapGameName`...): null when the maps
 *  submod is not in this game (said once, for `feature`: what the caller then leaves out), is not running, or read no
 *  map. An entry's call (it reaches the maps mod's exports). */
export declare function useMapsLaid(feature?: string): Promise<Laid | null>;
/** The campaign map Link is in (as names.ts's `whereIs`, from the maps as laid): the one of the game map `map` whose
 *  ground holds `at`, the nearest centre's where two do, its group's first where none does or `at` is not known. */
export declare function whereLaid(l: Laid, map: string | null | undefined, at?: {
    x: number;
    z: number;
} | null): string | undefined;
