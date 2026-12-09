// What the systems give and take of Link's: items (a tier of the campaign's by its id, or the game's by its name) and
// rupees (no more than his wallet holds, when the game tells it).

import { update } from "longshot/game";
import items from "longshot/items";
import * as log from "longshot/log";
import player from "longshot/player";
import type { Subscription } from "longshot";

import { offerItem, own } from "./catalog.ts";
import type { Item } from "./item.ts";

/** How many of an item Link holds (0 when the game cannot say). */
export const holds = (campaign: readonly Item[], item: string): number => items.held(offerItem(campaign, item)) ?? 0;

/** How many of an item Link holds, a campaign tier counting its item's later tiers too: an upgrade replaces the tier
 *  it improves (the Sunfire Blade is the Flame Blade forged further), so "has the Flame Blade" holds on. The game's
 *  items as `holds`. What a talk's `has` and `lacks` and a seek's `has` ask. */
export function holdsOrBetter(campaign: readonly Item[], item: string): number {
  const it = campaign.find((i) => i.tiers.some((t) => t.id === item));
  if (!it) return holds(campaign, item);
  const k = it.tiers.findIndex((t) => t.id === item);
  return it.tiers.slice(k).reduce((n, t) => n + (items.held(own(t)) ?? 0), 0);
}

export function giveItem(campaign: readonly Item[], item: string, count: number): void {
  void items.grant(offerItem(campaign, item), { count });
}

/** Takes still to be made: the game takes nothing out of play (a cutscene: the item-get a talk ends in, a load). */
const pending: { item: string; count: number }[] = [];
let retrying: Subscription | null = null;

const tryRemove = (item: string, count: number): boolean => {
  try {
    return items.remove(item, { count });
  } catch (e) {
    log.warn(`purse: ${item} could not be taken: ${String(e)}`);
    return true;
  }
};

/** Takes `count` of an item from Link: now when the game can, else as soon as it is in play again (each frame tried). */
export function takeItem(campaign: readonly Item[], item: string, count: number): void {
  const name = offerItem(campaign, item);
  if (tryRemove(name, count)) return;
  pending.push({ item: name, count });
  retrying ??= update.on(() => {
    while (pending.length && tryRemove(pending[0].item, pending[0].count)) pending.shift();
    if (pending.length) return;
    retrying?.off();
    retrying = null;
  });
}

export const rupees = (): number | null => player.state()?.rupees ?? null;

/** Rupees added (or taken, below 0): false when the game is not in play. */
export function addRupees(n: number): boolean {
  const s = player.state();
  if (s?.rupees == null) return false;
  const to = Math.max(0, s.rupees + n);
  return player.set({ rupees: s.maxRupees ? Math.min(s.maxRupees, to) : to });
}
