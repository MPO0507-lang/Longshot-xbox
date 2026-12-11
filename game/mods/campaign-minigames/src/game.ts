// The game's own minigames changed in place (minigame/2 `way: "game"`): each prize handed to the game at the start as
// a reward of its own (rules.rewards by what an event gives). Rewards are shared by several mods, a place one mod's:
// a prize another mod has, or a randomizer's rewards, stays the game's, said in the log.

import { has } from "longshot";
import * as log from "longshot/log";
import { rewards } from "longshot/rules";

import type { Item } from "../vendor/@longshot/campaign-lib@0.1.0/dist/items/item.js";
import { tierGameName } from "../vendor/@longshot/campaign-lib@0.1.0/dist/items/catalog.js";
import {
  type GameMinigame,
  type GamePrize,
  gameMapName,
  giverId,
} from "../vendor/@longshot/campaign-lib@0.1.0/dist/minigames/game.js";

/** What the game gives instead, by its actor's name: a tier is the item the items mod makes of it. */
export function prizeActor(p: GamePrize, campaign: readonly Item[] = []): string {
  for (const it of campaign) {
    const tier = it.tiers.find((x) => x.id === p.item);
    if (tier) return tierGameName(it, tier);
  }
  return p.item;
}

export type PrizeReward = {
  where: { gives: string; map: string; giver?: string };
  give: { item: string; count?: number };
};

/** The prizes handed to the game; how many were set. `given`: the tests' stand-in for the game's rewards. */
export function setGamePrizes(
  games: readonly GameMinigame[],
  campaign: readonly Item[] = [],
  given?: (r: PrizeReward) => unknown,
): number {
  if (!games.length) return 0;
  if (!given && !has("rules.rewards.add")) {
    log.warn(
      `minigames: this game sets no rewards (rules.rewards): ${games.map((g) => g.id).join(", ")} keep the game's own prizes`,
    );
    return 0;
  }
  const add = given ?? ((r: PrizeReward) => rewards.add(r));
  const set: string[] = [];
  for (const g of games) {
    for (const p of g.prizes) {
      const where = {
        gives: p.gives,
        map: gameMapName(g.map),
        ...(g.giver !== undefined ? { giver: giverId(g.giver) } : {}),
      };
      try {
        add({ where, give: { item: prizeActor(p, campaign), ...(p.count !== undefined ? { count: p.count } : {}) } });
        set.push(`${g.id} ${p.gives} -> ${p.item}`);
      } catch (e) {
        log.warn(`minigames: ${g.id}: ${p.gives} stays the game's prize: ${String(e)}`);
      }
    }
  }
  if (set.length)
    log.info(`minigames: ${set.length} of the game's minigame prizes give another thing: ${set.join(", ")}`);
  return set.length;
}
