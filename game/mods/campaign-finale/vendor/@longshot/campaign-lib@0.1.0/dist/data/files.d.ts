/** Whether this mod is played with no campaign to read (its anchored folder resolves to nothing). */
export declare function noCampaign(): boolean;
/** `files.list`: nothing with no campaign, and nothing for a folder the campaign does not have (a campaign with maps
 *  and no pickups has no `pickups` folder: none of that structure, as an empty folder would say; Longshot's list throws
 *  NotFoundError for it). */
export declare function list(folder: string): readonly string[];
/** `files.exists`: false with no campaign. */
export declare function exists(path: string): boolean;
export declare const text: (path: string) => Promise<string>;
export declare const textSync: (path: string) => string;
export declare const bytes: (path: string) => Promise<ArrayBuffer>;
export declare const bytesSync: (path: string) => ArrayBuffer;
export declare const json: typeof import("longshot/files").json;
export declare const size: (path: string) => number | null;
declare const _default: {
    list: typeof list;
    exists: typeof exists;
    text: typeof text;
    textSync: typeof textSync;
    bytes: typeof bytes;
    bytesSync: typeof bytesSync;
    json: typeof import("longshot/files").json;
    size: typeof size;
    noCampaign: typeof noCampaign;
};
export default _default;
