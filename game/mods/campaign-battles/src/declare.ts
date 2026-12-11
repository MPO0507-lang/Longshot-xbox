// The battles system's content part: each enemy of the campaign is a copy of its game enemy with its own life; an own
// enemy (`"from": "own"`) a copy of its carrier (`from` is it, once read: the package's battles/enemy.ts's DEFAULT_CARRIER when its
// data names none), its look hidden under the enemy's mesh when it is dressed (runtime.ts). A game enemy taken
// (`takes`) is changed in place: its stated life its own actor's (changeActor), nothing else here.

import { has } from "longshot";
import { actor, changeActor } from "longshot/content";
import * as log from "longshot/log";

import { gameId } from "../vendor/@longshot/campaign-lib@0.1.0/dist/items/catalog.js";
import type { Enemy, TakenEnemy } from "../vendor/@longshot/campaign-lib@0.1.0/dist/battles/enemy.js";

export function declareEnemies(enemies: readonly Enemy[]): { [id: string]: string } {
  const made: { [id: string]: string } = {};
  for (const e of enemies) {
    made[e.id] = actor({
      id: gameId(e.id),
      from: e.from,
      components: { Life: { "LifeParameters/MaxLife": e.stats.life } },
    });
  }
  return made;
}

/** The game's enemies taken (`takes`, enemy/3): each one's stated life its actor's own, changed in place
 *  (`changeActor`: every one of it, in every map, while the campaign is played). Its attack and guard are rules at
 *  run time (takes.ts); a file that states no life changes nothing here. Answers the actors changed. */
export function declareTaken(taken: readonly TakenEnemy[], change: typeof changeActor = changeActor): string[] {
  const out: string[] = [];
  const living = taken.filter((t) => t.stats.life !== undefined);
  if (living.length && !has("content.changeActor")) {
    log.warn(
      `battles: this game changes none of its own actors (content.changeActor): ${living.map((t) => t.takes).join(", ")} keep the game's life`,
    );
    return out;
  }
  for (const t of living) {
    change({ actor: t.takes, components: { Life: { "LifeParameters/MaxLife": t.stats.life! } } });
    out.push(t.takes);
  }
  return out;
}
