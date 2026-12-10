// The maps' data read: data/maps, each map.json and its scene (map.glb) laid out (map.ts, glb.ts), the pickups laid in
// them made what lies there. Pure of the game's content API: the maps submod's content part makes them maps of the game
// (src/content.ts), its runtime draws and keeps them, and the campaign's other systems read the same layouts (where a
// map is, places.ts; which map Link is in, names.ts). `dataDir` makes the folder each mod's own read: `data/maps` from
// the campaign, `maps` from the submod anchored at its data.

import files from "../data/files.ts";

import { MODS } from "../data/mods.ts";
import { word } from "../data/names.ts";
import { type Json, assetFiles, dataDir, parsed } from "../data/read.ts";
import { inGame, missing } from "../data/siblings.ts";
import { type Pickup, liesFlag, pickupItem, readPickups } from "../pickups/pickup.ts";
import type { Shop } from "../shops/shop.ts";
import { ANCHOR_OUT, SHELF, STAND_OUT, TAG_BACK, TAG_DOWN, readShopsForMaps, shelfFlag, shelfSpot, shelves, soldOutFlag } from "../shops/shelf.ts";
import { glbJson, glbText, sceneNodes } from "./glb.ts";
import { type Layout, type Link, type MapData, type Placed, type Vec3, layoutOf, readMapFile } from "./map.ts";
import { gameId } from "./places.ts";
import { chestsOf } from "./chests.ts";

export { gameId };

/** The folder of the campaign's maps, in its data folder (`dataDir(MAPS)` reads it). */
export const MAPS = "maps";

export type CampaignMap = { readonly data: MapData; readonly layout: Layout };

/** What is laid in the maps and is another mod's: the campaign's pickups (the pickups mod's) and its shelf shops (the
 *  shops mod's), each read when its mod is in the game and none of it when it is not (../data/siblings.ts). A scene
 *  that lays one all the same is refused by name as the maps are read (`withPickups`, `withShelves`). What every
 *  reader of the maps gives `readMaps` and `loadMaps`. */
export function laidIn(read?: (file: string) => string): { readonly pickups: Pickup[]; readonly shops: Shop[] } {
  return { pickups: inGame(MODS.pickups) ? readPickups(read) : [], shops: inGame(MODS.shops) ? readShopsForMaps(read) : [] };
}

/** A scene that places an item the items mod makes (a campaign tier, by its game name: a chest's drop, an item lying
 *  there) asks for the items mod: refused by name when it is not in the game. The game's own items need no mod. */
export function checkTiers(scene: string, layout: Layout): void {
  if (inGame(MODS.items)) return;
  const made = `_${word(MODS.items)}_`;
  for (const a of layout.actors) {
    const named = [a.actor, ...Object.values(a.params ?? {}).map((p) => (typeof p === "object" ? p.value : p))].find((v) => typeof v === "string" && v.includes(made));
    if (named !== undefined) throw new Error(`${scene}: places ${a.actor} with the campaign item ${String(named)}: ${missing(MODS.items, "an item of the campaign's (one of the game's own, Item_Bottle, needs no items mod)")}`);
  }
}

/** Every map of the campaign, read and its scene laid out (a broken one throws, naming the file); the pickups and the
 *  shelf shops laid in them made what stands there. */
export function readMaps(pickups: readonly Pickup[] = [], shops: readonly Shop[] = []): CampaignMap[] {
  const maps = assetFiles(files.list, dataDir(MAPS), "map").map((file) => {
    const data = readMapFile(file, parsed(file, files.textSync(file)));
    if (!files.exists(data.scene)) throw new Error(`${file}: names ${data.scene}, which the campaign does not have`);
    const layout = layoutOf(data.scene, sceneNodes(glbJson(files.bytesSync(data.scene))));
    checkTiers(data.scene, layout);
    return { data, layout: withShelves(data.scene, data.id, withPickups(data.scene, layout, pickups), shops) };
  });
  checkShelvesLaid(maps, shops);
  checkWays(maps);
  return maps;
}

/** Every way of the maps leads somewhere: a seam or an exit to a map the campaign has, an exit to an arrival that map
 *  has (a mistyped one would arrive at the map's first, without a word). Throws naming the map and the way. */
