// The campaign's chests kept opened (a stopgap, REVISIT.md): a chest of the game's placed in a campaign map with its
// saved done flag (`flag = 1`) shows closed again once its map is entered again, and gives its item again (played
// 2026-12-08: the game never sets that flag in a mod's map). So each such chest has a flag of the campaign's, set once
// it is opened (the maps runtime: maps/chests.ts), and the map places by it (Presence) either the game's chest (while
// it is not set) or the game's chest already opened (once it is): a copy of the game's actor whose `IsOpened` starts
// true, at the same place. A chest there by a flag of its own already (the mine's eye chest, once the eye is shot)
// keeps that one, and the runtime takes it away once it is opened. Pure: the content module declares the flags, the
// opened copies and their places, the runtime reads the same list.

import { word } from "../data/names.ts";
import type { Vec3 } from "./map.ts";
import { MAPS_MOD } from "./names.ts";
import type { CampaignMap } from "./read.ts";

/** The game's chests: their actors' names (Obj_TBox_A_01, the lens chest Obj_TBox_GlassTruth_A_01, ...). */
export const CHEST = /^Obj_TBox_/;

/** A chest of a campaign map kept opened: its map, its index in the layout's actors, its game actor, where it stands
 *  in its map (the layout's, not yet moved to its place), the campaign flag set once it is opened, the id of the opened
 *  copy of its actor, and whether it is there by a flag of its own (`presence`: then the runtime takes it away). */
export type Chest = {
  readonly map: string;
  readonly index: number;
  readonly actor: string;
  readonly position: Vec3;
  readonly flag: string;
  readonly opened: string;
  readonly own: boolean;
};

/** FNV-1a 32 of a text, 8 hex digits. */
function fnv(s: string): string {
  let h = 0x811c9dc5;
  for (let i = 0; i < s.length; i += 1) h = Math.imul(h ^ s.charCodeAt(i), 0x01000193) >>> 0;
  return h.toString(16).padStart(8, "0");
}

/** A chest's flag: `Opened` and 8 hex digits of its map and its place (to the centimetre), so a chest keeps its flag
 *  while other actors are added to its map or taken out; moved, it is a new chest. */
export const chestFlag = (map: string, at: Vec3): string => `Opened${fnv(`${map}@${at.map((v) => Math.round(v * 100)).join(",")}`)}`;

/** The id of the opened copy of a chest actor (content.actor's `id`): `Opened` and its actor's place in `kinds`. */
const openedId = (k: number): string => `OpenedChest${k + 1}`;

/** The chest actors used, each once, in the maps' order. */
export function chestKinds(maps: readonly CampaignMap[]): string[] {
  return [...new Set(chestsOf(maps).map((c) => c.actor))];
}

/** Every chest of the maps with a saved done flag (`flag`): the ones kept opened. */
export function chestsOf(maps: readonly CampaignMap[]): Chest[] {
  const kinds: string[] = [];
  const out: Chest[] = [];
  for (const m of maps) {
    m.layout.actors.forEach((a, index) => {
      if (!a.flag || !CHEST.test(a.actor)) return;
      if (!kinds.includes(a.actor)) kinds.push(a.actor);
      out.push({ map: m.data.id, index, actor: a.actor, position: a.position, flag: chestFlag(m.data.id, a.position), opened: openedId(kinds.indexOf(a.actor)), own: a.presence !== undefined });
    });
  }
  return out;
}

/** The game name of a content actor of the maps submod copied from `from`: its kind's prefix (`Obj`), the submod's
 *  word, its id (content.actor's naming: `Obj_M2af290fe_OpenedChest1`). */
export const openedGameName = (from: string, id: string): string => `${from.split("_")[0]}_${word(MAPS_MOD)}_${id}`;

/** The opened copy's change: the chest's blackboard `IsOpened` (the first of its bool table's, the game's
 *  TreasureBox table that Obj_TBox_A_01's and the lens chest's inherit) starting true. */
export const OPENED_COMPONENTS = { Blackboard: { "BlackboardParamTables/0/BlackboardParamBoolArray/0/InitVal": true } } as const;
