import files from "longshot/files";
import { PREFIX, formatPrefix, parseFormat, prefixKnown, prefixRefused, written } from "./format.js";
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
export class At {
    file;
    path;
    constructor(file, path = "") {
        this.file = file;
        this.path = path;
    }
    field(name) {
        return new At(this.file, this.path ? `${this.path}.${name}` : name);
    }
    index(i) {
        return new At(this.file, `${this.path}[${i}]`);
    }
    fail(why) {
        throw new DataError(this.file, this.path, why);
    }
}
export function parsed(file, text) {
    try {
        return JSON.parse(text);
    }
    catch (e) {
        return new At(file).fail(`is not JSON: ${e instanceof Error ? e.message : String(e)}`);
    }
}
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
export function optional(o, name, at, read) {
    const v = o[name];
    return v === undefined ? undefined : read(v, at.field(name));
}
export function localized(v, at) {
    if (typeof v === "string")
        return text(v, at, { max: 200 });
    if (v === null || typeof v !== "object" || Array.isArray(v))
        at.fail('wants a text, or one for each language ({ "en": "...", "fr": "..." })');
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
export const BOX_WIDTH = 46;
export const BOX_LINES = 3;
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
export function path(v, at, ext) {
    const p = text(v, at, { pattern: /^[a-z0-9_][a-z0-9_./-]*$/, max: 200 });
    if (p.split("/").some((part) => part === "" || part === "." || part === ".."))
        at.fail("is not a path inside the asset's folder");
    if (!ext.some((e) => p.endsWith(e)))
        at.fail(`wants a ${ext.join(" or ")} file`);
    const dir = at.file.includes("/") ? at.file.slice(0, at.file.lastIndexOf("/") + 1) : "";
    return dir + p;
}
let dataRoot = "data/";
export const dataDir = (dir) => dataRoot + dir;
export function anchoredAtData() {
    dataRoot = "";
}
export function assetFiles(list, dir, kind) {
    return list(dir)
        .filter((f) => {
        const rest = f.startsWith(`${dir}/`) ? f.slice(dir.length + 1).split("/") : [];
        return rest.length === 2 && rest[1] === `${kind}.json`;
    })
        .sort();
}
export const ID = /^[a-z][a-z0-9]*(-[a-z0-9]+)*$/;
export const GAME_NAME = /^[A-Za-z][A-Za-z0-9_]{0,62}$/;
export const FLAG = /^(:[A-Za-z][A-Za-z0-9._-]{0,63}|[A-Za-z][A-Za-z0-9_.]{0,63})$/;
export const settingsFile = () => dataDir("campaign/campaign.json");
const SETTINGS = {
    structure: "campaign",
    current: 1,
    migrate: {},
    read: (o, at) => {
        object(o, at, ["format", "prefix"]);
        return { prefix: optional(o, "prefix", at, (v, a) => text(v, a, { pattern: PREFIX, max: 24 })) ?? null };
    },
};
export function readSettings(textOf) {
    if (textOf === null) {
        formatPrefix(null);
        return { prefix: null };
    }
    const file = settingsFile();
    const value = parsed(file, textOf);
    const given = value !== null && typeof value === "object" && !Array.isArray(value) ? value.prefix : undefined;
    formatPrefix(typeof given === "string" && PREFIX.test(given) ? given : null);
    const settings = readFile(SETTINGS, file, value);
    formatPrefix(settings.prefix);
    return settings;
}
export function settingsRead() {
    if (prefixKnown())
        return;
    const file = settingsFile();
    let there;
    try {
        there = files.exists(file);
    }
    catch (e) {
        if (e.name !== "ContextError")
            throw e;
        there = false;
    }
    if (!there)
        return void readSettings(null);
    let textOf;
    try {
        textOf = files.textSync(file);
    }
    catch (e) {
        if (e.name === "ContextError")
            return;
        throw e;
    }
    readSettings(textOf);
}
export function readFile(versions, file, value) {
    const at = new At(file);
    if (value === null || typeof value !== "object" || Array.isArray(value))
        at.fail("wants an object");
    let o = value;
    if ("$schema" in o) {
        if (typeof o.$schema !== "string" || !o.$schema)
            at.field("$schema").fail("wants its JSON Schema's address, a text");
        const { $schema: _schema, ...rest } = o;
        o = rest;
    }
    settingsRead();
    const f = parseFormat(o.format);
    if (!f)
        return at.field("format").fail(`wants ${written(versions.structure, versions.current)} first`);
    if (f.structure !== versions.structure)
        at.field("format").fail(`is a ${f.structure}, not a ${versions.structure}`);
    const refused = prefixRefused(f);
    if (refused)
        at.field("format").fail(refused);
    let version = f.version;
    if (version > versions.current) {
        at.field("format").fail(`is version ${version}: this campaign's systems read up to ${versions.current} (update them)`);
    }
    const prefix = f.prefix === null ? "" : `${f.prefix}.`;
    while (version < versions.current) {
        const step = versions.migrate[version];
        if (!step)
            at.field("format").fail(`version ${version} has no migration (the oldest kept is newer)`);
        o = { ...step(o), format: `${prefix}${versions.structure}/${version + 1}` };
        version += 1;
    }
    return versions.read(o, at);
}
