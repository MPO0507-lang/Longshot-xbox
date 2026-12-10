// What the window, the corner panel and the marks share: the catalogue, read once as the mod starts (the file off the
// game's frame, then its lines at most READ_MS a frame: the whole of it takes more than a callback's 5 ms of CPU), and a
// read of the game's values (flags.getMany, flags.placements), spread over a few frames, made when the window or a
// companion asks.

import { ArgumentError } from "longshot";
import { flags, frame, mapLoaded, state } from "longshot/game";
import { state as playerState } from "longshot/player";
import files from "longshot/files";
import { read } from "longshot/content";
import { lang } from "longshot/i18n";
import { after, now } from "longshot/time";
import { emit } from "longshot/mods";
import log from "longshot/log";
import { areaOf, catalogueSteps, nearestArea, placementIds, stateOf, tally } from "./view";
import type { Catalogue, State, Totals, Values } from "./view";

/** The catalogue is read at most this many ms of a frame */
const READ_MS = 1;

let catalogue: Catalogue | null = null;
let broken = "";

/** The catalogue once read (null before, or when it cannot be: `brokenWhy` says why) */
export const loaded: Promise<Catalogue | null> = files.text("data/catalogue.tsv").then((tsv) => new Promise<Catalogue | null>((done) => {
  const steps = catalogueSteps(tsv, 4);
  const sub = frame.on(() => {
    const start = Date.now();
    try {
      for (;;) {
        const r = steps.next();
        if (r.done) {
          catalogue = r.value;
          break;
        }
        // (the wall clock, which moves within a callback; set back meanwhile, it yields too)
        if (Math.abs(Date.now() - start) >= READ_MS)
          return;
      }
    } catch (e) {
      broken = (e as Error).message;
    }
    sub.off();
    done(catalogue);
  });
})).catch((e: unknown) => {
  broken = (e as Error).message;
  return null;
});

export function catalogueNow(): Catalogue | null {
  return catalogue;
}

export function brokenWhy(): string {
  return broken;
}

/** The game's values as read last and the raw reads they were made from; `version` moves on whenever one of them
 *  changed */
let values: Values | null = null;
let lastFlags: readonly (number | null)[] = [];
let lastIds: readonly (boolean | null)[] = [];
let version = 0;
/** When the read under way started (null: none; longshot/time's clock, monotonic), and its number: a map's load, the
 *  title screen or a read taken for lost (a callback of it that ran out of its time ends it, unseen) give it up, its
 *  next step sees another number */
let readingAt: number | null = null;
let readNo = 0;
/** A read under way longer than this is taken for lost (some 7 frames: 470 ms at 15 fps); below the companions'
 *  second, so their next tick starts another */
const READ_LOST_MS = 500;
/** Values older than this are read again whole, at once: a window opened after the companions were off for minutes
 *  shows the game of now, not that of then (and below some 7 fps, where a spread read never ends, one in 3 s) */
const STALE_MS = 3000;
let valuesAt = 0;
/** The flags one frame of a read asks for (flags.getMany), the placements coming in a frame of their own */
const READ_PART = 64;

const same = <T>(a: readonly T[], b: readonly T[]): boolean => a.length === b.length && a.every((x, i) => x === b[i]);

function keep(c: Catalogue, fv: readonly (number | null)[], iv: readonly (boolean | null)[]): boolean {
  if (values && same(fv, lastFlags) && same(iv, lastIds)) {
    valuesAt = now();
    return false;
  }
  values = { flags: new Map(c.flags.map((f, i) => [f, fv[i]])), ids: new Map(c.ids.map((id, i) => [id, iv[i]])) };
  lastFlags = fv;
  lastIds = iv;
  version++;
  valuesAt = now();
  // (the frame after: the read's own frame keeps its cost; the readers worked the states out by then)
  after(0, () => tell(c));
  return true;
}

/** The game read again, READ_PART flags a frame and then the placements (some 7 frames for 365 flags and 228
 *  placements): read whole in one frame, the two calls took most of a millisecond of the game's main thread at once,
 *  each second, enough to lower a fast PC's 1 % low. A change found is told to `onChange`'s readers. */
