import files from "longshot/files";
import * as log from "longshot/log";
let none;
export function noCampaign() {
    if (none === undefined) {
        try {
            files.list("");
            none = false;
        }
        catch (e) {
            if (e.name !== "ContextError")
                throw e;
            none = true;
            log.info("no campaign: this mod has no data to read, and does nothing");
        }
    }
    return none;
}
export function list(folder) {
    if (noCampaign())
        return [];
    try {
        return files.list(folder);
    }
    catch (e) {
        if (e.name !== "NotFoundError")
            throw e;
        return [];
    }
}
export function exists(path) {
    return noCampaign() ? false : files.exists(path);
}
export const text = (path) => files.text(path);
export const textSync = (path) => files.textSync(path);
export const bytes = (path) => files.bytes(path);
export const bytesSync = (path) => files.bytesSync(path);
export const json = files.json;
export const size = (path) => files.size(path);
export default { list, exists, text, textSync, bytes, bytesSync, json, size, noCampaign };
