// The maps' names in the game, and which campaign map Link is in: the maps submod makes the maps (its content part),
// so their game names are its own, `M<word of system/campaign-maps>_<GameId>` (a group of joined maps: its first
// map's GameId). Any mod that places something in a campaign map, or asks where Link is, works them out here, from
// the same places (places.ts: `setPlaces` once it has read the maps); `campaignMap` and `inMap` tell a data map name
// of the campaign's from the game's and match it to the map Link is in.

import { word } from "../data/names.ts";
import { gameId, memberAt, placeOf } from "./places.ts";
import type { CampaignMap } from "./read.ts";
import { MODS } from "../data/mods.ts";

/** The maps submod: its id names the maps' game names and the flags its maps' actors are there by
 *  (`system/campaign-maps:<Flag>` from another mod's content). */
export const MAPS_MOD = MODS.maps;

/** A campaign map's name in the game: its group's, when it is joined to others (places.ts). */
export const mapGameName = (id: string): string => `${word(MAPS_MOD)}_${placeOf(id).game}`;

/** The game's name of a campaign map that is its group's first (or joined to none): the maps' rule with no place read
 *  (`mapGameName` asks the places, which only a mod that read the maps has). The start's map is always its group's
 *  first: the maps mod lays that group out from it. */
export const firstMapGameName = (id: string): string => `${word(MAPS_MOD)}_${gameId(id)}`;

/** The campaign map Link is in: the one of the game map `map` (`state().map`) whose ground holds `at`, its group's
 *  first where none does or `at` is not known; undefined in a map of the game's own. */
export function whereIs(maps: readonly CampaignMap[], map: string | null | undefined, at?: { x: number; z: number } | null): string | undefined {
  if (!map) return undefined;
  const group = maps.filter((m) => mapGameName(m.data.id) === map);
  if (!group.length) return undefined;
  const first = placeOf(group[0].data.id).members[0];
  return (group.length > 1 && at ? memberAt(group, at) : null) ?? first;
}

/** Whether a map named in the data (an NPC's day, an arena) is one of the campaign's own (data/maps, its id lower case:
 *  `emberfall`), not the game's (`KakarikoVillage`). */
export const campaignMap = (map: string): boolean => /^[a-z]/.test(map);

/** Whether the game's map name (`state().map`) is the data's map: a game map (`KakarikoVillage`, or the game's
 *  `KakarikoVillage_Child`), or one of the campaign's (`emberfall`: the game's `M2af290fe_Emberfall`, its
 *  `mapGameName`). */
export const inMap = (game: string | null, map: string): boolean =>
  game !== null && (campaignMap(map) ? game === mapGameName(map) : game === map || game.startsWith(`${map}_`));
