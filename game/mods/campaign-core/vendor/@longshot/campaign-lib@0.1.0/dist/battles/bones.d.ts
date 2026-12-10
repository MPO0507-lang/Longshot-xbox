import { type Json, type Versions } from "../data/read.js";
import { type PosedBone } from "./enemy.js";
export type Turn = readonly [pitch: number, yaw: number, roll: number];
export type BonesClip = {
    readonly loop: boolean;
    readonly length: number;
    readonly bones: readonly string[];
    /** Each frame a turn for each of `bones`, in its order. */
    readonly frames: readonly (readonly Turn[])[];
    readonly marks: readonly {
        readonly at: number;
        readonly name: string;
    }[];
};
export type Bones = {
    readonly fps: number;
    readonly clips: {
        readonly [name: string]: BonesClip;
    };
};
export declare const BONES: Versions<Bones>;
export declare function readBonesFile(file: string, value: Json): Bones;
/** The clip's pose at `t` seconds: its frames blended (each turn lerped), past its end its last frame (or round
 *  again, a looping one). */
export declare function sampleBones(b: Bones, c: BonesClip, t: number): PosedBone[];
