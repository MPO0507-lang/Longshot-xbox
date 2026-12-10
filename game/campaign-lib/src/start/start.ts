// (shared code of the start submod, system/campaign-start: the campaign's content module reads the start's
// arrival to make a new game load its map, docs/modding/mods-together.md#shared-source)
// The start structure, "flame.start/1" (game/mods/campaign-start/docs/start.md): how a new game of the campaign starts: the game's one-shot
// events (cutscenes) it skips, as Longshot's Skip opening does (the game's opening, its intro video), and the map and
// arrival point of the campaign's own a new game takes Link to.

import files from "../data/files.ts";

import { MODS } from "../data/mods.ts";
import { type At, type Json, type Versions, dataDir, list, number, object, optional, readFile, text, parsed } from "../data/read.ts";
import { wants } from "../data/siblings.ts";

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
  /** Where a new game of the campaign begins: one of its maps (by id) and an arrival point of it (by name). */
  readonly arrive?: { readonly map: string; readonly start: string };
  /** The hour a new playthrough begins at (0 to 24, `9.5` half past nine): the game's clock set once it has begun. */
  readonly hour?: number;
  /** The beginning's waits, where the file changes one (`WAITS` for the rest). */
  readonly waits?: Waits;
};

/** A start's waits: the file's, the defaults where it names none. */
export const waitsOf = (start: Start): Waits => start.waits ?? WAITS;

/** An event's name as the game asks for it (`Opening_Introduction`): 1 to 79 letters, digits and `_`. */
const EVENT = /^[A-Za-z][A-Za-z0-9_]{0,78}$/;

/** A map's arrival point, as an exit names it: `<map id>:<arrival>` (`emberfall:Gate`). */
const ARRIVAL = /^[a-z][a-z0-9]*(-[a-z0-9]+)*:[A-Za-z][A-Za-z0-9_]*$/;

function readStartObject(o: { readonly [key: string]: Json }, at: At): Start {
  object(o, at, ["format", "skip", "arrive", "hour", "waits"]);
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
  const when = { ...(hour === undefined ? {} : { hour }), ...(waits === undefined ? {} : { waits }) };
  if (arrive === undefined) return { skip, ...when };
  const [map, start] = arrive.split(":");
  // (the arrival is in one of the campaign's maps, which the maps mod makes: without it there is no such map)
  wants(at.field("arrive"), MODS.maps, `an arrival in the campaign map "${map}"`);
  return { skip, arrive: { map, start }, ...when };
}

export const START: Versions<Start> = { structure: "start", current: 1, migrate: {}, read: readStartObject };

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
  if (!files.exists(file)) return { skip: [] };
  return readStartFile(file, parsed(file, read(file)));
}
