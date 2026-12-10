// The campaign's entry: each system's runtime part while the campaign is played, and the campaign's debug page (one a
// mod: a tab per system).

import { anchoredAtData } from "../vendor/@longshot/campaign-lib@0.1.0/dist/data/read.js";
import { Scroll, Window, mount, useState } from "longshot/ui";
import { Tabs } from "longshot/ui/kit";

import { nextFrame } from "../vendor/@longshot/campaign-lib@0.1.0/dist/data/frames.js";
import { loadData } from "../vendor/@longshot/campaign-lib@0.1.0/dist/data/load.js";
import { MODS } from "../vendor/@longshot/campaign-lib@0.1.0/dist/data/mods.js";
import { dataDir } from "../vendor/@longshot/campaign-lib@0.1.0/dist/data/read.js";
import { ITEMS, readItems } from "../vendor/@longshot/campaign-lib@0.1.0/dist/items/catalog.js";
import { useMapsLaid } from "../vendor/@longshot/campaign-lib@0.1.0/dist/maps/laid.js";
import type { Item } from "@longshot/campaign-lib/items/item";
import { SHOPS, readShops } from "../vendor/@longshot/campaign-lib@0.1.0/dist/shops/catalog.js";
import type { Shop } from "@longshot/campaign-lib/shops/shop";
import { FlagsPage } from "./state/debug.tsx";
import { MINIGAMES, prizeFlag, readMinigames, winsFlag } from "../vendor/@longshot/campaign-lib@0.1.0/dist/minigames/catalog.js";
import { NPCS, checkSeeks, readNpcsSpread } from "../vendor/@longshot/campaign-lib@0.1.0/dist/npcs/catalog.js";
import { SEEKS, doneFlag, readSeeks } from "../vendor/@longshot/campaign-lib@0.1.0/dist/minigames/seek.js";
import { QUESTS, progressFlag, readQuests } from "../vendor/@longshot/campaign-lib@0.1.0/dist/quests/catalog.js";
import { ENCOUNTERS, ENEMIES, readBattlesSpread, wonFlag } from "../vendor/@longshot/campaign-lib@0.1.0/dist/battles/catalog.js";
import { type Npc, readFlagsWith } from "../vendor/@longshot/campaign-lib@0.1.0/dist/npcs/npc.js";
import { presentNow } from "../vendor/@longshot/campaign-lib@0.1.0/dist/npcs/present.js";
import { readDialogsSpread } from "../vendor/@longshot/campaign-lib@0.1.0/dist/dialogs/catalog.js";
import { saidFlag } from "../vendor/@longshot/campaign-lib@0.1.0/dist/dialogs/dialog.js";
import { getFlag } from "../vendor/@longshot/campaign-lib@0.1.0/dist/flags/client.js";
import { update } from "longshot/game";
import * as log from "longshot/log";
import { load } from "longshot/mods";
import { PICKUPS, type Pickup, pickupItem, readPickups } from "../vendor/@longshot/campaign-lib@0.1.0/dist/pickups/pickup.js";

anchoredAtData();

// (the start spread over frames, a system a frame: all at once it ran past the 5 ms of CPU a callback may, and a mod
// that faults can be stopped)
const read = await loadData([dataDir(ITEMS), dataDir(SHOPS), dataDir(MINIGAMES), dataDir(NPCS), dataDir(QUESTS), dataDir(ENEMIES), dataDir(ENCOUNTERS), dataDir(PICKUPS), dataDir(SEEKS)]);
await nextFrame();
const items: Item[] = readItems(read);
// (the maps are the maps submod's, game/mods/campaign-maps: laid out there, handed over for where each lies in the game (the arenas
// placed in them))
// (the pickups lying in the maps: their copy taken is given as the game's item)
const pickups: Pickup[] = readPickups(read);
// (a pickup that gives a tier lies there in the tier's look: the items submod draws it)
// (the items submod not there, or refusing: the pickups lie in the game's look, said once; never the campaign's fault)
void load(MODS.items)
  .then((lib) =>
    (lib as { lieAs(map: { [file: string]: string }): Promise<void> } | null)?.lieAs(
      Object.fromEntries(pickups.filter((p) => items.some((it) => it.tiers.some((t) => t.id === p.gives))).map((p) => [pickupItem(p), p.gives])),
    ),
  )
  .catch((e: unknown) => log.warn(`items: the pickups' looks not told: ${String(e)}`));
