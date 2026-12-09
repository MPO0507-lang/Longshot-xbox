// The battles system's content part: each enemy of the campaign is a copy of its game enemy with its own life; an own
// enemy (`"from": "own"`) a copy of its carrier (`from` is it, once read: the package's battles/enemy.ts's DEFAULT_CARRIER when its
// data names none), its look hidden under the enemy's mesh when it is dressed (runtime.ts).

import { actor } from "longshot/content";

import { gameId } from "../vendor/@longshot/campaign-lib@0.1.0/dist/items/catalog.js";
import type { Enemy } from "@longshot/campaign-lib/battles/enemy";

export function declareEnemies(enemies: readonly Enemy[]): { [id: string]: string } {
  const made: { [id: string]: string } = {};
  for (const e of enemies) {
    made[e.id] = actor({ id: gameId(e.id), from: e.from, components: { Life: { "LifeParameters/MaxLife": e.stats.life } } });
  }
  return made;
}
