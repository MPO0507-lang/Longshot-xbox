import { update } from "longshot/game";
import { MODS } from "../data/mods.js";
import { reach } from "../data/reach.js";
import { there } from "../data/siblings.js";
export const HUD_MOD = MODS.hud;
const wanted = new Map();
const taken = new Map();
let sending = false;
let absent = false;
const behind = () => [...wanted].filter(([id, t]) => !taken.has(id) || taken.get(id) !== t);
const frame = () => new Promise((done) => {
    const sub = update.on(() => {
        sub.off();
        done();
    });
});
export const TRIES = 600;
async function send() {
    if (sending)
        return;
    sending = true;
    try {
        let tries = 0;
        for (const most = absent ? 1 : TRIES; tries < most && behind().length; tries++) {
            const hud = await reach(HUD_MOD, FEATURE);
            for (const [id, text] of behind()) {
                if (!hud)
                    break;
                try {
                    await hud.show(id, text);
                    taken.set(id, text);
                    absent = false;
                }
                catch {
                    break;
                }
            }
            if (behind().length)
                await frame();
        }
        if (tries >= TRIES)
            absent = true;
    }
    finally {
        sending = false;
    }
}
const FEATURE = "its lines over the game";
export function hudLine(id, text) {
    if (wanted.has(id) && wanted.get(id) === text)
        return;
    wanted.set(id, text);
    if (!there(HUD_MOD, FEATURE))
        return;
    void send();
}
