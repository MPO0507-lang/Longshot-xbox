// The shops system's runtime: a keeper sells in its own talk (game/mods/campaign-dialogs/src/sale.ts, made by the dialogs); here, what the talk cannot know.
// While the game plays, each offer's hide flag is kept up (sold out, or its flags not all set: its answer is hidden in
// the keeper's question), and an offer's bought flag, set by the talk once it is paid for, gives the item (the game's
// own item get) and counts the purchase with the playthrough. The talk takes the rupees itself.
// A shelf shop (the game's own: shared/shelf.ts) sells through the game; here each goods' flag is kept (there while
// its offer is offered, the sold-out board once it is sold out), the offers' prices are handed to the game once Link
// is at the keeper (rules.prices, in that map), and a purchase there (the game's item get, `bought`) is counted.

import { has } from "longshot";
import { list } from "longshot/actors";
import * as items from "longshot/items";
import { flags, state, update } from "longshot/game";
import * as log from "longshot/log";
import player from "longshot/player";
import { prices } from "longshot/rules";

import { word } from "../vendor/@longshot/campaign-lib@0.1.0/dist/data/names.js";
import { MODS } from "../vendor/@longshot/campaign-lib@0.1.0/dist/data/mods.js";
import { gameId } from "../vendor/@longshot/campaign-lib@0.1.0/dist/items/catalog.js";
import { shelfFlag, soldOutFlag } from "../vendor/@longshot/campaign-lib@0.1.0/dist/shops/shelf.js";

import type { Item } from "../vendor/@longshot/campaign-lib@0.1.0/dist/items/item.js";
import { giveItem } from "../vendor/@longshot/campaign-lib@0.1.0/dist/items/purse.js";
import { flagsKept, getFlag, setFlag } from "../vendor/@longshot/campaign-lib@0.1.0/dist/flags/client.js";
import { soldFlag } from "../vendor/@longshot/campaign-lib@0.1.0/dist/shops/catalog.js";
import type { Shop } from "../vendor/@longshot/campaign-lib@0.1.0/dist/shops/shop.js";
import { giverId, goodsPresence } from "../vendor/@longshot/campaign-lib@0.1.0/dist/shops/shop.js";
import { flagSet, keepPresence } from "../vendor/@longshot/campaign-lib@0.1.0/dist/data/keep-presence.js";
import { saleNames } from "../vendor/@longshot/campaign-lib@0.1.0/dist/shops/sale.js";

/** Seconds between two updates of the hide flags. */
const EVERY = 0.2;

/** How many of offer `k` were bought (0 for an offer with no stock). */
export const sold = (shop: Shop, k: number): number =>
  shop.offers[k].stock === null ? 0 : getFlag(`:${soldFlag(shop, k)}`);

/** Whether offer `k` is on the shelf: its flags set, and what carries its item held. */
export const shown = (shop: Shop, k: number): boolean =>
  shop.offers[k].requires.every((f) => getFlag(f) !== 0) && shop.offers[k].needs.every((n) => (items.held(n) ?? 0) > 0);

/** Why offer `k` is not offered now, `null` when the keeper offers it. */
export function notOffered(shop: Shop, k: number): string | null {
  const o = shop.offers[k];
  if (!o) return "no such offer";
  if (!o.requires.every((f) => getFlag(f) !== 0)) return "not on the shelf yet";
  if (!shown(shop, k)) return `Link has nothing to carry it (needs ${o.needs.join(", ")})`;
  if (o.stock !== null && sold(shop, k) >= o.stock) return "sold out";
  return null;
}

const read = (id: string): number => {
  try {
    return flags.get(`:${id}`);
  } catch {
    return 0;
  }
};
const write = (id: string, v: number): void => {
  try {
    if (read(id) !== v) flags.set(`:${id}`, v);
  } catch {
    // (a flag the game does not have: the talk that reads it is not either)
  }
};

/** Offer `k` of shop `s` paid for in its keeper's talk: the purchase counted, the item given. */
export function bought(campaign: readonly Item[], shop: Shop, k: number): void {
  const o = shop.offers[k];
  // (no flags mod in the game: nothing counts a purchase, said once at the start)
  if (o.stock !== null && flagsKept() && !setFlag(`:${soldFlag(shop, k)}`, sold(shop, k) + 1))
    log.warn(`${shop.id}: no playthrough to count the purchase in`);
  giveItem(campaign, o.item, o.count);
  log.info(`${shop.id}: bought ${o.count} ${o.item} for ${o.price}`);
}

/** The maps submod (it makes the campaign's maps): their game names begin with its word (@longshot/campaign-lib/maps/names). */
const MAPS_MOD = MODS.maps;
/** Link is at a shelf when its keeper stands this near him (metres): its counter, its goods behind. */
export const AT_SHELF = 6;

