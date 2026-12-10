// (shared code of the scenes submod, system/campaign-scenes: the campaign's content module checks the scenes
// with it, docs/modding/mods-together.md#shared-source)
// The scene structure, "flame.scene/1" (game/mods/campaign-scenes/docs/scene.md): a short cutscene in one of the campaign's maps, played
// once when a flag of the campaign's rises there: the camera taken from the game shot by shot (an eye, a point it looks
// at, cut or glided to), an NPC of the map playing one of its animation states in a shot (and going somewhere over it),
// Link held still meanwhile.
// Bolder getting up once the boulder pinning him is blown apart.

import files from "../data/files.ts";

import { At, ID, type Json, type Versions, assetFiles, dataDir, list, number, object, optional, path, readFile, text, parsed } from "../data/read.ts";
import { MODS } from "../data/mods.ts";
import { wants } from "../data/siblings.ts";
import { campaignMap } from "../maps/names.ts";

export type Point = readonly [number, number, number];

/** One shot: held `for` seconds. */
export type Shot = {
  readonly for: number;
  /** Where the eye is (the map's own metres, as an NPC's `go`): left out, the shot before's. */
  readonly eye?: Point;
  /** The point it looks at: left out, the shot before's. */
  readonly look?: Point;
  /** Moved there over the shot from the shot before's view (the first shot: from the game's camera); else a cut. */
  readonly glide: boolean;
  /** An NPC of the map playing one of its body's animation states (a graph state: `Ball_To_Stand`) as the shot starts. */
  readonly npc?: { readonly id: string; readonly play: string };
  /** Where that NPC goes over the shot (the map's own metres, as its `go`): moved there in a straight line from where
   *  it stands as the shot starts, turned along the way (Bolder running out of his chamber, `play: "Run"`). */
  readonly to?: Point;
  /** Link in the shot: put at `at` (the map's own metres) turned to `face` (degrees about y, 0 facing +z) as it starts,
   *  his body playing `play` (one of his graph's states: `ChargeWait`, the blade raised behind him) held through the
   *  shot (the game's own plays of his body cancelled meanwhile). */
  readonly link?: { readonly play?: string; readonly at?: Point; readonly face?: number };
  /** A campaign flag set as the shot starts (a placement's `presence` there: the altar's flame lit mid-scene). */
  readonly sets?: string;
};

export type Scene = {
  readonly id: string;
  /** The map it plays in: one of the campaign's (its id), or one of the game's own (its name: positions are then the
   *  game's own). */
  readonly map: string;
  /** The campaign flag that starts it, once set while Link is in the map (or as he comes in). */
  readonly starts: string;
  /** The campaign flag set once it has played: it never plays again. */
  readonly seen: string;
  /** Seconds after the flag is seen set before it starts (the blast over), 0 to 10. */
  readonly after: number;
  /** Its shots, made here; or none, its cinematic made in Blender (`cinematic`). */
  readonly shots: readonly Shot[];
  /** A cinematic of its folder (`cinematic.json`, flame.cinematic/1: game/mods/campaign-cinematics), played around `origin` (the
   *  map's own metres, and which way its front faces: degrees about y, 0 facing +z). */
  readonly cinematic?: { readonly file: string; readonly origin: { readonly at: Point; readonly face: number } };
  /** Whether the player may skip it with the game's skip prompt (true unless the scene says `"skippable": false`):
   *  skipped, it ends as it would have (its flags, Link's place, seen). */
  readonly skippable: boolean;
};

/** A campaign flag's id, as the maps name one. */
const FLAG_ID = /^[A-Za-z][A-Za-z0-9_.-]{0,63}$/;
/** An animation state's name, as the game's graphs write one. */
const STATE = /^[A-Za-z][A-Za-z0-9_]{0,63}$/;

function readPoint(v: Json, at: At): Point {
  const [x, y, z] = list(v, at, { min: 3, max: 3 }).map((n, i) => number(n, at.index(i), { min: -10000, max: 10000 }));
  return [x, y, z];
}

