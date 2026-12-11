// The pickups at runtime: a pickup taken leaves its copy in the pouch (the game's get event done); in play, out of the
// event, the copy is taken back and the game's own item given (items.grant, keyed: once a playthrough), and the
// pickup's flag set, so the placement is gone from its map from then on. A pickup that `appears` lies there by its own
// flag (liesFlag), kept here: set once its `appears` flag is and until it is taken; the game's Presence follows it, so
// the Star Iron shows where the guardian fell as it falls. A pickup at a place of one of the game's own maps (`at`) is
// set there by this runtime (the game's maps cannot be given a flag's Presence): spawned while Link is in that map, at
// that age, it is not taken and its `appears` flag (if any) is set; taken away when one of them no longer holds. The
// game removes it with its map: it is spawned again at the next visit while it should lie there.

import { onGround } from "../vendor/@longshot/campaign-lib@0.1.0/dist/data/ground.js";
import { list, remove, spawn } from "longshot/actors";
import items from "longshot/items";
import { state, update } from "longshot/game";
import * as log from "longshot/log";

import { save } from "longshot/storage";

import { flagsKept, getFlag, setFlag } from "../vendor/@longshot/campaign-lib@0.1.0/dist/flags/client.js";
import type { Item } from "../vendor/@longshot/campaign-lib@0.1.0/dist/items/item.js";
import { offerItem } from "../vendor/@longshot/campaign-lib@0.1.0/dist/items/catalog.js";
import {
  type Pickup,
  atHere,
  liesFlag,
  pickupItem,
} from "../vendor/@longshot/campaign-lib@0.1.0/dist/pickups/pickup.js";

/** With no flags mod in the game nothing keeps a pickup as taken: the pickups taken since the game was last loaded,
 *  remembered here alone, so one taken does not lie there again at once. A load forgets them: it lies there again
 *  (README.md, "Works alone / with"). Empty, and never read, with the flags mod. */
const takenUnkept = new Set<string>();
try {
  save.loaded.on(() => takenUnkept.clear());
} catch {
  // (no storage permission: forgotten when the game restarts)
}

/** Whether a pickup was taken: its flag set, or, with no flags mod to keep the flag, taken since the last load. */
export const taken = (p: Pickup): boolean => getFlag(`:${p.flag}`) !== 0 || takenUnkept.has(p.id);

/** Seconds between two looks in the pouch. */
const EVERY = 0.25;

/** One look: each pickup whose copy Link holds given as its item. Answers the ids given. */
export function swapTaken(pickups: readonly Pickup[], campaign: readonly Item[] = []): string[] {
  const out: string[] = [];
  for (const p of pickups) {
    const copy = pickupItem(p);
    // (none held, or the game cannot say now: nothing to swap)
    const n = items.held(copy) ?? 0;
    if (n <= 0) continue;
    if (!items.remove(copy, { count: n })) continue;
    void items.grant(offerItem(campaign, p.gives), { key: `pickup:${p.id}` });
    if (!flagsKept()) {
      // (no flags mod: remembered until the next load; the flags' client has said once that nothing is kept)
      takenUnkept.add(p.id);
      log.info(`pickups: ${p.id} taken: ${p.gives} given (${p.flag} is not kept: it lies there again after a load)`);
    } else {
      if (getFlag(`:${p.flag}`) === 0 && !setFlag(`:${p.flag}`, 1))
        log.warn(`pickups: ${p.id} taken with no playthrough to keep ${p.flag} in`);
      log.info(`pickups: ${p.id} taken: ${p.gives} given, ${p.flag} set`);
    }
    out.push(p.id);
  }
  return out;
}

/** Each pickup that `appears`: its lies flag as its flags have it. */
export function keepLies(pickups: readonly Pickup[]): void {
  for (const p of pickups) {
    const lies = liesFlag(p);
    if (!lies) continue;
    const want = getFlag(`:${p.appears}`) !== 0 && !taken(p) ? 1 : 0;
    if (getFlag(`:${lies}`) !== want) setFlag(`:${lies}`, want);
  }
}

