// The game's chests and items taken where the game placed them (pickup/2 `takes`, docs/pickup.md): only what each file
// states changes. What one gives is a reward of the game's own (`rules.rewards` by its place, `<map>/<placement>`): the
// game sets the placement's drop up with it, no code of ours runs as it is opened. A gift with the campaign's words is
// the pickup's copy of the piece of heart (declare.ts), taken back once out of the get event and swapped for the item
// it gives, as a pickup lying in a map is; one without gives the item itself, with its own words. A flag of the
// campaign's is set as the place is checked: for a chest, as the game's own switch that says it is open goes from 0 to
// 1 in a map (`IsTreasureBoxOpen.<placement>`, read here: `watchOpened`; a save loaded with it set counts nothing), and
// for any place as the game says it is checked (`items.checked`, which a chest fires too from a Longshot that reads
// that switch). A file with `takes` alone adds nothing.

import { has } from "longshot";
import items, { checked } from "longshot/items";
import { flags, state, update } from "longshot/game";
import * as log from "longshot/log";
import { rewards } from "longshot/rules";
import { save } from "longshot/storage";

import { flagsKept, getFlag, setFlag } from "../vendor/@longshot/campaign-lib@0.1.0/dist/flags/client.js";
import type { Item } from "../vendor/@longshot/campaign-lib@0.1.0/dist/items/item.js";
import { offerItem, tierGameName } from "../vendor/@longshot/campaign-lib@0.1.0/dist/items/catalog.js";
import {
  type TakenPickup,
  gameOpenedFlag,
  pickupItem,
  takenCopied,
  takenLocation,
} from "../vendor/@longshot/campaign-lib@0.1.0/dist/pickups/pickup.js";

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
    log.warn(
      `pickups: this game sets no rewards (rules.rewards): ${giving.map((t) => t.id).join(", ")} keep the game's own`,
    );
    return [];
  }
  const set: string[] = [];
  for (const t of giving) {
    const item = giftOf(t, campaign)!;
    try {
      rewards.add({ where: { location: takenLocation(t) }, give: { item } });
      set.push(t.id);
    } catch (e) {
      // (another mod's reward at this place, or a randomizer's rewards: the game's own is given there)
      log.warn(`pickups: ${t.id} keeps the game's own at ${takenLocation(t)}: ${String(e)}`);
    }
  }
  if (set.length)
    log.info(
      `pickups: ${set.length} of the game's give another thing: ${giving
        .filter((t) => set.includes(t.id))
        .map((t) => `${takenLocation(t)} ${t.gives}`)
        .join(", ")}`,
    );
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
  if (getFlag(`:${t.flag}`) === 0 && !setFlag(`:${t.flag}`, 1))
    log.warn(`pickups: ${t.id} opened with no playthrough to keep ${t.flag} in`);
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

/** The game's chests taken with a flag of the campaign's, and their own open switches (`gameOpenedFlag`) as last read:
 *  `was` null until read in a map (and again after the title, a load or a save loaded). */
export type OpenedWatch = {
  readonly taken: readonly TakenPickup[];
  readonly names: readonly string[];
  was: (number | null)[] | null;
};

/** The watch of the taken pickups that have a flag; null when none has. The switch of a place that is no chest reads
 *  null (the game has none of that name), and is never counted: `items.checked` sets its flag. */
export function watchOpened(taken: readonly TakenPickup[]): OpenedWatch | null {
  const flagged = taken.filter((t) => t.flag !== undefined);
  return flagged.length ? { taken: flagged, names: flagged.map(gameOpenedFlag), was: null } : null;
}

/** One of the game's switches now: null when the game has none of that name (no chest there) or no flags yet. */
function read(name: string): number | null {
  try {
    return flags.has(name) ? Number(flags.get(name)) : null;
  } catch {
    return null;
  }
}

/** One look at the chests' open switches, with the game's state `s`: one gone from 0 to 1 since the last look, while
 *  Link plays or is in an event, is that chest opened, and its campaign flag is set (`onChecked`, as `items.checked`
 *  sets it). The chest's own event (a movie) is compared: the switch goes to 1 in it. In any other mode (the title, a
 *  pause, a map's load) nothing is compared and the next look in play reads them anew: a save's load writes its
 *  switches then (from the title, or from the pause menu while Link's update is stopped), so a save loaded with a chest
 *  open counts nothing. Answers the ids opened. */
export function lookOpened(w: OpenedWatch, s: { readonly mode: string; readonly loading?: boolean | null }): string[] {
  if ((s.mode !== "play" && s.mode !== "movie") || s.loading) {
    w.was = null;
    return [];
  }
  const now = w.names.map(read);
  const out: string[] = [];
  if (w.was) {
    for (let i = 0; i < w.taken.length; i++) {
      if (w.was[i] !== 0 || now[i] !== 1) continue;
      const id = onChecked(w.taken, takenLocation(w.taken[i]));
      if (id) out.push(id);
    }
  }
  w.was = now;
  return out;
}

/** Seconds between two looks in the pouch and at the chests' switches (a switch stays set: a look a quarter second
 *  later still sees it). */
const EVERY = 0.25;

export function startTakes(taken: readonly TakenPickup[], campaign: readonly Item[] = []): void {
  if (!taken.length) return;
  setRewards(taken, campaign);
  if (taken.some((t) => t.flag !== undefined)) checked.on((e) => void onChecked(taken, e.location));
  const opened = watchOpened(taken);
  if (opened) {
    try {
      // (a save loaded: its switches are its own, never an opening)
      save.loaded.on(() => (opened.was = null));
    } catch {
      // (no storage permission: the title and the load's own frames still take them anew)
    }
  }
  const copies = taken.some(takenCopied);
  if (!copies && !opened) return;
  let wait = 0;
  update.on((e) => {
    wait -= e.dt;
    if (wait > 0) return;
    wait = EVERY;
    const s = state();
    if (opened) lookOpened(opened, s);
    // (items.remove takes nothing in the get event itself: the copy is taken back once it is over)
    if (!copies || s.mode !== "play" || s.loading) return;
    swapTakenCopies(taken, campaign);
  });
}
