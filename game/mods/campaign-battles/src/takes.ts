// The game's enemies taken (`takes`, enemy/3: docs/enemy.md), at run time: a stated attack (its blows on Link times it)
// and guard (Link's hits on it times it) as rules of the game's on its type, every one of it in every map, while the
// campaign is played (its life is the content part's: declare.ts). A stat not stated sets no rule.

import { has } from "longshot";
import * as log from "longshot/log";
import { damageDealt, damageTaken } from "longshot/rules";

import type { TakenEnemy } from "../vendor/@longshot/campaign-lib@0.1.0/dist/battles/enemy.js";

/** Each taken enemy's stated attack and guard set as the game's damage rules. Answers what was set, `<actor> attack`
 *  or `<actor> guard`. */
export function ruleTaken(taken: readonly TakenEnemy[]): string[] {
  const ruled = taken.filter((t) => t.stats.attack !== undefined || t.stats.guard !== undefined);
  if (!ruled.length) return [];
  if (!has("rules.damageTaken.add")) {
    log.warn(
      `battles: this game has no damage rules: ${ruled.map((t) => t.takes).join(", ")} keep the game's attack and guard`,
    );
    return [];
  }
  const set: string[] = [];
  for (const t of ruled) {
    // (its blows, which the game marks as another's, by their owner's type: the same rule an enemy of the campaign's
    // has in a battle, runtime.ts, set here for every one of it)
    if (t.stats.attack !== undefined) {
      damageTaken.add({ scale: t.stats.attack, where: { sourceKind: "other", source: { owner: t.takes } } });
      set.push(`${t.takes} attack`);
    }
    if (t.stats.guard !== undefined) {
      damageDealt.add({ scale: t.stats.guard, where: { target: t.takes } });
      set.push(`${t.takes} guard`);
    }
  }
  log.info(`battles: the game's ${set.join(", ")} changed`);
  return set;
}
