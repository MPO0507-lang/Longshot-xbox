// The map structure (flame.map/1, game/mods/campaign-maps/docs/map.md): map.json read through the data API, and its scene (map.glb)
// turned into what the game's map is made of: arrival points, the game's actors placed, solid boxes, exits and seams.

import { At, GAME_NAME, ID, type Json, type Localized, type Versions, list, localized, number, object, optional, path, readFile, text } from "../data/read.ts";
import type { SceneNode } from "./glb.ts";
import { type Lamp, type LightKey, readLamp, readLight } from "./light.ts";

export type MapData = {
  readonly id: string;
  readonly name: Localized;
  /** The glb, from the campaign's root. */
  readonly scene: string;
  /** The game map whose engine settings it takes. */
  readonly base: string;
  /** A game map whose sky it stands under (its parameters' name), in place of the base's. */
  readonly sky?: string;
  /** true: the hour passes there (the sky follows it, the Sun's Song works); false: time stands still. */
  readonly clock?: boolean;
  /** Its look drawn by the game as its own models (look.ts): left out or true, the default; false, by Longshot's world
   *  layer (its look.glb) instead: a map whose look the game's models do not draw right yet. */
  readonly gameLook?: boolean;
  /** The light its campaign meshes are lit by through the day (shared/light.ts); left out, Longshot's default. */
  readonly light?: readonly LightKey[];
  readonly music?: string;
  readonly ambient?: string;
  readonly joins: readonly string[];
};

export type Vec3 = readonly [number, number, number];
export type Start = { readonly name: string; readonly position: Vec3; readonly turn: number };
/** A game actor placed: `fixed` in the map's static placements (the empty's `static = 1`: scenery, a water plane). */
/** A placement's parameter (its Dynamic's): a value, or `{ value, type }` naming its type (a float that is whole). */
export type Param = boolean | number | string | { readonly value: boolean | number | string; readonly type: string };
/** A link to another of the map's actors, by its index in the layout's actors, of the game's type (Reference). */
export type Link = { readonly to: number; readonly type?: string };
export type Placed = {
  readonly actor: string;
  readonly position: Vec3;
  readonly rotate?: Vec3;
  readonly scale?: Vec3;
  readonly fixed?: true;
  readonly params?: { readonly [name: string]: Param };
  /** Its placement's name (a Gold Skulltula's landing anchor: AvoidTarget). */
  readonly name?: string;
  readonly links?: readonly Link[];
  /** Its placement's saved done flag (a Gold Skulltula's, a chest's): `{}`, or the game's reset type. */
  readonly flag?: { readonly reset?: number };
  /** There only while one of the campaign's flags is set (unset with `not`): the game's Presence (a Gold Skulltula
   *  that comes once its tree is struck). */
  readonly presence?: Presence;
  /** The campaign's flag set when the actor is struck: when something it drops appears at it (a tree's stick). */
  readonly struck?: string;
  /** With `struck`: the game's actors it drops (a tree's `Obj_DekuStick`), the only ones whose appearing at it is its
   *  strike; left out, its placement's own drop (`params.Drop__DropActor`), else any actor. */
  readonly drops?: readonly string[];
  /** The campaign's flag set when the actor is gone for good while Link is near: destroyed (a web burnt, a rock blown
   *  up), not left behind. */
  readonly gone?: string;
  /** One the game will not lift, lifted all the same through the game's small rock (maps/heave.ts): the game's
   *  gauntlet Link needs for it, or a better one (`Item_Gauntlet_Goron`). */
  readonly heave?: string;
  /** The campaign's flag the actor sets once it is on (a floor switch pressed, a torch lit): a copy of the game's actor
   *  whose tree sets it (shared/gimmicks.ts, its recipe in data/maps/gimmicks.json). Several placements naming the same
   *  flag: it is set once each of them is on. */
  readonly on?: string;
  /** With `on`: the placement's own flag, set once it is on and kept with the playthrough (a torch lit stays lit after
   *  a load: lit again as the map is entered, by the gimmicks' `lights`); a lamp's `presence` names it to burn with that
   *  one torch. Left out: `<on>On<n>`, n from 1 in the maps' order. */
  readonly own?: string;
  /** A torch lit while one of the campaign's flags is set: the game's own actor (unlit), lit by the gimmicks' `lights`
   *  as the flag is set and each time its map is entered while it is (the mine's torch by its floor switch). */
  readonly lit?: string;
  /** The campaign's flag set when a slingshot seed Link looses is aimed at it (a web the shot clears: shared/gimmicks.ts). */
  readonly shot?: string;
  /** A pickup of the campaign's lies here (data/pickups, by id): `actor` and `presence` are its, set as the maps are
   *  read (maps/content.ts). */
  readonly pickup?: string;
  /** A shelf shop's piece stands here (data/shops, `way: "shelf"`): its keeper (`goron-stall`) or an offer's goods
   *  (`goron-stall/0`); `actor` and the rest are the shop's, set as the maps are read (maps/read.ts). */
  readonly shelf?: string;
  /** The rail it moves along, each point from where it stands (the game's axes, metres): a grotto's bean leaf rising
   *  to the field. */
  readonly rail?: readonly Vec3[];
  /** The game's eye switch (`Obj_EyeSwitch_A_02`): the campaign's flag set when a shot hits it (maps/eyes.ts), `by`
   *  the one shot it takes (a slingshot's seed, an arrow, a fire arrow; left out, any of them). */
  readonly eye?: { readonly flag: string; readonly by?: Shot };
  /** Placed where it rests (the floor), held up at the mark `from` (another actor of the layout, by its index: a chest
   *  stuck to a roof in a web) until the campaign's flag `flag` is set, then it falls under gravity to its place and
   *  `landed` is set; with `landed` set it is left where it is placed (maps/gimmicks.ts). */
  readonly falls?: Falls;
};
/** A placement's fall: the flag that drops it, the layout's actor marking where it hangs until then, the flag set once down. */
export type Falls = { readonly flag: string; readonly from: number; readonly landed: string };
/** A shot an eye switch takes: a slingshot's Deku seed, an arrow (a fire arrow is one too), a fire arrow. */
export type Shot = "seed" | "arrow" | "fire";
export const SHOTS: readonly Shot[] = ["seed", "arrow", "fire"];
/** The game's own lens actors (its fake walls and hidden floors, `Obj_Well_GlassTruth_A_01`; its invisible
 *  characters and foes, `Npc_Invisible_*`, `Enemy_Keese_Truth`): the game shows and hides them itself. */
