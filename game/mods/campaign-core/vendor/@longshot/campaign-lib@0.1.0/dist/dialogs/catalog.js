import files from "../data/files.js";
import { MODS } from "../data/mods.js";
import { At, assetFiles, dataDir, parsed } from "../data/read.js";
import { wants } from "../data/siblings.js";
import { NPCS } from "../npcs/catalog.js";
import { readDialogFile } from "./dialog.js";
export const dialogsDir = () => dataDir(NPCS);
const OWN = /^[a-z]/;
function runAll(g) {
    for (;;) {
        const r = g.next();
        if (r.done)
            return r.value;
    }
}
async function runSpread(g, pause) {
    for (;;) {
        const r = g.next();
        if (r.done)
            return r.value;
        await pause();
    }
}
export function readDialogs(known, read = files.textSync, exists = files.exists, list = files.list) {
    return runAll(dialogsRead(known, read, exists, list));
}
export function readDialogsSpread(known, read, pause) {
    return runSpread(dialogsRead(known, read, files.exists, files.list), pause);
}
function* dialogsRead(known, read, exists, list) {
    const out = [];
    const steps = new Map(known.quests.flatMap((q) => q.steps.map((s) => [`${q.id}/${s.id}`, s.npc])));
    const byNpc = new Map();
    const tiers = known.items ? new Set(known.items.flatMap((it) => it.tiers.map((t) => t.id))) : null;
    for (const file of assetFiles(list, dialogsDir(), "dialog")) {
        const d = readDialogFile(file, parsed(file, read(file)));
        const at = new At(file);
        const tier = (name, where) => {
            if (OWN.test(name))
                wants(where, MODS.items, `the tier "${name}" (an item of the game's own, Item_Bottle, needs no items mod)`);
            if (tiers && OWN.test(name) && !tiers.has(name))
                where.fail(`"${name}" is no tier of the campaign's items`);
        };
        const npc = known.npcs.find((n) => n.id === d.npc);
        if (!npc?.takes)
            wants(at.field("npc"), MODS.npcs, `the dialog of the NPC "${d.npc}" (a new character's talk; one of the game's characters taken, "takes", needs no NPCs mod)`);
        if (!npc)
            at.field("npc").fail(`no NPC "${d.npc}" in data/npcs`);
        if (d.turn !== undefined && !npc.takes)
            at.field("turn").fail(`${d.npc} is a new character (its "look"): its talk turns it to Link already; "turn" is for a character of the game's taken ("takes")`);
        if (d.while !== undefined && !npc.takes)
            at.field("while").fail(`${d.npc} is a new character (its "look"): its talk is this dialog alone; "while" is for a character of the game's taken ("takes"), its own talk kept while the flag is clear`);
        const folder = file.split("/").at(-2);
        if (folder !== d.npc)
            at.field("npc").fail(`a dialog is in its NPC's folder: this one is in ${dialogsDir()}/${folder}, not ${dialogsDir()}/${d.npc}`);
        const other = byNpc.get(d.npc);
        if (other)
            at.field("npc").fail(`${other} is "${d.npc}"'s dialog already: one dialog an NPC`);
        byNpc.set(d.npc, file);
        if (d.id !== folder)
            at.field("id").fail(`a dialog's id is its folder's name: "${folder}", not "${d.id}"`);
        const shown = [...new Set(d.triggers.flatMap((t) => (t.when.shown !== undefined ? [t.when.shown] : [])))];
        if (shown.length > 1)
            at.field("triggers").fail(`answers ${shown.length} items shown (${shown.join(", ")}): an NPC's show answers one item (its triggers may differ by their other requirements)`);
        d.triggers.forEach((t, i) => {
            const ta = at.field("triggers").index(i);
            for (const k of ["step", "waiting"]) {
                const s = t.when[k];
                if (s === undefined)
                    continue;
                wants(ta.field("when").field(k), MODS.quests, `the quest step "${s}"`);
                if (!steps.has(s))
                    ta.field("when").field(k).fail(`no step "${s}" in data/quests`);
                else if (steps.get(s) !== d.npc && !(k === "waiting" && steps.get(s) === null))
                    ta.field("when").field(k).fail(`"${s}" is ${steps.get(s) ?? "no NPC"}'s step, not ${d.npc}'s`);
            }
            if (npc.takes && t.when.at !== undefined)
                wants(ta.field("when").field("at"), MODS.npcs, `the action "${t.when.at}" of ${d.npc}'s day (its "day", which the NPCs mod gives the character)`);
            if (npc.takes && t.when.going !== undefined)
                ta.field("when").field("going").fail(`${d.npc} is a character of the game's (its "takes"): the game walks it and does not say where it is going; "at" holds once it is there`);
            for (const k of ["at", "going"]) {
                const place = t.when[k];
                if (place !== undefined && !npc.day.some((a) => a.id === place)) {
                    ta.field("when").field(k).fail(`${d.npc}'s day has no action "${place}" (an action's "id" in its npc.json; a hider's spots are "hide")`);
                }
            }
            if (t.when.won !== undefined)
                wants(ta.field("when").field("won"), MODS.minigames, `a prize of the minigame "${t.when.won}" told in a talk`);
            if (t.when.won !== undefined && npc.talk?.minigame !== t.when.won) {
                ta.field("when").field("won").fail(`${d.npc} hosts ${npc.talk?.minigame ? `"${npc.talk.minigame}"` : "no minigame"}, not "${t.when.won}" (its npc.json's talk.minigame)`);
            }
            if (t.when.won !== undefined && t.ask)
                ta.field("ask").fail("a minigame's prize is given, not asked for");
            if (t.when.won !== undefined && t.uses > 0)
                ta.field("uses").fail("a minigame's prize is told each time it is won: no uses");
            for (const name of Object.keys(t.when.has ?? {}))
                tier(name, ta.field("when").field("has"));
            (t.when.lacks ?? []).forEach((name, j) => tier(name, ta.field("when").field("lacks").index(j)));
            (t.when.wearing ?? []).forEach((name, j) => tier(name, ta.field("when").field("wearing").index(j)));
            if (t.when.shown !== undefined)
                tier(t.when.shown, ta.field("when").field("shown"));
            t.does.gives.forEach((g, j) => {
                if (g.item)
                    tier(g.item, ta.field("does").field("gives").index(j).field("item"));
            });
            t.inquiries.forEach((q, j) => {
                if (q.sound && !exists(q.sound))
                    ta.field("inquiries").index(j).field("sound").fail(`${q.sound} is not in the campaign`);
            });
            for (const k of ["declined", "short"]) {
                (t.ask?.[k] ?? []).forEach((q, j) => {
                    if (q.sound && !exists(q.sound))
                        ta.field("ask").field(k).index(j).field("sound").fail(`${q.sound} is not in the campaign`);
                });
            }
        });
        out.push({ file, d });
        yield;
    }
    for (const npc of known.npcs) {
        if (!npc.talk)
            continue;
        const what = npc.talk.shop ? `sells "${npc.talk.shop}"` : `hosts "${npc.talk.minigame}"`;
        const own = out.find(({ d }) => d.npc === npc.id);
        const where = new At(own?.file ?? `${dialogsDir()}/${npc.id}/dialog.json`);
        if (!own)
            where.fail(`${npc.id} ${what} in its talk (its npc.json's talk) and has no dialog: it wants its words here`);
        else if (npc.talk.minigame && !own.d.triggers.some((t) => t.ask && t.when.step === undefined)) {
            where.field("triggers").fail(`${npc.id} ${what}: a round starts at the yes of a question, so one of its triggers asks ("ask"), on no quest step`);
        }
    }
    for (const [s, npc] of steps) {
        if (npc === null || !known.npcs.some((n) => n.id === npc))
            continue;
        const said = out.some(({ d }) => d.npc === npc && d.triggers.some((t) => t.when.step === s));
        if (!said)
            new At(byNpc.get(npc) ?? `${dialogsDir()}/${npc}/dialog.json`).fail(`the step "${s}" is ${npc}'s: its dialog wants a trigger on it ("when": { "step": "${s}" })`);
    }
    return out.map((r) => r.d);
}
