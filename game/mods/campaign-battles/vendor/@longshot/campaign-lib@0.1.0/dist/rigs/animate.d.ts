import gfx from "longshot/gfx";
import type { Mesh } from "./rig.js";
import type { Pose, Rig } from "./rig.js";
type Model = Awaited<ReturnType<typeof gfx.model>>;
type Shape = ReturnType<typeof gfx.world.model>;
type Actor = Parameters<Shape["follow"]>[0];
export type Rigged = {
    readonly rig: Rig;
    readonly mesh: Mesh;
    readonly shapes: Shape[];
    clip: string;
    t: number;
    rate: number;
    /** What it showed when the clip changed, faded out over BLEND. */
    from: Pose[] | null;
    fade: number;
    shown: Pose[];
    dead: boolean;
};
/** Its parts made, following the actor, in their rest pose. Null when a part's model is not loaded. */
export declare function rigOn(actor: Actor, rig: Rig, mesh: Mesh, models: ReadonlyMap<string, Model>): Rigged | null;
export declare function releaseRig(r: Rigged): void;
/** Plays a clip from its start (a clip it lacks: nothing changes). */
export declare function playClip(r: Rigged, clip: string, rate?: number): void;
/** One frame: the clip chosen from what the enemy does, moved on by `dt`, its marks' sounds told to `sound`, its
 *  parts posed. */
export declare function stepRig(r: Rigged, dt: number, a: {
    speed: number | null;
    behaviour: string | null;
}, sound: (name: string) => void): void;
export {};
