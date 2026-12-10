import { word } from "../data/names.js";
import { MAPS_MOD } from "./names.js";
export const CHEST = /^Obj_TBox_/;
function fnv(s) {
    let h = 0x811c9dc5;
    for (let i = 0; i < s.length; i += 1)
        h = Math.imul(h ^ s.charCodeAt(i), 0x01000193) >>> 0;
    return h.toString(16).padStart(8, "0");
}
export const chestFlag = (map, at) => `Opened${fnv(`${map}@${at.map((v) => Math.round(v * 100)).join(",")}`)}`;
const openedId = (k) => `OpenedChest${k + 1}`;
export function chestKinds(maps) {
    return [...new Set(chestsOf(maps).map((c) => c.actor))];
}
export function chestsOf(maps) {
    const kinds = [];
    const out = [];
    for (const m of maps) {
        m.layout.actors.forEach((a, index) => {
            if (!a.flag || !CHEST.test(a.actor))
                return;
            if (!kinds.includes(a.actor))
                kinds.push(a.actor);
            out.push({ map: m.data.id, index, actor: a.actor, position: a.position, flag: chestFlag(m.data.id, a.position), opened: openedId(kinds.indexOf(a.actor)), own: a.presence !== undefined });
        });
    }
    return out;
}
export const openedGameName = (from, id) => `${from.split("_")[0]}_${word(MAPS_MOD)}_${id}`;
export const OPENED_COMPONENTS = { Blackboard: { "BlackboardParamTables/0/BlackboardParamBoolArray/0/InitVal": true } };
