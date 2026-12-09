import { type Box, type Layout, type MapData, type Vec3 } from "./map.js";
/** The game's id of a map: its words, each capitalised (`ember-mine` → `EmberMine`). */
export declare const gameId: (id: string) => string;
/** Where a campaign map is: the game map it is part of (the game id of its group's first map), how far its scene is
 *  moved in it (metres, the scene's axes, after its turn), how far it is turned about the up axis through its origin
 *  (degrees, as an actor's yaw), and the group's maps. */
export type Place = {
    readonly game: string;
    readonly offset: Vec3;
    readonly turn: number;
    readonly members: readonly string[];
};
/** `p` turned about the up axis by `deg` (as an actor's yaw: 90 takes +z to +x). */
export declare function turned(p: Vec3, deg: number): Vec3;
/** How much wider one seam may be than the other (metres) and still meet. */
export declare const SEAM_SLACK = 0.5;
type MapOf = {
    readonly data: MapData;
    readonly layout: Layout;
};
/** Each map's place: the maps grouped by their seams, each group laid out from its first map (`first` when it is in
 *  the group, else the group's first by id), its neighbours moved so the seams meet. A seam named in map.json without
 *  its box on both sides, or two arrivals of one name in a group, throws, naming the maps. */
export declare function placesOf(maps: readonly MapOf[], first?: string): Map<string, Place>;
/** The maps' walk paths set (the maps submod's layouts, or its `laid` handed over). */
export declare function setWalkPaths(paths: readonly (readonly [string, readonly {
    readonly name: string;
    readonly points: readonly Vec3[];
    readonly closed: boolean;
}[]])[]): void;
/** Each map's walk paths, as `setWalkPaths` takes them. */
export declare const walksOf: (maps: readonly MapOf[]) => (readonly [string, readonly import("./map.js").WalkPath[]])[];
/** A walk path drawn in campaign map `map` (its own metres, as an NPC's `go`), or null. */
export declare function walkPathOf(map: string, name: string): {
    readonly points: readonly Vec3[];
    readonly closed: boolean;
} | null;
/** The places the maps were laid out in (the content stage's and the runtime's, from the same maps). */
export declare function setPlaces(p: Map<string, Place>): void;
/** A map's place; a map not laid out yet is a map of its own. */
export declare const placeOf: (id: string) => Place;
/** How far a map is turned in its group (degrees about the up axis, as an actor's yaw): added to every heading of it. */
export declare const turnOf: (id: string) => number;
/** A point of a map's scene in the game: lifted as every campaign map is, turned and moved by its place in its group. */
export declare function placed(id: string, p: Vec3): Vec3;
/** Where a campaign map's scene origin is in the game (lifted, moved by its place); `null` for a map not laid out
 *  (a game map, or one the campaign does not have). */
export declare function originOf(id: string): Vec3 | null;
/** A box of a map's scene moved to its place (not lifted: the scene's own height). */
export declare function movedBox<B extends Box>(id: string, b: B, place?: {
    readonly turn: number;
    readonly offset: Vec3;
}): B;
/** The ground a map covers in its group (the scene's axes, moved): its solids' extent across, x and z. */
export declare function extent(id: string, layout: Layout, place?: {
    readonly turn: number;
    readonly offset: Vec3;
}): {
    x0: number;
    x1: number;
    z0: number;
    z1: number;
} | null;
/** Which of a group's maps a point of the game is in (x and z): the map whose ground holds it, the nearest centre's
 *  where two do (their seam), null where none does. */
export declare function memberAt(maps: readonly MapOf[], game: {
    x: number;
    z: number;
}): string | null;
export {};
