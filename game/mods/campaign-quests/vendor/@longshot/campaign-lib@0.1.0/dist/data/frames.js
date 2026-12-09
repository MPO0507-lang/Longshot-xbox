// A wait of one frame: the entry's start spread over frames, each part well within the 5 ms of CPU a callback may run
// (docs/modding/api-guide.md#budgets-and-faults: past it the callback faults, and the mod can be stopped).
import { update } from "longshot/game";
export function nextFrame() {
    return new Promise((resolve) => {
        const s = update.on(() => {
            s.off();
            resolve();
        });
    });
}
