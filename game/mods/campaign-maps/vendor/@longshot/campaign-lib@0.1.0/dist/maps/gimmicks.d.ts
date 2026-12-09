import { type Json } from "../data/read.js";
import type { CampaignMap } from "./read.js";
/** A game actor's "on" branch: its tree (`AI/<name>.root.ainb`, in the actor's own pack), the node whose child is taken
 *  when it is on, that child's index among the node's children, and the node it leads to in the game's tree. */
export type OnRecipe = {
    readonly actor: string;
    readonly tree: string;
    readonly node: number;
    readonly link: number;
    readonly child: number;
};
/** A slingshot shot: the game's seed actor (made when Link aims, taken away when it breaks), the item its ammo is, how
 *  near Link's line of sight a target's middle is to be hit (metres), how far at most, and how high over its feet its
 *  middle is (a wall web's, half its height). */
export type ShotRule = {
    readonly seed: string;
    readonly ammo: string;
    readonly near: number;
    readonly far: number;
    readonly lift: number;
};
/** How the campaign lights one of the game's torches (`actor`): the game's `fire` actor (its fire collider of a torch's
 *  flame) made `lift` metres over the torch's feet for `seconds`, then taken away; the torch catches as from any fire. */
export type LightRule = {
    readonly actor: string;
    readonly fire: string;
    readonly lift: number;
    readonly seconds: number;
};
/** How a placement with `falls` is held up and let fall (the game's chest is a fixed body a write does not move): the
 *  game's `carrier`, a moving body, made over it hidden, the placement bound to its `bone` (actors.attach, `above`
 *  metres under it), the carrier held at the mark and then moved down; the placement let go once down. */
export type FallRule = {
    readonly carrier: string;
    readonly bone: string;
    readonly above: number;
};
export type Gimmicks = {
    readonly on: readonly OnRecipe[];
    readonly shot?: ShotRule;
    readonly lights?: readonly LightRule[];
    readonly falls?: FallRule;
};
/** The file, in the maps' folder. */
export declare const GIMMICKS_FILE = "gimmicks.json";
export declare function readGimmicksFile(file: string, value: Json): Gimmicks;
/** The maps' gimmicks, read from `dir` (the maps' folder): none when the campaign has no such file. */
export declare function readGimmicks(dir: string): Gimmicks;
/** The same, for the runtime (whose script reads files asynchronously). */
export declare function loadGimmicks(dir: string): Promise<Gimmicks>;
/** One placement with `on`: its map, its index in the map's layout, its flag, and the flag of its own (its `own`, else
 *  `<flag>On<n>`, n from 1 in the maps' order: content.flag's ids are letters and digits) its tree sets; the flag is set once each of
 *  its placements' own is. The copy of its actor has that id too, its tree that id and `T`. */
export type OnPart = {
    readonly map: string;
    readonly index: number;
    readonly flag: string;
    readonly part: string;
    readonly recipe: OnRecipe;
};
/** Every placement with `on`, its recipe found: a placement whose actor has none throws, naming it. */
export declare function onParts(maps: readonly CampaignMap[], g: Gimmicks): OnPart[];
/** Every placement with `lit` has its actor's `lights` rule: one whose actor has none throws, naming it (the content
 *  stage's check: the runtime lights each by its rule). */
export declare function checkLit(maps: readonly CampaignMap[], g: Gimmicks): void;
/** The parts by the flag they make up. */
export declare function onGroups(parts: readonly OnPart[]): Map<string, OnPart[]>;
/** The tree a part's actor runs: the recipe's tree, the "on" branch through `Both`, which runs the game's child and
 *  `Tell` (the flag's set: the game's own node class, as its trees set a flag) together. `full` is the flag's game name. */
export declare function onTree(p: OnPart, full: string): {
    id: string;
    from: string;
    add: ({
        id: string;
        class: string;
        inputs: {
            GameDataFullName: string;
            Value: boolean;
            GameDataIndex: number;
        };
        kind?: undefined;
        children?: undefined;
    } | {
        class?: undefined;
        inputs?: undefined;
        id: string;
        kind: "simultaneous";
        children: (string | number)[];
    })[];
    patch: {
        op: "link";
        node: number;
        link: number;
        to: string;
    }[];
};
type V = {
    readonly x: number;
    readonly y: number;
    readonly z: number;
};
/** Whether a shot along Link's line of sight (from `eye` through `look`) hits a placement standing at `at`: the line
 *  passes within `near` of it (its middle, `lift` over its feet), ahead of the eye and within `far`. */
export declare function aimedAt(eye: V, look: V, at: V, near: number, far: number, lift?: number): boolean;
export {};
