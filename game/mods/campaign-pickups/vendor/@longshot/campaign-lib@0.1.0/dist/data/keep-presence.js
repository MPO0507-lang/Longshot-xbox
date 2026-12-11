import actors from "longshot/actors";
import { read } from "longshot/content";
import { holdMap, mapLoaded, mapLoading, state, update } from "longshot/game";
import * as log from "longshot/log";
import { getFlag, flagsReady } from "../flags/client.js";
import { inGameMap, placementId } from "./presence.js";
export function flagSet(name) {
    if (name.startsWith(":") && !flagsReady())
        return null;
    return getFlag(name) !== 0;
}
export function presentBy(p) {
    const on = flagSet(p.flag);
    return on === null ? null : on !== (p.not === true);
}
const AT = 1.0;
const EVERY = 0.25;
const AGAIN = 1;
const TRIES = 240;
export function keepPresence(who, kept) {
    if (!kept.length)
        return;
    const maps = new Map();
    const told = new Set();
    const once = (key, line) => {
        if (told.has(key))
            return;
        told.add(key);
        log.info(`${who}: ${line}`);
    };
    let here = [];
    let map = null;
    const gone = new Map();
    const said = new Set();
    let clock = 0;
    let hold = null;
    let tries = 0;
    let wait = 0;
    const placements = (m) => {
        if (maps.has(m))
            return maps.get(m);
        maps.set(m, null);
        const ids = new Set(kept.filter((k) => inGameMap(m, k.map)).map((k) => placementId(k.placement)));
        read.placements(m).then((all) => {
            const found = new Map();
            for (const p of (all ?? [])) {
                if (ids.has(p.id))
                    found.set(p.id, { actor: p.actor, position: { x: p.position[0], y: p.position[1], z: p.position[2] } });
            }
            maps.set(m, found);
        }, (e) => {
            log.warn(`${who}: ${m}'s placements not read (its placements kept by a flag stay the game's): ${String(e)}`);
            maps.set(m, new Map());
        });
        return null;
    };
    const look = (giveUp) => {
        if (!map || !here.length)
            return true;
        const found = placements(map);
        if (!found)
            return false;
        let settled = true;
        for (const k of here) {
            const there = k.there();
            if (there === null) {
                settled = false;
                continue;
            }
            const g = gone.get(k);
            if (g) {
                if (there)
                    once(`back ${k.what} ${map}`, `${k.what} is there again from the next load of ${map} (its flag set while it was away)`);
                if (there || clock - g.at < AGAIN || !actors.list({ key: g.key, limit: 1 }).length)
                    continue;
                gone.delete(k);
            }
            if (there)
                continue;
            const id = placementId(k.placement);
            const p = found.get(id);
            if (!p) {
                once(`none ${k.what} ${map}`, `${k.what}: ${map} has no placement ${id}: nothing kept there (check its map and id)`);
                continue;
            }
            const a = actors.list({ file: p.actor, near: { position: p.position, within: AT }, nearest: true, limit: 1 })[0];
            if (!a) {
                if (giveUp)
                    once(`lost ${k.what} ${map}`, `${k.what}: its actor (${p.actor}) is not at its place in ${map}: it stays as the game has it`);
                else
                    settled = false;
                continue;
            }
            if (actors.despawn(a.actor, { fade: false })) {
                gone.set(k, { key: a.key, at: clock });
                if (!said.has(k))
                    log.info(`${who}: ${k.what} not there in ${map} (by its flag): ${p.actor} ${id} taken away`);
                said.add(k);
            }
            else
                settled = false;
        }
        return settled;
    };
    const release = () => {
        hold?.release();
        hold = null;
    };
    const arrive = (m, held) => {
        release();
        map = m;
        here = kept.filter((k) => inGameMap(m, k.map));
        gone.clear();
        said.clear();
        tries = 0;
        wait = 0;
        if (!held || !here.length)
            return;
        try {
            hold = holdMap();
        }
        catch (e) {
            log.warn(`${who}: the loading screen not held for the placements kept by a flag: ${String(e)}`);
        }
        if (look(false))
            release();
    };
    mapLoading.on(() => {
        release();
        map = null;
        here = [];
    });
    mapLoaded.on((e) => arrive(e.map, true));
    arrive(state().map ?? null, false);
    update.on((e) => {
        clock += e.dt;
        if (!here.length)
            return;
        if (hold) {
            tries++;
            if (look(tries >= TRIES) || tries >= TRIES)
                release();
            return;
        }
        wait -= e.dt;
        if (wait > 0)
            return;
        wait = EVERY;
        const mode = state().mode;
        if (mode !== "play" && mode !== "movie")
            return;
        look(true);
    });
}
