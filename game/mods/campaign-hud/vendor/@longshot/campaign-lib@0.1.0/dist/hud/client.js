import { update } from "longshot/game";
import { MODS } from "../data/mods.js";
import { reach } from "../data/reach.js";
import { there } from "../data/siblings.js";
export const HUD_MOD = MODS.hud;
export const TRIES = 600;
const FEATURE = "its lines over the game";
export function lineSender(hud, next, on) {
    const wanted = new Map();
    const taken = new Map();
    let sending = null;
    let again = false;
    let absent = false;
    const behind = () => [...wanted].filter(([id, t]) => !taken.has(id) || taken.get(id) !== t);
    async function send() {
        let tries = 0;
        for (; tries < (absent ? 1 : TRIES) && behind().length; tries++) {
            const h = await hud();
            for (const [id, text] of behind()) {
                if (!h)
                    break;
                try {
                    await h.show(id, text);
                    taken.set(id, text);
                    absent = false;
                }
                catch {
                    break;
                }
            }
            if (behind().length)
                await next();
        }
        if (tries >= TRIES)
            absent = true;
    }
    const start = () => {
        again = false;
        sending = send().finally(() => {
            sending = null;
            if (again && behind().length)
                start();
        });
    };
    return {
        line(id, text) {
            if (wanted.has(id) && wanted.get(id) === text)
                return;
            wanted.set(id, text);
            if (!on())
                return;
            if (sending)
                again = true;
            else
                start();
        },
        get absent() {
            return absent;
        },
        settled: () => sending ?? Promise.resolve(),
    };
}
const frame = () => new Promise((done) => {
    const sub = update.on(() => {
        sub.off();
        done();
    });
});
const sender = lineSender(() => reach(HUD_MOD, FEATURE), frame, () => there(HUD_MOD, FEATURE));
export function hudLine(id, text) {
    sender.line(id, text);
}
