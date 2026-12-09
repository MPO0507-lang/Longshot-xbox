import { type Shop } from "./shop.js";
/** The game's own pieces of a shop, by name. */
export declare const SHELF: {
    /** Where the keeper stands in its talk, a step out from its place (Goron City's: 0.25 m). */
    readonly anchor: "AnchorAction1";
    /** Where Link is walked to before the keeper, as the game's shops have it (2 m out from the keeper). */
    readonly stand: "DestinationAnchor";
    /** The game's "Sold out" board, set where a sold-out offer's goods were (the Kokiri Shop's). */
    readonly soldOut: "Shop_Board_SoldOut";
};
/** How far out the keeper's anchor and Link's stand are from the keeper (metres, along its facing): Goron City's. */
export declare const ANCHOR_OUT = 0.25;
export declare const STAND_OUT = 2;
/** A tag is set behind its goods and a little lower (Goron City's: 0.1 m back, 0.02 m down). */
export declare const TAG_BACK = 0.1;
export declare const TAG_DOWN = 0.02;
/** The campaign flag offer `k`'s goods (and tag) are on the shelf by: kept by the shops' runtime while the offer is
 *  offered (its flags set, what carries it held, not sold out). */
export declare const shelfFlag: (shop: Shop, k: number) => string;
/** The campaign flag the sold-out board of offer `k` (an offer with a stock) is there by. */
export declare const soldOutFlag: (shop: Shop, k: number) => string;
/** Where an empty of a map's scene lays a shelf: its keeper (`goron-stall`) or offer k's goods (`goron-stall/0`). */
export type ShelfSpot = {
    readonly shop: string;
    readonly offer: number | null;
};
/** An empty's `shelf` property read: null when it is not a shelf's spot. */
export declare function shelfSpot(v: string): ShelfSpot | null;
/** The shelf shops of the campaign. */
export declare const shelves: (shops: readonly Shop[]) => Shop[];
/** The campaign's shops as the maps read them, to lay the shelves out (`read` a file's text: `files.textSync` in the
 *  content stage): read through the data API, not checked against the campaign's items (the shops' own content stage
 *  does that; the maps need only who stands where). */
export declare function readShopsForMaps(read?: (file: string) => string): Shop[];
