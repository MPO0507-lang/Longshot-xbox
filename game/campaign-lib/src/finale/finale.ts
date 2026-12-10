// (shared code of the finale submod, system/campaign-finale: the campaign's tests and a later title screen
// read the finale with it, docs/modding/mods-together.md#shared-source)
// The finale structure, "flame.finale/3" (game/mods/campaign-finale/docs/finale.md): the campaign's ending. The flag the credits
// wait for (`when`: any flag the campaign's story sets at its end, `:id`, or one of the game's own by its name: the
// game's story reaching a point), and the credits that roll once it is set: who made the campaign, page by page, in the
// file's own colours (`style`).
// Version 1 also held one campaign's altar (its map, place, flags, look and lore), which no code read: a version 1
// file reads still, its `altar.kindled` made `when` and the rest left out (`fromV1`). Version 2 named its flags by
// their ids, the campaign's alone: a version 2 file reads with a ":" before each (`fromV2`).

import files from "../data/files.ts";

import { At, FLAG, ID, type Json, type Localized, type Versions, assetFiles, dataDir, list, localized, number, object, optional, readFile, text, parsed } from "../data/read.ts";

/** A campaign flag's id (no ":"), as version 2 wrote them. */
const FLAG_ID = /^[A-Za-z][A-Za-z0-9_]{0,63}$/;
/** One of the campaign's own flags (`:id`): what the finale writes. */
const OWN = /^:[A-Za-z][A-Za-z0-9_]{0,63}$/;

/** A colour: `#rrggbb`, or `#rrggbbaa` with its opacity. */
const COLOUR = /^#[0-9a-fA-F]{6}([0-9a-fA-F]{2})?$/;

export type CreditsPage = {
  /** The page's heading ("Made by"). */
  readonly title: Localized;
  /** Its lines, one under the other (names, or a word of thanks). */
  readonly lines: readonly Localized[];
};

/** The credits' colours: a page's heading, its lines, the box behind them. */
/** A colour as the file writes it. */
export type Colour = `#${string}`;

export type CreditsStyle = { readonly title: Colour; readonly line: Colour; readonly box: Colour };

/** The colours of credits that name none. */
export const STYLE: CreditsStyle = { title: "#ffb347", line: "#ffffff", box: "#000000c8" };

export type Finale = {
  readonly id: string;
  /** The flag the credits wait for, by its full name: the campaign's (`:AltarKindled`), set by its story at its end, or
   *  one of the game's own (`Event.Something`), only read: nothing of the game's is written. */
  readonly when: string;
  readonly credits: {
    /** Seconds after `when` is set it starts, and each page's seconds. */
    readonly after: number;
    readonly page: number;
    /** Set once they have rolled to their end: they roll once. A campaign flag (`:id`). */
    readonly seen: string;
    readonly pages: readonly CreditsPage[];
    readonly style: CreditsStyle;
  };
};

const flag = (v: Json | undefined, at: At): string => text(v, at, { pattern: FLAG });

function readPage(v: Json, at: At): CreditsPage {
  const o = object(v, at, ["title", "lines"]);
  return {
    title: localized(o.title, at.field("title")),
    lines: list(o.lines, at.field("lines"), { min: 1, max: 12 }).map((l, i) => localized(l, at.field("lines").index(i))),
  };
}

function readStyle(v: Json, at: At): CreditsStyle {
  const o = object(v, at, ["title", "line", "box"]);
  const colour = (k: keyof CreditsStyle) => optional(o, k, at, (x, a) => text(x, a, { pattern: COLOUR }) as Colour) ?? STYLE[k];
  return { title: colour("title"), line: colour("line"), box: colour("box") };
}

function readFinaleObject(o: { readonly [key: string]: Json }, at: At): Finale {
  object(o, at, ["format", "id", "when", "credits"]);
  const when = flag(o.when, at.field("when"));
  const c = object(o.credits, at.field("credits"), ["after", "page", "seen", "pages", "style"]);
  const cAt = at.field("credits");
  const credits = {
    after: optional(c, "after", cAt, (x, a2) => number(x, a2, { min: 0, max: 30 })) ?? 1,
    page: optional(c, "page", cAt, (x, a2) => number(x, a2, { min: 1, max: 20 })) ?? 5,
    seen: text(c.seen, cAt.field("seen"), { pattern: OWN }),
    pages: list(c.pages, cAt.field("pages"), { min: 1, max: 20 }).map((p, i) => readPage(p, cAt.field("pages").index(i))),
    style: optional(c, "style", cAt, readStyle) ?? STYLE,
  };
  if (credits.seen === when) cAt.field("seen").fail("is the flag the credits wait for (`when`): they would never roll");
  return { id: text(o.id, at.field("id"), { pattern: ID, max: 32 }), when, credits };
}

/** A version 1 file as version 2: the flag its credits waited for (`altar.kindled`) is `when`; the altar's map, place,
 *  lit flag and look, and its lore, are left out (one campaign's, read by no code: they belong with that campaign's map
 *  and characters). */
function fromV1(o: { readonly [key: string]: Json }): { readonly [key: string]: Json } {
  const { map: _map, altar, lore: _lore, ...rest } = o;
  const kindled = altar !== null && typeof altar === "object" && !Array.isArray(altar) ? (altar as { readonly [key: string]: Json }).kindled : undefined;
  return kindled === undefined ? rest : { ...rest, when: kindled };
}

/** A version 2 file as version 3: its flags were ids, the campaign's alone: each named with its ":" now (what was no
 *  id stays none, for the reader to say: `:Ended` was refused, `::Ended` is). */
function fromV2(o: { readonly [key: string]: Json }): { readonly [key: string]: Json } {
  const own = (v: Json | undefined): Json | undefined => (typeof v === "string" ? (FLAG_ID.test(v) ? `:${v}` : `::${v}`) : v);
  const c = o.credits !== null && typeof o.credits === "object" && !Array.isArray(o.credits) ? (o.credits as { readonly [key: string]: Json }) : undefined;
  const when = own(o.when);
  const seen = c ? own(c.seen) : undefined;
  return { ...o, ...(when !== undefined ? { when } : {}), ...(c && seen !== undefined ? { credits: { ...c, seen } } : {}) };
}

export const FINALE: Versions<Finale> = { structure: "finale", current: 3, migrate: { 1: fromV1, 2: fromV2 }, read: readFinaleObject };

export function readFinaleFile(file: string, value: Json): Finale {
  return readFile(FINALE, file, value);
}

/** The folder of the campaign's finale, in its data folder (`dataDir(FINALES)`: `data/finale` from the root). */
export const FINALES = "finale";

/** The campaign's finale (one at most: its ending), read and checked; null with none. */
export function readFinale(read: (file: string) => string = files.textSync): Finale | null {
  const found = assetFiles(files.list, dataDir(FINALES), "finale");
  if (found.length > 1) new At(found[1]).fail("a campaign has one finale: its ending");
  return found.length ? readFinaleFile(found[0], parsed(found[0], read(found[0]))) : null;
}

/** A text in `lang`, else English. */
export const said = (l: Localized, lang: string): string =>
  typeof l === "string" ? l : (l[lang] ?? l[lang.split("-")[0]] ?? l.en ?? Object.values(l)[0] ?? "");

/** The page shown `t` seconds into the credits, or null once they are over. */
export function pageAt(f: Finale, t: number): number | null {
  const i = Math.floor(Math.max(0, t) / f.credits.page);
  return i < f.credits.pages.length ? i : null;
}
