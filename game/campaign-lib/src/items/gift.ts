// What a step, a battle or a seek gives (an item, by a tier's id or the game's name, and rupees), as the campaign's
// data writes it: one reader for every system that gives.

import { GAME_NAME, ID, type At, type Json, number, object, optional, text } from "../data/read.ts";

/** What a step gives: an item (`count`) or rupees. */
export type Gift = { readonly item?: string; readonly count: number; readonly rupees: number };

export function itemName(v: Json, at: At): string {
  const s = text(v, at);
  if (!ID.test(s) && !GAME_NAME.test(s)) at.fail(`"${s}" is neither a tier of the campaign's nor an item of the game's`);
  return s;
}

export function readGift(v: Json, at: At): Gift {
  const o = object(v, at, ["item", "count", "rupees"]);
  const item = optional(o, "item", at, itemName);
  const rupees = optional(o, "rupees", at, (x, a) => number(x, a, { min: 1, max: 999, whole: true })) ?? 0;
  if (item === undefined && rupees === 0) at.fail("gives nothing: wants an item, rupees or both");
  return { ...(item !== undefined ? { item } : {}), count: optional(o, "count", at, (x, a) => number(x, a, { min: 1, max: 99, whole: true })) ?? 1, rupees };
}
