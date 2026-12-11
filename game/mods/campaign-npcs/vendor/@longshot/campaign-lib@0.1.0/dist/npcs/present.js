import { list } from "longshot/actors";
import { state as gameState } from "longshot/game";
import player from "longshot/player";
import { placed, turnOf, walkPathOf } from "../maps/places.js";
import { campaignMap, inMap } from "../maps/names.js";
import { copies } from "./catalog.js";
import { copyRef, sharingSchedule } from "./names.js";
import { actionAt } from "./npc.js";
export function spotNow(npc, hour, map) {
    const a = actionAt(npc, hour);
    if (!a || !campaignMap(a.map) || !inMap(map, a.map))
        return null;
    const drawn = "path" in a ? walkPathOf(a.map, a.path) : null;
    if ("path" in a && !drawn)
        return null;
    const points = "walk" in a ? a.walk : drawn ? drawn.points : null;
    const p = placed(a.map, "go" in a ? a.go : points[0]);
    const held = "go" in a ? { ...(a.pose ? { pose: a.pose } : {}), ...(a.pose && a.rate !== undefined ? { rate: a.rate } : {}), ...(a.expression ? { expression: a.expression } : {}) } : {};
    const round = points ? { round: { points: points.map((w) => v(placed(a.map, w))), closed: "walk" in a ? a.closed : drawn.closed } } : {};
    const by = "go" in a && a.by ? walkPathOf(a.map, a.by) : null;
    const via = by ? { via: by.points.map((w) => v(placed(a.map, w))) } : {};
    return { at: { x: p[0], y: p[1], z: p[2] }, yaw: ("go" in a ? (a.face ?? 0) : 0) + turnOf(a.map), copy: copies(npc).get(a.map), action: a, ...held, ...round, ...via };
}
const v = (p) => ({ x: p[0], y: p[1], z: p[2] });
export const ARRIVED = 0.5;
export function goingNow(npc) {
    const s = gameState();
    const spot = spotNow(npc, s.timeOfDay ?? 12, s.map);
    if (!spot?.action.id)
        return null;
    if (spot.round)
        return npc.moves?.[spot.action.gait] ? spot.action.id : null;
    const p = listed(npc, s.map, spot.copy)?.position;
    if (!p)
        return null;
    return Math.hypot(p.x - spot.at.x, p.z - spot.at.z) > ARRIVED ? spot.action.id : null;
}
export function presentNow(npcs) {
    const s = gameState();
    if (!s.map)
        return [];
    const hour = s.timeOfDay ?? 12;
    const out = [];
    for (const npc of npcs) {
        if (npc.takes) {
            const a = takenHere(npc);
            const p = a?.position;
            if (a && p)
                out.push({ npc, at: { x: p.x, y: p.y, z: p.z }, key: a.key });
            continue;
        }
        const spot = spotNow(npc, hour, s.map);
        if (spot) {
            const a = listed(npc, s.map, spot.copy);
            if (a)
                out.push({ npc, at: spot.at, key: a.key });
            continue;
        }
        const now = actionAt(npc, hour);
        if (!now || campaignMap(now.map) || !inMap(s.map, now.map))
            continue;
        const a = listed(npc, s.map, copies(npc).get(now.map));
        const p = a?.position;
        if (a && p)
            out.push({ npc, at: { x: p.x, y: p.y, z: p.z }, key: a.key });
    }
    return out;
}
export const takenIn = (npc, game) => !!npc.takes && game !== null && (game === npc.takes.map || game === `${npc.takes.map}_${npc.age === "child" ? "Child" : "Adult"}`);
export function takenHere(npc) {
    const s = gameState();
    if (!takenIn(npc, s.map))
        return null;
    const all = sharingSchedule(npc.takes.actor).flatMap((file) => list({ file, limit: 8 }));
    const p = all.length > 1 ? player.state()?.position : undefined;
    if (!p)
        return all[0] ?? null;
    const far = (a) => (a.position ? Math.hypot(a.position.x - p.x, a.position.z - p.z) : Infinity);
    return all.reduce((best, a) => (far(a) < far(best) ? a : best));
}
function listed(npc, map, first) {
    const mine = [...copies(npc)].filter(([m]) => inMap(map, m)).map(([, id]) => id);
    for (const id of first !== undefined && mine.includes(first) ? [first, ...mine.filter((x) => x !== first)] : mine) {
        const a = list({ file: copyRef(id), limit: 1 })[0];
        if (a)
            return a;
    }
    return null;
}
export function copyHere(npc) {
    if (npc.takes)
        return takenHere(npc);
    const s = gameState();
    const hour = s.timeOfDay;
    const a = hour === null || hour === undefined ? null : actionAt(npc, hour);
    return listed(npc, s.map, a ? copies(npc).get(a.map) : undefined);
}
export function whereNow(npc) {
    const hour = gameState().timeOfDay;
    if (hour === null || hour === undefined)
        return null;
    const a = actionAt(npc, hour);
    if (!a)
        return { map: null, doing: "nowhere: no action of its day holds now" };
    return { map: a.map, doing: "own" in a ? "its own day (the game's)" : "go" in a ? (a.pose ?? a.animation ?? "standing") : "walking" };
}
