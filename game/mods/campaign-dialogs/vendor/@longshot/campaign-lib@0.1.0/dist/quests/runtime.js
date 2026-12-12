import { state } from "longshot/game";
import * as log from "longshot/log";
import { getFlag, setAnyFlag, setFlag } from "../flags/client.js";
import { addRupees, giveItem, holds, rupees, takeItem } from "../items/purse.js";
import { broughtFlag } from "./carriable.js";
import { progressFlag } from "./catalog.js";
import { inMap } from "../maps/names.js";
function mapNow() {
    try {
        return state().map ?? null;
    }
    catch {
        return null;
    }
}
export const stepsDone = (q) => getFlag(progressFlag(q));
export const nextStep = (q) => q.steps[stepsDone(q)] ?? null;
export function stillNeeds(campaign, q, step, spent) {
    if (step.needs.map !== undefined && !inMap(mapNow(), step.needs.map))
        return `needs Link in ${step.needs.map}`;
    const flags = [...new Set([...(stepsDone(q) === 0 ? q.requires : []), ...step.needs.flags])].filter((f) => getFlag(f) === 0);
    if (flags.length)
        return `needs ${flags.join(", ")}`;
    const away = step.needs.brought.filter((c) => getFlag(broughtFlag(c)) === 0);
    if (away.length)
        return `needs ${away.join(", ")} brought`;
    for (const [item, n] of Object.entries(step.needs.items)) {
        const h = Math.max(0, holds(campaign, item) - (spent?.items.get(item) ?? 0));
        if (h < n)
            return `needs ${n} ${item} (has ${h})`;
    }
    if (step.needs.rupees) {
        const had = rupees();
        if (had === null)
            return "Link is not in play";
        const r = Math.max(0, had - (spent?.rupees ?? 0));
        if (r < step.needs.rupees)
            return `needs ${step.needs.rupees} rupees (has ${r})`;
    }
    return null;
}
export function stepsOf(campaign, quests, npc) {
    const ready = [];
    const waiting = [];
    for (const q of quests) {
        const step = nextStep(q);
        if (!step || step.npc !== npc)
            continue;
        (stillNeeds(campaign, q, step) ? waiting : ready).push(`${q.id}/${step.id}`);
    }
    return { ready, waiting };
}
export function talkForQuests(campaign, quests, npc, only) {
    return doSteps(campaign, quests, npc, only);
}
export const gonePast = (step) => step.npc !== null && step.past.length > 0 && step.past.every((f) => getFlag(f) !== 0);
export function stepsByThemselves(campaign, quests) {
    const done = [];
    const spent = { items: new Map(), rupees: 0 };
    for (;;) {
        const more = [...doSteps(campaign, quests, null, undefined, spent), ...passSteps(campaign, quests)];
        if (!more.length)
            return done;
        done.push(...more);
    }
}
function passSteps(campaign, quests) {
    const done = [];
    for (const q of quests) {
        const step = nextStep(q);
        if (!step || !gonePast(step))
            continue;
        if (stepsDone(q) === 0 && q.requires.some((f) => getFlag(f) === 0))
            continue;
        if (!setFlag(progressFlag(q), stepsDone(q) + 1))
            continue;
        finish(campaign, step);
        log.info(`${q.id}: ${step.id} gone past (${step.past.join(", ")}): done with no talk (${stepsDone(q)} of ${q.steps.length})`);
        done.push(`${q.id}/${step.id}`);
    }
    return done;
}
function finish(campaign, step) {
    for (const c of step.needs.brought)
        setFlag(broughtFlag(c), 1);
    for (const f of step.sets)
        setAnyFlag(f, 1);
    for (const g of step.gives) {
        if (g.item)
            giveItem(campaign, g.item, g.count);
        if (g.rupees)
            addRupees(g.rupees);
    }
}
function doSteps(campaign, quests, npc, only, spent = { items: new Map(), rupees: 0 }) {
    const done = [];
    for (const q of quests) {
        const step = nextStep(q);
        if (!step || step.npc !== npc || stillNeeds(campaign, q, step, spent))
            continue;
        if (only && !only.includes(`${q.id}/${step.id}`))
            continue;
        if (!setFlag(progressFlag(q), stepsDone(q) + 1))
            continue;
        if (step.takes) {
            for (const [item, n] of Object.entries(step.needs.items)) {
                takeItem(campaign, item, n);
                spent.items.set(item, (spent.items.get(item) ?? 0) + n);
            }
            if (step.needs.rupees) {
                addRupees(-step.needs.rupees);
                spent.rupees += step.needs.rupees;
            }
        }
        finish(campaign, step);
        log.info(`${q.id}: ${step.id} done (${stepsDone(q)} of ${q.steps.length})`);
        done.push(`${q.id}/${step.id}`);
    }
    return done;
}
export function resetQuest(q) {
    setFlag(progressFlag(q), 0);
    for (const s of q.steps)
        for (const f of [...s.sets.filter((f) => f.startsWith(":")), ...s.needs.brought.map(broughtFlag)])
            setFlag(f, 0);
}
