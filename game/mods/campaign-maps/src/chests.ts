// The campaign's chests kept opened at runtime (a stopgap, REVISIT.md; shared/chests.ts says why and which): while
// Link is near a chest of the campaign's maps that is not opened yet, its animation is read a few times a second, and
// the game's own opening of it (a state of its animation set named with "Open": FrontOpenSmall, Open_Front_Small,
// OpenWait) sets the campaign's flag of it. The map places by that flag the game's chest or its opened copy (content:
// their Presence), so the next visit shows it opened and it gives nothing again. A chest there by a flag of its own
// (the mine's eye chest) is placed by that one only: once it is opened, it is taken away as its map is entered (behind
// the held loading screen), its opened copy being there already.

import type { ActorInfo, MapHold } from "longshot";
import actors from "longshot/actors";
import { holdMap, mapLoaded, mapLoading, state, update } from "longshot/game";
import items from "longshot/items";
import * as log from "longshot/log";

import { getFlag, setFlag } from "../vendor/@longshot/campaign-lib@0.1.0/dist/flags/client.js";
import { type Chest, chestsOf } from "../vendor/@longshot/campaign-lib@0.1.0/dist/maps/chests.js";
import { placed } from "../vendor/@longshot/campaign-lib@0.1.0/dist/maps/places.js";
import type { CampaignMap } from "../vendor/@longshot/campaign-lib@0.1.0/dist/maps/read.js";
import { gameName } from "./runtime.ts";

/** How near (m) a chest's actor is looked for at its place. */
const AT = 1.0;
/** How near (m) Link is for a chest's animation to be read. */
const NEAR = 6;
/** How often (s) the animations of the chests near Link are read. */
const EVERY = 0.2;

type Here = Chest & { readonly game: string; readonly at: { x: number; y: number; z: number } };

/** Whether an animation state is the chest's opening or its opened wait. */
export const opening = (name: string | null): boolean => name !== null && /open/i.test(name);

export function startChests(maps: readonly CampaignMap[]): void {
  const chests: Here[] = chestsOf(maps).map((c) => {
    const [x, y, z] = placed(c.map, c.position);
    return { ...c, game: gameName(c.map), at: { x, y, z } };
  });
  if (!chests.length) return;
  const isOpened = (c: Here): boolean => getFlag(`:${c.flag}`) === 1;
  const find = (c: Here): ActorInfo | undefined =>
    actors.list({ near: { position: c.at, within: AT }, limit: 32 }).find((a) => a.file === c.actor);
  // (this visit: the chests whose opening was seen; a chest of its own flag opened before, taken away)
  const seen = new Set<Here>();
  const takeAway = (c: Here): void => {
    const a = find(c);
    if (a && actors.despawn(a.actor, { fade: false }))
      log.info(`maps: chest ${c.flag} in ${c.map} opened before: the game's taken away (its opened copy there)`);
  };
  const hereNow = (map: string | null | undefined): Here[] => chests.filter((c) => c.game === map);

  mapLoading.on(() => seen.clear());
  mapLoaded.on((e) => {
    const open = hereNow(e.map).filter((c) => c.own && isOpened(c));
    if (!open.length) return;
    let h: MapHold | null = null;
    try {
      h = holdMap();
    } catch (err) {
      log.warn(`maps: the loading screen not held for the opened chests: ${String(err)}`);
    }
    for (const c of open) takeAway(c);
    h?.release();
  });

  // (what reached Link near a chest not opened: said, to tell the chest's opening from the game's item-get in a run)
  items.granted.on((e) => {
    const me = state()?.map;
    const p = actors.list({ type: "Player", limit: 1 })[0]?.position;
    if (!p) return;
    for (const c of hereNow(me)) {
      if (!isOpened(c) && Math.hypot(p.x - c.at.x, p.z - c.at.z) < 3)
        log.info(`maps: ${e.item} reached Link at chest ${c.flag} (${c.map})`);
    }
  });

  let wait = EVERY;
  update.on((e) => {
    wait -= e.dt;
    if (wait > 0) return;
    wait = EVERY;
    const here = hereNow(state()?.map);
    if (!here.length) return;
    const p = actors.list({ type: "Player", limit: 1 })[0]?.position;
    for (const c of here) {
      if (isOpened(c)) {
        // (one of its own flag listed after the load: taken away at the next look; the opened copy is the map's)
        if (c.own && !seen.has(c)) takeAway(c);
        continue;
      }
      if (!p || Math.hypot(p.x - c.at.x, p.y - c.at.y, p.z - c.at.z) > NEAR) continue;
      const a = find(c);
      const slots = a ? actors.animation(a.actor) : null;
      const now = slots?.find((s) => opening(s.name))?.name;
      // (kept only with a playthrough to keep it in; without one it is looked at again, and nothing is said)
      if (now && setFlag(`:${c.flag}`, 1)) {
        seen.add(c);
        log.info(`maps: chest ${c.flag} in ${c.map} opened (${now}): kept opened`);
      }
    }
  });
  for (const c of chests)
    log.info(
      `maps: chest kept opened by the campaign's flags: ${c.actor}=${c.flag} at ${c.at.x.toFixed(2)},${c.at.y.toFixed(2)},${c.at.z.toFixed(2)} in ${c.game}${c.own ? " (there by its own flag)" : ""}`,
    );
}
