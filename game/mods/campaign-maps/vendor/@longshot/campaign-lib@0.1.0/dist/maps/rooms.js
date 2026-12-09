import { movedBox, placed, turnOf } from "./places.js";
export const REST = { move: [0, 0, 0], yaw: 0, pitch: 0, roll: 0 };
export function rotation(yaw, pitch, roll) {
    const r = Math.PI / 180;
    const [sy, cy, sp, cp, sr, cr] = [Math.sin(yaw * r), Math.cos(yaw * r), Math.sin(pitch * r), Math.cos(pitch * r), Math.sin(roll * r), Math.cos(roll * r)];
    return [cy * cr - sy * sp * sr, -cy * sr - sy * sp * cr, sy * cp, cp * sr, cp * cr, sp, -sy * cr - cy * sp * sr, sy * sr - cy * sp * cr, cy * cp];
}
const apply = (m, v) => [
    m[0] * v[0] + m[1] * v[1] + m[2] * v[2],
    m[3] * v[0] + m[4] * v[1] + m[5] * v[2],
    m[6] * v[0] + m[7] * v[1] + m[8] * v[2],
];
export function posed(room, pose, p) {
    const d = apply(rotation(pose.yaw, pose.pitch, pose.roll), [p[0] - room.pivot[0], p[1] - room.pivot[1], p[2] - room.pivot[2]]);
    return [room.pivot[0] + pose.move[0] + d[0], room.pivot[1] + pose.move[1] + d[1], room.pivot[2] + pose.move[2] + d[2]];
}
export function lookAt(map, room, pose) {
    return { at: placed(map, posed(room, pose, [0, 0, 0])), yaw: pose.yaw + turnOf(map), pitch: pose.pitch, roll: pose.roll };
}
export function posedBoxes(map, room, pose) {
    return room.boxes.map((b) => movedBox(map, { ...b, position: posed(room, pose, b.position), turn: b.turn + pose.yaw }));
}
export function distanceTo(map, room, pose, p) {
    const { min, max } = room.bounds;
    const c = placed(map, posed(room, pose, [(min[0] + max[0]) / 2, (min[1] + max[1]) / 2, (min[2] + max[2]) / 2]));
    const r = Math.hypot(max[0] - min[0], max[1] - min[1], max[2] - min[2]) / 2;
    return Math.max(0, Math.hypot(p.x - c[0], p.y - c[1], p.z - c[2]) - r);
}
const way = (a, b) => ((((b - a) % 360) + 540) % 360) - 180;
export function poseOf(anim, t) {
    const k = anim.keys;
    let i = 0;
    while (i + 1 < k.length && k[i + 1][0] <= t)
        i++;
    const a = k[i];
    const b = k[Math.min(i + 1, k.length - 1)];
    const s = b[0] > a[0] ? Math.min(1, Math.max(0, (t - a[0]) / (b[0] - a[0]))) : 0;
    const mix = (j) => a[j] + (b[j] - a[j]) * s;
    const turn = (j) => a[j] + way(a[j], b[j]) * s;
    return { move: [mix(1), mix(2), mix(3)], yaw: turn(4), pitch: turn(5), roll: turn(6) };
}
