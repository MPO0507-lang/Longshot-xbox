import gfx from "longshot/gfx";
import { mix, place, sample } from "./pose.js";
const BLEND = 0.15;
const WALK = 1.6;
export function rigOn(actor, rig, mesh, models) {
    if (rig.parts.some((p) => !models.has(p.file)))
        return null;
    const r = { rig, mesh, shapes: [], clip: "idle", t: 0, rate: 1, from: null, fade: 0, shown: rig.parts.map((p) => p.rest), dead: false };
    for (const p of rig.parts) {
        const { at, rotation } = place(p.rest, mesh.scale, mesh.yaw, mesh.offset);
        const s = gfx.world.model(models.get(p.file), at, { ...rotation, scale: mesh.scale });
        s.follow(actor);
        r.shapes.push(s);
    }
    return r;
}
export function releaseRig(r) {
    for (const s of r.shapes)
        s.release();
    r.shapes.length = 0;
}
export function playClip(r, clip, rate = 1) {
    if (!Object.hasOwn(r.rig.clips, clip) || r.dead)
        return;
    if (clip === "death")
        r.dead = true;
    r.from = r.shown;
    r.fade = BLEND;
    r.clip = clip;
    r.t = 0;
    r.rate = rate;
}
const once = (r) => !r.rig.clips[r.clip].loop;
export function stepRig(r, dt, a, sound) {
    const clip = r.rig.clips[r.clip];
    const busy = once(r) && (r.dead || r.t < clip.length);
    if (!busy) {
        const moving = (a.speed ?? 0) > 0.4;
        if (a.behaviour && /attack/i.test(a.behaviour) && r.rig.clips.attack)
            playClip(r, "attack");
        else if (moving && r.rig.clips.walk) {
            const rate = Math.min(1.8, Math.max(0.6, (a.speed ?? WALK) / WALK));
            if (r.clip !== "walk")
                playClip(r, "walk", rate);
            else
                r.rate = rate;
        }
        else if (r.clip !== "idle")
            playClip(r, "idle");
    }
    const c = r.rig.clips[r.clip];
    const before = r.t;
    r.t += dt * r.rate;
    for (const m of c.marks) {
        const crossed = c.loop && c.length > 0
            ? Math.floor((r.t - m.at) / c.length) > Math.floor((before - m.at) / c.length) || (before === 0 && m.at === 0)
            : (before < m.at || (before === 0 && m.at === 0)) && r.t >= m.at;
        if (crossed)
            sound(m.name);
    }
    let poses = sample(c, r.rig.fps, r.t);
    if (r.from && r.fade > 0) {
        r.fade = Math.max(0, r.fade - dt);
        const u = 1 - r.fade / BLEND;
        const from = r.from;
        poses = poses.map((p, i) => mix(from[i], p, u));
        if (r.fade === 0)
            r.from = null;
    }
    r.shown = poses;
    poses.forEach((p, i) => {
        const { at, rotation } = place(p, r.mesh.scale, r.mesh.yaw, r.mesh.offset);
        r.shapes[i]?.moveTo(at);
        r.shapes[i]?.setRotation(rotation);
    });
}
