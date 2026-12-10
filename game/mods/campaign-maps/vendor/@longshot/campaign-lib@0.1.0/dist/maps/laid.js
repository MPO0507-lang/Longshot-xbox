import { reach } from "../data/reach.js";
import { MAPS_MOD, mapGameName } from "./names.js";
import { extent, placeOf, setPlaces, setWalkPaths, walksOf } from "./places.js";
import { setWays, waysOf } from "./ways.js";
export function laidOf(maps) {
    const places = maps.map((m) => [m.data.id, placeOf(m.data.id)]);
    const grounds = [];
    for (const m of maps) {
        const e = extent(m.data.id, m.layout);
        if (e)
            grounds.push({ id: m.data.id, ...e });
    }
    return { places, grounds, walks: walksOf(maps), ways: waysOf(maps) };
}
export async function useMapsLaid(feature = "placing things in the campaign's maps") {
    const lib = await reach(MAPS_MOD, feature);
    const l = lib ? await lib.laid() : null;
    if (l)
        setPlaces(new Map(l.places));
    if (l)
        setWalkPaths(l.walks ?? []);
    if (l)
        setWays(l.ways ?? []);
    return l;
}
export function whereLaid(l, map, at) {
    if (!map)
        return undefined;
    const group = l.places.filter(([id]) => mapGameName(id) === map).map(([id]) => id);
    if (!group.length)
        return undefined;
    const first = placeOf(group[0]).members[0];
    if (group.length < 2 || !at)
        return first;
    let best = null;
    let bestD = Infinity;
    for (const g of l.grounds) {
        if (!group.includes(g.id) || at.x < g.x0 || at.x > g.x1 || at.z < g.z0 || at.z > g.z1)
            continue;
        const d = Math.hypot(at.x - (g.x0 + g.x1) / 2, at.z - (g.z0 + g.z1) / 2);
        if (d < bestD)
            (best = g.id, bestD = d);
    }
    return best ?? first;
}
