// The game's chests and items taken where the game placed them (pickup/2 `takes`, docs/pickup.md): only what each file
// states changes. What one gives is a reward of the game's own (`rules.rewards` by its place, `<map>/<placement>`): the
// game sets the placement's drop up with it, no code of ours runs as it is opened. A gift with the campaign's words is
// the pickup's copy of the piece of heart (declare.ts), taken back once out of the get event and swapped for the item
// it gives, as a pickup lying in a map is; one without gives the item itself, with its own words. A flag of the
// campaign's is set as the game says the place is checked (`items.checked`). A file with `takes` alone adds nothing.

import { has } from "longshot";
import items, { checked } from "longshot/items";
import { state, update } from "longshot/game";
import * as log from "longshot/log";
import { rewards } from "longshot/rules";

import { flagsKept, getFlag, setFlag } from "../vendor/@longshot/campaign-lib@0.1.0/dist/flags/client.js";
import type { Item } from "@longshot/campaign-lib/items/item";
import { offerItem, tierGameName } from "../vendor/@longshot/campaign-lib@0.1.0/dist/items/catalog.js";
import { type TakenPickup, pickupItem, takenCopied, takenLocation } from "../vendor/@longshot/campaign-lib@0.1.0/dist/pickups/pickup.js";

/** What the game gives at a taken pickup's place now, by its actor's name (as `rules.rewards` takes it): its copy (the
 *  campaign's words), the item itself (a tier of the campaign's: the actor the items mod made of it), or null (the
 *  game's own: a file that does not say `gives`). */
export function giftOf(t: TakenPickup, campaign: readonly Item[] = []): string | null {
  if (t.gives === undefined) return null;
  if (takenCopied(t)) return pickupItem(t);
  for (const it of campaign) {
    const tier = it.tiers.find((x) => x.id === t.gives);
    if (tier) return tierGameName(it, tier);
  }
  return t.gives;
}

/** Each taken pickup's gift set as the game's reward for its place. Answers the ids set. */
export function setRewards(taken: readonly TakenPickup[], campaign: readonly Item[] = []): string[] {
  const giving = taken.filter((t) => t.gives !== undefined);
  if (!giving.length) return [];
  if (!has("rules.rewards.add")) {
    log.warn(`pickups: this game sets no rewards (rules.rewards): ${giving.map((t) => t.id).join(", ")} keep the game's own`);
    return [];
  }
  const set: string[] = [];
  for (const t of giving) {
    const item = giftOf(t, campaign)!;
    try {
      rewards.add({ where: { location: takenLocation(t) }, give: { item } });
      set.push(t.id);
    } catch (e) {
      // (another mod holds the game's rewards, items.rewards: a randomizer; the game's own is given there)
      log.warn(`pickups: ${t.id} keeps the game's own at ${takenLocation(t)}: ${String(e)}`);
    }
  }
  if (set.length) log.info(`pickups: ${set.length} of the game's give another thing: ${giving.filter((t) => set.includes(t.id)).map((t) => `${takenLocation(t)} ${t.gives}`).join(", ")}`);
  return set;
}

/** A place checked (`items.checked`'s location, `<map>/<id>`): the flag of the taken pickup there set. Answers the id
 *  of the pickup whose flag it is, or null. */
export function onChecked(taken: readonly TakenPickup[], location: string): string | null {
  const id = location.split("/").pop()?.toLowerCase();
  const t = taken.find((x) => x.flag !== undefined && x.takes.placement === id);
  if (!t) return null;
  if (!flagsKept()) {
    log.info(`pickups: ${t.id} opened (${t.flag} is not kept: no flags mod)`);
    return t.id;
  }
  if (getFlag(`:${t.flag}`) === 0 && !setFlag(`:${t.flag}`, 1)) log.warn(`pickups: ${t.id} opened with no playthrough to keep ${t.flag} in`);
  else log.info(`pickups: ${t.id} opened: ${t.flag} set`);
  return t.id;
}

/** One look: each taken pickup's copy Link holds swapped for the item it gives. Answers the ids given. */
export function swapTakenCopies(taken: readonly TakenPickup[], campaign: readonly Item[] = []): string[] {
  const out: string[] = [];
  for (const t of taken) {
    if (!takenCopied(t)) continue;
    const copy = pickupItem(t);
    const n = items.held(copy) ?? 0;
    if (n <= 0 || !items.remove(copy, { count: n })) continue;
    void items.grant(offerItem(campaign, t.gives!), { key: `pickup:${t.id}` });
    log.info(`pickups: ${t.id}: ${t.gives} given`);
    out.push(t.id);
  }
  return out;
}

/** Seconds between two looks in the pouch. */
const EVERY = 0.25;

export function startTakes(taken: readonly TakenPickup[], campaign: readonly Item[] = []): void {
  if (!taken.length) return;
  setRewards(taken, campaign);
  if (taken.some((t) => t.flag !== undefined)) checked.on((e) => void onChecked(taken, e.location));
  if (!taken.some(takenCopied)) return;
  let wait = 0;
  update.on((e) => {
    wait -= e.dt;
    if (wait > 0) return;
    wait = EVERY;
    const s = state();
    // (items.remove takes nothing in the get event itself: the copy is taken back once it is over)
    if (s.mode !== "play" || s.loading) return;
    swapTakenCopies(taken, campaign);
  });
}
