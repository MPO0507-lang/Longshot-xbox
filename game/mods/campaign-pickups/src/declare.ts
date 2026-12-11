// The pickups' content part: each pickup a copy of the game's piece of heart (lying on the ground, the game's Take, its
// item-get event) with the given item's model, pouch entry and get animations, and the campaign's texts (the get box
// reads them by the copy's name). Taken, the copy is in the pouch: the runtime gives the real item for it.

import { item, model } from "longshot/content";

import { HIDDEN, gameId, gameItemOf } from "../vendor/@longshot/campaign-lib@0.1.0/dist/items/catalog.js";
import type { Item, Tier } from "../vendor/@longshot/campaign-lib@0.1.0/dist/items/item.js";
import {
  type Pickup,
  type TakenPickup,
  takenCopied,
} from "../vendor/@longshot/campaign-lib@0.1.0/dist/pickups/pickup.js";

/** What a copy of the piece of heart is made of: a pickup lying in a map, or one of the game's taken whose gift has
 *  the campaign's words (`takenCopied`). */
export type Copy = Pick<Pickup, "id" | "gives" | "name" | "getMessage" | "description">;

/** A taken pickup's copy, when it is given through one (`takenCopied`); null when it gives the item itself or nothing. */
export function copyOfTaken(t: TakenPickup): Copy | null {
  if (!takenCopied(t)) return null;
  return {
    id: t.id,
    gives: t.gives!,
    name: t.name!,
    getMessage: t.getMessage!,
    ...(t.description !== undefined ? { description: t.description } : {}),
  };
}

/** What is off with no items mod in the game, as the log says it once (content and entry alike). */
export const TIERS = "a pickup that gives a campaign tier, and a tier's look on one lying";

/** The piece of heart: what a pickup lies there and is taken as. */
export const LYING = "Obj_Heart_Piece";

/** What `declarePickups` takes of the campaign's items, for the pickups that give a tier: `tiers`, each tier's game
 *  item (the game's own item it is or takes over, else the one its item is built on: the game copies no mod's item);
 *  `meshed`, the tiers drawn by a mesh of the campaign's over the game's model; `models`, the tiers drawn by the game
 *  as a model of their own. */
export function tiersOf(items: readonly Item[]): {
  tiers: { [tier: string]: string };
  meshed: Set<string>;
  models: { [tier: string]: NonNullable<Tier["model"]> };
} {
  const all = items.flatMap((it) => it.tiers.map((t) => ({ it, t })));
  return {
    tiers: Object.fromEntries(all.map(({ it, t }) => [t.id, gameItemOf(t) ?? it.from])),
    meshed: new Set(all.filter(({ it, t }) => !t.model && (t.mesh ?? it.mesh)).map(({ t }) => t.id)),
    models: Object.fromEntries(all.flatMap(({ t }) => (t.model ? [[t.id, t.model] as const] : []))),
  };
}

/** `tiers`: for each campaign tier, the game's item it is built on (its `from`, or its own `game`), for a pickup that
 *  gives one: the copy's model, pouch entry and get animations are that item's (the game copies no mod's item; a tier's
 *  `mesh` is drawn over it, game/mods/campaign-items/src/look.ts). */
/** `models`: each tier drawn by the game as its own model (its `model`): the copy is drawn in that model, made again
 *  here for it (a model made by the items submod is that mod's, not this one's). */
export function declarePickups(
  pickups: readonly Copy[],
  tiers: { readonly [tier: string]: string } = {},
  meshed: ReadonlySet<string> = new Set(),
  models: { readonly [tier: string]: NonNullable<Tier["model"]> } = {},
): { [id: string]: string } {
  const made: { [id: string]: string } = {};
  for (const p of pickups) {
    const own = models[p.gives];
    if (own) {
      // (the item's own model, the piece of heart's animations kept: the tier's game item is a key item's, with none)
      const look = model({
        id: gameId(p.id),
        gltf: own.gltf,
        from: own.from,
        ...(own.wears ? { wears: own.wears } : {}),
        ...(Object.keys(own.skin).length ? { skin: own.skin } : {}),
      });
      made[p.id] = item({
        id: gameId(p.id),
        from: LYING,
        name: p.name,
        getMessage: p.getMessage,
        ...(p.description !== undefined ? { description: p.description } : {}),
        model: look,
        add: ["PouchContentRef"].map((ref) => ({ ref, from: tiers[p.gives] ?? p.gives })),
      });
      continue;
    }
    // (the item's own animations hold its model up in Link's hands; the piece of heart's would hold it away)
    const gives = tiers[p.gives] ?? p.gives;
    const from = (ref: string) => ({ ref, from: gives });
    made[p.id] = item({
      id: gameId(p.id),
      from: LYING,
      name: p.name,
      getMessage: p.getMessage,
      ...(p.description !== undefined ? { description: p.description } : {}),
      // (a tier drawn by its mesh: the piece of heart's own model kept, shrunk to nothing as the tier's item is, its
      // mesh drawn over it (game/mods/campaign-items/src/look.ts); a key item, a spiritual stone, has no animations of its own (no ASInfo, a
      // dummy AS): the piece of heart's kept)
      ...(meshed.has(p.gives) ? { params: HIDDEN } : {}),
      add: (meshed.has(p.gives)
        ? ["PouchContentRef"]
        : p.gives in tiers
          ? ["PouchContentRef", "ModelInfoRef"]
          : ["PouchContentRef", "ModelInfoRef", "ASInfoRef", "ASRef", "AnimationRef"]
      ).map(from),
    });
  }
  return made;
}
