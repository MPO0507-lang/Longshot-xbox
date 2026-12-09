// The maps' data read: data/maps, each map.json and its scene (map.glb) laid out (map.ts, glb.ts), the pickups laid in
// them made what lies there. Pure of the game's content API: the maps submod's content part makes them maps of the game
// (src/content.ts), its runtime draws and keeps them, and the campaign's other systems read the same layouts (where a
// map is, places.ts; which map Link is in, names.ts). `dataDir` makes the folder each mod's own read: `data/maps` from
// the campaign, `maps` from the submod anchored at its data.
import files from "../data/files.js";
import { assetFiles, dataDir, parsed } from "../data/read.js";
import { liesFlag, pickupItem } from "../pickups/pickup.js";
import { ANCHOR_OUT, SHELF, STAND_OUT, TAG_BACK, TAG_DOWN, shelfFlag, shelfSpot, shelves, soldOutFlag } from "../shops/shelf.js";
import { glbJson, glbText, sceneNodes } from "./glb.js";
import { layoutOf, readMapFile } from "./map.js";
import { gameId } from "./places.js";
import { chestsOf } from "./chests.js";
export { gameId };
/** The folder of the campaign's maps, in its data folder (`dataDir(MAPS)` reads it). */
export const MAPS = "maps";
/** Every map of the campaign, read and its scene laid out (a broken one throws, naming the file); the pickups and the
 *  shelf shops laid in them made what stands there. */
export function readMaps(pickups = [], shops = []) {
    const maps = assetFiles(files.list, dataDir(MAPS), "map").map((file) => {
        const data = readMapFile(file, parsed(file, files.textSync(file)));
        if (!files.exists(data.scene))
            throw new Error(`${file}: names ${data.scene}, which the campaign does not have`);
        const layout = layoutOf(data.scene, sceneNodes(glbJson(files.bytesSync(data.scene))));
        return { data, layout: withShelves(data.scene, data.id, withPickups(data.scene, layout, pickups), shops) };
    });
    checkShelvesLaid(maps, shops);
    checkWays(maps);
    return maps;
}
/** Every way of the maps leads somewhere: a seam or an exit to a map the campaign has, an exit to an arrival that map
 *  has (a mistyped one would arrive at the map's first, without a word). Throws naming the map and the way. */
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
/** The maps for the runtime (whose script reads files asynchronously): as `readMaps` reads them, `pause` awaited
 *  between the steps (the runtime's next frame: each step within the 5 ms a callback may run). */
/** A layout's pickups (`pickup`) made what lies there: the pickup's item, there until its flag is set (one that
 *  `appears`: while its lies flag is, pickups/runtime.ts keeping it). */
export function withPickups(scene, layout, pickups) {
    if (!layout.actors.some((a) => a.pickup))
        return layout;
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
        // (each step below in its own frame: made text, parsed, walked, laid, then the pickups and shelves added. Timed in
        // the game on the biggest map (Emberfall, an 80 KB scene): the text and its parse in one step ran 3 to 8 ms, the
        // layout with its pickups and shelves 4 to 6, each over the 5 ms a callback may at times; a fault there stops the
        // maps' start, and no map is drawn)
        const text = glbText(await files.bytes(data.scene));
        await pause();
        const scene = JSON.parse(text);
        await pause();
        const nodes = sceneNodes(scene);
        await pause();
        const laid = layoutOf(data.scene, nodes);
        await pause();
        out.push({ data, layout: withShelves(data.scene, data.id, withPickups(data.scene, laid, pickups), shops) });
        await pause();
    }
    checkShelvesLaid(out, shops);
    return out;
}
/** A point `out` metres along a yaw (the game's: 0 faces +z), `up` metres up. */
const along = (p, yaw, out, up = 0) => {
    // (to the millimetre; never -0)
    const r = (v) => Math.round(v * 1000) / 1000 || 0;
    return [r(p[0] + Math.sin(yaw) * out), r(p[1] + up), r(p[2] + Math.cos(yaw) * out)];
};
/** A layout's shelf spots (`shelf`) made the game's shop, as the game's maps place theirs (Goron City's): the keeper
 *  (static) linked to its two anchors (`AnchorAction1` a step out, `DestinationAnchor` where Link stands) and to each
 *  goods (`ForSale`, and a `Reference` as the game's), each goods (static) with its place in the keeper's list
 *  (`ShopItemIndex`), there while its offer is on the shelf (its flag: the shops' runtime keeps it), linked to its tag;
 *  an offer with a stock gets the game's sold-out board, there once it is sold out. The shop's map must be this one,
 *  and each of its offers laid once. */
export function withShelves(scene, map, layout, shops) {
    if (!layout.actors.some((a) => a.shelf))
        return layout;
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
                // (the game writes no index for its first goods: Goron City's heart)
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
/** Each shelf shop laid in a map (none when the shops are not given: a reader that does not place them). */
function checkShelvesLaid(maps, shops) {
    for (const s of shelves(shops)) {
        if (!/^[a-z]/.test(s.map))
            throw new Error(`data/shops/${s.id}: a shelf in the game's map ${s.map}: not yet (a shelf stands in a campaign map, whose scene lays it out)`);
        const laid = maps.some((m) => m.data.id === s.map && m.layout.actors.some((a) => a.actor === s.keeper && a.links?.some((l) => l.type === "ForSale")));
        if (!laid)
            throw new Error(`data/shops/${s.id}: a shelf in the map ${s.map}, whose scene lays no keeper for it (an empty shelf = "${s.id}")`);
    }
}
/** The campaign's flags the maps' actors and pieces name (`presence`, `struck`, `gone`, `on`, `lit`, `shot`, `eye`, `falls`), each
 *  once: game flags the runtime keeps as the playthrough has them. Not a placement's `own` (nor a lamp's presence naming
 *  one): that one is its copy's tree's game flag (maps/content.ts declareOn), told by the game as its torch catches. */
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
        // (the game's own, the lens, is no flag of the campaign's)
        for (const l of m.layout.lamps ?? [])
            if (l.presence && !l.presence.game)
                ids.add(l.presence.flag);
        for (const p of m.layout.pieces)
            if (!p.presence.game)
                ids.add(p.presence.flag);
    }
    // (each chest's own, set once it is opened: chests.ts)
    for (const c of chestsOf(maps))
        ids.add(c.flag);
    return [...ids].filter((id) => !owns.has(id));
}
