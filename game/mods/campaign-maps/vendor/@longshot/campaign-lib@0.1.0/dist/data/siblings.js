import * as longshot from "longshot";
import * as log from "longshot/log";
import { load } from "longshot/mods";
import { MODS } from "./mods.js";
export function nameOf(id) {
    return Object.keys(MODS).find((k) => MODS[k] === id) ?? id;
}
export function inGame(id) {
    const hasMod = longshot.hasMod;
    if (typeof hasMod !== "function")
        return true;
    try {
        return hasMod(id);
    }
    catch (e) {
        if (e.name === "ContextError")
            return true;
        throw e;
    }
}
const said = new Set();
export function there(id, feature) {
    if (inGame(id))
        return true;
    off(id, feature);
    return false;
}
function off(id, feature) {
    const key = `${id}\n${feature}`;
    if (said.has(key))
        return;
    said.add(key);
    log.info(`${nameOf(id)} is not here: ${feature} is off`);
}
export async function reach(id, feature) {
    if (!there(id, feature))
        return null;
    try {
        return (await load(id));
    }
    catch {
        return null;
    }
}
export function wants(at, id, what) {
    if (inGame(id))
        return;
    at.fail(missing(id, what));
}
export const missing = (id, what) => `asks for ${what}: the ${nameOf(id)} mod (${id}) is not in this game`;
