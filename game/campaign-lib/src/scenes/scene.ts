// (shared code of the scenes submod, system/campaign-scenes: the campaign's content module checks the scenes
// with it, docs/modding/mods-together.md#shared-source)
// The scene structure, "flame.scene/3" (game/mods/campaign-scenes/docs/scene.md): a short cutscene in one of the campaign's maps (or
// one of the game's), played once when a flag rises there (the campaign's own, or one of the game's story flags, only
// read): the camera taken from the game shot by shot (an eye, a point it looks
// at, cut or glided to), an NPC of the map playing one of its animation states in a shot (and going somewhere over it),
// Link held still meanwhile; or one of the game's own events played by its name (`event`). Version 3 also lets a
// scene's file change the game's own cutscenes, each only where it says so: skipped by name (`skips`, opt-in), or
// ended early at one of their events while a flag is set (`ends`).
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

/** One of the game's cutscenes ended early: its flow (`Event/EventFlow/<flow>.bfevfl`) goes no further than `before`
 *  (one of its events, or `@<entry point>`) while `while` is set (the campaign's `:id`, or one of the game's flags by
 *  its name), and is the game's own while it is clear. */
export type End = { readonly flow: string; readonly before: string; readonly while: string };

export type Scene = {
  readonly id: string;
  /** The map it plays in: one of the campaign's (its id), or one of the game's own (its name: positions are then the
   *  game's own). */
  readonly map: string;
  /** The flag that starts it, once set while Link is in the map (or as he comes in), by its full name: the campaign's
   *  own (`:BoulderBlown`) or one of the game's (`Event.Something`), only read. */
  readonly starts: string;
  /** The campaign flag set once it has played (its id, without the ":"): it never plays again. */
  readonly seen: string;
  /** Seconds after the flag is seen set before it starts (the blast over), 0 to 10. */
  readonly after: number;
  /** Its shots, made here; or none, its cinematic made in Blender (`cinematic`). */
  readonly shots: readonly Shot[];
  /** A cinematic of its folder (`cinematic.json`, flame.cinematic/1: game/mods/campaign-cinematics), played around `origin` (the
   *  map's own metres, and which way its front faces: degrees about y, 0 facing +z). */
  readonly cinematic?: { readonly file: string; readonly origin: { readonly at: Point; readonly face: number } };
  /** One of the game's own events played as the scene (Longshot's game.playEvent, by its EventSetting row's name), its
   *  starter a campaign NPC where Link is (`starter`, its id) or Link. The event is the game's from there. */
  readonly event?: { readonly name: string; readonly starter?: string };
  /** The game's own cutscenes this file skips by name (rules.skips), while the campaign is played: opt-in, a file at a
   *  time. Each takes its own branch for a skip (what the player's skip sets, where it leaves Link). */
  readonly skips: readonly string[];
  /** The game's own cutscenes this file ends early, each at one of its events while a flag is set. */
  readonly ends: readonly End[];
  /** Whether the player may skip it with the game's skip prompt (true unless the scene says `"skippable": false`):
   *  skipped, it ends as it would have (its flags, Link's place, seen). */
  readonly skippable: boolean;
};

/** A campaign flag's id, as the maps name one. */
const FLAG_ID = /^[A-Za-z][A-Za-z0-9_.-]{0,63}$/;
/** A campaign flag as version 2 writes one: its ":" and its id. */
const OWN = /^:[A-Za-z][A-Za-z0-9_.-]{0,63}$/;
/** A flag that starts a scene, version 2: the campaign's (`:id`) or one of the game's by its name. */
const STARTS = /^(:[A-Za-z][A-Za-z0-9_.-]{0,63}|[A-Za-z][A-Za-z0-9_.]{0,63})$/;
/** A campaign flag of version 2 (`:id`), kept as its id. */
const own = (v: Json | undefined, at: At): string => text(v, at, { pattern: OWN }).slice(1);
/** A game event's name: an EventSetting row's (`Dm_SY_BancChangeGo`), as game.playEvent and rules.skips take it. */
const EVENT = /^[A-Za-z0-9_]{1,79}$/;
/** A game flow's name (`Event/EventFlow/<flow>.bfevfl`), and one of its events (or `@<entry point>`). */
const FLOW = /^[A-Za-z][A-Za-z0-9_]{0,63}$/;
const FLOW_EVENT = /^@?[A-Za-z][A-Za-z0-9_]{0,63}$/;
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
  const sets = optional(o, "sets", at, own);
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
  object(o, at, ["format", "id", "map", "starts", "seen", "after", "shots", "cinematic", "origin", "event", "skips", "ends", "skippable"]);
  const starts = text(o.starts, at.field("starts"), { pattern: STARTS });
  const seen = own(o.seen, at.field("seen"));
  if (`:${seen}` === starts) at.field("seen").fail("is the flag that starts it: it would never start");
  if ([o.shots, o.cinematic, o.event].filter((x) => x !== undefined).length !== 1) at.fail('wants its "shots", a "cinematic" or a game "event", one of them');
  const event = o.event === undefined ? undefined : (() => {
    const e = typeof o.event === "string" ? { name: o.event } : object(o.event, at.field("event"), ["name", "starter"]);
    const starter = optional(e, "starter", at.field("event"), (x, a) => text(x, a, { pattern: ID, max: 32 }));
    return { name: text(e.name, at.field("event").field("name"), { pattern: EVENT }), ...(starter !== undefined ? { starter } : {}) };
  })();
  // (a game event is the game's from its start: its own skip, its own camera)
  if (event && o.skippable !== undefined) at.field("skippable").fail("is a scene of ours': a game event is skipped the game's way");
  const skips = optional(o, "skips", at, (x, a) => list(x, a, { min: 1, max: 8 }).map((n, i) => text(n, a.index(i), { pattern: EVENT }))) ?? [];
  skips.forEach((n, i) => {
    if (skips.indexOf(n) < i) at.field("skips").index(i).fail(`skips ${n} already`);
    if (event && n === event.name) at.field("skips").index(i).fail("is the event this scene plays");
  });
  const ends = optional(o, "ends", at, (x, a) => list(x, a, { min: 1, max: 4 }).map((e, i) => {
    const ea = a.index(i);
    const eo = object(e, ea, ["flow", "before", "while"]);
    return {
      flow: text(eo.flow, ea.field("flow"), { pattern: FLOW }),
      before: text(eo.before, ea.field("before"), { pattern: FLOW_EVENT }),
      while: text(eo.while ?? ea.field("while").fail('wants the flag it ends while set: the campaign\'s ":id" or one of the game\'s by its name'), ea.field("while"), { pattern: STARTS }),
    };
  })) ?? [];
  ends.forEach((e, i) => {
    if (ends.findIndex((f) => f.flow === e.flow && f.before === e.before) < i) at.field("ends").index(i).fail(`ends ${e.flow} before ${e.before} already`);
  });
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
    if (shot.sets !== undefined && (`:${shot.sets}` === starts || shot.sets === seen)) at.field("shots").index(i).field("sets").fail("is the scene's own starts or seen flag");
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
    ...(event ? { event } : {}),
    skips,
    ends,
    skippable: optional(o, "skippable", at, (x, a) => {
      if (typeof x !== "boolean") a.fail("is true or false");
      return x as boolean;
    }) ?? true,
  };
}

