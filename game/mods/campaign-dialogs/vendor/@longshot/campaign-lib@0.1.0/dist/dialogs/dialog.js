// The dialog structure, "flame.dialog/2" (game/mods/campaign-dialogs/docs/dialog.md): what an NPC says, as triggers (the moments it speaks:
// a quest's step done or waiting, flags set, the hours, the place of its day it is at, items Link has or lacks, a mask
// he wears, or
// nothing, its everyday words), each a list of inquiries (the lines it says in turn: a text, and with it a sound and an
// animation of the NPC's own), said a number of times at most (`uses`), and what saying it does (items and rupees given,
// flags set or cleared).
import { FLAG, ID, boxed, list, localized, number, object, optional, path, readFile, text } from "../data/read.js";
import { itemName, readGift } from "../items/gift.js";
import { prizeFlag } from "../minigames/catalog.js";
const SOUND = [".wav", ".ogg"];
const CLIP = /^[A-Za-z][A-Za-z0-9_]{0,63}$/;
const STEP = /^[a-z][a-z0-9]*(-[a-z0-9]+)*\/[a-z][a-z0-9]*(-[a-z0-9]+)*$/;
/** An hour of the day, 0 up to 24 (midnight, the day's end: "24:00", nothing past it). */
function readHour(v, at) {
    if (typeof v === "number")
        return number(v, at, { min: 0, max: 24 });
    const m = /^(\d{1,2}):([0-5]\d)$/.exec(text(v, at));
    if (!m || Number(m[1]) > 24 || (Number(m[1]) === 24 && m[2] !== "00"))
        at.fail('wants an hour: "6:30", "18:00" or a whole hour (20), midnight "0:00" or "24:00"');
    return Number(m[1]) + Number(m[2]) / 60;
}
function readInquiry(v, at) {
    // (a bare text is an inquiry of that text alone)
    if (typeof v === "string")
        return { text: boxed(localized(v, at), at) };
    const o = object(v, at, ["text", "sound", "animation", "expression"]);
    const sound = optional(o, "sound", at, (x, a) => path(x, a, SOUND));
    const animation = optional(o, "animation", at, (x, a) => text(x, a, { pattern: CLIP }));
    const expression = optional(o, "expression", at, (x, a) => text(x, a, { pattern: CLIP }));
    return {
        text: boxed(localized(o.text ?? at.field("text").fail("wants what the NPC says"), at.field("text")), at.field("text")),
        ...(sound !== undefined ? { sound } : {}),
        ...(animation !== undefined ? { animation } : {}),
        ...(expression !== undefined ? { expression } : {}),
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
        // (midnight is one hour, written 0 or 24: read as 0 where the hours start and 24 where they end, so "from
        // midnight" and "to midnight" both hold as written. From midnight to midnight the other way round, 24 to 0, is no
        // time at all: refused, as two hours that are the same)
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
    object(o, at, ["format", "id", "npc", "triggers"]);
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
    };
}
/** Version 1's `once: true` is `uses: 1`. */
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
/** The count of a trigger's times said (a trigger of `uses`). */
export const saidFlag = (d, t) => `:said.${d.id}.${t.id}`;
/** Whether `when` holds at `m`. */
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
/** The triggers said at `m` (`shown`: in the NPC's show, its `when.shown` ones; else in its talk, the others), in order: every one that holds whose step is done now (a talk that does two quests' steps
 *  says both), else the first that holds; one said its `uses` times already is passed over. */
export function pick(d, m, shown = false) {
    const fresh = d.triggers.filter((t) => (t.when.shown !== undefined) === shown && !(t.uses > 0 && m.count(saidFlag(d, t)) >= t.uses) && holds(t.when, m));
    const steps = fresh.filter((t) => t.when.step !== undefined);
    if (steps.length)
        return steps;
    return fresh.length ? [fresh[0]] : [];
}
/** The names the content part gives a dialog's pieces in the game, and the runtime reads: by the dialog's place `d`
 *  among the campaign's (sorted by file) and each trigger's place `k` among all of theirs. Content flags and flow ids
 *  are letters and digits, 24 at most. */
export const names = {
    /** Set while Link stands by the NPC and this trigger is the one to say: the NPC's talk takes its branch. */
    say: (k) => `Say${k}`,
    /** Set by the talk as the line shows (its sound and face are the runtime's). */
    line: (k, i) => `Line${k}n${i}`,
    /** Set by the talk as its last line closes. */
    done: (d) => `Done${d}`,
    /** Set by the NPC's show (its `when.shown` triggers' own event) as its last line closes. */
    shownDone: (d) => `Shown${d}`,
    /** Set by a talk that ended with nothing done: a question answered no, or yes without the fee. */
    off: (d) => `Off${d}`,
    /** Set by a talk with no trigger to say (it ends at once). */
    quiet: "Quiet",
    /** The line's message label, in the campaign's talk file. */
    label: (dialog, t, i) => `${dialog.id}_${t.id}_${i}`,
    /** An answer's label: the game names a question's answers by number, a label of four digits in the question's own
     *  file (`ChoiceLabel1` 7: "0007"). `n` from 1, each question's two in a row. */
    answer: (n) => String(n).padStart(4, "0"),
};
/** Every line a trigger may say, each by its place `i` (its flag `Line<k>n<i>`, its label): its inquiries, then its
 *  question's `declined` lines, then its `short` ones. */
export function spoken(t) {
    return [...t.inquiries, ...(t.ask?.declined ?? []), ...(t.ask?.short ?? [])];
}
/** Each dialog's triggers with their place among all the campaign's (`k`), in order. */
export function numbered(dialogs) {
    let k = 0;
    return dialogs.map((dialog, d) => ({ d, dialog, triggers: dialog.triggers.map((t) => ({ k: k++, t })) }));
}
