import files from "../data/files.js";
import { assetFiles, dataDir, parsed } from "../data/read.js";
import { checkCatalog, readItemFile } from "./item.js";
import { MODS } from "../data/mods.js";
export const ITEMS = "items";
export function readItems(read = files.textSync) {
    return checked(itemFiles().map((file) => ({ file, item: readItemFile(file, parsed(file, read(file))) })));
}
const itemFiles = () => assetFiles(files.list, dataDir(ITEMS), "item");
export function namedFiles(it) {
    const named = [
        it.mesh,
        it.shown,
        ...it.tiers.flatMap((t) => [
            ...(typeof t.icon === "object" ? [t.icon.file, t.icon.shadow] : [t.icon]),
            t.mesh,
            t.model?.gltf,
            ...Object.values(t.model?.skin ?? {}),
            ...Object.values(t.animations),
            ...Object.values(t.effects).flatMap((e) => [e?.image, e?.mesh]),
            t.shot?.mesh,
            t.shot?.ice?.rig,
        ]),
    ];
    return named.filter((f) => f !== undefined);
}
function checked(read) {
    checkCatalog(read);
    for (const { file, item: it } of read) {
        for (const f of namedFiles(it))
            if (!files.exists(f))
                throw new Error(`${file}: names ${f}, which the campaign does not have`);
    }
    return read.map((r) => r.item);
}
export function gameId(id) {
    const g = id.split("-").map((w) => w.charAt(0).toUpperCase() + w.slice(1)).join("");
    if (g.length > 24)
        throw new Error(`the id "${id}" is ${g} in the game: longer than its 24 letters`);
    return g;
}
export const ITEMS_MOD = MODS.items;
export const isTier = (file, t) => {
    const game = gameItemOf(t);
    return game !== undefined ? file === game : file.endsWith(`_${gameId(t.id)}`);
};
export const isTierOf = (it, file, t) => file === tierGameName(it, t);
export const gameItemOf = (tier) => tier.game ?? tier.takes;
export const own = (tier) => gameItemOf(tier) ?? `${ITEMS_MOD}:${gameId(tier.id)}`;
export function wordOf(mod) {
    let h = 0x811c9dc5;
    for (let i = 0; i < mod.length; i++)
        h = Math.imul(h ^ mod.charCodeAt(i), 0x01000193) >>> 0;
    return `M${h.toString(16).padStart(8, "0")}`;
}
export function tierGameName(it, tier) {
    return gameItemOf(tier) ?? `${it.from.split("_")[0]}_${wordOf(ITEMS_MOD)}_${gameId(tier.id)}`;
}
export const HIDDEN = { ModelInfo: { DebugModelScale: { X: 0.001, Y: 0.001, Z: 0.001 } } };
export const tierOf = (items, id) => items.flatMap((it) => it.tiers).find((t) => t.id === id);
export function offerItem(items, item) {
    const t = tierOf(items, item);
    return t ? own(t) : item;
}
