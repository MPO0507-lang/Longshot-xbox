import { type Item, type Tier } from "./item.js";
/** The folder of the campaign's items, in its data folder (`dataDir(ITEMS)` reads it). */
export declare const ITEMS = "items";
/** The campaign's items, read and checked (a broken file throws its DataError: the content is not added). `read` gives
 *  a file's text: `files.textSync` in the content stage. */
export declare function readItems(read?: (file: string) => string): Item[];
/** The game's id of a campaign id: its words joined, each capitalised (`ember-blade-1` → `EmberBlade1`), as the
 *  content API wants a mod's own names (a letter, then letters and digits, at most 24). */
export declare function gameId(id: string): string;
/** The mod that declares the campaign's items: the items submod (game/mods/campaign-items), whose content part makes each tier an
 *  item of the game. */
export declare const ITEMS_MOD: "system/campaign-items";
/** A tier's name for the runtime's calls, from any mod: the game's own item when the tier is one
 *  (`Item_Sword_Biggoron`), else the items mod's by its id (`items.grant("system/campaign-items:EmberBlade2")`). */
/** Whether an actor of the game (by its file) is the tier's own: the game's item it is, or the copy the items submod
 *  made of it (`..._<GameId>`). */
export declare const isTier: (file: string, t: Tier) => boolean;
/** The game's item a tier is given as: the game's own (`game`), or the one it takes over (`takes`); none for a tier
 *  that is an item of the campaign's. */
export declare const gameItemOf: (tier: Tier) => string | undefined;
export declare const own: (tier: Tier) => string;
/** A mod's word in the game's names (docs/modding/content.md, "Names"): `M` and the FNV-1a 32 of its id, in hex. */
export declare function wordOf(mod: string): string;
/** A tier's game name, as the items mod's content part makes it (`Item_M1a2b3c4d_EmberBlade2`), or the game's own item:
 *  what another mod's content places (a pot's drop, a talk's gift) without asking the items mod. */
export declare function tierGameName(it: Item, tier: Tier): string;
/** The game's model of an item drawn by a mesh of the campaign's (look.ts): shrunk to nothing, as small as its
 *  ModelInfo's scale goes, so the mesh is all that shows while the game still moves the item. */
export declare const HIDDEN: {
    ModelInfo: {
        DebugModelScale: {
            X: number;
            Y: number;
            Z: number;
        };
    };
};
/** A tier of the campaign's, by its id. */
export declare const tierOf: (items: readonly Item[], id: string) => Tier | undefined;
/** An offer's item as the runtime's calls name it: a campaign tier's own name, or the game's item. */
export declare function offerItem(items: readonly Item[], item: string): string;
