import files from "../data/files.js";
import { At, GAME_NAME, list, number, object, optional, readFile, text, parsed } from "../data/read.js";
export const GIMMICKS_FILE = "gimmicks.json";
const TREE = /^AI\/[A-Za-z0-9_]{1,80}\.root\.ainb$/;
const GIMMICKS = {
    structure: "gimmicks",
    current: 1,
    migrate: {},
    read: (o, at) => {
        object(o, at, ["format", "on", "shot", "lights", "falls"]);
        const on = list(o.on ?? [], at.field("on"), { max: 32 }).map((v, k) => {
            const here = at.field("on").index(k);
            const r = object(v, here, ["actor", "tree", "node", "link", "child"]);
            const whole = (name, max) => number(r[name], here.field(name), { min: 0, max, whole: true });
            return {
                actor: text(r.actor, here.field("actor"), { pattern: GAME_NAME }),
                tree: text(r.tree, here.field("tree"), { pattern: TREE }),
                node: whole("node", 65534),
                link: whole("link", 255),
                child: whole("child", 65534),
            };
        });
        const actors = new Set();
        for (const [k, r] of on.entries()) {
            if (actors.has(r.actor))
                at.field("on").index(k).field("actor").fail(`is ${r.actor} again: one recipe an actor`);
            actors.add(r.actor);
        }
        const shot = optional(o, "shot", at, (v, here) => {
            const s = object(v, here, ["seed", "ammo", "near", "far", "lift"]);
            return {
                seed: text(s.seed, here.field("seed"), { pattern: GAME_NAME }),
                ammo: text(s.ammo, here.field("ammo"), { pattern: GAME_NAME }),
                near: number(s.near, here.field("near"), { min: 0.1, max: 10 }),
                far: number(s.far, here.field("far"), { min: 1, max: 200 }),
                lift: number(s.lift, here.field("lift"), { min: 0, max: 10 }),
            };
        });
        const lights = list(o.lights ?? [], at.field("lights"), { max: 16 }).map((v, k) => {
            const here = at.field("lights").index(k);
            const r = object(v, here, ["actor", "fire", "lift", "seconds"]);
            return {
                actor: text(r.actor, here.field("actor"), { pattern: GAME_NAME }),
                fire: text(r.fire, here.field("fire"), { pattern: GAME_NAME }),
                lift: number(r.lift, here.field("lift"), { min: 0, max: 10 }),
                seconds: number(r.seconds, here.field("seconds"), { min: 0.1, max: 10 }),
            };
        });
        const lit = new Set();
        for (const [k, r] of lights.entries()) {
            if (lit.has(r.actor))
                at.field("lights").index(k).field("actor").fail(`is ${r.actor} again: one way to light an actor`);
            lit.add(r.actor);
        }
        const falls = optional(o, "falls", at, (v, here) => {
            const f = object(v, here, ["carrier", "bone", "above"]);
            return {
                carrier: text(f.carrier, here.field("carrier"), { pattern: GAME_NAME }),
                bone: text(f.bone, here.field("bone"), { pattern: /^[!-~]{1,63}$/ }),
                above: number(f.above, here.field("above"), { min: 0, max: 5 }),
            };
        });
        return { on, ...(shot ? { shot } : {}), ...(lights.length ? { lights } : {}), ...(falls ? { falls } : {}) };
    },
};
export function readGimmicksFile(file, value) {
    return readFile(GIMMICKS, file, value);
}
export function readGimmicks(dir) {
    const file = `${dir}/${GIMMICKS_FILE}`;
    return files.exists(file) ? readGimmicksFile(file, parsed(file, files.textSync(file))) : { on: [] };
}
export async function loadGimmicks(dir) {
    const file = `${dir}/${GIMMICKS_FILE}`;
    return files.exists(file) ? readGimmicksFile(file, parsed(file, await files.text(file))) : { on: [] };
}
export function onParts(maps, g) {
    const count = new Map();
    const out = [];
    for (const m of maps) {
        m.layout.actors.forEach((a, index) => {
            if (!a.on)
                return;
            const recipe = g.on.find((r) => r.actor === a.actor);
            if (!recipe) {
                throw new Error(`maps/${m.data.id}: ${a.actor} is placed with on = "${a.on}", and maps/${GIMMICKS_FILE} has no recipe for it (its "on")`);
            }
            const n = (count.get(a.on) ?? 0) + 1;
            count.set(a.on, n);
            out.push({ map: m.data.id, index, flag: a.on, part: a.own ?? `${a.on}On${n}`, recipe });
        });
    }
    return out;
}
export function checkLit(maps, g) {
    for (const m of maps) {
        for (const a of m.layout.actors) {
            if (a.lit && !g.lights?.some((r) => r.actor === a.actor)) {
                throw new Error(`maps/${m.data.id}: ${a.actor} is placed with lit = "${a.lit}", and maps/${GIMMICKS_FILE} has no "lights" rule for it`);
            }
        }
    }
}
export function onGroups(parts) {
    const by = new Map();
    for (const p of parts)
        by.set(p.flag, [...(by.get(p.flag) ?? []), p]);
    return by;
}
export function onTree(p, full) {
    return {
        id: `${p.part}T`,
        from: p.recipe.tree,
        add: [
            { id: "Tell", class: "OneShotSetNonStructGameDataBool", inputs: { GameDataFullName: full, Value: true, GameDataIndex: -1 } },
            { id: "Both", kind: "simultaneous", children: ["Tell", p.recipe.child] },
        ],
        patch: [{ op: "link", node: p.recipe.node, link: p.recipe.link, to: "Both" }],
    };
}
export function aimedAt(eye, look, at, near, far, lift = 0.5) {
    const d = { x: look.x - eye.x, y: look.y - eye.y, z: look.z - eye.z };
    const n = Math.hypot(d.x, d.y, d.z);
    if (n < 1e-6)
        return false;
    const u = { x: d.x / n, y: d.y / n, z: d.z / n };
    const w = { x: at.x - eye.x, y: at.y + lift - eye.y, z: at.z - eye.z };
    const t = u.x * w.x + u.y * w.y + u.z * w.z;
    if (t < 0 || t > far)
        return false;
    return Math.hypot(w.x - u.x * t, w.y - u.y * t, w.z - u.z * t) <= near;
}
