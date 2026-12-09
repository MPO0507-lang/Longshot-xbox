import { GAME_NAME, ID, number, object, optional, text } from "../data/read.js";
export function itemName(v, at) {
    const s = text(v, at);
    if (!ID.test(s) && !GAME_NAME.test(s))
        at.fail(`"${s}" is neither a tier of the campaign's nor an item of the game's`);
    return s;
}
export function readGift(v, at) {
    const o = object(v, at, ["item", "count", "rupees"]);
    const item = optional(o, "item", at, itemName);
    const rupees = optional(o, "rupees", at, (x, a) => number(x, a, { min: 1, max: 999, whole: true })) ?? 0;
    if (item === undefined && rupees === 0)
        at.fail("gives nothing: wants an item, rupees or both");
    return { ...(item !== undefined ? { item } : {}), count: optional(o, "count", at, (x, a) => number(x, a, { min: 1, max: 99, whole: true })) ?? 1, rupees };
}
