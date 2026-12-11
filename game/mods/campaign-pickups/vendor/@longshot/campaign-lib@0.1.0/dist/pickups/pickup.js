import files from "../data/files.js";
import { At, GAME_NAME, ID, assetFiles, boxed, dataDir, list, localized, number, object, optional, readFile, text, parsed } from "../data/read.js";
import { gameId, wordOf } from "../items/catalog.js";
import { MODS } from "../data/mods.js";
import { wants } from "../data/siblings.js";
const GAME_MAP = /^[A-Z][A-Za-z0-9_]{0,62}$/;
const PLACEMENT = /^(0x)?[0-9a-fA-F]{16}$/;
function readTakes(v, at) {
    const o = object(v, at, ["map", "placement"]);
    const map = text(o.map, at.field("map"));
    if (/^[a-z]/.test(map))
        at.field("map").fail(`"${map}" is one of the campaign's maps: \`takes\` is for a chest or an item the game placed, in one of its own maps`);
    if (!GAME_MAP.test(map))
        at.field("map").fail(`"${map}" is not a game map's name (KokiriForest)`);
    const placement = text(o.placement ?? at.field("placement").fail("wants its placement's id (16 hex digits: items.checked's location, or mod catalog --maps, gives it)"), at.field("placement"), { pattern: PLACEMENT });
    return { map, placement: placement.replace(/^0x/, "").toLowerCase() };
}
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
const GIVES = (gives, at) => {
    if (!ID.test(gives) && !GAME_NAME.test(gives))
        at.fail(`"${gives}" is neither a tier of the campaign's nor an item of the game's`);
    return gives;
};
function readTakenObject(o, at) {
    object(o, at, ["format", "id", "takes", "gives", "appears", "name", "getMessage", "description", "flag", "at"]);
    if (o.at !== undefined)
        at.field("at").fail("a pickup that takes one of the game's stays where the game placed it: `at` is for a new one");
    const gives = optional(o, "gives", at, (x, a) => GIVES(text(x, a), a));
    const name = optional(o, "name", at, localized);
    const getMessage = optional(o, "getMessage", at, (x, a) => boxed(localized(x, a), a));
    const description = optional(o, "description", at, localized);
    const texts = [name, getMessage, description].some((t) => t !== undefined);
    if (texts && gives === undefined)
        at.field("gives").fail("wants what it gives: the get box's words are given with it (left out, the game's item and its own words stay)");
    if (texts && name === undefined)
        at.field("name").fail("wants the get box's title too (or no words of ours at all: the given item's own)");
    if (texts && getMessage === undefined)
        at.field("getMessage").fail("wants the get box's words too (or no words of ours at all: the given item's own)");
    const flag = optional(o, "flag", at, (x, a) => text(x, a, { pattern: FLAG_ID }));
    const appears = optional(o, "appears", at, (x, a) => text(x, a, { pattern: FLAG_ID }));
    if (appears !== undefined && appears === flag)
        at.field("appears").fail(`"${appears}" is its own flag, set once it is opened: the flag it waits for is another`);
    return {
        id: text(o.id, at.field("id"), { pattern: ID, max: 24 }),
        takes: readTakes(o.takes, at.field("takes")),
        ...(gives !== undefined ? { gives } : {}),
        ...(name !== undefined ? { name } : {}),
        ...(getMessage !== undefined ? { getMessage } : {}),
        ...(description !== undefined ? { description } : {}),
        ...(flag !== undefined ? { flag } : {}),
        ...(appears !== undefined ? { appears } : {}),
    };
}
function readPickupObject(o, at) {
    object(o, at, ["format", "id", "gives", "appears", "name", "getMessage", "description", "flag", "at"]);
    const description = optional(o, "description", at, localized);
    const gives = GIVES(text(o.gives, at.field("gives")), at.field("gives"));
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
export const PICKUP = {
    structure: "pickup",
    current: 2,
    migrate: { 1: (v) => v },
    read: (o, at) => ("takes" in o ? { taken: readTakenObject(o, at) } : { placed: readPickupObject(o, at) }),
};
export function readPickupFile(file, value) {
    const r = readFile(PICKUP, file, value);
    if ("taken" in r)
        new At(file).field("takes").fail("takes one of the game's: not a pickup lying in a map");
    return r.placed;
}
export function readTakenPickupFile(file, value) {
    const r = readFile(PICKUP, file, value);
    if ("placed" in r)
        new At(file).field("takes").fail("wants the chest or item of the game's it takes");
    return r.taken;
}
export const PICKUPS = "pickups";
export const PICKUPS_MOD = MODS.pickups;
export function readPickups(read = files.textSync, tiers) {
    return readAllPickups(read, tiers).placed;
}
export function readAllPickups(read = files.textSync, tiers) {
    const all = assetFiles(files.list, dataDir(PICKUPS), "pickup").map((file) => ({ file, read: readFile(PICKUP, file, parsed(file, read(file))) }));
    const placed = all.flatMap((r) => ("placed" in r.read ? [{ file: r.file, pickup: r.read.placed }] : []));
    const taken = all.flatMap((r) => ("taken" in r.read ? [{ file: r.file, pickup: r.read.taken }] : []));
    checkPickups(placed, tiers, taken);
    return { placed: placed.map((r) => r.pickup), taken: taken.map((r) => r.pickup) };
}
export function checkPickups(all, tiers, taken = []) {
    const ids = new Map();
    const flags = new Map();
    const places = new Map();
    for (const { file, pickup: p } of taken) {
        if (ids.has(p.id))
            new At(file).field("id").fail(`the id "${p.id}" is ${ids.get(p.id)}'s too`);
        ids.set(p.id, file);
        if (p.flag !== undefined) {
            if (flags.has(p.flag))
                new At(file).field("flag").fail(`the flag "${p.flag}" is ${flags.get(p.flag)}'s too`);
            flags.set(p.flag, file);
        }
        if (places.has(p.takes.placement))
            new At(file).field("takes.placement").fail(`${p.takes.placement} is taken by ${places.get(p.takes.placement)} already`);
        places.set(p.takes.placement, file);
        if (p.gives === undefined)
            continue;
        if (/^[a-z]/.test(p.gives))
            wants(new At(file).field("gives"), MODS.items, `the tier "${p.gives}" (one of the game's own items, Item_Bomb, needs no items mod)`);
        if (tiers && /^[a-z]/.test(p.gives) && !tiers.has(p.gives))
            new At(file).field("gives").fail(`"${p.gives}" is no tier of the campaign's items (the game's items are named as the game names them: Item_Bomb)`);
    }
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
export const takenLocation = (p) => `${p.takes.map}/${p.takes.placement}`;
export const takenCopied = (p) => p.gives !== undefined && p.name !== undefined;
export const gameOpenedFlag = (p) => `IsTreasureBoxOpen.${BigInt(`0x${p.takes.placement}`).toString()}`;
export function atHere(at, map, age) {
    if (!map || !(map === at.map || map.startsWith(`${at.map}_`)))
        return false;
    return at.age === "both" || !age || age === at.age;
}
