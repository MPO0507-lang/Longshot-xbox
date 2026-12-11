// The seeks at runtime: a few times a second in play, each seek whose `requires` are set (and what it `has` held) picks its hiders' spots once
// (at random, none twice, kept with the playthrough: a new game picks again), sets the spot flag of each hider not
// found yet (its day's action there holds: the NPCs system spawns it there) and clears it once found; every hider
// found, it gives what it gives, sets its flags and is done.

import { state as gameState, update } from "longshot/game";
import * as log from "longshot/log";

import type { Item } from "../vendor/@longshot/campaign-lib@0.1.0/dist/items/item.js";
import { flagsKept, flagsReady, getFlag, setFlag } from "../vendor/@longshot/campaign-lib@0.1.0/dist/flags/client.js";
import { addRupees, giveItem, holdsOrBetter } from "../vendor/@longshot/campaign-lib@0.1.0/dist/items/purse.js";
import { type Seek, doneFlag, hideFlag, spotFlag } from "../vendor/@longshot/campaign-lib@0.1.0/dist/minigames/seek.js";

/** Seconds between looks. */
const EVERY = 0.5;

const set = (name: string): boolean => getFlag(name) !== 0;

/** A flag set to `v` only when it is not already (a write saves the playthrough's flags). */
function keep(name: string, v: number): void {
  if (getFlag(name) !== v) setFlag(name, v);
}

/** The spots picked for the seek's hiders: one a hider, each picked once and kept (its index + 1 in its flag). */
export function pick(s: Seek, random: () => number = Math.random): number[] {
  const taken = s.hiders.map((h) => getFlag(spotFlag(s.id, h.npc)) - 1);
  return s.hiders.map((h, i) => {
    if (taken[i] >= 0 && taken[i] < s.spots.length) return taken[i];
    const free = s.spots.map((_, k) => k).filter((k) => !taken.includes(k));
    const k = free[Math.min(free.length - 1, Math.floor(random() * free.length))];
    taken[i] = k;
    setFlag(spotFlag(s.id, h.npc), k + 1);
    log.info(`seeks: ${s.id}: ${h.npc} hides at spot ${k} (${s.spots[k].map})`);
    return k;
  });
}

let off = false;
/** Said once: with no flags mod the seeks are off. */
function saidOff(): void {
  if (off) return;
  off = true;
  log.info("seeks: no flags mod keeps a hider's spot nor who is found: the seeks are off");
}

/** One look at a seek: its hiders placed or found, its gifts once all are found. */
export function stepSeek(campaign: readonly Item[], s: Seek, random?: () => number): void {
  // (the playthrough's flags not read, the first frames, after a load, or read again after a refused write: nothing can
  //  be written then, so a seek whose hiders are all found would give its gifts at each look, its done flag never kept)
  if (!flagsReady()) return;
  // (no flags mod in the game: a hider's spot, who is found and the seek done are kept nowhere, so no seek is played)
  if (!flagsKept()) return void saidOff();
  if (set(doneFlag(s.id))) return;
  if (!s.requires.every(set)) return;
  if (!Object.entries(s.has).every(([item, n]) => holdsOrBetter(campaign, item) >= n)) return;
  const spots = pick(s, random);
  s.hiders.forEach((h, i) => {
    const found = set(h.found);
    keep(`:${hideFlag(s.id, h.npc, spots[i])}`, found ? 0 : 1);
  });
  if (!s.hiders.every((h) => set(h.found))) return;
  for (const g of s.gives) {
    if (g.item) giveItem(campaign, g.item, g.count);
    if (g.rupees) addRupees(g.rupees);
  }
  for (const f of s.sets) setFlag(f, 1);
  setFlag(doneFlag(s.id), 1);
  log.info(`seeks: ${s.id}: every hider found`);
}

export function startSeeks(campaign: readonly Item[], seeks: readonly Seek[]): void {
  if (!seeks.length) return;
  let since = 0;
  update.on((e) => {
    const g = gameState();
    if (g.mode !== "play" || g.loading) return;
    since += e.dt;
    if (since < EVERY) return;
    since = 0;
    for (const s of seeks) {
      try {
        stepSeek(campaign, s);
      } catch (err) {
        log.warn(`seeks: ${s.id}: ${String(err)}`);
      }
    }
  });
}
