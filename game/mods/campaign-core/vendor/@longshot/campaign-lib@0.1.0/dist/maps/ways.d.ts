import type { CampaignMap } from "./read.js";
import type { Vec3 } from "./map.js";
/** A map's ways, placed in the game: where each exit, arrival and seam is on its ground. */
export type Ways = {
    readonly exits: readonly {
        readonly to: string;
        readonly start: string;
        readonly at: Vec3;
    }[];
    readonly arrivals: readonly {
        readonly name: string;
        readonly at: Vec3;
    }[];
    readonly seams: readonly {
        readonly to: string;
        readonly at: Vec3;
    }[];
};
/** Each map's ways, its places set (`setPlaces`) first. */
export declare function waysOf(maps: readonly CampaignMap[]): (readonly [string, Ways])[];
/** The maps' ways, as the maps submod laid them. */
export declare function setWays(w: readonly (readonly [string, Ways])[]): void;
/** The maps on the shortest way from `from` to `to`, both ends in it, `next` giving the maps each one leads to; null
 *  when there is none. (A kid found in the mine goes home to the hideout through Emberfall: out of the mine toward
 *  Emberfall first.) */
export declare function shortestWay(next: (map: string) => readonly string[], from: string, to: string): string[] | null;
/** Where an NPC leaves `from` toward `to`: its exit to the next map on the way there, else its seam to it, else null
 *  (no way between them). */
export declare function wayOut(from: string, to: string): Vec3 | null;
/** Where an NPC comes into `to` from `from` (by the map before `to` on the way from `from`, when they do not join): the
 *  arrival that map's exit to it names, else its seam to that map, else its arrival named after that map
 *  (`FromEmberMine`), else null. */
export declare function wayIn(to: string, far: string): Vec3 | null;
