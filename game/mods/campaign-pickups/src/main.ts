// The pickups' runtime: a taken copy swapped for the item it gives, and a pickup that `appears` kept there by its
// flags (runtime.ts).

import * as log from "longshot/log";
import { load } from "longshot/mods";

import { loadData } from "../vendor/@longshot/campaign-lib@0.1.0/dist/data/load.js";
import { anchoredAtData, dataDir } from "../vendor/@longshot/campaign-lib@0.1.0/dist/data/read.js";
import { ITEMS, ITEMS_MOD, readItems } from "../vendor/@longshot/campaign-lib@0.1.0/dist/items/catalog.js";
import { PICKUPS, readPickups } from "../vendor/@longshot/campaign-lib@0.1.0/dist/pickups/pickup.js";
import { lyingAs, startPickups } from "./runtime.ts";

anchoredAtData();

const read = await loadData([dataDir(ITEMS), dataDir(PICKUPS)]);
const items = readItems(read);
const pickups = readPickups(read, new Set(items.flatMap((it) => it.tiers.map((t) => t.id))));
startPickups(pickups, items);
// (a pickup that gives a tier drawn by a mesh lies there in that mesh: the items submod draws it over the copy, told
// which copies stand for which tier. None in a campaign whose pickups give the game's items or tiers drawn as models)
const lying = lyingAs(pickups, items);
if (Object.keys(lying).length) {
  void (load(ITEMS_MOD) as Promise<{ lieAs(map: { [file: string]: string }): Promise<void> } | null>).then(
    (lib) => lib?.lieAs(lying),
    (e: unknown) => log.warn(`pickups: the items' looks not told what lies: ${String(e)}`),
  );
}
log.info("pickups: started");
