// The seek structure (the minigames submod's shared code: the NPCs read it to place a hider), "flame.seek/1" (game/mods/campaign-minigames/docs/seek.md): a game of hide-and-seek. Its hiders are NPCs of the
// campaign; once the flags it `requires` are set, each new playthrough picks a hiding spot for each of them among the
// seek's hand-placed `spots` (one a hider, none twice, kept with the playthrough), and the hider stands there until Link
// finds it (its `found` flag, set by its dialog's words: found = talked to); then back to its own place in its day.
// All found: the seek `gives` and `sets`. A hider's day names the seek (`{ "hide": "<seek>" }`): the NPCs system
// places it at its spot through one action a spot, each held while its spot's flag is set (hideFlag).

import files from "../data/files.ts";

import { At, FLAG, ID, type Json, type Localized, type Versions, assetFiles, dataDir, list, localized, number, object, optional, readFile, text, parsed } from "../data/read.ts";
import { MODS } from "../data/mods.ts";
import { wants } from "../data/siblings.ts";
import { type Gift, itemName, readGift } from "../items/gift.ts";

type Point = readonly [number, number, number];

/** A place a hider may stand: a campaign map's (its id), in the map's own metres, facing `face` degrees about y. */
export type Spot = { readonly map: string; readonly at: Point; readonly face: number };
export type Hider = { readonly npc: string; readonly found: string };

export type Seek = {
  readonly id: string;
  readonly name: Localized;
  readonly requires: readonly string[];
  /** Items Link has, each at least that many (a campaign tier or a later one of its item, the game's by name), before
   *  it begins: as a talk's `has`. */
  readonly has: { readonly [item: string]: number };
  readonly hiders: readonly Hider[];
  /** How its hiders get to their spots and back (with their look's `moves`: npc.md). */
  readonly gait: "walk" | "run";
  readonly spots: readonly Spot[];
  readonly gives: readonly Gift[];
  readonly sets: readonly string[];
};

/** A campaign flag (`:id`), as a dialog sets one. */
const OWN = /^:[A-Za-z][A-Za-z0-9._-]{0,63}$/;
const MAP = /^[a-z][a-z0-9-]{0,63}$/;

function readSpot(v: Json, at: At): Spot {
  const o = object(v, at, ["map", "at", "face"]);
  const p = list(o.at, at.field("at"), { min: 3, max: 3 }).map((n, i) => number(n, at.field("at").index(i), { min: -10000, max: 10000 }));
  return {
    map: text(o.map, at.field("map"), { pattern: MAP }),
    at: [p[0], p[1], p[2]],
    face: optional(o, "face", at, (x, a) => number(x, a, { min: -360, max: 360 })) ?? 0,
  };
}

function readSeek(o: { readonly [key: string]: Json }, at: At): Seek {
  object(o, at, ["format", "id", "name", "requires", "has", "hiders", "gait", "spots", "gives", "sets"]);
  const gait = optional(o, "gait", at, (x, a) => text(x, a)) ?? "walk";
  if (gait !== "walk" && gait !== "run") at.field("gait").fail('wants "walk" or "run"');
  const hiders = list(o.hiders, at.field("hiders"), { min: 1, max: 8 }).map((h, i) => {
    const ha = at.field("hiders").index(i);
    const ho = object(h, ha, ["npc", "found"]);
    return { npc: text(ho.npc, ha.field("npc"), { pattern: ID, max: 20 }), found: text(ho.found, ha.field("found"), { pattern: OWN }) };
  });
  hiders.forEach((h, i) => {
    if (hiders.findIndex((x) => x.npc === h.npc) < i) at.field("hiders").index(i).field("npc").fail(`"${h.npc}" hides once`);
    // (one flag for two hiders: Link finding one would find the other, which goes home unseen)
    if (hiders.findIndex((x) => x.found === h.found) < i) at.field("hiders").index(i).field("found").fail(`"${h.found}" is another hider's too: each is found by a flag of its own`);
  });
  const spots = list(o.spots, at.field("spots"), { min: 1, max: 64 }).map((s, i) => readSpot(s, at.field("spots").index(i)));
  if (spots.length < hiders.length) at.field("spots").fail(`${spots.length} spots for ${hiders.length} hiders: one a hider at least`);
  return {
    id: text(o.id, at.field("id"), { pattern: ID, max: 24 }),
    name: localized(o.name ?? at.field("name").fail("wants its name"), at.field("name")),
    requires: (optional(o, "requires", at, (x, r) => list(x, r, { max: 16 })) ?? []).map((f, i) => text(f, at.field("requires").index(i), { pattern: FLAG })),
    has:
      optional(o, "has", at, (x, a) => {
        const m = object(x, a, Object.keys((x ?? {}) as object));
        const out: { [item: string]: number } = {};
        for (const [k, n] of Object.entries(m)) out[itemName(k, a)] = number(n, a.field(k), { min: 1, max: 999, whole: true });
        if (!Object.keys(out).length) a.fail("names no item");
        return out;
      }) ?? {},
    hiders,
    gait: gait as "walk" | "run",
    spots,
    gives: (optional(o, "gives", at, (x, r) => list(x, r, { max: 8 })) ?? []).map((g, i) => readGift(g, at.field("gives").index(i))),
    sets: (optional(o, "sets", at, (x, r) => list(x, r, { max: 16 })) ?? []).map((f, i) => text(f, at.field("sets").index(i), { pattern: OWN })),
  };
}

