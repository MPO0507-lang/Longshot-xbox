import { FLAG, GAME_NAME, ID, list, localized, number, object, optional, readFile, text, } from "../data/read.js";
import { itemName, readGift } from "../items/gift.js";
export { itemName, readGift };
const GAME_FLAG = /^[A-Za-z][A-Za-z0-9_.]{0,63}$/;
const MAP = /^([a-z][a-z0-9]*(-[a-z0-9]+)*|[A-Z][A-Za-z0-9]*(_[A-Za-z0-9]+)*)$/;
function readNeeds(v, at) {
    const o = object(v, at, ["map", "flags", "items", "rupees", "brought"]);
    const map = optional(o, "map", at, (x, a) => text(x, a, { pattern: MAP, max: 64 }));
    const items = {};
    if (o.items !== undefined) {
        const ia = at.field("items");
        const named = o.items !== null && typeof o.items === "object" && !Array.isArray(o.items) ? Object.keys(o.items) : [];
        for (const [k, n] of Object.entries(object(o.items, ia, named)))
            items[itemName(k, ia)] = number(n, ia.field(k), { min: 1, max: 999, whole: true });
    }
    return {
        ...(map !== undefined ? { map } : {}),
        flags: (optional(o, "flags", at, (x, a) => list(x, a, { max: 16 })) ?? []).map((f, i) => text(f, at.field("flags").index(i), { pattern: FLAG })),
        items,
        rupees: optional(o, "rupees", at, (x, a) => number(x, a, { min: 1, max: 999, whole: true })) ?? 0,
        brought: (optional(o, "brought", at, (x, a) => list(x, a, { min: 1, max: 4 })) ?? []).map((c, i) => text(c, at.field("brought").index(i), { pattern: ID, max: 24 })),
    };
}
function readLog(v, at) {
    const o = object(v, at, ["text", "next"]);
    const next = optional(o, "next", at, localized);
    return { text: localized(o.text ?? at.field("text").fail("wants what happened"), at.field("text")), ...(next !== undefined ? { next } : {}) };
}
function readStep(v, at) {
    const o = object(v, at, ["id", "npc", "needs", "takes", "past", "sets", "gives", "hands", "log"]);
    const npc = o.npc === undefined ? null : text(o.npc, at.field("npc"));
    if (npc !== null && !ID.test(npc) && GAME_NAME.test(npc)) {
        at.field("npc").fail(`"${npc}" is a character of the game's: a step is done in the talk of an NPC of data/npcs. Take it with an npc.json of its own ("takes": { "actor": "${npc}", "map", "placement" }: it stays the game's but for what that file states) and name that NPC's id here`);
    }
    if (npc !== null && !ID.test(npc))
        at.field("npc").fail(`"${npc}" is not an NPC's id (lower-case words joined by "-")`);
    const takes = optional(o, "takes", at, (x, a) => {
        if (typeof x !== "boolean")
            a.fail("wants true or false");
        return x;
    }) ?? true;
    const step = {
        id: text(o.id, at.field("id"), { pattern: ID, max: 40 }),
        npc,
        needs: optional(o, "needs", at, readNeeds) ?? { flags: [], items: {}, rupees: 0, brought: [] },
        takes,
        past: (optional(o, "past", at, (x, a) => list(x, a, { min: 1, max: 16 })) ?? []).map((f, i) => text(f, at.field("past").index(i), { pattern: FLAG })),
        sets: (optional(o, "sets", at, (x, a) => list(x, a, { max: 16 })) ?? []).map((f, i) => text(f, at.field("sets").index(i), { pattern: FLAG })),
        gives: (optional(o, "gives", at, (x, a) => list(x, a, { max: 8 })) ?? []).map((g, i) => readGift(g, at.field("gives").index(i))),
        hands: (optional(o, "hands", at, (x, a) => list(x, a, { min: 1, max: 4 })) ?? []).map((c, i) => text(c, at.field("hands").index(i), { pattern: ID, max: 24 })),
        ...(o.log !== undefined ? { log: readLog(o.log, at.field("log")) } : {}),
    };
    if (npc === null && step.needs.map === undefined && !step.needs.flags.length && !Object.keys(step.needs.items).length && !step.needs.rupees && !step.needs.brought.length) {
        at.fail("a step with no npc is done by itself once what it needs is there: it wants needs (a map reached, a flag, an item)");
    }
    if (npc === null && step.past.length)
        at.field("past").fail("a step with no npc is done by itself: it has no talk to go past");
    if (npc === null && step.needs.brought.length)
        at.field("needs").field("brought").fail("a step with no npc: nobody to bring it to");
    return step;
}
function readQuest(o, at) {
    object(o, at, ["format", "id", "name", "kind", "requires", "steps", "writesGameFlags"]);
    const kind = optional(o, "kind", at, (x, a) => {
        if (x !== "main" && x !== "side")
            a.fail(`wants "main" or "side"`);
        return x;
    }) ?? "side";
    const steps = list(o.steps, at.field("steps"), { min: 1, max: 32 }).map((x, i) => readStep(x, at.field("steps").index(i)));
    const writesAt = at.field("writesGameFlags");
    const writes = (optional(o, "writesGameFlags", at, (x, a) => list(x, a, { min: 1, max: 16 })) ?? []).map((f, i) => text(f, writesAt.index(i), { pattern: GAME_FLAG }));
    writes.forEach((f, i) => {
        if (writes.indexOf(f) !== i)
            writesAt.index(i).fail(`"${f}" is there twice`);
        if (!steps.some((s) => s.sets.includes(f)))
            writesAt.index(i).fail(`"${f}": no step sets it (a step's sets)`);
    });
    steps.forEach((s, i) => s.sets.forEach((f, j) => {
        if (!f.startsWith(":") && !writes.includes(f)) {
            at.field("steps").index(i).field("sets").index(j).fail(`"${f}" is one of the game's own flags: a quest writes the game's story only when its file says so, "writesGameFlags": ["${f}"] (it can skip or replay the game's events: quest.md), or name a flag of the campaign's (":${f}")`);
        }
    }));
    const seen = new Set();
    steps.forEach((s, i) => {
        if (seen.has(s.id))
            at.field("steps").index(i).field("id").fail(`the step "${s.id}" is there twice`);
        seen.add(s.id);
    });
    return {
        id: text(o.id, at.field("id"), { pattern: ID, max: 40 }),
        name: localized(o.name ?? at.field("name").fail("wants its name"), at.field("name")),
        kind,
        requires: (optional(o, "requires", at, (x, a) => list(x, a, { max: 16 })) ?? []).map((f, i) => text(f, at.field("requires").index(i), { pattern: FLAG })),
        steps,
        writesGameFlags: writes,
    };
}
function fromV1(o) {
    if (!Array.isArray(o.steps))
        return o;
    const steps = o.steps.map((s) => {
        if (s === null || typeof s !== "object" || Array.isArray(s))
            return s;
        const { says: _says, waiting: _waiting, ...rest } = s;
        return rest;
    });
    return { ...o, steps };
}
export const QUEST = { structure: "quest", current: 6, migrate: { 1: fromV1, 2: (o) => o, 3: (o) => o, 4: (o) => o, 5: (o) => o }, read: readQuest };
export function readQuestFile(file, value) {
    return readFile(QUEST, file, value);
}
