// The data API's reader: every structure of the campaign's data (data/**/*.json) is read through it, so a file that
// breaks its structure's API says where and why, and an older version of a structure is brought to the current one.
//
// Every data file names its structure and version first: `"format": "flame.<structure>/<version>"`. A structure's
// version changes only for a change that would break a reader (a field renamed, removed, or its meaning changed);
// adding an optional field keeps the version. Each structure keeps a migration from each older version to the next,
// so a file written years ago still reads. See game/campaign-lib/docs/data.md.
/** A broken file: the file, the path inside it, and what its structure wants there. */
export class DataError extends Error {
    file;
    at;
    why;
    constructor(file, at, why) {
        super(`${file}${at ? ` at ${at}` : ""}: ${why}`);
        this.file = file;
        this.at = at;
        this.why = why;
    }
}
/** A place in a data file, for the reads of one structure: each read names the path it reads. */
export class At {
    file;
    path;
    constructor(file, path = "") {
        this.file = file;
        this.path = path;
    }
    /** A field of this object. */
    field(name) {
        return new At(this.file, this.path ? `${this.path}.${name}` : name);
    }
    /** An entry of this list. */
    index(i) {
        return new At(this.file, `${this.path}[${i}]`);
    }
    fail(why) {
        throw new DataError(this.file, this.path, why);
    }
}
/** A data file's text as JSON. Text that is not JSON (a trailing comma, a missing quote) is a broken file like any
 *  other: said with the file's name, which the parser's own error does not have. */
export function parsed(file, text) {
    try {
        return JSON.parse(text);
    }
    catch (e) {
        return new At(file).fail(`is not JSON: ${e instanceof Error ? e.message : String(e)}`);
    }
}
/** An object, whose fields are only those named: a field the structure does not have is a mistake (a typo, or a
 *  field of a newer version), said with its name. `x-` fields are the author's own notes, never read. */
export function object(v, at, fields) {
    if (v === null || typeof v !== "object" || Array.isArray(v))
        at.fail("wants an object");
    const o = v;
    for (const k of Object.keys(o)) {
        if (!fields.includes(k) && !k.startsWith("x-"))
            at.fail(`has no field "${k}" (it has ${fields.join(", ")})`);
    }
    return o;
}
export function text(v, at, opts = {}) {
    if (typeof v !== "string" || v.length === 0)
        at.fail("wants a text");
    if (opts.max !== undefined && v.length > opts.max)
        at.fail(`wants at most ${opts.max} characters`);
    if (opts.pattern && !opts.pattern.test(v))
        at.fail(`"${v}" is not of the form ${opts.pattern.source}`);
    return v;
}
export function number(v, at, opts = {}) {
    if (typeof v !== "number" || !Number.isFinite(v))
        at.fail("wants a number");
    if (opts.whole && !Number.isInteger(v))
        at.fail("wants a whole number");
    if (opts.min !== undefined && v < opts.min)
        at.fail(`wants at least ${opts.min}`);
    if (opts.max !== undefined && v > opts.max)
        at.fail(`wants at most ${opts.max}`);
    return v;
}
export function list(v, at, opts = {}) {
    if (!Array.isArray(v))
        at.fail("wants a list");
    const l = v;
    if (opts.min !== undefined && l.length < opts.min)
        at.fail(`wants at least ${opts.min} entries`);
    if (opts.max !== undefined && l.length > opts.max)
        at.fail(`wants at most ${opts.max} entries`);
    return l;
}
/** A field that may be left out: `undefined` then, else its value read by `read`. */
export function optional(o, name, at, read) {
    const v = o[name];
    return v === undefined ? undefined : read(v, at.field(name));
}
export function localized(v, at) {
    if (typeof v === "string")
        return text(v, at, { max: 200 });
    const o = object(v, at, Object.keys(v));
    const out = {};
    for (const [k, t] of Object.entries(o)) {
        if (!/^[a-z]{2}(-[A-Z]{2})?$/.test(k))
            at.fail(`"${k}" is not a language code ("en", "fr", "pt-BR")`);
        out[k] = text(t, at.field(k), { max: 200 });
    }
    if (!out.en)
        at.fail('wants its English text ("en"), the one other languages fall back to');
    return out;
}
/** The game's message box: the characters a line holds, and the lines a box shows. The game does not wrap a
 *  message's text: a line past the box's width runs off it (seen in the game, 2026-12-03). */
export const BOX_WIDTH = 46;
export const BOX_LINES = 3;
/** A text broken into the message box's lines at word boundaries, its author's own breaks kept (a word wider than a
 *  line stays whole: `boxed` refuses one). */
export function wrapLines(s) {
    const lines = [];
    for (const part of s.split("\n")) {
        let line = "";
        for (const word of part.split(/ +/).filter((w) => w.length)) {
            if (line && line.length + 1 + word.length > BOX_WIDTH) {
                lines.push(line);
                line = word;
            }
            else
                line = line ? `${line} ${word}` : word;
        }
        lines.push(line);
    }
    return lines;
}
/** A text broken into the message box's lines (`wrapLines`), checked to fit: no word wider than a line, no more
 *  lines than a box shows. */
