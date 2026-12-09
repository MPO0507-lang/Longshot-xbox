import { flag } from "longshot/content";
import { MODS } from "../data/mods.js";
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
