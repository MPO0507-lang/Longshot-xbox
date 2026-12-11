import { type Json, type Localized } from "../data/read.js";
import type { SceneNode } from "./glb.js";
import { type Lamp, type LightKey } from "./light.js";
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
export type Start = {
    readonly name: string;
    readonly position: Vec3;
    readonly turn: number;
};
/** A game actor placed: `fixed` in the map's static placements (the empty's `static = 1`: scenery, a water plane). */
/** A placement's parameter (its Dynamic's): a value, or `{ value, type }` naming its type (a float that is whole). */
export type Param = boolean | number | string | {
    readonly value: boolean | number | string;
    readonly type: string;
};
/** A link to another of the map's actors, by its index in the layout's actors, of the game's type (Reference). */
export type Link = {
    readonly to: number;
    readonly type?: string;
};
export type Placed = {
    readonly actor: string;
    readonly position: Vec3;
    readonly rotate?: Vec3;
    readonly scale?: Vec3;
    readonly fixed?: true;
    readonly params?: {
        readonly [name: string]: Param;
    };
    /** Its placement's name (a Gold Skulltula's landing anchor: AvoidTarget). */
    readonly name?: string;
    readonly links?: readonly Link[];
    /** Its placement's saved done flag (a Gold Skulltula's, a chest's): `{}`, or the game's reset type. */
    readonly flag?: {
        readonly reset?: number;
    };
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
    readonly eye?: {
        readonly flag: string;
        readonly by?: Shot;
    };
    /** Placed where it rests (the floor), held up at the mark `from` (another actor of the layout, by its index: a chest
     *  stuck to a roof in a web) until the campaign's flag `flag` is set, then it falls under gravity to its place and
     *  `landed` is set; with `landed` set it is left where it is placed (maps/gimmicks.ts). */
    readonly falls?: Falls;
};
/** A placement's fall: the flag that drops it, the layout's actor marking where it hangs until then, the flag set once down. */
export type Falls = {
    readonly flag: string;
    readonly from: number;
    readonly landed: string;
};
/** A shot an eye switch takes: a slingshot's Deku seed, an arrow (a fire arrow is one too), a fire arrow. */
export type Shot = "seed" | "arrow" | "fire";
export declare const SHOTS: readonly Shot[];
/** The game's own lens actors (its fake walls and hidden floors, `Obj_Well_GlassTruth_A_01`; its invisible
 *  characters and foes, `Npc_Invisible_*`, `Enemy_Keese_Truth`): the game shows and hides them itself. */
export declare const GAME_LENS: RegExp;
/** One of a group's refs: an actor of the layout (`to`, its index) or a group it holds (`group`, its index), by the
 *  name the game's logic module knows it by (`id`), at its path in the group. */
export type GroupRef = {
    readonly id: string;
    readonly to?: number;
    readonly group?: number;
    readonly path?: string;
};
/** One of the game's logic modules run over some of the map's actors: the game's AiGroups (a grotto's way in and out). */
export type Group = {
    readonly logic: string;
    readonly refs: readonly GroupRef[];
};
/** A box of the scene: where, its size (metres), its turn about the up axis; a solid of `navmesh: false` left out of
 *  the map's navmesh (still solid: the game's characters walk round it); `presets` the game's material presets its
 *  surface is of (a wall's `presets`: `HotStone` burns Link as the game's lava floors, `Floor_Abyss` a pit's floor he
 *  falls out at), the ground's when left out. */
export type Box = {
    readonly position: Vec3;
    readonly size: Vec3;
    readonly turn: number;
    readonly navmesh?: false;
    readonly presets?: readonly string[];
};
/** A box of water: `plane` the game's water plane drawing it (none: the framework's default, the open water's). */
export type Water = Box & {
    readonly plane?: string;
};
/** A triangle of walkable ground of the map's navmesh (a `navmesh = 1` stand-in's), the scene's points. */
export type NavTriangle = readonly [Vec3, Vec3, Vec3];
/** Triangles of navmesh areas of one map, at most (content.map's). */
export declare const NAV_TRIANGLES = 8192;
/** A loading zone: to a map's arrival; with `open`, only once that campaign flag is set (the mine's mouth, its web
 *  burnt). */