const mapsStarted = useMapsLaid().then(
  (l) => void (l ?? log.warn("maps: the maps submod laid no map")),
  (e: unknown) => log.warn(`maps: not read: ${String(e)}`),
);
await nextFrame();
// (the shops are the shops submod's and the dialogs' (a keeper sells in its talk): read here for the debug page's flags)
const shops: Shop[] = readShops(items, read);
await nextFrame();
// (the minigames are played by the minigames submod, game/mods/campaign-minigames: read here for the NPCs and the debug page's flags)
const minigames = readMinigames(items, read);
await nextFrame();
const seeks = readSeeks(read);
await nextFrame();
// (the NPCs are the NPCs submod's, game/mods/campaign-npcs: it makes their copies, spawns them in the campaign's maps and keeps them
// by the hour; the campaign reads them for the scenes, which it tells where they stand: presentNow)
const npcs: Npc[] = await readNpcsSpread({ shops, minigames, seeks }, read, nextFrame);
checkSeeks(seeks, npcs);
await nextFrame();
readFlagsWith((id) => getFlag(`:${id}`) !== 0);
await nextFrame();
// (the quests are the quests submod's, game/mods/campaign-quests: its quest log, its steps done by themselves and its debug page; read
// here for the debug page's flags)
const quests = readQuests({ items, npcs }, read);
// (a frame between the quests and the dialogs: together, with the 13 mods starting at once, they ran past the 5 ms a
// callback may, and the campaign was faulted at its start)
await nextFrame();
const dialogs = await readDialogsSpread({ npcs, quests }, read, nextFrame);
await nextFrame();
// (the battles are the battles submod's, game/mods/campaign-battles: read here for the debug page's flags)
const { encounters } = await readBattlesSpread(read, nextFrame);
await nextFrame();

// (talking to the NPCs is the dialogs submod's, game/mods/campaign-dialogs: the game's talk, what a talk does, its debug page "Flame of
// Hope: Dialogs"; the dialogs are read here for the debug page's flags)
// (the scenes are the scenes submod's, game/mods/campaign-scenes: a flag rising in a map plays its shots, a shot's NPC by its actor.
// The NPCs spawned where Link is are told to it as they change, by id: their actors' keys)
startTellingScenes();

/** The NPCs spawned where Link is, told to the scenes submod (`npcsHere`) at each change. */
function startTellingScenes(): void {
  type Scenes = { npcsHere(keys: { [npc: string]: string }): Promise<void> };
  const lib = (load(MODS.scenes) as Promise<Scenes | null>).catch(() => null);
  let told = "{}";
  update.on(() => {
    const keys: { [npc: string]: string } = {};
    for (const p of presentNow(npcs)) if (p.key) keys[p.npc.id] = p.key;
    const now = JSON.stringify(keys);
    if (now === told) return;
    told = now;
    void lib.then((l) => l?.npcsHere(keys)).catch((e: unknown) => log.warn(`scenes: the NPCs here not told: ${String(e)}`));
  });
}

/** The campaign's own flags its data names, for the debug page. */
const ownFlags = [
  ...new Set([...items.flatMap((it) => it.tiers.flatMap((t) => t.upgrade?.requires ?? [])), ...shops.flatMap((s) => s.offers.flatMap((o) => o.requires)), ...minigames.flatMap((g) => [...g.requires, winsFlag(g), prizeFlag(g.id)]), ...quests.flatMap((q) => [...q.requires, progressFlag(q), ...q.steps.flatMap((s) => [...s.needs.flags, ...s.sets])]), ...encounters.flatMap((e) => [...e.requires, ...e.sets, wonFlag(e)]), ...dialogs.flatMap((d) => d.triggers.flatMap((t) => [...(t.uses > 0 ? [saidFlag(d, t)] : []), ...t.does.set, ...t.does.clear])), ...seeks.flatMap((s) => [...s.requires, ...s.hiders.map((h) => h.found), ...s.sets, doneFlag(s.id)]), ...pickups.flatMap((p) => [`:${p.flag}`, ...(p.appears !== undefined ? [`:${p.appears}`] : [])])]),
].filter((f) => f.startsWith(":")).sort();

function Debug() {
  const [open, setOpen] = useState(false);
  return (
    <Window title="Campaign" onOpen={() => setOpen(true)} onClose={() => setOpen(false)}>
      {open ? (
        <Tabs titles={["Flags"]}>
          <Scroll><FlagsPage names={ownFlags} /></Scroll>
        </Tabs>
      ) : null}
    </Window>
  );
}
mount(<Debug />, { surface: "debug" });
// (the maps start in their own frames meanwhile: every system has started once they have too)
void mapsStarted.finally(() => log.info("campaign: every system started"));
