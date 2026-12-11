// The items system's runtime: which tier of each item Link has, what reaching the next one takes, and the upgrade
// itself (the cost paid, the tier before taken, the next given). Read from the game at each call: call it from an
// event, the debug page's `useGame`, or a press, not every frame for a long list.

import items from "longshot/items";
import * as log from "longshot/log";
import player from "longshot/player";

import { flagsKept, getFlag } from "../vendor/@longshot/campaign-lib@0.1.0/dist/flags/client.js";
import { offerItem, own } from "../vendor/@longshot/campaign-lib@0.1.0/dist/items/catalog.js";
import type { Item, Tier } from "../vendor/@longshot/campaign-lib@0.1.0/dist/items/item.js";

/** A cost's item as the runtime's calls name it: a tier of the campaign's (`all`) by its id (`rare-metal`: the item
 *  made of it, or the game's own item a tier is or takes over), else the game's item by its name. */
const costItem = (all: readonly Item[], name: string): string => offerItem(all, name);

/** How many of one of the campaign's tiers Link holds, `null` when the game cannot say (no save loaded). */
export function heldOf(tier: Tier): number | null {
  return items.held(own(tier));
}

/** The highest tier of `it` Link holds: its index, -1 for none, `null` when the game cannot say. */
export function tierOf(it: Item): number | null {
  for (let k = it.tiers.length - 1; k >= 0; k--) {
    const n = heldOf(it.tiers[k]);
    if (n === null) return null;
    if (n > 0) return k;
  }
  return -1;
}

/** Whether a flag an upgrade requires is set: the campaign's own (`:SmithDone`) or the game's by name. */
const flagSet = (name: string): boolean => getFlag(name) !== 0;

/** Why Link cannot have tier `to` of `it` now, `null` when he can: he has the one before it, its cost, its flags.
 *  `all`: the campaign's items, for a cost that names a tier of another item (its own alone when left out). */
export function blocked(it: Item, to: number, all: readonly Item[] = [it]): string | null {
  const tier = it.tiers[to];
  if (!tier) return "no such tier";
  if (to === 0 || !tier.upgrade) return "the first tier is the story's to give";
  const at = tierOf(it);
  if (at === null) return "no save is loaded";
  if (at >= to) return "already had";
  if (at !== to - 1) return `needs ${it.tiers[to - 1].id} first`;
  const { cost, requires } = tier.upgrade;
  const missing = requires.filter((f) => !flagSet(f));
  // (a campaign flag with no flags mod in the game: it reads unset and nothing can set it. Said, so the page does not
  // read as a step still to play; the game's own flags are read as always)
  if (missing.length)
    return `needs ${missing.join(", ")}${!flagsKept() && missing.some((f) => f.startsWith(":")) ? " (no flags mod is in this game to keep a campaign flag)" : ""}`;
  const rupees = player.state()?.rupees ?? null;
  if (rupees === null) return "Link is not in play";
  if (rupees < cost.rupees) return `needs ${cost.rupees} rupees (has ${rupees})`;
  for (const [name, count] of Object.entries(cost.items)) {
    const n = items.held(costItem(all, name)) ?? 0;
    if (n < count) return `needs ${count} ${name} (has ${n})`;
  }
  return null;
}

/** The next tier of `it` given in place of the one Link has, its cost paid: `null` when done, else why not. Nothing is
 *  taken unless everything is there and the game takes now (out of play, in a cutscene or a load, it takes nothing and
 *  says so: the tier before is asked first, and nothing is paid when it stays); the next tier is given through the
 *  game's grant queue, and what was taken is given back should the game not take it. `all`: as `blocked`'s. */
export async function upgrade(it: Item, all: readonly Item[] = [it]): Promise<string | null> {
  const at = tierOf(it);
  if (at === null) return "no save is loaded";
  const to = at + 1;
  const why = blocked(it, to, all);
  if (why) return why;
  const { cost } = it.tiers[to].upgrade!;
  const before = own(it.tiers[at]);
  if (!items.remove(before)) return "the game takes nothing now";
  // (what was taken so far, given back when a later part cannot be: the last taken first)
  const taken: (() => void)[] = [() => void items.grant(before)];
  const back = (why: string): string => {
    for (const give of taken.reverse()) give();
    return why;
  };
  if (cost.rupees > 0) {
    const rupees = player.state()?.rupees ?? null;
    if (rupees === null || !player.set({ rupees: rupees - cost.rupees })) return back("the game is not in play");
    taken.push(() => void player.set({ rupees: (player.state()?.rupees ?? 0) + cost.rupees }));
  }
  for (const [name, count] of Object.entries(cost.items)) {
    const item = costItem(all, name);
    if (!items.remove(item, { count })) return back("the game takes nothing now");
    taken.push(() => void items.grant(item, { count }));
  }
  const r = await items.grant(own(it.tiers[to]));
  if (r === "dropped") {
    log.error(`${it.id}: the game would not take ${it.tiers[to].id}: its cost and ${it.tiers[at].id} given back`);
    return back("the game would not take it");
  }
  log.info(`${it.id}: upgraded to ${it.tiers[to].id}`);
  return null;
}

/** A tier's stats as a line: `damage x1.75, range x1.2`, or the game's own. */
export function statsLine(stats: { readonly [k: string]: number | undefined }): string {
  const parts = Object.entries(stats)
    .filter(([, v]) => v !== undefined)
    .map(([k, v]) => `${k} x${v}`);
  return parts.length ? parts.join(", ") : "the game's own";
}
