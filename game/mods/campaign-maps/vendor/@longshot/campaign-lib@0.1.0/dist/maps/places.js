import { lifted } from "./map.js";
export const gameId = (id) => id.split("-").map((w) => w[0].toUpperCase() + w.slice(1)).join("");
export function turned(p, deg) {
    if (!deg)
        return p;
    const t = (deg * Math.PI) / 180;
    const [c, s] = [Math.cos(t), Math.sin(t)];
    return [p[0] * c + p[2] * s, p[1], p[2] * c - p[0] * s];
}
const wrap = (d) => ((((d + 180) % 360) + 360) % 360) - 180;
export const SEAM_SLACK = 0.5;
export function placesOf(maps, first) {
    const byId = new Map(maps.map((m) => [m.data.id, m]));
    const next = new Map();
    const link = (a, b) => {
        if (!byId.has(a) || !byId.has(b) || a === b)
            return;
        (next.get(a) ?? next.set(a, new Set()).get(a)).add(b);
        (next.get(b) ?? next.set(b, new Set()).get(b)).add(a);
    };
    for (const m of maps)
        for (const j of [...m.data.joins, ...m.layout.joins.map((x) => x.to)])
            link(m.data.id, j);
    const out = new Map();
    const ids = [...byId.keys()].sort();
    for (const id of ids) {
        if (out.has(id))
            continue;
        const group = [];
        const seen = new Set([id]);
        for (let todo = [id]; todo.length;) {
            const a = todo.shift();
            group.push(a);
            for (const b of [...(next.get(a) ?? [])].sort())
                if (!seen.has(b))
                    (seen.add(b), todo.push(b));
        }
        group.sort();
        const root = first && group.includes(first) ? first : group[0];
        const offsets = new Map([[root, [0, 0, 0]]]);
        const turns = new Map([[root, 0]]);
        for (let todo = [root]; todo.length;) {
            const a = todo.shift();
            for (const b of [...(next.get(a) ?? [])].sort()) {
                if (offsets.has(b))
                    continue;
                const from = byId.get(a).layout.joins.find((j) => j.to === b);
                const back = byId.get(b).layout.joins.find((j) => j.to === a);
                if (!from || !back) {
                    throw new Error(`data/maps: ${a} and ${b} are joined, but ${!from ? a : b} has no seam box to ${!from ? b : a} (an object with the custom property join)`);
                }
                if (Math.abs(from.size[0] - back.size[0]) > SEAM_SLACK) {
                    throw new Error(`data/maps: ${a}'s seam to ${b} is ${from.size[0].toFixed(2)} m wide and ${b}'s back ${back.size[0].toFixed(2)} m: a seam's two boxes are as wide (their x, across)`);
                }
                const ta = turns.get(a);
                const oa = offsets.get(a);
                const world = (p, t, o) => {
                    const r = turned(p, t);
                    return [r[0] + o[0], r[1] + o[1], r[2] + o[2]];
                };
                const middle = (id) => {
                    const e = extent(id, byId.get(id).layout, { turn: 0, offset: [0, 0, 0] });
                    return e ? [(e.x0 + e.x1) / 2, 0, (e.z0 + e.z1) / 2] : [0, 0, 0];
                };
                const side = (seam, p) => {
                    const n = turned([0, 0, 1], seam.turn);
                    return Math.sign((p[0] - seam.position[0]) * n[0] + (p[2] - seam.position[2]) * n[2]) || 1;
                };
                let tb = wrap(ta + from.turn - back.turn);
                const sa = side(from, middle(a));
                const sb = side(back, middle(b));
                if (sa !== -sb)
                    tb = wrap(tb + 180);
                const pa = world(from.position, ta, oa);
                const pb = turned(back.position, tb);
                offsets.set(b, [pa[0] - pb[0], pa[1] - pb[1], pa[2] - pb[2]]);
                turns.set(b, tb);
                todo.push(b);
            }
        }
        const names = new Map();
        for (const m of group) {
            for (const s of byId.get(m).layout.starts) {
                const other = names.get(s.name);
                if (other && other !== m)
                    throw new Error(`data/maps: ${other} and ${m} are one map of the game (joined), and both have an arrival named ${s.name}`);
                names.set(s.name, m);
            }
        }
        const members = [root, ...group.filter((g) => g !== root)];
        for (const m of group)
            out.set(m, { game: gameId(root), offset: offsets.get(m), turn: turns.get(m), members });
    }
    return out;
}
let places = new Map();
let walkPaths = new Map();
export function setWalkPaths(paths) {
    walkPaths = new Map(paths.map(([map, ws]) => [map, new Map(ws.map((w) => [w.name, { points: w.points, closed: w.closed }]))]));
}
export const walksOf = (maps) => maps.map((m) => [m.data.id, m.layout.walks ?? []]);
export function walkPathOf(map, name) {
    return walkPaths.get(map)?.get(name) ?? null;
}
export function setPlaces(p) {
    places = p;
}
export const placeOf = (id) => places.get(id) ?? { game: gameId(id), offset: [0, 0, 0], turn: 0, members: [id] };
export const turnOf = (id) => placeOf(id).turn;
export function placed(id, p) {
    const { offset: o, turn } = placeOf(id);
    const l = lifted(turned(p, turn));
    return [l[0] + o[0], l[1] + o[1], l[2] + o[2]];
}
export function originOf(id) {
    return places.has(id) ? placed(id, [0, 0, 0]) : null;
}
export function movedBox(id, b, place = placeOf(id)) {
    const { offset: o, turn } = place;
    const p = turned(b.position, turn);
    return { ...b, position: [p[0] + o[0], p[1] + o[1], p[2] + o[2]], turn: turn ? wrap(b.turn + turn) : b.turn };
}
export function extent(id, layout, place) {
    if (!layout.solids.length)
        return null;
    const e = { x0: Infinity, x1: -Infinity, z0: Infinity, z1: -Infinity };
    for (const s of layout.solids) {
        const b = movedBox(id, s, place);
        const r = b.turn ? Math.hypot(b.size[0], b.size[2]) / 2 : 0;
        const hx = r || b.size[0] / 2;
        const hz = r || b.size[2] / 2;
        e.x0 = Math.min(e.x0, b.position[0] - hx);
        e.x1 = Math.max(e.x1, b.position[0] + hx);
        e.z0 = Math.min(e.z0, b.position[2] - hz);
        e.z1 = Math.max(e.z1, b.position[2] + hz);
    }
    return e;
}
export function memberAt(maps, game) {
    let best = null;
    let bestD = Infinity;
    for (const m of maps) {
        const e = extent(m.data.id, m.layout);
        if (!e || game.x < e.x0 || game.x > e.x1 || game.z < e.z0 || game.z > e.z1)
            continue;
        const d = Math.hypot(game.x - (e.x0 + e.x1) / 2, game.z - (e.z0 + e.z1) / 2);
        if (d < bestD)
            (best = m.data.id, bestD = d);
    }
    return best;
}
