import files from "../data/files.js";
import { At, assetFiles, dataDir, parsed } from "../data/read.js";
import { wants } from "../data/siblings.js";
import { campaignMap } from "../maps/names.js";
import { gameId } from "../items/catalog.js";
import { readEncounterFile } from "./encounter.js";
import { isGameEnemy, readEnemyEntry } from "./enemy.js";
import { readBonesFile } from "./bones.js";
import { MODS } from "../data/mods.js";
export const ENEMIES = "enemies";
export const ENCOUNTERS = "encounters";
export const BATTLES_MOD = MODS.battles;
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
export function checkClips(e, bones, at) {
    const names = Object.keys(bones.clips).join(", ") || "none";
    e.moves.forEach((m, i) => {
        let on = null;
        m.steps.forEach((st, k) => {
            const a = at.field("moves").index(i).field("steps").index(k);
            if (st.step === "clip") {
                const clip = bones.clips[st.clip];
                if (!clip && !e.mesh?.rig)
                    a.field("clip").fail(`"${st.clip}" is not a clip of ${e.bones} (it has ${names})`);
                on = clip ? { name: st.clip, clip } : null;
            }
            else if (st.step === "wait" && st.mark !== undefined) {
                const w = a.field("wait");
                const o = on;
                if (!o)
                    return w.fail(`waits on a clip of its rig: a move waits on a clip of ${e.bones} (it has ${names}), or in seconds`);
                if (st.mark === "end") {
                    if (o.clip.loop)
                        w.fail(`waits for the end of "${o.name}", which loops: the move would never go on`);
                }
                else if (!o.clip.marks.some((x) => x.name === st.mark)) {
                    w.fail(`"${st.mark}" is not a mark of its clip "${o.name}" (it has ${o.clip.marks.map((x) => x.name).join(", ") || "none"})`);
                }
            }
        });
    });
    for (const [name, cues] of Object.entries(e.cues)) {
        cues.forEach((c, i) => {
            if (c.mark === undefined)
                return;
            const a = at.field("cues").field(name).index(i).field("mark");
            const clip = bones.clips[name];
            if (!clip)
                a.fail(`a mark is a clip's of ${e.bones}: it has no clip "${name}" (it has ${names})`);
            if (!clip.marks.some((x) => x.name === c.mark))
                a.fail(`"${c.mark}" is not a mark of the clip "${name}" (it has ${clip.marks.map((x) => x.name).join(", ") || "none"})`);
        });
    }
}
export function readBattles(read = files.textSync, items) {
    return runAll(battlesRead(read, items));
}
export function readBattlesSpread(read, pause, items) {
    return runSpread(battlesRead(read, items), pause);
}
export function checkPrizes(enc, items, at) {
    const tiers = new Set(items.flatMap((it) => it.tiers.map((t) => t.id)));
    enc.gives.forEach((g, i) => {
        if (g.item && /^[a-z]/.test(g.item) && !tiers.has(g.item))
            at.field("gives").index(i).field("item").fail(`"${g.item}" is no tier of the campaign's items`);
    });
}
function* battlesRead(read, items) {
    const enemies = [];
    const taken = [];
    const ids = new Map();
    const takenIds = new Map();
    const takers = new Map();
    for (const file of assetFiles(files.list, dataDir(ENEMIES), "enemy")) {
        const r = readEnemyEntry(file, parsed(file, read(file)));
        const id = "taken" in r ? r.taken.id : r.enemy.id;
        const other = ids.get(id) ?? takenIds.get(id);
        if (other)
            new At(file).field("id").fail(`the id "${id}" is ${other}'s too`);
        if ("taken" in r) {
            const twin = takers.get(r.taken.takes);
            if (twin)
                new At(file).field("takes").fail(`${twin} takes ${r.taken.takes} already`);
            takers.set(r.taken.takes, file);
            takenIds.set(id, file);
            taken.push(r.taken);
            yield;
            continue;
        }
        const e = r.enemy;
        ids.set(e.id, file);
        const at = new At(file);
        const need = (f, where) => {
            if (!files.exists(f))
                where.fail(`${f} is not in the campaign`);
        };
        if (e.mesh?.file)
            need(e.mesh.file, at.field("mesh").field("file"));
        if (e.mesh?.rig)
            need(e.mesh.rig, at.field("mesh").field("rig"));
        for (const [k, f] of Object.entries(e.sounds))
            need(f, at.field("sounds").field(k));
        e.moves.forEach((m, i) => m.steps.forEach((st, k) => {
            if (st.step === "spawn")
                need(st.mesh, at.field("moves").index(i).field("steps").index(k).field("spawn"));
        }));
        if (e.bones) {
            need(e.bones, at.field("bones"));
            yield;
            checkClips(e, readBonesFile(e.bones, parsed(e.bones, read(e.bones))), at);
        }
        enemies.push(e);
        yield;
    }
    const encounters = [];
    const encIds = new Map();
    for (const file of assetFiles(files.list, dataDir(ENCOUNTERS), "encounter")) {
        const enc = readEncounterFile(file, parsed(file, read(file)));
        const twin = encIds.get(enc.id);
        if (twin)
            new At(file).field("id").fail(`the id "${enc.id}" is ${twin}'s too`);
        encIds.set(enc.id, file);
        if (campaignMap(enc.arena.map))
            wants(new At(file).field("arena").field("map"), MODS.maps, `an arena in the campaign map "${enc.arena.map}" (one in a map of the game's own, KakarikoVillage, needs no maps mod)`);
        enc.gives.forEach((g, i) => {
            if (g.item && /^[a-z]/.test(g.item))
                wants(new At(file).field("gives").index(i).field("item"), MODS.items, `the tier "${g.item}" (a prize of the game's own, Item_Heart, or rupees, needs no items mod)`);
        });
        if (items)
            checkPrizes(enc, items, new At(file));
        enc.waves.forEach((w, i) => w.foes.forEach((f, k) => {
            const at = new At(file).field("waves").index(i).field("foes").index(k).field("enemy");
            const t = taken.find((x) => x.id === f.enemy);
            if (t)
                at.fail(`"${f.enemy}" takes the game's ${t.takes}: name the game's enemy ("${t.takes}"), every one of which it changes`);
            if (!isGameEnemy(f.enemy) && !ids.has(f.enemy))
                at.fail(`no enemy "${f.enemy}" in the enemies`);
        }));
        encounters.push(enc);
        yield;
    }
    return { enemies, encounters, taken };
}
export const spawnType = (enemy) => (isGameEnemy(enemy) ? enemy : `:${gameId(enemy)}`);
export const wonFlag = (enc) => `:won.${enc.id}`;
