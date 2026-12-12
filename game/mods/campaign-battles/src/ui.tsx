// The battles on screen: a HUD line while one is on (its wave, the foes left), and the debug page's section (each
// encounter: its wins, Start / Stop, how the last one ended).

import { has } from "longshot";
import * as log from "longshot/log";
import player from "longshot/player";
import { update } from "longshot/game";
import { Text, useGame, useState } from "longshot/ui";
import { Button, Column, Grid, Section } from "longshot/ui/kit";

import { onGround } from "../vendor/@longshot/campaign-lib@0.1.0/dist/data/ground.js";
import { hudLine } from "../vendor/@longshot/campaign-lib@0.1.0/dist/hud/client.js";
import type { Item } from "../vendor/@longshot/campaign-lib@0.1.0/dist/items/item.js";
import type { Encounter } from "../vendor/@longshot/campaign-lib@0.1.0/dist/battles/encounter.js";
import type { Enemy } from "../vendor/@longshot/campaign-lib@0.1.0/dist/battles/enemy.js";
import { cannotStart, current, lastOutcome, startEncounter, stopEncounter, wins } from "./runtime.ts";

/** The battle's line on the campaign's HUD (the hud submod) while one is on: its wave, the foes left. */
export function startBattleHud(): void {
  update.on(() => {
    const b = current();
    hudLine("battle", b ? `Wave ${b.wave} / ${b.waves}   ${b.left} left` : null);
  });
}

function Row({ campaign, enc, enemies }: { campaign: readonly Item[]; enc: Encounter; enemies: readonly Enemy[] }) {
  const [n, why, on] = useGame(() => [wins(enc), cannotStart(enc), current()?.id === enc.id] as const);
  return (
    <>
      <Text>{enc.id}</Text>
      <Text>{`${n} wins; ${enc.waves.length} waves in ${enc.arena.map}`}</Text>
      {on ? (
        <Button label={`Stop ${enc.id}`} onPress={() => stopEncounter(campaign)}>{`Stop ${enc.id}`}</Button>
      ) : (
        <Button
          label={`Start ${enc.id}`}
          disabled={why !== null}
          onPress={() => void startEncounter(campaign, enc, enemies)}
        >{`Start ${enc.id}`}</Button>
      )}
    </>
  );
}

/** The navmesh the foes and the Stalfos's landing are put on: whether the game answers, and the ground under Link. */
function GroundCheck() {
  const [said, setSaid] = useState("");
  const check = async (): Promise<string> => {
    const at = player.state()?.position;
    if (!at) return "no Link";
    const g = await onGround(at);
    const d = Math.hypot(g.x - at.x, g.y - at.y, g.z - at.z);
    const line = `ground under Link: ${[g.x, g.y, g.z].map((v) => v.toFixed(2)).join(", ")} (${d.toFixed(2)} m from him)`;
    log.info(line);
    return line;
  };
  return (
    <Column gap={4}>
      <Text>
        {has("nav.closest")
          ? "Navmesh: the game answers; foes spawn and the Stalfos lands on its ground."
          : "Navmesh: not in this game build; foes spawn at the data's spots."}
      </Text>
      <Button label="Ground under Link" onPress={() => void check().then(setSaid)}>
        Ground under Link
      </Button>
      {said ? <Text>{said}</Text> : null}
    </Column>
  );
}

export function BattlesPage({
  campaign,
  encounters,
  enemies,
}: {
  campaign: readonly Item[];
  encounters: readonly Encounter[];
  enemies: readonly Enemy[];
}) {
  const last = useGame(() => lastOutcome());
  return (
    <Section title="Battles">
      <Column gap={8}>
        {encounters.length ? (
          <Grid columns={3} gap={8}>
            {encounters.map((e) => (
              <Row key={e.id} campaign={campaign} enc={e} enemies={enemies} />
            ))}
          </Grid>
        ) : (
          <Text>No encounters in the campaign's data/encounters.</Text>
        )}
        {last ? <Text>{`Last battle: ${last.won ? "won" : "lost"}, ${last.why}`}</Text> : null}
        <GroundCheck />
      </Column>
    </Section>
  );
}
