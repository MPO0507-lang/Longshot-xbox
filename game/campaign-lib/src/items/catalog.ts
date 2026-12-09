// The items system's catalog: the campaign's data/items read through the data API, for the content part (which makes
// the tiers items of the game) and the runtime (upgrades, the debug page). Nothing here needs a stage of its own.

import files from "../data/files.ts";

import { assetFiles, dataDir, parsed } from "../data/read.ts";
import { type Item, type Tier, checkCatalog, readItemFile } from "./item.ts";
import { MODS } from "../data/mods.ts";

/** The folder of the campaign's items, in its data folder (`dataDir(ITEMS)` reads it). */
export const ITEMS = "items";

/** The campaign's items, read and checked (a broken file throws its DataError: the content is not added). `read` gives
 *  a file's text: `files.textSync` in the content stage. */
export function readItems(read: (file: string) => string = files.textSync): Item[] {
  return checked(itemFiles().map((file) => ({ file, item: readItemFile(file, parsed(file, read(file))) })));
}

const itemFiles = (): string[] => assetFiles(files.list, dataDir(ITEMS), "item");

/** Every file an item names, in its folder: its meshes, icons, models and their textures, its effects' pictures and
 *  models, its show's sound, its shots' mesh and ice rig. */
export function namedFiles(it: Item): string[] {
  const named = [
    it.mesh,
    it.shown,
    ...it.tiers.flatMap((t) => [
      ...(typeof t.icon === "object" ? [t.icon.file, t.icon.shadow] : [t.icon]),
      t.mesh,
      t.model?.gltf,
      ...Object.values(t.model?.skin ?? {}),
      ...Object.values(t.animations),
      ...Object.values(t.effects).flatMap((e) => [e?.image, e?.mesh]),
      t.shot?.mesh,
      t.shot?.ice?.rig,
    ]),
  ];
  return named.filter((f): f is string => f !== undefined);
}

function checked(read: { file: string; item: Item }[]): Item[] {
  checkCatalog(read);
  for (const { file, item: it } of read) {
    // (every file an item names is the campaign's: a missing one is said with the item, not found later in the game)
    for (const f of namedFiles(it)) if (!files.exists(f)) throw new Error(`${file}: names ${f}, which the campaign does not have`);
  }
  return read.map((r) => r.item);
}

/** The game's id of a campaign id: its words joined, each capitalised (`ember-blade-1` → `EmberBlade1`), as the
 *  content API wants a mod's own names (a letter, then letters and digits, at most 24). */
export function gameId(id: string): string {
  const g = id.split("-").map((w) => w.charAt(0).toUpperCase() + w.slice(1)).join("");
  if (g.length > 24) throw new Error(`the id "${id}" is ${g} in the game: longer than its 24 letters`);
  return g;
}

/** The mod that declares the campaign's items: the items submod (game/mods/campaign-items), whose content part makes each tier an
 *  item of the game. */
export const ITEMS_MOD = MODS.items;

/** Whether an actor of the game (by its file) is the tier's own: the game's item it is, or the copy the items submod
 *  made of it (`..._<GameId>`). By the end of its name alone: another mod's actor that ends alike (a pickup's copy
 *  `Obj_<the pickups' word>_<GameId>`, for a pickup of the tier's id) is taken for it; with the tier's item at hand,
 *  `isTierOf` tells them apart. */
export const isTier = (file: string, t: Tier): boolean => {
  const game = gameItemOf(t);
  return game !== undefined ? file === game : file.endsWith(`_${gameId(t.id)}`);
};

/** Whether an actor of the game (by its file) is this tier of `it`: the game's item it is, or the very item the items
 *  submod made of it (`tierGameName`: its kind, the submod's word, its id), no other actor that ends in the same name. */
export const isTierOf = (it: Item, file: string, t: Tier): boolean => file === tierGameName(it, t);

/** The game's item a tier is given as: the game's own (`game`), or the one it takes over (`takes`); none for a tier
 *  that is an item of the campaign's. */
export const gameItemOf = (tier: Tier): string | undefined => tier.game ?? tier.takes;

/** A tier's name for the runtime's calls, from any mod: the game's own item when the tier is one
 *  (`Item_Sword_Biggoron`), else the items mod's by its id (`items.grant("system/campaign-items:EmberBlade2")`). */
export const own = (tier: Tier): string => gameItemOf(tier) ?? `${ITEMS_MOD}:${gameId(tier.id)}`;

/** A mod's word in the game's names (docs/modding/content.md, "Names"): `M` and the FNV-1a 32 of its id, in hex. */
export function wordOf(mod: string): string {
  let h = 0x811c9dc5;
  // (a mod's id is ASCII: its bytes are its char codes)
  for (let i = 0; i < mod.length; i++) h = Math.imul(h ^ mod.charCodeAt(i), 0x01000193) >>> 0;
  return `M${h.toString(16).padStart(8, "0")}`;
}

/** A tier's game name, as the items mod's content part makes it (`Item_M1a2b3c4d_EmberBlade2`), or the game's own item:
 *  what another mod's content places (a pot's drop, a talk's gift) without asking the items mod. */
export function tierGameName(it: Item, tier: Tier): string {
  return gameItemOf(tier) ?? `${it.from.split("_")[0]}_${wordOf(ITEMS_MOD)}_${gameId(tier.id)}`;
}

/** The game's model of an item drawn by a mesh of the campaign's (look.ts): shrunk to nothing, as small as its
 *  ModelInfo's scale goes, so the mesh is all that shows while the game still moves the item. */
export const HIDDEN = { ModelInfo: { DebugModelScale: { X: 0.001, Y: 0.001, Z: 0.001 } } };

/** A tier of the campaign's, by its id. */
export const tierOf = (items: readonly Item[], id: string) => items.flatMap((it) => it.tiers).find((t) => t.id === id);

/** An offer's item as the runtime's calls name it: a campaign tier's own name, or the game's item. */
export function offerItem(items: readonly Item[], item: string): string {
  const t = tierOf(items, item);
  return t ? own(t) : item;
}
