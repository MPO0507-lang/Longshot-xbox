import { word } from "../data/names.js";
import { gameId, memberAt, placeOf } from "./places.js";
import { MODS } from "../data/mods.js";
export const MAPS_MOD = MODS.maps;
export const mapGameName = (id) => `${word(MAPS_MOD)}_${placeOf(id).game}`;
export const firstMapGameName = (id) => `${word(MAPS_MOD)}_${gameId(id)}`;
export function whereIs(maps, map, at) {
    if (!map)
        return undefined;
    const group = maps.filter((m) => mapGameName(m.data.id) === map);
    if (!group.length)
        return undefined;
    const first = placeOf(group[0].data.id).members[0];
    return (group.length > 1 && at ? memberAt(group, at) : null) ?? first;
}
export const campaignMap = (map) => /^[a-z]/.test(map);
export const inMap = (game, map) => game !== null && (campaignMap(map) ? game === mapGameName(map) : game === map || game.startsWith(`${map}_`));
