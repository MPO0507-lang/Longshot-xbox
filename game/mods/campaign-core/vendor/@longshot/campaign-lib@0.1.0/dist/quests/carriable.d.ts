import { type Json, type Localized, type Versions } from "../data/read.js";
type Point = readonly [number, number, number];
/** Where a carriable lies until it is carried: a campaign map's id and a point in that map's own metres. */
export type Home = {
    readonly map: string;
    readonly at: Point;
};
export type Carriable = {
    readonly id: string;
    readonly name: Localized;
    /** Its look: a glTF of its folder, drawn on the game's actor (as read: its path in the campaign). */
    readonly mesh: string;
    /** The look's size on the actor and where it sits on the actor's origin (metres, the actor's axes). */
    readonly scale: number;
    readonly offset: Point;
    /** The game's liftable actor it is carried as (the game's cucco: `Animal_Cucco`). */
    readonly by: string;
    readonly home: Home;
    /** How near the step's NPC it is put down to be brought (metres, along the ground). */
    readonly within: number;
    /** How far below where it was lifted it may fall before it is lost (metres): then it lies at its home again. */
    readonly lost: number;
    /** How near Link its actor is let go while it lies (metres): held still farther (a cucco would wander off), let go
     *  nearer, so the game's Pick Up can lift it (a held actor's liftable does not answer). */
    readonly wakes: number;
};
export declare const CARRIABLE: Versions<Carriable>;
export declare function readCarriableFile(file: string, value: Json): Carriable;
/** The folder of the campaign's carriables, in its data folder (`dataDir(CARRIABLES)` reads it). */
export declare const CARRIABLES = "carriables";
/** The campaign's carriables, read: ids each once. */
/** Whether the campaign has carriables (a campaign may have none: no data/carriables folder). */
export declare function hasCarriables(): boolean;
/** What a carriable asks of a sibling mod: its home is a place of one of the campaign's maps (the maps mod's). Refused
 *  by name when that mod is not in the game. */
export declare function carriableAsks(c: Carriable, file: string): void;
export declare function readCarriables(read?: (file: string) => string): Carriable[];
/** The campaign flag set once a carriable is brought to the step that needs it (its `needs.brought`). */
export declare const broughtFlag: (id: string) => string;
export {};