export const GAME_LENS = /GlassTruth|_Truth$|^Npc_Invisible_/;
/** One of a group's refs: an actor of the layout (`to`, its index) or a group it holds (`group`, its index), by the
 *  name the game's logic module knows it by (`id`), at its path in the group. */
export type GroupRef = { readonly id: string; readonly to?: number; readonly group?: number; readonly path?: string };
/** One of the game's logic modules run over some of the map's actors: the game's AiGroups (a grotto's way in and out). */
export type Group = { readonly logic: string; readonly refs: readonly GroupRef[] };
/** A box of the scene: where, its size (metres), its turn about the up axis; a solid of `navmesh: false` left out of
 *  the map's navmesh (still solid: the game's characters walk round it); `presets` the game's material presets its
 *  surface is of (a wall's `presets`: `HotStone` burns Link as the game's lava floors, `Floor_Abyss` a pit's floor he
 *  falls out at), the ground's when left out. */
export type Box = { readonly position: Vec3; readonly size: Vec3; readonly turn: number; readonly navmesh?: false; readonly presets?: readonly string[] };
/** A box of water: `plane` the game's water plane drawing it (none: the framework's default, the open water's). */
export type Water = Box & { readonly plane?: string };
/** A triangle of walkable ground of the map's navmesh (a `navmesh = 1` stand-in's), the scene's points. */
export type NavTriangle = readonly [Vec3, Vec3, Vec3];
/** Triangles of navmesh areas of one map, at most (content.map's). */
export const NAV_TRIANGLES = 8192;
/** A loading zone: to a map's arrival; with `open`, only once that campaign flag is set (the mine's mouth, its web
 *  burnt). */
export type Exit = Box & { readonly to: string; readonly start: string; readonly open?: string };
export type Join = Box & { readonly to: string };
/** The game's field grass over a rectangle (a `turf` stand-in): its box (its top the ground it grows on), its kind. */
export type Turf = Box & { readonly kind: TurfKind };
/** The game's turf kinds a map's grass may be, Hyrule Field's (Foliage/ResTurfList/Default). */
export const TURF_KINDS = ["Default", "Fresh", "FreshHalf"] as const;
export type TurfKind = (typeof TURF_KINDS)[number];
/** A flag's presence: there while it is set (while it is not, with `not`). */
export type Presence = { readonly flag: string; readonly not?: true; readonly game?: true };

/** The game's flag set while Link sees through the Lens of Truth (the goggles worn and their magic lasting): found in
 *  the game, 2026-12-05 (the game's flags' changes as the lens was put on and off; its name by its MurmurHash3). */
export const LENS_FLAG = "PlayerStatus.IsActiveGlassTruth";
/** A presence's reserved word for the lens (`lens = "shown"` is `presence = "@Lens"`, "hidden" `"!@Lens"`: the
 *  exporter writes it so; its pieces' file piece-Lens.glb). */
export const LENS_WORD = "@Lens";
/** The flag a presence reads: the game's by its name (the lens), else the campaign's own (`:id`). */
export const presenceFlag = (p: Presence): string => (p.game ? p.flag : `:${p.flag}`);
/** A piece of the map there only while a campaign flag says so (`presence` on a mesh of its look, a wall box, or a
 *  collection holding them): drawn from its own file (`drawn`: a mesh of the look, its file's the presence's,
 *  `pieceFile`), shown and hidden as the flag changes; `box` its bounds while it is solid (null: it only draws), kept
 *  out of by Link while it is there (game/mods/campaign-maps/docs/map.md, Pieces). */
export type Piece = { readonly name: string; readonly presence: Presence; readonly drawn: boolean; readonly box: Box | null };

/** A piece's file beside the map's scene, by its presence: `piece-<flag>.glb`, `piece-not-<flag>.glb` (as
 *  game/mods/campaign-maps/tools/export_map.py writes them). */
export const pieceFile = (scene: string, p: Presence): string =>
  scene.replace(/[^/]*$/, `piece-${p.not ? "not-" : ""}${p.game && p.flag === LENS_FLAG ? "Lens" : p.flag}.glb`);

/** A key of a room's animation: its time (seconds), its pivot's move from its rest (the scene's axes) and its turn
 *  about the pivot (yaw, pitch, roll in degrees, as an actor's). */
export type RoomKey = readonly [t: number, x: number, y: number, z: number, yaw: number, pitch: number, roll: number];
/** A room's animation: its keys, from 0 to `length`. */
export type RoomAnim = { readonly length: number; readonly keys: readonly RoomKey[] };
/** A room of a map (a collection with the custom property room: game/mods/campaign-maps/docs/map.md, Rooms): its meshes drawn from
 *  their own file (`roomFile`) while Link is within `near` metres of its bounds, moved and turned about its pivot from
 *  code (the maps' export `room`) or by its animations; `boxes` the solids that follow it (its walls and meshes, when it
 *  `moves`: kept out of as a piece's; else they are the map's own solids, fixed); `when` an animation played as a flag
 *  is set. */
