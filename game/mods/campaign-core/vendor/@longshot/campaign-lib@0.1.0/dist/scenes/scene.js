import files from "../data/files.js";
import { At, ID, assetFiles, dataDir, list, number, object, optional, path, readFile, text, parsed } from "../data/read.js";
import { MODS } from "../data/mods.js";
import { wants } from "../data/siblings.js";
import { campaignMap } from "../maps/names.js";
const FLAG_ID = /^[A-Za-z][A-Za-z0-9_.-]{0,63}$/;
const OWN = /^:[A-Za-z][A-Za-z0-9_.-]{0,63}$/;
const STARTS = /^(:[A-Za-z][A-Za-z0-9_.-]{0,63}|[A-Za-z][A-Za-z0-9_.]{0,63})$/;
const own = (v, at) => text(v, at, { pattern: OWN }).slice(1);
const EVENT = /^[A-Za-z0-9_]{1,79}$/;
const FLOW = /^[A-Za-z][A-Za-z0-9_]{0,63}$/;
const FLOW_EVENT = /^@?[A-Za-z][A-Za-z0-9_]{0,63}$/;
const STATE = /^[A-Za-z][A-Za-z0-9_]{0,63}$/;
function readPoint(v, at) {
    const [x, y, z] = list(v, at, { min: 3, max: 3 }).map((n, i) => number(n, at.index(i), { min: -10000, max: 10000 }));
    return [x, y, z];
}
function readShot(v, at, first) {
    const o = object(v, at, ["for", "eye", "look", "glide", "npc", "play", "to", "link", "sets"]);
    const eye = optional(o, "eye", at, readPoint);
    const look = optional(o, "look", at, readPoint);
    if (first && (!eye || !look))
        at.fail('is the first: wants its "eye" and "look"');
    if (eye && look && Math.hypot(eye[0] - look[0], eye[1] - look[1], eye[2] - look[2]) < 0.05)
        at.field("look").fail("is at the eye");
    const glide = optional(o, "glide", at, (x, a) => (typeof x === "boolean" ? x : a.fail("is true or false"))) ?? false;
    if ((o.npc === undefined) !== (o.play === undefined))
        at.fail('wants "npc" and "play" together');
    const npc = o.npc !== undefined
        ? { id: text(o.npc, at.field("npc"), { pattern: ID, max: 32 }), play: text(o.play, at.field("play"), { pattern: STATE }) }
        : undefined;
    const to = optional(o, "to", at, readPoint);
    if (to && !npc)
        at.field("to").fail('moves the shot\'s NPC: wants "npc" and "play"');
    const link = optional(o, "link", at, readLink);
    const sets = optional(o, "sets", at, own);
    return {
        for: number(o.for, at.field("for"), { min: 0.1, max: 10 }),
        ...(eye ? { eye } : {}),
        ...(look ? { look } : {}),
        glide,
        ...(npc ? { npc } : {}),
        ...(to ? { to } : {}),
        ...(link ? { link } : {}),
        ...(sets !== undefined ? { sets } : {}),
    };
}
function readLink(v, at) {
    const o = object(v, at, ["play", "at", "face"]);
    const play = optional(o, "play", at, (x, a) => text(x, a, { pattern: STATE }));
    const where = optional(o, "at", at, readPoint);
    const face = optional(o, "face", at, (x, a) => number(x, a, { min: -360, max: 360 }));
    if (play === undefined && where === undefined)
        at.fail('wants "play", "at" or both');
    if (face !== undefined && where === undefined)
        at.field("face").fail('turns Link where he is put: wants "at"');
    return { ...(play !== undefined ? { play } : {}), ...(where ? { at: where } : {}), ...(face !== undefined ? { face } : {}) };
}
const MAP = /^([a-z][a-z0-9]*(-[a-z0-9]+)*|[A-Z][A-Za-z0-9_]*)$/;
function readSceneObject(o, at) {
    object(o, at, ["format", "id", "map", "starts", "seen", "after", "shots", "cinematic", "origin", "event", "skips", "ends", "skippable"]);
    const starts = text(o.starts, at.field("starts"), { pattern: STARTS });
    const seen = own(o.seen, at.field("seen"));
    if (`:${seen}` === starts)
        at.field("seen").fail("is the flag that starts it: it would never start");
    if ([o.shots, o.cinematic, o.event].filter((x) => x !== undefined).length !== 1)
        at.fail('wants its "shots", a "cinematic" or a game "event", one of them');
    const event = o.event === undefined ? undefined : (() => {
        const e = typeof o.event === "string" ? { name: o.event } : object(o.event, at.field("event"), ["name", "starter"]);
        const starter = optional(e, "starter", at.field("event"), (x, a) => text(x, a, { pattern: ID, max: 32 }));
        return { name: text(e.name, at.field("event").field("name"), { pattern: EVENT }), ...(starter !== undefined ? { starter } : {}) };
    })();
    if (event && o.skippable !== undefined)
        at.field("skippable").fail("is a scene of ours': a game event is skipped the game's way");
    const skips = optional(o, "skips", at, (x, a) => list(x, a, { min: 1, max: 8 }).map((n, i) => text(n, a.index(i), { pattern: EVENT }))) ?? [];
    skips.forEach((n, i) => {
        if (skips.indexOf(n) < i)
            at.field("skips").index(i).fail(`skips ${n} already`);
        if (event && n === event.name)
            at.field("skips").index(i).fail("is the event this scene plays");
    });
    const ends = optional(o, "ends", at, (x, a) => list(x, a, { min: 1, max: 4 }).map((e, i) => {
        const ea = a.index(i);
        const eo = object(e, ea, ["flow", "before", "while"]);
        return {
            flow: text(eo.flow, ea.field("flow"), { pattern: FLOW }),
            before: text(eo.before, ea.field("before"), { pattern: FLOW_EVENT }),
            while: text(eo.while ?? ea.field("while").fail('wants the flag it ends while set: the campaign\'s ":id" or one of the game\'s by its name'), ea.field("while"), { pattern: STARTS }),
        };
    })) ?? [];
    ends.forEach((e, i) => {
        if (ends.findIndex((f) => f.flow === e.flow && f.before === e.before) < i)
            at.field("ends").index(i).fail(`ends ${e.flow} before ${e.before} already`);
    });
    if ((o.cinematic === undefined) !== (o.origin === undefined))
        at.fail('wants "cinematic" and "origin" together');
    const cinematic = o.cinematic === undefined ? undefined : {
        file: path(o.cinematic, at.field("cinematic"), [".json"]),
        origin: (() => {
            const g = object(o.origin, at.field("origin"), ["at", "face"]);
            return { at: readPoint(g.at, at.field("origin").field("at")), face: optional(g, "face", at.field("origin"), (x, a) => number(x, a, { min: -360, max: 360 })) ?? 0 };
        })(),
    };
    const shots = o.shots === undefined ? [] : list(o.shots, at.field("shots"), { min: 1, max: 16 }).map((s, i) => readShot(s, at.field("shots").index(i), i === 0));
    shots.forEach((shot, i) => {
        if (shot.sets !== undefined && (`:${shot.sets}` === starts || shot.sets === seen))
            at.field("shots").index(i).field("sets").fail("is the scene's own starts or seen flag");
    });
    const length = shots.reduce((n, s) => n + s.for, 0);
    if (length > 30)
        at.field("shots").fail(`last ${length.toFixed(1)} seconds: a scene is at most 30`);
    return {
        id: text(o.id, at.field("id"), { pattern: ID, max: 32 }),
        map: text(o.map, at.field("map"), { pattern: MAP, max: 32 }),
        starts,
        seen,
        after: optional(o, "after", at, (x, a) => number(x, a, { min: 0, max: 10 })) ?? 0,
        shots,
        ...(cinematic ? { cinematic } : {}),
        ...(event ? { event } : {}),
        skips,
        ends,
        skippable: optional(o, "skippable", at, (x, a) => {
            if (typeof x !== "boolean")
                a.fail("is true or false");
            return x;
        }) ?? true,
    };
}
function fromV1(o) {
    const mine = (v) => (typeof v === "string" ? (FLAG_ID.test(v) ? `:${v}` : `::${v}`) : v);
    const shots = Array.isArray(o.shots)
        ? o.shots.map((x) => (x !== null && typeof x === "object" && !Array.isArray(x) && "sets" in x ? { ...x, sets: mine(x.sets) } : x))
        : o.shots;
    const out = { ...o };
    for (const k of ["starts", "seen"])
        if (o[k] !== undefined)
            out[k] = mine(o[k]);
    if (shots !== undefined)
        out.shots = shots;
    return out;
}
export const SCENE = { structure: "scene", current: 3, migrate: { 1: fromV1, 2: (o) => o }, read: readSceneObject };
export const endFlag = (scene, k) => `End${scene.id.replace(/(^|-)([a-z0-9])/g, (_, _d, c) => c.toUpperCase())}${k}`;
export const endReads = (scene, k) => (scene.ends[k].while.startsWith(":") ? `:${endFlag(scene, k)}` : scene.ends[k].while);
export function endPatches(scenes) {
    const by = new Map();
    for (const s of scenes) {
        s.ends.forEach((e, k) => {
            const target = `Event/EventFlow/${e.flow}.bfevfl.zs`;
            let p = by.get(target);
            if (!p) {
                p = { target, description: `the campaign's scenes: ${e.flow} ended early while a flag is set`, flow: [{ op: "actor", id: "SceneEndActor", actor: "EventSystemActor", actions: ["EventWait"] }] };
                by.set(target, p);
            }
            const id = endFlag(s, k);
            p.flow.push({ op: "action", id: `${id}Done`, actor: "EventSystemActor", action: "EventWait", params: { Frames: 1, IsWaitEnd: true } });
            p.flow.push({ op: "branch", id: `${id}At`, before: e.before, flag: endReads(s, k), then: `${id}Done` });
        });
    }
    return [...by.values()];
}
export function readSceneFile(file, value) {
    return readFile(SCENE, file, value);
}
export const SCENES = "scenes";
export function readScenes(read = files.textSync, known = {}) {
    const out = [];
    const ids = new Map();
    const seen = new Map();
    for (const file of assetFiles(files.list, dataDir(SCENES), "scene")) {
        const s = readSceneFile(file, parsed(file, read(file)));
        const at = new At(file);
        if (ids.has(s.id))
            at.field("id").fail(`the id "${s.id}" is ${ids.get(s.id)}'s too`);
        if (seen.has(s.seen))
            at.field("seen").fail(`the flag "${s.seen}" is ${seen.get(s.seen)}'s too`);
        if (campaignMap(s.map))
            wants(at.field("map"), MODS.maps, `a scene in the campaign map "${s.map}" (one in a map of the game's own, KakarikoVillage, needs no maps mod)`);
        if (known.maps && campaignMap(s.map) && !known.maps.includes(s.map))
            at.field("map").fail(`is not one of the campaign's maps (${known.maps.join(", ")})`);
        if (s.cinematic && !files.exists(s.cinematic.file))
            at.field("cinematic").fail(`${s.cinematic.file} is not in the campaign`);
        s.shots.forEach((shot, i) => {
            if (shot.npc && known.npcs && !known.npcs.includes(shot.npc.id))
                at.field("shots").index(i).field("npc").fail(`is not one of the campaign's NPCs`);
        });
        if (s.event?.starter && known.npcs && !known.npcs.includes(s.event.starter))
            at.field("event").field("starter").fail(`is not one of the campaign's NPCs`);
        ids.set(s.id, file);
        seen.set(s.seen, file);
        out.push(s);
    }
    return out;
}
export const lengthOf = (s) => s.shots.reduce((n, x) => n + x.for, 0);
