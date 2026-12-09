import type { Item } from "./item.js";
/** How many of an item Link holds (0 when the game cannot say). */
export declare const holds: (campaign: readonly Item[], item: string) => number;
/** How many of an item Link holds, a campaign tier counting its item's later tiers too: an upgrade replaces the tier
 *  it improves (the Sunfire Blade is the Flame Blade forged further), so "has the Flame Blade" holds on. The game's
 *  items as `holds`. What a talk's `has` and `lacks` and a seek's `has` ask. */
export declare function holdsOrBetter(campaign: readonly Item[], item: string): number;
export declare function giveItem(campaign: readonly Item[], item: string, count: number): void;
/** Takes `count` of an item from Link: now when the game can, else as soon as it is in play again (each frame tried). */
export declare function takeItem(campaign: readonly Item[], item: string, count: number): void;
export declare const rupees: () => number | null;
/** Rupees added (or taken, below 0): false when the game is not in play. */
export declare function addRupees(n: number): boolean;
