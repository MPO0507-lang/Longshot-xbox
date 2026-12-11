// The minigames' catalog: the campaign's data/minigames, read through the data API, each prize's item checked
// against the campaign's items (a tier by its id) or taken as the game's (an item by its name). Shared code: the
// campaign reads it too (its NPCs' talks name a minigame, its debug page lists the wins flags).

import files from "../data/files.ts";

import { At, type Json, assetFiles, dataDir, parsed } from "../data/read.ts";
import { wants } from "../data/siblings.ts";
import type { Item } from "../items/item.ts";
import { campaignMap } from "../maps/names.ts";
import { type Minigame, readMinigameFile } from "./minigame.ts";
import { MODS } from "../data/mods.ts";

/** The minigames' folder of the campaign's data (`dataDir(MINIGAMES)`: `data/minigames` from the campaign). */
export const MINIGAMES = "minigames";

/** This submod: the campaign starts a round through it (its export `startRound`). */
export const MINIGAMES_MOD = MODS.minigames;

/** Every minigame file of the campaign's data, read: a round or (`way: "game"`) a game minigame (./game.ts). */
export const minigameFiles = (read: (file: string) => string = files.textSync): { file: string; value: Json }[] =>
  assetFiles(files.list, dataDir(MINIGAMES), "minigame").map((file) => ({ file, value: parsed(file, read(file)) }));

/** Whether a minigame file is a game minigame changed in place (`way: "game"`): no round of the campaign's. */
export const gameWay = (v: Json): boolean => typeof v === "object" && v !== null && !Array.isArray(v) && (v as { way?: Json }).way === "game";

export function readMinigames(items: readonly Item[], read: (file: string) => string = files.textSync): Minigame[] {
  const rounds = minigameFiles(read).filter((f) => !gameWay(f.value));
  return checked(rounds.map(({ file, value }) => ({ file, game: readMinigameFile(file, value) })), items);
}

function checked(read: { file: string; game: Minigame }[], items: readonly Item[]): Minigame[] {
  const tiers = new Set(items.flatMap((it) => it.tiers.map((t) => t.id)));
  const ids = new Map<string, string>();
  for (const { file, game } of read) {
    const other = ids.get(game.id);
    if (other) new At(file).field("id").fail(`the id "${game.id}" is ${other}'s too`);
    ids.set(game.id, file);
    // (what a minigame asks of a sibling mod: a round in one of the campaign's maps is measured from where the maps mod
    // laid it, a prize that is a tier of the campaign's is the items mod's. Refused by name when that mod is not in the
    // game; a round in a map of the game's own, a prize of the game's own or rupees, need no mod)
    if (game.map !== undefined && campaignMap(game.map)) wants(new At(file).field("map"), MODS.maps, `a round in the campaign map "${game.map}" (one in a map of the game's own, ZoraDomain, needs no maps mod)`);
    game.prizes.forEach((p, i) => {
      if (p.item && /^[a-z]/.test(p.item)) wants(new At(file).field("prizes").index(i).field("item"), MODS.items, `the tier "${p.item}" (a prize of the game's own, Item_Heart, or rupees, needs no items mod)`);
    });
    game.prizes.forEach((p, i) => {
      if (p.item && /^[a-z]/.test(p.item) && !tiers.has(p.item)) new At(file).field("prizes").index(i).field("item").fail(`"${p.item}" is no tier of the campaign's items`);
    });
  }
  return read.map((r) => r.game);
}

/** The campaign flag that counts a minigame's wins in the playthrough. */
export const winsFlag = (game: Minigame): string => `:wins.${game.id}`;

/** The prize a minigame's win owes, kept with the playthrough: which of its `prizes` (from 1), 0 when none is owed.
 *  Set by this submod at a win whose host tells it (its dialog's `when.won` trigger for that prize: the host speaks to
 *  Link at once and its talk gives it in the game's item-get), cleared by the dialogs submod once that talk is done. */
export const prizeFlag = (minigame: string): string => `:prize.${minigame}`;

/** Which of a minigame's prizes (from 1) its next win gives: its `prizes` in order, the last for every win after. */
export const prizeIndex = (game: Minigame, wins: number): number => Math.min(wins, game.prizes.length - 1) + 1;

/** An entry of this submod's registry "tellers" (`system/campaign-minigames:tellers`): a host's talk that
 *  gives a minigame's prize of that number (from 1) as a round is won. */
export type PrizeTeller = { readonly minigame: string; readonly prize: number };

/** This submod's event "won" (`system/campaign-minigames:won`): a round won whose prize of that number a
 *  teller gives; `:prize.<minigame>` is set to it already. */
export type PrizeWon = { readonly minigame: string; readonly prize: number };

/** What this submod exports (`load(MINIGAMES_MOD)`): a round of a minigame started for another mod (the campaign's
 *  talk: a yes to its host's question), `host` the key of its host's actor where Link is (its throw's hands);
 *  answers `null` once the round is on, else why it could not start. */
export type MinigamesLib = { startRound(id: string, host?: string | null): Promise<string | null> };
