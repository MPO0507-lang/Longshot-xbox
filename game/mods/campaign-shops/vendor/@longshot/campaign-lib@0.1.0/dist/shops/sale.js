import { flag } from "longshot/content";
import { MODS } from "../data/mods.js";
export const DEFAULT_LINES = {
    ask: { en: "What will it be?", fr: "Qu'est-ce qui te ferait plaisir ?" },
    more: { en: "Something else", fr: "Autre chose" },
    nothing: { en: "Nothing", fr: "Rien" },
    price: { en: "{item}: {price} rupees. Buy it?", fr: "{item} : {price} rubis. Tu le prends ?" },
    yes: { en: "Buy", fr: "Acheter" },
    no: { en: "Don't buy", fr: "Ne pas acheter" },
    thanks: { en: "Thank you!", fr: "Merci !" },
    declined: { en: "Maybe next time.", fr: "Une autre fois, peut-être." },
    short: { en: "You don't have enough rupees!", fr: "Tu n'as pas assez de rubis !" },
    full: { en: "You can't carry any more of that.", fr: "Tu ne peux pas en porter plus." },
    bye: { en: "Come again!", fr: "Reviens quand tu veux !" },
};
export const saleLines = (shop) => ({ ...DEFAULT_LINES, ...shop.lines });
export function saleLanguages(texts) {
    const out = ["en"];
    for (const t of texts) {
        if (t === undefined || typeof t === "string")
            continue;
        for (const lang of Object.keys(t))
            if (!out.includes(lang))
                out.push(lang);
    }
    return out;
}
export const PAGE = 3;
export const SHOPS_MOD = MODS.shops;
export const saleFlag = (id) => `${SHOPS_MOD}:${id}`;
export const saleNames = {
    hide: (s, k) => `Hide${s}n${k}`,
    bought: (s, k) => `Bought${s}n${k}`,
};
export function declareSaleFlags(shops) {
    let n = 0;
    shops.forEach((shop, s) => shop.offers.forEach((_, k) => {
        flag({ id: saleNames.hide(s, k), kind: "bool" });
        flag({ id: saleNames.bought(s, k), kind: "bool" });
        n += 2;
    }));
    return n;
}
