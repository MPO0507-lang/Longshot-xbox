import files from "../data/files.js";
import { At, GAME_NAME, ID, assetFiles, dataDir, list, number, object, readFile, text, parsed } from "../data/read.js";
import { placementId, readPresence } from "../data/presence.js";
export const MAPEDITS = "mapedits";
export const LAYERS = ["static", "dynamic"];
export const PARAM_TYPES = ["bool", "int", "uint", "float", "int64", "uint64", "double", "string"];
const MAP_NAME = /^[A-Z][A-Za-z0-9]*(_[A-Za-z0-9]+)*$/;
const HASH = /^0x[0-9a-f]{1,16}$/;
const OWN = /^[A-Z][A-Za-z0-9]{0,31}$/;
const PARAM_KEY = /^[A-Za-z][A-Za-z0-9_]{0,63}$/;
function param(v, at) {
    if (typeof v === "boolean")
        return v;
    if (typeof v === "number")
        return number(v, at);
    if (typeof v === "string")
        return text(v, at, { max: 256 });
    return at.fail("wants a text, a number or true/false (a placement's parameter)");
}
function params(v, at) {
    if (v === null || v === undefined || typeof v !== "object" || Array.isArray(v))
        return at.fail("wants an object, a parameter's key to its value");
    const out = {};
    for (const [k, x] of Object.entries(v)) {
        if (!PARAM_KEY.test(k))
            at.field(k).fail("is not a parameter's key (letters, digits and _, as the game writes them)");
        out[k] = param(x, at.field(k));
    }
    return out;
}
function three(v, at) {
    return list(v, at, { min: 3, max: 3 }).map((x, i) => number(x, at.index(i)));
}
function opOf(v, at) {
    const o = object(v, at, ["op", "hash", "path", "value", "type"]);
    const hash = text(o.hash, at.field("hash"), { pattern: HASH });
    const path = o.op === "set" ? text(o.path, at.field("path")) : undefined;
    const dynamic = path?.startsWith("Dynamic/") === true;
    if (o.type !== undefined && !dynamic)
        at.field("type").fail("is for a set of a parameter (a Dynamic/<key> path) only");
    switch (o.op) {
        case "remove":
            return { op: "remove", hash };
        case "set": {
            if (path === "Gyaml")
                return { op: "set", hash, path, value: text(o.value, at.field("value"), { pattern: GAME_NAME }) };
            if (path !== undefined && dynamic) {
                const key = path.slice("Dynamic/".length);
                if (!PARAM_KEY.test(key))
                    return at.field("path").fail("wants Dynamic/<key>, the key a parameter's (letters, digits and _)");
                const value = param(o.value, at.field("value"));
                if (o.type === undefined)
                    return { op: "set", hash, path: `Dynamic/${key}`, value };
                const type = text(o.type, at.field("type"));
                if (!PARAM_TYPES.includes(type))
                    return at.field("type").fail(`wants one of ${PARAM_TYPES.join(", ")}`);
                return { op: "set", hash, path: `Dynamic/${key}`, value, type: type };
            }
            if (path !== "Translate" && path !== "Rotate" && path !== "Scale")
                return at.field("path").fail("wants Translate, Rotate, Scale, Gyaml or Dynamic/<key>");
            return { op: "set", hash, path, value: three(o.value, at.field("value")) };
        }
        case "add": {
            const w = object(o.value, at.field("value"), ["Gyaml", "Translate", "Rotate", "Scale", "Dynamic"]);
            const va = at.field("value");
            const value = {
                Gyaml: text(w.Gyaml, va.field("Gyaml"), { pattern: GAME_NAME }),
                Translate: three(w.Translate, va.field("Translate")),
                Rotate: w.Rotate === undefined ? [0, 0, 0] : three(w.Rotate, va.field("Rotate")),
                Scale: w.Scale === undefined ? [1, 1, 1] : three(w.Scale, va.field("Scale")),
            };
            return { op: "add", hash, value: w.Dynamic === undefined ? value : { ...value, Dynamic: params(w.Dynamic, va.field("Dynamic")) } };
        }
        default:
            return at.field("op").fail("wants remove, set or add");
    }
}
export const MAPEDIT = {
    structure: "mapedit",
    current: 2,
    migrate: { 1: (v) => v },
    read(o, at) {
        object(o, at, ["format", "id", "map", "as", "static", "dynamic", "presence"]);
        const id = text(o.id, at.field("id"), { pattern: ID });
        const map = text(o.map, at.field("map"), { pattern: MAP_NAME });
        const as = o.as === undefined ? undefined : text(o.as, at.field("as"), { pattern: OWN });
        const ops = {};
        for (const layer of LAYERS) {
            const la = at.field(layer);
            ops[layer] = o[layer] === undefined ? [] : list(o[layer], la).map((v, i) => opOf(v, la.index(i)));
            const seen = new Set();
            for (const [i, op] of ops[layer].entries()) {
                const key = op.op === "set" ? `${op.hash} ${op.path}` : op.hash;
                if (seen.has(key))
                    la.index(i).fail(`changes ${key} twice`);
                seen.add(key);
            }
        }
        const pa = at.field("presence");
        const presence = o.presence === undefined ? undefined : list(o.presence, pa, { max: 64 }).map((v, i) => {
            const a = pa.index(i);
            const w = object(v, a, ["hash", "flag", "not"]);
            const hash = text(w.hash ?? a.field("hash").fail("wants the placement's Hash (0x and hex digits)"), a.field("hash"), { pattern: HASH });
            const { hash: _, ...rest } = w;
            return { hash, ...readPresence(rest, a) };
        });
        if (presence !== undefined) {
            if (as !== undefined)
                pa.fail(`is for the game's ${map} itself: a copy made with "as" has placements of its own ids (not yet)`);
            const seen = new Map();
            presence.forEach((p, i) => {
                const other = seen.get(placementId(p.hash));
                if (other !== undefined)
                    pa.index(i).field("hash").fail(`is presence[${other}]'s too: one flag a placement`);
                seen.set(placementId(p.hash), i);
                const removed = LAYERS.some((l) => ops[l].some((op) => op.op === "remove" && placementId(op.hash) === placementId(p.hash)));
                if (removed)
                    pa.index(i).field("hash").fail(`is removed by this edit: a placement removed is never there`);
            });
        }
        const out = as === undefined ? { id, map, ops } : { id, map, as, ops };
        return presence === undefined ? out : { ...out, presence };
    },
};
export function readMapEditFile(file, value) {
    const e = readFile(MAPEDIT, file, value);
    const folder = file.split("/").slice(-2, -1)[0];
    if (folder !== undefined && file.includes("/") && folder !== e.id)
        new At(file).field("id").fail(`is "${e.id}", its folder "${folder}"`);
    return e;
}
export function presenceOf(edits, on) {
    return edits.flatMap((e) => (e.presence ?? []).map((p) => ({ map: e.map, placement: placementId(p.hash), what: `${e.id} ${p.hash}`, there: () => on(p) })));
}
export function readMapEdits(read = files.textSync) {
    let listed;
    try {
        listed = files.list(dataDir(MAPEDITS));
    }
    catch (e) {
        if (e instanceof Error && e.name === "NotFoundError")
            return [];
        throw e;
    }
    return assetFiles(() => listed, dataDir(MAPEDITS), "mapedit").map((file) => readMapEditFile(file, parsed(file, read(file))));
}
export function mapFolder(map) {
    return map.replace(/_(Alternative|MQ)$/, "").replace(/_(Child|Adult)$/, "");
}
export function patchesOf(e, own) {
    const folder = own === undefined ? mapFolder(e.map) : own.split("_")[0];
    const name = own ?? e.map;
    return LAYERS.filter((l) => e.ops[l].length).map((l) => ({
        target: `Banc/${folder}/${name}_${l === "static" ? "Static" : "Dynamic"}.bcett.byml.zs`,
        description: `${e.id}: the campaign's changes to ${own === undefined ? e.map : `${own} (a copy of ${e.map})`}'s ${l} placements`,
        placements: [...e.ops[l]],
    }));
}
