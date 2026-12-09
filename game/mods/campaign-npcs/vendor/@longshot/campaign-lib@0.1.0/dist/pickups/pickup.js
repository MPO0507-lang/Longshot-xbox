import files from "../data/files.js";
import { At, GAME_NAME, ID, assetFiles, boxed, dataDir, list, localized, number, object, optional, readFile, text, parsed } from "../data/read.js";
import { gameId, wordOf } from "../items/catalog.js";
import { MODS } from "../data/mods.js";
const GAME_MAP = /^[A-Z][A-Za-z0-9_]{0,62}$/;
function readAt(v, at) {
    const o = object(v, at, ["map", "position", "age"]);
    const map = text(o.map, at.field("map"));
    if (/^[a-z]/.test(map))
        at.field("map").fail(`"${map}" is one of the campaign's maps: one of its own maps lays a pickup with an empty (pickup = "<id>", game/mods/campaign-maps/docs/map.md), \`at\` is for the game's maps`);
    if (!GAME_MAP.test(map))
        at.field("map").fail(`"${map}" is not a game map's name (ZoraDomain)`);
    const [x, y, z] = list(o.position ?? at.field("position").fail("wants where, [x, y, z]"), at.field("position"), { min: 3, max: 3 }).map((n, i) => number(n, at.field("position").index(i), { min: -100000, max: 100000 }));
    const age = optional(o, "age", at, (x, a) => {
        const t = text(x, a);
        if (t !== "child" && t !== "adult" && t !== "both")
            a.fail(`is "child", "adult" or "both", not "${t}"`);
        return t;
    });
    return { map, position: [x, y, z], age: age ?? "both" };
}
const FLAG_ID = /^[A-Za-z][A-Za-z0-9_]{0,63}$/;
function readPickupObject(o, at) {
    object(o, at, ["format", "id", "gives", "appears", "name", "getMessage", "description", "flag", "at"]);
    const description = optional(o, "description", at, localized);
    const gives = text(o.gives, at.field("gives"));
    if (!ID.test(gives) && !GAME_NAME.test(gives))
        at.field("gives").fail(`"${gives}" is neither a tier of the campaign's nor an item of the game's`);
    const appears = optional(o, "appears", at, (x, a) => text(x, a, { pattern: FLAG_ID }));
    const where = optional(o, "at", at, readAt);
    return {
        id: text(o.id, at.field("id"), { pattern: ID, max: 24 }),
        gives,
        ...(appears !== undefined ? { appears } : {}),
        name: localized(o.name ?? at.field("name").fail("wants its name"), at.field("name")),
        getMessage: boxed(localized(o.getMessage ?? at.field("getMessage").fail("wants the get box's words"), at.field("getMessage")), at.field("getMessage")),
        ...(description !== undefined ? { description } : {}),
        flag: text(o.flag, at.field("flag"), { pattern: FLAG_ID }),
        ...(where !== undefined ? { at: where } : {}),
    };
}
export const PICKUP = { structure: "pickup", current: 1, migrate: {}, read: readPickupObject };
export function readPickupFile(file, value) {
    return readFile(PICKUP, file, value);
}
export const PICKUPS = "pickups";
export const PICKUPS_MOD = MODS.pickups;
export function readPickups(read = files.textSync) {
    const out = [];
    const ids = new Map();
    const flags = new Map();
    for (const file of assetFiles(files.list, dataDir(PICKUPS), "pickup")) {
        const p = readPickupFile(file, parsed(file, read(file)));
        if (ids.has(p.id))
            new At(file).field("id").fail(`the id "${p.id}" is ${ids.get(p.id)}'s too`);
        if (flags.has(p.flag))
            new At(file).field("flag").fail(`the flag "${p.flag}" is ${flags.get(p.flag)}'s too`);
        ids.set(p.id, file);
        flags.set(p.flag, file);
        out.push(p);
    }
    return out;
}
export const pickupItem = (p) => `Obj_${wordOf(PICKUPS_MOD)}_${gameId(p.id)}`;
export const liesFlag = (p) => (p.appears ? `${gameId(p.id)}Lies` : null);
export function atHere(at, map, age) {
    if (!map || !(map === at.map || map.startsWith(`${at.map}_`)))
        return false;
    return at.age === "both" || !age || age === at.age;
}
