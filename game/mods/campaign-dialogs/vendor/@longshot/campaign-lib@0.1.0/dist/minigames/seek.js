import files from "../data/files.js";
import { At, FLAG, ID, assetFiles, dataDir, list, localized, number, object, optional, readFile, text, parsed } from "../data/read.js";
import { MODS } from "../data/mods.js";
import { wants } from "../data/siblings.js";
import { itemName, readGift } from "../items/gift.js";
const OWN = /^:[A-Za-z][A-Za-z0-9._-]{0,63}$/;
const MAP = /^[a-z][a-z0-9-]{0,63}$/;
function readSpot(v, at) {
    const o = object(v, at, ["map", "at", "face"]);
    const p = list(o.at, at.field("at"), { min: 3, max: 3 }).map((n, i) => number(n, at.field("at").index(i), { min: -10000, max: 10000 }));
    return {
        map: text(o.map, at.field("map"), { pattern: MAP }),
        at: [p[0], p[1], p[2]],
        face: optional(o, "face", at, (x, a) => number(x, a, { min: -360, max: 360 })) ?? 0,
    };
}
function readSeek(o, at) {
    object(o, at, ["format", "id", "name", "requires", "has", "hiders", "gait", "spots", "gives", "sets"]);
    const gait = optional(o, "gait", at, (x, a) => text(x, a)) ?? "walk";
    if (gait !== "walk" && gait !== "run")
        at.field("gait").fail('wants "walk" or "run"');
    const hiders = list(o.hiders, at.field("hiders"), { min: 1, max: 8 }).map((h, i) => {
        const ha = at.field("hiders").index(i);
        const ho = object(h, ha, ["npc", "found"]);
        return { npc: text(ho.npc, ha.field("npc"), { pattern: ID, max: 20 }), found: text(ho.found, ha.field("found"), { pattern: OWN }) };
    });
    hiders.forEach((h, i) => {
        if (hiders.findIndex((x) => x.npc === h.npc) < i)
            at.field("hiders").index(i).field("npc").fail(`"${h.npc}" hides once`);
        if (hiders.findIndex((x) => x.found === h.found) < i)
            at.field("hiders").index(i).field("found").fail(`"${h.found}" is another hider's too: each is found by a flag of its own`);
    });
    const spots = list(o.spots, at.field("spots"), { min: 1, max: 64 }).map((s, i) => readSpot(s, at.field("spots").index(i)));
    if (spots.length < hiders.length)
        at.field("spots").fail(`${spots.length} spots for ${hiders.length} hiders: one a hider at least`);
    return {
        id: text(o.id, at.field("id"), { pattern: ID, max: 24 }),
        name: localized(o.name ?? at.field("name").fail("wants its name"), at.field("name")),
        requires: (optional(o, "requires", at, (x, r) => list(x, r, { max: 16 })) ?? []).map((f, i) => text(f, at.field("requires").index(i), { pattern: FLAG })),
        has: optional(o, "has", at, (x, a) => {
            const m = object(x, a, Object.keys((x ?? {})));
            const out = {};
            for (const [k, n] of Object.entries(m))
                out[itemName(k, a)] = number(n, a.field(k), { min: 1, max: 999, whole: true });
            if (!Object.keys(out).length)
                a.fail("names no item");
            return out;
        }) ?? {},
        hiders,
        gait: gait,
        spots,
        gives: (optional(o, "gives", at, (x, r) => list(x, r, { max: 8 })) ?? []).map((g, i) => readGift(g, at.field("gives").index(i))),
        sets: (optional(o, "sets", at, (x, r) => list(x, r, { max: 16 })) ?? []).map((f, i) => text(f, at.field("sets").index(i), { pattern: OWN })),
    };
}
export const SEEK = { structure: "seek", current: 1, migrate: {}, read: readSeek };
export function readSeekFile(file, value) {
    return readFile(SEEK, file, value);
}
export const SEEKS = "seeks";
export function readSeeks(read = files.textSync) {
    const out = [];
    const ids = new Map();
    const flags = new Map();
    for (const file of assetFiles(files.list, dataDir(SEEKS), "seek")) {
        const s = readSeekFile(file, parsed(file, read(file)));
        if (ids.has(s.id))
            new At(file).field("id").fail(`the id "${s.id}" is ${ids.get(s.id)}'s too`);
        ids.set(s.id, file);
        asks(s, file);
        checkFlagNames(s, file, flags);
        out.push(s);
    }
    return out;
}
function asks(s, file) {
    const at = new At(file);
    s.gives.forEach((g, i) => {
        if (g.item && /^[a-z]/.test(g.item))
            wants(at.field("gives").index(i).field("item"), MODS.items, `the tier "${g.item}" (a gift of the game's own, Item_Heart, or rupees, needs no items mod)`);
    });
    for (const item of Object.keys(s.has))
        if (/^[a-z]/.test(item))
            wants(at.field("has").field(item), MODS.items, `the tier "${item}"`);
}
export function checkFlagNames(s, file, seen) {
    s.hiders.forEach((h, i) => {
        const name = spotFlag(s.id, h.npc);
        const other = seen.get(name);
        if (other)
            new At(file).field("hiders").index(i).field("npc").fail(`"${s.id}" and "${h.npc}" make the flag ${name}, which is ${other}'s too: rename the seek or the NPC`);
        seen.set(name, `${file} (${h.npc})`);
    });
}
const word = (s) => s.replace(/-/g, "_");
export const hideFlag = (seek, npc, k) => `Hides_${word(seek)}_${word(npc)}_${k}`;
export const spotFlag = (seek, npc) => `:Spot_${word(seek)}_${word(npc)}`;
export const doneFlag = (seek) => `:Seek_${word(seek)}_done`;
