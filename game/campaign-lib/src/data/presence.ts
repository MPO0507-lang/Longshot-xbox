// The reader of a `presence` (`{ flag, not? }`) and what names a game placement kept by one; no game module, so a
// content module reads it too. Kept at run time by ./keep-presence.ts (why, and how).

import { At, FLAG, type Json, object, text } from "./read.ts";

/** A flag a placement is there by (`{ flag, not? }`, as Longshot's content.map `presence` writes it): there while the
 *  flag is set, or with `not` while it is clear. */
export type Presence = { readonly flag: string; readonly not?: boolean };

/** A `presence` read: `flag` a campaign flag (`:id`) or a game flag by its name, `not` true or left out. */
export function readPresence(v: Json | undefined, at: At): Presence {
  const o = object(v, at, ["flag", "not"]);
  const flag = text(o.flag ?? at.field("flag").fail("wants the flag it is there by (\":id\" the campaign's, else the game's by its name)"), at.field("flag"), { pattern: FLAG });
  if (o.not !== undefined && typeof o.not !== "boolean") at.field("not").fail("wants true or false");
  return o.not === true ? { flag, not: true } : { flag };
}

/** One game placement kept there only under a flag. */
export type Kept = {
  /** The game map it is in, as `state().map` names it (`KokiriForest_Child`), or without its age (`KokiriForest`):
   *  then in each of the map's versions whose placements have it. */
  readonly map: string;
  /** Its placement id: 16 hex digits, `0x` before them or not. */
  readonly placement: string;
  /** What it is, for the log (`pickups: forest-chest`). */
  readonly what: string;
  /** Whether it is there now; null while that is not known yet (the playthrough's flags not read). */
  readonly there: () => boolean | null;
};

/** A placement id as `read.placements` gives it: 16 lower-case hex digits, no `0x`. */
export const placementId = (id: string): string => id.replace(/^0x/i, "").toLowerCase().padStart(16, "0");

/** Whether the map Link is in (`state().map`) is `want`: the same name, or that name with an age or variant after it. */
export const inGameMap = (map: string | null | undefined, want: string): boolean => !!map && (map === want || map.startsWith(`${want}_`));
