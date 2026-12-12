// The dive game on screen: a HUD line while a round is on (what is left, the clock), and the debug page's section
// (each minigame: its wins, the next prize, Start / Stop, how the last round ended).

import { update } from "longshot/game";
import { Text, useGame } from "longshot/ui";
import { Button, Column, Grid, Section } from "longshot/ui/kit";

import * as log from "longshot/log";

import { hudLine } from "../vendor/@longshot/campaign-lib@0.1.0/dist/hud/client.js";
import type { Item } from "../vendor/@longshot/campaign-lib@0.1.0/dist/items/item.js";
import { cannotStart, current, lastOutcome, nextPrize, stopDive, wins } from "./dive.ts";
import type { Minigame, Prize } from "../vendor/@longshot/campaign-lib@0.1.0/dist/minigames/minigame.js";

const prizeText = (p: Prize | null): string =>
  !p
    ? "nothing"
    : [p.item ? `${p.item}${p.count > 1 ? ` x${p.count}` : ""}` : "", p.rupees ? `${p.rupees} rupees` : ""]
        .filter(Boolean)
        .join(" + ");

/** The dive round's line on the campaign's HUD (the hud submod) while one is on: what is picked up, the seconds left. */
export function startDiveHud(): void {
  update.on(() => {
    const r = current();
    hudLine("dive", r ? `${r.total - r.left} / ${r.total}   ${Math.ceil(r.secondsLeft)} s` : null);
  });
}

/** A round started as `startRound` starts one (once the maps are laid): why not, else null. */
export type Start = (id: string) => Promise<string | null>;

function GameRow({ campaign, game, start }: { campaign: readonly Item[]; game: Minigame; start: Start }) {
  const [n, why, on, prize] = useGame(
    () => [wins(game), cannotStart(game), current()?.id === game.id, nextPrize(game)] as const,
  );
  return (
    <>
      <Text>{game.id}</Text>
      <Text>{`${n} wins, next: ${prizeText(prize)}${why && !on ? `; cannot start: ${why}` : ""}`}</Text>
      {on ? (
        <Button label={`Stop ${game.id}`} onPress={() => stopDive(campaign)}>{`Stop ${game.id}`}</Button>
      ) : (
        <Button
          label={`Start ${game.id}`}
          disabled={why !== null}
          onPress={() =>
            void start(game.id).then(
              (w) => w && log.warn(`${game.id}: ${w}`),
              (e: unknown) => log.warn(`${game.id}: ${String(e)}`),
            )
          }
        >{`Start ${game.id}`}</Button>
      )}
    </>
  );
}

export function MinigamesPage({
  campaign,
  games,
  start,
}: {
  campaign: readonly Item[];
  games: readonly Minigame[];
  start: Start;
}) {
  const last = useGame(() => lastOutcome());
  return (
    <Section title="Minigames">
      <Column gap={8}>
        {games.length ? (
          <Grid columns={3} gap={8}>
            {games.map((g) => (
              <GameRow key={g.id} campaign={campaign} game={g} start={start} />
            ))}
          </Grid>
        ) : (
          <Text>No minigames in data/minigames.</Text>
        )}
        {last ? (
          <Text>{`Last round: ${last.won ? "won" : "lost"}, ${last.why}${last.won ? `; gave ${prizeText(last.prize)}` : ""}`}</Text>
        ) : null}
      </Column>
    </Section>
  );
}
