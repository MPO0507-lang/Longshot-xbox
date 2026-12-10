import files from "../data/files.js";
import { At, assetFiles, dataDir, parsed } from "../data/read.js";
import { wants } from "../data/siblings.js";
import { readQuestFile } from "./quest.js";
import { MODS } from "../data/mods.js";
export const QUESTS = "quests";
export const QUESTS_MOD = MODS.quests;
export function readQuests(known, read = files.textSync, list = files.list) {
    const tiers = new Set(known.items.flatMap((it) => it.tiers.map((t) => t.id)));
    const carriables = new Set((known.carriables ?? []).map((c) => c.id));
    const npcs = new Set(known.npcs.map((n) => n.id));
    const ids = new Map();
    const out = [];
    const handed = new Map();
    const wanted = new Map();
    for (const file of assetFiles(list, dataDir(QUESTS), "quest")) {
        const q = readQuestFile(file, parsed(file, read(file)));
        const other = ids.get(q.id);
        if (other)
            new At(file).field("id").fail(`the id "${q.id}" is ${other}'s too`);
        ids.set(q.id, file);
        q.steps.forEach((s, i) => {
            const at = new At(file).field("steps").index(i);
            if (s.npc !== null && !npcs.has(s.npc))
                wants(at.field("npc"), MODS.npcs, `a step done with the NPC "${s.npc}" (a step with no npc, done by itself, or with a character of the game's taken, its npc.json's "takes", needs no NPCs mod)`);
            if (s.needs.map !== undefined && /^[a-z]/.test(s.needs.map))
                wants(at.field("needs").field("map"), MODS.maps, `the campaign map "${s.needs.map}" reached (a map of the game's own, KakarikoVillage, needs no maps mod)`);
            for (const name of Object.keys(s.needs.items))
                if (/^[a-z]/.test(name))
                    wants(at.field("needs").field("items").field(name), MODS.items, `the tier "${name}" (an item of the game's own, Item_Bottle, needs no items mod)`);
            s.gives.forEach((g, k) => {
                if (g.item && /^[a-z]/.test(g.item))
                    wants(at.field("gives").index(k).field("item"), MODS.items, `the tier "${g.item}" (a gift of the game's own, Item_Heart, or rupees, needs no items mod)`);
            });
            if (s.npc !== null && !npcs.has(s.npc))
                at.field("npc").fail(`no NPC "${s.npc}" in data/npcs`);
            for (const name of [...Object.keys(s.needs.items), ...s.gives.flatMap((g) => (g.item ? [g.item] : []))])
                if (/^[a-z]/.test(name) && !tiers.has(name))
                    at.fail(`"${name}" is no tier of the campaign's items`);
            for (const c of [...s.hands, ...s.needs.brought])
                if (known.carriables && !carriables.has(c))
                    at.fail(`"${c}" is no carriable of the campaign's (data/carriables)`);
            const here = `${q.id}/${s.id}`;
            for (const c of s.hands) {
                if (handed.has(c))
                    at.field("hands").fail(`"${c}" is handed by ${handed.get(c)} already: one step hands a carriable`);
                handed.set(c, here);
            }
            for (const c of s.needs.brought) {
                if (wanted.has(c))
                    at.field("needs").field("brought").fail(`"${c}" is brought to ${wanted.get(c)} already: one step wants a carriable`);
                wanted.set(c, here);
            }
        });
        out.push(q);
    }
    return out;
}
export const progressFlag = (q) => `:quest.${q.id}`;