function readSpread(c: Catalogue): void {
  readingAt = now();
  const no = ++readNo;
  const fv: (number | null)[] = [];
  const step = (): void => {
    if (no !== readNo)
      return;
    if (state().mode === "title") {
      readingAt = null;
      return;
    }
    if (fv.length < c.flags.length) {
      fv.push(...flags.getMany(c.flags.slice(fv.length, fv.length + READ_PART)));
      after(0, step);
      return;
    }
    readingAt = null;
    if (keep(c, fv, flags.placements(c.ids)))
      for (const fn of onChangeFns)
        fn();
  };
  step();
}

/** What the game says now, or null with no save loaded. Nothing of the game is watched between two reads: a flag of
 *  the game's followed every frame (flagsChanged) and the placements' done keys (items.checked, a copy of the game's
 *  whole list of them compared every frame) cost each frame of the game's main thread, for a window and a panel that
 *  read a few times a second. So the first call reads the game whole, at once; each later one starts a read spread
 *  over the next frames (none while one is under way) and gives the values read last: a change shows once that read
 *  ends (`onChange`). After a map's load or the title screen, or values STALE_MS old, the first call reads whole again
 *  (another save's, maybe). `start` false gives the values read last and starts no read: `onChange`'s readers, so the
 *  game's changes (rupees counted up a frame at a time) do not set how often it is read */
export function readValues(c: Catalogue, start = true): Values | null {
  if (state().mode === "title") {
    values = null;
    told = "";   // (the next save's counts told, the same as the last one's or not: a reader may have cleared its own)
    return null;
  }
  if (!values || (start && now() - valuesAt > STALE_MS)) {
    readNo++;
    readingAt = null;
    keep(c, flags.getMany(c.flags), flags.placements(c.ids));
  } else if (start && (readingAt === null || now() - readingAt > READ_LOST_MS))
    readSpread(c);
  return values;
}

const onChangeFns = new Set<() => void>();

/** `fn` runs when a read of the game found a value changed: the window and the companions show it then */
export function onChange(fn: () => void): { off(): void } {
  onChangeFns.add(fn);
  return { off: () => void onChangeFns.delete(fn) };
}

/** The lines' states and the version of the game's values they were worked out from, shared by the window and the
 *  companions */
let kept: { version: number; states: State[] } | null = null;

/** Every line's state now, or null with no save loaded: the same array as long as none of the game's values changed
 *  (the states are worked out again only then: about 0.6 ms) */
export function statesNow(c: Catalogue, start = true): State[] | null {
  const v = readValues(c, start);
  if (!v)
    return null;
  if (kept?.version !== version)
    kept = { version, states: c.lines.map((l) => stateOf(l, v)) };
  return kept.states;
}

// ---- what other mods read (mod.toml's exports and the event "changed": README) ----

/** The counts other mods read, or null with no save loaded: `start` as statesNow's */
export function totalsNow(c: Catalogue, start = true): Totals | null {
  const st = statesNow(c, start);
  return st ? tally(c, st) : null;
}

/** The counts told last, as JSON */
let told = "";

/** Tells other mods that a read moved one of the counts (the event "changed", with no data: the counts are the save's,
 *  which `totals` gives a caller holding state.read, as any mod hears an event): only when Progress reads anyway (its
 *  window, its panel or labels, a call of `totals`), never a read of its own. A listener's call starts a read that finds
 *  the counts as told, so tells nothing again */
function tell(c: Catalogue): void {
  // (none since a load or the title screen: the next read tells; statesNow would read whole for them)
  if (!values)
    return;
  const t = totalsNow(c, false);
  const json = t ? JSON.stringify(t) : "";
  if (t && json !== told) {
    told = json;
    emit("changed", null);
  }
}

// ---- the map's placements, and the area Link is in ----

/** The map whose placements were read last (or are being read), and their positions by id (only the catalogue's lines') */
let positionsMap = "";
let positions = new Map<string, [number, number, number]>();
/** A read of a map's placements that failed (the content queue full of other mods' reads, say): asked again for that
 *  map after `retryMs`, doubling up to RETRY_MAX_MS, said once in the log when it gets there */
let failedMap = "";
let retryAt = 0;
let retryMs = 0;
const RETRY_FIRST_MS = 1000, RETRY_MAX_MS = 30000;

