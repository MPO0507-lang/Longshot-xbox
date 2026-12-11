// A game minigame changed in place (minigame/2 `way: "game"`, game/mods/campaign-minigames/docs/minigame.md): one of the game's own
// minigames, where the game has it; only its prizes change, each the item the game's event gives given as another
// (Longshot's rules.rewards by what an event gives). The minigames mod alone reads these (the campaign's rounds are
// ./catalog.ts's), so the other mods do not carry this reader.

import files from "../data/files.ts";
import { At, GAME_NAME, ID, type Json, type Localized, type Versions, list, localized, number, object, optional, readFile, text } from "../data/read.ts";
import { wants } from "../data/siblings.ts";
import { MODS } from "../data/mods.ts";
import type { Item } from "../items/item.ts";
import { gameWay, minigameFiles } from "./catalog.ts";
import type { Minigame } from "./minigame.ts";

/** A prize changed: what the game's event gives (`gives`) given as `item` (a tier of the campaign's by its id, or the
 *  game's item by its name), `count` of it (left out: the event's own count). */
export type GamePrize = { readonly gives: string; readonly item: string; readonly count?: number };

export type GameMinigame = {
  readonly id: string;
  readonly name: Localized;
  readonly way: "game";
  /** The game's host, by its actor's name: for your own reading. */
  readonly host?: string;
  /** The game map it is played in, with its age (`ZoraDomain_Child`): its prizes change in that map alone. */
  readonly map: string;
  /** The host's placement (`0x...`): its prizes change when that host gives them alone. */
  readonly giver?: string;
  readonly prizes: readonly GamePrize[];
};

/** A game map's name with its age (`ZoraDomain_Child`), as the game's files name it (as a game shop's `map`). */
const GAME_MAP = /^[A-Z][A-Za-z0-9]*(_[A-Za-z0-9]+)*_(Child|Adult)(_(Alternative|MQ))?$/;
/** A placement's `Hash` (`0x...`), as the catalog tool writes it. */
const HASH = /^0x[0-9a-f]{1,16}$/;
/** A round's fields: a game minigame keeps the game's own. */
const ROUND_ONLY = ["kind", "fee", "time", "origin", "targets", "requires", "throw", "music", "win", "lose"];

/** The map's name as the game plays it (`state().map`, what Longshot's rules name a map by): without its age. */
export const gameMapName = (map: string): string => map.replace(/_(Alternative|MQ)$/, "").replace(/_(Child|Adult)$/, "");
/** A placement hash as Longshot's rules take a giver: 16 hex digits, no `0x`. */
export const giverId = (hash: string): string => hash.slice(2).padStart(16, "0");

function readGamePrize(v: Json, at: At): GamePrize {
  const o = object(v, at, ["gives", "item", "count", "rupees"]);
  if (o.rupees !== undefined) at.field("rupees").fail("is a round's prize: a game minigame's event gives an item (give a rupee item)");
  const gives = text(o.gives ?? at.field("gives").fail("wants the item the game's event gives as the prize (Item_Scale_Silver)"), at.field("gives"), { pattern: GAME_NAME });
  const item = text(o.item ?? at.field("item").fail("wants what it gives instead: a tier of the campaign's or an item of the game's"), at.field("item"));
  if (!ID.test(item) && !GAME_NAME.test(item)) at.field("item").fail(`"${item}" is neither a tier of the campaign's nor an item of the game's`);
  const count = optional(o, "count", at, (x, a) => number(x, a, { min: 1, max: 999, whole: true }));
  return { gives, item, ...(count !== undefined ? { count } : {}) };
}

function readGameMinigame(o: { readonly [key: string]: Json }, at: At): GameMinigame {
  object(o, at, ["format", "id", "name", "way", "host", "map", "giver", "prizes", ...ROUND_ONLY]);
  if (o.way !== "game") at.field("way").fail('wants "game" (a round of the campaign\'s is ./minigame.ts\'s)');
  for (const k of ROUND_ONLY) if (o[k] !== undefined) at.field(k).fail(`is a round's: a game minigame (way "game") keeps the game's own`);
  const host = optional(o, "host", at, (x, a) => text(x, a, { pattern: GAME_NAME }));
  if (host !== undefined && !/^[A-Z]/.test(host)) at.field("host").fail("is the game's own host, by its actor's name (Npc_Zora_002)");
  const giver = optional(o, "giver", at, (x, a) => text(x, a, { pattern: HASH }));
  const prizes = list(o.prizes, at.field("prizes"), { min: 1, max: 8 }).map((x, i) => readGamePrize(x, at.field("prizes").index(i)));
  prizes.forEach((p, i) => {
    const other = prizes.findIndex((q) => q.gives === p.gives);
    if (other < i) at.field("prizes").index(i).field("gives").fail(`is prize ${other}'s too: one prize an item the game gives`);
  });
  return {
    id: text(o.id, at.field("id"), { pattern: ID, max: 40 }),
    name: localized(o.name ?? at.field("name").fail("wants its name"), at.field("name")),
    way: "game",
    ...(host !== undefined ? { host } : {}),
    map: text(o.map ?? at.field("map").fail("wants the game map it is played in, with its age (ZoraDomain_Child)"), at.field("map"), { pattern: GAME_MAP }),
    ...(giver !== undefined ? { giver } : {}),
    prizes,
  };
}

const GAME_MINIGAME: Versions<GameMinigame> = { structure: "minigame", current: 2, migrate: { 1: (o) => o }, read: readGameMinigame };

export function readGameMinigameFile(file: string, value: Json): GameMinigame {
  return readFile(GAME_MINIGAME, file, value);
}

/** The campaign's game minigames, checked: a tier prize is the items mod's and the campaign's; an id is no other
 *  minigame's (`rounds`, the campaign's own); two files changing one prize (its `gives`, map and giver) are refused. */
export function readGameMinigames(items: readonly Item[], rounds: readonly Minigame[], read: (file: string) => string = files.textSync): GameMinigame[] {
  const tiers = new Set(items.flatMap((it) => it.tiers.map((t) => t.id)));
  const ids = new Set(rounds.map((r) => r.id));
  const prizes = new Map<string, string>();
  return minigameFiles(read)
    .filter((f) => gameWay(f.value))
    .map(({ file, value }) => {
      const g = readGameMinigameFile(file, value);
      const at = new At(file);
      if (ids.has(g.id)) at.field("id").fail(`the id "${g.id}" is another minigame's too`);
      ids.add(g.id);
      g.prizes.forEach((p, i) => {
        const pat = at.field("prizes").index(i);
        if (/^[a-z]/.test(p.item)) {
          wants(pat.field("item"), MODS.items, `the tier "${p.item}" (a prize of the game's own, Item_Heart, needs no items mod)`);
          if (!tiers.has(p.item)) pat.field("item").fail(`"${p.item}" is no tier of the campaign's items`);
        }
        const key = `${g.map} ${g.giver ?? ""} ${p.gives}`;
        const other = prizes.get(key);
        if (other) pat.field("gives").fail(`is ${other}'s prize too (the same map and giver): one file a prize`);
        prizes.set(key, file);
      });
      return g;
    });
}
