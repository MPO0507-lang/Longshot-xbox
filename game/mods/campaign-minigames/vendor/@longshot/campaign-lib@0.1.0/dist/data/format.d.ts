/** The toolbox's own prefix: read in every campaign, configured or not. */
export declare const DEFAULT_PREFIX = "flame";
/** A prefix: a lower-case word (`myth`, `old-tales`). */
export declare const PREFIX: RegExp;
/** A format read: its prefix (null: none), its structure and its version. */
export type Format = {
    readonly prefix: string | null;
    readonly structure: string;
    readonly version: number;
};
/** A `format` value's parts; null when it is not one (`<structure>/<version>`, a prefix and a dot before it or not). */
export declare function parseFormat(v: unknown): Format | null;
/** The campaign's own prefix set (null: it has none): by the settings' read (settings.ts), or by a test. */
export declare function formatPrefix(prefix: string | null): void;
/** The campaign's own prefix is known (its settings were read, or it has no campaign). */
export declare const prefixKnown: () => boolean;
/** The campaign's own prefix, when it has one and it is known. */
export declare const ownPrefix: () => string | null;
/** Forgotten again: the next read asks the settings (a test's own game). */
export declare function forgetPrefix(): void;
/** How a format may be written here: bare, with the toolbox's word, with the campaign's own. */
export declare function written(structure: string, version: number): string;
/** Why a format's prefix is not read here; null when it is (none, the toolbox's, the campaign's own). */
export declare function prefixRefused(f: Format): string | null;
/** A hand-written reader's check of its one format: null when `v` is `structure` at `version` with a prefix read
 *  here, else why not. */
export declare function formatRefused(v: unknown, structure: string, version: number): string | null;
