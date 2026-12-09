import { flags as game, state } from "longshot/game";
import * as log from "longshot/log";
import { event, load } from "longshot/mods";
import { save } from "longshot/storage";
import { MODS } from "../data/mods.js";
const LIB = MODS.flags;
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
export function setFlag(name, value) {
    if (!name.startsWith(":"))
        throw new Error(`${name}: the campaign writes its own flags only (":id")`);
    if (!NAME.test(name))
        throw new Error(`${name}: a campaign flag is ":", a letter, then letters, digits, "_", "-" and ".", at most 64`);
    if (!Number.isInteger(value) || value < -0x80000000 || value > 0x7fffffff)
        throw new Error(`${name}: ${value} is not a whole number of 32 bits`);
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
