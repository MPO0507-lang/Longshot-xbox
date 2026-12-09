import files from "../data/files.js";
import { At, assetFiles, dataDir, parsed } from "../data/read.js";
import { offerItem, own, tierOf } from "../items/catalog.js";
export { offerItem, tierOf };
import { readShopFile } from "./shop.js";
export const SHOPS = "shops";
const shopFiles = () => assetFiles(files.list, dataDir(SHOPS), "shop");
export function readShops(items, read = files.textSync) {
    return checked(shopFiles().map((file) => ({ file, shop: readShopFile(file, parsed(file, read(file))) })), items);
}
function checked(read, items) {
    const ids = new Map();
    for (const { file, shop } of read) {
        const other = ids.get(shop.id);
        if (other)
            new At(file).field("id").fail(`the id "${shop.id}" is ${other}'s too`);
        ids.set(shop.id, file);
        shop.offers.forEach((o, i) => {
            if (/^[a-z]/.test(o.item) && !tierOf(items, o.item))
                new At(file).field("offers").index(i).field("item").fail(`"${o.item}" is no tier of the campaign's items`);
        });
    }
    return read.map((r) => r.shop);
}
export const soldFlag = (shop, k) => `sold.${shop.id}.${k}`;
export function offerName(items, o) {
    return o.name ?? tierOf(items, o.item)?.name ?? o.item.replace(/^[A-Za-z]+_/, "").replace(/_/g, " ").replace(/([a-z])([A-Z])/g, "$1 $2");
}
export function saleOf(items, shops, s) {
    const shop = shops[s];
    return {
        s,
        shop,
        offers: shop.offers.map((o) => ({ name: offerName(items, o), gameItem: tierOf(items, o.item) ? null : o.item, price: o.price, count: o.count })),
    };
}
