// The quests' runtime: the game's quest log kept up with each logged quest's progress (log.ts), the steps done by
// themselves (by-itself.ts), the carriables Link carries from the step that hands them to the one they are brought to
// (carry.ts), and the debug page "Mapmaking toolbox: Quests" (debug.tsx: each quest's progress, its next
// step, Reset). A step done in a talk is the campaign's talk's, through the shared runtime (game/campaign-lib/src/quests/runtime.ts).

import * as log from "longshot/log";
import { Scroll, Window, mount, useState } from "longshot/ui";

import { nextFrame } from "../vendor/@longshot/campaign-lib@0.1.0/dist/data/frames.js";
import { loadData } from "../vendor/@longshot/campaign-lib@0.1.0/dist/data/load.js";
import { anchoredAtData, dataDir } from "../vendor/@longshot/campaign-lib@0.1.0/dist/data/read.js";
import { ITEMS, readItems } from "../vendor/@longshot/campaign-lib@0.1.0/dist/items/catalog.js";
import { SEEKS, readSeeks } from "../vendor/@longshot/campaign-lib@0.1.0/dist/minigames/seek.js";
import { NPCS, readNpcsSpread } from "../vendor/@longshot/campaign-lib@0.1.0/dist/npcs/catalog.js";
import { QUESTS, readQuests } from "../vendor/@longshot/campaign-lib@0.1.0/dist/quests/catalog.js";
import { CARRIABLES, hasCarriables, readCarriables } from "../vendor/@longshot/campaign-lib@0.1.0/dist/quests/carriable.js";
import { startCarry } from "./carry.ts";
import { useMapsLaid } from "../vendor/@longshot/campaign-lib@0.1.0/dist/maps/laid.js";
import { logged } from "../vendor/@longshot/campaign-lib@0.1.0/dist/quests/challenge.js";
import { startStepsByThemselves } from "./by-itself.ts";
import { QuestsPage } from "./debug.tsx";
import { startQuestLog } from "./log.ts";

anchoredAtData();

const read = await loadData([dataDir(ITEMS), dataDir(NPCS), dataDir(SEEKS), dataDir(QUESTS), ...(hasCarriables() ? [dataDir(CARRIABLES)] : [])]);
const items = readItems(read);
await nextFrame();
// (a frame between its files: the start, with every mod of the campaign starting at once, within the 5 ms a callback may)
// (the NPCs read for the steps' checks: who hides in a seek is checked against the seeks)
const npcs = await readNpcsSpread({ seeks: readSeeks(read) }, read, nextFrame);
await nextFrame();
const carriables = readCarriables(read);
const quests = readQuests({ items, npcs, carriables }, read);
await nextFrame();
startQuestLog(quests);
startStepsByThemselves(items, quests);
// (a carriable's home is placed as the maps submod laid the maps: Emberfall and the Ember Mine are one game map)
useMapsLaid().then(
  (l) => (l ? startCarry(carriables, quests, npcs) : log.warn("quests: the maps submod laid no map: no carriable")),
  (e: unknown) => log.warn(`quests: the maps not read: ${String(e)}`),
);

function Debug() {
  const [open, setOpen] = useState(false);
  return (
    <Window title="Mapmaking toolbox: Quests" onOpen={() => setOpen(true)} onClose={() => setOpen(false)}>
      {open ? <Scroll><QuestsPage campaign={items} quests={quests} /></Scroll> : null}
    </Window>
  );
}
mount(<Debug />, { surface: "debug" });
log.info(`quests: ${quests.length} quests, ${quests.filter(logged).length} in the quest log; started`);
