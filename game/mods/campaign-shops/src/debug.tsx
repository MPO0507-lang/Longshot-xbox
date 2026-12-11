// The shops' debug page: each shop's offers, what is left, and whether the keeper offers it now.

import { Text, useGame } from "longshot/ui";
import { Column, Section } from "longshot/ui/kit";

import type { Item } from "../vendor/@longshot/campaign-lib@0.1.0/dist/items/item.js";
import { offerName } from "../vendor/@longshot/campaign-lib@0.1.0/dist/shops/catalog.js";
import type { Shop } from "../vendor/@longshot/campaign-lib@0.1.0/dist/shops/shop.js";
import { notOffered, sold } from "./runtime.ts";

/** One offer's line: what is left of it and whether it is offered, read from the game while the page is open (a
 *  purchase, a flag set, what Link holds: the line follows). */
function OfferLine({ items, shop, k }: { items: readonly Item[]; shop: Shop; k: number }) {
  const o = shop.offers[k];
  const now = useGame(
    () => `${o.stock === null ? "" : `, ${o.stock - sold(shop, k)} left`}, ${notOffered(shop, k) ?? "offered"}`,
  );
  const name = offerName(items, o);
  const goods = o.goods ? ` (${o.goods}, its ${o.slot})` : "";
  return (
    <Text>{`${typeof name === "string" ? name : (name.en ?? o.item)}${goods} x${o.count}: ${o.price} rupees${now}`}</Text>
  );
}

export function ShopsPage({ items, shops }: { items: readonly Item[]; shops: readonly Shop[] }) {
  return (
    <Section title="Shops">
      <Column gap={8}>
        {shops.length ? (
          shops.flatMap((s) => [
            <Text
              key={s.id}
            >{`${s.id} (${s.keeper ?? "no keeper"}): ${s.way === "shelf" ? `the game's shelf in ${s.map}` : s.way === "game" ? `the game's own shop in ${s.game!.map}, changed in place: ${s.game!.offers.map((o) => `${o.goods}${o.price !== undefined ? ` ${o.price} rupees` : ""}${o.placement !== undefined ? ` at ${o.placement}` : ""}`).join(", ") || "nothing"}` : "sold in the keeper's talk"}`}</Text>,
            ...s.offers.map((_, k) => <OfferLine key={`${s.id}.${k}`} items={items} shop={s} k={k} />),
          ])
        ) : (
          <Text>No shops in data/shops.</Text>
        )}
      </Column>
    </Section>
  );
}
