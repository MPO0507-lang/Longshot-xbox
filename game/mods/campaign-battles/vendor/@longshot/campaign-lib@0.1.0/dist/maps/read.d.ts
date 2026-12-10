import { type Pickup } from "../pickups/pickup.js";
import type { Shop } from "../shops/shop.js";
import { type Layout, type MapData } from "./map.js";
import { gameId } from "./places.js";
export { gameId };
/** The folder of the campaign's maps, in its data folder (`dataDir(MAPS)` reads it). */
export declare const MAPS = "maps";
export type CampaignMap = {
    readonly data: MapData;
    readonly layout: Layout;
};
/** What is laid in the maps and is another mod's: the campaign's pickups (the pickups mod's) and its shelf shops (the
 *  shops mod's), each read when its mod is in the game and none of it when it is not (../data/siblings.ts). A scene
 *  that lays one all the same is refused by name as the maps are read (`withPickups`, `withShelves`). What every
 *  reader of the maps gives `readMaps` and `loadMaps`. */
export declare function laidIn(read?: (file: string) => string): {
    readonly pickups: Pickup[];
    readonly shops: Shop[];
};
/** A scene that places an item the items mod makes (a campaign tier, by its game name: a chest's drop, an item lying
 *  there) asks for the items mod: refused by name when it is not in the game. The game's own items need no mod. */
export declare function checkTiers(scene: string, layout: Layout): void;
/** Every map of the campaign, read and its scene laid out (a broken one throws, naming the file); the pickups and the
 *  shelf shops laid in them made what stands there. */
export declare function readMaps(pickups?: readonly Pickup[], shops?: readonly Shop[]): CampaignMap[];
/** Every way of the maps leads somewhere: a seam or an exit to a map the campaign has, an exit to an arrival that map
 *  has (a mistyped one would arrive at the map's first, without a word). Throws naming the map and the way. */
export declare function checkWays(maps: readonly CampaignMap[]): void;
/** The maps for the runtime (whose script reads files asynchronously): as `readMaps` reads them, `pause` awaited
 *  between the steps (the runtime's next frame: each step within the 5 ms a callback may run). */
/** A layout's pickups (`pickup`) made what lies there: the pickup's item, there until its flag is set (one that
 *  `appears`: while its lies flag is, pickups/runtime.ts keeping it). */
export declare function withPickups(scene: string, layout: Layout, pickups: readonly Pickup[]): Layout;
export declare function loadMaps(pause?: () => Promise<void>, pickups?: readonly Pickup[], shops?: readonly Shop[]): Promise<CampaignMap[]>;
/** A layout's shelf spots (`shelf`) made the game's shop, as the game's maps place theirs (Goron City's): the keeper
 *  (static) linked to its two anchors (`AnchorAction1` a step out, `DestinationAnchor` where Link stands) and to each
 *  goods (`ForSale`, and a `Reference` as the game's), each goods (static) with its place in the keeper's list
 *  (`ShopItemIndex`), there while its offer is on the shelf (its flag: the shops' runtime keeps it), linked to its tag;
 *  an offer with a stock gets the game's sold-out board, there once it is sold out. The shop's map must be this one,
 *  and each of its offers laid once. */
export declare function withShelves(scene: string, map: string, layout: Layout, shops: readonly Shop[]): Layout;
/** The campaign's flags the maps' actors and pieces name (`presence`, `struck`, `gone`, `on`, `lit`, `shot`, `eye`, `falls`), each
 *  once: game flags the runtime keeps as the playthrough has them. Not a placement's `own` (nor a lamp's presence naming
 *  one): that one is its copy's tree's game flag (maps/content.ts declareOn), told by the game as its torch catches. */
export declare function mapFlags(maps: readonly CampaignMap[]): string[];
