import { At, FLAG, GAME_NAME, ID, boxed, list, localized, number, object, optional, readFile, text, } from "../data/read.js";
import { placementId } from "../data/presence.js";
export const SALE_LINES = ["ask", "more", "nothing", "price", "yes", "no", "thanks", "declined", "short", "full", "bye"];
const BOXED_LINES = ["ask", "thanks", "declined", "short", "full", "bye"];
export const WAYS = ["talk", "shelf", "game"];
const LAYERS = ["static", "dynamic"];
const GAME_ACTOR = /^[A-Z][A-Za-z0-9_]{0,62}$/;
const SLOTS = 31;
function readOffer(v, at, way) {
    const o = object(v, at, ["item", "name", "count", "price", "stock", "requires", "needs", "goods", "slot", "tag"]);
    const item = text(o.item, at.field("item"));
    if (!ID.test(item) && !GAME_NAME.test(item))
        at.field("item").fail(`"${item}" is neither a tier of the campaign's nor an item of the game's`);
    if (way === "shelf" && !GAME_ACTOR.test(item))
        at.field("item").fail(`"${item}" is a tier of the campaign's: a shelf sets out the game's goods, the game's items only`);
    if (way === "talk") {
        for (const k of ["goods", "slot", "tag"])
            if (o[k] !== undefined)
                at.field(k).fail(`is a shelf's (the shop's way is "talk")`);
    }
    const shelf = way === "shelf"
        ? {
            goods: text(o.goods ?? at.field("goods").fail("wants the game's goods set out for it (Shop_BombBundle_01)"), at.field("goods"), { pattern: GAME_NAME }),
            slot: number(o.slot ?? at.field("slot").fail("wants its place in the keeper's list of goods (the game's ShopItemIndex)"), at.field("slot"), { min: 0, max: SLOTS, whole: true }),
            ...(o.tag !== undefined ? { tag: text(o.tag, at.field("tag"), { pattern: GAME_NAME }) } : {}),
        }
        : {};
    const stock = o.stock === undefined || o.stock === null ? null : number(o.stock, at.field("stock"), { min: 1, max: 999, whole: true });
    const name = optional(o, "name", at, localized);
    return {
        item,
        ...(name !== undefined ? { name } : {}),
        count: optional(o, "count", at, (x, a) => number(x, a, { min: 1, max: 99, whole: true })) ?? 1,
        price: number(o.price, at.field("price"), { min: 0, max: 999, whole: true }),
        stock,
        requires: (optional(o, "requires", at, (x, a) => list(x, a, { max: 16 })) ?? []).map((f, i) => text(f, at.field("requires").index(i), { pattern: FLAG })),
        needs: (optional(o, "needs", at, (x, a) => list(x, a, { max: 8 })) ?? []).map((n, i) => text(n, at.field("needs").index(i), { pattern: GAME_NAME })),
        ...shelf,
    };
}
const GAME_MAP = /^[A-Z][A-Za-z0-9]*(_[A-Za-z0-9]+)*_(Child|Adult)(_(Alternative|MQ))?$/;
const HASH = /^0x[0-9a-f]{1,16}$/;
export const gameMapFolder = (map) => map.replace(/_(Alternative|MQ)$/, "").replace(/_(Child|Adult)$/, "");
export const giverId = (hash) => hash.slice(2).padStart(16, "0");
function readGameOffer(v, at) {
    const o = object(v, at, ["goods", "item", "price", "placement", "layer", "requires"]);
    const item = optional(o, "item", at, (x, a) => text(x, a, { pattern: GAME_NAME }));
    const price = optional(o, "price", at, (x, a) => number(x, a, { min: 0, max: 999, whole: true }));
    const placement = optional(o, "placement", at, (x, a) => text(x, a, { pattern: HASH }));
    const layer = optional(o, "layer", at, (x, a) => {
        const l = text(x, a);
        if (!LAYERS.includes(l))
            a.fail(`"${l}" is not a map's file of placements (${LAYERS.join(" or ")})`);
        return l;
    });
    if (layer !== undefined && placement === undefined)
        at.field("layer").fail("is the file of the offer's placement: it has none");
    const requires = optional(o, "requires", at, (x, a) => list(x, a, { min: 1, max: 16 }).map((f, i) => text(f, a.index(i), { pattern: FLAG })));
    if (requires !== undefined && placement === undefined)
        at.field("requires").fail("wants the goods' placement: it is the placement that is on the shelf only once the flags are set (the game's own goods there: give its own name as goods)");
    return {
        goods: text(o.goods ?? at.field("goods").fail("wants the game's goods it is (Shop_Weapon_Shield_Deku)"), at.field("goods"), { pattern: GAME_ACTOR }),
        ...(item !== undefined ? { item } : {}),
        ...(price !== undefined ? { price } : {}),
        ...(placement !== undefined ? { placement } : {}),
        ...(layer !== undefined ? { layer } : {}),
        ...(requires !== undefined ? { requires } : {}),
    };
}
function readGameShop(o, at, base) {
    for (const k of ["greeting", "lines"])
        if (o[k] !== undefined)
            at.field(k).fail(`is a talk's: a game shop's keeper says the game's own lines`);
    const map = text(o.map ?? at.field("map").fail("wants the game map it is in, with its age (KokiriForest_Child)"), at.field("map"), { pattern: GAME_MAP });
    const giver = optional(o, "giver", at, (x, a) => text(x, a, { pattern: HASH }));
    if (base.keeper !== undefined && !GAME_ACTOR.test(base.keeper))
        at.field("keeper").fail("is the game's own shopkeeper in a game shop (Npc_Kokiri_001_Shop_Child)");
    const offers = (optional(o, "offers", at, (x, a) => list(x, a, { max: 32 })) ?? []).map((x, i) => readGameOffer(x, at.field("offers").index(i)));
    const seen = new Map();
    offers.forEach((x, i) => {
        if (x.placement === undefined)
            return;
        const other = seen.get(x.placement);
        if (other !== undefined)
            at.field("offers").index(i).field("placement").fail(`is offer ${other}'s too: one goods a placement`);
        seen.set(x.placement, i);
    });
    return { ...base, way: "game", offers: [], game: { map, ...(giver !== undefined ? { giver } : {}), offers } };
}
export const flagPart = (id) => id.split("-").map((w) => w[0].toUpperCase() + w.slice(1)).join("");
export const FLAG_MAX = 24;
function shelfIdFits(id, offers, at) {
    const longest = `OnShelf${flagPart(id)}${offers - 1}`;
    if (longest.length <= FLAG_MAX)
        return;
    const room = FLAG_MAX - "OnShelf".length - String(offers - 1).length;
    at.field("id").fail(`"${id}" is too long for a shelf shop: its flags' names (${longest}, ${longest.length} characters) are ${FLAG_MAX} at most, so ${room} letters and digits besides the dashes`);
}
function readShop(o, at) {
    object(o, at, ["format", "id", "name", "way", "keeper", "map", "giver", "greeting", "lines", "offers"]);
    const way = (optional(o, "way", at, (x, a) => {
        const w = text(x, a);
        if (!WAYS.includes(w))
            a.fail(`"${w}" is not a way to sell (${WAYS.join(" or ")})`);
        return w;
    }) ?? "talk");
    const keeper = optional(o, "keeper", at, (x, a) => text(x, a));
    if (keeper !== undefined && !ID.test(keeper) && !GAME_NAME.test(keeper))
        at.field("keeper").fail(`"${keeper}" is neither an NPC of the campaign's nor an actor of the game's`);
    if (way === "game") {
        const id = text(o.id, at.field("id"), { pattern: ID, max: 40 });
        const name = localized(o.name ?? at.field("name").fail("wants its name"), at.field("name"));
        return readGameShop(o, at, { id, name, ...(keeper !== undefined ? { keeper } : {}) });
    }
    if (o.giver !== undefined)
        at.field("giver").fail(`is a game shop's (way "game"): its keeper's placement`);
    const map = optional(o, "map", at, (x, a) => text(x, a, { pattern: /^[A-Za-z][A-Za-z0-9_-]{0,63}$/ }));
    const greeting = optional(o, "greeting", at, (x, a) => boxed(localized(x, a), a));
    const lines = optional(o, "lines", at, readLines);
    if (way === "shelf") {
        if (keeper === undefined || !GAME_ACTOR.test(keeper))
            at.field("keeper").fail("wants the game's shopkeeper of the shelf (Npc_Goron_011_Shop_Child): its talk and its list of goods sell");
        if (map === undefined)
            at.field("map").fail("wants the map it stands in: the campaign's whose scene lays the shelf out (emberfall)");
        if (greeting !== undefined)
            at.field("greeting").fail("is a talk's: a shelf's keeper says the game's own lines");
        if (lines !== undefined)
            at.field("lines").fail("are a talk's: a shelf's keeper says the game's own lines");
    }
    const offers = list(o.offers, at.field("offers"), { min: 1, max: 32 }).map((x, i) => readOffer(x, at.field("offers").index(i), way));
    if (way === "shelf") {
        const slots = new Map();
        offers.forEach((x, i) => {
            const other = slots.get(x.slot);
            if (other !== undefined)
                at.field("offers").index(i).field("slot").fail(`is offer ${other}'s too: one of the keeper's goods an offer`);
            slots.set(x.slot, i);
        });
    }
    const id = text(o.id, at.field("id"), { pattern: ID, max: 40 });
    if (way === "shelf")
        shelfIdFits(id, offers.length, at);
    return {
        id,
        name: localized(o.name ?? at.field("name").fail("wants its name"), at.field("name")),
        way,
        ...(keeper !== undefined ? { keeper } : {}),
        ...(map !== undefined ? { map } : {}),
        ...(greeting !== undefined ? { greeting } : {}),
        ...(lines !== undefined ? { lines } : {}),
        offers,
    };
}
function readLines(v, at) {
    const o = object(v, at, SALE_LINES);
    const out = {};
    for (const k of SALE_LINES) {
        if (o[k] === undefined)
            continue;
        const text = localized(o[k], at.field(k));
        if (BOXED_LINES.includes(k))
            boxed(text, at.field(k));
        if (k === "price") {
            for (const [lang, t] of typeof text === "string" ? [["en", text]] : Object.entries(text)) {
                if (!t.includes("{item}") || !t.includes("{price}"))
                    at.field(k).fail(`wants {item} and {price}, where the offer's name and its price go${typeof text === "string" ? "" : ` (in "${lang}")`}`);
            }
        }
        out[k] = text;
    }
    return out;
}
export function goodsPatches(shops) {
    const by = new Map();
    for (const shop of shops) {
        const g = shop.game;
        if (!g)
            continue;
        for (const o of g.offers) {
            if (o.placement === undefined)
                continue;
            const layer = o.layer ?? "static";
            const target = `Banc/${gameMapFolder(g.map)}/${g.map}_${layer === "static" ? "Static" : "Dynamic"}.bcett.byml.zs`;
            const p = by.get(target) ?? { target, description: `the campaign's shops: goods set out in ${g.map}'s shops (its ${layer} placements)`, placements: [] };
            p.placements.push({ op: "set", hash: o.placement, path: "Gyaml", value: o.goods });
            by.set(target, p);
        }
    }
    return [...by.values()];
}
export function goodsPresence(shops, on) {
    return shops.flatMap((shop) => (shop.game?.offers ?? []).flatMap((o) => o.requires === undefined || o.placement === undefined
        ? []
        : [{
                map: shop.game.map,
                placement: placementId(o.placement),
                what: `${shop.id} ${o.goods}`,
                there: () => {
                    const all = o.requires.map(on);
                    return all.includes(null) ? null : all.every((x) => x === true);
                },
            }]));
}
export const SHOP = { structure: "shop", current: 2, migrate: { 1: (o) => o }, read: readShop };
export function readShopFile(file, value) {
    return readFile(SHOP, file, value);
}