/** A version 1 file as version 2: its flags (`starts`, `seen`, a shot's `sets`) were ids, the campaign's alone: each
 *  named with its ":" now (what was no id stays none, for the reader to say). */
function fromV1(o: { readonly [key: string]: Json }): { readonly [key: string]: Json } {
  const mine = (v: Json | undefined): Json | undefined => (typeof v === "string" ? (FLAG_ID.test(v) ? `:${v}` : `::${v}`) : v);
  const shots = Array.isArray(o.shots)
    ? (o.shots as readonly Json[]).map((x) => (x !== null && typeof x === "object" && !Array.isArray(x) && "sets" in x ? { ...(x as { readonly [key: string]: Json }), sets: mine((x as { readonly [key: string]: Json }).sets)! } : x))
    : o.shots;
  const out: { [key: string]: Json } = { ...o };
  for (const k of ["starts", "seen"] as const) if (o[k] !== undefined) out[k] = mine(o[k])!;
  if (shots !== undefined) out.shots = shots;
  return out;
}

/** Version 2 (2026-12-10): `starts` may be one of the game's own flags; the campaign's are written with their ":".
 *  Version 3 (2026-12-10): a game `event` played as the scene, `skips` and `ends` of the game's cutscenes; a version 2
 *  file reads as it is. */
export const SCENE: Versions<Scene> = { structure: "scene", current: 3, migrate: { 1: fromV1, 2: (o) => o }, read: readSceneObject };

/** The content flag that stands for an `ends`' campaign flag (`:id`) in the game's flow (a flow reads the game's flags
 *  alone): the scenes mod's own, kept equal to the campaign's flag by its runtime. Its id: `End`, the scene's id in
 *  capitals, the end's number. */
export const endFlag = (scene: Scene, k: number): string => `End${scene.id.replace(/(^|-)([a-z0-9])/g, (_, _d, c: string) => c.toUpperCase())}${k}`;

/** What a flow patch's `branch` reads for an end: the game's flag by its name, or the scenes mod's own content flag
 *  standing for the campaign's (`:End...`). */
export const endReads = (scene: Scene, k: number): string => (scene.ends[k].while.startsWith(":") ? `:${endFlag(scene, k)}` : scene.ends[k].while);

/** The game's cutscenes ended early, as flow patches: one a flow, each end an action that ends its branch (one frame's
 *  wait, nothing after it) and a check before the event it ends at, on to that action while the flag is set. */
export function endPatches(scenes: readonly Scene[]): { target: string; description: string; flow: ({ op: "actor"; id: string; actor: string; actions: string[] } | { op: "action"; id: string; actor: string; action: string; params: { [k: string]: number | boolean } } | { op: "branch"; id: string; before: string; flag: string; then: string })[] }[] {
  const by = new Map<string, ReturnType<typeof endPatches>[number]>();
  for (const s of scenes) {
    s.ends.forEach((e, k) => {
      const target = `Event/EventFlow/${e.flow}.bfevfl.zs`;
      let p = by.get(target);
      if (!p) {
        p = { target, description: `the campaign's scenes: ${e.flow} ended early while a flag is set`, flow: [{ op: "actor", id: "SceneEndActor", actor: "EventSystemActor", actions: ["EventWait"] }] };
        by.set(target, p);
      }
      const id = endFlag(s, k);
      p.flow.push({ op: "action", id: `${id}Done`, actor: "EventSystemActor", action: "EventWait", params: { Frames: 1, IsWaitEnd: true } });
      p.flow.push({ op: "branch", id: `${id}At`, before: e.before, flag: endReads(s, k), then: `${id}Done` });
    });
  }
  return [...by.values()];
}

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
    if (s.event?.starter && known.npcs && !known.npcs.includes(s.event.starter)) at.field("event").field("starter").fail(`is not one of the campaign's NPCs`);
    ids.set(s.id, file);
    seen.set(s.seen, file);
    out.push(s);
  }
  return out;
}

/** The whole length of a scene's shots, in seconds. */
export const lengthOf = (s: Scene): number => s.shots.reduce((n, x) => n + x.for, 0);
