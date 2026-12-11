import files from "../data/files.js";
import { At, GAME_NAME, ID, list, localized, number, object, optional, readFile, text } from "../data/read.js";
import { wants } from "../data/siblings.js";
import { MODS } from "../data/mods.js";
import { gameWay, minigameFiles } from "./catalog.js";
const GAME_MAP = /^[A-Z][A-Za-z0-9]*(_[A-Za-z0-9]+)*_(Child|Adult)(_(Alternative|MQ))?$/;
const HASH = /^0x[0-9a-f]{1,16}$/;
const ROUND_ONLY = ["kind", "fee", "time", "origin", "targets", "requires", "throw", "music", "win", "lose"];
export const gameMapName = (map) => map.replace(/_(Alternative|MQ)$/, "").replace(/_(Child|Adult)$/, "");
export const giverId = (hash) => hash.slice(2).padStart(16, "0");
function readGamePrize(v, at) {
    const o = object(v, at, ["gives", "item", "count", "rupees"]);
    if (o.rupees !== undefined)
        at.field("rupees").fail("is a round's prize: a game minigame's event gives an item (give a rupee item)");
    const gives = text(o.gives ?? at.field("gives").fail("wants the item the game's event gives as the prize (Item_Scale_Silver)"), at.field("gives"), { pattern: GAME_NAME });
    const item = text(o.item ?? at.field("item").fail("wants what it gives instead: a tier of the campaign's or an item of the game's"), at.field("item"));
    if (!ID.test(item) && !GAME_NAME.test(item))
        at.field("item").fail(`"${item}" is neither a tier of the campaign's nor an item of the game's`);
    const count = optional(o, "count", at, (x, a) => number(x, a, { min: 1, max: 999, whole: true }));
    return { gives, item, ...(count !== undefined ? { count } : {}) };
}
function readGameMinigame(o, at) {
    object(o, at, ["format", "id", "name", "way", "host", "map", "giver", "prizes", ...ROUND_ONLY]);
    if (o.way !== "game")
        at.field("way").fail('wants "game" (a round of the campaign\'s is ./minigame.ts\'s)');
    for (const k of ROUND_ONLY)
        if (o[k] !== undefined)
            at.field(k).fail(`is a round's: a game minigame (way "game") keeps the game's own`);
    const host = optional(o, "host", at, (x, a) => text(x, a, { pattern: GAME_NAME }));
    if (host !== undefined && !/^[A-Z]/.test(host))
        at.field("host").fail("is the game's own host, by its actor's name (Npc_Zora_002)");
    const giver = optional(o, "giver", at, (x, a) => text(x, a, { pattern: HASH }));
    const prizes = list(o.prizes, at.field("prizes"), { min: 1, max: 8 }).map((x, i) => readGamePrize(x, at.field("prizes").index(i)));
    prizes.forEach((p, i) => {
        const other = prizes.findIndex((q) => q.gives === p.gives);
        if (other < i)
            at.field("prizes").index(i).field("gives").fail(`is prize ${other}'s too: one prize an item the game gives`);
    });
    return {
        id: text(o.id, at.field("id"), { pattern: ID, max: 40 }),
        name: localized(o.name ?? at.field("name").fail("wants its name"), at.field("name")),
        way: "game",
        ...(host !== undefined ? { host } : {}),
        map: text(o.map ?? at.field("map").fail("wants the game map it is played in, with its age (ZoraDomain_Child)"), at.field("map"), { pattern: GAME_MAP }),
        ...(giver !== undefined ? { giver } : {}),
        prizes,
    };
}
const GAME_MINIGAME = { structure: "minigame", current: 2, migrate: { 1: (o) => o }, read: readGameMinigame };
export function readGameMinigameFile(file, value) {
    return readFile(GAME_MINIGAME, file, value);
}
export function readGameMinigames(items, rounds, read = files.textSync) {
    const tiers = new Set(items.flatMap((it) => it.tiers.map((t) => t.id)));
    const ids = new Set(rounds.map((r) => r.id));
    const prizes = new Map();
    return minigameFiles(read)
        .filter((f) => gameWay(f.value))
        .map(({ file, value }) => {
        const g = readGameMinigameFile(file, value);
        const at = new At(file);
        if (ids.has(g.id))
            at.field("id").fail(`the id "${g.id}" is another minigame's too`);
        ids.add(g.id);
        g.prizes.forEach((p, i) => {
            const pat = at.field("prizes").index(i);
            if (/^[a-z]/.test(p.item)) {
                wants(pat.field("item"), MODS.items, `the tier "${p.item}" (a prize of the game's own, Item_Heart, needs no items mod)`);
                if (!tiers.has(p.item))
                    pat.field("item").fail(`"${p.item}" is no tier of the campaign's items`);
            }
            const key = `${g.map} ${g.giver ?? ""} ${p.gives}`;
            const other = prizes.get(key);
            if (other)
                pat.field("gives").fail(`is ${other}'s prize too (the same map and giver): one file a prize`);
            prizes.set(key, file);
        });
        return g;
    });
}
