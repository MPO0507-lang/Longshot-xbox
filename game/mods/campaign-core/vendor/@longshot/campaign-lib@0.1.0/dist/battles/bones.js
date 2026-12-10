import { list, number, object, readFile, text } from "../data/read.js";
import { keysOf } from "./enemy.js";
function readClip(v, at) {
    const o = object(v, at, ["loop", "length", "bones", "frames", "marks"]);
    const bones = list(o.bones, at.field("bones"), { max: 64 }).map((b, i) => text(b, at.field("bones").index(i), { pattern: /^[ -~]{1,63}$/ }));
    const frames = list(o.frames, at.field("frames"), { min: 1, max: 3600 }).map((f, i) => {
        const row = list(f, at.field("frames").index(i), { min: bones.length, max: bones.length });
        return row.map((t, k) => {
            const [p, y, r] = list(t, at.field("frames").index(i).index(k), { min: 3, max: 3 }).map((n) => number(n, at.field("frames").index(i).index(k), { min: -720, max: 720 }));
            return [p, y, r];
        });
    });
    return {
        loop: o.loop === true,
        length: number(o.length, at.field("length"), { min: 0, max: 120 }),
        bones,
        frames,
        marks: list(o.marks ?? [], at.field("marks"), { max: 32 }).map((m, i) => {
            const mo = object(m, at.field("marks").index(i), ["at", "name"]);
            return { at: number(mo.at, at.field("marks").index(i).field("at"), { min: 0, max: 120 }), name: text(mo.name, at.field("marks").index(i).field("name"), { pattern: /^[a-z][a-z0-9-]{0,31}$/ }) };
        }),
    };
}
function readBones(o, at) {
    object(o, at, ["format", "fps", "clips"]);
    const c = object(o.clips, at.field("clips"), keysOf(o.clips));
    const clips = {};
    for (const [k, v] of Object.entries(c))
        clips[k] = readClip(v, at.field("clips").field(k));
    return { fps: number(o.fps, at.field("fps"), { min: 1, max: 120 }), clips };
}
export const BONES = { structure: "bones", current: 1, migrate: {}, read: readBones };
export function readBonesFile(file, value) {
    return readFile(BONES, file, value);
}
export function sampleBones(b, c, t) {
    const n = c.frames.length;
    const f = Math.max(0, c.loop && c.length > 0 ? (t % c.length) * b.fps : Math.min(t * b.fps, n - 1));
    const i = Math.min(n - 1, Math.floor(f));
    const j = Math.min(n - 1, i + 1);
    const u = f - i;
    return c.bones.map((bone, k) => {
        const a = c.frames[i][k];
        const z = c.frames[j][k];
        return { bone, turn: { pitch: a[0] + (z[0] - a[0]) * u, yaw: a[1] + (z[1] - a[1]) * u, roll: a[2] + (z[2] - a[2]) * u } };
    });
}
