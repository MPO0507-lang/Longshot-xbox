// The maps' heavy actors at runtime. An actor placed with `heave` (a gauntlet of the game's: `Item_Gauntlet_Goron`) is
// one the game will not lift (the kids' rock over their hole: the game's small rock made 3.5 times its size), so Link
// lifts it the way he lifts the small one: one of those (GRIP), hidden, lies at its edge nearest him while he holds
// that gauntlet or a better one (GAUNTLETS, weakest first), and the game's own Pick Up, lift, carry and throw are the
// small rock's. The big one goes with it: over his head while he carries it (attached to his head), along with it once
// thrown (moved to it each frame), and taken away by the game's own delete when it breaks: its `gone` flag is then set
// as for any actor gone (maps/struck.ts). Put down, the big one stands where the small one was put.

import * as actors from "longshot/actors";
import { state, update } from "longshot/game";
import items from "longshot/items";
import * as log from "longshot/log";
import player from "longshot/player";

import { getFlag } from "../vendor/@longshot/campaign-lib@0.1.0/dist/flags/client.js";
import type { CampaignMap } from "../vendor/@longshot/campaign-lib@0.1.0/dist/maps/read.js";
import { placed } from "../vendor/@longshot/campaign-lib@0.1.0/dist/maps/places.js";
import { gameName } from "./runtime.ts";

/** The game's small liftable rock Link lifts a heavy actor by. */
export const GRIP = "Obj_LiftRock_A_01";
/** The game's gauntlets, weakest first: one needs it or one after it. */
export const GAUNTLETS = ["Item_Gauntlet_Goron", "Item_Gauntlet_Silver", "Item_Gauntlet_Gold"] as const;
/** How far from a heavy actor's middle its grip lies, along the ground, per unit of its scale (metres): the small
 *  rock's half width and a little, so the game's Pick Up shows at the big one's side. */
export const GRIP_REACH = 0.43;
/** How high over Link's head bone the big one is carried, per unit of its scale (metres). */
export const CARRY_HIGH = 0.46;
/** How high over the small one the big one flies once thrown, per unit of its scale (metres): clear of it. */
export const FLY_HIGH = 0.3;
/** How near its placement a heavy actor still counts as it (metres). */
const AT = 1.5;

/** A heavy placement: its map's game name, where it stands in the game, its file, its size, the gauntlet it needs,
 *  its `gone` flag. */
export type Heavy = {
  readonly map: string;
  readonly at: readonly [number, number, number];
  readonly actor: string;
  readonly scale: number;
  readonly needs: string;
  readonly gone: string | null;
};

/** The maps' placements with `heave`, where they are in the game. */
export function heavies(maps: readonly CampaignMap[]): Heavy[] {
  return maps.flatMap((m) =>
    m.layout.actors
      .filter((a) => a.heave)
      .map((a) => ({
        map: gameName(m.data.id),
        at: placed(m.data.id, a.position),
        actor: a.actor,
        scale: a.scale ? Math.max(a.scale[0], a.scale[2]) : 1,
        needs: a.heave!,
        gone: a.gone ?? null,
      })),
  );
}

/** Whether Link holds the gauntlet `needs` or a better one (a gauntlet the list lacks: that one alone). */
export function strongEnough(needs: string, held: (item: string) => number | null): boolean {
  const from = GAUNTLETS.indexOf(needs as (typeof GAUNTLETS)[number]);
  const ok = from < 0 ? [needs] : GAUNTLETS.slice(from);
  return ok.some((g) => (held(g) ?? 0) > 0);
}

/** Where the grip lies: at the big one's edge nearest Link, along the ground. */
export function gripAt(
  big: { x: number; y: number; z: number },
  link: { x: number; z: number },
  reach: number,
): { x: number; y: number; z: number } {
  const dx = link.x - big.x;
  const dz = link.z - big.z;
  const d = Math.hypot(dx, dz);
  if (d < 1e-3) return { x: big.x, y: big.y, z: big.z + reach };
  return { x: big.x + (dx / d) * reach, y: big.y, z: big.z + (dz / d) * reach };
}

/** The heavy placements of the game map `map` that are not gone, the nearest to Link first (along the ground). */
export function heaviesNear(
  list: readonly Heavy[],
  map: string | null,
  link: { x: number; z: number },
  gone: (flag: string) => boolean,
): Heavy[] {
  const d = (h: Heavy) => Math.hypot(h.at[0] - link.x, h.at[2] - link.z);
  return list.filter((h) => h.map === map && !(h.gone && gone(h.gone))).sort((a, b) => d(a) - d(b));
}

type Hold = "lying" | "carried" | "flying";

