import audio from "longshot/audio";
import * as log from "longshot/log";
import { copyHere } from "./present.js";
const voices = new Map();
export function speak(npc) {
    if (!npc.voice)
        return;
    if (!voices.has(npc.voice)) {
        try {
            voices.set(npc.voice, audio.load(npc.voice));
        }
        catch (err) {
            log.error(`${npc.id}: its sound ${npc.voice} could not be loaded: ${String(err)}`);
            voices.set(npc.voice, null);
        }
    }
    const s = voices.get(npc.voice);
    if (!s)
        return;
    const here = copyHere(npc);
    if (here)
        audio.playOn(s, here.actor, { near: 3, far: 25 });
    else
        audio.play(s);
}
