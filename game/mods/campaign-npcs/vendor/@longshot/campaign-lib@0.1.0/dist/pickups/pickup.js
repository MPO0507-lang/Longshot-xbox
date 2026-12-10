import files from "../data/files.js";
import { At, GAME_NAME, ID, assetFiles, boxed, dataDir, list, localized, number, object, optional, readFile, text, parsed } from "../data/read.js";
import { gameId, wordOf } from "../items/catalog.js";
import { MODS } from "../data/mods.js";
import { wants } from "../data/siblings.js";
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
export function readPickups(read = files.textSync, tiers) {
    const all = assetFiles(files.list, dataDir(PICKUPS), "pickup").map((file) => ({ file, pickup: readPickupFile(file, parsed(file, read(file))) }));
    checkPickups(all, tiers);
    return all.map((r) => r.pickup);
}
export function checkPickups(all, tiers) {
    const ids = new Map();
    const flags = new Map();
    for (const { file, pickup: p } of all) {
        if (ids.has(p.id))
            new At(file).field("id").fail(`the id "${p.id}" is ${ids.get(p.id)}'s too`);
        if (flags.has(p.flag))
            new At(file).field("flag").fail(`the flag "${p.flag}" is ${flags.get(p.flag)}'s too`);
        ids.set(p.id, file);
        flags.set(p.flag, file);
        if (/^[a-z]/.test(p.gives))
            wants(new At(file).field("gives"), MODS.items, `the tier "${p.gives}" (a pickup of one of the game's own items, Item_Bottle, needs no items mod)`);
        if (tiers && /^[a-z]/.test(p.gives) && !tiers.has(p.gives))
            new At(file).field("gives").fail(`"${p.gives}" is no tier of the campaign's items (the game's items are named as the game names them: Item_Bottle)`);
    }
    const lies = new Map();
    for (const { file, pickup: p } of all) {
        const flag = liesFlag(p);
        if (!flag)
            continue;
        const other = flags.get(flag) ?? lies.get(flag);
        if (other)
            new At(file).field("id").fail(`"${p.id}" lies there by the flag ${flag}, which is ${other}'s too: another id, or another flag there`);
        if (flag === p.appears)
            new At(file).field("appears").fail(`"${flag}" is the flag the pickup itself lies there by: the flag it waits for is another`);
        lies.set(flag, file);
    }
}
export const pickupItem = (p) => `Obj_${wordOf(PICKUPS_MOD)}_${gameId(p.id)}`;
export const liesFlag = (p) => (p.appears ? `${gameId(p.id)}Lies` : null);
export function atHere(at, map, age) {
    if (!map || !(map === at.map || map.startsWith(`${at.map}_`)))
        return false;
    return at.age === "both" || !age || age === at.age;
}
