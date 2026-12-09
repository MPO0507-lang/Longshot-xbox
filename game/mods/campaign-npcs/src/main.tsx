// The NPCs' runtime: in a map of the game's, a copy taken away while its NPC's day has it elsewhere (runtime.ts); in the
// campaign's own maps, the copies spawned by the hour, once the playthrough is at its beginning (present.ts); the work
// sounds at their places (sounds.ts); and the debug page's NPCs (where each is, its spot against the ground). Where
// they are, for another mod (the campaign's talks, scenes, minigames): shared/present.ts.

import * as log from "longshot/log";
import { Scroll, Window, mount, useState } from "longshot/ui";

import { nextFrame } from "../vendor/@longshot/campaign-lib@0.1.0/dist/data/frames.js";
import { loadData } from "../vendor/@longshot/campaign-lib@0.1.0/dist/data/load.js";
import { anchoredAtData, dataDir } from "../vendor/@longshot/campaign-lib@0.1.0/dist/data/read.js";
import { getFlag } from "../vendor/@longshot/campaign-lib@0.1.0/dist/flags/client.js";
import { useMapsLaid } from "../vendor/@longshot/campaign-lib@0.1.0/dist/maps/laid.js";
import { SEEKS, readSeeks } from "../vendor/@longshot/campaign-lib@0.1.0/dist/minigames/seek.js";
import { begun } from "../vendor/@longshot/campaign-lib@0.1.0/dist/start/begun.js";
import { START_DIR, readStart } from "../vendor/@longshot/campaign-lib@0.1.0/dist/start/start.js";
import { NpcsPage } from "./debug.tsx";
import { startCampaignNpcs } from "./present.ts";
import { startNpcs } from "./runtime.ts";
import { NPCS, checkSeeks, readNpcsSpread } from "../vendor/@longshot/campaign-lib@0.1.0/dist/npcs/catalog.js";
import { type Npc, readFlagsWith } from "../vendor/@longshot/campaign-lib@0.1.0/dist/npcs/npc.js";
import { startReactions } from "./react.ts";
import { startNpcSounds } from "./sounds.ts";

anchoredAtData();

// (the start spread over frames: all at once it ran past the 5 ms of CPU a callback may)
const read = await loadData([dataDir(NPCS), dataDir(SEEKS), dataDir(START_DIR)]);
const start = readStart(read);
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
const mapsRead = useMapsLaid().then(
  (l) => void (l ?? askMaps()),
  (e: unknown) => log.warn(`npcs: the maps not read: ${String(e)}`),
);
await nextFrame();
const seeks = readSeeks(read);
const npcs: Npc[] = await readNpcsSpread({ seeks }, read, nextFrame);
checkSeeks(seeks, npcs);
await nextFrame();
readFlagsWith((id) => getFlag(`:${id}`) !== 0);
startNpcs(npcs);
await mapsRead;
// (none spawned before a new playthrough is taken to its start: that second load of the map would spawn them twice)
startCampaignNpcs(npcs, () => begun(start));
await nextFrame();
startNpcSounds(npcs);
startReactions(npcs);

function Debug() {
  const [open, setOpen] = useState(false);
  return (
    <Window title="Mapmaking toolbox: NPCs" onOpen={() => setOpen(true)} onClose={() => setOpen(false)}>
      {open ? <Scroll><NpcsPage npcs={npcs} /></Scroll> : null}
    </Window>
  );
}
mount(<Debug />, { surface: "debug" });
log.info("npcs: started");
