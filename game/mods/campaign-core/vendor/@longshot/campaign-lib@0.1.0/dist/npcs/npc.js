import { GAME_NAME, ID, list, localized, number, object, optional, path, readFile, text, } from "../data/read.js";
import { campaignMap } from "../maps/names.js";
const PATH_NAME = /^[a-z][a-z0-9]*(-[a-z0-9]+)*$/;
const SOUND = [".wav", ".ogg"];
function readWorkSound(v, at) {
    const o = object(v, at, ["file", "every"]);
    const every = list(o.every ?? at.field("every").fail("wants [least, most] seconds"), at.field("every"), { min: 2, max: 2 }).map((n, i) => number(n, at.field("every").index(i), { min: 0.5, max: 600 }));
    if (every[1] < every[0])
        at.field("every").fail("wants the least first");
    return { file: path(o.file, at.field("file"), SOUND), every: [every[0], every[1]] };
}
const MAP = /^[A-Za-z][A-Za-z0-9_-]{0,63}$/;
function readHour(v, at) {
    if (typeof v === "number")
        return number(v, at, { min: 0, max: 23, whole: true });
    const m = /^(\d{1,2}):([0-5]\d)$/.exec(text(v, at));
    if (!m || Number(m[1]) > 23)
        at.fail('wants an hour: "6:30", "18:00" or a whole hour (20)');
    return Number(m[1]) + Number(m[2]) / 60;
}
function readPoint(v, at) {
    const [x, y, z] = list(v, at, { min: 3, max: 3 }).map((n, i) => number(n, at.index(i), { min: -100000, max: 100000 }));
    return [x, y, z];
}
const NOT_TAKEN = {
    pose: "is a campaign map's (the game walks a taken character: its animation is \"animation\")",
    rate: "is a pose's, a campaign map's",
    expression: "is a campaign map's (held by the NPCs mod where it spawns a copy: a taken character is the game's)",
    path: "is a campaign map's drawn path (a taken character walks \"walk\": its points)",
    by: "is a campaign map's drawn path (the game finds a taken character's way)",
    out: "is a campaign map's (a taken character stays in its map)",
    while: "is not yet for a taken character (the game's schedule takes no flag of the campaign's): give its whole day",
};
function readAction(v, at, one, takes) {
    if (takes && v !== null && typeof v === "object" && !Array.isArray(v)) {
        for (const k of Object.keys(NOT_TAKEN))
            if (v[k] !== undefined)
                at.field(k).fail(NOT_TAKEN[k]);
        const m = v.map;
        if (m !== undefined && m !== takes.map)
            at.field("map").fail(`is "${takes.map}", the map it is taken in (its "takes"), or left out: a taken character stays in its map`);
        v = { ...v, map: takes.map };
    }
    const o = object(v, at, ["id", "at", "map", "gait", "go", "face", "animation", "pose", "rate", "expression", "sound", "walk", "closed", "path", "by", "while", "out"]);
    const id = optional(o, "id", at, (x, a) => text(x, a, { pattern: ID, max: 32 }));
    const cond = optional(o, "while", at, (x, a) => text(x, a, { pattern: /^!?[A-Za-z][A-Za-z0-9_.-]{0,63}$/ }));
    const out = optional(o, "out", at, (x, a) => readPoint(x, a));
    if (out !== undefined && !campaignMap(text(o.map, at.field("map"), { pattern: MAP })))
        at.field("out").fail("is a campaign map's (in a game map the game walks it)");
    const named = {
        ...(id !== undefined ? { id } : {}),
        ...(out !== undefined ? { out } : {}),
        ...(cond !== undefined ? { while: cond.startsWith("!") ? { flag: cond.slice(1), not: true } : { flag: cond } } : {}),
    };
    const hour = o.at === undefined && one ? 0 : readHour(o.at ?? at.field("at").fail("wants its hour"), at.field("at"));
    const map = text(o.map, at.field("map"), { pattern: MAP });
    const gait = optional(o, "gait", at, (x, a) => text(x, a)) ?? "walk";
    if (gait !== "walk" && gait !== "run")
        return at.field("gait").fail('wants "walk" or "run"');
    if ([o.go, o.walk, o.path].filter((x) => x !== undefined).length !== 1)
        at.fail('wants one of "go" (a place), "walk" (a path\'s points) and "path" (a path drawn in the map)');
    if (o.by !== undefined && o.go === undefined)
        at.field("by").fail('is the way to a place: with "go"');
    if ((o.by !== undefined || o.path !== undefined) && !campaignMap(map))
        at.field(o.by !== undefined ? "by" : "path").fail("is a campaign map's drawn path (in a game map the game finds the way)");
    if (o.path !== undefined) {
        for (const k of ["face", "animation", "pose", "rate", "expression", "sound", "closed"])
            if (o[k] !== undefined)
                at.field(k).fail(k === "closed" ? "is the drawn path's own (a point's closed)" : 'is a place\'s: with "go"');
        return { ...named, at: hour, map, gait, path: text(o.path, at.field("path"), { pattern: PATH_NAME }) };
    }
    if (o.go !== undefined) {
        if (o.closed !== undefined)
            at.field("closed").fail('is a path\'s: with "walk"');
        const by = optional(o, "by", at, (x, a) => text(x, a, { pattern: PATH_NAME }));
        const face = optional(o, "face", at, (x, a) => number(x, a, { min: -360, max: 360 }));
        const animation = optional(o, "animation", at, (x, a) => text(x, a, { pattern: /^[A-Za-z][A-Za-z0-9_]{0,63}$/ }));
        const sound = optional(o, "sound", at, readWorkSound);
        const pose = optional(o, "pose", at, (x, a) => text(x, a, { pattern: /^[A-Za-z][A-Za-z0-9_]{0,62}$/ }));
        if (pose !== undefined && !campaignMap(map))
            at.field("pose").fail("is a campaign map's (a game map's schedule has its animation)");
        const rate = optional(o, "rate", at, (x, a) => number(x, a, { min: 0, max: 16 }));
        if (rate !== undefined && pose === undefined)
            at.field("rate").fail('is a pose\'s speed: with "pose"');
        const expression = optional(o, "expression", at, (x, a) => text(x, a, { pattern: /^[A-Za-z][A-Za-z0-9_]{0,62}$/ }));
        if (expression !== undefined && !campaignMap(map))
            at.field("expression").fail("is a campaign map's (held by the NPCs submod where it spawns them)");
        return {
            ...named,
            at: hour,
            map,
            gait,
            go: readPoint(o.go, at.field("go")),
            ...(face !== undefined ? { face } : {}),
            ...(animation !== undefined ? { animation } : {}),
            ...(pose !== undefined ? { pose } : {}),
            ...(rate !== undefined ? { rate } : {}),
            ...(expression !== undefined ? { expression } : {}),
            ...(sound !== undefined ? { sound } : {}),
            ...(by !== undefined ? { by } : {}),
        };
    }
    for (const k of ["face", "animation", "pose", "rate", "expression", "sound"])
        if (o[k] !== undefined)
            at.field(k).fail('is a place\'s: with "go"');
    const closed = optional(o, "closed", at, (x, a) => {
        if (typeof x !== "boolean")
            a.fail("wants true or false");
        return x;
    }) ?? false;
    const walk = list(o.walk, at.field("walk"), { min: closed ? 3 : 2, max: 64 }).map((p, i) => readPoint(p, at.field("walk").index(i)));
    return { ...named, at: hour, map, gait, walk, closed };
}
const FLAG_COND = /^!?[A-Za-z][A-Za-z0-9_.-]{0,63}$/;
const STATE = /^[A-Za-z][A-Za-z0-9_]{0,62}$/;
function readReaction(v, at) {
    const o = object(v, at, ["to", "within", "while", "play", "expression", "sound", "set", "for"]);
    const cond = optional(o, "while", at, (x, a) => text(x, a, { pattern: FLAG_COND }));
    const play = optional(o, "play", at, (x, a) => text(x, a, { pattern: STATE }));
    const expression = optional(o, "expression", at, (x, a) => text(x, a, { pattern: STATE }));
    const sound = optional(o, "sound", at, (x, a) => path(x, a, SOUND));
    const set = optional(o, "set", at, (x, a) => text(x, a, { pattern: /^:[A-Za-z][A-Za-z0-9_.-]{0,63}$/ }));
    if (play === undefined && expression === undefined && sound === undefined && set === undefined)
        at.fail('wants what it does: "play", "expression", "sound" or "set"');
    return {
        to: text(o.to, at.field("to"), { pattern: ID }),
        within: optional(o, "within", at, (x, a) => number(x, a, { min: 0.5, max: 20 })) ?? 3,
        ...(cond !== undefined ? { while: cond.startsWith("!") ? { flag: cond.slice(1), not: true } : { flag: cond } } : {}),
        ...(play !== undefined ? { play } : {}),
        ...(expression !== undefined ? { expression } : {}),
        ...(sound !== undefined ? { sound } : {}),
        ...(set !== undefined ? { set } : {}),
        for: optional(o, "for", at, (x, a) => number(x, a, { min: 0.2, max: 20 })) ?? 2.5,
    };
}
function readMove(v, at) {
    const o = object(v, at, ["play", "speed"]);
    return { play: text(o.play, at.field("play"), { pattern: STATE }), speed: number(o.speed, at.field("speed"), { min: 0.2, max: 12 }) };
}
function readTalk(v, at) {
    const o = object(v, at, ["shop", "minigame"]);
    const shop = optional(o, "shop", at, (x, a) => text(x, a, { pattern: ID }));
    const minigame = optional(o, "minigame", at, (x, a) => text(x, a, { pattern: ID }));
    if (shop === undefined && minigame === undefined)
        at.fail('wants "shop" or "minigame"');
    if (shop !== undefined && minigame !== undefined)
        at.fail('one of "shop" and "minigame"');
    return { ...(shop !== undefined ? { shop } : {}), ...(minigame !== undefined ? { minigame } : {}) };
}
const PLACEMENT = /^(0x)?[0-9a-fA-F]{16}$/;
function readTakes(v, at) {
    const t = object(v, at, ["actor", "map", "placement"]);
    const map = text(t.map, at.field("map"), { pattern: MAP });
    if (campaignMap(map))
        at.field("map").fail(`"${map}" is a map of the campaign's: a character is taken where the game placed it, in a map of the game's (KakarikoVillage)`);
    const placement = text(t.placement ?? at.field("placement").fail("wants its placement's id (16 hex digits: the NPCs' debug page's \"Take this one\", or mod catalog --maps, gives it)"), at.field("placement"), { pattern: PLACEMENT });
    return { actor: text(t.actor, at.field("actor"), { pattern: GAME_NAME }), map, placement: placement.replace(/^0x/, "").toLowerCase() };
}
function readMoved(o, at) {
    const face = optional(o, "face", at, (x, a) => number(x, a, { min: -360, max: 360 }));
    return { go: readPoint(o.go ?? at.field("go").fail("wants where: [x, y, z], in the map's units"), at.field("go")), ...(face !== undefined ? { face } : {}) };
}
function readChange(v, at, takes) {
    if (v !== null && typeof v === "object" && !Array.isArray(v) && (v.at !== undefined || v.until !== undefined)) {
        at.field(v.at !== undefined ? "at" : "until").fail(`is a span of its day, not yet (Longshot replaces a game character's day whole): give its whole "day"`);
    }
    const o = object(v, at, ["anchor", "go", "face", "rail", "closed"]);
    if ((o.anchor === undefined) === (o.rail === undefined))
        at.fail('wants one of "anchor" (a place of its game day moved) and "rail" (the path its game day walks, made anew)');
    if (o.anchor !== undefined) {
        if (o.closed !== undefined)
            at.field("closed").fail(`is a rail's: with "rail"`);
        const anchor = text(o.anchor, at.field("anchor"), { pattern: PLACEMENT }).replace(/^0x/, "").toLowerCase();
        if (anchor === takes.placement)
            at.field("anchor").fail(`is the character's own placement: "place" moves it`);
        return { anchor, ...readMoved(o, at) };
    }
    for (const k of ["go", "face"])
        if (o[k] !== undefined)
            at.field(k).fail(`is a place's: with "anchor"`);
    const closed = optional(o, "closed", at, (x, a) => {
        if (typeof x !== "boolean")
            a.fail("wants true or false");
        return x;
    }) ?? false;
    return { rail: list(o.rail, at.field("rail"), { min: closed ? 3 : 2, max: 64 }).map((p, i) => readPoint(p, at.field("rail").index(i))), closed };
}
function readTaken(o, at) {
    for (const [k, why] of [
        ["look", "a taken character has its own body (its actor's): no look"],
        ["moves", "the game walks a taken character by its own schedule: no moves"],
        ["unseen", "a taken character is the game's, seen as the game shows it"],
    ]) {
        if (o[k] !== undefined)
            at.field(k).fail(why);
    }
    object(o, at, ["format", "id", "takes", "name", "age", "day", "place", "changes", "talk", "voice", "reacts"]);
    const age = text(o.age, at.field("age"));
    if (age !== "child" && age !== "adult")
        return at.field("age").fail('wants "child" or "adult": which of its map\'s two files it is placed in');
    const takes = readTakes(o.takes, at.field("takes"));
    const all = o.day === undefined ? [] : list(o.day, at.field("day"), { min: 1, max: 10 });
    all.forEach((x, i) => {
        if (x !== null && typeof x === "object" && !Array.isArray(x) && "hide" in x)
            at.field("day").index(i).fail("hides in a seek: not a taken character (the seek's spots are held by a flag, which the game's schedule does not take)");
    });
    const day = all.length ? all.map((x, i) => readAction(x, at.field("day").index(i), all.length === 1, takes)) : [{ at: 0, map: takes.map, gait: "walk", own: true }];
    for (let i = 1; i < day.length; i++) {
        if (day[i].at <= day[i - 1].at)
            at.field("day").index(i).field("at").fail("comes before the action above it: the day is in the order of the hours");
    }
    day.forEach((a, i) => {
        if (a.id !== undefined && day.findIndex((b) => b.id === a.id) < i)
            at.field("day").index(i).field("id").fail(`"${a.id}" names an action above already`);
    });
    if (day.filter((a) => "walk" in a).length > 1)
        at.field("day").fail(`walks two paths in ${takes.map}: one a map`);
    if (day.filter((a) => "go" in a).length > 9)
        at.field("day").fail(`goes to more than 9 places in ${takes.map}`);
    const talk = optional(o, "talk", at, readTalk);
    const voice = optional(o, "voice", at, (x, a) => path(x, a, SOUND));
    const reacts = optional(o, "reacts", at, (x, a) => list(x, a, { min: 1, max: 8 }).map((r, i) => readReaction(r, a.index(i))));
    const name = optional(o, "name", at, (x, a) => localized(x, a));
    const place = optional(o, "place", at, (x, a) => readMoved(object(x, a, ["go", "face"]), a));
    const changes = optional(o, "changes", at, (x, a) => list(x, a, { min: 1, max: 10 }).map((c, i) => readChange(c, a.index(i), takes)));
    if (changes !== undefined && o.day !== undefined)
        at.field("changes").fail(`changes the game's own day (its places, its path): with a "day" of yours, change that day instead`);
    changes?.forEach((c, i) => {
        if ("rail" in c && changes.findIndex((d) => "rail" in d) < i)
            at.field("changes").index(i).field("rail").fail("is changes' second rail: a character walks one path a map");
        if ("anchor" in c && changes.findIndex((d) => "anchor" in d && d.anchor === c.anchor) < i)
            at.field("changes").index(i).field("anchor").fail(`moves ${c.anchor} again: one change a place`);
    });
    return {
        id: text(o.id, at.field("id"), { pattern: ID, max: 20 }),
        name: name ?? takes.actor,
        look: takes.actor,
        takes,
        ...(name !== undefined ? { renamed: true } : {}),
        ...(place !== undefined ? { place } : {}),
        ...(changes !== undefined ? { changes } : {}),
        age,
        day,
        ...(talk !== undefined ? { talk } : {}),
        ...(voice !== undefined ? { voice } : {}),
        ...(reacts !== undefined ? { reacts } : {}),
    };
}
function readNpc(o, at) {
    if (o.takes !== undefined)
        return readTaken(o, at);
    object(o, at, ["format", "id", "name", "look", "age", "day", "talk", "voice", "unseen", "reacts", "moves"]);
    if (o.look === undefined)
        at.fail('wants one of "look" (a new character: the game\'s character it is a copy of) and "takes" (a character the game placed, taken where it stands)');
    const age = text(o.age, at.field("age"));
    if (age !== "child" && age !== "adult")
        return at.field("age").fail('wants "child" or "adult"');
    const all = list(o.day, at.field("day"), { min: 1, max: 16 });
    const hides = all.flatMap((x, i) => (x !== null && typeof x === "object" && !Array.isArray(x) && "hide" in x ? [i] : []));
    if (hides.length > 1)
        at.field("day").index(hides[1]).fail("hides twice: one seek a day");
    const hide = hides.length
        ? text(object(all[hides[0]], at.field("day").index(hides[0]), ["hide"]).hide, at.field("day").index(hides[0]).field("hide"), { pattern: ID, max: 24 })
        : undefined;
    const places = all.map((_, i) => i).filter((i) => !hides.includes(i));
    if (!places.length)
        at.field("day").fail("only hides: wants its own place too, where it is when not hiding");
    const day = places.map((i) => readAction(all[i], at.field("day").index(i), places.length === 1));
    const apart = (x, y) => !!x.while && !!y.while && x.while.flag === y.while.flag && !x.while.not !== !y.while.not;
    for (let i = 1; i < day.length; i++) {
        if (day[i].at < day[i - 1].at || (day[i].at === day[i - 1].at && !apart(day[i], day[i - 1]))) {
            at.field("day").index(places[i]).field("at").fail("comes before the action above it: the day is in the order of the hours");
        }
    }
    day.forEach((a, i) => {
        if (a.id !== undefined && day.findIndex((b) => b.id === a.id) < i)
            at.field("day").index(places[i]).field("id").fail(`"${a.id}" names an action above already`);
    });
    const maps = new Map();
    for (const a of day)
        maps.set(a.map, [...(maps.get(a.map) ?? []), a]);
    for (const [map, acts] of maps) {
        if (acts.filter((a) => "walk" in a || "path" in a).length > 1)
            at.field("day").fail(`walks two paths in ${map}: one a map`);
        if (acts.filter((a) => "go" in a).length > 9)
            at.field("day").fail(`goes to more than 9 places in ${map}`);
        if (acts.length > 10)
            at.field("day").fail(`has more than 10 actions in ${map}`);
    }
    if (maps.size > 4)
        at.field("day").fail("goes through more than 4 maps");
    const talk = optional(o, "talk", at, readTalk);
    const voice = optional(o, "voice", at, (x, a) => path(x, a, SOUND));
    const unseen = optional(o, "unseen", at, (x, a) => (x === true || x === false ? x : a.fail("is true or false")));
    const reacts = optional(o, "reacts", at, (x, a) => list(x, a, { min: 1, max: 8 }).map((r, i) => readReaction(r, a.index(i))));
    const moves = optional(o, "moves", at, (x, a) => {
        const m = object(x, a, ["walk", "run"]);
        const walk = optional(m, "walk", a, readMove);
        const run = optional(m, "run", a, readMove);
        if (!walk && !run)
            a.fail('wants "walk" or "run"');
        return { ...(walk ? { walk } : {}), ...(run ? { run } : {}) };
    });
    return {
        id: text(o.id, at.field("id"), { pattern: ID, max: 20 }),
        name: localized(o.name ?? at.field("name").fail("wants its name"), at.field("name")),
        look: text(o.look, at.field("look"), { pattern: GAME_NAME }),
        age,
        day,
        ...(talk !== undefined ? { talk } : {}),
        ...(voice !== undefined ? { voice } : {}),
        ...(hide !== undefined ? { hide } : {}),
        ...(unseen ? { unseen: true } : {}),
        ...(reacts !== undefined ? { reacts } : {}),
        ...(moves !== undefined ? { moves } : {}),
    };
}
function fromV1(o) {
    const talk = o.talk;
    if (talk === null || typeof talk !== "object" || Array.isArray(talk))
        return o;
    const { says: _says, ...rest } = talk;
    const { talk: _talk, ...others } = o;
    return Object.keys(rest).length ? { ...others, talk: rest } : others;
}
export const NPC = { structure: "npc", current: 4, migrate: { 1: fromV1, 2: (o) => o, 3: (o) => o }, read: readNpc };
export const ownDay = (npc) => npc.day.some((a) => "own" in a);
export function readNpcFile(file, value) {
    return readFile(NPC, file, value);
}
let flagSet = () => false;
export function readFlagsWith(read) {
    flagSet = read;
}
export const holdsNow = (a) => !a.while || flagSet(a.while.flag) !== Boolean(a.while.not);
export function actionAt(npc, hour) {
    const day = npc.day.filter(holdsNow);
    if (!day.length)
        return null;
    let a = day[day.length - 1];
    for (const x of day)
        if (x.at <= hour)
            a = x;
    return a;
}
export const mapsOf = (npc) => [...new Set(npc.day.map((a) => a.map))];
