import files from "../data/files.js";
import { assetFiles, dataDir, parsed } from "../data/read.js";
import { readShopFile } from "./shop.js";
export const SHELF = {
    anchor: "AnchorAction1",
    stand: "DestinationAnchor",
    soldOut: "Shop_Board_SoldOut",
};
export const ANCHOR_OUT = 0.25;
export const STAND_OUT = 2.0;
export const TAG_BACK = 0.1;
export const TAG_DOWN = 0.02;
const part = (id) => id.split("-").map((w) => w[0].toUpperCase() + w.slice(1)).join("");
export const shelfFlag = (shop, k) => `OnShelf${part(shop.id)}${k}`;
export const soldOutFlag = (shop, k) => `SoldOut${part(shop.id)}${k}`;
export function shelfSpot(v) {
    const m = /^([a-z][a-z0-9]*(?:-[a-z0-9]+)*)(?:\/(\d{1,2}))?$/.exec(v);
    if (!m)
        return null;
    return { shop: m[1], offer: m[2] === undefined ? null : Number(m[2]) };
}
export const shelves = (shops) => shops.filter((s) => s.way === "shelf");
export function readShopsForMaps(read = files.textSync) {
    return assetFiles(files.list, dataDir("shops"), "shop").map((file) => readShopFile(file, parsed(file, read(file))));
}
