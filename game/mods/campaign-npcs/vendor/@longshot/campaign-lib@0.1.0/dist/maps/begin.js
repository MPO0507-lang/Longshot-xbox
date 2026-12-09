import files from "../data/files.js";
import { dataDir, parsed } from "../data/read.js";
const ARRIVAL = /^[a-z][a-z0-9]*(-[a-z0-9]+)*:[A-Za-z][A-Za-z0-9_]*$/;
export function readBegin(read = files.textSync) {
    const file = `${dataDir("start")}/start.json`;
    if (!files.exists(file))
        return undefined;
    const arrive = parsed(file, read(file)).arrive;
    if (typeof arrive !== "string" || !ARRIVAL.test(arrive))
        return undefined;
    const [map, start] = arrive.split(":");
    return { map, start };
}
