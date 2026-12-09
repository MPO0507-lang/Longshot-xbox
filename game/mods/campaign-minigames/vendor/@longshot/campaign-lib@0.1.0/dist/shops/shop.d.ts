import { type Json, type Localized, type Versions } from "../data/read.js";
export type Offer = {
    /** A tier of the campaign's items by its id (`ember-blade-1`), or the game's own item by its name (`Item_DekuNut`). */
    readonly item: string;
    /** What the keeper calls it when Link is asked (the game's item: its name here; a tier: the tier's name when none). */
    readonly name?: Localized;
    /** How many one purchase gives. */
    readonly count: number;
    /** Its price in rupees. */
    readonly price: number;
    /** How many purchases the shop has, kept in the save; `null`: as many as wanted. */
    readonly stock: number | null;
    /** Flags that must be set for it to be on the shelf (a quest's step done). */
    readonly requires: readonly string[];
    /** The game's items Link must hold for it to be on the shelf: what carries it (the nut bag for nuts, the bow and a
     *  quiver for arrows). The game drops an item Link cannot carry, and its grant still answers "given". */
    readonly needs: readonly string[];
    /** A shelf's offer (`way: "shelf"`): the game's goods actor set out on the shelf (`Shop_BombBundle_01`), bought the
     *  game's way; its item, count and price on the screen are the goods'. */
    readonly goods?: string;
    /** A shelf's offer: its place in the keeper's own list of goods (the game's `ShopItemIndex`: the Goron shop's
     *  bombs x5 are its 4). */
    readonly slot?: number;
    /** A shelf's offer: the game's tag set before it (`Shop_Board_Bundle_05`: "x5"). */
    readonly tag?: string;
};
/** What a keeper says in its sale (a `talk` shop), by the moment: `ask`, the question of its offers; `more` and
 *  `nothing`, that question's last answer (on to the next offers, or none); `price`, an offer's price asked, with
 *  `{item}` and `{price}` where its name and price go; `yes` and `no`, that question's answers; `thanks`, once paid;
 *  `declined`, the answer no; `short`, too few rupees; `full`, no room in the pouch; `bye`, nothing wanted. */
export type SaleLine = "ask" | "more" | "nothing" | "price" | "yes" | "no" | "thanks" | "declined" | "short" | "full" | "bye";
export declare const SALE_LINES: readonly SaleLine[];
/** How a shop sells: `talk` in its keeper's own talk (the campaign's sale, game/mods/campaign-dialogs/src/sale.ts), `shelf` the game's
 *  own shelf shop (its goods set out in a campaign map, each looked at and bought through the game's DisplayShop). */
export type Way = "talk" | "shelf";
export declare const WAYS: readonly Way[];
export type Shop = {
    readonly id: string;
    readonly name: Localized;
    /** How it sells (`talk` when the file does not say). */
    readonly way: Way;
    /** Who keeps it: an NPC of the campaign by its id, or the game's own actor by its name. */
    readonly keeper?: string;
    /** The map it is in, as the game or the campaign names it (a shelf: the campaign's map whose scene lays it out). */
    readonly map?: string;
    /** What the keeper says when it opens. */
    readonly greeting?: Localized;
    /** The keeper's own words in its sale (a `talk` shop), each in the campaign's languages; one left out is the
     *  built-in line (shops/sale.ts `DEFAULT_LINES`). */
    readonly lines?: {
        readonly [line in SaleLine]?: Localized;
    };
    readonly offers: readonly Offer[];
};
export declare const SHOP: Versions<Shop>;
/** One shop file read: its value as JSON, its path for the messages. */
export declare function readShopFile(file: string, value: Json): Shop;
