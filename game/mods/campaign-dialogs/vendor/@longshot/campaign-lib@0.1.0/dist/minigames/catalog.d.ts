import { type Json } from "../data/read.js";
import type { Item } from "../items/item.js";
import { type Minigame } from "./minigame.js";
/** The minigames' folder of the campaign's data (`dataDir(MINIGAMES)`: `data/minigames` from the campaign). */
export declare const MINIGAMES = "minigames";
/** This submod: the campaign starts a round through it (its export `startRound`). */
export declare const MINIGAMES_MOD: "system/campaign-minigames";
/** Every minigame file of the campaign's data, read: a round or (`way: "game"`) a game minigame (./game.ts). */
export declare const minigameFiles: (read?: (file: string) => string) => {
    file: string;
    value: Json;
}[];
/** Whether a minigame file is a game minigame changed in place (`way: "game"`): no round of the campaign's. */
export declare const gameWay: (v: Json) => boolean;
export declare function readMinigames(items: readonly Item[], read?: (file: string) => string): Minigame[];
/** The campaign flag that counts a minigame's wins in the playthrough. */
export declare const winsFlag: (game: Minigame) => string;
/** The prize a minigame's win owes, kept with the playthrough: which of its `prizes` (from 1), 0 when none is owed.
 *  Set by this submod at a win whose host tells it (its dialog's `when.won` trigger for that prize: the host speaks to
 *  Link at once and its talk gives it in the game's item-get), cleared by the dialogs submod once that talk is done. */
export declare const prizeFlag: (minigame: string) => string;
/** Which of a minigame's prizes (from 1) its next win gives: its `prizes` in order, the last for every win after. */
export declare const prizeIndex: (game: Minigame, wins: number) => number;
/** An entry of this submod's registry "tellers" (`system/campaign-minigames:tellers`): a host's talk that
 *  gives a minigame's prize of that number (from 1) as a round is won. */
export type PrizeTeller = {
    readonly minigame: string;
    readonly prize: number;
};
/** This submod's event "won" (`system/campaign-minigames:won`): a round won whose prize of that number a
 *  teller gives; `:prize.<minigame>` is set to it already. */
export type PrizeWon = {
    readonly minigame: string;
    readonly prize: number;
};
/** What this submod exports (`load(MINIGAMES_MOD)`): a round of a minigame started for another mod (the campaign's
 *  talk: a yes to its host's question), `host` the key of its host's actor where Link is (its throw's hands);
 *  answers `null` once the round is on, else why it could not start. */
export type MinigamesLib = {
    startRound(id: string, host?: string | null): Promise<string | null>;
};
