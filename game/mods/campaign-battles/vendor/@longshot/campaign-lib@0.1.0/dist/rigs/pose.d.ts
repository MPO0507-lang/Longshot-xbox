import type { Clip, Pose } from "./rig.js";
type Q = readonly [number, number, number, number];
export declare function slerp(a: Q, b: Q, u: number): [number, number, number, number];
export declare function mix(a: Pose, b: Pose, u: number): Pose;
/** Every part's pose `t` seconds into a clip (a looping one wraps; another holds its last frame). */
export declare function sample(clip: Clip, fps: number, t: number): Pose[];
/** The game's yaw, pitch and roll (degrees) of a unit quaternion (as Longshot's rotation_to_angles reads a matrix). */
export declare function angles(qx: number, qy: number, qz: number, qw: number): {
    yaw: number;
    pitch: number;
    roll: number;
};
/** A part's pose placed on the enemy: scaled, turned by the mesh's yaw, moved by its offset; its turn as angles. */
export declare function place(p: Pose, scale: number, yaw: number, offset: readonly [number, number, number]): {
    at: {
        x: number;
        y: number;
        z: number;
    };
    rotation: {
        yaw: number;
        pitch: number;
        roll: number;
    };
};
export {};
