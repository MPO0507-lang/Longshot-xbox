// A room's pose (game/mods/campaign-maps/docs/map.md, Rooms): how far its pivot is moved from where it was modelled and how it is
// turned about it, from code or by an animation; and where that puts its look and its boxes in the game (with its
// map's place: shared/places.ts). The math only, shared: the runtime (rooms.ts) draws and keeps out with it.

import type { Box, Room, RoomAnim, Vec3 } from "./map.ts";
import { movedBox, placed, turnOf } from "./places.ts";

/** A room's pose: its pivot's move from its rest (the scene's axes, metres) and its turn about it (degrees, as an
 *  actor's: yaw about up, pitch, roll). */
export type Pose = { readonly move: Vec3; readonly yaw: number; readonly pitch: number; readonly roll: number };
/** A room as it was modelled. */
export const REST: Pose = { move: [0, 0, 0], yaw: 0, pitch: 0, roll: 0 };

/** The game's rotation by yaw, pitch and roll (Longshot's rotation_from_angles: R = Ry(yaw) Rx(-pitch) Rz(roll)), by
 *  rows. */
export function rotation(yaw: number, pitch: number, roll: number): readonly number[] {
  const r = Math.PI / 180;
  const [sy, cy, sp, cp, sr, cr] = [Math.sin(yaw * r), Math.cos(yaw * r), Math.sin(pitch * r), Math.cos(pitch * r), Math.sin(roll * r), Math.cos(roll * r)];
  return [cy * cr - sy * sp * sr, -cy * sr - sy * sp * cr, sy * cp, cp * sr, cp * cr, sp, -sy * cr - cy * sp * sr, sy * sr - cy * sp * cr, cy * cp];
}

const apply = (m: readonly number[], v: Vec3): Vec3 => [
  m[0] * v[0] + m[1] * v[1] + m[2] * v[2],
  m[3] * v[0] + m[4] * v[1] + m[5] * v[2],
  m[6] * v[0] + m[7] * v[1] + m[8] * v[2],
];

/** A point of the room's (the scene's axes, as modelled) where its pose puts it in the scene: turned about the pivot,
 *  moved with it. */
export function posed(room: Pick<Room, "pivot">, pose: Pose, p: Vec3): Vec3 {
  const d = apply(rotation(pose.yaw, pose.pitch, pose.roll), [p[0] - room.pivot[0], p[1] - room.pivot[1], p[2] - room.pivot[2]]);
  return [room.pivot[0] + pose.move[0] + d[0], room.pivot[1] + pose.move[1] + d[1], room.pivot[2] + pose.move[2] + d[2]];
}

/** Where the room's look is drawn in the game: its file's origin (the scene's) at its pose, at its map's place; and its
 *  turn (the map's turn about up added to its yaw: Ry(t) Ry(y) Rx(-p) Rz(r) is Ry(t + y) Rx(-p) Rz(r)). */
export function lookAt(map: string, room: Pick<Room, "pivot">, pose: Pose): { at: Vec3; yaw: number; pitch: number; roll: number } {
  return { at: placed(map, posed(room, pose, [0, 0, 0])), yaw: pose.yaw + turnOf(map), pitch: pose.pitch, roll: pose.roll };
}

/** The room's boxes at its pose, at its map's place (as movedBox: not lifted). A box turns about up with the room's
 *  yaw; a pitch or roll moves its middle but leaves it upright (Link is kept out of upright boxes only). */
export function posedBoxes(map: string, room: Pick<Room, "pivot" | "boxes">, pose: Pose): Box[] {
  return room.boxes.map((b) => movedBox(map, { ...b, position: posed(room, pose, b.position), turn: b.turn + pose.yaw }));
}

/** How far Link at `p` (the game) is from the room (metres): from its bounds' middle at its pose, less their half
 *  diagonal (0 inside). */
export function distanceTo(map: string, room: Pick<Room, "pivot" | "bounds">, pose: Pose, p: { x: number; y: number; z: number }): number {
  const { min, max } = room.bounds;
  const c = placed(map, posed(room, pose, [(min[0] + max[0]) / 2, (min[1] + max[1]) / 2, (min[2] + max[2]) / 2]));
  const r = Math.hypot(max[0] - min[0], max[1] - min[1], max[2] - min[2]) / 2;
  return Math.max(0, Math.hypot(p.x - c[0], p.y - c[1], p.z - c[2]) - r);
}

/** An angle's way from `a` to `b`, the short way round. */
const way = (a: number, b: number) => ((((b - a) % 360) + 540) % 360) - 180;

/** The pose an animation has at `t` seconds (0 to its length: before, its first key; after, its last): its keys
 *  around `t` mixed, the angles the short way. */
export function poseOf(anim: RoomAnim, t: number): Pose {
  const k = anim.keys;
  let i = 0;
  while (i + 1 < k.length && k[i + 1][0] <= t) i++;
  const a = k[i];
  const b = k[Math.min(i + 1, k.length - 1)];
  const s = b[0] > a[0] ? Math.min(1, Math.max(0, (t - a[0]) / (b[0] - a[0]))) : 0;
  const mix = (j: number) => a[j] + (b[j] - a[j]) * s;
  const turn = (j: number) => a[j] + way(a[j], b[j]) * s;
  return { move: [mix(1), mix(2), mix(3)], yaw: turn(4), pitch: turn(5), roll: turn(6) };
}
