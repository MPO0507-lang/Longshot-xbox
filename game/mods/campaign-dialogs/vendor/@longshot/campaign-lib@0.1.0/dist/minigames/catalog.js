// The minigames' catalog: the campaign's data/minigames, read through the data API, each prize's item checked
// against the campaign's items (a tier by its id) or taken as the game's (an item by its name). Shared code: the
// campaign reads it too (its NPCs' talks name a minigame, its debug page lists the wins flags).
import files from "../data/files.js";
import { At, assetFiles, dataDir, parsed } from "../data/read.js";
import { readMinigameFile } from "./minigame.js";
import { MODS } from "../data/mods.js";
/** The minigames' folder of the campaign's data (`dataDir(MINIGAMES)`: `data/minigames` from the campaign). */
export const MINIGAMES = "minigames";
/** This submod: the campaign starts a round through it (its export `startRound`). */
export const MINIGAMES_MOD = MODS.minigames;
const gameFiles = () => assetFiles(files.list, dataDir(MINIGAMES), "minigame");
export function readMinigames(items, read = files.textSync) {
    return checked(gameFiles().map((file) => ({ file, game: readMinigameFile(file, parsed(file, read(file))) })), items);
}
function checked(read, items) {
    const tiers = new Set(items.flatMap((it) => it.tiers.map((t) => t.id)));
    const ids = new Map();
    for (const { file, game } of read) {
        const other = ids.get(game.id);
        if (other)
            new At(file).field("id").fail(`the id "${game.id}" is ${other}'s too`);
        ids.set(game.id, file);
        game.prizes.forEach((p, i) => {
            if (p.item && /^[a-z]/.test(p.item) && !tiers.has(p.item))
                new At(file).field("prizes").index(i).field("item").fail(`"${p.item}" is no tier of the campaign's items`);
        });
    }
    return read.map((r) => r.game);
}
/** The campaign flag that counts a minigame's wins in the playthrough. */
export const winsFlag = (game) => `:wins.${game.id}`;
/** The prize a minigame's win owes, kept with the playthrough: which of its `prizes` (from 1), 0 when none is owed.
 *  Set by this submod at a win whose host tells it (its dialog's `when.won` trigger for that prize: the host speaks to
 *  Link at once and its talk gives it in the game's item-get), cleared by the dialogs submod once that talk is done. */
export const prizeFlag = (minigame) => `:prize.${minigame}`;
/** Which of a minigame's prizes (from 1) its next win gives: its `prizes` in order, the last for every win after. */
export const prizeIndex = (game, wins) => Math.min(wins, game.prizes.length - 1) + 1;
