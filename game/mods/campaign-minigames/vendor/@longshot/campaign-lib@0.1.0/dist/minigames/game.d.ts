import { type Json, type Localized } from "../data/read.js";
import type { Item } from "../items/item.js";
import type { Minigame } from "./minigame.js";
/** A prize changed: what the game's event gives (`gives`) given as `item` (a tier of the campaign's by its id, or the
 *  game's item by its name), `count` of it (left out: the event's own count). */
export type GamePrize = {
    readonly gives: string;
    readonly item: string;
    readonly count?: number;
};
export type GameMinigame = {
    readonly id: string;
    readonly name: Localized;
    readonly way: "game";
    /** The game's host, by its actor's name: for your own reading. */
    readonly host?: string;
    /** The game map it is played in, with its age (`ZoraDomain_Child`): its prizes change in that map alone. */
    readonly map: string;
    /** The host's placement (`0x...`): its prizes change when that host gives them alone. */
    readonly giver?: string;
    readonly prizes: readonly GamePrize[];
};
/** The map's name as the game plays it (`state().map`, what Longshot's rules name a map by): without its age. */
export declare const gameMapName: (map: string) => string;
/** A placement hash as Longshot's rules take a giver: 16 hex digits, no `0x`. */
export declare const giverId: (hash: string) => string;
export declare function readGameMinigameFile(file: string, value: Json): GameMinigame;
/** The campaign's game minigames, checked: a tier prize is the items mod's and the campaign's; an id is no other
 *  minigame's (`rounds`, the campaign's own); two files changing one prize (its `gives`, map and giver) are refused. */
export declare function readGameMinigames(items: readonly Item[], rounds: readonly Minigame[], read?: (file: string) => string): GameMinigame[];