export type Exit = Box & {
    readonly to: string;
    readonly start: string;
    readonly open?: string;
};
export type Join = Box & {
    readonly to: string;
};
/** The game's field grass over a rectangle (a `turf` stand-in): its box (its top the ground it grows on), its kind. */
export type Turf = Box & {
    readonly kind: TurfKind;
};
/** The game's turf kinds a map's grass may be, Hyrule Field's (Foliage/ResTurfList/Default). */
export declare const TURF_KINDS: readonly ["Default", "Fresh", "FreshHalf"];
export type TurfKind = (typeof TURF_KINDS)[number];
/** A flag's presence: there while it is set (while it is not, with `not`). */
export type Presence = {
    readonly flag: string;
    readonly not?: true;
    readonly game?: true;
};
/** The game's flag set while Link sees through the Lens of Truth (the goggles worn and their magic lasting): found in
 *  the game, 2026-12-05 (the game's flags' changes as the lens was put on and off; its name by its MurmurHash3). */
export declare const LENS_FLAG = "PlayerStatus.IsActiveGlassTruth";
/** A presence's reserved word for the lens (`lens = "shown"` is `presence = "@Lens"`, "hidden" `"!@Lens"`: the
 *  exporter writes it so; its pieces' file piece-Lens.glb). */
export declare const LENS_WORD = "@Lens";
/** The flag a presence reads: the game's by its name (the lens), else the campaign's own (`:id`). */
export declare const presenceFlag: (p: Presence) => string;
/** A piece of the map there only while a campaign flag says so (`presence` on a mesh of its look, a wall box, or a
 *  collection holding them): drawn from its own file (`drawn`: a mesh of the look, its file's the presence's,
 *  `pieceFile`), shown and hidden as the flag changes; `box` its bounds while it is solid (null: it only draws), kept
 *  out of by Link while it is there (game/mods/campaign-maps/docs/map.md, Pieces). */
export type Piece = {
    readonly name: string;
    readonly presence: Presence;
    readonly drawn: boolean;
    readonly box: Box | null;
};
/** A piece's file beside the map's scene, by its presence: `piece-<flag>.glb`, `piece-not-<flag>.glb` (as
 *  game/mods/campaign-maps/tools/export_map.py writes them). */
export declare const pieceFile: (scene: string, p: Presence) => string;
/** A key of a room's animation: its time (seconds), its pivot's move from its rest (the scene's axes) and its turn
 *  about the pivot (yaw, pitch, roll in degrees, as an actor's). */
export type RoomKey = readonly [t: number, x: number, y: number, z: number, yaw: number, pitch: number, roll: number];
/** A room's animation: its keys, from 0 to `length`. */
export type RoomAnim = {
    readonly length: number;
    readonly keys: readonly RoomKey[];
};
/** A room of a map (a collection with the custom property room: game/mods/campaign-maps/docs/map.md, Rooms): its meshes drawn from
 *  their own file (`roomFile`) while Link is within `near` metres of its bounds, moved and turned about its pivot from
 *  code (the maps' export `room`) or by its animations; `boxes` the solids that follow it (its walls and meshes, when it
 *  `moves`: kept out of as a piece's; else they are the map's own solids, fixed); `when` an animation played as a flag
 *  is set. */
export type Room = {
    readonly name: string;
    readonly near: number;
    readonly bounds: {
        readonly min: Vec3;
        readonly max: Vec3;
    };
    readonly pivot: Vec3;
    readonly moves: boolean;
    readonly boxes: readonly Box[];
    readonly when: readonly {
        readonly flag: string;
        readonly anim: string;
    }[];
    readonly anims: {
        readonly [name: string]: RoomAnim;
    };
};
/** A room's file beside the map's scene: `room-<Name>.glb` (as game/mods/campaign-maps/tools/export_map.py writes it). */
export declare const roomFile: (scene: string, name: string) => string;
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
export type WalkPath = {
    readonly name: string;
    readonly points: readonly Vec3[];
    readonly closed: boolean;
};
/** How far up a map's scene is put in the game (metres): the base rooms' height bounds are 50 to 150 m (their own
 *  pieces sit at 100), and a scene is built around 0. */
export declare const LIFT = 100;
/** A scene's point in the game: lifted by LIFT. */
export declare const lifted: (p: Vec3) => Vec3;
export declare function readMapFile(file: string, value: Json): MapData;
export declare function layoutOf(file: string, nodes: readonly SceneNode[]): Layout;
/** A box as one of the map's solids (Longshot's content.map writes them as the map's collision): at its centre,
 *  lifted, its size, its turn about the up axis. The game's placed walls and floors hold nothing in a map of a mod's
 *  own (the game bakes their collision into its maps' own files). */
export declare function solidOf(b: Box): {
    position: Vec3;
    size: Vec3;
    turn?: number;
};
