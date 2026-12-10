import files from "../data/files.js";
import { At, FLAG, ID, assetFiles, dataDir, list, localized, number, object, optional, readFile, text, parsed } from "../data/read.js";
const FLAG_ID = /^[A-Za-z][A-Za-z0-9_]{0,63}$/;
const OWN = /^:[A-Za-z][A-Za-z0-9_]{0,63}$/;
const COLOUR = /^#[0-9a-fA-F]{6}([0-9a-fA-F]{2})?$/;
export const STYLE = { title: "#ffb347", line: "#ffffff", box: "#000000c8" };
const flag = (v, at) => text(v, at, { pattern: FLAG });
function readPage(v, at) {
    const o = object(v, at, ["title", "lines"]);
    return {
        title: localized(o.title, at.field("title")),
        lines: list(o.lines, at.field("lines"), { min: 1, max: 12 }).map((l, i) => localized(l, at.field("lines").index(i))),
    };
}
function readStyle(v, at) {
    const o = object(v, at, ["title", "line", "box"]);
    const colour = (k) => optional(o, k, at, (x, a) => text(x, a, { pattern: COLOUR })) ?? STYLE[k];
    return { title: colour("title"), line: colour("line"), box: colour("box") };
}
function readFinaleObject(o, at) {
    object(o, at, ["format", "id", "when", "credits"]);
    const when = flag(o.when, at.field("when"));
    const c = object(o.credits, at.field("credits"), ["after", "page", "seen", "pages", "style"]);
    const cAt = at.field("credits");
    const credits = {
        after: optional(c, "after", cAt, (x, a2) => number(x, a2, { min: 0, max: 30 })) ?? 1,
        page: optional(c, "page", cAt, (x, a2) => number(x, a2, { min: 1, max: 20 })) ?? 5,
        seen: text(c.seen, cAt.field("seen"), { pattern: OWN }),
        pages: list(c.pages, cAt.field("pages"), { min: 1, max: 20 }).map((p, i) => readPage(p, cAt.field("pages").index(i))),
        style: optional(c, "style", cAt, readStyle) ?? STYLE,
    };
    if (credits.seen === when)
        cAt.field("seen").fail("is the flag the credits wait for (`when`): they would never roll");
    return { id: text(o.id, at.field("id"), { pattern: ID, max: 32 }), when, credits };
}
function fromV1(o) {
    const { map: _map, altar, lore: _lore, ...rest } = o;
    const kindled = altar !== null && typeof altar === "object" && !Array.isArray(altar) ? altar.kindled : undefined;
    return kindled === undefined ? rest : { ...rest, when: kindled };
}
function fromV2(o) {
    const own = (v) => (typeof v === "string" ? (FLAG_ID.test(v) ? `:${v}` : `::${v}`) : v);
    const c = o.credits !== null && typeof o.credits === "object" && !Array.isArray(o.credits) ? o.credits : undefined;
    const when = own(o.when);
    const seen = c ? own(c.seen) : undefined;
    return { ...o, ...(when !== undefined ? { when } : {}), ...(c && seen !== undefined ? { credits: { ...c, seen } } : {}) };
}
export const FINALE = { structure: "finale", current: 3, migrate: { 1: fromV1, 2: fromV2 }, read: readFinaleObject };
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