/** The positions of the catalogue's placements in the map Link is in, by id: empty until the map's are read */
export function positionsNow(c: Catalogue): ReadonlyMap<string, [number, number, number]> {
  const map = state().map;
  if (map && map !== positionsMap && (map !== failedMap || now() >= retryAt)) {
    positionsMap = map;
    positions = new Map();
    const got = positions, wanted = new Set(c.lines.flatMap((l) => placementIds(l)));
    // (a call refused at once, LimitError with the content queue full, fails as a refused read does: tried again later)
    let asked: ReturnType<typeof read.placements>;
    try {
      asked = read.placements(map);
    } catch (e) {
      asked = Promise.reject(e);
    }
    asked.then((list) => {
      if (failedMap === map)
        failedMap = "";
      for (const p of list ?? [])
        if (wanted.has(p.id))
          got.set(p.id, p.position);
    }, (e: unknown) => {
      // (another map's read since, or a load: that one's)
      if (positions !== got)
        return;
      positionsMap = "";
      retryMs = failedMap === map ? Math.min(retryMs * 2, RETRY_MAX_MS) : RETRY_FIRST_MS;
      failedMap = map;
      retryAt = now() + retryMs;
      if (retryMs === RETRY_MAX_MS && !saidFailed.has(map)) {
        saidFailed.add(map);
        log.warn(`progress: the placements of ${map} cannot be read (${(e as Error)?.message ?? e}): no labels there,`
          + ` tried again every ${RETRY_MAX_MS / 1000} s`);
      }
    });
  }
  return positions;
}
/** The maps whose placements' failure the log has said */
const saidFailed = new Set<string>();

/** The area Link is in now (inside Hyrule Field, the area of the line nearest him) */
export function hereNow(c: Catalogue): string {
  const g = state(), me = playerState()?.position;
  const near = me ? nearestArea(c, positionsNow(c), [me.x, me.y, me.z]) : null;
  return areaOf(g.map ?? null, g.savedPlace ?? null, near);
}

void loaded.then((c) => {
  if (!c)
    return;
  mapLoaded.on(() => {
    positionsMap = "";
    positions = new Map();   // (a read of the map before that fails after the load is not taken for this one's)
    failedMap = "";
    retryMs = 0;
    values = null;   // (another save's maybe: the next read is a whole one, at once, and the one under way ends)
    told = "";   // (and its counts told again, the same as the last save's or not: a reader may have cleared its own)
    readNo++;
    readingAt = null;
  });
});

// ---- the areas' names, the game's own ----

/** The areas' names as the game names them on its map screen, in the menu's language (content.read): read once a
 *  language, the catalogue's own until each arrives or when the game has none */
let names = new Map<string, string>();
let namesLang = "";
/** How many of the areas' names have arrived, in every language: a view drawn with fewer draws again */
let namesArrived = 0;
export const namesSeen = (): number => namesArrived;

function readName(key: string, language: string): Promise<string | null> {
  // (an area is a map's name to its first "_", which mapName takes; Lake Hylia and Lon Lon Ranch are no maps of their
  // own, inside Hyrule Field: their label in the place names' file, as the save's caption names them)
  // (a call refuses at once what it cannot take, a language the game has no archive of among them: no name then)
  const safely = (f: () => Promise<string | null>): Promise<string | null> => {
    try {
      return f();
    } catch (e) {
      return e instanceof ArgumentError ? Promise.resolve(null) : Promise.reject(e);
    }
  };
  const label = (): Promise<string | null> => safely(() => read.text("LocationMsg/Location.msbt", key, { language }));
  return safely(() => read.mapName(key, { language })).then((n) => n ?? label(), () => label());
}

/** The game's name of area `key` in the menu's language, or undefined while it is read or when the game has none */
export function gameName(c: Catalogue, key: string): string | undefined {
  const language = lang();
  if (language !== namesLang) {
    namesLang = language;
    names = new Map();
    const got = names;
    for (const k of c.places.keys())
      readName(k, language).then((n) => {
        if (n) {
          got.set(k, n);
          namesArrived++;
        }
      }, () => {});
  }
  return names.get(key);
}
