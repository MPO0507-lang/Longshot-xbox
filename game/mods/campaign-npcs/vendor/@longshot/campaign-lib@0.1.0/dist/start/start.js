import files from "../data/files.js";
import { MODS } from "../data/mods.js";
import { dataDir, list, number, object, optional, readFile, text, parsed } from "../data/read.js";
import { wants } from "../data/siblings.js";
import { readGift } from "../items/gift.js";
export const WAITS = { begin: 2, tries: 5, hour: 4, arrive: 30 };
export const waitsOf = (start) => start.waits ?? WAITS;
const EVENT = /^[A-Za-z][A-Za-z0-9_]{0,78}$/;
const ARRIVAL = /^([a-z][a-z0-9]*(-[a-z0-9]+)*:[A-Za-z][A-Za-z0-9_]*|[A-Z][A-Za-z0-9]*(_[A-Za-z0-9]+)*(:[A-Za-z][A-Za-z0-9_]{0,63})?)$/;
export const beginsAnything = (start) => start.arrive !== undefined || start.age !== undefined || start.gives.length > 0;
function readStartObject(o, at) {
    object(o, at, ["format", "skip", "arrive", "hour", "waits", "age", "gives"]);
    const skip = (o.skip === undefined ? [] : list(o.skip, at.field("skip"), { min: 0, max: 16 })).map((e, i) => text(e, at.field("skip").index(i), { pattern: EVENT }));
    const twice = skip.find((e, i) => skip.indexOf(e) !== i);
    if (twice)
        at.field("skip").fail(`names ${twice} twice`);
    const arrive = optional(o, "arrive", at, (v, a) => text(v, a, { pattern: ARRIVAL }));
    const hour = optional(o, "hour", at, (v, a) => number(v, a, { min: 0, max: 23.99 }));
    const waits = optional(o, "waits", at, (v, a) => {
        const w = object(v, a, ["begin", "tries", "hour", "arrive"]);
        return {
            begin: optional(w, "begin", a, (x, b) => number(x, b, { min: 0, max: 60 })) ?? WAITS.begin,
            tries: optional(w, "tries", a, (x, b) => number(x, b, { min: 1, max: 20, whole: true })) ?? WAITS.tries,
            hour: optional(w, "hour", a, (x, b) => number(x, b, { min: 0, max: 10 })) ?? WAITS.hour,
            arrive: optional(w, "arrive", a, (x, b) => number(x, b, { min: 1, max: 120 })) ?? WAITS.arrive,
        };
    });
    const age = optional(o, "age", at, (v, a) => {
        if (v !== "child" && v !== "adult")
            a.fail('wants "child" or "adult"');
        return v;
    });
    const gives = (optional(o, "gives", at, (v, a) => list(v, a, { min: 1, max: 16 })) ?? []).map((g, i) => readGift(g, at.field("gives").index(i)));
    gives.forEach((g, i) => {
        if (g.item && /^[a-z]/.test(g.item))
            wants(at.field("gives").index(i).field("item"), MODS.items, `the tier "${g.item}" given as a playthrough begins (an item of the game's own, Item_Bottle, needs no items mod)`);
    });
    const when = { ...(hour === undefined ? {} : { hour }), ...(waits === undefined ? {} : { waits }), ...(age === undefined ? {} : { age }), gives };
    if (arrive === undefined)
        return { skip, ...when };
    const [map, start] = arrive.split(":");
    if (/^[A-Z]/.test(map))
        return { skip, arrive: { map, start: start ?? "", game: true }, ...when };
    wants(at.field("arrive"), MODS.maps, `an arrival in the campaign map "${map}"`);
    return { skip, arrive: { map, start }, ...when };
}
export const START = { structure: "start", current: 2, migrate: { 1: (o) => o }, read: readStartObject };
export function readStartFile(file, value) {
    return readFile(START, file, value);
}
export const START_DIR = "start";
export const startFile = () => `${dataDir(START_DIR)}/start.json`;
export function readStart(read = files.textSync) {
    const file = startFile();
    if (!files.exists(file))
        return { skip: [], gives: [] };
    return readStartFile(file, parsed(file, read(file)));
}