/** The heavy actors' runtime. */
export function startHeave(maps: readonly CampaignMap[]): void {
  const list = heavies(maps);
  if (!list.length) return;
  for (const h of list)
    log.info(`maps: ${h.actor} in ${h.map} lifted through the game's ${GRIP} with ${h.needs} or better`);
  // (the one heavy actor Link is near now, its actor in the map, its grip's key once spawned, how it is held)
  let cur: { h: Heavy; big: string; grip: string | null; asked: boolean; hold: Hold } | null = null;
  const drop = (why: string): void => {
    if (!cur) return;
    if (cur.grip) actors.remove(cur.grip);
    log.info(`maps: ${cur.h.actor}'s grip let go (${why})`);
    cur = null;
  };
  const find = (h: Heavy): string | null => {
    const at = { x: h.at[0], y: h.at[1], z: h.at[2] };
    return (
      actors
        .list({ near: { position: at, within: AT }, limit: 32 })
        .find((a) => a.file === h.actor && (a.scale?.x ?? 1) > 1.01)?.key ?? null
    );
  };
  actors.lifted.on((e) => {
    if (!cur || e.key !== cur.grip) return;
    const big = actors.list({ key: cur.big })[0];
    const link = actors.list({ type: "Player", limit: 1 })[0];
    if (!big || !link) return;
    const ok = actors.attach(big.actor, link.actor, {
      bone: "Head",
      offset: { x: 0, y: CARRY_HIGH * cur.h.scale, z: 0 },
      mode: "position",
    });
    cur.hold = "carried";
    log.info(`maps: ${cur.h.actor} lifted (${ok ? "over his head" : "not attached"})`);
  });
  actors.thrown.on((e) => {
    if (!cur || e.key !== cur.grip) return;
    const big = actors.list({ key: cur.big })[0];
    if (big) actors.detach(big.actor);
    cur.hold = "flying";
    log.info(`maps: ${cur.h.actor} thrown`);
  });
  actors.dropped.on((e) => {
    if (!cur || e.key !== cur.grip) return;
    const big = actors.list({ key: cur.big })[0];
    const grip = actors.list({ key: cur.grip })[0];
    if (big) {
      actors.detach(big.actor);
      if (grip?.position) actors.setPosition(big.actor, grip.position);
    }
    cur.hold = "lying";
    log.info(`maps: ${cur.h.actor} put down`);
  });
  actors.removed.on((e) => {
    if (!cur) return;
    if (e.key === cur.big) return drop("the big one gone");
    if (e.key !== cur.grip) return;
    // (the small one broke where it landed: the big one with it, by the game's own delete)
    const big = actors.list({ key: cur.big })[0];
    const thrown = cur.hold === "flying";
    cur.grip = null;
    cur.asked = false;
    if (thrown && big) {
      actors.detach(big.actor);
      actors.despawn(big.actor, { fade: false });
      log.info(`maps: ${cur.h.actor} broke where it landed`);
    }
  });
  update.on(() => {
    const s = state();
    // (a load takes the actors with their map; an event or a menu only pauses the game: the grip kept)
    if (s.loading) return drop("loading");
    if (s.mode !== "play") return;
    const link = player.state()?.position;
    if (!link) return;
    if (cur && cur.h.map !== s.map) drop("another map");
    // (the one he is nearest, of those still there: a map may hold several)
    const near = heaviesNear(list, s.map, link, (flag) => getFlag(`:${flag}`) !== 0);
    if (cur && cur.hold === "lying" && near.length > 1 && near[0] !== cur.h && find(near[0]))
      drop("another one nearer");
    if (!cur) {
      for (const h of near) {
        const big = find(h);
        if (!big) continue;
        cur = { h, big, grip: null, asked: false, hold: "lying" };
        break;
      }
      if (!cur) return;
    }
    const big = actors.list({ key: cur.big })[0];
    if (!big?.position) return drop("the big one not found");
    if (!strongEnough(cur.h.needs, (i) => items.held(i))) {
      if (cur.grip && cur.hold === "lying") {
        actors.remove(cur.grip);
        cur.grip = null;
        cur.asked = false;
      }
      return;
    }
    if (!cur.grip) {
      if (cur.asked) return;
      cur.asked = true;
      const c = cur;
      void actors.spawn({ type: GRIP, position: gripAt(big.position, link, GRIP_REACH * c.h.scale) }).then(
        (key) => {
          if (cur === c && key) c.grip = key;
          else if (key) actors.remove(key);
          if (!key && cur === c) log.warn(`maps: the game made no ${GRIP} for ${c.h.actor}`);
        },
        (e: unknown) => log.warn(`maps: ${GRIP} for ${c.h.actor} not made: ${String(e)}`),
      );
      return;
    }
    const grip = actors.list({ key: cur.grip })[0];
    if (!grip) return;
    // (hidden each frame: the game's own events may show it again)
    if (grip.visible !== false) actors.setVisible(grip.actor, false);
    if (cur.hold === "lying") {
      const want = gripAt(big.position, link, GRIP_REACH * cur.h.scale);
      if (grip.position && Math.hypot(grip.position.x - want.x, grip.position.z - want.z) > 0.05)
        actors.setPosition(grip.actor, want);
    } else if (cur.hold === "flying" && grip.position) {
      actors.setPosition(big.actor, {
        x: grip.position.x,
        y: grip.position.y + FLY_HIGH * cur.h.scale,
        z: grip.position.z,
      });
    }
  });
}