export function boxed(v, at) {
    const wrap = (s, a) => {
        const wide = s.split(/[ \n]+/).find((w) => w.length > BOX_WIDTH);
        if (wide)
            a.fail(`has a word wider than the message box (${BOX_WIDTH} characters): "${wide}"`);
        const lines = wrapLines(s);
        if (lines.length > BOX_LINES)
            a.fail(`takes ${lines.length} lines, more than the message box's ${BOX_LINES} lines: split it into another line`);
        return lines.join("\n");
    };
    if (typeof v === "string")
        return wrap(v, at);
    return Object.fromEntries(Object.entries(v).map(([k, t]) => [k, wrap(t, at.field(k))]));
}
/** A file of the asset's own, written from the data file's folder (`icons/tier-1.png` in
 *  `data/items/ember-blade/item.json`), read as its path in the campaign (`data/items/ember-blade/icons/tier-1.png`):
 *  every file of an asset is in its folder. */
export function path(v, at, ext) {
    const p = text(v, at, { pattern: /^[a-z0-9_][a-z0-9_./-]*$/, max: 200 });
    if (p.split("/").some((part) => part === "" || part === "." || part === ".."))
        at.fail("is not a path inside the asset's folder");
    if (!ext.some((e) => p.endsWith(e)))
        at.fail(`wants a ${ext.join(" or ")} file`);
    const dir = at.file.includes("/") ? at.file.slice(0, at.file.lastIndexOf("/") + 1) : "";
    return dir + p;
}
/** Where the campaign's data folder is for this mod's reads: `data/` from the campaign's root, nothing from a submod
 *  anchored at it (`anchor = "data"`: its reads are the data folder's own). */
let dataRoot = "data/";
/** A folder of the campaign's data (`items`), as this mod reads it: `data/items` from the root, `items` from a submod. */
export const dataDir = (dir) => dataRoot + dir;
/** This mod is a submod anchored at the campaign's data folder: called first, before any read. */
export function anchoredAtData() {
    dataRoot = "";
}
/** A structure's files under `dir`: each asset a folder of its own, `<dir>/<id>/<kind>.json` (`data/npcs/smith/npc.json`),
 *  sorted; a folder's other JSON (an enemy's `rig.json`) is not one. `list` is files.list. */
export function assetFiles(list, dir, kind) {
    return list(dir)
        .filter((f) => {
        const rest = f.startsWith(`${dir}/`) ? f.slice(dir.length + 1).split("/") : [];
        return rest.length === 2 && rest[1] === `${kind}.json`;
    })
        .sort();
}
/** An id of the campaign's: lower case words with `-` (`ember-blade`), unique among its structure's files. */
export const ID = /^[a-z][a-z0-9]*(-[a-z0-9]+)*$/;
/** A name of the game's (an actor, an item): letters, digits and `_` (`Weapon_Sword_Kokiri`). */
export const GAME_NAME = /^[A-Za-z][A-Za-z0-9_]{0,62}$/;
/** A flag a structure names: the campaign's own (`:SmithDone`, `:wins.ember-pool-dive`: kept with the playthrough,
 *  src/state/flags.ts) or the game's by its name (`Event.Something`). */
export const FLAG = /^(:[A-Za-z][A-Za-z0-9._-]{0,63}|[A-Za-z][A-Za-z0-9_.]{0,63})$/;
/** A data file of a structure: its `format` read, brought to the current version, then read. Its top may also name its
 *  JSON Schema (`$schema`), which no structure reads. */
export function readFile(versions, file, value) {
    const at = new At(file);
    if (value === null || typeof value !== "object" || Array.isArray(value))
        at.fail("wants an object");
    let o = value;
    // (a file may name its JSON Schema, for an editor to check it as it is written: `"$schema": "<the schema's address>"`
    // at its top, as the structures' schemas allow. It is the file's own, not the structure's: dropped here, before any
    // version's reader. Nowhere deeper, where the schemas do not allow it either)
    if ("$schema" in o) {
        if (typeof o.$schema !== "string" || !o.$schema)
            at.field("$schema").fail("wants its JSON Schema's address, a text");
        const { $schema: _schema, ...rest } = o;
        o = rest;
    }
    const format = o.format;
    const m = typeof format === "string" ? /^flame\.([a-z]+)\/([1-9][0-9]*)$/.exec(format) : null;
    if (!m)
        return at.field("format").fail(`wants "flame.${versions.structure}/${versions.current}" first`);
    if (m[1] !== versions.structure)
        at.field("format").fail(`is a ${m[1]}, not a ${versions.structure}`);
    let version = Number(m[2]);
    if (version > versions.current) {
        at.field("format").fail(`is version ${version}: this campaign's systems read up to ${versions.current} (update them)`);
    }
    while (version < versions.current) {
        const step = versions.migrate[version];
        if (!step)
            at.field("format").fail(`version ${version} has no migration (the oldest kept is newer)`);
        o = { ...step(o), format: `flame.${versions.structure}/${version + 1}` };
        version += 1;
    }
    return versions.read(o, at);
}