export const SEEK: Versions<Seek> = { structure: "seek", current: 1, migrate: {}, read: readSeek };

export function readSeekFile(file: string, value: Json): Seek {
  return readFile(SEEK, file, value);
}

/** The folder of the campaign's seeks, in its data folder (`dataDir(SEEKS)` reads it). */
export const SEEKS = "seeks";

/** The campaign's seeks, read: ids each once. (Their hiders checked against the NPCs where those are read.) */
export function readSeeks(read: (file: string) => string = files.textSync): Seek[] {
  const out: Seek[] = [];
  const ids = new Map<string, string>();
  const flags = new Map<string, string>();
  for (const file of assetFiles(files.list, dataDir(SEEKS), "seek")) {
    const s = readSeekFile(file, parsed(file, read(file)));
    if (ids.has(s.id)) new At(file).field("id").fail(`the id "${s.id}" is ${ids.get(s.id)}'s too`);
    ids.set(s.id, file);
    asks(s, file);
    checkFlagNames(s, file, flags);
    out.push(s);
  }
  return out;
}

/** What a seek asks of a sibling mod: a gift or a `has` that is a tier of the campaign's is the items mod's. Refused
 *  by name when that mod is not in the game (../data/siblings.ts), whoever reads the seeks; a gift of the game's own
 *  or rupees needs no mod. (Its hiders and their spots are the NPCs mod's to place: it says what it asks for.) */
function asks(s: Seek, file: string): void {
  const at = new At(file);
  s.gives.forEach((g, i) => {
    if (g.item && /^[a-z]/.test(g.item)) wants(at.field("gives").index(i).field("item"), MODS.items, `the tier "${g.item}" (a gift of the game's own, Item_Heart, or rupees, needs no items mod)`);
  });
  for (const item of Object.keys(s.has)) if (/^[a-z]/.test(item)) wants(at.field("has").field(item), MODS.items, `the tier "${item}"`);
}

/** A seek's flags are named of its id and each hider's, their `-` written `_`, joined by `_`: two seeks whose ids and
 *  hiders spell the same name (`kids` + `old-rook`, `kids-old` + `rook`) would share a hider's spot and hide flags, one
 *  seek's pick placing the other's hider. Refused, naming both. `seen` holds the names so far, each with its file. */
export function checkFlagNames(s: Seek, file: string, seen: Map<string, string>): void {
  s.hiders.forEach((h, i) => {
    const name = spotFlag(s.id, h.npc);
    const other = seen.get(name);
    if (other) new At(file).field("hiders").index(i).field("npc").fail(`"${s.id}" and "${h.npc}" make the flag ${name}, which is ${other}'s too: rename the seek or the NPC`);
    seen.set(name, `${file} (${h.npc})`);
  });
}

const word = (s: string): string => s.replace(/-/g, "_");

/** The campaign flag (its id, no `:`) set while `npc` hides at the seek's spot `k`: its day's action there holds. */
export const hideFlag = (seek: string, npc: string, k: number): string => `Hides_${word(seek)}_${word(npc)}_${k}`;
/** The campaign flag keeping the spot picked for `npc` this playthrough: its index + 1 (0: not picked yet). */
export const spotFlag = (seek: string, npc: string): string => `:Spot_${word(seek)}_${word(npc)}`;
/** The campaign flag set once every hider is found and the seek has given. */
export const doneFlag = (seek: string): string => `:Seek_${word(seek)}_done`;
