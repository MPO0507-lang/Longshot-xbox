import { type Json, type Versions } from "../data/read.js";
/** A part's place (metres, from the rig's origin; glTF's axes: +y up, front +z) and turn (a unit quaternion). */
export type Pose = readonly [x: number, y: number, z: number, qx: number, qy: number, qz: number, qw: number];
export type Mark = {
    readonly at: number;
    readonly name: string;
};
export type Clip = {
    readonly loop: boolean;
    readonly length: number;
    readonly frames: readonly (readonly Pose[])[];
    readonly marks: readonly Mark[];
};
export type Part = {
    readonly name: string;
    readonly file: string;
    readonly rest: Pose;
};
export type Rig = {
    readonly fps: number;
    readonly parts: readonly Part[];
    readonly clips: {
        readonly [name: string]: Clip;
    };
};
export declare const RIG: Versions<Rig>;
export declare function readRigFile(file: string, value: Json): Rig;
/** A look drawn over an actor: a glTF of the campaign's, or a rig played by its clips. */
export type Mesh = {
    /** A glTF 2.0 file of the campaign in its folder (`model.glb`), made in Blender: base colours, its rest pose. Or: */
    readonly file?: string;
    /** A rig of the campaign in its folder (`rig.json`, flame.rig/1): its parts, played by its clips. */
    readonly rig?: string;
    readonly scale: number;
    /** Degrees about y, to face where the enemy faces. */
    readonly yaw: number;
    /** From the enemy's place, metres. */
    readonly offset: readonly [number, number, number];
    /** Whether the game's own look is hidden under it. */
    readonly hideBase: boolean;
};
