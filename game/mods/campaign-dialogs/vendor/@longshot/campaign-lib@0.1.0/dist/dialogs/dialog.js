import { FLAG, ID, boxed, list, localized, number, object, optional, path, readFile, text } from "../data/read.js";
import { itemName, readGift } from "../items/gift.js";
import { prizeFlag } from "../minigames/catalog.js";
const SOUND = [".wav", ".ogg"];
const CLIP = /^[A-Za-z][A-Za-z0-9_]{0,63}$/;
const STEP = /^[a-z][a-z0-9]*(-[a-z0-9]+)*\/[a-z][a-z0-9]*(-[a-z0-9]+)*$/;
function readHour(v, at) {
    if (typeof v === "number")
        return number(v, at, { min: 0, max: 24 });
    const m = /^(\d{1,2}):([0-5]\d)$/.exec(text(v, at));
    if (!m || Number(m[1]) > 24 || (Number(m[1]) === 24 && m[2] !== "00"))
        at.fail('wants an hour: "6:30", "18:00" or a whole hour (20), midnight "0:00" or "24:00"');
    return Number(m[1]) + Number(m[2]) / 60;
}
function readInquiry(v, at) {
    if (typeof v === "string")
        return { text: boxed(localized(v, at), at) };
    const o = object(v, at, ["text", "sound", "animation", "expression"]);
    const sound = optional(o, "sound", at, (x, a) => path(x, a, SOUND));
    const animation = optional(o, "animation", at, (x, a) => text(x, a, { pattern: CLIP }));
    if (o.expression !== undefined) {
        at.field("expression").fail("a line's face is not shown yet: the line shows in the game's talk, an event, and a mod's face (actors.expression) plays in play only; the line's animation (\"animation\", the talk's own ASName) plays");
    }
    return {
        text: boxed(localized(o.text ?? at.field("text").fail("wants what the NPC says"), at.field("text")), at.field("text")),
        ...(sound !== undefined ? { sound } : {}),
        ...(animation !== undefined ? { animation } : {}),
    };
}
function readFlags(v, at) {
    return list(v, at, { min: 1, max: 16 }).map((f, i) => text(f, at.index(i), { pattern: FLAG }));
}
function readWhen(v, at) {
    const o = object(v, at, ["step", "waiting", "flags", "unset", "hours", "at", "going", "has", "lacks", "wearing", "shown", "won", "prize"]);
    const step = optional(o, "step", at, (x, a) => text(x, a, { pattern: STEP }));
    const waiting = optional(o, "waiting", at, (x, a) => text(x, a, { pattern: STEP }));
    if (step !== undefined && waiting !== undefined)
        at.fail('one of "step" (done now) and "waiting" (still needs)');
    const flags = optional(o, "flags", at, readFlags);
    const unset = optional(o, "unset", at, readFlags);
    const hours = optional(o, "hours", at, (x, a) => {
        const [f, t] = list(x, a, { min: 2, max: 2 }).map((h, i) => readHour(h, a.index(i)));
        if (f === t || (f === 24 && t === 0))
            a.fail("wants two different hours");
        return [f === 24 ? 0 : f, t === 0 ? 24 : t];
    });
    const place = optional(o, "at", at, (x, a) => text(x, a, { pattern: ID }));
    const going = optional(o, "going", at, (x, a) => text(x, a, { pattern: ID }));
    const has = optional(o, "has", at, (x, a) => {
        const m = object(x, a, Object.keys((x ?? {})));
        const out = {};
        for (const [k, n] of Object.entries(m))
            out[itemName(k, a)] = number(n, a.field(k), { min: 1, max: 999, whole: true });
        if (!Object.keys(out).length)
            a.fail("names no item");
        return out;
    });
    const lacks = optional(o, "lacks", at, (x, a) => list(x, a, { min: 1, max: 16 }).map((i, n) => itemName(i, a.index(n))));
    const wearing = optional(o, "wearing", at, (x, a) => list(x, a, { min: 1, max: 16 }).map((i, n) => itemName(i, a.index(n))));
    const shown = optional(o, "shown", at, (x, a) => itemName(x, a));
    const won = optional(o, "won", at, (x, a) => text(x, a, { pattern: ID, max: 40 }));
    const prize = optional(o, "prize", at, (x, a) => number(x, a, { min: 1, max: 8, whole: true }));
    if (won !== undefined && prize === undefined)
        at.field("prize").fail('wants which of the minigame\'s prizes the win owes (1: its first)');
    if (prize !== undefined && won === undefined)
        at.field("won").fail("wants the minigame whose prize it is");
    if (won !== undefined && shown !== undefined)
        at.field("won").fail("a show is Link's: a minigame won is its host's own talk");
    return {
        ...(step !== undefined ? { step } : {}),
        ...(waiting !== undefined ? { waiting } : {}),
        ...(flags !== undefined ? { flags } : {}),
        ...(unset !== undefined ? { unset } : {}),
        ...(hours !== undefined ? { hours } : {}),
        ...(going !== undefined ? { going } : {}),
        ...(place !== undefined ? { at: place } : {}),
        ...(has !== undefined ? { has } : {}),
        ...(lacks !== undefined ? { lacks } : {}),
        ...(wearing !== undefined ? { wearing } : {}),
        ...(shown !== undefined ? { shown } : {}),
        ...(won !== undefined ? { won, prize } : {}),
    };
}
function readDoes(v, at) {
    const o = object(v, at, ["gives", "set", "clear"]);
    const own = (k) => (optional(o, k, at, (x, a) => list(x, a, { min: 1, max: 16 })) ?? []).map((f, i) => {
        const s = text(f, at.field(k).index(i), { pattern: FLAG });
        if (!s.startsWith(":"))
            at.field(k).index(i).fail("the campaign sets its own flags only (\":id\")");
        return s;
    });
    return {
        gives: (optional(o, "gives", at, (x, a) => list(x, a, { min: 1, max: 8 })) ?? []).map((g, i) => readGift(g, at.field("gives").index(i))),
        set: own("set"),
        clear: own("clear"),
    };
}
const NOTHING = { gives: [], set: [], clear: [] };
function readAsk(v, at) {
    const o = object(v, at, ["yes", "no", "declined", "short"]);
    const lines = (k) => optional(o, k, at, (x, a) => list(x, a, { min: 1, max: 8 }).map((q, i) => readInquiry(q, a.index(i)))) ?? [];
    return {
        yes: localized(o.yes ?? at.field("yes").fail("wants Link's answer that says yes"), at.field("yes")),
        no: localized(o.no ?? at.field("no").fail("wants Link's answer that says no"), at.field("no")),
        declined: lines("declined"),
        short: lines("short"),
    };
}
function readTrigger(v, at) {
    const o = object(v, at, ["id", "when", "inquiries", "ask", "uses", "does"]);
    const ask = optional(o, "ask", at, readAsk);
    const when = optional(o, "when", at, readWhen) ?? {};
    if (ask && when.shown !== undefined)
        at.field("ask").fail("a show asks nothing: the NPC's answer to an item shown is its lines and what it does");
    return {
        id: text(o.id, at.field("id"), { pattern: ID, max: 32 }),
        when,
        inquiries: list(o.inquiries, at.field("inquiries"), { min: 1, max: 16 }).map((x, i) => readInquiry(x, at.field("inquiries").index(i))),
        ...(ask !== undefined ? { ask } : {}),
        uses: optional(o, "uses", at, (x, a) => number(x, a, { min: 1, max: 999, whole: true })) ?? 0,
        does: optional(o, "does", at, readDoes) ?? NOTHING,
    };
}
function readDialog(o, at) {
    object(o, at, ["format", "id", "npc", "triggers", "turn", "while"]);
    const triggers = list(o.triggers, at.field("triggers"), { min: 1, max: 64 }).map((x, i) => readTrigger(x, at.field("triggers").index(i)));
    const seen = new Set();
    triggers.forEach((t, i) => {
        if (seen.has(t.id))
            at.field("triggers").index(i).field("id").fail(`"${t.id}" twice: a trigger's id is its own`);
        seen.add(t.id);
    });
    return {
        id: text(o.id, at.field("id"), { pattern: ID, max: 20 }),
        npc: text(o.npc, at.field("npc"), { pattern: ID, max: 20 }),
        triggers,
        ...(o.turn !== undefined ? { turn: o.turn === true || o.turn === false ? o.turn : at.field("turn").fail("is true or false") } : {}),
        ...(o.while !== undefined ? { while: text(o.while, at.field("while"), { pattern: FLAG }) } : {}),
    };
}
function fromV1(o) {
    if (!Array.isArray(o.triggers))
        return o;
    const triggers = o.triggers.map((t) => {
        if (t === null || typeof t !== "object" || Array.isArray(t))
            return t;
        const { once, ...rest } = t;
        return once === true ? { ...rest, uses: 1 } : once === false ? rest : t;
    });
    return { ...o, triggers };
}
export const DIALOG = { structure: "dialog", current: 2, migrate: { 1: fromV1 }, read: readDialog };
export function readDialogFile(file, value) {
    return readFile(DIALOG, file, value);
}
export const saidFlag = (d, t) => `:said.${d.id}.${t.id}`;
export function holds(when, m) {
    if (when.step !== undefined && !m.done.includes(when.step))
        return false;
    if (when.waiting !== undefined && !m.waiting.includes(when.waiting))
        return false;
    if (when.flags && !when.flags.every(m.flag))
        return false;
    if (when.unset && when.unset.some(m.flag))
        return false;
    if (when.hours) {
        const [from, to] = when.hours;
        const inside = from < to ? m.hour >= from && m.hour < to : m.hour >= from || m.hour < to;
        if (!inside)
            return false;
    }
    if (when.at !== undefined && when.at !== m.at)
        return false;
    if (when.going !== undefined && when.going !== m.going)
        return false;
    if (when.has && Object.entries(when.has).some(([item, n]) => m.held(item) < n))
        return false;
    if (when.lacks && when.lacks.some((item) => m.held(item) > 0))
        return false;
    if (when.wearing && !when.wearing.some(m.wears))
        return false;
    if (when.shown !== undefined && m.held(when.shown) < 1)
        return false;
    if (when.won !== undefined && m.count(prizeFlag(when.won)) !== when.prize)
        return false;
    return true;
}
export function pick(d, m, shown = false) {
    const fresh = d.triggers.filter((t) => (t.when.shown !== undefined) === shown && !(t.uses > 0 && m.count(saidFlag(d, t)) >= t.uses) && holds(t.when, m));
    const steps = fresh.filter((t) => t.when.step !== undefined);
    if (steps.length)
        return steps;
    return fresh.length ? [fresh[0]] : [];
}
export const names = {
    say: (k) => `Say${k}`,
    line: (k, i) => `Line${k}n${i}`,
    done: (d) => `Done${d}`,
    shownDone: (d) => `Shown${d}`,
    off: (d) => `Off${d}`,
    quiet: "Quiet",
    under: (d) => `Under${d}`,
    label: (dialog, t, i) => `${dialog.id}_${t.id}_${i}`,
    answer: (n) => String(n).padStart(4, "0"),
};
export const underReads = (d, i) => (d.while.startsWith(":") ? `:${names.under(i)}` : d.while);
export function spoken(t) {
    return [...t.inquiries, ...(t.ask?.declined ?? []), ...(t.ask?.short ?? [])];
}
export function numbered(dialogs) {
    let k = 0;
    return dialogs.map((dialog, d) => ({ d, dialog, triggers: dialog.triggers.map((t) => ({ k: k++, t })) }));
}
