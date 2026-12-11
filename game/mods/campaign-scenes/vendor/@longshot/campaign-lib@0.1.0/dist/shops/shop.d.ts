import { type Json, type Localized, type Versions } from "../data/read.js";
import { type Kept } from "../data/presence.js";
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
 *  own shelf shop (its goods set out in a campaign map, each looked at and bought through the game's DisplayShop),
 *  `game` one of the game's own shops where the game placed it, changed in place (version 2). */
export type Way = "talk" | "shelf" | "game";
export declare const WAYS: readonly Way[];
/** One goods of a game shop (`way: "game"`) and what the file changes of it: its price (`rules.prices`), and the goods
 *  set out at one of the shop's placements in place of the game's (`placement`: its `Gyaml` made `goods`). Neither:
 *  only named, nothing changed. */
export type GameOffer = {
    /** The game's goods actor (`Shop_Weapon_Shield_Deku`): priced by its name; set out at `placement` when given. */
    readonly goods: string;
    /** What its item get gives, by the game's name (`Weapon_Shield_Deku`): priced by it too where no other offer of the
     *  shop names it. */
    readonly item?: string;
    /** Its price in rupees, in place of the game's; left out, the game's. */
    readonly price?: number;
    /** The goods placement (its `Hash`, `0x...`) where `goods` is set out in place of the game's goods. */
    readonly placement?: string;
    /** The map's file that holds `placement`: `static` (the game's shops keep their goods there: the default) or
     *  `dynamic`, as `read.placements` gives a placement's `layer`. */
    readonly layer?: Layer;
    /** Flags that must all be set for the goods at `placement` to be on the shelf (a quest's step done): kept at run
     *  time (../data/keep-presence.ts), the placement taken away as the map loads while one is clear. None: always. */
    readonly requires?: readonly string[];
};
/** A map's two files of placements, as `read.placements` and Longshot's `content.place` name them. */
export type Layer = "static" | "dynamic";
/** A game shop changed in place: the game map it is in, its keeper's placement, the goods changed. */
export type GameShop = {
    /** The game map, as the game's files name it with its age (`KokiriForest_Child`): its placements are that map's
     *  files', its prices that map's. */
    readonly map: string;
    /** The keeper's placement id (`0x...`): its prices are that keeper's alone (a map with two shops). */
    readonly giver?: string;
    readonly offers: readonly GameOffer[];
};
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
    /** A talk's or a shelf's offers; none for a game shop (its goods are `game.offers`). */
    readonly offers: readonly Offer[];
    /** `way: "game"`: the game's shop changed in place. */
    readonly game?: GameShop;
};
/** A game map's folder under `Banc/`: its name without its age and variant. (The game plays it by its full name, with
 *  its age: `state().map`, which rules.prices matches.) */
export declare const gameMapFolder: (map: string) => string;
/** A placement id as `rules.prices` takes a giver: 16 hex digits, no `0x`. */
export declare const giverId: (hash: string) => string;
/** A shop's id as a flag's part: `goron-stall` is `GoronStall` (a shelf's flags, ./shelf.ts). */
export declare const flagPart: (id: string) => string;
/** A campaign flag's name, at most (Longshot's content stage: a declaration's id). */
export declare const FLAG_MAX = 24;
/** The game shops' goods set out in place of the game's (each offer's `placement`), as Longshot's placement patches: one
 *  patch a map's file, each op a `set` of the placement's `Gyaml`. The file is the offer's `layer`: the static one when
 *  it names none, where the game's shops keep their goods (a patch of a file without the placement is refused whole,
 *  so the content module cannot try both: it cannot read the map, `read.placements` is a running mod's). Offers with
 *  no placement add nothing; a shop with none, no patch. */
export declare function goodsPatches(shops: readonly Shop[]): {
    target: string;
    description: string;
    placements: {
        op: "set";
        hash: string;
        path: "Gyaml";
        value: string;
    }[];
}[];
/** The game shops' goods placements on the shelf only under flags (an offer's `requires`), as
 *  ../data/keep-presence.ts takes them; `on` says whether a flag is set (null: not known yet). */
export declare function goodsPresence(shops: readonly Shop[], on: (flag: string) => boolean | null): Kept[];
/** Version 2 (2026-12-10) adds `way: "game"` (and its `giver`): a version 1 file reads as it is. */
export declare const SHOP: Versions<Shop>;
/** One shop file read: its value as JSON, its path for the messages. */
export declare function readShopFile(file: string, value: Json): Shop;