export type Room = {
  readonly name: string;
  readonly near: number;
  readonly bounds: { readonly min: Vec3; readonly max: Vec3 };
  readonly pivot: Vec3;
  readonly moves: boolean;
  readonly boxes: readonly Box[];
  readonly when: readonly { readonly flag: string; readonly anim: string }[];
  readonly anims: { readonly [name: string]: RoomAnim };
};

/** A room's file beside the map's scene: `room-<Name>.glb` (as game/mods/campaign-maps/tools/export_map.py writes it). */
export const roomFile = (scene: string, name: string): string => scene.replace(/[^/]*$/, `room-${name}.glb`);

const ROOM_NAME = /^[A-Za-z][A-Za-z0-9]{0,31}$/;

/** What a map's scene comes to. */
export type Layout = {
  readonly starts: readonly Start[];
  readonly actors: readonly Placed[];
  /** Invisible walls and floors: the `wall` objects, and every mesh of the campaign's own look (solid as its bounds). */
  readonly solids: readonly Box[];
  /** Water Link swims in: the `water` boxes (drawn by the game's water plane Longshot places for each). */
  readonly waters: readonly Water[];
  /** The game's field grass: the `turf` stand-ins (never drawn nor solid; content.map's turf). */
  readonly turfs: readonly Turf[];
  /** Walkable ground of its navmesh where it has no solid: the `navmesh = 1` stand-ins' triangles (never drawn nor
   *  solid; content.map's navmesh areas). The navmesh is made of its solids (but those of navmesh false) and these. */
  readonly navAreas: readonly NavTriangle[];
  readonly exits: readonly Exit[];
  readonly joins: readonly Join[];
  /** The game's logic modules run over its actors (the `group` empties), each held one after its holder. */
  readonly groups: readonly Group[];
  /** The campaign's own meshes, by object name (drawn by the runtime until the game's models can be written). */
  readonly looks: readonly string[];
  /** The pieces there by a flag (not in `solids` nor `looks`: their collision cannot be the map's, baked once). */
  readonly pieces: readonly Piece[];
  /** Its light through the day from its Blender scene's Sun and World (the node `sun`): none, [] (map.json's
   *  `light`, when it has one, is used over it). */
  readonly sun?: readonly LightKey[];
  /** Its lamps: its scene's Point lights (the nodes `lamp`). */
  readonly lamps?: readonly Lamp[];
  /** Its rooms: drawn while Link is near, moved and shown from code (the nodes `room`). */
  readonly rooms?: readonly Room[];
  /** The ways its characters walk (the empties `walk = "<path>/<k>"`): the campaign's maps have no navmesh, so an
   *  NPC walks a path drawn here (game/mods/campaign-npcs/docs/npc.md, Moves). */
  readonly walks?: readonly WalkPath[];
};

/** A way drawn in a map: its points in order (the map's own metres), and whether it goes round (`closed` on a point). */
export type WalkPath = { readonly name: string; readonly points: readonly Vec3[]; readonly closed: boolean };

/** A walk path's point: its path's name and its place along it (`pool-round/0`, `pool-round/1`...). */
const WALK_POINT = /^([a-z][a-z0-9]*(?:-[a-z0-9]+)*)\/(\d{1,2})$/;

/** An object whose fields are the author's names (a room's animations, its `when`'s flags). */
const named = (v: Json | undefined, at: At) => object(v, at, v !== null && typeof v === "object" && !Array.isArray(v) ? Object.keys(v) : []);

function roomOf(name: string, pivot: Vec3, v: Json, at: At): Room {
  const o = object(v, at, ["name", "near", "bounds", "moves", "when", "anims"]);
  const room = text(o.name ?? name, at.field("name"), { pattern: ROOM_NAME });
  const b = object(o.bounds ?? null, at.field("bounds"), ["min", "max"]);
  const corner = (x: Json, a: At): Vec3 => v3(list(x, a, { min: 3, max: 3 }).map((n, k) => number(n, a.index(k))));
  const anims: { [name: string]: RoomAnim } = {};
  if (o.anims !== undefined) {
    const all = named(o.anims, at.field("anims"));
    for (const [k, a] of Object.entries(all)) {
      const here = at.field("anims").field(k);
      if (!ROOM_NAME.test(k)) here.fail("is not an animation's name (letters and digits, a letter first)");
      const ao = object(a, here, ["length", "keys"]);
      const keys = list(ao.keys ?? null, here.field("keys"), { min: 1, max: 6000 }).map((key, i) => {
        const vs = list(key, here.field("keys").index(i), { min: 7, max: 7 }).map((n, j) => number(n, here.field("keys").index(i).index(j)));
        return vs as unknown as RoomKey;
      });
      for (let i = 1; i < keys.length; i++) if (keys[i][0] < keys[i - 1][0]) here.field("keys").index(i).fail("is before the key before it");
      anims[k] = { length: number(ao.length ?? keys[keys.length - 1][0], here.field("length"), { min: 0, max: 600 }), keys };
    }
  }
  const when: { flag: string; anim: string }[] = [];
  if (o.when !== undefined) {
    for (const [flag, anim] of Object.entries(named(o.when, at.field("when")))) {
      const here = at.field("when").field(flag);
      if (!FLAG_ID.test(flag)) here.fail("is not a campaign flag's name");
      const a = text(anim, here, { pattern: ROOM_NAME });
      if (!anims[a]) here.fail(`names no animation of the room (${Object.keys(anims).join(", ") || "it has none"})`);
      when.push({ flag, anim: a });
    }
  }
  return {
    name: room,
    near: number(o.near ?? 40, at.field("near"), { min: 1, max: 2000 }),
    bounds: { min: corner(b.min ?? null, at.field("bounds").field("min")), max: corner(b.max ?? null, at.field("bounds").field("max")) },
    pivot,
    moves: o.moves === true,
    boxes: [],
    when,
    anims,
  };
}

/** How far up a map's scene is put in the game (metres): the base rooms' height bounds are 50 to 150 m (their own
 *  pieces sit at 100), and a scene is built around 0. */
