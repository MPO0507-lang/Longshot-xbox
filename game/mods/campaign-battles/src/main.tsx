// The battles' runtime: an encounter started when Link walks into its arena (runtime.ts: its waves spawned, a campaign
// enemy's mesh drawn over its game enemy, its moves, clips and sounds played, a win's prize given and counted in the
// campaign flag `:won.<id>`), its HUD line and the debug page "Battles" (ui.tsx); the game's enemies taken given their
// stated attack and guard (takes.ts).

import * as log from "longshot/log";
import { Scroll, Window, mount, useState } from "longshot/ui";

import { nextFrame } from "../vendor/@longshot/campaign-lib@0.1.0/dist/data/frames.js";
import { loadData } from "../vendor/@longshot/campaign-lib@0.1.0/dist/data/load.js";
import { MODS } from "../vendor/@longshot/campaign-lib@0.1.0/dist/data/mods.js";
import { inGame } from "../vendor/@longshot/campaign-lib@0.1.0/dist/data/siblings.js";
import { anchoredAtData, dataDir } from "../vendor/@longshot/campaign-lib@0.1.0/dist/data/read.js";
import { ITEMS, readItems } from "../vendor/@longshot/campaign-lib@0.1.0/dist/items/catalog.js";
import { ENCOUNTERS, ENEMIES, readBattlesSpread } from "../vendor/@longshot/campaign-lib@0.1.0/dist/battles/catalog.js";
import { useMapsLaid } from "../vendor/@longshot/campaign-lib@0.1.0/dist/maps/laid.js";
import { loadAssets, startBattles } from "./runtime.ts";
import { ruleTaken } from "./takes.ts";
import { BattlesPage, startBattleHud } from "./ui.tsx";

anchoredAtData();

const read = await loadData([dataDir(ITEMS), dataDir(ENEMIES), dataDir(ENCOUNTERS)]);
// (no items mod in the game: no item of the campaign's to give; the content module said so)
const items = inGame(MODS.items) ? readItems(read) : [];
await nextFrame();
// (a frame between its files: the start, with every mod of the campaign starting at once, within the 5 ms a callback may)
const { enemies, encounters, taken } = await readBattlesSpread(read, nextFrame, items);
// (the game's enemies taken: their stated attack and guard, every one of them, from the start)
ruleTaken(taken);
// (read off the game's thread while the rest starts: a battle needs them only once it starts)
void loadAssets(enemies);
// (an arena of a campaign map lies where the maps submod laid that map: a map joined to others is part of their one
//  game map, moved and turned in it. Asked before any arena is watched: without it every map is taken as a map of its
//  own, and an encounter in a joined one never starts. No maps submod, or no map read: only the game's maps' arenas)
if (inGame(MODS.maps))
  await useMapsLaid("an encounter in a map of the campaign's").then(
    (l) => void (l ?? (encounters.length && log.warn("battles: the maps submod laid no map"))),
    (e: unknown) => log.warn(`battles: the maps not read: ${String(e)}`),
  );
startBattles(items, encounters, enemies);
startBattleHud();

function Debug() {
  const [open, setOpen] = useState(false);
  return (
    <Window title="Battles" onOpen={() => setOpen(true)} onClose={() => setOpen(false)}>
      {open ? (
        <Scroll>
          <BattlesPage campaign={items} encounters={encounters} enemies={enemies} />
        </Scroll>
      ) : null}
    </Window>
  );
}
mount(<Debug />, { surface: "debug" });
log.info(`battles: ${enemies.length} enemies, ${encounters.length} encounters; started`);
