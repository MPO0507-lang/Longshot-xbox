// The pickups' runtime: a taken copy swapped for the item it gives, and a pickup that `appears` kept there by its
// flags (runtime.ts); the game's chests and items taken given their gifts (takes.ts), and there only once their flag
// is set when they `appears` (presence.ts).

import * as log from "longshot/log";

import { loadData } from "../vendor/@longshot/campaign-lib@0.1.0/dist/data/load.js";
import { anchoredAtData, dataDir } from "../vendor/@longshot/campaign-lib@0.1.0/dist/data/read.js";
import { reach } from "../vendor/@longshot/campaign-lib@0.1.0/dist/data/reach.js";
import { inGame } from "../vendor/@longshot/campaign-lib@0.1.0/dist/data/siblings.js";
import { ITEMS, ITEMS_MOD, readItems } from "../vendor/@longshot/campaign-lib@0.1.0/dist/items/catalog.js";
import { PICKUPS, readAllPickups } from "../vendor/@longshot/campaign-lib@0.1.0/dist/pickups/pickup.js";
import { TIERS } from "./declare.ts";
import { lyingAs, startPickups } from "./runtime.ts";
import { startTakes } from "./takes.ts";
import { startPresence } from "./presence.ts";

anchoredAtData();

// (with no items mod in the game: no tier is made, the campaign's items are not read, and a pickup that gives one is
// refused by name as the pickups are read)
// (asked with no line here: the content module has said it once)
const tiers = inGame(ITEMS_MOD);
const read = await loadData([...(tiers ? [dataDir(ITEMS)] : []), dataDir(PICKUPS)]);
const items = tiers ? readItems(read) : [];
const { placed: pickups, taken } = readAllPickups(read, new Set(items.flatMap((it) => it.tiers.map((t) => t.id))));
startPickups(pickups, items);
// (the game's chests and items taken: their gifts set as the game's rewards, before Link enters a map)
startTakes(taken, items);
// (the game's chests and items taken that `appears`: taken away as their map loads while their flag is clear)
startPresence(taken);
// (a pickup that gives a tier drawn by a mesh lies there in that mesh: the items mod draws it over the copy, told here
// which copies stand for which tier (its export `lieAs`: each call replaces what was told before, so one mod tells it,
// this one). None in a campaign whose pickups give the game's items or tiers drawn as models. The items mod stopped,
// or refusing: the pickups lie in the game's look, said once; never a fault of this mod's)
const lying = lyingAs(pickups, items);
if (Object.keys(lying).length) {
  void reach<{ lieAs(map: { [file: string]: string }): Promise<void> }>(ITEMS_MOD, TIERS)
    .then((lib) => lib?.lieAs(lying))
    .catch((e: unknown) => log.warn(`pickups: the items' looks not told what lies: ${String(e)}`));
}
log.info("pickups: started");