export const LIFT = 100;

/** A scene's point in the game: lifted by LIFT. */
export const lifted = (p: Vec3): Vec3 => [p[0], p[1] + LIFT, p[2]];

const MAP: Versions<MapData> = {
  structure: "map",
  current: 1,
  migrate: {},
  read(o, at) {
    object(o, at, ["format", "id", "name", "scene", "base", "sky", "clock", "gameLook", "light", "music", "ambient", "joins"]);
    return {
      id: text(o.id, at.field("id"), { pattern: ID }),
      name: localized(o.name, at.field("name")),
      scene: path(o.scene ?? "map.glb", at.field("scene"), [".glb"]),
      base: optional(o, "base", at, (v, a) => text(v, a, { pattern: GAME_NAME })) ?? "SageRoom",
      sky: optional(o, "sky", at, (v, a) => text(v, a, { pattern: GAME_NAME })),
      clock: optional(o, "clock", at, (v, a) => {
        if (typeof v !== "boolean") a.fail("wants true or false");
        return v as boolean;
      }),
      gameLook: optional(o, "gameLook", at, (v, a) => {
        if (typeof v !== "boolean") a.fail("wants true or false");
        return v as boolean;
      }),
      light: optional(o, "light", at, readLight),
      music: optional(o, "music", at, (v, a) => path(v, a, [".ogg", ".wav"])),
      ambient: optional(o, "ambient", at, (v, a) => path(v, a, [".ogg", ".wav"])),
      joins: (optional(o, "joins", at, (v, a) => list(v, a, { max: 8 })) ?? []).map((v, i) => text(v, at.field("joins").index(i), { pattern: ID })),
    };
  },
};

export function readMapFile(file: string, value: Json): MapData {
  return readFile(MAP, file, value);
}

const round = (v: number) => Math.round(v * 1000) / 1000;
const v3 = (v: readonly number[]): Vec3 => [round(v[0]), round(v[1]), round(v[2])];
const deg = (rad: number) => round((rad * 180) / Math.PI);

function boxOf(n: SceneNode): Box {
  const b = n.bounds ?? { min: [-0.5, -0.5, -0.5], max: [0.5, 0.5, 0.5] };
  const size = v3([0, 1, 2].map((k) => Math.abs((b.max[k] - b.min[k]) * n.scale[k])));
  const centre = [0, 1, 2].map((k) => ((b.max[k] + b.min[k]) / 2) * n.scale[k]);
  // (the centre turned with the object about the up axis: Blender's boxes are mostly turned only about it)
  const c = Math.cos(n.turn);
  const s = Math.sin(n.turn);
  const position = v3([n.position[0] + c * centre[0] + s * centre[2], n.position[1] + centre[1], n.position[2] - s * centre[0] + c * centre[2]]);
  return { position, size, turn: deg(n.turn) };
}

/** A preset's name, as the game's physics settings name them (`HotStone`, `Floor_Abyss`). */
const PRESET = /^[A-Za-z][A-Za-z0-9_]{0,63}$/;

/** A wall's `presets`: the game's material presets, one or more by name, commas between (`"HotStone"`). */
function presetsOf(v: Json, at: At): string[] {
  const names = text(v, at).split(",").map((s) => s.trim());
  if (!names.length || names.length > 8 || names.some((s) => !PRESET.test(s))) at.fail("is one to eight of the game's material presets, by name, commas between (\"HotStone\", \"Material_Stone, Floor_Abyss\")");
  return names;
}

/** A solid's box: `navmesh = 0` on it, left out of the map's navmesh; a wall's `presets`, its surface's. */
function solidBox(n: SceneNode, x: SceneNode["extras"], here?: At): Box {
  const b = x.navmesh === 0 ? { ...boxOf(n), navmesh: false as const } : boxOf(n);
  return "presets" in x && here ? { ...b, presets: presetsOf(x.presets as Json, here.field("presets")) } : b;
}

/** A map's scene read: each object by its custom property (one kind an object; game/mods/campaign-maps/docs/map.md). */
/** An empty's `flag`: 1 or true (the game's reset, 24), or a reset type (a whole number above 1). */
function flagOf(v: Json, at: At): { readonly reset?: number } {
  if (v === 1 || v === true) return {};
  return { reset: number(v, at, { min: 2, max: 0xffffffff, whole: true }) };
}

/** A game logic module's path, as a map's AiGroups name theirs. */
const LOGIC = /^Logic\/Module\/[A-Za-z0-9_]+\/[A-Za-z0-9_]+\.logic\.module\.ain$/;
/** A name a logic module knows an actor by (`Area_6575`), and a path in a group (`_5913/Area_6575`). */
const REF_ID = /^[A-Za-z0-9_]{1,63}$/;
const REF_PATH = /^[A-Za-z0-9_]{1,63}(\/[A-Za-z0-9_]{1,63}){0,3}$/;

/** An empty's `rail`: points from the actor, x, y (up), z in the game's axes, written one after the other
 *  ([x, y, z, x, y, z...]: a Blender property is a flat list), 2 to 64 of them. */
function railOf(v: Json, at: At): Vec3[] {
  if (!Array.isArray(v) || v.length % 3 !== 0 || v.length < 6 || v.length > 192) at.fail("wants 2 to 64 points, x, y, z one after the other");
  const n = (v as Json[]).map((x, k) => number(x, at.index(k), { min: -1000, max: 1000 }));
  const out: Vec3[] = [];
  for (let k = 0; k < n.length; k += 3) out.push(v3([n[k], n[k + 1], n[k + 2]]));
  return out;
}

/** One of the campaign's own flags, by its id (letters, digits and _, a letter first). */
const FLAG_ID = /^[A-Za-z][A-Za-z0-9_]{0,63}$/;
/** An `on` flag: one of the campaign's, letters and digits, short enough for its placements' own (`<flag>On<n>`) to be
 *  flags of the game's content too (at most 24, no `_`). */
