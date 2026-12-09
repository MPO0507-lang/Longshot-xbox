// The maps as laid out, for the mods that place things in them or ask where Link is (the NPCs, the scenes, the
// minigames, the campaign root): the maps submod reads and lays them out once and hands this over (its export `laid`,
// plain values: each map's place, each map's ground), instead of each mod parsing every map's scene again (four parses
// at once ran past the 5 ms a callback may, and a mod whose start faulted placed nothing).
import { load } from "longshot/mods";
import { MAPS_MOD, mapGameName } from "./names.js";
import { extent, placeOf, setPlaces, setWalkPaths, walksOf } from "./places.js";
import { setWays, waysOf } from "./ways.js";
/** What the maps submod hands over, once its places are set (`setPlaces`). */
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
/** The maps as the maps submod laid them, set as this mod's places (`placed`, `mapGameName`...): null when the maps
 *  submod is not running or read no map. */
export async function useMapsLaid() {
    const lib = (await load(MAPS_MOD));
    const l = lib ? await lib.laid() : null;
    if (l)
        setPlaces(new Map(l.places));
    if (l)
        setWalkPaths(l.walks ?? []);
    if (l)
        setWays(l.ways ?? []);
    return l;
}
/** The campaign map Link is in (as names.ts's `whereIs`, from the maps as laid): the one of the game map `map` whose
 *  ground holds `at`, the nearest centre's where two do, its group's first where none does or `at` is not known. */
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
