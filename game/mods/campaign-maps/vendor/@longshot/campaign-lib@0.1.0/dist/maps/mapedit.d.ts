import { type Json, type Versions } from "../data/read.js";
import { type Kept, type Presence } from "../data/presence.js";
/** The folder of the campaign's edits of game maps, in its data folder. */
export declare const MAPEDITS = "mapedits";
export type Layer = "static" | "dynamic";
export declare const LAYERS: readonly Layer[];
/** A value of a placement's parameters (its `Dynamic`): a text, a number or a yes/no, as the game's are. */
export type Param = string | number | boolean;
/** The types Longshot's patch may give a number set in a parameter (files.md: "`type` names another"). */
export declare const PARAM_TYPES: readonly ["bool", "int", "uint", "float", "int64", "uint64", "double", "string"];
export type ParamType = (typeof PARAM_TYPES)[number];
/** One op of Longshot's placement patch. */
export type PlacementOp = {
    readonly op: "remove";
    readonly hash: string;
} | {
    readonly op: "set";
    readonly hash: string;
    readonly path: "Translate" | "Rotate" | "Scale" | "Gyaml";
    readonly value: Json;
}
/** A parameter of the placement (`Dynamic/Drop__DropActor`), its value's type the game's unless `type` names another. */
 | {
    readonly op: "set";
    readonly hash: string;
    readonly path: `Dynamic/${string}`;
    readonly value: Param;
    readonly type?: ParamType;
} | {
    readonly op: "add";
    readonly hash: string;
    readonly value: {
        readonly Gyaml: string;
        readonly Translate: readonly number[];
        readonly Rotate: readonly number[];
        readonly Scale: readonly number[];
        readonly Dynamic?: {
            readonly [key: string]: Param;
        };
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
    /** Placements of the game map there only under a flag (`presence`): kept at run time by the maps submod (a game
     *  placement cannot be given a Presence by a patch yet: ../data/keep-presence.ts). */
    readonly presence?: readonly PlacementPresence[];
};
/** A placement of the game map there only while a flag says so: its `Hash`, the flag, `not` for while it is clear. */
export type PlacementPresence = Presence & {
    readonly hash: string;
};
export declare const MAPEDIT: Versions<MapEdit>;
export declare function readMapEditFile(file: string, value: Json): MapEdit;
/** The placements the edits keep there only under a flag (`presence`), as ../data/keep-presence.ts takes them; `on`
 *  says whether one is there now (null: not known yet). */
export declare function presenceOf(edits: readonly MapEdit[], on: (p: Presence) => boolean | null): Kept[];
/** Every edit of a game map the campaign has (a broken one throws, naming the file). `read`: a file's text (the
 *  runtime's, from loadData; the content stage reads at once). */
export declare function readMapEdits(read?: (file: string) => string): MapEdit[];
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
