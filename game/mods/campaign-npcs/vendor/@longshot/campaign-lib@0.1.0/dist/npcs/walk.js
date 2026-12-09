export function lengthOf(points) {
    let n = 0;
    for (let i = 1; i < points.length; i++)
        n += Math.hypot(points[i].x - points[i - 1].x, points[i].y - points[i - 1].y, points[i].z - points[i - 1].z);
    return n;
}
export function heading(a, b) {
    const dx = b.x - a.x;
    const dz = b.z - a.z;
    if (Math.hypot(dx, dz) < 1e-6)
        return null;
    return (Math.atan2(dx, dz) * 180) / Math.PI;
}
export function along(points, d) {
    if (points.length === 1)
        return { at: points[0], face: null };
    let left = Math.max(0, d);
    for (let i = 1; i < points.length; i++) {
        const a = points[i - 1];
        const b = points[i];
        const leg = Math.hypot(b.x - a.x, b.y - a.y, b.z - a.z);
        if (left <= leg || i === points.length - 1) {
            const k = leg > 0 ? Math.min(1, left / leg) : 1;
            return { at: { x: a.x + (b.x - a.x) * k, y: a.y + (b.y - a.y) * k, z: a.z + (b.z - a.z) * k }, face: heading(a, b) };
        }
        left -= leg;
    }
    return { at: points[points.length - 1], face: null };
}
export function nextWaypoint(count, i, dir, closed) {
    if (closed)
        return { i: (i + dir + count) % count, dir };
    const j = i + dir;
    if (j < 0 || j >= count)
        return { i: i - dir, dir: dir === 1 ? -1 : 1 };
    return { i: j, dir };
}
export function nearestWaypoint(points, p) {
    let best = 0;
    for (let i = 1; i < points.length; i++) {
        if (Math.hypot(points[i].x - p.x, points[i].z - p.z) < Math.hypot(points[best].x - p.x, points[best].z - p.z))
            best = i;
    }
    return best;
}
