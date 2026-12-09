import type { Box, Room, RoomAnim, Vec3 } from "./map.js";
/** A room's pose: its pivot's move from its rest (the scene's axes, metres) and its turn about it (degrees, as an
 *  actor's: yaw about up, pitch, roll). */
export type Pose = {
    readonly move: Vec3;
    readonly yaw: number;
    readonly pitch: number;
    readonly roll: number;
};
/** A room as it was modelled. */
export declare const REST: Pose;
/** The game's rotation by yaw, pitch and roll (Longshot's rotation_from_angles: R = Ry(yaw) Rx(-pitch) Rz(roll)), by
 *  rows. */
export declare function rotation(yaw: number, pitch: number, roll: number): readonly number[];
/** A point of the room's (the scene's axes, as modelled) where its pose puts it in the scene: turned about the pivot,
 *  moved with it. */
export declare function posed(room: Pick<Room, "pivot">, pose: Pose, p: Vec3): Vec3;
/** Where the room's look is drawn in the game: its file's origin (the scene's) at its pose, at its map's place; and its
 *  turn (the map's turn about up added to its yaw: Ry(t) Ry(y) Rx(-p) Rz(r) is Ry(t + y) Rx(-p) Rz(r)). */
export declare function lookAt(map: string, room: Pick<Room, "pivot">, pose: Pose): {
    at: Vec3;
    yaw: number;
    pitch: number;
    roll: number;
};
/** The room's boxes at its pose, at its map's place (as movedBox: not lifted). A box turns about up with the room's
 *  yaw; a pitch or roll moves its middle but leaves it upright (Link is kept out of upright boxes only). */
export declare function posedBoxes(map: string, room: Pick<Room, "pivot" | "boxes">, pose: Pose): Box[];
/** How far Link at `p` (the game) is from the room (metres): from its bounds' middle at its pose, less their half
 *  diagonal (0 inside). */
export declare function distanceTo(map: string, room: Pick<Room, "pivot" | "bounds">, pose: Pose, p: {
    x: number;
    y: number;
    z: number;
}): number;
/** The pose an animation has at `t` seconds (0 to its length: before, its first key; after, its last): its keys
 *  around `t` mixed, the angles the short way. */
export declare function poseOf(anim: RoomAnim, t: number): Pose;
