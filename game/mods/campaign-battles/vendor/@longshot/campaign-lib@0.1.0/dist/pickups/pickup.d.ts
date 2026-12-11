import { type Json, type Localized, type Versions } from "../data/read.js";
export type Pickup = {
    readonly id: string;
    /** What Link gets: the game's item by its name (`Item_Gauntlet_Goron`) or a tier of the campaign's by its id
     *  (`rare-metal`): its model lies there and rises in his hands. */
    readonly gives: string;
    /** The campaign's flag it lies there only once set (the guardian down); else from the start. */
    readonly appears?: string;
    readonly name: Localized;
    readonly getMessage: Localized;
    readonly description?: Localized;
    /** The campaign's flag set once it is taken: it is no longer there, and a quest's step may need it. */
    readonly flag: string;
    /** Where it lies in one of the game's own maps (the runtime sets it there while Link is in that map); none: it lies
     *  in a campaign map, by an empty of that map naming it. */
    readonly at?: GameAt;
};
/** Which of a game map's two versions a pickup lies in (`at.age`): Link's age there. */
export type Age = "child" | "adult" | "both";
/** A place of one of the game's own maps: the map's name (`ZoraDomain`), where in its units (as
 *  `player.state().position` gives it standing there), and at which of Link's ages. */
export type GameAt = {
    readonly map: string;
    readonly position: readonly [number, number, number];
    readonly age: Age;
};
/** A chest or an item the game placed (`takes`): the game map it is in and its placement's id (16 hex digits, as
 *  `items.checked` and `mod catalog --maps` give it). */
export type Takes = {
    readonly map: string;
    readonly placement: string;
};
/** A chest or an item of the game's taken where the game placed it (pickup/2 `takes`): each field present changes that
 *  part of it, a field absent leaves it the game's. With `takes` alone nothing of it changes. */
export type TakenPickup = {
    readonly id: string;
    readonly takes: Takes;
    /** What it gives in place of the game's item (a game item, or a tier of the campaign's); none: the game's own. */
    readonly gives?: string;
    /** The get box's title and words (and caption) of what it gives, the campaign's; none: the given item's own. */
    readonly name?: Localized;
    readonly getMessage?: Localized;
    readonly description?: Localized;
    /** The campaign's flag set once it is opened or taken; none: no flag of the campaign's. */
    readonly flag?: string;
    /** The campaign's flag it is there only once set (its map's loading takes it away until then: ../data/presence.ts);
     *  none: there as the game has it. */
    readonly appears?: string;
};
/** A pickup file: one lying in a map (`placed`), or one of the game's taken (`taken`). */
export type PickupFile = {
    readonly placed: Pickup;
} | {
    readonly taken: TakenPickup;
};
export declare const PICKUP: Versions<PickupFile>;
/** A pickup lying in a map (one that takes one of the game's is refused: `readTakenPickupFile`). */
export declare function readPickupFile(file: string, value: Json): Pickup;
/** A pickup that takes one of the game's chests or items (`takes`). */
export declare function readTakenPickupFile(file: string, value: Json): TakenPickup;
/** The folder of the campaign's pickups, in its data folder (`dataDir(PICKUPS)` reads it). */
export declare const PICKUPS = "pickups";
/** The pickups submod: it makes each pickup's copy and swaps it for its item once taken. */
export declare const PICKUPS_MOD: "system/campaign-pickups";
/** The campaign's pickups, read and checked (`checkPickups`). `tiers`: the ids of the campaign's items' tiers, for the
 *  mods that have read the items (the pickups' own content and entry): what a pickup gives is then checked too. */
export declare function readPickups(read?: (file: string) => string, tiers?: ReadonlySet<string>): Pickup[];
/** The campaign's pickups, both kinds: those lying in its maps or at a place of a game map (`placed`), and the game's
 *  chests and items it takes (`taken`), read and checked together (one id and one flag a pickup, whichever kind). */
export declare function readAllPickups(read?: (file: string) => string, tiers?: ReadonlySet<string>): {
    placed: Pickup[];
    taken: TakenPickup[];
};
/** The pickups together: ids and flags each once; the flag a pickup that `appears` lies there by (`<Id>Lies`,
 *  `liesFlag`) no other pickup's flag, nor another's lies flag; and, with the campaign's tiers given, what each gives
 *  one of them or an item of the game's (a capital first, as the game names its own: a lower-case name that is no tier
 *  is a tier's id written wrong, said here and not found as the pickup is taken). A pickup that gives a tier asks for
 *  the items mod: refused by name when that mod is not in the game (../data/siblings.ts), whoever reads it. */
export declare function checkPickups(all: readonly {
    readonly file: string;
    readonly pickup: Pickup;
}[], tiers?: ReadonlySet<string>, taken?: readonly {
    readonly file: string;
    readonly pickup: TakenPickup;
}[]): void;
/** The game item made of it, as the pickups submod makes it (a copy of the piece of heart: `Obj_<word>_<Id>`, the
 *  submod's word), for the maps (a placement) and the runtime. */
export declare const pickupItem: (p: {
    readonly id: string;
}) => string;
/** The campaign's flag a pickup that `appears` lies there by: set while that flag is and it is not taken yet (the
 *  runtime keeps it, the placement's Presence follows it); `null` for one there from the start. */
export declare const liesFlag: (p: Pickup) => string | null;
/** A taken pickup's place as `items.checked` and `rules.rewards` name it: `<map>/<placement id>`. */
export declare const takenLocation: (p: TakenPickup) => string;
/** Whether a taken pickup gives through a copy of the piece of heart made for it (the get box's words are the
 *  campaign's), not the given item itself (its own words). */
export declare const takenCopied: (p: TakenPickup) => boolean;
/** The game's own flag that says one of its chests is open: the switch `IsTreasureBoxOpen.<its placement id, in
 *  decimal>` (the game's rule, the same for every chest it placed: 0 until opened, then 1; every save has one for each
 *  chest). A place that is not a chest (a piece of heart, a collectible) has none: `flags.has` says no. */
export declare const gameOpenedFlag: (p: TakenPickup) => string;
/** Whether the game's map Link is in (`state().map`: `ZoraDomain`, or the game's `ZoraDomain_Child`) and his age are
 *  those of a pickup's place in a game map. */
export declare function atHere(at: GameAt, map: string | null | undefined, age: string | null | undefined): boolean;
