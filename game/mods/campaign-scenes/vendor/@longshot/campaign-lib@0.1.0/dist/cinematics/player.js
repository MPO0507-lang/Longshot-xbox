import { animSlots, animation, clearAnimationRules, list as actorList, play, pose, setAnimationRules, setPosition, setRotation } from "longshot/actors";
import audio from "longshot/audio";
import camera from "longshot/camera";
import gfx from "longshot/gfx";
const RAD = Math.PI / 180;
const SIZE_STEP = 0.12;
const MAKES = 2;
const LIFT = 0.6;
const POSE_EVERY = 3;
const ALPHA_STEPS = 8;
function mul(a, b) {
    const out = [];
    for (let r = 0; r < 3; r++)
        for (let c = 0; c < 3; c++)
            out.push(a[r * 3] * b[c] + a[r * 3 + 1] * b[3 + c] + a[r * 3 + 2] * b[6 + c]);
    return out;
}
const ry = (d) => [Math.cos(d * RAD), 0, Math.sin(d * RAD), 0, 1, 0, -Math.sin(d * RAD), 0, Math.cos(d * RAD)];
const rx = (d) => [1, 0, 0, 0, Math.cos(d * RAD), -Math.sin(d * RAD), 0, Math.sin(d * RAD), Math.cos(d * RAD)];
const rz = (d) => [Math.cos(d * RAD), -Math.sin(d * RAD), 0, Math.sin(d * RAD), Math.cos(d * RAD), 0, 0, 0, 1];
const matrixOf = (r) => mul(mul(ry(r.yaw), rx(-r.pitch)), rz(r.roll));
function anglesOf(m) {
    const s = Math.max(-1, Math.min(1, m[5]));
    if (Math.abs(s) > 0.99999)
        return { yaw: Math.atan2(-m[6], m[0]) / RAD, pitch: Math.asin(s) / RAD, roll: 0 };
    return { yaw: Math.atan2(m[2], m[8]) / RAD, pitch: Math.asin(s) / RAD, roll: Math.atan2(m[3], m[4]) / RAD };
}
function quatMatrix(x, y, z, w) {
    return [
        1 - 2 * (y * y + z * z), 2 * (x * y - z * w), 2 * (x * z + y * w),
        2 * (x * y + z * w), 1 - 2 * (x * x + z * z), 2 * (y * z - x * w),
        2 * (x * z - y * w), 2 * (y * z + x * w), 1 - 2 * (x * x + y * y),
    ];
}
const apply = (m, v) => ({ x: m[0] * v.x + m[1] * v.y + m[2] * v.z, y: m[3] * v.x + m[4] * v.y + m[5] * v.z, z: m[6] * v.x + m[7] * v.y + m[8] * v.z });
const add = (a, b) => ({ x: a.x + b.x, y: a.y + b.y, z: a.z + b.z });
function onBone(bones, alias, along) {
    let i = bones.findIndex((b) => b.alias === alias);
    if (i < 0)
        return undefined;
    const chain = [];
    for (let n = 0; i >= 0 && n < bones.length; n++, i = bones[i].parent)
        chain.unshift(bones[i]);
    let m = [1, 0, 0, 0, 1, 0, 0, 0, 1];
    let t = { x: 0, y: 0, z: 0 };
    for (const b of chain) {
        t = add(t, apply(m, b.translation));
        m = mul(m, matrixOf(b.rotation));
    }
    return add(t, apply(m, along));
}
function sample(frames, t) {
    let lo = 0;
    let hi = frames.length - 1;
    if (t >= frames[hi][0])
        return frames[hi].slice(1);
    if (t <= frames[0][0])
        return frames[0].slice(1);
    while (hi - lo > 1) {
        const mid = (lo + hi) >> 1;
        if (frames[mid][0] <= t)
            lo = mid;
        else
            hi = mid;
    }
    const a = frames[lo];
    const b = frames[hi];
    const k = (t - a[0]) / (b[0] - a[0]);
    const out = [];
    for (let n = 1; n < a.length; n++)
        out.push(a[n] + (b[n] - a[n]) * k);
    return out;
}
const loaded = new Map();
function soundOf(path) {
    let s = loaded.get(path);
    if (!s)
        loaded.set(path, (s = audio.load(path)));
    return s;
}
export const NPC_NEAR = 60;
export function playCinematic(c, hooks) {
    const view = hooks.skip === true ? null : camera.override();
    try {
        return playOn(c, hooks, view);
    }
    catch (e) {
        try {
            view?.release();
        }
        catch {
        }
        throw e;
    }
}
function playOn(c, hooks, view) {
    const turn = ry(hooks.origin.face);
    const here = (p) => add(hooks.origin.at, apply(turn, { x: p[0], y: p[1], z: p[2] }));
    let skipping = hooks.skip === true;
    let t = 0;
    let next = 0;
    let linkHeld = false;
    const npcsHeld = new Map();
    const npcsBefore = new Map();
    let ruled = "[]";
    let over = false;
    const looks = new Set();
    const voices = [];
    const props = (skipping ? [] : c.props).map((p) => {
        const made = { shape: null, frames: p.frames };
        const mesh = hooks.meshOf(p.item);
        if (!mesh)
            hooks.log(`cinematics: the prop ${p.item} has no mesh`);
        else {
            gfx
                .model(mesh)
                .then((m) => {
                if (!over)
                    made.shape = gfx.world.model(m, hooks.origin.at, { scale: 0.001, occlude: "hide" });
            })
                .catch((e) => hooks.log(`cinematics: the prop ${p.item}'s mesh ${mesh}: ${String(e)}`));
        }
        return made;
    });
    const link0 = hooks.link();
    const fx = (skipping ? [] : c.fx).map((x) => ({
        x,
        sprites: Array.from({ length: x.count }, (_, k) => {
            const a = k * 2.39996;
            const d = x.spread * Math.sqrt((k + 0.5) / x.count);
            return { shape: null, made: 0, off: { x: Math.cos(a) * d, y: (((k * 37) % 11) / 11) * x.spread * 0.3, z: Math.sin(a) * d }, k: (k + 0.5) / x.count, phase: (k * 0.618) % 1, alpha: -1, styled: null };
        }),
    }));
    let makes = 0;
    let bones;
    let poseAge = 0;
    const sized = (x, g, size, at) => {
        if (size < 0.02) {
            g.shape?.release();
            g.shape = null;
            return null;
        }
        if ((!g.shape || Math.abs(size - g.made) / g.made > SIZE_STEP) && makes < MAKES) {
            makes++;
            g.shape?.release();
            g.shape = gfx.world.billboard(at, { image: hooks.file(x.image), size, occlude: "hide" });
            if (x.bone && link0)
                g.shape.follow(link0);
            g.made = size;
        }
        else
            g.shape?.moveTo(at);
        return g.shape;
    };
    const mark = c.link ? here(c.link.at) : null;
    let put = 0;
    let putFrames = 0;
    if (mark && link0) {
        try {
            const now = actorList({ type: "Player", limit: 1 })[0]?.position;
            if (now && Math.hypot(now.x - mark.x, now.z - mark.z) > 0.15) {
                if (setPosition(link0, { x: now.x, y: Math.max(now.y, mark.y) + LIFT, z: now.z }))
                    put = 1;
                else
                    hooks.log("cinematics: Link not put at his place");
            }
            if (!setRotation(link0, { yaw: hooks.origin.face + c.link.face, pitch: 0, roll: 0 }))
                hooks.log("cinematics: Link not turned (the game turns him itself)");
        }
        catch (e) {
            over = true;
            throw e;
        }
    }
    const putting = () => {
        if (put === 0 || !mark || !link0)
            return false;
        putFrames++;
        if (put === 1 && putFrames >= 4) {
            if (!setPosition(link0, { x: mark.x, y: mark.y + LIFT / 2, z: mark.z }))
                hooks.log("cinematics: Link not put at his place");
            put = 2;
        }
        else if (put === 2 && putFrames >= 8) {
            setPosition(link0, mark);
            if (putFrames >= 18)
                put = 0;
        }
        return put !== 0;
    };
    const rule = () => {
        const rules = [
            ...(linkHeld ? [{ type: "Player", slot: animSlots.body, cancel: true }] : []),
            ...[...npcsHeld.values()].map((key) => ({ key, slot: animSlots.body, cancel: true })),
        ];
        const now = JSON.stringify(rules);
        if (now === ruled)
            return;
        try {
            if (rules.length)
                setAnimationRules(rules);
            else
                clearAnimationRules();
            ruled = now;
        }
        catch (e) {
            hooks.log(`cinematics: the bodies ${rules.length ? "not held" : "not given back"}: ${String(e)}`);
        }
    };
    const bodyState = (actor) => {
        try {
            return animation(actor)?.find((x) => x.slot === animSlots.body)?.name ?? null;
        }
        catch {
            return null;
        }
    };
    const giveBack = (npc) => {
        const was = npcsBefore.get(npc);
        npcsBefore.delete(npc);
        if (!was?.state)
            return;
        try {
            if (!play(was.actor, animSlots.body, was.state))
                hooks.log(`cinematics: ${npc}'s own ${was.state} not played again now`);
        }
        catch (err) {
            hooks.log(`cinematics: ${npc}'s own ${was.state}: ${String(err)}`);
        }
    };
    const npcOf = (who) => {
        if (!/^[A-Z]/.test(who))
            return hooks.npc?.(who);
        const found = actorList({ file: who, near: { position: hooks.origin.at, within: NPC_NEAR }, nearest: true, limit: 1 })[0];
        return found ? { actor: found.actor, key: found.key } : undefined;
    };
    const fire = (e) => {
        if ("sound" in e) {
            let s;
            try {
                s = soundOf(hooks.file(e.sound));
            }
            catch (err) {
                hooks.log(`cinematics: the sound ${e.sound}: ${String(err)}`);
                return;
            }
            voices.push(e.at ? audio.playAt(s, here(e.at), { volume: e.volume, near: 4, far: 60 }) : audio.play(s, { volume: e.volume }));
        }
        else if ("set" in e) {
            hooks.setFlag(e.set);
            hooks.log(`cinematics: ${e.set} set`);
        }
        else if ("play" in e && e.npc !== undefined) {
            if (!e.play) {
                npcsHeld.delete(e.npc);
                rule();
                return giveBack(e.npc);
            }
            const n = npcOf(e.npc);
            if (!n)
                return hooks.log(`cinematics: ${e.npc} is not here: its ${e.play} not played`);
            if (!npcsBefore.has(e.npc))
                npcsBefore.set(e.npc, { actor: n.actor, state: bodyState(n.actor) });
            npcsHeld.set(e.npc, n.key);
            rule();
            try {
                if (!play(n.actor, animSlots.body, e.play))
                    hooks.log(`cinematics: ${e.npc}'s ${e.play} not played now`);
            }
            catch (err) {
                hooks.log(`cinematics: ${e.npc}'s ${e.play}: ${String(err)}`);
            }
        }
        else if ("play" in e) {
            const l = hooks.link();
            linkHeld = e.play !== null;
            rule();
            if (!e.play)
                return;
            try {
                if (l && !play(l, animSlots.body, e.play))
                    hooks.log(`cinematics: Link's ${e.play} not played now`);
            }
            catch (err) {
                hooks.log(`cinematics: Link's ${e.play}: ${String(err)}`);
            }
        }
        else if (hooks.stageLook) {
            looks.add(e.look);
            hooks.stageLook(e.look, { ...(e.hidden !== undefined ? { hidden: e.hidden } : {}), ...(e.effects !== undefined ? { effects: e.effects } : {}), over: e.over ?? 0 });
        }
    };
    const hush = () => {
        for (const v of voices) {
            try {
                v.stop();
            }
            catch {
            }
        }
        voices.length = 0;
    };
    const stop = () => {
        if (over)
            return;
        over = true;
        try {
            view?.release();
        }
        catch {
        }
        for (const p of props)
            p.shape?.release();
        for (const f of fx)
            for (const s of f.sprites)
                s.shape?.release();
        linkHeld = false;
        npcsHeld.clear();
        rule();
        for (const npc of [...npcsBefore.keys()])
            giveBack(npc);
        for (const item of looks)
            hooks.stageLook?.(item, { hidden: false, effects: 1, over: 0.5 });
    };
    const draw = () => {
        if (!view)
            return;
        makes = 0;
        const cam = sample(c.camera, t);
        view.setPosition(here(cam));
        view.setTarget(here(cam.slice(3, 6)));
        view.setFov(cam[6]);
        for (const p of props) {
            if (!p.shape)
                continue;
            const s = sample(p.frames, t);
            const q = Math.hypot(s[3], s[4], s[5], s[6]) || 1;
            p.shape.moveTo(here(s));
            p.shape.setRotation(anglesOf(mul(turn, quatMatrix(s[3] / q, s[4] / q, s[5] / q, s[6] / q))));
            p.shape.setScale(Math.max(0.001, s[7]));
        }
        poseAge++;
        for (const { x, sprites } of fx) {
            const s = sample(x.frames, t);
            const size = s[3];
            if (size < 0.02) {
                for (const g of sprites)
                    if (g.shape) {
                        g.shape.release();
                        g.shape = null;
                    }
                continue;
            }
            for (const g of sprites) {
                const life = x.rise > 0 ? (t / x.life + g.phase) % 1 : 0;
                const flick = 1 + 0.12 * Math.sin(t * 17 + g.phase * 40) + 0.06 * Math.sin(t * 37 + g.phase * 13);
                const want = size;
                let at;
                if (x.bone) {
                    if (bones === undefined || poseAge >= POSE_EVERY) {
                        poseAge = 0;
                        const l = hooks.link();
                        bones = l ? (pose(l) ?? null) : null;
                    }
                    const along = x.along ?? [0, 0, 0.5];
                    const len = Math.hypot(...along) || 1;
                    const k = g.k + (x.rise * x.life * life) / len;
                    at = bones ? onBone(bones, x.bone, { x: along[0] * k + g.off.x * 0.3, y: along[1] * k + g.off.y * 0.3, z: along[2] * k + g.off.z * 0.3 }) : undefined;
                }
                else {
                    const up = x.rise * x.life * life;
                    at = here([s[0] + g.off.x * (1 + life), s[1] + g.off.y + up, s[2] + g.off.z * (1 + life)]);
                }
                const shape = at ? sized(x, g, want, at) : null;
                const alpha = Math.max(0, Math.min(1, (x.rise > 0 ? Math.min(1, 2.5 * (1 - life)) * (1 - 0.5 * life) : 1) * (0.85 + 0.15 * (flick - 1) / 0.18)));
                const step = Math.round(alpha * ALPHA_STEPS);
                if (shape && (step !== g.alpha || shape !== g.styled)) {
                    g.alpha = step;
                    g.styled = shape;
                    shape.setStyle({ color: `#ffffff${Math.round((255 * step) / ALPHA_STEPS).toString(16).padStart(2, "0")}` });
                }
            }
        }
    };
    const toLoad = skipping ? [] : [...new Set(c.events.flatMap((e) => ("sound" in e ? [e.sound] : [])))];
    return {
        frame(dt) {
            if (over)
                return false;
            if (skipping) {
                if (putting())
                    return true;
                for (const e of c.events.slice(next))
                    if (!("sound" in e))
                        fire(e);
                next = c.events.length;
                t = c.length;
                stop();
                return false;
            }
            const name = toLoad.shift();
            if (name !== undefined) {
                try {
                    soundOf(hooks.file(name));
                }
                catch (err) {
                    hooks.log(`cinematics: the sound ${name}: ${String(err)}`);
                }
            }
            if (putting() || toLoad.length > 0) {
                draw();
                return true;
            }
            t += dt;
            while (next < c.events.length && c.events[next].t <= t)
                fire(c.events[next++]);
            if (t >= c.length) {
                stop();
                return false;
            }
            draw();
            return true;
        },
        stop() {
            if (!over)
                hush();
            stop();
        },
        skip() {
            if (over || skipping)
                return;
            skipping = true;
            hush();
        },
    };
}
