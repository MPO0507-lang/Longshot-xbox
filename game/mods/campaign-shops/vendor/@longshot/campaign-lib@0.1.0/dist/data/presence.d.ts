import { At, type Json } from "./read.js";
/** A flag a placement is there by (`{ flag, not? }`, as Longshot's content.map `presence` writes it): there while the
 *  flag is set, or with `not` while it is clear. */
export type Presence = {
    readonly flag: string;
    readonly not?: boolean;
};
/** A `presence` read: `flag` a campaign flag (`:id`) or a game flag by its name, `not` true or left out. */
export declare function readPresence(v: Json | undefined, at: At): Presence;
/** One game placement kept there only under a flag. */
export type Kept = {
    /** The game map it is in, as `state().map` names it (`KokiriForest_Child`), or without its age (`KokiriForest`):
     *  then in each of the map's versions whose placements have it. */
    readonly map: string;
    /** Its placement id: 16 hex digits, `0x` before them or not. */
    readonly placement: string;
    /** What it is, for the log (`pickups: forest-chest`). */
    readonly what: string;
    /** Whether it is there now; null while that is not known yet (the playthrough's flags not read). */
    readonly there: () => boolean | null;
};
/** A placement id as `read.placements` gives it: 16 lower-case hex digits, no `0x`. */
export declare const placementId: (id: string) => string;
/** Whether the map Link is in (`state().map`) is `want`: the same name, or that name with an age or variant after it. */
export declare const inGameMap: (map: string | null | undefined, want: string) => boolean;
