import files from "../data/files.js";
import { At, ID, assetFiles, dataDir, list, localized, number, object, optional, readFile, text, parsed } from "../data/read.js";
import { MODS } from "../data/mods.js";
import { wants } from "../data/siblings.js";
const MAP = /^[a-z][a-z0-9-]{0,63}$/;
const ACTOR = /^[A-Z][A-Za-z0-9_]{0,63}$/;
function point(v, at, min = -10000, max = 10000) {
    const p = list(v, at, { min: 3, max: 3 }).map((n, i) => number(n, at.index(i), { min, max }));
    return [p[0], p[1], p[2]];
}
function readCarriable(o, at) {
    object(o, at, ["format", "id", "name", "mesh", "scale", "offset", "by", "home", "within", "lost", "wakes"]);
    const ha = at.field("home");
    const h = object(o.home ?? ha.fail("wants where it lies until carried"), ha, ["map", "at"]);
    return {
        id: text(o.id, at.field("id"), { pattern: ID, max: 24 }),
        name: localized(o.name ?? at.field("name").fail("wants its name"), at.field("name")),
        mesh: text(o.mesh ?? at.field("mesh").fail("wants its look (a .glb of its folder)"), at.field("mesh"), { pattern: /\.glb$/ }),
        scale: optional(o, "scale", at, (x, a) => number(x, a, { min: 0.05, max: 20 })) ?? 1,
        offset: optional(o, "offset", at, (x, a) => point(x, a, -5, 5)) ?? [0, 0, 0],
        by: optional(o, "by", at, (x, a) => text(x, a, { pattern: ACTOR })) ?? "Animal_Cucco",
        home: { map: text(h.map, ha.field("map"), { pattern: MAP }), at: point(h.at, ha.field("at")) },
        within: optional(o, "within", at, (x, a) => number(x, a, { min: 0.5, max: 20 })) ?? 2.5,
        lost: optional(o, "lost", at, (x, a) => number(x, a, { min: 1, max: 1000 })) ?? 15,
        wakes: optional(o, "wakes", at, (x, a) => number(x, a, { min: 0.5, max: 20 })) ?? 3,
    };
}
export const CARRIABLE = { structure: "carriable", current: 1, migrate: {}, read: readCarriable };
export function readCarriableFile(file, value) {
    const c = readFile(CARRIABLE, file, value);
    return { ...c, mesh: `${file.slice(0, file.lastIndexOf("/") + 1)}${c.mesh}` };
}
export const CARRIABLES = "carriables";
export function hasCarriables() {
    try {
        return files.list(dataDir(CARRIABLES)).length > 0;
    }
    catch {
        return false;
    }
}
export function carriableAsks(c, file) {
    wants(new At(file).field("home").field("map"), MODS.maps, `a carriable's home in the campaign map "${c.home.map}"`);
}
export function readCarriables(read = files.textSync) {
    if (!hasCarriables())
        return [];
    const out = [];
    const ids = new Map();
    for (const file of assetFiles(files.list, dataDir(CARRIABLES), "carriable")) {
        const c = readCarriableFile(file, parsed(file, read(file)));
        carriableAsks(c, file);
        if (ids.has(c.id))
            new At(file).field("id").fail(`the id "${c.id}" is ${ids.get(c.id)}'s too`);
        ids.set(c.id, file);
        out.push(c);
    }
    return out;
}
export const broughtFlag = (id) => `:brought.${id}`;
