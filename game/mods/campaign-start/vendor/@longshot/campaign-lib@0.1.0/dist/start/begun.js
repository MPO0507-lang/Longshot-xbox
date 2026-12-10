import { flagsKept, getFlag } from "../flags/client.js";
import { beginsAnything } from "./start.js";
export const BEGUN = ":start.begun";
export function begun(start) {
    if (!beginsAnything(start) || !flagsKept())
        return true;
    return getFlag(BEGUN) !== 0;
}
