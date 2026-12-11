// The maps' runtime: each campaign map's look drawn and its music played while Link is in it, its exits and seams
// taken (runtime.ts), the strikable and gone placements' flags kept (struck.ts), the rocks too big for the game heaved
// (heave.ts), the switches, torches and shot targets setting their flags (gimmicks.ts), the eye switches' flags set by
// the shots that hit them (eyes.ts), the game maps' placements an edit keeps by a flag (presence.ts); and the debug
// page's Maps. `goTo` takes Link to a map's arrival for another mod (the start's beginning); `music` plays another
// music in the map's music's place (a minigame's round).

import * as log from "longshot/log";
import { guard } from "longshot/mods";

import { nextFrame } from "../vendor/@longshot/campaign-lib@0.1.0/dist/data/frames.js";
import { loadData } from "../vendor/@longshot/campaign-lib@0.1.0/dist/data/load.js";
import { anchoredAtData, dataDir } from "../vendor/@longshot/campaign-lib@0.1.0/dist/data/read.js";
import { noCampaign } from "../vendor/@longshot/campaign-lib@0.1.0/dist/data/files.js";
import { PICKUPS } from "../vendor/@longshot/campaign-lib@0.1.0/dist/pickups/pickup.js";
import { type Laid, laidOf } from "../vendor/@longshot/campaign-lib@0.1.0/dist/maps/laid.js";
import { readBegin } from "../vendor/@longshot/campaign-lib@0.1.0/dist/maps/begin.js";
import { mountDebug } from "./debug.tsx";
import { startEyes } from "./eyes.ts";
import { GRIP, startHeave } from "./heave.ts";
import { type Maps, startMaps } from "./runtime.ts";
import type { RoomAsk, RoomNow } from "./rooms.ts";
import { type CampaignMap, laidIn, loadMaps } from "../vendor/@longshot/campaign-lib@0.1.0/dist/maps/read.js";
import { startStruck } from "./struck.ts";
import { startClock } from "./clock.ts";
import { startGimmicks } from "./gimmicks.ts";
import { startChests } from "./chests.ts";
import { startPresence } from "./presence.ts";
import { MAPEDITS, readMapEdits } from "../vendor/@longshot/campaign-lib@0.1.0/dist/maps/mapedit.js";
import { type Gimmicks, loadGimmicks } from "../vendor/@longshot/campaign-lib@0.1.0/dist/maps/gimmicks.js";
import { MAPS } from "../vendor/@longshot/campaign-lib@0.1.0/dist/maps/read.js";

anchoredAtData();

// (the exports, goTo and laid, may be called while this module still waits for its data below, before `started` is
// made: they wait on this, which takes on `started` once it is)
let startedMade: (p: Promise<Maps | null>) => void = () => undefined;
const ready = new Promise<Maps | null>((r) => (startedMade = r));

const read = await loadData([dataDir(PICKUPS), dataDir("start"), dataDir("shops"), dataDir(MAPEDITS)]);
// (the pickups lying in the maps: their copies taken are the game's items the pickups submod made; the shelf shops
// standing in them, the shops submod's, where they stand only: their offers' tiers were checked by the content stage.
// Each read when its mod is in the game: the content module said what is off without it)
const { pickups, shops } = laidIn(read);
const begin = readBegin(read);
// (the maps read, laid out and started each in its own frame: together they ran past the 5 ms a callback may, and the
// look of a map whose start faulted is never drawn)
let mapsRun: { maps: readonly CampaignMap[]; run: Maps } | null = null;
let laidNow: Laid | null = null;
// (each part of the runtime started on its own: one that cannot start (a placement its gimmicks file has no rule for)
// says so and leaves the others, and the exports, running)
const part = (what: string, start: () => void): void => {
  try {
    start();
  } catch (e: unknown) {
    log.warn(`maps: ${what} not started: ${String(e)}`);
  }
};
const started = loadMaps(nextFrame, pickups, shops)
  .then(async (maps): Promise<Maps | null> => {
    const run = startMaps(maps, begin?.map);
    mapsRun = { maps, run };
    laidNow = laidOf(maps);
    // (the ways drawn for the NPCs, each with its points: what the NPCs submod walks them along)
    const ways = maps.flatMap((m) =>
      (m.layout.walks ?? []).map(
        (w) =>
          `${m.data.id} ${w.name} (${w.points.length} points${w.closed ? ", round" : ""}: ${w.points.map((p) => `[${p.join(",")}]`).join(" ")})`,
      ),
    );
    if (ways.length) log.info(`maps: walk paths: ${ways.join("; ")}`);
    await nextFrame();
    let gimmicks: Gimmicks = { on: [] };
    try {
      gimmicks = await loadGimmicks(dataDir(MAPS));
    } catch (e: unknown) {
      log.warn(`maps: the gimmicks not read, none plays: ${String(e)}`);
    }
    // (the actors the maps make themselves, by file: no drop of a struck placement)
    const own = new Set([
      GRIP,
      ...(gimmicks.lights ?? []).map((l) => l.fire),
      ...(gimmicks.falls ? [gimmicks.falls.carrier] : []),
    ]);
    part("the struck and gone flags", () => startStruck(maps, own));
    part("the heavy rocks", () => startHeave(maps));
    part("the gimmicks", () => startGimmicks(maps, gimmicks));
    part("the eyes", () => startEyes(maps));
    part("the chests", () => startChests(maps));
    // (the campaign's day: with no campaign played the game's own is left alone, Time speed with it)
    part("the clock", () => void (noCampaign() || startClock()));
    return run;
  })
  .catch((e: unknown) => {
    // (the maps not read, or not laid out: said, and every export answers as with no map)
    log.warn(`maps: not read: ${String(e)}`);
    return null;
  });
