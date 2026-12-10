import { flagChanged, flags as game, state } from "longshot/game";
import * as log from "longshot/log";
import { event, load } from "longshot/mods";
import { save } from "longshot/storage";
import { MODS } from "../data/mods.js";
import { there } from "../data/siblings.js";
const LIB = MODS.flags;
const here = there(LIB, "keeping the campaign's flags (each reads unset, none is set)");
let lib = null;
const flagsLib = () => (lib ??= load(LIB).catch(() => null));
const all = async () => {
    const l = await flagsLib();
    if (!l)
        throw new Error(`${LIB} is not running`);
    return l.all();
};
const set = async (name, value) => (await flagsLib())?.set(name, value) ?? false;
let copy = {};
let ready = false;
const sent = new Map();
let generation = 0;
function fill(flags) {
    copy = { ...flags, ...Object.fromEntries(sent) };
    ready = true;
}
let unanswered = false;
function refill() {
    if (!here)
        return void fill({});
    const g = ++generation;
    ready = false;
    all().then((flags) => g === generation && fill(flags), () => {
        if (unanswered)
            return;
        unanswered = true;
        log.warn(`flags: ${LIB} does not answer: the flags this mod sets are kept nowhere, and each reads as it last was (0 from its start)`);
    });
}
function notKept(name, value) {
    if (sent.get(name) === value)
        sent.delete(name);
    refill();
}
event(`${LIB}:changed`).on(({ name, value }) => {
    const mine = sent.get(name);
    if (mine !== undefined) {
        if (mine !== value)
            return;
        sent.delete(name);
    }
    copy[name] = value;
});
event(`${LIB}:reset`).on(({ flags }) => {
    generation++;
    sent.clear();
    fill(flags);
});
try {
    save.loaded.on(() => {
        if (!here)
            return;
        generation++;
        ready = false;
    });
}
catch {
}
refill();
export function flagsReady() {
    return ready;
}
export function getFlag(name) {
    if (name.startsWith(":"))
        return copy[name] ?? 0;
    try {
        return game.get(name);
    }
    catch {
        return 0;
    }
}
const NAME = /^:[A-Za-z][A-Za-z0-9_.-]{0,63}$/;
let saidRefused = false;
function refused(name) {
    if (!saidRefused) {
        saidRefused = true;
        log.info(`flags: "${name}" is not set, nor any flag after it: no flags mod (${LIB}) is in this game to keep it`);
    }
    return false;
}
export function flagsKept() {
    return here;
}
export function setFlag(name, value) {
    if (!name.startsWith(":"))
        throw new Error(`${name}: the campaign writes its own flags only (":id")`);
    if (!NAME.test(name))
        throw new Error(`${name}: a campaign flag is ":", a letter, then letters, digits, "_", "-" and ".", at most 64`);
    if (!Number.isInteger(value) || value < -0x80000000 || value > 0x7fffffff)
        throw new Error(`${name}: ${value} is not a whole number of 32 bits`);
    if (!here)
        return refused(name);
    if (!ready || state().mode === "title")
        return false;
    if (copy[name] === value)
        return true;
    copy[name] = value;
    sent.set(name, value);
    set(name, value).then((kept) => {
        if (!kept)
            notKept(name, value);
    }, () => notKept(name, value));
    return true;
}
const saidGame = new Set();
export function setGameFlag(name, value) {
    if (name.startsWith(":"))
        throw new Error(`${name}: a campaign flag is set with setFlag`);
    if (!Number.isInteger(value) || value < -0x80000000 || value > 0xffffffff)
        throw new Error(`${name}: ${value} is not a whole number of 32 bits`);
    try {
        if (state().mode !== "play")
            return false;
        if (game.get(name) === value)
            return true;
        return game.set(name, value);
    }
    catch (e) {
        if (!saidGame.has(name)) {
            saidGame.add(name);
            log.warn(`flags: the game's flag ${name} is not written (${e instanceof Error ? `${e.name}: ${e.message}` : String(e)})`);
        }
        return false;
    }
}
export const setAnyFlag = (name, value) => (name.startsWith(":") ? setFlag(name, value) : setGameFlag(name, value));
export function watchFlag(name, listener) {
    if (name.startsWith(":")) {
        const sub = event(`${LIB}:changed`).on((e) => {
            if (e.name === name)
                listener(e.value);
        });
        return { off: () => sub.off() };
    }
    try {
        const sub = flagChanged.on((e) => listener(e.value), { flag: name });
        return { off: () => sub.off() };
    }
    catch (e) {
        if (!saidGame.has(name)) {
            saidGame.add(name);
            log.warn(`flags: the game's flag ${name} is not watched (${e instanceof Error ? `${e.name}: ${e.message}` : String(e)})`);
        }
        return { off: () => { } };
    }
}
