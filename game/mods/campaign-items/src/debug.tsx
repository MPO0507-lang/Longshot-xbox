// The items system's debug page (the Mods tab's Open debug page, while the campaign is played): every item of the
// campaign, its tiers with their stats and what Link holds, and buttons to give or take a tier and to upgrade, so
// each tier and each upgrade path can be tried in the game without playing up to it. A tier with a spin halo has a
// Halo button: its burst played at Link now, as the spin attack plays it (hold the sword button, then let go).

import items from "longshot/items";
import { Text, useGame, useState } from "longshot/ui";
import { Button, Column, Grid, Row, Section } from "longshot/ui/kit";

import { own } from "../vendor/@longshot/campaign-lib@0.1.0/dist/items/catalog.js";
import type { Item, Tier } from "../vendor/@longshot/campaign-lib@0.1.0/dist/items/item.js";
import { CHARGE, burst, haloNow } from "./halo.ts";
import { blocked, heldOf, statsLine, tierOf, upgrade } from "./runtime.ts";

/** A text in the player's language, English for now (the page is the author's). */
const en = (t: string | { readonly [l: string]: string }): string => (typeof t === "string" ? t : t.en);

function ItemSection({ it, all }: { it: Item; all: readonly Item[] }) {
  const [said, setSaid] = useState("");
  const at = useGame(() => tierOf(it));
  const next = at === null ? null : at + 1;
  const why = useGame(() => (next !== null && next < it.tiers.length ? blocked(it, next, all) : "the last tier"));
  const cells = ["Tier", "Stats", "Held", "", "", "Spin halo"].map((h, k) => <Text key={`h${k}`}>{h}</Text>);
  it.tiers.forEach((t, k) => {
    cells.push(<Text key={`n${k}`}>{`${k + 1}. ${en(t.name)}`}</Text>);
    cells.push(<Text key={`s${k}`}>{statsLine(t.stats)}</Text>);
    cells.push(<HeldCell key={`c${k}`} tier={t} />);
    cells.push(
      <Button key={`g${k}`} label={`Give ${t.id}`} onPress={() => void items.grant(own(t))}>{`Give ${t.id}`}</Button>,
    );
    cells.push(
      <Button
        key={`t${k}`}
        label={`Take ${t.id}`}
        onPress={() => setSaid(items.remove(own(t)) ? "" : "not now")}
      >{`Take ${t.id}`}</Button>,
    );
    const spin = t.effects.spin;
    cells.push(
      spin ? (
        <Button
          key={`halo${k}`}
          label={`Halo ${t.id} (${spin.size} m)`}
          onPress={() => burst(spin)}
        >{`Halo ${t.id} (${spin.size} m)`}</Button>
      ) : (
        <Text key={`halo${k}`}>none</Text>
      ),
    );
  });
  return (
    <Section title={`${it.id} (${it.kind}, on ${it.from})`}>
      <Column gap={8}>
        <Grid columns={6} gap={8}>
          {cells}
        </Grid>
        {it.tiers.some((t) => t.effects.spin) ? <HaloLine /> : null}
        <Row gap={12}>
          <Button
            label={`Upgrade ${it.id}`}
            disabled={why !== null}
            onPress={() => void upgrade(it, all).then((w) => setSaid(w ?? "upgraded"))}
          >{`Upgrade ${it.id}`}</Button>
          <Text>
            {at === null ? "No save is loaded." : why === null ? `Next: ${it.tiers[next!].id}` : `Next: ${why}`}
          </Text>
          {said ? <Text>{said}</Text> : null}
        </Row>
      </Column>
    </Section>
  );
}

function HaloLine() {
  const h = useGame(() => haloNow());
  return (
    <Text>
      {`Spin halo: hold the sword button ${CHARGE} s, then let go. ` +
        (h ? `Now: ${h.phase}, ${h.radius.toFixed(1)} m out.` : "Now: none.")}
    </Text>
  );
}

function HeldCell({ tier }: { tier: Tier }) {
  const n = useGame(() => heldOf(tier));
  return <Text>{n === null ? "?" : String(n)}</Text>;
}

export function ItemsPage({ items: list }: { items: readonly Item[] }) {
  return (
    <Column gap={16}>
      {list.length ? (
        list.map((it) => <ItemSection key={it.id} it={it} all={list} />)
      ) : (
        <Text>No items in data/items.</Text>
      )}
    </Column>
  );
}