const ON_ID = /^[A-Za-z][A-Za-z0-9]{0,17}$/;

/** An empty's `presence`: a flag's id, `!` before it for "while it is not set". */
function presenceOf(v: Json, at: At): Presence {
  const t = text(v, at, { pattern: /^!?([A-Za-z][A-Za-z0-9_]{0,63}|@Lens)$/ });
  const not = t.startsWith("!");
  const flag = not ? t.slice(1) : t;
  // (the lens: the game's own flag)
  if (flag === LENS_WORD) return { flag: LENS_FLAG, game: true, ...(not ? { not: true as const } : {}) };
  return not ? { flag, not: true } : { flag };
}

/** An object's `lens` as its presence: "shown" there only while Link sees through the Lens of Truth, "hidden" gone
 *  while he does (`@Lens`, `!@Lens`); a `presence` beside it must say the same (the exporter writes both). */
function withLens(x: SceneNode["extras"], at: At): SceneNode["extras"] {
  if (!("lens" in x)) return x;
  const lens = text(x.lens as Json, at.field("lens"), { pattern: /^(shown|hidden)$/ });
  const presence = lens === "shown" ? LENS_WORD : `!${LENS_WORD}`;
  if ("presence" in x && x.presence !== presence) at.field("lens").fail("and presence both: one flag an object (the lens is its presence)");
  return { ...x, presence };
}

/** An empty's `eye` (the flag a shot sets) and `by` (the shot it takes: seed, arrow or fire). */
function eyeOf(x: { readonly [key: string]: Json }, at: At): { readonly flag: string; readonly by?: Shot } {
  const flag = text(x.eye as Json, at.field("eye"), { pattern: FLAG_ID });
  if (!("by" in x)) return { flag };
  const by = text(x.by as Json, at.field("by"));
  if (!(SHOTS as readonly string[]).includes(by)) at.field("by").fail(`wants ${SHOTS.join(", ")}`);
  return { flag, by: by as Shot };
}

/** An actor's `lens`: the game's own lens actors show and hide themselves (leave it out on them). */
function lensOf(actor: string, at: At): Record<string, never> {
  if (GAME_LENS.test(actor)) at.fail(`is the game's own for ${actor}, a lens actor of the game's: leave it out`);
  return {};
}

/** An empty's `rotate`: three angles in degrees (each -360 to 360), made radians. */
function degrees(v: Json, at: At): Vec3 {
  if (!Array.isArray(v) || v.length !== 3) at.fail("wants three angles in degrees, about X, Y and Z");
  const a = (v as Json[]).map((d, k) => number(d, at.field(String(k)), { min: -360, max: 360 }));
  return [(a[0] * Math.PI) / 180, (a[1] * Math.PI) / 180, (a[2] * Math.PI) / 180];
}

/** An empty's `size`: its scale along the game's x, y (up) and z, each more than 0. */
function sizeOf(v: Json, at: At): Vec3 {
  if (!Array.isArray(v) || v.length !== 3) at.fail("wants three sizes, along the game's x, y (up) and z");
  const a = (v as Json[]).map((d, k) => number(d, at.index(k), { min: 0.001, max: 1000 }));
  return [a[0], a[1], a[2]];
}

/** An empty's `params` (its placement's parameters): names of letters, digits and _, each a value or `{ value, type }`. */
function paramsOf(v: Json, at: At): { readonly [name: string]: Param } {
  if (v === null || typeof v !== "object" || Array.isArray(v)) at.fail("wants an object");
  const o = v as { readonly [key: string]: Json };
  const out: { [name: string]: Param } = {};
  for (const [k, p] of Object.entries(o)) {
    const here = at.field(k);
    if (!/^[A-Za-z0-9_]+$/.test(k)) here.fail("is not a parameter's name (letters, digits and _)");
    const plain = (x: Json | undefined): x is boolean | number | string => ["boolean", "number", "string"].includes(typeof x);
    const q = p !== null && typeof p === "object" && !Array.isArray(p) ? (p as { readonly [key: string]: Json }) : null;
    if (plain(p)) out[k] = p;
    else if (q && plain(q.value) && typeof q.type === "string") out[k] = { value: q.value, type: q.type };
    else here.fail("wants true/false, a number, a text, or { value, type }");
  }
  return out;
}

