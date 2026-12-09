// The shop structure, "flame.shop/1" (game/mods/campaign-shops/docs/shop.md): a keeper, where the shop is, how it sells (its `way`: in the
// keeper's talk, or the game's own shelf) and its offers, each an item (the campaign's tier or the game's own item), how
// many, its price, its stock and the flags it waits for; a shelf's offer also the game's goods set out for it.

import {
  At,
  FLAG,
  GAME_NAME,
  ID,
  type Json,
  type Localized,
  type Versions,
  boxed,
  list,
  localized,
  number,
  object,
  optional,
  readFile,
  text,
} from "../data/read.ts";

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
export const SALE_LINES: readonly SaleLine[] = ["ask", "more", "nothing", "price", "yes", "no", "thanks", "declined", "short", "full", "bye"];
/** The lines said in the message box (the others are answers of a question, or filled in first: `price`). */
const BOXED_LINES: readonly SaleLine[] = ["ask", "thanks", "declined", "short", "full", "bye"];

/** How a shop sells: `talk` in its keeper's own talk (the campaign's sale, game/mods/campaign-dialogs/src/sale.ts), `shelf` the game's
 *  own shelf shop (its goods set out in a campaign map, each looked at and bought through the game's DisplayShop). */
export type Way = "talk" | "shelf";
export const WAYS: readonly Way[] = ["talk", "shelf"];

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
  readonly lines?: { readonly [line in SaleLine]?: Localized };
  readonly offers: readonly Offer[];
};

/** One of the game's actors by name (its first letter a capital), not one of the campaign's ids (lower case). */
const GAME_ACTOR = /^[A-Z][A-Za-z0-9_]{0,62}$/;

/** The highest `slot`: the game's keepers have eight goods (0 to 7); a list of more is a mod's. */
const SLOTS = 31;

function readOffer(v: Json, at: At, way: Way): Offer {
  const o = object(v, at, ["item", "name", "count", "price", "stock", "requires", "needs", "goods", "slot", "tag"]);
  const item = text(o.item, at.field("item"));
  if (!ID.test(item) && !GAME_NAME.test(item)) at.field("item").fail(`"${item}" is neither a tier of the campaign's nor an item of the game's`);
  if (way === "shelf" && !GAME_ACTOR.test(item)) at.field("item").fail(`"${item}" is a tier of the campaign's: a shelf sets out the game's goods, the game's items only`);
  if (way === "talk") {
    for (const k of ["goods", "slot", "tag"]) if (o[k] !== undefined) at.field(k).fail(`is a shelf's (the shop's way is "talk")`);
  }
  const shelf =
    way === "shelf"
      ? {
          goods: text(o.goods ?? at.field("goods").fail("wants the game's goods set out for it (Shop_BombBundle_01)"), at.field("goods"), { pattern: GAME_NAME }),
          slot: number(o.slot ?? at.field("slot").fail("wants its place in the keeper's list of goods (the game's ShopItemIndex)"), at.field("slot"), { min: 0, max: SLOTS, whole: true }),
          ...(o.tag !== undefined ? { tag: text(o.tag, at.field("tag"), { pattern: GAME_NAME }) } : {}),
        }
      : {};
  const stock = o.stock === undefined || o.stock === null ? null : number(o.stock, at.field("stock"), { min: 1, max: 999, whole: true });
  const name = optional(o, "name", at, localized);
  return {
    item,
    ...(name !== undefined ? { name } : {}),
    count: optional(o, "count", at, (x, a) => number(x, a, { min: 1, max: 99, whole: true })) ?? 1,
    price: number(o.price, at.field("price"), { min: 0, max: 999, whole: true }),
    stock,
    requires: (optional(o, "requires", at, (x, a) => list(x, a, { max: 16 })) ?? []).map((f, i) =>
      text(f, at.field("requires").index(i), { pattern: FLAG }),
    ),
    needs: (optional(o, "needs", at, (x, a) => list(x, a, { max: 8 })) ?? []).map((n, i) =>
      text(n, at.field("needs").index(i), { pattern: GAME_NAME }),
    ),
    ...shelf,
  };
}

