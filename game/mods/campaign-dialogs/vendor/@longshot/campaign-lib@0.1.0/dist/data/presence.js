import { At, FLAG, object, text } from "./read.js";
export function readPresence(v, at) {
    const o = object(v, at, ["flag", "not"]);
    const flag = text(o.flag ?? at.field("flag").fail("wants the flag it is there by (\":id\" the campaign's, else the game's by its name)"), at.field("flag"), { pattern: FLAG });
    if (o.not !== undefined && typeof o.not !== "boolean")
        at.field("not").fail("wants true or false");
    return o.not === true ? { flag, not: true } : { flag };
}
export const placementId = (id) => id.replace(/^0x/i, "").toLowerCase().padStart(16, "0");
export const inGameMap = (map, want) => !!map && (map === want || map.startsWith(`${want}_`));
