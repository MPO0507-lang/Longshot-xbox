export function slerp(a, b, u) {
    let [bx, by, bz, bw] = b;
    let d = a[0] * bx + a[1] * by + a[2] * bz + a[3] * bw;
    if (d < 0) {
        [bx, by, bz, bw, d] = [-bx, -by, -bz, -bw, -d];
    }
    let ka = 1 - u;
    let kb = u;
    if (d < 0.9995) {
        const th = Math.acos(d);
        const s = Math.sin(th);
        ka = Math.sin((1 - u) * th) / s;
        kb = Math.sin(u * th) / s;
    }
    const q = [ka * a[0] + kb * bx, ka * a[1] + kb * by, ka * a[2] + kb * bz, ka * a[3] + kb * bw];
    const n = Math.hypot(...q) || 1;
    return [q[0] / n, q[1] / n, q[2] / n, q[3] / n];
}
export function mix(a, b, u) {
    const q = slerp([a[3], a[4], a[5], a[6]], [b[3], b[4], b[5], b[6]], u);
    return [a[0] + (b[0] - a[0]) * u, a[1] + (b[1] - a[1]) * u, a[2] + (b[2] - a[2]) * u, ...q];
}
export function sample(clip, fps, t) {
    const n = clip.frames.length;
    if (n === 1 || clip.length === 0)
        return [...clip.frames[0]];
    const tt = clip.loop ? ((t % clip.length) + clip.length) % clip.length : Math.min(Math.max(t, 0), clip.length);
    const f = Math.min(tt * fps, n - 1);
    const i = Math.floor(f);
    const j = Math.min(i + 1, n - 1);
    return clip.frames[i].map((p, k) => mix(p, clip.frames[j][k], f - i));
}
export function angles(qx, qy, qz, qw) {
    const m02 = 2 * (qx * qz + qy * qw);
    const m22 = 1 - 2 * (qx * qx + qy * qy);
    const m12 = 2 * (qy * qz - qx * qw);
    const m10 = 2 * (qx * qy + qz * qw);
    const m11 = 1 - 2 * (qx * qx + qz * qz);
    const deg = 180 / Math.PI;
    const s = Math.max(-1, Math.min(1, m12));
    if (Math.abs(s) > 0.99999) {
        const m00 = 1 - 2 * (qy * qy + qz * qz);
        const m20 = 2 * (qx * qz - qy * qw);
        return { yaw: Math.atan2(-m20, m00) * deg, pitch: Math.asin(s) * deg, roll: 0 };
    }
    return { yaw: Math.atan2(m02, m22) * deg, pitch: Math.asin(s) * deg, roll: Math.atan2(m10, m11) * deg };
}
export function place(p, scale, yaw, offset) {
    const h = (yaw * Math.PI) / 360;
    const [sy, cy] = [Math.sin(2 * h), Math.cos(2 * h)];
    const x = p[0] * scale;
    const z = p[2] * scale;
    const at = { x: x * cy + z * sy + offset[0], y: p[1] * scale + offset[1], z: -x * sy + z * cy + offset[2] };
    const [qx, qy, qz, qw] = [p[3], p[4], p[5], p[6]];
    const [ys, yc] = [Math.sin(h), Math.cos(h)];
    const q = [yc * qx + ys * qz, yc * qy + ys * qw, yc * qz - ys * qx, yc * qw - ys * qy];
    return { at, rotation: angles(...q) };
}