/** A pickup at a game map's place should lie there now: Link in that map at that age, not taken, and there by its
 *  `appears` flag (if any). Taken is its flag set, or its copy in Link's pouch: the game's get event leaves the copy
 *  there and takes nothing back until it is over, and the flag is set only then (`swapTaken`); meanwhile the one that
 *  lay there is gone, and none is set in its place. */
export function liesNow(p: Pickup, map: string | null | undefined, age: string | null | undefined): boolean {
  if (!p.at || !atHere(p.at, map, age)) return false;
  if (taken(p)) return false;
  if ((items.held(pickupItem(p)) ?? 0) > 0) return false;
  return !p.appears || getFlag(`:${p.appears}`) !== 0;
}

/** The pickups that lie in a tier's mesh, for the items submod's `lieAs`: each copy's file and the tier it gives, for
 *  the tiers drawn by a mesh of the campaign's (a tier drawn by the game as a model of its own lies as that model). */
export function lyingAs(pickups: readonly Pickup[], campaign: readonly Item[]): { [file: string]: string } {
  const meshed = new Set(
    campaign.flatMap((it) => it.tiers.filter((t) => !t.model && (t.mesh ?? it.mesh)).map((t) => t.id)),
  );
  return Object.fromEntries(pickups.filter((p) => meshed.has(p.gives)).map((p) => [pickupItem(p), p.gives]));
}

/** The pickups set in the game's maps by this runtime: each one's spawned copy (its key), or the spawn asked. */
const placed = new Map<string, { key: string | null; map: string; asked: boolean }>();

/** One look: each pickup with `at` spawned where it should lie now and is not, taken away where it should not. */
export function keepPlaced(
  pickups: readonly Pickup[],
  map: string | null | undefined,
  age: string | null | undefined,
): void {
  for (const p of pickups) {
    if (!p.at) continue;
    const want = liesNow(p, map, age);
    const was = placed.get(p.id);
    // (spawned in another map, or gone with it: the game removed it with its map, or it was taken)
    const alive = was?.key ? list({ key: was.key }).length > 0 : false;
    if (was && !was.asked && (was.map !== map || !alive)) {
      if (alive && was.key) remove(was.key);
      placed.delete(p.id);
    }
    const now = placed.get(p.id);
    if (want && !now) {
      const [x, y, z] = p.at.position;
      const entry = { key: null as string | null, map: map ?? "", asked: true };
      placed.set(p.id, entry);
      // (on the navmesh near the data's spot: a height read in a run is a little above or under the ground)
      void onGround({ x, y, z })
        .then((at) => spawn({ type: pickupItem(p), position: at }))
        .then(
          (key) => {
            entry.key = key;
            entry.asked = false;
            if (key) log.info(`pickups: ${p.id} lies in ${p.at!.map} at ${p.at!.position.join(", ")}`);
            else placed.delete(p.id);
          },
          (e) => {
            placed.delete(p.id);
            log.warn(`pickups: ${p.id} not set in ${p.at!.map}: ${String(e)}`);
          },
        );
    } else if (!want && now && !now.asked && now.key) {
      remove(now.key);
      placed.delete(p.id);
    }
  }
}

export function startPickups(pickups: readonly Pickup[], campaign: readonly Item[] = []): void {
  if (!pickups.length) return;
  // (said once, with what it means here; the flags' client says the rest)
  if (!flagsKept()) {
    const waiting = pickups.filter((p) => p.appears).map((p) => p.id);
    log.info(
      `pickups: no flags mod: a pickup taken lies there again after a load${waiting.length ? `; ${waiting.join(", ")} appear${waiting.length === 1 ? "s" : ""} on a campaign flag, which nothing sets` : ""}`,
    );
  }
  let wait = 0;
  update.on((e) => {
    wait -= e.dt;
    if (wait > 0) return;
    wait = EVERY;
    const s = state();
    // (items.remove takes nothing in the get event itself: the copy is taken back once it is over)
    keepLies(pickups);
    if (s.mode !== "play" || s.loading) return;
    swapTaken(pickups, campaign);
    keepPlaced(pickups, s.map, s.age);
  });
}
