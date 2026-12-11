// The maps' eye switches at runtime: an actor placed with `eye` (the game's eye switch, `Obj_EyeSwitch_A_02`) sets its
// flag when a shot hits it, as the game's own eyes open a door or drop a ladder. The game's eyes tell their dungeon
// room's logic module (each room's own, written in its map), which a map of the campaign has none of; but the eye itself
// still takes the hit and shuts, its animation then an "On" state (`OnWait`; open, it plays another). So each eye of
// the map shown whose flag is unset is read every few frames, and its turning on is the hit. The shot in flight is no
// actor of its own (the slingshot's seed actor, `Shootable_DekuSeed`, is the one in Link's hand: played, it stays there),
// so the shot an eye was hit with is the one Link drew last (SHOT_FILES: the ammunition actor the game makes as he
// readies the slingshot or the bow); `by` names the one shot an eye takes, another is said in the log and sets nothing
// (the game's eye shuts all the same). The flag is the campaign's (state/flags.ts), kept in the game's flag of that name
// by struck.ts, so a placement's `presence` follows it.

import actors from "longshot/actors";
import { state, update } from "longshot/game";
import * as log from "longshot/log";
import type { Actor } from "longshot";

import { nothingKept } from "./kept.ts";
import { getFlag, setFlag } from "../vendor/@longshot/campaign-lib@0.1.0/dist/flags/client.js";
import type { Shot, Vec3 } from "../vendor/@longshot/campaign-lib@0.1.0/dist/maps/map.js";
import type { CampaignMap } from "../vendor/@longshot/campaign-lib@0.1.0/dist/maps/read.js";
import { placed } from "../vendor/@longshot/campaign-lib@0.1.0/dist/maps/places.js";
import { yawIn } from "./placing.ts";
import { gameName } from "./runtime.ts";

/** The ammunition actors the game makes as Link readies a shot, by file (or type): the slingshot's
 *  (`Weapon_Range_SlingShot`'s ShootableActor) and the bow's (`Weapon_Range_Bow`'s), and the fire a fire arrow
 *  carries (`Obj_Arrow_Fire`). */
export const SHOT_FILES: { readonly [file: string]: Shot } = {
  Shootable_DekuSeed: "seed",
  NormalArrow: "arrow",
  Obj_Arrow_Fire: "fire",
};
/** How far before its placement the eye's face stands (metres, along its arrow): its target shape's centre. */
export const EYE_FRONT = 0.22;
/** How near its face the game's eye actor is looked for (metres). */
const EYE_NEAR = 1.5;
/** Frames between two reads of the eyes. */
const EVERY = 6;

/** An eye of the maps, where it is in the game: its map's game name, its face's centre, its flag and the shot it
 *  takes. */
export type Eye = {
  readonly map: string;
  readonly at: Vec3;
  readonly actor: string;
  readonly flag: string;
  readonly by?: Shot;
};

/** The maps' eyes (`eye`), where their faces are in the game: before the placement along its arrow (its turn about
 *  the up axis). */
export function eyesOf(maps: readonly CampaignMap[]): Eye[] {
  return maps.flatMap((m) =>
    m.layout.actors
      .filter((a) => a.eye)
      .map((a) => {
        // (its heading in the game: its own and its map's turn, a joined map turned with its seam)
        const yaw = yawIn(m.data.id, a.rotate);
        const p = placed(m.data.id, a.position);
        const at: Vec3 = [p[0] + Math.sin(yaw) * EYE_FRONT, p[1], p[2] + Math.cos(yaw) * EYE_FRONT];
        return {
          map: gameName(m.data.id),
          at,
          actor: a.actor,
          flag: a.eye!.flag,
          ...(a.eye!.by ? { by: a.eye!.by } : {}),
        };
      }),
  );
}

/** The shot an actor is, by its file or its type: null for any other. */
export function shotOf(file: string, type: string): Shot | null {
  return SHOT_FILES[file] ?? SHOT_FILES[type] ?? null;
}

/** Whether an eye taking `by` takes this shot: any, left out; an arrow, a fire arrow too (it is one). */
export function takes(by: Shot | undefined, shot: Shot): boolean {
  return by === undefined || by === shot || (by === "arrow" && shot === "fire");
}

/** Whether an eye's animation slots say it is on (shut by a hit): a state named On... in one of them. */
export function eyeOn(slots: readonly { readonly name: string | null }[] | null): boolean {
  return !!slots?.some((x) => x.name !== null && /^On/.test(x.name));
}

/** The eyes' runtime. */
export function startEyes(maps: readonly CampaignMap[]): void {
  const eyes = eyesOf(maps);
  if (!eyes.length) return;
  for (const e of eyes)
    log.info(
      `maps: an eye in ${e.map} at ${e.at.map((v) => v.toFixed(2)).join(",")}: ${e.flag} set once ${e.by ? `a ${e.by}` : "a shot"} hits it`,
    );
  // (the shot Link readied last: the ammunition actor the game made for it)
  let drawn: { shot: Shot; file: string } | null = null;
  actors.spawned.on((e) => {
    const shot = shotOf(e.file, e.type);
    if (shot) drawn = { shot, file: e.file || e.type };
  });
  // (each eye's game actor once found, and whether it was on at the last read: a hit is its turning on)
  const found = new Map<Eye, { actor: Actor; on: boolean }>();
  let n = 0,
    map: string | null = null;
  update.on(() => {
    if (++n % EVERY) return;
    const now = state().map;
    if (now !== map) {
      map = now;
      found.clear();
    }
    for (const e of eyes) {
      if (e.map !== map || getFlag(`:${e.flag}`) !== 0) continue;
      let f = found.get(e);
      if (!f || !actors.alive(f.actor)) {
        // (only the actors at its face are listed: an eye not there yet, by its presence, is looked for at each read)
        const near = actors
          .list({ near: { position: { x: e.at[0], y: e.at[1], z: e.at[2] }, within: EYE_NEAR }, limit: 32 })
          .find((a) => a.file === e.actor);
        if (!near) continue;
        f = { actor: near.actor, on: eyeOn(actors.animation(near.actor)) };
        found.set(e, f);
        continue;
      }
      const on = eyeOn(actors.animation(f.actor));
      if (on && !f.on) {
        const d: { shot: Shot; file: string } | null = drawn;
        if (d && !takes(e.by, d.shot))
          log.info(`maps: ${d.file} (a ${d.shot}) hit the eye of ${e.flag}, which takes a ${e.by}: nothing set`);
        else {
          if (!setFlag(`:${e.flag}`, 1) && !nothingKept())
            log.warn(`maps: the eye of ${e.flag} hit with no playthrough to keep it in`);
          log.info(`maps: ${d ? `${d.file} (a ${d.shot})` : "a shot"} hit the eye: ${e.flag} set`);
        }
      }
      f.on = on;
    }
  });
}
