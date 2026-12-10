export type Vec = readonly [number, number, number];
/** A camera's key: its time (seconds), its eye, the point it looks at, and its vertical field of view (degrees). */
export type CameraFrame = readonly [number, number, number, number, number, number, number, number];
/** A prop's key: its time, its place, its turn (a unit quaternion, x y z w) and its scale (0: not drawn). */
export type PropFrame = readonly [number, number, number, number, number, number, number, number, number];
/** An emitter's key: its time, its place and the size of its pictures (metres high; 0: none shown). */
export type FxFrame = readonly [number, number, number, number, number];
export type Prop = {
    readonly item: string;
    readonly frames: readonly PropFrame[];
};
export type Fx = {
    /** A picture of the cinematic's folder (`spark.png`). */
    readonly image: string;
    /** How many of it, scattered within `spread` metres of the emitter (or along `along` on Link's `bone`). */
    readonly count: number;
    readonly spread: number;
    /** Metres a second each rises, for `life` seconds, then born again (0: standing). */
    readonly rise: number;
    readonly life: number;
    /** On a bone of Link's (the API's name: `weapon`, what his hand holds), spaced along `along` (metres, in the bone's
     *  axes): then the frames' place is not read, only their size. */
    readonly bone?: string;
    readonly along?: Vec;
    readonly frames: readonly FxFrame[];
};
/** Something the timeline does at `t` seconds. */
export type CineEvent = {
    readonly t: number;
    readonly sound: string;
    readonly at?: Vec;
    readonly volume: number;
} | {
    readonly t: number;
    readonly set: string;
} | {
    readonly t: number;
    readonly play: string | null;
    readonly npc?: string;
} | {
    readonly t: number;
    readonly look: string;
    readonly hidden?: boolean;
    readonly effects?: number;
    readonly over?: number;
};
export type Cinematic = {
    /** Seconds. */
    readonly length: number;
    readonly camera: readonly CameraFrame[];
    readonly props: readonly Prop[];
    readonly fx: readonly Fx[];
    /** Where Link stands as it starts (around the origin) and which way he faces (degrees about y from the origin's
     *  front), if it puts him somewhere. */
    readonly link?: {
        readonly at: Vec;
        readonly face: number;
    };
    /** In their time order. */
    readonly events: readonly CineEvent[];
};
type J = unknown;
/** A fault of a cinematic's file, with where in it. */
export declare class CinematicError extends Error {
}
/** A cinematic's file, read and checked (`file` names it in a fault). */
export declare function readCinematic(file_: string, v: J): Cinematic;
export {};