function readShot(v: Json, at: At, first: boolean): Shot {
  const o = object(v, at, ["for", "eye", "look", "glide", "npc", "play", "to", "link", "sets"]);
  const eye = optional(o, "eye", at, readPoint);
  const look = optional(o, "look", at, readPoint);
  if (first && (!eye || !look)) at.fail('is the first: wants its "eye" and "look"');
  if (eye && look && Math.hypot(eye[0] - look[0], eye[1] - look[1], eye[2] - look[2]) < 0.05) at.field("look").fail("is at the eye");
  const glide = optional(o, "glide", at, (x, a) => (typeof x === "boolean" ? x : a.fail("is true or false"))) ?? false;
  if ((o.npc === undefined) !== (o.play === undefined)) at.fail('wants "npc" and "play" together');
  const npc = o.npc !== undefined
    ? { id: text(o.npc, at.field("npc"), { pattern: ID, max: 32 }), play: text(o.play, at.field("play"), { pattern: STATE }) }
    : undefined;
  const to = optional(o, "to", at, readPoint);
  if (to && !npc) at.field("to").fail('moves the shot\'s NPC: wants "npc" and "play"');
  const link = optional(o, "link", at, readLink);
  const sets = optional(o, "sets", at, (x, a) => text(x, a, { pattern: FLAG_ID }));
  return {
    for: number(o.for, at.field("for"), { min: 0.1, max: 10 }),
    ...(eye ? { eye } : {}),
    ...(look ? { look } : {}),
    glide,
    ...(npc ? { npc } : {}),
    ...(to ? { to } : {}),
    ...(link ? { link } : {}),
    ...(sets !== undefined ? { sets } : {}),
  };
}

function readLink(v: Json, at: At): NonNullable<Shot["link"]> {
  const o = object(v, at, ["play", "at", "face"]);
  const play = optional(o, "play", at, (x, a) => text(x, a, { pattern: STATE }));
  const where = optional(o, "at", at, readPoint);
  const face = optional(o, "face", at, (x, a) => number(x, a, { min: -360, max: 360 }));
  if (play === undefined && where === undefined) at.fail('wants "play", "at" or both');
  if (face !== undefined && where === undefined) at.field("face").fail('turns Link where he is put: wants "at"');
  return { ...(play !== undefined ? { play } : {}), ...(where ? { at: where } : {}), ...(face !== undefined ? { face } : {}) };
}

/** The map a scene plays in: one of the campaign's by its id (lower case: `emberfall`), or one of the game's own by
 *  its name (a capital first: `KakarikoVillage`). */
const MAP = /^([a-z][a-z0-9]*(-[a-z0-9]+)*|[A-Z][A-Za-z0-9_]*)$/;

function readSceneObject(o: { readonly [key: string]: Json }, at: At): Scene {
  object(o, at, ["format", "id", "map", "starts", "seen", "after", "shots", "cinematic", "origin", "skippable"]);
  const starts = text(o.starts, at.field("starts"), { pattern: FLAG_ID });
  const seen = text(o.seen, at.field("seen"), { pattern: FLAG_ID });
  if (seen === starts) at.field("seen").fail("is the flag that starts it: it would never start");
  if ((o.shots === undefined) === (o.cinematic === undefined)) at.fail('wants its "shots" or a "cinematic", one of them');
  if ((o.cinematic === undefined) !== (o.origin === undefined)) at.fail('wants "cinematic" and "origin" together');
  const cinematic = o.cinematic === undefined ? undefined : {
    file: path(o.cinematic, at.field("cinematic"), [".json"]),
    origin: (() => {
      const g = object(o.origin, at.field("origin"), ["at", "face"]);
      return { at: readPoint(g.at, at.field("origin").field("at")), face: optional(g, "face", at.field("origin"), (x, a) => number(x, a, { min: -360, max: 360 })) ?? 0 };
    })(),
  };
  const shots = o.shots === undefined ? [] : list(o.shots, at.field("shots"), { min: 1, max: 16 }).map((s, i) => readShot(s, at.field("shots").index(i), i === 0));
  shots.forEach((shot, i) => {
    if (shot.sets === starts || shot.sets === seen) at.field("shots").index(i).field("sets").fail("is the scene's own starts or seen flag");
  });
  const length = shots.reduce((n, s) => n + s.for, 0);
  if (length > 30) at.field("shots").fail(`last ${length.toFixed(1)} seconds: a scene is at most 30`);
  return {
    id: text(o.id, at.field("id"), { pattern: ID, max: 32 }),
    map: text(o.map, at.field("map"), { pattern: MAP, max: 32 }),
    starts,
    seen,
    after: optional(o, "after", at, (x, a) => number(x, a, { min: 0, max: 10 })) ?? 0,
    shots,
    ...(cinematic ? { cinematic } : {}),
    skippable: optional(o, "skippable", at, (x, a) => {
      if (typeof x !== "boolean") a.fail("is true or false");
      return x as boolean;
    }) ?? true,
  };
}