export function layoutOf(file: string, nodes: readonly SceneNode[]): Layout {
  const at = new At(file);
  // (links name other empties: made indices once every actor is read)
  const linking: { from: number; names: readonly Json[]; at: At }[] = [];
  // (each fall's hanging mark, by its object's name: resolved once every actor is read)
  const falling: { actor: number; flag: string; hangs: Json; landed: string; at: At }[] = [];
  const index = new Map<string, number>();
  const out = { starts: [] as Start[], actors: [] as Placed[], solids: [] as Box[], waters: [] as Water[], turfs: [] as Turf[], navAreas: [] as NavTriangle[], exits: [] as Exit[], joins: [] as Join[], groups: [] as Group[], looks: [] as string[], pieces: [] as Piece[], sun: [] as LightKey[], lamps: [] as Lamp[], rooms: [] as Room[] };
  // (the rooms' meshes and walls, by their room's name: a moving room's boxes are its own, read once every room is)
  const inRoom: { room: string; box: Box; at: At }[] = [];
  const roomOfNode = (x: SceneNode["extras"], here: At): string | null => {
    if (!("room" in x) || typeof x.room !== "string") return null;
    if ("presence" in x) here.field("room").fail("is in a room and there by a flag: a room is shown from code, a piece by its flag (one of the two)");
    return text(x.room as Json, here.field("room"), { pattern: ROOM_NAME });
  };
  // (groups name actors and other groups by their objects' names: made indices once every object is read)
  const grouping: { name: string; logic: string; refs: { readonly [id: string]: Json }; at: At }[] = [];
  // (the walk paths' points, by path: put in order once every object is read)
  const walking = new Map<string, { k: number; at: Vec3; closed: boolean; here: At }[]>();
  for (const n of nodes) {
    const here = at.field(n.name);
    const x = withLens(n.extras, here);
    const kinds = ["actor", "pickup", "shelf", "start", "exit", "join", "wall", "water", "turf", "group"].filter((k) => k in x);
    if (kinds.length > 1) here.fail(`is both ${kinds.join(" and ")}: one kind an object`);
    // (a piece by a flag: a mesh of the look or a wall; an arrival, a way out, a seam or water is not one)
    if ("presence" in x && ["start", "exit", "join", "water", "turf", "group"].some((k) => k in x)) {
      const k = ["start", "exit", "join", "water", "turf", "group"].find((k) => k in x)!;
      here.field("presence").fail(k === "exit" ? "is not an exit's: an exit is open by a flag with open" : k === "water" ? "is not yet a water's: water by a flag needs Longshot (content.map's waters by a flag)" : `is not a ${k}'s: a piece by a flag is a mesh of the look or a wall`);
    }
    // (a solid left out of the navmesh: navmesh = 0; a navmesh area is the exporter's node nav, its stand-in not exported)
    if ("navmesh" in x && x.navmesh !== 0) here.field("navmesh").fail(x.navmesh === 1 ? "= 1 is a navmesh area's stand-in, exported as its triangles by game/mods/campaign-maps/tools/export_map.py (a node nav), never as a mesh" : "is 0 (a solid left out of the navmesh) or 1 (an area: game/mods/campaign-maps/tools/map_kit.py's nav_area)");
    if ("navmesh" in x && !("wall" in x) && (kinds.length || !n.bounds)) here.field("navmesh").fail("= 0 is on a wall or a mesh of the look (a solid left out of the navmesh)");
    if ("nav" in x) {
      const t = x.nav;
      if (kinds.length || !Array.isArray(t) || !t.length || t.length % 9 !== 0) here.field("nav").fail("wants a navmesh area's triangles, nine numbers each (the exporter's)");
      const n = (t as Json[]).map((v, k) => number(v, here.field("nav").index(k), { min: -100000, max: 100000 }));
      for (let k = 0; k < n.length; k += 9) out.navAreas.push([v3(n.slice(k, k + 3)), v3(n.slice(k + 3, k + 6)), v3(n.slice(k + 6, k + 9))]);
      if (out.navAreas.length > NAV_TRIANGLES) here.field("nav").fail(`makes the map's navmesh areas more than ${NAV_TRIANGLES} triangles`);
    } else if ("room" in x && x.room !== null && typeof x.room === "object") {
      out.rooms.push(roomOf(n.name.replace(/^Room/, ""), v3(n.position), x.room as Json, here.field("room")));
    } else if ("sun" in x) {
      if (out.sun.length) here.fail("is a second Sun: one a map");
      out.sun = [...readLight(x.sun as Json, here.field("sun"))];
    } else if ("walk" in x) {
      const m = WALK_POINT.exec(text(x.walk as Json, here.field("walk")));
      if (!m) here.field("walk").fail('wants "<path>/<k>": the path\'s name (lower case, -) and the point\'s place along it from 0');
      const closed = "closed" in x && x.closed !== 0 && x.closed !== false;
      walking.set(m![1], [...(walking.get(m![1]) ?? []), { k: Number(m![2]), at: v3(n.position), closed, here }]);
    } else if ("lamp" in x) {
      out.lamps.push(readLamp(n.name, v3(n.position), x.lamp as Json, here.field("lamp"), "presence" in x ? presenceOf(x.presence as Json, here.field("presence")) : undefined));
    } else if ("start" in x) {
      const name = text(x.start as Json, here.field("start"), { pattern: GAME_NAME });
      // (Link faces along the empty's arrow as Blender shows it, when it lies near the ground; an upright empty, its front)
      out.starts.push({ name, position: v3(n.position), turn: deg(n.facing) });
    } else if ("actor" in x) {
      const actor = text(x.actor as Json, here.field("actor"), { pattern: GAME_NAME });
      const scaled = n.scale.some((s) => Math.abs(s - 1) > 1e-4);
      // (an actor stands upright, turned about the up axis to face along the empty's arrow, as an arrival does: the
      // arrow empty's own tilt, lying along the ground, is not the actor's)
      const yaw = n.facing;
      const turned = Math.abs(yaw) > 1e-4;
      index.set(n.name, out.actors.length);
      if ("falls" in x || "hangs" in x || "landed" in x) {
        for (const k of ["falls", "hangs", "landed"]) if (!(k in x)) here.field(k).fail("goes with falls, hangs and landed: the flag that drops it, the object name of the mark it hangs at, the flag set once down");
        falling.push({ actor: out.actors.length, flag: text(x.falls as Json, here.field("falls"), { pattern: FLAG_ID }), hangs: x.hangs as Json,
          landed: text(x.landed as Json, here.field("landed"), { pattern: FLAG_ID }), at: here.field("hangs") });
      }
      if ("links" in x) {
        if (!Array.isArray(x.links)) here.field("links").fail("wants a list of other actors' object names");
        linking.push({ from: out.actors.length, names: x.links as Json[], at: here.field("links") });
      }
      out.actors.push({
        actor,
        ...("place_name" in x ? { name: text(x.place_name as Json, here.field("place_name"), { pattern: GAME_NAME }) } : {}),
        position: v3(n.position),
        // (or the rotation the custom property `rotate` names, degrees about the game's X, Y, Z: a Gold Skulltula
        // hanging upside down in a tree's crown, [180, yaw, 180], as the game places its own)
        ...("rotate" in x ? { rotate: v3(degrees(x.rotate as Json, here.field("rotate"))) } : turned ? { rotate: v3([0, yaw, 0]) } : {}),
        // (or the size the custom property `size` names, per axis of the game's (x, y up, z): an area's box)
        ...("size" in x ? { scale: v3(sizeOf(x.size as Json, here.field("size"))) } : scaled ? { scale: v3(n.scale) } : {}),
        ...(x.static === 1 || x.static === true ? { fixed: true as const } : {}),
        ...("params" in x ? { params: paramsOf(x.params as Json, here.field("params")) } : {}),
        // (its saved done flag: `flag = 1`, or the game's reset type (24 when 1))
        ...("flag" in x ? { flag: flagOf(x.flag as Json, here.field("flag")) } : {}),
        // (there only while a campaign flag says so; the flag set when it is struck)
        ...("presence" in x ? { presence: presenceOf(x.presence as Json, here.field("presence")) } : {}),
        ...("struck" in x ? { struck: text(x.struck as Json, here.field("struck"), { pattern: FLAG_ID }) } : {}),
        // (what it drops: what its strike is told by)
        ...("drops" in x
          ? "struck" in x
            ? { drops: list(x.drops as Json, here.field("drops"), { min: 1, max: 8 }).map((v, i) => text(v, here.field("drops").index(i), { pattern: GAME_NAME })) }
            : here.field("drops").fail("is what a placement with struck drops: it goes with struck")
          : {}),
        ...("gone" in x ? { gone: text(x.gone as Json, here.field("gone"), { pattern: FLAG_ID }) } : {}),
        ...("on" in x ? { on: text(x.on as Json, here.field("on"), { pattern: ON_ID }) } : {}),
        // (with on: its own flag's name; a torch lit by a flag)
        ...("own" in x ? ("on" in x ? { own: text(x.own as Json, here.field("own"), { pattern: ON_ID }) } : here.field("own").fail("is the own flag of a placement with on: it goes with on")) : {}),
        ...("lit" in x ? { lit: text(x.lit as Json, here.field("lit"), { pattern: FLAG_ID }) } : {}),
        ...("shot" in x ? { shot: text(x.shot as Json, here.field("shot"), { pattern: FLAG_ID }) } : {}),
        ...("heave" in x ? { heave: text(x.heave as Json, here.field("heave"), { pattern: GAME_NAME }) } : {}),
        ...("rail" in x ? { rail: railOf(x.rail as Json, here.field("rail")) } : {}),
        // (an eye switch's flag, set when a shot hits it; `by` the shot it takes)
        ...("eye" in x ? { eye: eyeOf(x as { readonly [key: string]: Json }, here) } : "by" in x ? here.field("by").fail("is the shot an eye switch takes: it goes with eye") : {}),
        ...("lens" in x ? lensOf(actor, here.field("lens")) : {}),
      });
    } else if ("pickup" in x) {
      // (the item lies as it is turned in the scene, upright)
      const yaw = n.facing;
      out.actors.push({
        actor: "",
        pickup: text(x.pickup as Json, here.field("pickup"), { pattern: ID }),
        position: v3(n.position),
        ...(Math.abs(yaw) > 1e-4 ? { rotate: v3([0, yaw, 0]) } : {}),
      });
    } else if ("shelf" in x) {
      // (the keeper or the goods stand as turned in the scene, upright: the keeper faces Link's side of the counter)
      const yaw = n.facing;
      index.set(n.name, out.actors.length);
      out.actors.push({
        actor: "",
        shelf: text(x.shelf as Json, here.field("shelf"), { pattern: /^[a-z][a-z0-9]*(-[a-z0-9]+)*(\/\d{1,2})?$/ }),
        position: v3(n.position),
        ...(Math.abs(yaw) > 1e-4 ? { rotate: v3([0, yaw, 0]) } : {}),
      });
    } else if ("exit" in x) {
      const to = text(x.exit as Json, here.field("exit"), { pattern: /^[a-z][a-z0-9]*(-[a-z0-9]+)*:[A-Za-z][A-Za-z0-9_]*$/ });
      const [map, start] = to.split(":");
      out.exits.push({ ...boxOf(n), to: map, start, ...("open" in x ? { open: text(x.open as Json, here.field("open"), { pattern: FLAG_ID }) } : {}) });
    } else if ("join" in x) {
      out.joins.push({ ...boxOf(n), to: text(x.join as Json, here.field("join"), { pattern: ID }) });
    } else if ("group" in x) {
      const refs = x.refs;
      if (refs === null || typeof refs !== "object" || Array.isArray(refs) || !Object.keys(refs).length) here.field("refs").fail("wants the actors (and groups) it runs over: { id: object name }");
      grouping.push({ name: n.name, logic: text(x.group as Json, here.field("group"), { pattern: LOGIC }), refs: refs as { readonly [id: string]: Json }, at: here });
    } else if ("wall" in x && roomOfNode(x, here)) {
      // (its presets with it: a room's lava is lava)
      inRoom.push({ room: roomOfNode(x, here)!, box: solidBox(n, x, here), at: here });
    } else if ("wall" in x) {
      if ("presence" in x) out.pieces.push({ name: n.name, presence: presenceOf(x.presence as Json, here.field("presence")), drawn: false, box: boxOf(n) });
      else out.solids.push(solidBox(n, x, here));
    } else if ("water" in x) {
      // (a water there by a flag: its look could be (the game's planes by their Presence), not the water Link swims in,
      // which Longshot writes into the map's collision once: game/mods/campaign-maps/docs/map.md, Not yet)
      if ("level" in x) here.field("level").fail("is not yet: a water's level by a flag needs Longshot (content.map's waters by a flag); place the game's water planes with presence for its look (game/mods/campaign-maps/docs/map.md, Not yet)");
      const plane = "plane" in x ? text(x.plane as Json, here.field("plane"), { pattern: GAME_NAME }) : undefined;
      out.waters.push(plane ? { ...boxOf(n), plane } : boxOf(n));
    } else if ("turf" in x) {
      const kind = text(x.turf as Json, here.field("turf"));
      if (!(TURF_KINDS as readonly string[]).includes(kind)) here.field("turf").fail(`wants one of ${TURF_KINDS.join(", ")} (the game's turf kinds Hyrule Field has)`);
      out.turfs.push({ ...boxOf(n), kind: kind as TurfKind });
    } else if (n.bounds && "presence" in x) {
      out.pieces.push({ name: n.name, presence: presenceOf(x.presence as Json, here.field("presence")), drawn: true, box: x.solid !== 0 ? boxOf(n) : null });
    } else if (n.bounds && roomOfNode(x, here)) {
      // (drawn from its room's file, not the look)
      if (x.solid !== 0) inRoom.push({ room: roomOfNode(x, here)!, box: solidBox(n, x), at: here });
    } else if (n.bounds) {
      out.looks.push(n.name);
      if (x.solid !== 0) out.solids.push(solidBox(n, x));
    }
  }
  for (const r of inRoom) {
    const room = out.rooms.find((o) => o.name === r.room);
    if (!room) return r.at.field("room").fail(`names no room of the scene (a collection with the custom property room = "${r.room}")`);
    // (a fixed room's walls are the map's; a moving one's follow it)
    if (room.moves) (room.boxes as Box[]).push(r.box);
    else out.solids.push(r.box);
  }
  const roomNames = new Set<string>();
  for (const r of out.rooms) {
    if (roomNames.has(r.name)) at.field(`Room${r.name}`).fail("is a second room of that name");
    roomNames.add(r.name);
  }
  if (!out.starts.length) at.fail("has no arrival point (an empty with the custom property start)");
  for (const l of linking) {
    const links = l.names.map((v, k): Link => {
      // (a name, a Reference; or [name, type])
      const [name, type] = Array.isArray(v) ? v : [v, undefined];
      const to = index.get(text(name as Json, l.at.field(String(k))));
      if (to === undefined || to === l.from) return l.at.field(String(k)).fail("names no other actor of the scene (an empty with the custom property actor)");
      return { to, ...(type === undefined ? {} : { type: text(type as Json, l.at.field(String(k)), { pattern: GAME_NAME }) }) };
    });
    (out.actors[l.from] as { links?: readonly Link[] }).links = links;
  }
  for (const f of falling) {
    const from = index.get(text(f.hangs, f.at));
    if (from === undefined || from === f.actor) f.at.fail("names no other actor of the scene (an empty with the custom property actor): the mark it hangs at");
    (out.actors[f.actor] as { falls?: Falls }).falls = { flag: f.flag, from, landed: f.landed };
  }
  // (each group after the one holding it: the held are written in their holder only)
  const groupNames = new Set(grouping.map((g) => g.name));
  const holder = new Map<string, string>();
  for (const g of grouping) {
    for (const [id, v] of Object.entries(g.refs)) {
      const name = Array.isArray(v) ? v[0] : v;
      if (typeof name === "string" && groupNames.has(name)) {
        if (name === g.name || holder.has(name)) g.at.field("refs").field(id).fail(`holds ${name}, which is ${name === g.name ? "itself" : `${holder.get(name)}'s already`}`);
        holder.set(name, g.name);
      }
    }
  }
  const depth = (name: string, seen = 0): number => {
    const h = holder.get(name);
    if (seen > grouping.length) throw new Error(`${file}: the groups hold each other in a ring`);
    return h === undefined ? 0 : 1 + depth(h, seen + 1);
  };
  const ordered = [...grouping].sort((a, b) => depth(a.name) - depth(b.name));
  const groupIndex = new Map(ordered.map((g, k) => [g.name, k] as const));
  for (const g of ordered) {
    const refs = Object.entries(g.refs).map(([id, v]): GroupRef => {
      const here = g.at.field("refs").field(id);
      if (!REF_ID.test(id)) here.fail("is not a name a logic module knows (letters, digits and _)");
      const [name, path] = Array.isArray(v) ? v : [v, undefined];
      const object = text(name as Json, here, { pattern: /^.{1,63}$/ });
      const where = path === undefined ? {} : { path: text(path as Json, here.index(1), { pattern: REF_PATH }) };
      const held = groupIndex.get(object);
      if (held !== undefined) return { id, group: held, ...where };
      const to = index.get(object);
      if (to === undefined) here.fail("names no actor or group of the scene (an empty with the custom property actor or group)");
      return { id, to, ...where };
    });
    out.groups.push({ logic: g.logic, refs });
  }
  const walks: WalkPath[] = [];
  for (const [name, ps] of walking) {
    ps.sort((a, b) => a.k - b.k);
    ps.forEach((p, k) => {
      if (p.k !== k) p.here.field("walk").fail(`leaves a gap in ${name}: its points are numbered 0, 1, 2... (${k} is missing)`);
    });
    const closed = ps.some((p) => p.closed);
    if (ps.length < (closed ? 3 : 2)) ps[0].here.field("walk").fail(`${name} has ${ps.length} point${ps.length > 1 ? "s" : ""}: a path has 2 or more (3 to go round)`);
    walks.push({ name, points: ps.map((p) => p.at), closed });
  }
  return walks.length ? { ...out, walks } : out;
}

/** A box as one of the map's solids (Longshot's content.map writes them as the map's collision): at its centre,
 *  lifted, its size, its turn about the up axis. The game's placed walls and floors hold nothing in a map of a mod's
 *  own (the game bakes their collision into its maps' own files). */
export function solidOf(b: Box): { position: Vec3; size: Vec3; turn?: number } {
  return { position: lifted(b.position), size: b.size, ...(b.turn ? { turn: b.turn } : {}) };
}
