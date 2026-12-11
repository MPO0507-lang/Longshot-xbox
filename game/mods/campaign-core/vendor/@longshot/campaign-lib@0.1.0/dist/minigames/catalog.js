import files from "../data/files.js";
import { At, assetFiles, dataDir, parsed } from "../data/read.js";
import { wants } from "../data/siblings.js";
import { campaignMap } from "../maps/names.js";
import { readMinigameFile } from "./minigame.js";
import { MODS } from "../data/mods.js";
export const MINIGAMES = "minigames";
export const MINIGAMES_MOD = MODS.minigames;
export const minigameFiles = (read = files.textSync) => assetFiles(files.list, dataDir(MINIGAMES), "minigame").map((file) => ({ file, value: parsed(file, read(file)) }));
export const gameWay = (v) => typeof v === "object" && v !== null && !Array.isArray(v) && v.way === "game";
export function readMinigames(items, read = files.textSync) {
    const rounds = minigameFiles(read).filter((f) => !gameWay(f.value));
    return checked(rounds.map(({ file, value }) => ({ file, game: readMinigameFile(file, value) })), items);
}
function checked(read, items) {
    const tiers = new Set(items.flatMap((it) => it.tiers.map((t) => t.id)));
    const ids = new Map();
    for (const { file, game } of read) {
        const other = ids.get(game.id);
        if (other)
            new At(file).field("id").fail(`the id "${game.id}" is ${other}'s too`);
        ids.set(game.id, file);
        if (game.map !== undefined && campaignMap(game.map))
            wants(new At(file).field("map"), MODS.maps, `a round in the campaign map "${game.map}" (one in a map of the game's own, ZoraDomain, needs no maps mod)`);
        game.prizes.forEach((p, i) => {
            if (p.item && /^[a-z]/.test(p.item))
                wants(new At(file).field("prizes").index(i).field("item"), MODS.items, `the tier "${p.item}" (a prize of the game's own, Item_Heart, or rupees, needs no items mod)`);
        });
        game.prizes.forEach((p, i) => {
            if (p.item && /^[a-z]/.test(p.item) && !tiers.has(p.item))
                new At(file).field("prizes").index(i).field("item").fail(`"${p.item}" is no tier of the campaign's items`);
        });
    }
    return read.map((r) => r.game);
}
export const winsFlag = (game) => `:wins.${game.id}`;
export const prizeFlag = (minigame) => `:prize.${minigame}`;
export const prizeIndex = (game, wins) => Math.min(wins, game.prizes.length - 1) + 1;
