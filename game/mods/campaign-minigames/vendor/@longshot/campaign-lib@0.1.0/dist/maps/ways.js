import { placed } from "./places.js";
const ground = (b) => [b.position[0], b.position[1] - b.size[1] / 2, b.position[2]];
export function waysOf(maps) {
    return maps.map((m) => [
        m.data.id,
        {
            exits: m.layout.exits.map((e) => ({ to: e.to, start: e.start, at: placed(m.data.id, ground(e)) })),
            arrivals: m.layout.starts.map((s) => ({ name: s.name, at: placed(m.data.id, s.position) })),
            seams: m.layout.joins.map((j) => ({ to: j.to, at: placed(m.data.id, ground(j)) })),
        },
    ]);
}
let ways = new Map();
export function setWays(w) {
    ways = new Map(w);
}
const next = (m) => {
    const w = ways.get(m);
    return w ? [...w.exits.map((e) => e.to), ...w.seams.map((s) => s.to)] : [];
};
export function shortestWay(next, from, to) {
    if (from === to)
        return [from];
    const back = new Map([[from, from]]);
    const queue = [from];
    while (queue.length) {
        const m = queue.shift();
        for (const n of next(m)) {
            if (back.has(n))
                continue;
            back.set(n, m);
            if (n === to) {
                const way = [to];
                for (let k = to; k !== from;)
                    way.unshift((k = back.get(k)));
                return way;
            }
            queue.push(n);
        }
    }
    return null;
}
const mapsBetween = (from, to) => shortestWay(next, from, to);
export function wayOut(from, to) {
    const w = ways.get(from);
    const hop = mapsBetween(from, to)?.[1];
    if (!w || !hop)
        return null;
    return w.exits.find((e) => e.to === hop)?.at ?? w.seams.find((s) => s.to === hop)?.at ?? null;
}
export function wayIn(to, far) {
    const w = ways.get(to);
    const way = mapsBetween(far, to);
    if (!w || !way || way.length < 2)
        return null;
    const from = way[way.length - 2];
    const start = ways.get(from)?.exits.find((e) => e.to === to)?.start;
    const named = `From${from.split("-").map((s) => s[0].toUpperCase() + s.slice(1)).join("")}`;
    return ((start ? w.arrivals.find((a) => a.name === start)?.at : undefined) ??
        w.seams.find((s) => s.to === from)?.at ??
        w.arrivals.find((a) => a.name === named)?.at ??
        null);
}
