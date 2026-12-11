// The maps submod's content module: the maps of the campaign's data/maps made maps of the game (longshot/content's
// `map`), from each map.json and its scene (map.glb): its arrival points, the game's actors placed in it, its solid
// boxes as its collision. Maps joined by seams are one map of the game, side by side (shared/places.ts): one `map` for
// the group, each member's pieces moved to its place. The runtime part (exits, the campaign's meshes drawn) reads the
// same layouts. Its names are this mod's (`M<word of system/campaign-maps>_<GameId>`: shared/names.ts).

import { has } from "longshot";
import { actor, flag, map, patch, tree } from "longshot/content";
import * as log from "longshot/log";

import { anchoredAtData, dataDir } from "../vendor/@longshot/campaign-lib@0.1.0/dist/data/read.js";
import { MODS } from "../vendor/@longshot/campaign-lib@0.1.0/dist/data/mods.js";
import { there } from "../vendor/@longshot/campaign-lib@0.1.0/dist/data/siblings.js";
import { shelves } from "../vendor/@longshot/campaign-lib@0.1.0/dist/shops/shelf.js";
import { type Box, type Turf, presenceFlag } from "../vendor/@longshot/campaign-lib@0.1.0/dist/maps/map.js";
import {
  movedBox,
  placed,
  placesOf,
  setPlaces,
  setWalkPaths,
  turnOf,
  walksOf,
} from "../vendor/@longshot/campaign-lib@0.1.0/dist/maps/places.js";
import { solidOf } from "../vendor/@longshot/campaign-lib@0.1.0/dist/maps/map.js";
import {
  type CampaignMap,
  MAPS,
  gameId,
  laidIn,
  mapFlags,
  readMaps,
} from "../vendor/@longshot/campaign-lib@0.1.0/dist/maps/read.js";
import {
  type Gimmicks,
  checkLit,
  onParts,
  onTree,
  readGimmicks,
} from "../vendor/@longshot/campaign-lib@0.1.0/dist/maps/gimmicks.js";
import { readBegin } from "../vendor/@longshot/campaign-lib@0.1.0/dist/maps/begin.js";
import { LEAF_LEAVES, leafLeaves } from "../vendor/@longshot/campaign-lib@0.1.0/dist/maps/leaf.js";
import {
  OPENED_COMPONENTS,
  chestsOf,
  openedGameName,
} from "../vendor/@longshot/campaign-lib@0.1.0/dist/maps/chests.js";
import { abyssUnder } from "./abyss.ts";
import { readMapEdits } from "../vendor/@longshot/campaign-lib@0.1.0/dist/maps/mapedit.js";
import { declareMapEdits } from "./mapedits.ts";
import { lampLights, lookActors } from "./game-look.ts";
import { lookByGame } from "../vendor/@longshot/campaign-lib@0.1.0/dist/maps/look.js";
import { rotateIn, triple } from "./placing.ts";

/** content.map's own shapes: a map, one of its actors. */
type MapDef = Parameters<typeof map>[0];
type MapActor = NonNullable<MapDef["actors"]>[number];

/** A box of a map's scene as content.map takes it (a solid): moved to its place, lifted. */
function boxIn(
  id: string,
  b: Box,
): {
  position: [number, number, number];
  size: [number, number, number];
  turn?: number;
  navmesh?: false;
  presets?: string[];
} {
  const s = solidOf(movedBox(id, b));
  return {
    position: triple(s.position),
    size: triple(s.size),
    ...(s.turn ? { turn: s.turn } : {}),
    ...(b.navmesh === false ? { navmesh: false as const } : {}),
    ...(b.presets ? { presets: [...b.presets] } : {}),
  };
}

/** A turf stand-in as content.map's turf takes an area: its rectangle (width and depth, the game's x and z) about its
 *  centre, moved to its place and lifted as the map's solids are, its turn, its kind. */
function turfIn(
  id: string,
  t: Turf,
): { position: [number, number, number]; size: [number, number]; turn?: number; kind: string } {
  const b = boxIn(id, t);
  return { position: b.position, size: [b.size[0], b.size[2]], ...(b.turn ? { turn: b.turn } : {}), kind: t.kind };
}

/** Each group of joined maps (or a map joined to none) made a map of the game: the game name by each map's id (the
 *  members of a group share theirs). `begin` (the start's `arrive`): its map's group is the one a new game loads
 *  (content.map's newGame), in place of the game's Kokiri Forest, laid out from that map, at its arrival point (the
 *  game's opening opens it there, as a travel's arrival: no travel after, src/start/runtime.ts). */
