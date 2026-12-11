// The items system's content part: every tier of every `data/items/<id>/item.json` made an item of the game, at the game's
// start (the campaign's content module runs it). What it made is told back by id, for the tests.

import { has } from "longshot";
import { changeActor, item, model, text } from "longshot/content";

import { HIDDEN, gameId } from "../vendor/@longshot/campaign-lib@0.1.0/dist/items/catalog.js";
import type { Item, Tier } from "../vendor/@longshot/campaign-lib@0.1.0/dist/items/item.js";

export { readItems } from "../vendor/@longshot/campaign-lib@0.1.0/dist/items/catalog.js";

/** Every tier made an item: `{ "<tier id>": "<its game name>" }`. */
export function declareItems(items: readonly Item[]): { readonly [tier: string]: string } {
  const made: { [tier: string]: string } = {};
  for (const it of items) {
    for (const tier of it.tiers) {
      // (a tier that is the game's own item makes none: the game's is given)
      if (tier.game !== undefined) {
        made[tier.id] = tier.game;
        continue;
      }
      if (tier.takes !== undefined) {
        made[tier.id] = takeOver(tier.takes, tier);
        continue;
      }
      made[tier.id] = item({
        id: gameId(tier.id),
        from: it.from,
        name: tier.name,
        ...(tier.description ? { description: tier.description } : {}),
        ...(tier.getMessage ? { getMessage: tier.getMessage } : {}),
        ...(tier.icon ? { icon: tier.icon } : {}),
        ...(it.slot === "shared" ? { slot: { with: it.from } } : {}),
        // (a place of its own in the item selector, where the game has them: the tier's game name its slot's id)
        ...(it.slot === "own" && has("content.item.independentSlot") ? { slot: { id: gameId(tier.id) } } : {}),
        ...(tier.model ? { model: gameModel(tier.id, tier.model) } : {}),
        ...(!tier.model && (tier.mesh ?? it.mesh) ? { params: HIDDEN } : {}),
      });
    }
  }
  return made;
}

/** A tier's look made a game model (its `model`): the model's game name. */
function gameModel(tier: string, m: NonNullable<Tier["model"]>): string {
  return model({
    id: gameId(tier),
    gltf: m.gltf,
    from: m.from,
    ...(m.wears ? { wears: m.wears } : {}),
    ...(Object.keys(m.skin).length ? { skin: m.skin } : {}),
  });
}

/** The pause menu's and the get box's texts of every item, the game's file. */
const POUCH = "ActorMsg/PouchContent.msbt";
const GUIDE = "LayoutMsg/ActionGuide_00.msbt";

/** A tier that takes over one of the game's items: what its file states, and only that, changed while the campaign is
 *  played. The game's actor (its icon, its look made a game model), its texts on the game's own labels (`name` on
 *  `<actor>_Name`, `description` on `_Caption` and `_GetCaption`, `getMessage` on `_GetMessage`: as `item()` writes an
 *  item's), its equip card's (the action guide's `Msg_` of its `guide`, and its `Title_` when it states a name). A
 *  stated `name` is also its get box's line when no `getMessage` is given (as a new item's: the box says the new name,
 *  never the old one). A field it leaves out keeps the game's: a tier for a new icon alone renames nothing. Its enum,
 *  slot, use and get demo stay the game's. */
function takeOver(actor: string, tier: Tier): string {
  const look = tier.model ? gameModel(tier.id, tier.model) : undefined;
  if (look || tier.icon)
    changeActor({ actor, ...(look ? { model: look } : {}), ...(tier.icon ? { icon: tier.icon } : {}) });
  if (!tier.unnamed) text({ file: POUCH, label: `${actor}_Name`, text: tier.name });
  if (tier.description) {
    text({ file: POUCH, label: `${actor}_Caption`, text: tier.description });
    text({ file: POUCH, label: `${actor}_GetCaption`, text: tier.description });
  }
  // (the get box: its own line, else the new name; a tier that states neither keeps the game's line)
  const got = tier.getMessage ?? (tier.unnamed ? undefined : tier.name);
  if (got) text({ file: POUCH, label: `${actor}_GetMessage`, text: got });
  if (tier.guide) {
    if (!tier.unnamed) text({ file: GUIDE, label: `Title_${tier.guide.name}`, text: tier.name });
    text({ file: GUIDE, label: `Msg_${tier.guide.name}`, text: tier.guide.text });
  }
  return actor;
}
