import files from "../data/files.js";
import { dataDir, list, number, object, optional, readFile, text, parsed } from "../data/read.js";
const EVENT = /^[A-Za-z][A-Za-z0-9_]{0,78}$/;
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
export const START_DIR = "start";
export const startFile = () => `${dataDir(START_DIR)}/start.json`;
export function readStart(read = files.textSync) {
    const file = startFile();
    if (!files.exists(file))
        return { skip: [] };
    return readStartFile(file, parsed(file, read(file)));
}
