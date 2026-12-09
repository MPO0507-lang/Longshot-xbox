import { FLAG, ID, list, localized, number, object, optional, readFile, text } from "../data/read.js";
import { isGameEnemy } from "./enemy.js";
import { readGift } from "../items/gift.js";
export { readGift };
const point = (v, at, max) => list(v, at, { min: 3, max: 3 }).map((n, i) => number(n, at.index(i), { min: -max, max }));
function readFoe(v, at) {
    const o = object(v, at, ["enemy", "at", "yaw"]);
    const enemy = text(o.enemy, at.field("enemy"));
    if (!ID.test(enemy) && !isGameEnemy(enemy))
        at.field("enemy").fail(`"${enemy}" is neither an enemy of the campaign's nor the game's (Enemy_...)`);
    return { enemy, at: point(o.at, at.field("at"), 100), yaw: optional(o, "yaw", at, (x, a) => number(x, a, { min: -360, max: 360 })) ?? 0 };
}
function readEncounter(o, at) {
    object(o, at, ["format", "id", "name", "arena", "requires", "waves", "sets", "gives", "repeat"]);
    const a = object(o.arena ?? at.field("arena").fail("wants its arena"), at.field("arena"), ["map", "at", "radius"]);
    const waves = list(o.waves, at.field("waves"), { min: 1, max: 8 }).map((w, i) => {
        const wa = at.field("waves").index(i);
        const wo = object(w, wa, ["foes"]);
        return { foes: list(wo.foes, wa.field("foes"), { min: 1, max: 16 }).map((f, k) => readFoe(f, wa.field("foes").index(k))) };
    });
    return {
        id: text(o.id, at.field("id"), { pattern: ID, max: 40 }),
        name: localized(o.name ?? at.field("name").fail("wants its name"), at.field("name")),
        arena: {
            map: text(a.map, at.field("arena").field("map"), { pattern: /^[A-Za-z][A-Za-z0-9_-]{0,63}$/ }),
            at: point(a.at, at.field("arena").field("at"), 100000),
            radius: optional(a, "radius", at.field("arena"), (x, r) => number(x, r, { min: 1, max: 100 })) ?? 8,
        },
        requires: (optional(o, "requires", at, (x, r) => list(x, r, { max: 16 })) ?? []).map((f, i) => text(f, at.field("requires").index(i), { pattern: FLAG })),
        waves,
        sets: (optional(o, "sets", at, (x, r) => list(x, r, { max: 16 })) ?? []).map((f, i) => text(f, at.field("sets").index(i), { pattern: /^:[A-Za-z][A-Za-z0-9._-]{0,63}$/ })),
        gives: (optional(o, "gives", at, (x, r) => list(x, r, { max: 8 })) ?? []).map((g, i) => readGift(g, at.field("gives").index(i))),
        repeat: optional(o, "repeat", at, (x, r) => (typeof x === "boolean" ? x : r.fail("wants true or false"))) ?? false,
    };
}
export const ENCOUNTER = { structure: "encounter", current: 1, migrate: {}, read: readEncounter };
export function readEncounterFile(file, value) {
    return readFile(ENCOUNTER, file, value);
}
