export type Spot = {
    readonly x: number;
    readonly y: number;
    readonly z: number;
};
/**
 * `spot` on the navmesh: the closest walkable point within `radius` metres, looked for from `lift` metres above it (so
 * a spot a little under the ground finds the ground over it). `spot` as it is when this game has no navmesh query
 * (`has("nav.closest")`), when no navmesh is that near, or when the query fails.
 */
export declare function onGround(spot: Spot, radius?: number, lift?: number): Promise<Spot>;
