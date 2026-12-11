// (shared code of the start submod, system/campaign-start: the campaign's content module reads the start's
// arrival to make a new game load its map, docs/modding/mods-together.md#shared-source)
// The start structure, "flame.start/2" (game/mods/campaign-start/docs/start.md): how a new game of the campaign starts: the game's one-shot
// events (cutscenes) it skips, as Longshot's Skip opening does (the game's opening, its intro video), the map and
// arrival point a new game takes Link to (one of the campaign's, or, version 2, one of the game's own), and (version 2)
// Link's age and what he is given as the playthrough begins.

import files from "../data/files.ts";

import { MODS } from "../data/mods.ts";
import { type At, type Json, type Versions, dataDir, list, number, object, optional, readFile, text, parsed } from "../data/read.ts";
import { wants } from "../data/siblings.ts";
import { type Gift, readGift } from "../items/gift.ts";

/** The beginning's waits (`waits`): each optional, with the default the start mod has (`WAITS`). */
export type Waits = {
  /** Seconds of play (no load) before the playthrough begins: the game's own new-game sequence is over by then. */
  readonly begin: number;
  /** Travels to the arrival tried (a new game the game opened elsewhere) before it is given up for the playthrough. */
  readonly tries: number;
  /** Seconds a new playthrough's first load is held for its hour at most (the game lets a hold go after 10). */
  readonly hour: number;
  /** Seconds a travel to the arrival waits for its map before it is given up. */
  readonly arrive: number;
};

/** The waits of a start that names none. */
export const WAITS: Waits = { begin: 2, tries: 5, hour: 4, arrive: 30 };

export type Start = {
  /** The game's one-shot events skipped while the campaign is played, by the game's own names. */
  readonly skip: readonly string[];
  /** Where a new game of the campaign begins: one of its maps (by id) and an arrival point of it (by name); or one of
   *  the game's own maps (by its name, `game`) and one of its start positions (none: its first entrance), reached by
   *  the game's travel once the game's own opening is over. */
  readonly arrive?: { readonly map: string; readonly start: string; readonly game?: true };
  /** Link's age as the playthrough begins (the game's own age switch, player.setAge): left out, the game's. */
  readonly age?: "child" | "adult";
  /** What Link is given as the playthrough begins, once: the game's items by name, the campaign's tiers by id,
   *  rupees. */
  readonly gives: readonly Gift[];
  /** The hour a new playthrough begins at (0 to 24, `9.5` half past nine): the game's clock set once it has begun. */
  readonly hour?: number;
  /** The beginning's waits, where the file changes one (`WAITS` for the rest). */
  readonly waits?: Waits;
};

/** A start's waits: the file's, the defaults where it names none. */
export const waitsOf = (start: Start): Waits => start.waits ?? WAITS;

/** An event's name as the game asks for it (`Opening_Introduction`): 1 to 79 letters, digits and `_`. */
const EVENT = /^[A-Za-z][A-Za-z0-9_]{0,78}$/;

/** A map's arrival point, as an exit names it: `<map id>:<arrival>` (`emberfall:Gate`); or one of the game's maps by its
 *  name and, after `:`, one of its start positions (`KakarikoVillage:KakarikoVillage_Entrance`; none: its first entrance). */
const ARRIVAL = /^([a-z][a-z0-9]*(-[a-z0-9]+)*:[A-Za-z][A-Za-z0-9_]*|[A-Z][A-Za-z0-9]*(_[A-Za-z0-9]+)*(:[A-Za-z][A-Za-z0-9_]{0,63})?)$/;

/** Whether a start begins anything of its own: an arrival, an age, gifts. */
export const beginsAnything = (start: Start): boolean => start.arrive !== undefined || start.age !== undefined || start.gives.length > 0;

function readStartObject(o: { readonly [key: string]: Json }, at: At): Start {
  object(o, at, ["format", "skip", "arrive", "hour", "waits", "age", "gives"]);
  const skip = (o.skip === undefined ? [] : list(o.skip, at.field("skip"), { min: 0, max: 16 })).map((e, i) =>
    text(e, at.field("skip").index(i), { pattern: EVENT }),
  );
  const twice = skip.find((e, i) => skip.indexOf(e) !== i);
  if (twice) at.field("skip").fail(`names ${twice} twice`);
  const arrive = optional(o, "arrive", at, (v, a) => text(v, a, { pattern: ARRIVAL }));
  const hour = optional(o, "hour", at, (v, a) => number(v, a, { min: 0, max: 23.99 }));
  const waits = optional(o, "waits", at, (v, a) => {
    const w = object(v, a, ["begin", "tries", "hour", "arrive"]);
    return {
      begin: optional(w, "begin", a, (x, b) => number(x, b, { min: 0, max: 60 })) ?? WAITS.begin,
      tries: optional(w, "tries", a, (x, b) => number(x, b, { min: 1, max: 20, whole: true })) ?? WAITS.tries,
      hour: optional(w, "hour", a, (x, b) => number(x, b, { min: 0, max: 10 })) ?? WAITS.hour,
      arrive: optional(w, "arrive", a, (x, b) => number(x, b, { min: 1, max: 120 })) ?? WAITS.arrive,
    };
  });
  const age = optional(o, "age", at, (v, a) => {
    if (v !== "child" && v !== "adult") a.fail('wants "child" or "adult"');
    return v as "child" | "adult";
  });
  const gives = (optional(o, "gives", at, (v, a) => list(v, a, { min: 1, max: 16 })) ?? []).map((g, i) => readGift(g, at.field("gives").index(i)));
  // (a tier of the campaign's is the items mod's to make: with none in the game the start asks for it)
  gives.forEach((g, i) => {
    if (g.item && /^[a-z]/.test(g.item)) wants(at.field("gives").index(i).field("item"), MODS.items, `the tier "${g.item}" given as a playthrough begins (an item of the game's own, Item_Bottle, needs no items mod)`);
  });
  const when = { ...(hour === undefined ? {} : { hour }), ...(waits === undefined ? {} : { waits }), ...(age === undefined ? {} : { age }), gives };
  if (arrive === undefined) return { skip, ...when };
  const [map, start] = arrive.split(":");
  // (one of the game's own maps: reached by the game's travel, no map of ours made)
  if (/^[A-Z]/.test(map)) return { skip, arrive: { map, start: start ?? "", game: true }, ...when };
  // (the arrival is in one of the campaign's maps, which the maps mod makes: without it there is no such map)
  wants(at.field("arrive"), MODS.maps, `an arrival in the campaign map "${map}"`);
  return { skip, arrive: { map, start }, ...when };
}

/** Version 2 (2026-12-10): an arrival in one of the game's maps, `age`, `gives`; a version 1 file reads as it is. */
export const START: Versions<Start> = { structure: "start", current: 2, migrate: { 1: (o) => o }, read: readStartObject };

export function readStartFile(file: string, value: Json): Start {
  return readFile(START, file, value);
}

/** The folder of the campaign's start, in its data folder (`dataDir(START_DIR)`: `data/start` from the campaign's root,
 *  `start` from the start submod, anchored at the data folder). */
export const START_DIR = "start";

/** The start's file, where the reading mod finds it. */
export const startFile = (): string => `${dataDir(START_DIR)}/start.json`;

/** The campaign's start, read through `read`: none (nothing skipped, the game's own start) when it has no
 *  `data/start/start.json`. */
export function readStart(read: (file: string) => string = files.textSync): Start {
  const file = startFile();
  if (!files.exists(file)) return { skip: [], gives: [] };
  return readStartFile(file, parsed(file, read(file)));
}