export function checkWays(maps: readonly CampaignMap[]): void {
  const byId = new Map(maps.map((m) => [m.data.id, m] as const));
  for (const m of maps) {
    for (const j of [...m.data.joins, ...m.layout.joins.map((x) => x.to), ...m.layout.exits.map((x) => x.to)]) {
      if (!byId.has(j)) throw new Error(`${dataDir(MAPS)}/${m.data.id}: leads to the map ${j}, which the campaign does not have`);
    }
    for (const x of m.layout.exits) {
      const starts = byId.get(x.to)!.layout.starts.map((s) => s.name);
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
export function withPickups(scene: string, layout: Layout, pickups: readonly Pickup[]): Layout {
  const first = layout.actors.find((a) => a.pickup);
  if (!first) return layout;
  // (a pickup is the pickups mod's to make and keep: with none in the game nothing lies there, and the scene asks)
  if (!inGame(MODS.pickups)) throw new Error(`${scene}: lays the pickup ${first.pickup}: ${missing(MODS.pickups, "a pickup laid in a map (an empty with the custom property pickup)")}`);
  const byId = new Map(pickups.map((p) => [p.id, p] as const));
  return {
    ...layout,
    actors: layout.actors.map((a) => {
      if (!a.pickup) return a;
      const p = byId.get(a.pickup);
      if (!p) throw new Error(`${scene}: lays the pickup ${a.pickup}, which data/pickups does not have`);
      if (p.at) throw new Error(`${scene}: lays the pickup ${a.pickup}, which lies in the game's map ${p.at.map} (its at): one place a pickup`);
      const lies = liesFlag(p);
      return { ...a, actor: pickupItem(p), presence: lies ? { flag: lies } : { flag: p.flag, not: true as const } };
    }),
  };
}

export async function loadMaps(pause: () => Promise<void> = () => Promise.resolve(), pickups: readonly Pickup[] = [], shops: readonly Shop[] = []): Promise<CampaignMap[]> {
  const out: CampaignMap[] = [];
  for (const file of assetFiles(files.list, dataDir(MAPS), "map")) {
    const data = readMapFile(file, parsed(file, await files.text(file)));
    await pause();
    // (each step below in its own frame: made text, parsed, walked, laid, then the pickups and shelves added. Timed in
    // the game on the biggest map (Emberfall, an 80 KB scene): the text and its parse in one step ran 3 to 8 ms, the
    // layout with its pickups and shelves 4 to 6, each over the 5 ms a callback may at times; a fault there stops the
    // maps' start, and no map is drawn)
    const text = glbText(await files.bytes(data.scene));
    await pause();
    const scene = JSON.parse(text) as { [key: string]: unknown };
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

/** A point `out` metres along a yaw (the game's: 0 faces +z), `up` metres up. */
const along = (p: Vec3, yaw: number, out: number, up = 0): Vec3 => {
  // (to the millimetre; never -0)
  const r = (v: number) => Math.round(v * 1000) / 1000 || 0;
  return [r(p[0] + Math.sin(yaw) * out), r(p[1] + up), r(p[2] + Math.cos(yaw) * out)];
};

/** A layout's shelf spots (`shelf`) made the game's shop, as the game's maps place theirs (Goron City's): the keeper
 *  (static) linked to its two anchors (`AnchorAction1` a step out, `DestinationAnchor` where Link stands) and to each
 *  goods (`ForSale`, and a `Reference` as the game's), each goods (static) with its place in the keeper's list
 *  (`ShopItemIndex`), there while its offer is on the shelf (its flag: the shops' runtime keeps it), linked to its tag;
 *  an offer with a stock gets the game's sold-out board, there once it is sold out. The shop's map must be this one,
 *  and each of its offers laid once. */
export function withShelves(scene: string, map: string, layout: Layout, shops: readonly Shop[]): Layout {
  const first = layout.actors.find((a) => a.shelf);
  if (!first) return layout;
  // (a shelf shop is the shops mod's to run: with none in the game no shelf is laid, and the scene asks)
  if (!inGame(MODS.shops)) throw new Error(`${scene}: lays the shelf ${first.shelf}: ${missing(MODS.shops, "a shelf shop laid in a map (an empty with the custom property shelf)")}`);
  const byId = new Map(shelves(shops).map((s) => [s.id, s] as const));
  const actors: Placed[] = [...layout.actors];
  const keepers = new Map<string, number>();
  const goods = new Map<string, Map<number, number>>();
  layout.actors.forEach((a, i) => {
    if (!a.shelf) return;
    const spot = shelfSpot(a.shelf)!;
    const shop = byId.get(spot.shop);
    if (!shop) throw new Error(`${scene}: lays the shelf ${a.shelf}, but data/shops has no shelf shop ${spot.shop} (a shop of way "shelf")`);
    if (shop.map !== map) throw new Error(`${scene}: lays the shelf ${a.shelf}, whose shop is in the map ${shop.map} (its map)`);
    if (spot.offer === null) {
      if (keepers.has(shop.id)) throw new Error(`${scene}: lays the keeper of ${shop.id} twice`);
      keepers.set(shop.id, i);
      return;
    }
    if (spot.offer >= shop.offers.length) throw new Error(`${scene}: lays the shelf ${a.shelf}, but ${shop.id} has ${shop.offers.length} offers`);
    const laid = goods.get(shop.id) ?? new Map<number, number>();
    if (laid.has(spot.offer)) throw new Error(`${scene}: lays the shelf ${a.shelf} twice`);
    laid.set(spot.offer, i);
    goods.set(shop.id, laid);
  });
  const add = (p: Placed): number => actors.push(p) - 1;
  for (const shop of new Set([...keepers.keys(), ...goods.keys()])) {
    const s = byId.get(shop)!;
    const k = keepers.get(shop);
    if (k === undefined) throw new Error(`${scene}: lays the goods of ${shop} but not its keeper (an empty shelf = "${shop}")`);
    const laid = goods.get(shop) ?? new Map<number, number>();
    const missing = s.offers.map((_, n) => n).filter((n) => !laid.has(n));
    if (missing.length) throw new Error(`${scene}: lays no goods for ${shop}'s offers ${missing.join(", ")} (an empty shelf = "${shop}/<offer>" each)`);
    const keeper = actors[k];
    const yaw = keeper.rotate?.[1] ?? 0;
    const turned = (y: number): Vec3 => [0, Math.round(y * 1000) / 1000, 0];
    const anchor = add({ actor: SHELF.anchor, position: along(keeper.position, yaw, ANCHOR_OUT), rotate: turned(yaw), fixed: true });
    const stand = add({ actor: SHELF.stand, position: along(keeper.position, yaw, STAND_OUT), rotate: turned(yaw), fixed: true });
    const links: Link[] = [{ to: anchor }, { to: stand }];
    s.offers.forEach((o, n) => {
      const g = laid.get(n)!;
      const at = actors[g];
      const presence = { flag: shelfFlag(s, n) };
      const tag = o.tag
        ? add({ actor: o.tag, position: along(at.position, yaw, -TAG_BACK, -TAG_DOWN), rotate: turned(yaw), fixed: true, presence })
        : null;
      actors[g] = {
        actor: o.goods!,
        position: at.position,
        ...(at.rotate ? { rotate: at.rotate } : {}),
        fixed: true,
        // (the game writes no index for its first goods: Goron City's heart)
        ...(o.slot ? { params: { ShopItemIndex: o.slot } } : {}),
        presence,
        ...(tag !== null ? { links: [{ to: tag }] } : {}),
      };
      links.push({ to: g, type: "ForSale" }, { to: g });
      if (tag !== null) links.push({ to: tag });
      if (o.stock !== null) add({ actor: SHELF.soldOut, position: at.position, rotate: turned(yaw), presence: { flag: soldOutFlag(s, n) } });
    });
    actors[k] = { actor: s.keeper!, position: keeper.position, ...(keeper.rotate ? { rotate: keeper.rotate } : {}), fixed: true, links };
  }
  return { ...layout, actors };
}

/** Each shelf shop laid in a map (none when the shops are not given: a reader that does not place them). */
function checkShelvesLaid(maps: readonly CampaignMap[], shops: readonly Shop[]): void {
  for (const s of shelves(shops)) {
    if (!/^[a-z]/.test(s.map!)) throw new Error(`data/shops/${s.id}: a shelf in the game's map ${s.map}: not yet (a shelf stands in a campaign map, whose scene lays it out)`);
    const laid = maps.some((m) => m.data.id === s.map && m.layout.actors.some((a) => a.actor === s.keeper && a.links?.some((l) => l.type === "ForSale")));
    if (!laid) throw new Error(`data/shops/${s.id}: a shelf in the map ${s.map}, whose scene lays no keeper for it (an empty shelf = "${s.id}")`);
  }
}

/** The campaign's flags the maps' actors and pieces name (`presence`, `struck`, `gone`, `on`, `lit`, `shot`, `eye`, `falls`), each
 *  once: game flags the runtime keeps as the playthrough has them. Not a placement's `own` (nor a lamp's presence naming
 *  one): that one is its copy's tree's game flag (maps/content.ts declareOn), told by the game as its torch catches. */
export function mapFlags(maps: readonly CampaignMap[]): string[] {
  const ids = new Set<string>();
  const owns = new Set(maps.flatMap((m) => m.layout.actors.flatMap((a) => (a.own ? [a.own] : []))));
  for (const m of maps) {
    for (const a of m.layout.actors) {
      if (a.presence && !a.presence.game) ids.add(a.presence.flag);
      if (a.struck) ids.add(a.struck);
      if (a.gone) ids.add(a.gone);
      if (a.on) ids.add(a.on);
      if (a.lit) ids.add(a.lit);
      if (a.shot) ids.add(a.shot);
      if (a.eye) ids.add(a.eye.flag);
      if (a.falls) ids.add(a.falls.flag).add(a.falls.landed);
    }
    // (the game's own, the lens, is no flag of the campaign's)
    for (const l of m.layout.lamps ?? []) if (l.presence && !l.presence.game) ids.add(l.presence.flag);
    for (const p of m.layout.pieces) if (!p.presence.game) ids.add(p.presence.flag);
  }
  // (each chest's own, set once it is opened: chests.ts)
  for (const c of chestsOf(maps)) ids.add(c.flag);
  return [...ids].filter((id) => !owns.has(id));
}