/** The shelf shop whose keeper stands by Link now, in one of the campaign's maps (`map`: `state().map`); null when
 *  none. Several shelves may be kept by the same shopkeeper of the game's, each in its own map: the one whose map this
 *  is (`shelfOf`). */
export function shelfHere(shops: readonly Shop[], map: string | null): Shop | null {
  if (!map || !map.startsWith(`${word(MAPS_MOD)}_`)) return null;
  const at = player.state()?.position;
  if (!at) return null;
  const near = list({ near: { position: at, within: AT_SHELF }, nearest: true, limit: 32 });
  return shelfOf(
    shops.filter((s) => s.way === "shelf" && near.some((a) => String(a.file) === s.keeper)),
    map,
  );
}

/** Of the shelves kept by the shopkeeper standing by Link (`here`, in the campaign's order), the one of the map he is
 *  in: a campaign map's name in the game ends with its id's name there (`ember-mine`: `<word>_EmberMine`). Where none
 *  is told so (a map joined to others is named after its group's first map), the first, as with one shelf. */
export function shelfOf(here: readonly Shop[], map: string): Shop | null {
  return here.find((s) => s.map !== undefined && map.endsWith(`_${gameId(s.map)}`)) ?? here[0] ?? null;
}

/** A shelf's prices handed to the game for the map it is in (`map`): each offer's by its goods (the game's offer names
 *  its goods' actor), and by its item where no other offer of the shop sells it. Answers how many were added: none
 *  in a build without rules.prices, where the goods ask the game's own prices. */
export function priceShelf(shop: Shop, map: string): number {
  if (!has("rules.prices.add")) return 0;
  let n = 0;
  shop.offers.forEach((o) => {
    prices.add({ where: { item: o.goods!, map }, price: o.price });
    n++;
    if (shop.offers.filter((x) => x.item === o.item).length === 1) {
      prices.add({ where: { item: o.item, map }, price: o.price });
      n++;
    }
  });
  return n;
}

/** A game shop's prices (`way: "game"`) handed to the game: each priced goods by its name, and by its item where no
 *  other priced offer of the shop names it, in the shop's map (and at its keeper's placement, `giver`). The map is the
 *  file's, with its age (`KokiriForest_Child`): rules.prices matches the map as `state().map` names it, and a name
 *  without the age matches no map (a shop of both ages is two files, one a map). Goods it only names keep the game's
 *  price; a swapped goods' (an offer with a `placement`) price is not handed, and the log says so. Answers how many were added: none in a build without rules.prices, nor one another mod has (said in the
 *  log). */
export function priceGameShop(
  shop: Shop,
  given?: (rule: { where: { item: string; map: string; giver?: string }; price: number }) => unknown,
): number {
  const g = shop.game;
  if (!g) return 0;
  const priced = g.offers.filter((o) => o.price !== undefined);
  // (a swapped goods (an offer with a `placement`) is priced by the keeper's list entry at its place, which still names
  // the goods the game had there: a rule by its own name or item never reaches it, and would price any other place
  // whose entry has that name. Its price goes on an offer of the game's goods there: docs/shop.md)
  for (const o of priced) {
    if (o.placement !== undefined)
      log.warn(
        `${shop.id}: ${o.goods} at ${o.placement}: its price is not handed (the place keeps the price of the goods the game had there: state it on an offer of those goods)`,
      );
  }
  const handed = priced.filter((o) => o.placement === undefined);
  if (!handed.length) return 0;
  if (!given && !has("rules.prices.add")) {
    log.warn(`${shop.id}: this game sets no prices (rules.prices): its goods keep the game's prices`);
    return 0;
  }
  // (`given`: the tests' stand-in for the game's prices)
  const add = given ?? ((r: Parameters<typeof prices.add>[0]) => prices.add(r));
  const where = { map: g.map, ...(g.giver !== undefined ? { giver: giverId(g.giver) } : {}) };
  let n = 0;
  const one = (item: string, price: number) => {
    try {
      add({ where: { item, ...where }, price });
      n++;
    } catch (e) {
      // (another mod's price for it, or a randomizer's prices: the game's price stays)
      log.warn(`${shop.id}: the price of ${item} is not handed to the game: ${String(e)}`);
    }
  };
  for (const o of handed) {
    one(o.goods, o.price!);
    if (o.item !== undefined && handed.filter((x) => x.item === o.item).length === 1) one(o.item, o.price!);
  }
  return n;
}

/** A purchase at a shelf (the game's item get of `item`, bought): the first of its offers of that item with a stock
 *  not sold out counted. Answers the offer, or null when none counts it. */
