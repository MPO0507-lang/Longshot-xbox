export type V = {
    readonly x: number;
    readonly y: number;
    readonly z: number;
};
/** A path's length (metres): its legs' together. */
export declare function lengthOf(points: readonly V[]): number;
/** The way from `a` to `b` as a facing (degrees about y, as an NPC's `face`: 0 along +z, 90 along +x); null when they
 *  are one above the other. */
export declare function heading(a: V, b: V): number | null;
/** Where a walker is `d` metres along `points` (before its start: its first point; past its end: its last) and the
 *  way it faces there (its leg's). */
export declare function along(points: readonly V[], d: number): {
    at: V;
    face: number | null;
};
/** A round's next waypoint after `i`, walking `dir` (1 on, -1 back): a closed round goes on round, an open one turns
 *  back at its ends (there and back, as the game's characters walk a path that is not a circuit). */
export declare function nextWaypoint(count: number, i: number, dir: 1 | -1, closed: boolean): {
    i: number;
    dir: 1 | -1;
};
/** The waypoint of a round nearest to `p` (in the ground's plane): where a walker joining the round heads first. */
export declare function nearestWaypoint(points: readonly V[], p: V): number;
