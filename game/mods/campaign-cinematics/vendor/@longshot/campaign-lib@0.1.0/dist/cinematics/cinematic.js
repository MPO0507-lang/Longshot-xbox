import { formatRefused } from "../data/format.js";
export class CinematicError extends Error {
}
function fail(at, why) {
    throw new CinematicError(`${at}: ${why}`);
}
const isObject = (v) => typeof v === "object" && v !== null && !Array.isArray(v);
function obj(v, at, fields) {
    if (!isObject(v))
        fail(at, "wants an object");
    for (const k of Object.keys(v))
        if (!fields.includes(k) && !k.startsWith("x-"))
            fail(`${at}.${k}`, `is not a field (${fields.join(", ")})`);
    return v;
}
function num(v, at, min, max) {
    if (typeof v !== "number" || !Number.isFinite(v) || v < min || v > max)
        fail(at, `wants a number from ${min} to ${max}`);
    return v;
}
function str(v, at, pattern) {
    if (typeof v !== "string" || !pattern.test(v))
        fail(at, `wants a text matching ${pattern}`);
    return v;
}
function arr(v, at, min, max) {
    if (!Array.isArray(v) || v.length < min || v.length > max)
        fail(at, `wants a list of ${min} to ${max}`);
    return v;
}
function nums(v, at, n) {
    return arr(v, at, n, n).map((x, i) => num(x, `${at}[${i}]`, -1e5, 1e5));
}
function frames(v, at, n, length) {
    const list = arr(v, at, 1, 4096);
    let last = -1;
    for (let i = 0; i < list.length; i++) {
        const f = list[i];
        if (!Array.isArray(f) || f.length !== n + 1)
            fail(`${at}[${i}]`, `wants a list of a time and ${n} numbers`);
        for (let k = 0; k <= n; k++) {
            const x = f[k];
            if (typeof x !== "number" || !(x >= -1e5 && x <= 1e5))
                fail(`${at}[${i}][${k}]`, "wants a number from -100000 to 100000");
        }
        const t = f[0];
        if (i === 0 ? t !== 0 : t <= last)
            fail(`${at}[${i}][0]`, i === 0 ? "the first key is at 0 s" : "each key later than the one before");
        if (t > length + 1e-3)
            fail(`${at}[${i}][0]`, `is past the cinematic's length (${length} s)`);
        last = t;
    }
    return list;
}
const FILE = /^[a-z0-9_][a-z0-9_.-]*\/?[a-z0-9_.-]*$/;
const NAME = /^[A-Za-z][A-Za-z0-9_.-]{0,63}$/;
const ID = /^[a-z][a-z0-9]*(-[a-z0-9]+)*$/;
const NPC = /^([a-z][a-z0-9]*(-[a-z0-9]+)*|[A-Z][A-Za-z0-9_]{0,63})$/;
function file(v, at, ext) {
    const f = str(v, at, FILE);
    if (f.split("/").some((p) => p === "." || p === "..") || !ext.some((e) => f.endsWith(e)))
        fail(at, `wants a ${ext.join(" or ")} file of the cinematic's folder`);
    return f;
}
function readEvent(v, at, length) {
    const o = obj(v, at, ["t", "sound", "at", "volume", "set", "play", "npc", "look", "hidden", "effects", "over"]);
    const t = num(o.t, `${at}.t`, 0, length);
    const kinds = ["sound", "set", "play", "look"].filter((k) => k in o);
    if (kinds.length !== 1)
        fail(at, 'wants one of "sound", "set", "play" or "look"');
    const own = { sound: ["at", "volume"], set: [], play: ["npc"], look: ["hidden", "effects", "over"] };
    for (const k of Object.keys(o)) {
        if (k !== "t" && k !== kinds[0] && !k.startsWith("x-") && !own[kinds[0]].includes(k))
            fail(`${at}.${k}`, `is not a field of a "${kinds[0]}" event`);
    }
    if (kinds[0] === "sound") {
        return {
            t,
            sound: file(o.sound, `${at}.sound`, [".wav", ".ogg"]),
            ...(o.at !== undefined ? { at: nums(o.at, `${at}.at`, 3) } : {}),
            volume: o.volume === undefined ? 1 : num(o.volume, `${at}.volume`, 0, 2),
        };
    }
    if (kinds[0] === "set")
        return { t, set: str(o.set, `${at}.set`, NAME) };
    if (kinds[0] === "play") {
        const npc = o.npc === undefined ? undefined : str(o.npc, `${at}.npc`, NPC);
        return { t, play: o.play === null ? null : str(o.play, `${at}.play`, NAME), ...(npc !== undefined ? { npc } : {}) };
    }
    const hidden = o.hidden === undefined ? undefined : typeof o.hidden === "boolean" ? o.hidden : fail(`${at}.hidden`, "is true or false");
    const effects = o.effects === undefined ? undefined : num(o.effects, `${at}.effects`, 0.2, 5);
    if (hidden === undefined && effects === undefined)
        fail(at, 'a look wants "hidden", "effects" or both');
    return {
        t,
        look: str(o.look, `${at}.look`, ID),
        ...(hidden !== undefined ? { hidden } : {}),
        ...(effects !== undefined ? { effects } : {}),
        ...(o.over !== undefined ? { over: num(o.over, `${at}.over`, 0, 30) } : {}),
    };
}
export function readCinematic(file_, v) {
    const o = obj(v, file_, ["$schema", "format", "length", "camera", "props", "fx", "link", "events"]);
    if (o.$schema !== undefined && typeof o.$schema !== "string")
        fail(`${file_}.$schema`, "wants its JSON Schema's address, a text");
    const refused = formatRefused(o.format, "cinematic", 1) && formatRefused(o.format, "cinematic", 2);
    if (refused)
        fail(`${file_}.format`, refused);
    const length = num(o.length, `${file_}.length`, 0.1, 120);
    const camera = frames(o.camera, `${file_}.camera`, 7, length);
    for (let i = 0; i < camera.length; i++) {
        const f = camera[i];
        const dx = f[1] - f[4], dy = f[2] - f[5], dz = f[3] - f[6];
        if (dx * dx + dy * dy + dz * dz < 1e-4)
            fail(`${file_}.camera[${i}]`, "looks at its own eye");
        if (f[7] < 5 || f[7] > 140)
            fail(`${file_}.camera[${i}][7]`, "a field of view of 5 to 140 degrees");
    }
    const props = arr(o.props ?? [], `${file_}.props`, 0, 8).map((p, i) => {
        const a = `${file_}.props[${i}]`;
        const q = obj(p, a, ["item", "frames"]);
        return { item: str(q.item, `${a}.item`, ID), frames: frames(q.frames, `${a}.frames`, 8, length) };
    });
    const fx = arr(o.fx ?? [], `${file_}.fx`, 0, 16).map((x, i) => {
        const a = `${file_}.fx[${i}]`;
        const q = obj(x, a, ["image", "count", "spread", "rise", "life", "bone", "along", "frames"]);
        if (q.along !== undefined && q.bone === undefined)
            fail(`${a}.along`, 'is along a bone of Link\'s: wants its "bone"');
        return {
            image: file(q.image, `${a}.image`, [".png"]),
            count: Math.round(num(q.count ?? 1, `${a}.count`, 1, 32)),
            spread: num(q.spread ?? 0, `${a}.spread`, 0, 5),
            rise: num(q.rise ?? 0, `${a}.rise`, 0, 10),
            life: num(q.life ?? 1, `${a}.life`, 0.1, 10),
            ...(q.bone !== undefined ? { bone: str(q.bone, `${a}.bone`, /^[A-Za-z]{1,16}$/), along: q.along === undefined ? [0, 0, 0.5] : nums(q.along, `${a}.along`, 3) } : {}),
            frames: frames(q.frames, `${a}.frames`, 4, length),
        };
    });
    let link;
    if (o.link !== undefined) {
        const l = obj(o.link, `${file_}.link`, ["at", "face"]);
        link = { at: nums(l.at, `${file_}.link.at`, 3), face: num(l.face ?? 0, `${file_}.link.face`, -360, 360) };
    }
    const events = arr(o.events ?? [], `${file_}.events`, 0, 64).map((e, i) => readEvent(e, `${file_}.events[${i}]`, length));
    events.forEach((e, i) => {
        if (i > 0 && e.t < events[i - 1].t)
            fail(`${file_}.events[${i}].t`, "is before the event before it: the events go in their time order");
    });
    return { length, camera, props, fx, ...(link ? { link } : {}), events };
}
