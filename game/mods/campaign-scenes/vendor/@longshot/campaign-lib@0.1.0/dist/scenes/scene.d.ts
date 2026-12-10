import { type Json, type Versions } from "../data/read.js";
export type Point = readonly [number, number, number];
/** One shot: held `for` seconds. */
export type Shot = {
    readonly for: number;
    /** Where the eye is (the map's own metres, as an NPC's `go`): left out, the shot before's. */
    readonly eye?: Point;
    /** The point it looks at: left out, the shot before's. */
    readonly look?: Point;
    /** Moved there over the shot from the shot before's view (the first shot: from the game's camera); else a cut. */
    readonly glide: boolean;
    /** An NPC of the map playing one of its body's animation states (a graph state: `Ball_To_Stand`) as the shot starts. */
    readonly npc?: {
        readonly id: string;
        readonly play: string;
    };
    /** Where that NPC goes over the shot (the map's own metres, as its `go`): moved there in a straight line from where
     *  it stands as the shot starts, turned along the way (Bolder running out of his chamber, `play: "Run"`). */
    readonly to?: Point;
    /** Link in the shot: put at `at` (the map's own metres) turned to `face` (degrees about y, 0 facing +z) as it starts,
     *  his body playing `play` (one of his graph's states: `ChargeWait`, the blade raised behind him) held through the
     *  shot (the game's own plays of his body cancelled meanwhile). */
    readonly link?: {
        readonly play?: string;
        readonly at?: Point;
        readonly face?: number;
    };
    /** A campaign flag set as the shot starts (a placement's `presence` there: the altar's flame lit mid-scene). */
    readonly sets?: string;
};
export type Scene = {
    readonly id: string;
    /** The map it plays in: one of the campaign's (its id), or one of the game's own (its name: positions are then the
     *  game's own). */
    readonly map: string;
    /** The campaign flag that starts it, once set while Link is in the map (or as he comes in). */
    readonly starts: string;
    /** The campaign flag set once it has played: it never plays again. */
    readonly seen: string;
    /** Seconds after the flag is seen set before it starts (the blast over), 0 to 10. */
    readonly after: number;
    /** Its shots, made here; or none, its cinematic made in Blender (`cinematic`). */
    readonly shots: readonly Shot[];
    /** A cinematic of its folder (`cinematic.json`, flame.cinematic/1: game/mods/campaign-cinematics), played around `origin` (the
     *  map's own metres, and which way its front faces: degrees about y, 0 facing +z). */
    readonly cinematic?: {
        readonly file: string;
        readonly origin: {
            readonly at: Point;
            readonly face: number;
        };
    };
    /** Whether the player may skip it with the game's skip prompt (true unless the scene says `"skippable": false`):
     *  skipped, it ends as it would have (its flags, Link's place, seen). */
    readonly skippable: boolean;
};
export declare const SCENE: Versions<Scene>;
export declare function readSceneFile(file: string, value: Json): Scene;
/** The folder of the campaign's scenes, in its data folder (`dataDir(SCENES)`: `data/scenes` from the campaign's root,
 *  `scenes` from the scenes submod, anchored at the data folder). */
export declare const SCENES = "scenes";
/** The campaign's scenes, read and checked: ids and seen flags each once; with `npcs` (their ids) and `maps`, each
 *  NPC and map named is one of the campaign's. */
export declare function readScenes(read?: (file: string) => string, known?: {
    npcs?: readonly string[];
    maps?: readonly string[];
}): Scene[];
/** The whole length of a scene's shots, in seconds. */
export declare const lengthOf: (s: Scene) => number;
