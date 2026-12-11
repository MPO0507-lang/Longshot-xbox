// The campaign's entry (its "core"): the campaign's debug page, whose Flags tab lists the campaign flags the data of
// the systems in the game names. It holds no glue between systems any more (the pickups mod tells the items which
// pickups lie in a tier's look, the NPCs mod tells the scenes which NPCs are here): a campaign plays without it.

import { anchoredAtData } from "../vendor/@longshot/campaign-lib@0.1.0/dist/data/read.js";
import { Scroll, Window, mount, useState } from "longshot/ui";
import { Tabs } from "longshot/ui/kit";

import { nextFrame } from "../vendor/@longshot/campaign-lib@0.1.0/dist/data/frames.js";
import { loadData } from "../vendor/@longshot/campaign-lib@0.1.0/dist/data/load.js";
import { MODS } from "../vendor/@longshot/campaign-lib@0.1.0/dist/data/mods.js";
import { inGame } from "../vendor/@longshot/campaign-lib@0.1.0/dist/data/siblings.js";
import { dataDir } from "../vendor/@longshot/campaign-lib@0.1.0/dist/data/read.js";
import { ITEMS, readItems } from "../vendor/@longshot/campaign-lib@0.1.0/dist/items/catalog.js";
import { useMapsLaid } from "../vendor/@longshot/campaign-lib@0.1.0/dist/maps/laid.js";
import type { Item } from "../vendor/@longshot/campaign-lib@0.1.0/dist/items/item.js";
import { SHOPS, readShops } from "../vendor/@longshot/campaign-lib@0.1.0/dist/shops/catalog.js";
import type { Shop } from "../vendor/@longshot/campaign-lib@0.1.0/dist/shops/shop.js";
import { FlagsPage } from "./state/debug.tsx";
import {
  MINIGAMES,
  prizeFlag,
  readMinigames,
  winsFlag,
} from "../vendor/@longshot/campaign-lib@0.1.0/dist/minigames/catalog.js";
import { NPCS, checkSeeks, readNpcsSpread } from "../vendor/@longshot/campaign-lib@0.1.0/dist/npcs/catalog.js";
import { SEEKS, doneFlag, readSeeks } from "../vendor/@longshot/campaign-lib@0.1.0/dist/minigames/seek.js";
import { QUESTS, progressFlag, readQuests } from "../vendor/@longshot/campaign-lib@0.1.0/dist/quests/catalog.js";
import {
  ENCOUNTERS,
  ENEMIES,
  readBattlesSpread,
  wonFlag,
} from "../vendor/@longshot/campaign-lib@0.1.0/dist/battles/catalog.js";
import { type Npc, readFlagsWith } from "../vendor/@longshot/campaign-lib@0.1.0/dist/npcs/npc.js";
import { readDialogsSpread } from "../vendor/@longshot/campaign-lib@0.1.0/dist/dialogs/catalog.js";
import { saidFlag } from "../vendor/@longshot/campaign-lib@0.1.0/dist/dialogs/dialog.js";
import { getFlag } from "../vendor/@longshot/campaign-lib@0.1.0/dist/flags/client.js";
import * as log from "longshot/log";
import { PICKUPS, type Pickup, readPickups } from "../vendor/@longshot/campaign-lib@0.1.0/dist/pickups/pickup.js";

anchoredAtData();

// (the start spread over frames, a system a frame: all at once it ran past the 5 ms of CPU a callback may, and a mod
// that faults can be stopped)
const read = await loadData([
  dataDir(ITEMS),
  dataDir(SHOPS),
  dataDir(MINIGAMES),
  dataDir(NPCS),
  dataDir(QUESTS),
  dataDir(ENEMIES),
  dataDir(ENCOUNTERS),
  dataDir(PICKUPS),
  dataDir(SEEKS),
]);
await nextFrame();
// (each system is an optional mod: its data is read for the debug page's flags only when it is in the game; the content
// module said what is not checked without it)
const items: Item[] = inGame(MODS.items) ? readItems(read) : [];
// (the maps are the maps submod's, game/mods/campaign-maps: laid out there, handed over for where each lies in the game (the arenas
// placed in them))
// (the pickups lying in the maps: their copy taken is given as the game's item)
const pickups: Pickup[] = inGame(MODS.pickups) ? readPickups(read) : [];
// (a pickup that gives a tier lies there in the tier's look: the pickups submod tells the items submod, game/mods/campaign-pickups/src/main.ts)
const mapsStarted = inGame(MODS.maps)
  ? useMapsLaid("the campaign's maps").then(
      (l) => void (l ?? log.warn("maps: the maps submod laid no map")),
      (e: unknown) => log.warn(`maps: not read: ${String(e)}`),
    )
  : Promise.resolve();