/** The placements with `on` made copies of their game actors, each with the tree that sets its own flag once the actor
 *  is on (shared/gimmicks.ts): the copy's game name by `<map>#<index in its layout>`. Its own flag a game flag of this
 *  mod's (the runtime sets the placements' `on` flag once each of its own is: gimmicks.ts). */
export function declareOn(maps: readonly CampaignMap[], g: Gimmicks): Map<string, string> {
  const made = new Map<string, string>();
  const parts = onParts(maps, g);
  if (!parts.length) return made;
  if (!has("content.tree") || !has("content.actor")) {
    log.warn(
      `maps: this game makes no behaviour trees: ${parts.length} placement(s) with on stay the game's own, and their flags are never set`,
    );
    return made;
  }
  for (const p of parts) {
    const full = flag({ id: p.part, kind: "bool" });
    const t = tree(onTree(p, full));
    made.set(
      `${p.map}#${p.index}`,
      actor({ id: p.part, from: p.recipe.actor, components: { AIInfo: { RootAIRef: t } } }),
    );
  }
  log.info(
    `maps: ${parts.length} placement(s) set a flag once on (${[...new Set(parts.map((p) => p.flag))].join(", ")})`,
  );
  return made;
}

export function declareMaps(
  maps: readonly CampaignMap[],
  begin?: { readonly map: string; readonly start: string },
  on: ReadonlyMap<string, string> = new Map(),
): { [id: string]: string } {
  const made: { [id: string]: string } = {};
  if (!has("content.map")) return made;
  if (begin && !maps.some((m) => m.data.id === begin.map && m.layout.starts.some((s) => s.name === begin.start))) {
    throw new Error(
      `data/start/start.json at arrive: ${begin.map}:${begin.start} is no arrival point of the campaign's maps`,
    );
  }
  const places = placesOf(maps, begin?.map);
  setPlaces(places);
  setWalkPaths(walksOf(maps));
  // (the campaign's flags the maps' actors are there by, or set when struck: game flags, so a placement's Presence can
  // name them; the runtime keeps each as the playthrough has it, as the campaign's flags are kept in its save data)
  for (const id of mapFlags(maps)) flag({ id, kind: "bool" });
  const chests = chestsOf(maps);
  const chestAt = new Map(chests.map((c) => [`${c.map}#${c.index}`, c] as const));
  const byId = new Map(maps.map((m) => [m.data.id, m] as const));
  const done = new Set<string>();
  for (const m of maps) {
    const place = places.get(m.data.id)!;
    if (done.has(place.game)) continue;
    done.add(place.game);
    const group = place.members.map((id) => byId.get(id)!);
    // (the group's settings are its first map's: the one it is laid out from)
    const first = group.find((g) => gameId(g.data.id) === place.game)!;
    // (the looks the game draws: each map's pieces, after its own actors, placed and turned with it)
    // (a map's look is the game's when its map.json says so, or every map's with the setting on)
    const byGame = group.filter((m) => lookByGame(m));
    const looks = byGame.length
      ? byGame.flatMap(({ data }) =>
          lookActors(byId.get(data.id)!).map((a): MapActor => ({
            actor: a.actor,
            position: triple(placed(data.id, a.position)),
            // (turned with its map: content.map's rotate is in radians, the map's turn in degrees, placing.ts)
            ...(rotateIn(data.id, undefined) ? { rotate: rotateIn(data.id, undefined) } : {}),
            static: true as const,
          })),
        )
      : [];
    const name = map({
      id: place.game,
      base: first.data.base,
      ...(first.data.sky ? { sky: first.data.sky } : {}),
      ...(first.data.clock !== undefined ? { clock: first.data.clock } : {}),
      starts: group.flatMap(({ data, layout }) =>
        layout.starts.map((s) => ({
          name: s.name,
          position: [...placed(data.id, s.position)],
          turn: s.turn + turnOf(data.id),
        })),
      ),
      actors: group
        .flatMap(({ data, layout }, g) => {
          // (a link's index is its map's: the group's actors are its maps' one after the other)
          const offset = group.slice(0, g).reduce((n, m) => n + m.layout.actors.length, 0);
          return layout.actors.map((a, k): MapActor => ({
            actor: on.get(`${data.id}#${k}`) ?? a.actor,
            // (a chest kept opened: the game's while it is not opened yet, chests.ts)
            ...(!a.presence && chestAt.has(`${data.id}#${k}`)
              ? { presence: { flag: `:${chestAt.get(`${data.id}#${k}`)!.flag}`, not: true } }
              : {}),
            position: triple(placed(data.id, a.position)),
            // (turned with its map: its yaw and the map's, placing.ts)
            ...(rotateIn(data.id, a.rotate) ? { rotate: rotateIn(data.id, a.rotate) } : {}),
            ...(a.scale ? { scale: triple(a.scale) } : {}),
            ...(a.fixed ? { static: true } : {}),
            ...(a.params ? { params: { ...a.params } } : {}),
            ...(a.name ? { name: a.name } : {}),
            ...(a.flag ? { flag: a.flag.reset === undefined ? true : { reset: a.flag.reset } } : {}),
            // (a campaign flag's, or the game's own: the lens, as the game's lens actors are there by it)
            ...(a.presence
              ? { presence: { flag: presenceFlag(a.presence), ...(a.presence.not ? { not: true } : {}) } }
              : {}),
            ...(a.links
              ? { links: a.links.map((l) => ({ to: l.to + offset, ...(l.type ? { type: l.type } : {}) })) }
              : {}),
            // (its rail, from where it stands)
            ...(a.rail
              ? {
                  rail: a.rail.map((p) =>
                    triple(placed(data.id, [a.position[0] + p[0], a.position[1] + p[1], a.position[2] + p[2]])),
                  ),
                }
              : {}),
          }));
        })
        .concat(
          // (after every map's own, so no link's index moves: each kept chest's opened copy, at its place, there once it
          // is opened)
          group.flatMap(({ data, layout }) =>
            chests
              .filter((c) => c.map === data.id)
              .map((c): MapActor => {
                const a = layout.actors[c.index];
                return {
                  actor: openedGameName(c.actor, c.opened),
                  position: triple(placed(data.id, a.position)),
                  ...(rotateIn(data.id, a.rotate) ? { rotate: rotateIn(data.id, a.rotate) } : {}),
                  ...(a.fixed ? { static: true } : {}),
                  presence: { flag: `:${c.flag}` },
                };
              }),
          ),
        )
        .concat(looks),
      // (the maps' groups, one after the other: an actor's index its map's after the maps before, a held group's its
      // map's after the groups before)
      ...(group.some((m) => m.layout.groups.length)
        ? {
            groups: group.flatMap(({ layout }, g) => {
              const actorsBefore = group.slice(0, g).reduce((n, m) => n + m.layout.actors.length, 0);
              const groupsBefore = group.slice(0, g).reduce((n, m) => n + m.layout.groups.length, 0);
              return layout.groups.map((gr) => ({
                logic: gr.logic,
                refs: gr.refs.map((r) => ({
                  id: r.id,
                  ...(r.to !== undefined ? { to: r.to + actorsBefore } : { group: r.group! + groupsBefore }),
                  ...(r.path ? { path: r.path } : {}),
                })),
              }));
            }),
          }
        : {}),
      // (its solids, and a pit floor under them all: falling off its edges or into a hole is falling out, the game's way)
      solids: ((s) => [...s, ...[abyssUnder(s)].filter((a) => a !== null)])(
        group.flatMap(({ data, layout }) => layout.solids.map((b) => boxIn(data.id, b))),
      ),
      ...(group.some((m) => m.layout.waters.length)
        ? {
            waters: group.flatMap(({ data, layout }) =>
              layout.waters.map((b) => ({ ...boxIn(data.id, b), ...(b.plane ? { actor: b.plane } : {}) })),
            ),
          }
        : {}),
      // (the game's field grass, Hyrule Field's turf, over the maps' turf stand-ins: laid by the game on their solids)
      ...(group.some((m) => m.layout.turfs.length)
        ? { turf: { areas: group.flatMap(({ data, layout }) => layout.turfs.map((t) => turfIn(data.id, t))) } }
        : {}),
      // (its navmesh, made by the game as the map loads: of its solids (but those of navmesh = 0) and the game's actors
      // placed in it, and the maps' navmesh areas (their navmesh = 1 stand-ins), moved to their place and lifted)
      navmesh: group.some((m) => m.layout.navAreas.length)
        ? {
            areas: group.flatMap(({ data, layout }) =>
              layout.navAreas.map((t) => t.map((p) => triple(placed(data.id, p)))),
            ),
          }
        : true,
      ...(begin && place.members.includes(begin.map) ? { newGame: begin.start } : {}),
      // (its lamps as the game's own point lights, with the look the game draws)
      ...(byGame.some((m) => (m.layout.lamps ?? []).length)
        ? {
            lights: byGame.flatMap(({ data, layout }) =>
              lampLights(layout.lamps ?? []).map((l) => ({ ...l, position: triple(placed(data.id, l.position)) })),
            ),
          }
        : {}),
    });
    for (const id of place.members) made[id] = name;
  }
  return made;
}

/** A grotto of a map of its own, whose bean leaf rises into an exit (the kids' hideout): the game's way out of a grotto
 *  (GimmickFlow_Common's HidingHole_Exit_01: the leaf rises, the screen fades out, Link is warped to the hole's exit in
 *  the field and jumps out as it fades in) is ended black at the top of the shaft instead, before the warp, while
 *  LEAF_LEAVES is set (the runtime sets it in such a map): Link on the leaf in the exit's box, the exit's load follows
 *  and the next map fades in at its arrival, as a game grotto's field does. Elsewhere (a game's own grotto) the flag is
 *  clear and the flow the game's. */
export function declareLeafOut(maps: readonly CampaignMap[]): boolean {
  if (!maps.some(leafLeaves)) return false;
  const full = flag({ id: LEAF_LEAVES, kind: "bool" });
  patch({
    target: "Event/EventFlow/GimmickFlow_Common.bfevfl.zs",
    description:
      "a grotto's leaf rising into another map: the way out ends black at the shaft's top, the exit's load follows",
    flow: [
      {
        op: "action",
        id: "LeafOutEnd",
        actor: "EventSystemActor",
        action: "EventWait",
        params: { Frames: 1, IsWaitEnd: true },
      },
      // (Event90: the exit's warp to the hole's exit (EventPlayerWarpToStarterLinkAnchor), after the fade out)
      { op: "branch", id: "LeafOut", before: "Event90", flag: `:${LEAF_LEAVES}`, then: "LeafOutEnd" },
    ],
  });
  // (and the exit's load black at once: the event's own fade is let go as it ends, and the travel that follows
  // (world.travel's Dm_SY_BancChangeGo) fades out from the shaft seen again; while the flag is set, its fade out
  // (Event1, after the scenery's change) is the same fade in no time)
  patch({
    target: "Event/EventFlow/Dm_SY_BancChangeGo.bfevfl.zs",
    description: "a grotto's leaf rising into another map: the exit's load black at once",
    flow: [
      {
        op: "action",
        id: "LeafGoFade",
        actor: "UISystemActor",
        action: "EventEventFadeOut",
        params: { Color: 0, IsNoPlayAnime: true, IsWaitEnd: true, Length: 0 },
      },
      { op: "branch", id: "LeafGoBlack", before: "Event1", flag: `:${LEAF_LEAVES}`, then: "LeafGoFade" },
    ],
  });
  log.info(
    `maps: a grotto's leaf rising into another map (${maps
      .filter(leafLeaves)
      .map((m) => m.data.id)
      .join(", ")}): its way out ends at the shaft's top while ${full} is set`,
  );
  return true;
}

/** The chests kept opened (shared/chests.ts, a stopgap: the game sets no chest's done flag in a mod's map): for each
 *  chest actor the maps use with a done flag, a copy of it already opened (its `IsOpened` true from the start), which
 *  the maps place where each chest of that kind is, there once the campaign's flag of it is set (declareMaps). */
export function declareOpened(maps: readonly CampaignMap[]): void {
  const chests = chestsOf(maps);
  if (!chests.length) return;
  if (!has("content.actor")) {
    log.warn(`maps: this game makes no actors: ${chests.length} chest(s) show closed again once opened`);
    return;
  }
  const kinds = new Map(chests.map((c) => [c.opened, c.actor] as const));
  for (const [id, from] of kinds) {
    const name = actor({ id, from, components: OPENED_COMPONENTS });
    if (name !== openedGameName(from, id))
      log.warn(`maps: ${from}'s opened copy is ${name}, not ${openedGameName(from, id)} as the runtime looks for it`);
  }
  log.info(
    `maps: ${chests.length} chest(s) kept opened by the campaign's flags (${[...kinds.values()].join(", ")} opened copies)`,
  );
}

anchoredAtData();
// (the pickups lie in the maps: made by the pickups submod, laid here by their game names; and the shelf shops: the
// game's shopkeeper and goods placed where the scenes lay them, the shops submod's data. Each sibling is optional:
// without it none of its is laid, said once here, and a scene that lays one is refused by name)
there(MODS.pickups, "laying a pickup in a map");
there(MODS.shops, "laying a shelf shop in a map");
there(MODS.items, "placing an item of the campaign's in a map");
const { pickups, shops } = laidIn();
const maps = readMaps(pickups, shops);
declareLeafOut(maps);
declareOpened(maps);
const gimmicks = readGimmicks(dataDir(MAPS));
// (a torch lit by a flag has its rule: said here, at the start, not as the runtime first lights it)
checkLit(maps, gimmicks);
const made = declareMaps(maps, readBegin(), declareOn(maps, gimmicks));
declareMapEdits(readMapEdits());
log.info(
  `maps: ${maps.length} maps read, ${Object.keys(made).length} made; ${pickups.filter((p) => !p.at).length} pickups, ${shelves(shops).length} shelves laid`,
);
