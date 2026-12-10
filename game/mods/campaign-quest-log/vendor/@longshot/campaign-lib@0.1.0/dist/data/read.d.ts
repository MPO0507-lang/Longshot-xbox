/** A value of a data file: JSON. */
export type Json = null | boolean | number | string | readonly Json[] | {
    readonly [key: string]: Json;
};
/** A broken file: the file, the path inside it, and what its structure wants there. */
export declare class DataError extends Error {
    readonly file: string;
    readonly at: string;
    readonly why: string;
    constructor(file: string, at: string, why: string);
}
/** A place in a data file, for the reads of one structure: each read names the path it reads. */
export declare class At {
    readonly file: string;
    readonly path: string;
    constructor(file: string, path?: string);
    /** A field of this object. */
    field(name: string): At;
    /** An entry of this list. */
    index(i: number): At;
    fail(why: string): never;
}
/** A data file's text as JSON. Text that is not JSON (a trailing comma, a missing quote) is a broken file like any
 *  other: said with the file's name, which the parser's own error does not have. */
export declare function parsed(file: string, text: string): Json;
/** An object, whose fields are only those named: a field the structure does not have is a mistake (a typo, or a
 *  field of a newer version), said with its name. `x-` fields are the author's own notes, never read. */
export declare function object(v: Json | undefined, at: At, fields: readonly string[]): {
    readonly [key: string]: Json;
};
export declare function text(v: Json | undefined, at: At, opts?: {
    pattern?: RegExp;
    max?: number;
}): string;
export declare function number(v: Json | undefined, at: At, opts?: {
    min?: number;
    max?: number;
    whole?: boolean;
}): number;
export declare function list(v: Json | undefined, at: At, opts?: {
    min?: number;
    max?: number;
}): readonly Json[];
/** A field that may be left out: `undefined` then, else its value read by `read`. */
export declare function optional<T>(o: {
    readonly [key: string]: Json;
}, name: string, at: At, read: (v: Json, at: At) => T): T | undefined;
/** A text in the player's languages: one text for every language, or `{ "en": "...", "fr": "..." }` (English first,
 *  the language a missing one falls back to). */
export type Localized = string | {
    readonly [language: string]: string;
};
export declare function localized(v: Json, at: At): Localized;
/** The game's message box: the characters a line holds, and the lines a box shows. The game does not wrap a
 *  message's text: a line past the box's width runs off it (seen in the game, 2026-12-03). */
export declare const BOX_WIDTH = 46;
export declare const BOX_LINES = 3;
/** A text broken into the message box's lines at word boundaries, its author's own breaks kept (a word wider than a
 *  line stays whole: `boxed` refuses one). */
export declare function wrapLines(s: string): string[];
/** A text broken into the message box's lines (`wrapLines`), checked to fit: no word wider than a line, no more
 *  lines than a box shows. */
export declare function boxed(v: Localized, at: At): Localized;
/** A file of the asset's own, written from the data file's folder (`icons/tier-1.png` in
 *  `data/items/ember-blade/item.json`), read as its path in the campaign (`data/items/ember-blade/icons/tier-1.png`):
 *  every file of an asset is in its folder. */
export declare function path(v: Json, at: At, ext: readonly string[]): string;
/** A folder of the campaign's data (`items`), as this mod reads it: `data/items` from the root, `items` from a submod. */
export declare const dataDir: (dir: string) => string;
/** This mod is a submod anchored at the campaign's data folder: called first, before any read. */
export declare function anchoredAtData(): void;
/** A structure's files under `dir`: each asset a folder of its own, `<dir>/<id>/<kind>.json` (`data/npcs/smith/npc.json`),
 *  sorted; a folder's other JSON (an enemy's `rig.json`) is not one. `list` is files.list. */
export declare function assetFiles(list: (dir: string) => readonly string[], dir: string, kind: string): string[];
/** An id of the campaign's: lower case words with `-` (`ember-blade`), unique among its structure's files. */
export declare const ID: RegExp;
/** A name of the game's (an actor, an item): letters, digits and `_` (`Weapon_Sword_Kokiri`). */
export declare const GAME_NAME: RegExp;
/** A flag a structure names: the campaign's own (`:SmithDone`, `:wins.ember-pool-dive`: kept with the playthrough,
 *  by the flags submod: ../flags/client.ts) or the game's by its name (`Event.Something`). */
export declare const FLAG: RegExp;
/** A structure's versions: the current one's reader, and each older version's migration to the next. */
export type Versions<T> = {
    readonly structure: string;
    readonly current: number;
    /** `migrate[n]` turns a file of version n into version n + 1, as JSON (before the current reader reads it). */
    readonly migrate: {
        readonly [version: number]: (v: {
            readonly [key: string]: Json;
        }) => {
            readonly [key: string]: Json;
        };
    };
    readonly read: (v: {
        readonly [key: string]: Json;
    }, at: At) => T;
};
/** The campaign's own settings for the systems, `campaign/campaign.json` in its data folder ("campaign/1"; optional:
 *  a campaign with none has no setting of its own): `prefix`, the campaign's own word before its files' formats
 *  (format.ts). Read by each mod once, before its first data file. */
export type CampaignSettings = {
    readonly prefix: string | null;
};
/** The settings' file, as this mod reads it (`dataDir`). */
export declare const settingsFile: () => string;
/** The settings' file read (its text), and the campaign's prefix set from it; `null`: the campaign has no such file.
 *  The file's own format is written as any other's: bare, with the toolbox's word, or with the prefix it gives. */
export declare function readSettings(textOf: string | null): CampaignSettings;
/** The settings read where they can be, when they are not yet: at the content stage (a read at the call), and with
 *  no campaign (none to read: no prefix of its own). A mod's entry cannot read at the call: its `loadData` reads them
 *  with its data (load.ts), and until then any prefix is taken. `readFile` asks this itself; a reader that checks its
 *  format by hand (format.ts `formatRefused`) calls it first. */
export declare function settingsRead(): void;
/** A data file of a structure: its `format` read, brought to the current version, then read. Its top may also name its
 *  JSON Schema (`$schema`), which no structure reads. */
export declare function readFile<T>(versions: Versions<T>, file: string, value: Json): T;
