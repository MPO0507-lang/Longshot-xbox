import { list, number, object, optional, path, readFile, text } from "../data/read.js";
const NAME = /^[a-z][a-z0-9-]{0,31}$/;
function quickPose(v) {
    if (!Array.isArray(v) || v.length !== 7)
        return null;
    for (const n of v)
        if (typeof n !== "number" || !Number.isFinite(n) || n < -1000 || n > 1000)
            return null;
    const q = Math.hypot(v[3], v[4], v[5], v[6]);
    return Math.abs(q - 1) > 0.01 ? null : v;
}
function pose(v, at) {
    const quick = quickPose(v);
    if (quick)
        return quick;
    const a = typeof at === "function" ? at() : at;
    const l = list(v, a, { min: 7, max: 7 }).map((n, i) => number(n, a.index(i), { min: -1000, max: 1000 }));
    const q = Math.hypot(l[3], l[4], l[5], l[6]);
    if (Math.abs(q - 1) > 0.01)
        a.fail(`its turn is not a unit quaternion (length ${q.toFixed(3)})`);
    return l;
}
function readRig(o, at) {
    object(o, at, ["format", "fps", "parts", "clips"]);
    const fps = number(o.fps, at.field("fps"), { min: 1, max: 60 });
    const parts = list(o.parts, at.field("parts"), { min: 1, max: 16 }).map((p, i) => {
        const pa = at.field("parts").index(i);
        const po = object(p, pa, ["name", "file", "rest"]);
        return { name: text(po.name, pa.field("name"), { pattern: NAME }), file: path(po.file, pa.field("file"), [".glb"]), rest: pose(po.rest, pa.field("rest")) };
    });
    const names = new Set(parts.map((p) => p.name));
    if (names.size !== parts.length)
        at.field("parts").fail("names a part twice");
    const co = object(o.clips, at.field("clips"), Object.keys((o.clips ?? {})));
    const clips = {};
    for (const [name, c] of Object.entries(co)) {
        const ca = at.field("clips").field(name);
        if (!NAME.test(name))
            ca.fail("is not a clip name (lower case words with -)");
        const cl = object(c, ca, ["loop", "length", "frames", "marks"]);
        if (typeof cl.loop !== "boolean")
            ca.field("loop").fail("wants true or false");
        const length = number(cl.length, ca.field("length"), { min: 0, max: 60 });
        const frames = list(cl.frames, ca.field("frames"), { min: 1, max: 3600 }).map((f, k) => {
            if (!Array.isArray(f) || f.length !== parts.length)
                list(f, ca.field("frames").index(k), { min: parts.length, max: parts.length });
            return f.map((p, j) => pose(p, () => ca.field("frames").index(k).index(j)));
        });
        if (Math.abs((frames.length - 1) / fps - length) > 1.5 / fps)
            ca.fail(`${frames.length} frames at ${fps} a second is not ${length} s`);
        const marks = (optional(cl, "marks", ca, (x, a) => list(x, a, { max: 32 })) ?? []).map((m, k) => {
            const ma = ca.field("marks").index(k);
            const mo = object(m, ma, ["at", "name"]);
            return { at: number(mo.at, ma.field("at"), { min: 0, max: length }), name: text(mo.name, ma.field("name"), { pattern: NAME }) };
        });
        clips[name] = { loop: cl.loop, length, frames, marks };
    }
    if (!clips.idle)
        at.field("clips").fail('wants an "idle" clip (what it plays when nothing else is)');
    return { fps, parts, clips };
}
export const RIG = { structure: "rig", current: 1, migrate: {}, read: readRig };
export function readRigFile(file, value) {
    return readFile(RIG, file, value);
}