export function boughtAtShelf(shop: Shop, item: string): number | null {
  const k = shop.offers.findIndex((o, k) => o.item === item && o.stock !== null && sold(shop, k) < o.stock);
  if (k < 0) return null;
  if (flagsKept() && !setFlag(`:${soldFlag(shop, k)}`, sold(shop, k) + 1))
    log.warn(`${shop.id}: no playthrough to count the purchase in`);
  log.info(`${shop.id}: bought ${shop.offers[k].item} at the shelf (${sold(shop, k)} of ${shop.offers[k].stock})`);
  return k;
}

/** Each shelf's goods and sold-out boards by their flags (the placements' Presence): goods while offered. */
export function keepShelves(shops: readonly Shop[]): void {
  for (const shop of shops) {
    if (shop.way !== "shelf") continue;
    shop.offers.forEach((o, k) => {
      const on = notOffered(shop, k) === null ? 1 : 0;
      if (getFlag(`:${shelfFlag(shop, k)}`) !== on) setFlag(`:${shelfFlag(shop, k)}`, on);
      if (o.stock === null) return;
      const out = sold(shop, k) >= o.stock ? 1 : 0;
      if (getFlag(`:${soldOutFlag(shop, k)}`) !== out) setFlag(`:${soldOutFlag(shop, k)}`, out);
    });
  }
}

/** The shops kept for their keepers' talks (`shops` in the campaign's order: their place is their flags' number), and
 *  the shelves for the game's shop. */
export function startShops(campaign: readonly Item[], shops: readonly Shop[]): void {
  // (the game's own shops changed in place: their prices handed to the game once, at the start; their goods set out
  // by the content module)
  for (const shop of shops) {
    if (shop.way !== "game") continue;
    const n = priceGameShop(shop);
    if (n) log.info(`${shop.id}: ${n} prices handed to the game in ${shop.game!.map}`);
  }
  // (a game shop's goods on the shelf only under flags (`requires`): taken away as the map loads while one is clear)
  const kept = goodsPresence(shops, flagSet);
  keepPresence("shops", kept);
  if (kept.length) log.info(`shops: ${kept.length} goods of the game's shops on the shelf by flags`);
  // (a campaign with no shop of its own sale: nothing to keep, nothing asked of the game each frame)
  if (!shops.some((s) => s.way !== "game")) return;
  // (said once, with what it means here; the flags' client says the rest)
  if (!flagsKept()) {
    const stocked = shops.some((s) => s.offers.some((o) => o.stock !== null));
    const waiting = shops.some((s) => s.offers.some((o) => o.requires.some((f) => f.startsWith(":"))));
    log.info(
      `shops: no flags mod: a purchase is not counted${stocked ? " (an offer's stock never runs out)" : ""}${waiting ? "; an offer that requires a campaign flag is never on the shelf" : ""}`,
    );
  }
  // (a bought flag gives once as it goes from 0 to 1, should the script fail to clear it)
  const last = new Map<string, number>();
  let wait = 0;
  let faults = 0;
  // (the maps each shelf's prices were handed to the game for: once a map)
  const priced = new Set<string>();
  // (the shelf Link stands at, as of the last look: a purchase is counted there)
  let at: Shop | null = null;
  if (shops.some((s) => s.way === "shelf")) {
    items.granted.on((e) => {
      try {
        if (e.reason !== "bought" || e.mod || !at) return;
        boughtAtShelf(at, e.item);
      } catch (err) {
        if (faults++ < 5) log.error(`shops: ${String(err)}`);
      }
    });
  }
  update.on((e) => {
    // (the game's flags are the playthrough's: none on the title screen)
    if (state().mode !== "play") return;
    try {
      shops.forEach(
        (shop, s) =>
          shop.way === "talk" &&
          shop.offers.forEach((_, k) => {
            const id = saleNames.bought(s, k);
            const v = read(id);
            const was = last.get(id) ?? 0;
            last.set(id, v);
            if (v === 0 || was !== 0) return;
            write(id, 0);
            bought(campaign, shop, k);
          }),
      );
      wait -= e.dt;
      if (wait > 0) return;
      wait = EVERY;
      shops.forEach(
        (shop, s) =>
          shop.way === "talk" &&
          shop.offers.forEach((_, k) => write(saleNames.hide(s, k), notOffered(shop, k) === null ? 0 : 1)),
      );
      if (!shops.some((x) => x.way === "shelf")) return;
      keepShelves(shops);
      const map = state().map ?? null;
      at = shelfHere(shops, map);
      if (at && map && !priced.has(`${at.id}@${map}`)) {
        priced.add(`${at.id}@${map}`);
        const n = priceShelf(at, map);
        log.info(
          n
            ? `${at.id}: ${n} prices handed to the game in ${map}`
            : `${at.id}: the goods ask the game's own prices in ${map} (this build has no rules.prices)`,
        );
      }
    } catch (err) {
      if (faults++ < 5) log.error(`shops: ${String(err)}`);
    }
  });
}
