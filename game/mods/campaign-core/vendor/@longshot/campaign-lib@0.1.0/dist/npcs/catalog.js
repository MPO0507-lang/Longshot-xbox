import files from "../data/files.js";
import { MODS } from "../data/mods.js";
import { At, assetFiles, dataDir, parsed } from "../data/read.js";
import { inGame, missing, wants } from "../data/siblings.js";
import { gameId } from "../items/catalog.js";
import { mapsOf, readNpcFile } from "./npc.js";
import { sharingSchedule } from "./names.js";
import { hideFlag } from "../minigames/seek.js";
import { campaignMap } from "../maps/names.js";
export const NPCS = "npcs";
const npcFiles = () => assetFiles(files.list, dataDir(NPCS), "npc");
export const HIDE = "hide";
export function readNpcs(known, read = files.textSync) {
    const read2 = npcFiles().map((file) => ({ file, npc: readNpcFile(file, parsed(file, read(file))) }));
    return checked(read2.map((r) => ({ file: r.file, npc: hiding(r.npc, known.seeks ?? [], new At(r.file)) })), known);
}
export async function readNpcsSpread(known, read, tick) {
    const out = [];
    const names = npcFiles();
    for (const file of names) {
        await tick();
        out.push({ file, npc: hiding(readNpcFile(file, parsed(file, read(file))), known.seeks ?? [], new At(file)) });
    }
    await tick();
    return checked(out, known);
}
export function readTakenNpcs(read = files.textSync, known = {}) {
    return checked(takenOf(npcFiles(), read), known);
}
export async function readTakenNpcsSpread(read, tick, known = {}) {
    const out = [];
    for (const file of npcFiles()) {
        await tick();
        out.push(...takenOf([file], read));
    }
    await tick();
    return checked(out, known);
}
function takenOf(names, read) {
    return names.flatMap((file) => {
        const j = parsed(file, read(file));
        const takes = j !== null && typeof j === "object" && !Array.isArray(j) && j.takes !== undefined;
        return takes ? [{ file, npc: readNpcFile(file, j) }] : [];
    });
}
export function hiding(npc, seeks, at) {
    if (!npc.hide)
        return npc;
    wants(at.field("day"), MODS.minigames, `a day that hides in the seek "${npc.hide}"`);
    const s = seeks.find((x) => x.id === npc.hide);
    if (!s)
        return at.field("day").fail(`hides in "${npc.hide}": no such seek in data/seeks`);
    if (!s.hiders.some((h) => h.npc === npc.id))
        at.field("day").fail(`hides in "${s.id}", which does not name it among its hiders`);
    const spots = s.spots.map((p, k) => ({ id: HIDE, at: 0, map: p.map, gait: s.gait, go: p.at, face: p.face, while: { flag: hideFlag(s.id, npc.id, k) } }));
    return { ...npc, day: [...npc.day, ...spots] };
}
export function checkSeeks(seeks, npcs) {
    for (const s of seeks) {
        s.hiders.forEach((h, i) => {
            const n = npcs.find((x) => x.id === h.npc);
            if (!n)
                return new At(`${dataDir("seeks")}/${s.id}/seek.json`).field("hiders").index(i).field("npc").fail(`no NPC "${h.npc}" in data/npcs`);
            if (n.hide !== s.id)
                new At(`${dataDir("seeks")}/${s.id}/seek.json`).field("hiders").index(i).field("npc").fail(`${h.npc}'s day does not hide in "${s.id}"`);
        });
    }
}
export function asks(npc, at) {
    const inOwn = npc.day.findIndex((a) => campaignMap(a.map));
    if (inOwn >= 0)
        wants(at.field("day"), MODS.maps, `a place of its day in the campaign map "${npc.day[inOwn].map}" (a day in the game's own maps, KakarikoVillage, needs no maps mod)`);
    if (npc.talk?.shop)
        wants(at.field("talk").field("shop"), MODS.shops, `a talk that sells the shop "${npc.talk.shop}"`);
    if (npc.talk?.minigame)
        wants(at.field("talk").field("minigame"), MODS.minigames, `a talk that starts the minigame "${npc.talk.minigame}"`);
    (npc.reacts ?? []).forEach((r, i) => {
        const to = at.field("reacts").index(i).field("to");
        if (!inGame(MODS.items) && !inGame(MODS.quests))
            to.fail(`${missing(MODS.items, `a reaction to "${r.to}" shown or brought`)}, nor the quests mod (${MODS.quests}), which tells a carriable brought`);
    });
}
export function checkTakers(read) {
    const takers = new Map();
    for (const { file, npc } of read) {
        if (!npc.takes)
            continue;
        const other = sharingSchedule(npc.takes.actor)
            .map((a) => takers.get(a))
            .find((x) => x !== undefined);
        if (other) {
            const why = other.actor === npc.takes.actor ? `takes ${other.actor} already` : `takes ${other.actor}, whose schedule file is ${npc.takes.actor}'s too`;
            new At(file).field("takes").field("actor").fail(`${other.file} ${why}: a character's day and talk are its schedule file's, one NPC takes it`);
        }
        takers.set(npc.takes.actor, { file, actor: npc.takes.actor });
    }
}
function checked(read, known) {
    checkTakers(read);
    const ids = new Map();
    for (const { file, npc } of read) {
        const other = ids.get(npc.id);
        if (other)
            new At(file).field("id").fail(`the id "${npc.id}" is ${other}'s too`);
        ids.set(npc.id, file);
        asks(npc, new At(file));
        const t = npc.talk;
        if (t?.shop && known.shops && !known.shops.some((s) => s.id === t.shop))
            new At(file).field("talk").field("shop").fail(`no shop "${t.shop}" in data/shops`);
        if (t?.shop && known.shops?.some((s) => s.id === t.shop && s.way !== "talk"))
            new At(file).field("talk").field("shop").fail(`"${t.shop}" is a ${known.shops.find((s) => s.id === t.shop).way === "shelf" ? "shelf" : "game shop"}, sold by the game's own keeper: no talk sells it`);
        if (t?.minigame && known.minigames && !known.minigames.some((g) => g.id === t.minigame))
            new At(file).field("talk").field("minigame").fail(`no minigame "${t.minigame}" in data/minigames`);
        const need = (f, where) => {
            if (!files.exists(f))
                where.fail(`${f} is not in the campaign`);
        };
        if (npc.voice)
            need(npc.voice, new At(file).field("voice"));
        npc.day.forEach((a, i) => {
            if ("go" in a && a.sound)
                need(a.sound.file, new At(file).field("day").index(i).field("sound").field("file"));
        });
    }
    return read.map((r) => r.npc);
}
export function scheduledIn(npc, map) {
    const acts = npc.day.filter((a) => a.map === map);
    return acts.length > 0 && acts.every((a) => !a.while && !a.out && !("go" in a && (a.pose || a.expression || a.rate !== undefined || a.by)));
}
export function checkMoves(npcs) {
    for (const npc of npcs) {
        if (npc.unseen)
            continue;
        const maps = mapsOf(npc);
        const own = maps.filter((m) => campaignMap(m) && !scheduledIn(npc, m));
        for (const map of own) {
            const acts = npc.day.filter((a) => a.map === map);
            const places = new Set(acts.flatMap((a) => ("go" in a ? [a.go.join(",")] : [])));
            const moving = maps.length > 1 || places.size > 1 || acts.some((a) => !("go" in a) || a.out || a.by);
            const lacking = moving ? acts.find((a) => !npc.moves?.[a.gait]) : undefined;
            if (lacking) {
                new At(`${dataDir(NPCS)}/${npc.id}/npc.json`)
                    .field("moves")
                    .fail(`goes ${maps.length > 1 ? "between maps and places" : `between its places in ${map}`} by ${lacking.gait}: wants its look's move for it (moves.${lacking.gait}), as an NPC always walks; a look with no ${lacking.gait} is given one: another look that has it`);
            }
        }
    }
}
export function copies(npc) {
    if (npc.takes)
        return new Map();
    return new Map(mapsOf(npc).map((map, k) => [map, `${gameId(npc.id)}${k}`]));
}
