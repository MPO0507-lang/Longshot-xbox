import files from "../data/files.js";
import { At, GAME_NAME, ID, assetFiles, dataDir, list, localized, number, object, optional, readFile, text, parsed } from "../data/read.js";
const FLAG_ID = /^[A-Za-z][A-Za-z0-9_]{0,63}$/;
function readPoint(v, at) {
    const l = list(v, at, { min: 3, max: 3 }).map((x, i) => number(x, at.index(i), { min: -10000, max: 10000 }));
    return [l[0], l[1], l[2]];
}
const flag = (v, at) => text(v, at, { pattern: FLAG_ID });
function readPage(v, at) {
    const o = object(v, at, ["title", "lines"]);
    return {
        title: localized(o.title, at.field("title")),
        lines: list(o.lines, at.field("lines"), { min: 1, max: 12 }).map((l, i) => localized(l, at.field("lines").index(i))),
    };
}
function readFinaleObject(o, at) {
    object(o, at, ["format", "id", "map", "altar", "lore", "credits"]);
    const a = object(o.altar, at.field("altar"), ["at", "lit", "kindled", "look"]);
    const aAt = at.field("altar");
    const look = object(a.look, aAt.field("look"), ["cold", "lit", "grass", "stone"]);
    const name = (k) => text(look[k], aAt.field("look").field(k), { pattern: GAME_NAME });
    const altar = {
        at: readPoint(a.at, aAt.field("at")),
        lit: flag(a.lit, aAt.field("lit")),
        kindled: flag(a.kindled, aAt.field("kindled")),
        look: { cold: name("cold"), lit: name("lit"), grass: name("grass"), stone: name("stone") },
    };
    if (altar.lit === altar.kindled)
        aAt.field("kindled").fail("is its lit flag: the credits would roll as it catches");
    const l = object(o.lore, at.field("lore"), ["title", "text"]);
    const c = object(o.credits, at.field("credits"), ["after", "page", "seen", "pages"]);
    const cAt = at.field("credits");
    const credits = {
        after: optional(c, "after", cAt, (x, a2) => number(x, a2, { min: 0, max: 30 })) ?? 1,
        page: optional(c, "page", cAt, (x, a2) => number(x, a2, { min: 1, max: 20 })) ?? 5,
        seen: flag(c.seen, cAt.field("seen")),
        pages: list(c.pages, cAt.field("pages"), { min: 1, max: 20 }).map((p, i) => readPage(p, cAt.field("pages").index(i))),
    };
    if (credits.seen === altar.lit || credits.seen === altar.kindled)
        cAt.field("seen").fail("is one of the altar's flags");
    return {
        id: text(o.id, at.field("id"), { pattern: ID, max: 32 }),
        map: text(o.map, at.field("map"), { pattern: ID, max: 32 }),
        altar,
        lore: { title: localized(l.title, at.field("lore").field("title")), text: localized(l.text, at.field("lore").field("text")) },
        credits,
    };
}
export const FINALE = { structure: "finale", current: 1, migrate: {}, read: readFinaleObject };
export function readFinaleFile(file, value) {
    return readFile(FINALE, file, value);
}
export const FINALES = "finale";
export function readFinale(read = files.textSync) {
    const found = assetFiles(files.list, dataDir(FINALES), "finale");
    if (found.length > 1)
        new At(found[1]).fail("a campaign has one finale: its ending");
    return found.length ? readFinaleFile(found[0], parsed(found[0], read(found[0]))) : null;
}
export const said = (l, lang) => typeof l === "string" ? l : (l[lang] ?? l[lang.split("-")[0]] ?? l.en ?? Object.values(l)[0] ?? "");
export function pageAt(f, t) {
    const i = Math.floor(Math.max(0, t) / f.credits.page);
    return i < f.credits.pages.length ? i : null;
}
