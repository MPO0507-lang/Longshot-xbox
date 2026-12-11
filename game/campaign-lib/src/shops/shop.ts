// The shop structure, "flame.shop/2" (game/mods/campaign-shops/docs/shop.md): a keeper, where the shop is, how it sells (its `way`: in the
// keeper's talk, or the game's own shelf) and its offers, each an item (the campaign's tier or the game's own item), how
// many, its price, its stock and the flags it waits for; a shelf's offer also the game's goods set out for it.
// Version 2 adds `way: "game"`: one of the game's own shops changed in place, only what its file states (a goods'
// price, a goods set out in place of another); a shop file that only names it changes nothing.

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
import { type Kept, placementId } from "../data/presence.ts";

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
 *  own shelf shop (its goods set out in a campaign map, each looked at and bought through the game's DisplayShop),
 *  `game` one of the game's own shops where the game placed it, changed in place (version 2). */
export type Way = "talk" | "shelf" | "game";
export const WAYS: readonly Way[] = ["talk", "shelf", "game"];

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
const LAYERS: readonly Layer[] = ["static", "dynamic"];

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
  readonly lines?: { readonly [line in SaleLine]?: Localized };
  /** A talk's or a shelf's offers; none for a game shop (its goods are `game.offers`). */
  readonly offers: readonly Offer[];
  /** `way: "game"`: the game's shop changed in place. */
  readonly game?: GameShop;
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

/** A game map's name with its age (`KokiriForest_Child`, `Hyrule_Field_Adult_Alternative`), as the game's files name it. */
const GAME_MAP = /^[A-Z][A-Za-z0-9]*(_[A-Za-z0-9]+)*_(Child|Adult)(_(Alternative|MQ))?$/;
/** A placement's `Hash`, as Longshot's placement patches and the catalog tool write it. */
const HASH = /^0x[0-9a-f]{1,16}$/;

/** A game map's folder under `Banc/`: its name without its age and variant. (The game plays it by its full name, with
 *  its age: `state().map`, which rules.prices matches.) */
export const gameMapFolder = (map: string): string => map.replace(/_(Alternative|MQ)$/, "").replace(/_(Child|Adult)$/, "");

/** A placement id as `rules.prices` takes a giver: 16 hex digits, no `0x`. */
export const giverId = (hash: string): string => hash.slice(2).padStart(16, "0");

function readGameOffer(v: Json, at: At): GameOffer {
  const o = object(v, at, ["goods", "item", "price", "placement", "layer", "requires"]);
  const item = optional(o, "item", at, (x, a) => text(x, a, { pattern: GAME_NAME }));
  const price = optional(o, "price", at, (x, a) => number(x, a, { min: 0, max: 999, whole: true }));
  const placement = optional(o, "placement", at, (x, a) => text(x, a, { pattern: HASH }));
  const layer = optional(o, "layer", at, (x, a) => {
    const l = text(x, a);
    if (!(LAYERS as readonly string[]).includes(l)) a.fail(`"${l}" is not a map's file of placements (${LAYERS.join(" or ")})`);
    return l as Layer;
  });
  if (layer !== undefined && placement === undefined) at.field("layer").fail("is the file of the offer's placement: it has none");
  const requires = optional(o, "requires", at, (x, a) => list(x, a, { min: 1, max: 16 }).map((f, i) => text(f, a.index(i), { pattern: FLAG })));
  if (requires !== undefined && placement === undefined) at.field("requires").fail("wants the goods' placement: it is the placement that is on the shelf only once the flags are set (the game's own goods there: give its own name as goods)");
  return {
    goods: text(o.goods ?? at.field("goods").fail("wants the game's goods it is (Shop_Weapon_Shield_Deku)"), at.field("goods"), { pattern: GAME_ACTOR }),
    ...(item !== undefined ? { item } : {}),
    ...(price !== undefined ? { price } : {}),
    ...(placement !== undefined ? { placement } : {}),
    ...(layer !== undefined ? { layer } : {}),
    ...(requires !== undefined ? { requires } : {}),
  };
}

/** A shop of `way: "game"`: the game's own, changed in place; only its map, its keeper and its goods. */
function readGameShop(o: { readonly [key: string]: Json }, at: At, base: { id: string; name: Localized; keeper?: string }): Shop {
  for (const k of ["greeting", "lines"]) if (o[k] !== undefined) at.field(k).fail(`is a talk's: a game shop's keeper says the game's own lines`);
  const map = text(o.map ?? at.field("map").fail("wants the game map it is in, with its age (KokiriForest_Child)"), at.field("map"), { pattern: GAME_MAP });
  const giver = optional(o, "giver", at, (x, a) => text(x, a, { pattern: HASH }));
  if (base.keeper !== undefined && !GAME_ACTOR.test(base.keeper)) at.field("keeper").fail("is the game's own shopkeeper in a game shop (Npc_Kokiri_001_Shop_Child)");
  const offers = (optional(o, "offers", at, (x, a) => list(x, a, { max: 32 })) ?? []).map((x, i) => readGameOffer(x, at.field("offers").index(i)));
  const seen = new Map<string, number>();
  offers.forEach((x, i) => {
    if (x.placement === undefined) return;
    const other = seen.get(x.placement);
    if (other !== undefined) at.field("offers").index(i).field("placement").fail(`is offer ${other}'s too: one goods a placement`);
    seen.set(x.placement, i);
  });
  return { ...base, way: "game", offers: [], game: { map, ...(giver !== undefined ? { giver } : {}), offers } };
}

/** A shop's id as a flag's part: `goron-stall` is `GoronStall` (a shelf's flags, ./shelf.ts). */
export const flagPart = (id: string): string => id.split("-").map((w) => w[0].toUpperCase() + w.slice(1)).join("");

/** A campaign flag's name, at most (Longshot's content stage: a declaration's id). */
export const FLAG_MAX = 24;

/** The shelf flags' names are `OnShelf`/`SoldOut`, the id's part and the offer's index: refused here, naming the shop,
 *  when the longest is past a flag's most (Longshot would refuse the flag at the game's start without naming it). */
function shelfIdFits(id: string, offers: number, at: At): void {
  const longest = `OnShelf${flagPart(id)}${offers - 1}`;
  if (longest.length <= FLAG_MAX) return;
  const room = FLAG_MAX - "OnShelf".length - String(offers - 1).length;
  at.field("id").fail(`"${id}" is too long for a shelf shop: its flags' names (${longest}, ${longest.length} characters) are ${FLAG_MAX} at most, so ${room} letters and digits besides the dashes`);
}

function readShop(o: { readonly [key: string]: Json }, at: At): Shop {
  object(o, at, ["format", "id", "name", "way", "keeper", "map", "giver", "greeting", "lines", "offers"]);
  const way = (optional(o, "way", at, (x, a) => {
    const w = text(x, a);
    if (!(WAYS as readonly string[]).includes(w)) a.fail(`"${w}" is not a way to sell (${WAYS.join(" or ")})`);
    return w;
  }) ?? "talk") as Way;
  const keeper = optional(o, "keeper", at, (x, a) => text(x, a));
  if (keeper !== undefined && !ID.test(keeper) && !GAME_NAME.test(keeper)) at.field("keeper").fail(`"${keeper}" is neither an NPC of the campaign's nor an actor of the game's`);
  if (way === "game") {
    const id = text(o.id, at.field("id"), { pattern: ID, max: 40 });
    const name = localized(o.name ?? at.field("name").fail("wants its name"), at.field("name"));
    return readGameShop(o, at, { id, name, ...(keeper !== undefined ? { keeper } : {}) });
  }
  if (o.giver !== undefined) at.field("giver").fail(`is a game shop's (way "game"): its keeper's placement`);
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
  const id = text(o.id, at.field("id"), { pattern: ID, max: 40 });
  if (way === "shelf") shelfIdFits(id, offers.length, at);
  return {
    id,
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

/** The game shops' goods set out in place of the game's (each offer's `placement`), as Longshot's placement patches: one
 *  patch a map's file, each op a `set` of the placement's `Gyaml`. The file is the offer's `layer`: the static one when
 *  it names none, where the game's shops keep their goods (a patch of a file without the placement is refused whole,
 *  so the content module cannot try both: it cannot read the map, `read.placements` is a running mod's). Offers with
 *  no placement add nothing; a shop with none, no patch. */
export function goodsPatches(shops: readonly Shop[]): { target: string; description: string; placements: { op: "set"; hash: string; path: "Gyaml"; value: string }[] }[] {
  const by = new Map<string, { target: string; description: string; placements: { op: "set"; hash: string; path: "Gyaml"; value: string }[] }>();
  for (const shop of shops) {
    const g = shop.game;
    if (!g) continue;
    for (const o of g.offers) {
      if (o.placement === undefined) continue;
      const layer = o.layer ?? "static";
      const target = `Banc/${gameMapFolder(g.map)}/${g.map}_${layer === "static" ? "Static" : "Dynamic"}.bcett.byml.zs`;
      const p = by.get(target) ?? { target, description: `the campaign's shops: goods set out in ${g.map}'s shops (its ${layer} placements)`, placements: [] };
      p.placements.push({ op: "set", hash: o.placement, path: "Gyaml", value: o.goods });
      by.set(target, p);
    }
  }
  return [...by.values()];
}

/** The game shops' goods placements on the shelf only under flags (an offer's `requires`), as
 *  ../data/keep-presence.ts takes them; `on` says whether a flag is set (null: not known yet). */
export function goodsPresence(shops: readonly Shop[], on: (flag: string) => boolean | null): Kept[] {
  return shops.flatMap((shop) =>
    (shop.game?.offers ?? []).flatMap((o) =>
      o.requires === undefined || o.placement === undefined
        ? []
        : [{
            map: shop.game!.map,
            placement: placementId(o.placement),
            what: `${shop.id} ${o.goods}`,
            there: () => {
              const all = o.requires!.map(on);
              return all.includes(null) ? null : all.every((x) => x === true);
            },
          }],
    ),
  );
}

/** Version 2 (2026-12-10) adds `way: "game"` (and its `giver`): a version 1 file reads as it is. */
export const SHOP: Versions<Shop> = { structure: "shop", current: 2, migrate: { 1: (o) => o }, read: readShop };

/** One shop file read: its value as JSON, its path for the messages. */
export function readShopFile(file: string, value: Json): Shop {
  return readFile(SHOP, file, value);
}
