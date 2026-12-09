import { getFlag } from "../flags/client.js";
export const BEGUN = ":start.begun";
export function begun(start) {
    if (!start.arrive)
        return true;
    return getFlag(BEGUN) !== 0;
}
