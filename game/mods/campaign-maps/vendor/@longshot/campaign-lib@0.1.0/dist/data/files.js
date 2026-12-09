// The campaign's files as every system reads them: `longshot/files`, except that a mod played with no campaign (an
// installed system mod, on its own: its anchor resolves to nothing) reads an empty campaign instead of faulting. With
// no campaign a folder lists nothing and no file exists, so each system reads no data and does nothing; the first read
// says so once in the mod's log. Reading a file by its name (text, json, bytes) still fails: nothing names one when
// every folder is empty.
// A campaign need not have every structure either: a folder it does not have lists nothing (`list`), so a system reads
// none of that structure and the systems that read another's (the maps lay the pickups and the shelf shops) go on.
//
// (Longshot throws ContextError for an anchored read with no campaign, the same error as a read made where it may not
// be: until it can be asked whether the anchor resolved, the first listing's ContextError is taken as "no campaign")
import files from "longshot/files";
import * as log from "longshot/log";
let none;
/** Whether this mod is played with no campaign to read (its anchored folder resolves to nothing). */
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
/** `files.list`: nothing with no campaign, and nothing for a folder the campaign does not have (a campaign with maps
 *  and no pickups has no `pickups` folder: none of that structure, as an empty folder would say; Longshot's list throws
 *  NotFoundError for it). */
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
/** `files.exists`: false with no campaign. */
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
