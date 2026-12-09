// An NPC's voice (its npc.json's `voice`), played on its copy in the map Link is in, or where Link is when its copy is
// not there: when Link talks to it (the campaign's debug page's Talk). Shared code: the sounds it loads are the
// importer's (its module state its own), nothing at import.
import audio from "longshot/audio";
import * as log from "longshot/log";
import { copyHere } from "./present.js";
const voices = new Map();
/** Its voice played on its copy (or where Link is, when its copy is not in this map). */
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
