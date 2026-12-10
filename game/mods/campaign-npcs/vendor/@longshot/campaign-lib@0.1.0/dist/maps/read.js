import files from "../data/files.js";
import { MODS } from "../data/mods.js";
import { word } from "../data/names.js";
import { assetFiles, dataDir, parsed } from "../data/read.js";
import { inGame, missing } from "../data/siblings.js";
import { liesFlag, pickupItem, readPickups } from "../pickups/pickup.js";
import { ANCHOR_OUT, SHELF, STAND_OUT, TAG_BACK, TAG_DOWN, readShopsForMaps, shelfFlag, shelfSpot, shelves, soldOutFlag } from "../shops/shelf.js";
import { glbJson, glbText, sceneNodes } from "./glb.js";
import { layoutOf, readMapFile } from "./map.js";
import { gameId } from "./places.js";
import { chestsOf } from "./chests.js";
export { gameId };
export const MAPS = "maps";
export function laidIn(read) {
    return { pickups: inGame(MODS.pickups) ? readPickups(read) : [], shops: inGame(MODS.shops) ? readShopsForMaps(read) : [] };
}
export function checkTiers(scene, layout) {
    if (inGame(MODS.items))
        return;
    const made = `_${word(MODS.items)}_`;
    for (const a of layout.actors) {
        const named = [a.actor, ...Object.values(a.params ?? {}).map((p) => (typeof p === "object" ? p.value : p))].find((v) => typeof v === "string" && v.includes(made));
        if (named !== undefined)
            throw new Error(`${scene}: places ${a.actor} with the campaign item ${String(named)}: ${missing(MODS.items, "an item of the campaign's (one of the game's own, Item_Bottle, needs no items mod)")}`);
    }
}
export function readMaps(pickups = [], shops = []) {
    const maps = assetFiles(files.list, dataDir(MAPS), "map").map((file) => {
        const data = readMapFile(file, parsed(file, files.textSync(file)));
        if (!files.exists(data.scene))
            throw new Error(`${file}: names ${data.scene}, which the campaign does not have`);
        const layout = layoutOf(data.scene, sceneNodes(glbJson(files.bytesSync(data.scene))));
        checkTiers(data.scene, layout);
        return { data, layout: withShelves(data.scene, data.id, withPickups(data.scene, layout, pickups), shops) };
    });
    checkShelvesLaid(maps, shops);
    checkWays(maps);
    return maps;
}
export function checkWays(maps) {
    const byId = new Map(maps.map((m) => [m.data.id, m]));
    for (const m of maps) {
        for (const j of [...m.data.joins, ...m.layout.joins.map((x) => x.to), ...m.layout.exits.map((x) => x.to)]) {
            if (!byId.has(j))
                throw new Error(`${dataDir(MAPS)}/${m.data.id}: leads to the map ${j}, which the campaign does not have`);
        }
        for (const x of m.layout.exits) {
            const starts = byId.get(x.to).layout.starts.map((s) => s.name);
            if (!starts.includes(x.start)) {
                throw new Error(`${dataDir(MAPS)}/${m.data.id}: an exit leads to ${x.to}:${x.start}, and ${x.to} has no arrival ${x.start} (it has ${starts.join(", ")})`);
            }
        }
    }
}
export function withPickups(scene, layout, pickups) {
    const first = layout.actors.find((a) => a.pickup);
    if (!first)
        return layout;
    if (!inGame(MODS.pickups))
        throw new Error(`${scene}: lays the pickup ${first.pickup}: ${missing(MODS.pickups, "a pickup laid in a map (an empty with the custom property pickup)")}`);
    const byId = new Map(pickups.map((p) => [p.id, p]));
    return {
        ...layout,
        actors: layout.actors.map((a) => {
            if (!a.pickup)
                return a;
            const p = byId.get(a.pickup);
            if (!p)
                throw new Error(`${scene}: lays the pickup ${a.pickup}, which data/pickups does not have`);
            if (p.at)
                throw new Error(`${scene}: lays the pickup ${a.pickup}, which lies in the game's map ${p.at.map} (its at): one place a pickup`);
            const lies = liesFlag(p);
            return { ...a, actor: pickupItem(p), presence: lies ? { flag: lies } : { flag: p.flag, not: true } };
        }),
    };
}
export async function loadMaps(pause = () => Promise.resolve(), pickups = [], shops = []) {
    const out = [];
    for (const file of assetFiles(files.list, dataDir(MAPS), "map")) {
        const data = readMapFile(file, parsed(file, await files.text(file)));
        await pause();
        const text = glbText(await files.bytes(data.scene));
        await pause();
        const scene = JSON.parse(text);
        await pause();
        const nodes = sceneNodes(scene);
        await pause();
        const laid = layoutOf(data.scene, nodes);
        checkTiers(data.scene, laid);
        await pause();
        out.push({ data, layout: withShelves(data.scene, data.id, withPickups(data.scene, laid, pickups), shops) });
        await pause();
    }
    checkShelvesLaid(out, shops);
    return out;
}
const along = (p, yaw, out, up = 0) => {
    const r = (v) => Math.round(v * 1000) / 1000 || 0;
    return [r(p[0] + Math.sin(yaw) * out), r(p[1] + up), r(p[2] + Math.cos(yaw) * out)];
};
export function withShelves(scene, map, layout, shops) {
    const first = layout.actors.find((a) => a.shelf);
    if (!first)
        return layout;
    if (!inGame(MODS.shops))
        throw new Error(`${scene}: lays the shelf ${first.shelf}: ${missing(MODS.shops, "a shelf shop laid in a map (an empty with the custom property shelf)")}`);
    const byId = new Map(shelves(shops).map((s) => [s.id, s]));
    const actors = [...layout.actors];
    const keepers = new Map();
    const goods = new Map();
    layout.actors.forEach((a, i) => {
        if (!a.shelf)
            return;
        const spot = shelfSpot(a.shelf);
        const shop = byId.get(spot.shop);
        if (!shop)
            throw new Error(`${scene}: lays the shelf ${a.shelf}, but data/shops has no shelf shop ${spot.shop} (a shop of way "shelf")`);
        if (shop.map !== map)
            throw new Error(`${scene}: lays the shelf ${a.shelf}, whose shop is in the map ${shop.map} (its map)`);
        if (spot.offer === null) {
            if (keepers.has(shop.id))
                throw new Error(`${scene}: lays the keeper of ${shop.id} twice`);
            keepers.set(shop.id, i);
            return;
        }
        if (spot.offer >= shop.offers.length)
            throw new Error(`${scene}: lays the shelf ${a.shelf}, but ${shop.id} has ${shop.offers.length} offers`);
        const laid = goods.get(shop.id) ?? new Map();
        if (laid.has(spot.offer))
            throw new Error(`${scene}: lays the shelf ${a.shelf} twice`);
        laid.set(spot.offer, i);
        goods.set(shop.id, laid);
    });
    const add = (p) => actors.push(p) - 1;
    for (const shop of new Set([...keepers.keys(), ...goods.keys()])) {
        const s = byId.get(shop);
        const k = keepers.get(shop);
        if (k === undefined)
            throw new Error(`${scene}: lays the goods of ${shop} but not its keeper (an empty shelf = "${shop}")`);
        const laid = goods.get(shop) ?? new Map();
        const missing = s.offers.map((_, n) => n).filter((n) => !laid.has(n));
        if (missing.length)
            throw new Error(`${scene}: lays no goods for ${shop}'s offers ${missing.join(", ")} (an empty shelf = "${shop}/<offer>" each)`);
        const keeper = actors[k];
        const yaw = keeper.rotate?.[1] ?? 0;
        const turned = (y) => [0, Math.round(y * 1000) / 1000, 0];
        const anchor = add({ actor: SHELF.anchor, position: along(keeper.position, yaw, ANCHOR_OUT), rotate: turned(yaw), fixed: true });
        const stand = add({ actor: SHELF.stand, position: along(keeper.position, yaw, STAND_OUT), rotate: turned(yaw), fixed: true });
        const links = [{ to: anchor }, { to: stand }];
        s.offers.forEach((o, n) => {
            const g = laid.get(n);
            const at = actors[g];
            const presence = { flag: shelfFlag(s, n) };
            const tag = o.tag
                ? add({ actor: o.tag, position: along(at.position, yaw, -TAG_BACK, -TAG_DOWN), rotate: turned(yaw), fixed: true, presence })
                : null;
            actors[g] = {
                actor: o.goods,
                position: at.position,
                ...(at.rotate ? { rotate: at.rotate } : {}),
                fixed: true,
                ...(o.slot ? { params: { ShopItemIndex: o.slot } } : {}),
                presence,
                ...(tag !== null ? { links: [{ to: tag }] } : {}),
            };
            links.push({ to: g, type: "ForSale" }, { to: g });
            if (tag !== null)
                links.push({ to: tag });
            if (o.stock !== null)
                add({ actor: SHELF.soldOut, position: at.position, rotate: turned(yaw), presence: { flag: soldOutFlag(s, n) } });
        });
        actors[k] = { actor: s.keeper, position: keeper.position, ...(keeper.rotate ? { rotate: keeper.rotate } : {}), fixed: true, links };
    }
    return { ...layout, actors };
}
function checkShelvesLaid(maps, shops) {
    for (const s of shelves(shops)) {
        if (!/^[a-z]/.test(s.map))
            throw new Error(`data/shops/${s.id}: a shelf in the game's map ${s.map}: not yet (a shelf stands in a campaign map, whose scene lays it out)`);
        const laid = maps.some((m) => m.data.id === s.map && m.layout.actors.some((a) => a.actor === s.keeper && a.links?.some((l) => l.type === "ForSale")));
        if (!laid)
            throw new Error(`data/shops/${s.id}: a shelf in the map ${s.map}, whose scene lays no keeper for it (an empty shelf = "${s.id}")`);
    }
}
export function mapFlags(maps) {
    const ids = new Set();
    const owns = new Set(maps.flatMap((m) => m.layout.actors.flatMap((a) => (a.own ? [a.own] : []))));
    for (const m of maps) {
        for (const a of m.layout.actors) {
            if (a.presence && !a.presence.game)
                ids.add(a.presence.flag);
            if (a.struck)
                ids.add(a.struck);
            if (a.gone)
                ids.add(a.gone);
            if (a.on)
                ids.add(a.on);
            if (a.lit)
                ids.add(a.lit);
            if (a.shot)
                ids.add(a.shot);
            if (a.eye)
                ids.add(a.eye.flag);
            if (a.falls)
                ids.add(a.falls.flag).add(a.falls.landed);
        }
        for (const l of m.layout.lamps ?? [])
            if (l.presence && !l.presence.game)
                ids.add(l.presence.flag);
        for (const p of m.layout.pieces)
            if (!p.presence.game)
                ids.add(p.presence.flag);
    }
    for (const c of chestsOf(maps))
        ids.add(c.flag);
    return [...ids].filter((id) => !owns.has(id));
}
