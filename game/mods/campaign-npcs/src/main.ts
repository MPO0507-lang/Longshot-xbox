// The NPCs' runtime: in a map of the game's, a copy taken away while its NPC's day has it elsewhere (runtime.ts); in the
// campaign's own maps, the copies spawned by the hour, once the playthrough is at its beginning (present.ts); the work
// sounds at their places (sounds.ts); and the debug page's NPCs (where each is, its spot against the ground). Where
// they are, for another mod (the campaign's talks, scenes, minigames): shared/present.ts.

import * as log from "longshot/log";

import { nextFrame } from "../vendor/@longshot/campaign-lib@0.1.0/dist/data/frames.js";
import { loadData } from "../vendor/@longshot/campaign-lib@0.1.0/dist/data/load.js";
import { noCampaign } from "../vendor/@longshot/campaign-lib@0.1.0/dist/data/files.js";
import { event } from "longshot/mods";
import { mapLoaded, update } from "longshot/game";
import { removed, spawned } from "longshot/actors";

import { MODS } from "../vendor/@longshot/campaign-lib@0.1.0/dist/data/mods.js";
import { inGame } from "../vendor/@longshot/campaign-lib@0.1.0/dist/data/siblings.js";
import { presentNow } from "../vendor/@longshot/campaign-lib@0.1.0/dist/npcs/present.js";
import { anchoredAtData, dataDir } from "../vendor/@longshot/campaign-lib@0.1.0/dist/data/read.js";
import { getFlag } from "../vendor/@longshot/campaign-lib@0.1.0/dist/flags/client.js";
import { useMapsLaid } from "../vendor/@longshot/campaign-lib@0.1.0/dist/maps/laid.js";
import { SEEKS, readSeeks } from "../vendor/@longshot/campaign-lib@0.1.0/dist/minigames/seek.js";
import { begun } from "../vendor/@longshot/campaign-lib@0.1.0/dist/start/begun.js";
import { START_DIR, readStart } from "../vendor/@longshot/campaign-lib@0.1.0/dist/start/start.js";
import { mountDebug } from "./debug.tsx";
import { startCampaignNpcs } from "./present.ts";
import { startNpcs } from "./runtime.ts";
import { NPCS, checkSeeks, readNpcsSpread } from "../vendor/@longshot/campaign-lib@0.1.0/dist/npcs/catalog.js";
import { type Npc, readFlagsWith } from "../vendor/@longshot/campaign-lib@0.1.0/dist/npcs/npc.js";
import { startReactions } from "./react.ts";
import { startNpcSounds } from "./sounds.ts";

anchoredAtData();

// (the start spread over frames: all at once it ran past the 5 ms of CPU a callback may)
const read = await loadData([dataDir(NPCS), dataDir(SEEKS), dataDir(START_DIR)]);
// (no start mod in the game: nothing takes a playthrough to a beginning, so the NPCs do not wait for one)
const start = inGame(MODS.start) ? readStart(read) : { skip: [], gives: [] };
// (where each map lies in the game, as the maps submod laid them out: the NPCs' spots in the campaign's maps are
// placed as the maps are)
// (the maps submod may still be reading its maps when this asks: asked again a few times, a second apart, so the
// places and walk paths it hands over are this mod's once it has them)
// (the first answer is waited for below: the maps submod answers once it has started, so its maps are this mod's
// before any NPC is placed. Null is no maps submod running, or no map read: asked again in the background, never
// waited for, so a campaign with no map of its own starts at once)
const askMaps = async (): Promise<void> => {
  try {
    for (let n = 0; n < 20; n++) {
      if (await useMapsLaid()) return;
      for (let f = 0; f < 60; f++) await nextFrame();
    }
    log.warn("npcs: the maps submod laid no map");
  } catch (e) {
    log.warn(`npcs: the maps not read: ${String(e)}`);
  }
};
// (no maps mod in the game: no map of the campaign's, nothing to ask; the content module said so)
const mapsRead = inGame(MODS.maps)
  ? useMapsLaid().then(
      (l) => void (l ?? askMaps()),
      (e: unknown) => log.warn(`npcs: the maps not read: ${String(e)}`),
    )
  : Promise.resolve();
await nextFrame();
const seeks = inGame(MODS.minigames) ? readSeeks(read) : [];
const npcs: Npc[] = await readNpcsSpread({ seeks }, read, nextFrame);
checkSeeks(seeks, npcs);
await nextFrame();
// (no campaign played, so no NPC: nothing runs, no frame nor map load is listened to, the loading screen never held)
if (!noCampaign()) {
  readFlagsWith((id) => getFlag(`:${id}`) !== 0);
  startNpcs(npcs);
  await mapsRead;
  // (none spawned before a new playthrough is taken to its start: that second load of the map would spawn them twice)
  startCampaignNpcs(npcs, () => begun(start));
  await nextFrame();
  startNpcSounds(npcs);
  startReactions(npcs);
  startTellingHere(npcs);
}

/** The NPCs spawned where Link is, by id: their actors' keys, as last told (`here`). */
let hereNow: { [npc: string]: string } = {};

/** This mod's event "here" (`<this mod's id>:here`): the campaign's NPCs spawned where Link is, `{ keys: { <npc id>:
 *  <actor key> } }`, told at each change. Any mod that plays or moves an NPC by its actor hears it (the scenes mod: a
 *  shot's NPC); `here()` answers the same for one that starts later. */
const told = event<{ keys: { [npc: string]: string } }>("here");

/** Seconds between looks at who is here, when no actor came or went: an NPC moves on by the hour. */
const HERE_EVERY = 0.25;

function startTellingHere(all: readonly Npc[]): void {
  let last = "{}";
  // (looked at as an actor comes or goes, or the map loads, and a few times a second for the hour: not every frame)
  let changed = true;
  let wait = 0;
  const look = () => void (changed = true);
  spawned.on(look);
  removed.on(look);
  mapLoaded.on(look);
  update.on((e) => {
    wait -= e.dt;
    if (!changed && wait > 0) return;
    changed = false;
    wait = HERE_EVERY;
    const keys: { [npc: string]: string } = {};
    for (const p of presentNow(all)) if (p.key) keys[p.npc.id] = p.key;
    const now = JSON.stringify(keys);
    if (now === last) return;
    last = now;
    hereNow = keys;
    told.emit({ keys });
  });
}

/** The NPCs spawned where Link is now, by id: their actors' keys. Another mod's call (one that starts after the last
 *  change was told). */
export function here(): { [npc: string]: string } {
  return { ...hereNow };
}

mountDebug(npcs);
log.info("npcs: started");