function readShop(o: { readonly [key: string]: Json }, at: At): Shop {
  object(o, at, ["format", "id", "name", "way", "keeper", "map", "greeting", "lines", "offers"]);
  const way = (optional(o, "way", at, (x, a) => {
    const w = text(x, a);
    if (!(WAYS as readonly string[]).includes(w)) a.fail(`"${w}" is not a way to sell (${WAYS.join(" or ")})`);
    return w;
  }) ?? "talk") as Way;
  const keeper = optional(o, "keeper", at, (x, a) => text(x, a));
  if (keeper !== undefined && !ID.test(keeper) && !GAME_NAME.test(keeper)) at.field("keeper").fail(`"${keeper}" is neither an NPC of the campaign's nor an actor of the game's`);
  const map = optional(o, "map", at, (x, a) => text(x, a, { pattern: /^[A-Za-z][A-Za-z0-9_-]{0,63}$/ }));
  const greeting = optional(o, "greeting", at, (x, a) => boxed(localized(x, a), a));
  const lines = optional(o, "lines", at, readLines);
  if (way === "shelf") {
    // (the game's shelf: its own shopkeeper, placed in a campaign map's scene with the goods; its talk is the game's)
    if (keeper === undefined || !GAME_ACTOR.test(keeper)) at.field("keeper").fail("wants the game's shopkeeper of the shelf (Npc_Goron_011_Shop_Child): its talk and its list of goods sell");
    if (map === undefined) at.field("map").fail("wants the map it stands in: the campaign's whose scene lays the shelf out (emberfall)");
    if (greeting !== undefined) at.field("greeting").fail("is a talk's: a shelf's keeper says the game's own lines");
    if (lines !== undefined) at.field("lines").fail("are a talk's: a shelf's keeper says the game's own lines");
  }
  const offers = list(o.offers, at.field("offers"), { min: 1, max: 32 }).map((x, i) => readOffer(x, at.field("offers").index(i), way));
  if (way === "shelf") {
    const slots = new Map<number, number>();
    offers.forEach((x, i) => {
      const other = slots.get(x.slot!);
      if (other !== undefined) at.field("offers").index(i).field("slot").fail(`is offer ${other}'s too: one of the keeper's goods an offer`);
      slots.set(x.slot!, i);
    });
  }
  return {
    id: text(o.id, at.field("id"), { pattern: ID, max: 40 }),
    name: localized(o.name ?? at.field("name").fail("wants its name"), at.field("name")),
    way,
    ...(keeper !== undefined ? { keeper } : {}),
    ...(map !== undefined ? { map } : {}),
    ...(greeting !== undefined ? { greeting } : {}),
    ...(lines !== undefined ? { lines } : {}),
    offers,
  };
}

/** A shop's own sale lines: each a text in the campaign's languages. One said in the message box must fit it (its 3
 *  lines of 46 characters); the price's names where the offer's name and its price go, in every language. */
function readLines(v: Json, at: At): { readonly [line in SaleLine]?: Localized } {
  const o = object(v, at, SALE_LINES);
  const out: { [line in SaleLine]?: Localized } = {};
  for (const k of SALE_LINES) {
    if (o[k] === undefined) continue;
    const text = localized(o[k], at.field(k));
    if (BOXED_LINES.includes(k)) boxed(text, at.field(k));
    if (k === "price") {
      for (const [lang, t] of typeof text === "string" ? [["en", text]] : Object.entries(text)) {
        if (!t.includes("{item}") || !t.includes("{price}")) at.field(k).fail(`wants {item} and {price}, where the offer's name and its price go${typeof text === "string" ? "" : ` (in "${lang}")`}`);
      }
    }
    out[k] = text;
  }
  return out;
}

export const SHOP: Versions<Shop> = { structure: "shop", current: 1, migrate: {}, read: readShop };

/** One shop file read: its value as JSON, its path for the messages. */
export function readShopFile(file: string, value: Json): Shop {
  return readFile(SHOP, file, value);
}
