// Items from an amiibo: a figure the player holds to the reader (the game's Insert menu, a controller's scan) gives the
// first tier of the item whose `amiibo` lists its character (data/items/<id>/item.json, game/mods/campaign-items/docs/item.md), once a
// playthrough (the grant's key: a second tap, or another of its figures, is told it is known). Longshot's
// `items.amiibo` tells each tap, whether or not the game asks for a tag then.

import items, { amiibo } from "longshot/items";
import * as log from "longshot/log";

import { own } from "../vendor/@longshot/campaign-lib@0.1.0/dist/items/catalog.js";
import type { Figure, Item } from "../vendor/@longshot/campaign-lib@0.1.0/dist/items/item.js";

/** The item a figure gives, by its head (the tag's first 8 hex digits: its character is the first 4). */
export function givenBy(all: readonly Item[], head: string): { item: Item; figure: Figure } | undefined {
  const character = head.slice(0, 4).toLowerCase();
  for (const item of all) {
    const figure = item.amiibo.find((f) => f.character === character);
    if (figure) return { item, figure };
  }
  return undefined;
}

/** The grant's key: one gift an item, a playthrough. */
export const amiiboKey = (it: Item): string => `amiibo-${it.id}`;

/** Listens for the figures held to the reader, when an item lists any. */
export function startAmiibo(all: readonly Item[]): void {
  if (!all.some((it) => it.amiibo.length)) return;
  amiibo.on((e) => {
    const got = givenBy(all, e.head);
    if (!got) return;
    log.info(`items: ${got.figure.name}'s figure (${e.id}) gives ${got.item.id}`);
    void items.grant(own(got.item.tiers[0]), { key: amiiboKey(got.item) }).then((r) => {
      if (r !== "given") log.info(`items: ${got.item.id} from a figure: ${r}`);
    });
  });
}
