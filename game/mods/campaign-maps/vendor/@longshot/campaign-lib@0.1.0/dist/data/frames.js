import { update } from "longshot/game";
export function nextFrame() {
    return new Promise((resolve) => {
        const s = update.on(() => {
            s.off();
            resolve();
        });
    });
}
