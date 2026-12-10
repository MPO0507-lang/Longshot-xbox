// A data file's `format`: its structure and version, with or without a prefix before them. Pure (no game module): every
// reader's check of a format goes through here, the versioned ones (read.ts `readFile`) and the hand-written ones (a
// cinematic, a map's look pieces).
//
//   "quest/4"          no prefix: read by every campaign, and by a mod used with no campaign
//   "flame.quest/4"    the toolbox's own word (DEFAULT_PREFIX): read by every campaign too (the exporters write it, the
//                      examples and Flame of Hope's files have it)
//   "myth.quest/4"     a campaign's own word: read in the campaign whose settings give it
//                      (data/campaign/campaign.json: `"prefix": "myth"`, settings.ts), refused in another
//
// The prefix says whose a file is and nothing else: the structure and its version are what the reader reads. See
// game/campaign-lib/docs/data.md, "The format's prefix".

/** The toolbox's own prefix: read in every campaign, configured or not. */
export const DEFAULT_PREFIX = "flame";

/** A prefix: a lower-case word (`myth`, `old-tales`). */
export const PREFIX = /^[a-z][a-z0-9]*(-[a-z0-9]+)*$/;

const FORMAT = /^(?:([a-z][a-z0-9]*(?:-[a-z0-9]+)*)\.)?([a-z]+(?:-[a-z]+)*)\/([1-9][0-9]*)$/;

/** A format read: its prefix (null: none), its structure and its version. */
export type Format = { readonly prefix: string | null; readonly structure: string; readonly version: number };

/** A `format` value's parts; null when it is not one (`<structure>/<version>`, a prefix and a dot before it or not). */
export function parseFormat(v: unknown): Format | null {
  const m = typeof v === "string" ? FORMAT.exec(v) : null;
  return m ? { prefix: m[1] ?? null, structure: m[2], version: Number(m[3]) } : null;
}

/** The campaign's own prefix: a word, null when it has none, undefined while its settings are not read yet (a mod's
 *  entry before its data is loaded: any prefix is taken then, the content stage has checked the same files). */
let own: string | null | undefined;

/** The campaign's own prefix set (null: it has none): by the settings' read (settings.ts), or by a test. */
export function formatPrefix(prefix: string | null): void {
  if (prefix !== null && !PREFIX.test(prefix)) throw new Error(`"${prefix}" is not a format prefix (a lower-case word: "myth")`);
  own = prefix;
}

/** The campaign's own prefix is known (its settings were read, or it has no campaign). */
export const prefixKnown = (): boolean => own !== undefined;

/** The campaign's own prefix, when it has one and it is known. */
export const ownPrefix = (): string | null => own ?? null;

/** Forgotten again: the next read asks the settings (a test's own game). */
export function forgetPrefix(): void {
  own = undefined;
}

/** How a format may be written here: bare, with the toolbox's word, with the campaign's own. */
export function written(structure: string, version: number): string {
  const ways = [`"${structure}/${version}"`, `"${DEFAULT_PREFIX}.${structure}/${version}"`];
  if (own && own !== DEFAULT_PREFIX) ways.push(`"${own}.${structure}/${version}"`);
  return ways.join(" or ");
}

/** Why a format's prefix is not read here; null when it is (none, the toolbox's, the campaign's own). */
export function prefixRefused(f: Format): string | null {
  if (f.prefix === null || f.prefix === DEFAULT_PREFIX || own === undefined || f.prefix === own) return null;
  return `has the prefix "${f.prefix}", which is not this campaign's: write it ${written(f.structure, f.version)}${own === null ? ` (a campaign's own prefix is its data/campaign/campaign.json's "prefix")` : ""}`;
}

/** A hand-written reader's check of its one format: null when `v` is `structure` at `version` with a prefix read
 *  here, else why not. */
export function formatRefused(v: unknown, structure: string, version: number): string | null {
  const f = parseFormat(v);
  if (!f || f.structure !== structure || f.version !== version) return `wants ${written(structure, version)}`;
  return prefixRefused(f);
}