export const SCENE: Versions<Scene> = { structure: "scene", current: 1, migrate: {}, read: readSceneObject };

export function readSceneFile(file: string, value: Json): Scene {
  return readFile(SCENE, file, value);
}

/** The folder of the campaign's scenes, in its data folder (`dataDir(SCENES)`: `data/scenes` from the campaign's root,
 *  `scenes` from the scenes submod, anchored at the data folder). */
export const SCENES = "scenes";

/** The campaign's scenes, read and checked: ids and seen flags each once; with `npcs` (their ids) and `maps`, each
 *  NPC and map named is one of the campaign's. */
export function readScenes(read: (file: string) => string = files.textSync, known: { npcs?: readonly string[]; maps?: readonly string[] } = {}): Scene[] {
  const out: Scene[] = [];
  const ids = new Map<string, string>();
  const seen = new Map<string, string>();
  for (const file of assetFiles(files.list, dataDir(SCENES), "scene")) {
    const s = readSceneFile(file, parsed(file, read(file)));
    const at = new At(file);
    if (ids.has(s.id)) at.field("id").fail(`the id "${s.id}" is ${ids.get(s.id)}'s too`);
    if (seen.has(s.seen)) at.field("seen").fail(`the flag "${s.seen}" is ${seen.get(s.seen)}'s too`);
    // (what a scene asks of a sibling mod, refused by name when that mod is not in the game: a map of the campaign's is
    // the maps mod's to make (a scene in a map of the game's own, KakarikoVillage, needs none). A shot's NPC is found by
    // the actor some mod tells for it: the NPCs mod's, or a campaign's own (`npcsHere`); with none told, it plays none)
    if (campaignMap(s.map)) wants(at.field("map"), MODS.maps, `a scene in the campaign map "${s.map}" (one in a map of the game's own, KakarikoVillage, needs no maps mod)`);
    if (known.maps && campaignMap(s.map) && !known.maps.includes(s.map)) at.field("map").fail(`is not one of the campaign's maps (${known.maps.join(", ")})`);
    // (its cinematic is a file of its folder: one that is not there would only be missed as the scene starts, the
    //  scene never played and its seen flag never set)
    if (s.cinematic && !files.exists(s.cinematic.file)) at.field("cinematic").fail(`${s.cinematic.file} is not in the campaign`);
    s.shots.forEach((shot, i) => {
      if (shot.npc && known.npcs && !known.npcs.includes(shot.npc.id)) at.field("shots").index(i).field("npc").fail(`is not one of the campaign's NPCs`);
    });
    ids.set(s.id, file);
    seen.set(s.seen, file);
    out.push(s);
  }
  return out;
}

/** The whole length of a scene's shots, in seconds. */
export const lengthOf = (s: Scene): number => s.shots.reduce((n, x) => n + x.for, 0);
