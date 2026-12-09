import { type Json, type Versions } from "../data/read.js";
/** The folder of the campaign's edits of game maps, in its data folder. */
export declare const MAPEDITS = "mapedits";
export type Layer = "static" | "dynamic";
export declare const LAYERS: readonly Layer[];
/** One op of Longshot's placement patch. */
export type PlacementOp = {
    readonly op: "remove";
    readonly hash: string;
} | {
    readonly op: "set";
    readonly hash: string;
    readonly path: "Translate" | "Rotate" | "Scale" | "Gyaml";
    readonly value: Json;
} | {
    readonly op: "add";
    readonly hash: string;
    readonly value: {
        readonly Gyaml: string;
        readonly Translate: readonly number[];
        readonly Rotate: readonly number[];
        readonly Scale: readonly number[];
    };
};
export type MapEdit = {
    readonly id: string;
    /** The game map it changes (`KakarikoVillage_Child`, as `mod data --lists maps` names it). */
    readonly map: string;
    /** A map of the campaign's own made of that game map's files (`as`, its id: Longshot's content.map `from`), the edit
     *  applied to it; the game's map stays as it is. Left out, the edit is the game map's own. */
    readonly as?: string;
    readonly ops: {
        readonly [layer in Layer]: readonly PlacementOp[];
    };
};
export declare const MAPEDIT: Versions<MapEdit>;
export declare function readMapEditFile(file: string, value: Json): MapEdit;
/** Every edit of a game map the campaign has (a broken one throws, naming the file). */
export declare function readMapEdits(): MapEdit[];
/** A game map's folder under `Banc/`: its name without its age and variant (`KakarikoVillage_Adult_Alternative` is in
 *  `KakarikoVillage`), as `mod catalog` finds it. */
export declare function mapFolder(map: string): string;
/** An edit's patches, as longshot/content's `patch` takes them: one a layer that has ops, its target that layer's
 *  file of the game map, or of its copy when the edit has `as` (`own`: the copy's game name, `M<word>_<as>`, which
 *  content.map gave: its file in `Banc/<word>/`). Its ops name the game map's hashes either way (Longshot moves the
 *  copy's baked bodies with them, then makes its hashes its own). */
export declare function patchesOf(e: MapEdit, own?: string): {
    target: string;
    description: string;
    placements: PlacementOp[];
}[];
