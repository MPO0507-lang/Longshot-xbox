// (shared code of the start submod, system/campaign-start: the campaign's content module reads the start's
// arrival to make a new game load its map, docs/modding/mods-together.md#shared-source)
// The start structure, "flame.start/1" (game/mods/campaign-start/docs/start.md): how a new game of the campaign starts: the game's one-shot
// events (cutscenes) it skips, as Longshot's Skip opening does (the game's opening, its intro video), and the map and
// arrival point of the campaign's own a new game takes Link to.
import files from "../data/files.js";
import { dataDir, list, number, object, optional, readFile, text, parsed } from "../data/read.js";
/** An event's name as the game asks for it (`Opening_Introduction`): 1 to 79 letters, digits and `_`. */
const EVENT = /^[A-Za-z][A-Za-z0-9_]{0,78}$/;
/** A map's arrival point, as an exit names it: `<map id>:<arrival>` (`emberfall:Gate`). */
const ARRIVAL = /^[a-z][a-z0-9]*(-[a-z0-9]+)*:[A-Za-z][A-Za-z0-9_]*$/;
function readStartObject(o, at) {
    object(o, at, ["format", "skip", "arrive", "hour"]);
    const skip = (o.skip === undefined ? [] : list(o.skip, at.field("skip"), { min: 0, max: 16 })).map((e, i) => text(e, at.field("skip").index(i), { pattern: EVENT }));
    const twice = skip.find((e, i) => skip.indexOf(e) !== i);
    if (twice)
        at.field("skip").fail(`names ${twice} twice`);
    const arrive = optional(o, "arrive", at, (v, a) => text(v, a, { pattern: ARRIVAL }));
    const hour = optional(o, "hour", at, (v, a) => number(v, a, { min: 0, max: 23.99 }));
    const when = hour === undefined ? {} : { hour };
    if (arrive === undefined)
        return { skip, ...when };
    const [map, start] = arrive.split(":");
    return { skip, arrive: { map, start }, ...when };
}
export const START = { structure: "start", current: 1, migrate: {}, read: readStartObject };
export function readStartFile(file, value) {
    return readFile(START, file, value);
}
/** The folder of the campaign's start, in its data folder (`dataDir(START_DIR)`: `data/start` from the campaign's root,
 *  `start` from the start submod, anchored at the data folder). */
export const START_DIR = "start";
/** The start's file, where the reading mod finds it. */
export const startFile = () => `${dataDir(START_DIR)}/start.json`;
/** The campaign's start, read through `read`: none (nothing skipped, the game's own start) when it has no
 *  `data/start/start.json`. */
export function readStart(read = files.textSync) {
    const file = startFile();
    if (!files.exists(file))
        return { skip: [] };
    return readStartFile(file, parsed(file, read(file)));
}
