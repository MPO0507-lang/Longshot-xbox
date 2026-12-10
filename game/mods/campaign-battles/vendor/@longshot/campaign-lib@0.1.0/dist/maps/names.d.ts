import type { CampaignMap } from "./read.js";
/** The maps submod: its id names the maps' game names and the flags its maps' actors are there by
 *  (`system/campaign-maps:<Flag>` from another mod's content). */
export declare const MAPS_MOD: "system/campaign-maps";
/** A campaign map's name in the game: its group's, when it is joined to others (places.ts). */
export declare const mapGameName: (id: string) => string;
/** The game's name of a campaign map that is its group's first (or joined to none): the maps' rule with no place read
 *  (`mapGameName` asks the places, which only a mod that read the maps has). The start's map is always its group's
 *  first: the maps mod lays that group out from it. */
export declare const firstMapGameName: (id: string) => string;
/** The campaign map Link is in: the one of the game map `map` (`state().map`) whose ground holds `at`, its group's
 *  first where none does or `at` is not known; undefined in a map of the game's own. */
export declare function whereIs(maps: readonly CampaignMap[], map: string | null | undefined, at?: {
    x: number;
    z: number;
} | null): string | undefined;
/** Whether a map named in the data (an NPC's day, an arena) is one of the campaign's own (data/maps, its id lower case:
 *  `emberfall`), not the game's (`KakarikoVillage`). */
export declare const campaignMap: (map: string) => boolean;
/** Whether the game's map name (`state().map`) is the data's map: a game map (`KakarikoVillage`, or the game's
 *  `KakarikoVillage_Child`), or one of the campaign's (`emberfall`: the game's `M2af290fe_Emberfall`, its
 *  `mapGameName`). */
export declare const inMap: (game: string | null, map: string) => boolean;
