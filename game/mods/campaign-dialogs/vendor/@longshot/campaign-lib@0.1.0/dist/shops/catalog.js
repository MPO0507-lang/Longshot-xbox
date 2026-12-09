// The shops system's catalog: the campaign's data/shops, read through the data API, with each offer's item resolved
// against the campaign's items (a tier by its id) or taken as the game's (an item by its name).
import files from "../data/files.js";
import { At, assetFiles, dataDir, parsed } from "../data/read.js";
import { offerItem, own, tierOf } from "../items/catalog.js";
export { offerItem, tierOf };
import { readShopFile } from "./shop.js";
/** The folder of the campaign's shops, in its data folder (`dataDir(SHOPS)` reads it). */
export const SHOPS = "shops";
const shopFiles = () => assetFiles(files.list, dataDir(SHOPS), "shop");
/** The shops, read and checked against the campaign's items (`read` a file's text: `files.textSync` in the content
 *  stage). */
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
/** A tier of the campaign's items by its id. */
/** The campaign flag that counts an offer's purchases (an offer with a stock): its id, without the `:`. */
export const soldFlag = (shop, k) => `sold.${shop.id}.${k}`;
/** What a keeper calls an offer: its own name, a tier's name, else the game's name made readable (`Item_DekuNut`:
 *  "Deku Nut"). */
export function offerName(items, o) {
    return o.name ?? tierOf(items, o.item)?.name ?? o.item.replace(/^[A-Za-z]+_/, "").replace(/_/g, " ").replace(/([a-z])([A-Z])/g, "$1 $2");
}
/** A keeper's shop as its talk sells it (`s`: its place among the campaign's shops). */
export function saleOf(items, shops, s) {
    const shop = shops[s];
    return {
        s,
        shop,
        offers: shop.offers.map((o) => ({ name: offerName(items, o), gameItem: tierOf(items, o.item) ? null : o.item, price: o.price, count: o.count })),
    };
}
