// The quest structure, "flame.quest/4" (game/mods/campaign-quests/docs/quest.md): steps in order, each done by talking to its NPC once what
// it needs is there; a step takes what it asks for, sets flags and gives a reward. Its progress is kept with the
// playthrough. What the NPC says is its dialog's (data/npcs/<id>/dialog.json: a trigger on the step), not the quest's. What the
// game's quest log says of it (the Mapmaking toolbox: the game's Threads of Time) is each step's `log`.
import { FLAG, GAME_NAME, ID, list, localized, number, object, optional, readFile, text, } from "../data/read.js";
import { itemName, readGift } from "../items/gift.js";
export { itemName, readGift };
const OWN = /^:[A-Za-z][A-Za-z0-9._-]{0,63}$/;
function readNeeds(v, at) {
    const o = object(v, at, ["flags", "items", "rupees", "brought"]);
    const items = {};
    if (o.items !== undefined) {
        const ia = at.field("items");
        // (its keys are the items' names: any, once it is known to be an object)
        const named = o.items !== null && typeof o.items === "object" && !Array.isArray(o.items) ? Object.keys(o.items) : [];
        for (const [k, n] of Object.entries(object(o.items, ia, named)))
            items[itemName(k, ia)] = number(n, ia.field(k), { min: 1, max: 999, whole: true });
    }
    return {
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
    if (npc !== null && !ID.test(npc) && !GAME_NAME.test(npc))
        at.field("npc").fail(`"${npc}" is neither an NPC of the campaign's nor a character of the game's`);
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
        // (the campaign's own flags only: the game's are the game's to set)
        sets: (optional(o, "sets", at, (x, a) => list(x, a, { max: 16 })) ?? []).map((f, i) => text(f, at.field("sets").index(i), { pattern: OWN })),
        gives: (optional(o, "gives", at, (x, a) => list(x, a, { max: 8 })) ?? []).map((g, i) => readGift(g, at.field("gives").index(i))),
        hands: (optional(o, "hands", at, (x, a) => list(x, a, { min: 1, max: 4 })) ?? []).map((c, i) => text(c, at.field("hands").index(i), { pattern: ID, max: 24 })),
        ...(o.log !== undefined ? { log: readLog(o.log, at.field("log")) } : {}),
    };
    // (done by itself: with something to wait for, or it would be done the moment it is next)
    if (npc === null && !step.needs.flags.length && !Object.keys(step.needs.items).length && !step.needs.rupees && !step.needs.brought.length) {
        at.fail("a step with no npc is done by itself once what it needs is there: it wants needs (a flag, an item)");
    }
    // (gone past: a talk's step; a step done by itself has no talk to go past, its needs are what it waits for)
    if (npc === null && step.past.length)
        at.field("past").fail("a step with no npc is done by itself: it has no talk to go past");
    // (brought to its NPC: a step with no one has no one to put it down by)
    if (npc === null && step.needs.brought.length)
        at.field("needs").field("brought").fail("a step with no npc: nobody to bring it to");
    return step;
}
function readQuest(o, at) {
    object(o, at, ["format", "id", "name", "kind", "requires", "steps"]);
    const kind = optional(o, "kind", at, (x, a) => {
        if (x !== "main" && x !== "side")
            a.fail(`wants "main" or "side"`);
        return x;
    }) ?? "side";
    const steps = list(o.steps, at.field("steps"), { min: 1, max: 32 }).map((x, i) => readStep(x, at.field("steps").index(i)));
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
    };
}
/** Version 1's steps had their words, `says` and `waiting`: they are the NPC's dialog's now (data/npcs/<id>/dialog.json, a trigger on
 *  the step), not carried over. */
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
/** Version 3 added the quest's `kind` and its steps' `log` (the game's quest log), version 4 a step's `past`, all
 *  optional: a version-2 or version-3 file is one of version 4 as it is. */
export const QUEST = { structure: "quest", current: 4, migrate: { 1: fromV1, 2: (o) => o, 3: (o) => o }, read: readQuest };
export function readQuestFile(file, value) {
    return readFile(QUEST, file, value);
}