startedMade(started);
// (the game maps' placements an edit keeps there only under a flag: apart from the campaign's maps, which a campaign
// with only edits of game maps may not have)
part("the game placements kept by a flag", () => {
  const n = startPresence(readMapEdits(read));
  if (n) log.info(`maps: ${n} placements of the game's maps kept by a flag`);
});

// (each export's types written out, not named: `mod types --lib` writes its signatures into mod.d.ts, where a type of
// this mod's own files would be named and not carried (mods-together.md, "The published types"). They are RoomAsk,
// RoomNow (rooms.ts) and Laid (shared/laid.ts) as they are)
// (the exports that act are guarded (mods-together.md, "Who is calling, and guarded exports"): an export runs with this
// mod's permissions, so each asks its caller for the one it uses; the reads, `rooms` and `laid`, answer any mod)

// (guard takes its function's arguments as values: an optional one is said as a value or null to it)
/** Link taken to a campaign map's arrival (`arrival`, else the map's first): true once he is there (shared/names.ts
 *  says which map he is in). Another mod's call: it needs `state.write` (the game's travel), else PermissionError. */
export const goTo = guard("state.write", async (map: string, arrival: string | null): Promise<boolean> => {
  const run = await ready;
  return run ? run.goTo(map, arrival ?? undefined) : false;
}) as (map: string, arrival?: string | null) => Promise<boolean>;

/** A room of a campaign map (game/mods/campaign-maps/docs/map.md, Rooms) asked from another mod: shown or hidden, posed (its pivot
 *  moved, turned about it), one of its animations played, stopped or scrubbed; what it is now. Throws, in words, for a
 *  map or room or animation there is not. It needs `gfx.world` of its caller (the room is drawn), else PermissionError. */
export const room = guard("gfx.world", async (map: string, name: string, ask: RoomAsk): Promise<RoomNow> => {
  const run = await ready;
  if (!run?.rooms) throw new Error("maps: no map was read");
  return run.rooms.ask(map, name, ask);
}) as (
  map: string,
  name: string,
  ask: {
    readonly shown?: boolean;
    readonly pose?: {
      readonly move?: readonly [number, number, number];
      readonly yaw?: number;
      readonly pitch?: number;
      readonly roll?: number;
    };
    readonly play?: {
      readonly anim: string;
      readonly at?: number;
      readonly rate?: number;
      readonly loop?: boolean;
    } | null;
    readonly scrub?: { readonly anim: string; readonly at: number };
  },
) => Promise<{
  readonly map: string;
  readonly room: string;
  readonly shown: boolean;
  readonly loaded: boolean;
  readonly pose: {
    readonly move: readonly [number, number, number];
    readonly yaw: number;
    readonly pitch: number;
    readonly roll: number;
  };
  readonly playing: { readonly anim: string; readonly t: number; readonly rate: number; readonly loop: boolean } | null;
  readonly anims: readonly string[];
}>;

/** A music in the place of the map's music, wherever Link is (a file of the campaign's data folder: a minigame's round's,
 *  `minigames/<id>/round.ogg`), the map's ambient going on under it; null brings the map's music back. Another mod's
 *  call: the minigames' rounds; it needs `audio` of its caller, else PermissionError. False when the file is not there
 *  or no map was read. */
export const music = guard("audio", async (file: string | null): Promise<boolean> => {
  const run = await ready;
  return run ? run.music(file) : false;
}) as (file: string | null) => Promise<boolean>;

/** Every room of the campaign's maps as it is now. */
export async function rooms(): Promise<
  {
    readonly map: string;
    readonly room: string;
    readonly shown: boolean;
    readonly loaded: boolean;
    readonly pose: {
      readonly move: readonly [number, number, number];
      readonly yaw: number;
      readonly pitch: number;
      readonly roll: number;
    };
    readonly playing: {
      readonly anim: string;
      readonly t: number;
      readonly rate: number;
      readonly loop: boolean;
    } | null;
    readonly anims: readonly string[];
  }[]
> {
  const run = await ready;
  return run?.rooms?.all() ?? [];
}

/** The maps as laid out (shared/laid.ts), for the mods placing things in them: null when none was read. */
export async function laid(): Promise<{
  readonly places: readonly (readonly [
    string,
    {
      readonly game: string;
      readonly offset: readonly [number, number, number];
      readonly turn: number;
      readonly members: readonly string[];
    },
  ])[];
  readonly grounds: readonly {
    readonly id: string;
    readonly x0: number;
    readonly x1: number;
    readonly z0: number;
    readonly z1: number;
  }[];
  readonly walks?: readonly (readonly [
    string,
    readonly {
      readonly name: string;
      readonly points: readonly (readonly [number, number, number])[];
      readonly closed: boolean;
    }[],
  ])[];
  readonly ways?: readonly (readonly [
    string,
    {
      readonly exits: readonly {
        readonly to: string;
        readonly start: string;
        readonly at: readonly [number, number, number];
      }[];
      readonly arrivals: readonly { readonly name: string; readonly at: readonly [number, number, number] }[];
      readonly seams: readonly { readonly to: string; readonly at: readonly [number, number, number] }[];
    },
  ])[];
} | null> {
  await ready;
  return laidNow;
}

mountDebug(() => mapsRun);
void started.finally(() => log.info("maps: started"));
