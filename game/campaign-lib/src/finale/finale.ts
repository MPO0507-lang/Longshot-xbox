// (shared code of the finale submod, system/campaign-finale: the campaign's tests and a later title screen
// read the finale with it, docs/modding/mods-together.md#shared-source)
// The finale structure, "flame.finale/1" (game/mods/campaign-finale/docs/finale.md): the campaign's ending. The Flame Altar (where it stands,
// the game's objects it is made of, its flags), its lore (the story the title screen can tell), and the credits that
// roll once the altar is kindled: who made the campaign, page by page.

import files from "../data/files.ts";

import { At, GAME_NAME, ID, type Json, type Localized, type Versions, assetFiles, dataDir, list, localized, number, object, optional, readFile, text, parsed } from "../data/read.ts";

type Point = readonly [number, number, number];

/** A campaign flag's id (no ":"). */
const FLAG_ID = /^[A-Za-z][A-Za-z0-9_]{0,63}$/;

export type CreditsPage = {
  /** The page's heading ("Made by"). */
  readonly title: Localized;
  /** Its lines, one under the other (names, or a word of thanks). */
  readonly lines: readonly Localized[];
};

export type Finale = {
  readonly id: string;
  /** The campaign map the altar stands in. */
  readonly map: string;
  readonly altar: {
    /** Its brazier, the map's own metres (as an NPC's go). */
    readonly at: Point;
    /** Set once its flame burns (the scene's shot sets it), and once the kindling is over (the scene's seen flag). */
    readonly lit: string;
    readonly kindled: string;
    /** What it is made of, the game's own by name: its brazier cold and lit, the grass round it, its stone's texture. */
    readonly look: { readonly cold: string; readonly lit: string; readonly grass: string; readonly stone: string };
  };
  /** Its story, as a title screen tells it. */
  readonly lore: { readonly title: Localized; readonly text: Localized };
  readonly credits: {
    /** Seconds after the kindling it starts, and each page's seconds. */
    readonly after: number;
    readonly page: number;
    /** Set once they have rolled to their end: they roll once. */
    readonly seen: string;
    readonly pages: readonly CreditsPage[];
  };
};

function readPoint(v: Json, at: At): Point {
  const l = list(v, at, { min: 3, max: 3 }).map((x, i) => number(x, at.index(i), { min: -10000, max: 10000 }));
  return [l[0], l[1], l[2]];
}

const flag = (v: Json | undefined, at: At): string => text(v, at, { pattern: FLAG_ID });

function readPage(v: Json, at: At): CreditsPage {
  const o = object(v, at, ["title", "lines"]);
  return {
    title: localized(o.title, at.field("title")),
    lines: list(o.lines, at.field("lines"), { min: 1, max: 12 }).map((l, i) => localized(l, at.field("lines").index(i))),
  };
}

function readFinaleObject(o: { readonly [key: string]: Json }, at: At): Finale {
  object(o, at, ["format", "id", "map", "altar", "lore", "credits"]);
  const a = object(o.altar, at.field("altar"), ["at", "lit", "kindled", "look"]);
  const aAt = at.field("altar");
  const look = object(a.look, aAt.field("look"), ["cold", "lit", "grass", "stone"]);
  const name = (k: string) => text(look[k], aAt.field("look").field(k), { pattern: GAME_NAME });
  const altar = {
    at: readPoint(a.at, aAt.field("at")),
    lit: flag(a.lit, aAt.field("lit")),
    kindled: flag(a.kindled, aAt.field("kindled")),
    look: { cold: name("cold"), lit: name("lit"), grass: name("grass"), stone: name("stone") },
  };
  if (altar.lit === altar.kindled) aAt.field("kindled").fail("is its lit flag: the credits would roll as it catches");
  const l = object(o.lore, at.field("lore"), ["title", "text"]);
  const c = object(o.credits, at.field("credits"), ["after", "page", "seen", "pages"]);
  const cAt = at.field("credits");
  const credits = {
    after: optional(c, "after", cAt, (x, a2) => number(x, a2, { min: 0, max: 30 })) ?? 1,
    page: optional(c, "page", cAt, (x, a2) => number(x, a2, { min: 1, max: 20 })) ?? 5,
    seen: flag(c.seen, cAt.field("seen")),
    pages: list(c.pages, cAt.field("pages"), { min: 1, max: 20 }).map((p, i) => readPage(p, cAt.field("pages").index(i))),
  };
  if (credits.seen === altar.lit || credits.seen === altar.kindled) cAt.field("seen").fail("is one of the altar's flags");
  return {
    id: text(o.id, at.field("id"), { pattern: ID, max: 32 }),
    map: text(o.map, at.field("map"), { pattern: ID, max: 32 }),
    altar,
    lore: { title: localized(l.title, at.field("lore").field("title")), text: localized(l.text, at.field("lore").field("text")) },
    credits,
  };
}

export const FINALE: Versions<Finale> = { structure: "finale", current: 1, migrate: {}, read: readFinaleObject };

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