await nextFrame();
// (the shops are the shops submod's and the dialogs' (a keeper sells in its talk): read here for the debug page's flags)
const shops: Shop[] = inGame(MODS.shops) ? readShops(items, read) : [];
await nextFrame();
// (the minigames are played by the minigames submod, game/mods/campaign-minigames: read here for the NPCs and the debug page's flags)
const minigames = inGame(MODS.minigames) ? readMinigames(items, read) : [];
await nextFrame();
const seeks = inGame(MODS.minigames) ? readSeeks(read) : [];
await nextFrame();
// (the NPCs are the NPCs submod's, game/mods/campaign-npcs: it makes their copies, spawns them in the campaign's maps and keeps them
// by the hour, and tells the scenes where they stand; the campaign reads them for its cross-checks and debug page)
const npcs: Npc[] = inGame(MODS.npcs)
  ? await readNpcsSpread(
      { ...(inGame(MODS.shops) ? { shops } : {}), ...(inGame(MODS.minigames) ? { minigames } : {}), seeks },
      read,
      nextFrame,
    )
  : [];
if (inGame(MODS.npcs)) checkSeeks(seeks, npcs);
await nextFrame();
readFlagsWith((id) => getFlag(`:${id}`) !== 0);
await nextFrame();
// (the quests are the quests submod's, game/mods/campaign-quests: its quest log, its steps done by themselves and its debug page; read
// here for the debug page's flags)
const quests = inGame(MODS.quests) ? readQuests({ items, npcs }, read) : [];
// (a frame between the quests and the dialogs: together, with the 13 mods starting at once, they ran past the 5 ms a
// callback may, and the campaign was faulted at its start)
await nextFrame();
const dialogs = inGame(MODS.dialogs) ? await readDialogsSpread({ npcs, quests }, read, nextFrame) : [];
await nextFrame();
// (the battles are the battles submod's, game/mods/campaign-battles: read here for the debug page's flags)
const { encounters } = inGame(MODS.battles) ? await readBattlesSpread(read, nextFrame) : { encounters: [] };
await nextFrame();

// (talking to the NPCs is the dialogs submod's, game/mods/campaign-dialogs: the game's talk, what a talk does, its debug page
// "Dialogs"; the dialogs are read here for the debug page's flags)
// (the scenes are the scenes submod's, game/mods/campaign-scenes: a flag rising in a map plays its shots, a shot's NPC by its actor.
// The NPCs spawned where Link is are told to it by the NPCs submod itself, its event "here": no glue of the campaign's)

/** The campaign's own flags its data names, for the debug page. */
const ownFlags = [
  ...new Set([
    ...items.flatMap((it) => it.tiers.flatMap((t) => t.upgrade?.requires ?? [])),
    ...shops.flatMap((s) => s.offers.flatMap((o) => o.requires)),
    ...minigames.flatMap((g) => [...g.requires, winsFlag(g), prizeFlag(g.id)]),
    ...quests.flatMap((q) => [
      ...q.requires,
      progressFlag(q),
      ...q.steps.flatMap((s) => [...s.needs.flags, ...s.sets]),
    ]),
    ...encounters.flatMap((e) => [...e.requires, ...e.sets, wonFlag(e)]),
    ...dialogs.flatMap((d) =>
      d.triggers.flatMap((t) => [...(t.uses > 0 ? [saidFlag(d, t)] : []), ...t.does.set, ...t.does.clear]),
    ),
    ...seeks.flatMap((s) => [...s.requires, ...s.hiders.map((h) => h.found), ...s.sets, doneFlag(s.id)]),
    ...pickups.flatMap((p) => [`:${p.flag}`, ...(p.appears !== undefined ? [`:${p.appears}`] : [])]),
  ]),
]
  .filter((f) => f.startsWith(":"))
  .sort();

function Debug() {
  const [open, setOpen] = useState(false);
  return (
    <Window title="Campaign" onOpen={() => setOpen(true)} onClose={() => setOpen(false)}>
      {open ? (
        <Tabs titles={["Flags"]}>
          <Scroll>
            <FlagsPage names={ownFlags} />
          </Scroll>
        </Tabs>
      ) : null}
    </Window>
  );
}
mount(<Debug />, { surface: "debug" });
// (the maps start in their own frames meanwhile: every system has started once they have too)
void mapsStarted.finally(() => log.info("campaign: every system started"));
