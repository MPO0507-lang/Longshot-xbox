// The maps system's runtime: a campaign map's look (look.glb beside its map.glb: the scene's own meshes) drawn while
// Link is in it (gfx.world.model, at the map's origin lifted), and Link walking into an exit's box (or a seam to a
// joined map) taken to that map (world.travel, the game's own map change) at the arrival the exit names (a seam's: the
// target's arrival named From<this map>, else its first): its start position, facing its way; put there after if the
// game took another. Its music and ambient (map.json's, files of its folder) loop while Link is in it, faded in and
// out at each change of map, a file playing on through a joined map that has it too (longshot/audio, streamed). The
// content part made the maps; their names are the content stage's (`<word>_<GameId>`, the word this submod's id's: shared/names.ts).

import { has } from "longshot";
import audio from "longshot/audio";
import camera from "longshot/camera";
import { pad } from "longshot/input";
import files from "longshot/files";
import gfx from "longshot/gfx";
import { flags, state, update } from "longshot/game";
import * as log from "longshot/log";
import player from "longshot/player";
import world from "longshot/world";
import { holdMap, mapLoaded, mapLoading } from "longshot/game";

import type { MapHold, Model, Subscription, Voice, WorldShape } from "longshot";

import { type CampaignMap, gameId } from "../vendor/@longshot/campaign-lib@0.1.0/dist/maps/read.js";
import {
  type Box,
  LIFT,
  type Presence,
  type Start,
  type Vec3,
  pieceFile,
} from "../vendor/@longshot/campaign-lib@0.1.0/dist/maps/map.js";
import { keptOut, present } from "./pieces.ts";
import { type Rooms, startRooms } from "./rooms.ts";
import {
  memberAt,
  movedBox,
  placeOf,
  placed,
  placesOf,
  setPlaces,
  setWalkPaths,
  turnOf,
  walksOf,
} from "../vendor/@longshot/campaign-lib@0.1.0/dist/maps/places.js";
import { mapGameName } from "../vendor/@longshot/campaign-lib@0.1.0/dist/maps/names.js";
import {
  type Lamp,
  type Light,
  lampsNear,
  lightAt,
  litAt,
} from "../vendor/@longshot/campaign-lib@0.1.0/dist/maps/light.js";

import { getFlag } from "../vendor/@longshot/campaign-lib@0.1.0/dist/flags/client.js";
import { LEAF_LEAVES, leafLeaves } from "../vendor/@longshot/campaign-lib@0.1.0/dist/maps/leaf.js";
import { drawnByGame } from "../vendor/@longshot/campaign-lib@0.1.0/dist/maps/look.js";

/** A campaign map's name in the game (shared/names.ts: the maps submod's names). */
export const gameName = mapGameName;

/** Seconds Link walks on into an exit before the map changes (a doorway, a tunnel's mouth), as at the game's own doors:
 *  the stick held along his way in. */
export const WALK_IN = 0.5;

/** The stick (`x` right, `y` up, -1 to 1) that walks Link along `d` (the game's x and z) under a camera looking along
 *  `f`: the stick's up is the camera's forward, its right the camera's right. */
export function stickFor(d: { x: number; z: number }, f: { x: number; z: number }): { x: number; y: number } {
  const fn = Math.hypot(f.x, f.z) || 1;
  const dn = Math.hypot(d.x, d.z) || 1;
  const [fx, fz, dx, dz] = [f.x / fn, f.z / fn, d.x / dn, d.z / dn];
  // (the camera's right, seen from above: its forward turned a quarter turn)
  const [rx, rz] = [-fz, fx];
  return { x: dx * rx + dz * rz, y: dx * fx + dz * fz };
}

/** Whether `p` (in the game) is inside `b` (of the scene: turned about the up axis by its turn). */
export function inside(b: Box, p: { x: number; y: number; z: number }): boolean {
  const t = (-b.turn * Math.PI) / 180;
  const dx = p.x - b.position[0];
  const dz = p.z - b.position[2];
  const x = Math.cos(t) * dx + Math.sin(t) * dz;
  const z = -Math.sin(t) * dx + Math.cos(t) * dz;
  return (
    Math.abs(x) <= b.size[0] / 2 &&
    Math.abs(p.y - LIFT - b.position[1]) <= b.size[1] / 2 &&
    Math.abs(z) <= b.size[2] / 2
  );
}

/** Where a way from `from` (none: the campaign's beginning) into `to` arrives: the named arrival, else the one named
 *  From<from>, else the first. */
export function arrivalIn(to: CampaignMap, from: string | null, named?: string): Start {
  const s = to.layout.starts;
  return (
    s.find((x) => x.name === named) ?? (from ? s.find((x) => x.name === `From${gameId(from)}`) : undefined) ?? s[0]
  );
}

/** Metres from the arrival within which Link stands at it, the game having taken the start the travel named. */
const ARRIVED_WITHIN = 1.5;

/** A map's look: the glb beside its scene (`data/maps/<id>/look.glb`), the meshes the game draws. */
export const lookOf = (m: CampaignMap): string => m.data.scene.replace(/[^/]*$/, "look.glb");

/** Seconds between two looks at the hour for a map's light (it changes a little each game minute). */
export const LIGHT_EVERY = 0.5;

/** How far a look is drawn from the camera (metres): a whole map is one model, its origin at the map's. */
const LOOK_DISTANCE = 2000;

/** A map's music's and ambient's volumes (0 to 1), and the seconds they take to come in and to go. */
const MUSIC_VOLUME = 0.55;
const AMBIENT_VOLUME = 0.5;
const FADE_IN = 2.0;
const FADE_OUT = 1.2;
/** Seconds a music in the map's music's place (a minigame's round) takes to come in: at once, as the game's own
 *  minigames cut to theirs as the clock starts. */
const CUT_IN = 0.25;

/** Seconds a way out waits after an arrival, so Link arriving on one is not sent back at once. */
const SETTLE = 1.5;

/** Seconds of play after a map loaded before Link is put at the arrival: the game's own arrival (its fade in, at the
 *  doorway it chose) is over by then. */
const PLACE_AFTER = 0.5;

/** The maps' runtime started: `goTo` takes Link to a map's arrival: true once that map loaded (he is put at the
 *  arrival), false when the game did not take it or loaded another map in its place (`world.travel`'s `done` is only
 *  that the game was asked: a sequence of the game's own, as a new game's opening, can load its map over it). */
/** The maps started: `goTo` takes Link to a map's arrival (true once he is there); `here` is the campaign map he is in
 *  (its id), if one. */
export type Maps = {
  goTo(map: string, arrival?: string, from?: string): Promise<boolean>;
  here(): string | undefined;
  /** Link put at `at` (the map's own coordinates, as its layout gives them) in map `map`, taken there first if he is
   *  elsewhere: the debug page's Go to an object. True once he is put there. */
  visit(map: string, at: Vec3): Promise<boolean>;
  /** The maps' rooms (rooms.ts): asked from code, listed for the debug page; null with no map. */
  rooms: Rooms | null;
  /** A music in the place of the map's music (a file of the data folder, as a map's `music` is: a minigame's round),
   *  wherever Link is, the map's ambient going on under it; null brings the map's music back. False when the file is not
   *  there (nothing changed). */
  music(file: string | null): boolean;
};

/** `travel`: the game's (world.travel); a test's stand-in in its place. */
export function startMaps(
  maps: readonly CampaignMap[],
  first?: string,
  travel: typeof world.travel = world.travel,
): Maps {
  if (!maps.length)
    return {
      goTo: () => Promise.resolve(false),
      here: () => undefined,
      visit: () => Promise.resolve(false),
      rooms: null,
      music: () => false,
    };
  setPlaces(placesOf(maps, first));
  setWalkPaths(walksOf(maps));
  const rooms = startRooms(maps);
  // (a game map: its campaign maps, one, or a group of joined ones side by side)
  const byName = new Map<string, CampaignMap[]>();
  for (const m of maps) {
    const n = gameName(m.data.id);
    (byName.get(n) ?? byName.set(n, []).get(n)!).push(m);
  }
  let group: CampaignMap[] | undefined;
  let here: CampaignMap | undefined;
  let settle = SETTLE;
  /** Link walking on into an exit: the stick held, the map changed once it is over. */
  let walking: { left: number; go: () => void; hold: Subscription } | null = null;
  let going: { to: CampaignMap; start: Start; arrived(ok: boolean): void; at?: Vec3 } | null = null;
  // (Link put at the arrival once the map is in play: the game's own arrival places him at its doorway after mapLoaded;
  // `at`, a place the debug page asked for, in its stead)
  let place: { id: string; start: Start; after: number; at?: Vec3; put?: (ok: boolean) => void } | null = null;
  // (the look drawn: one model a map, read once, drawn while Link is in that map)
  const models = new Map<string, Promise<Model | null>>();
  // (the looks the game draws as its own models, as the content stage made them: read for every map now, once)
  const byGame = new Map<string, boolean>(maps.map((m) => [m.data.id, drawnByGame(m)] as const));
  const gameDraws = (m: CampaignMap) => byGame.get(m.data.id) === true;
  let shown: WorldShape[] = [];
  let showing = 0;
  // (the group's pieces drawn, each file once a map: shown while its flag says so, pieces.ts)
  let pieces: { shape: WorldShape; presence: Presence; visible: boolean }[] = [];
  const flag = (name: string) => getFlag(name);
  let keptBy: string | null = null;
  const load = (file: string) => {
    if (!models.has(file)) {
      models.set(
        file,
        gfx.model(file).catch((err: unknown) => (log.warn(`maps: ${file}: ${String(err)}`), null)),
      );
    }
    return models.get(file)!;
  };
  // (every map's look and pieces read once at the start, one after another (Longshot reads 4 at most at once): a map
  // loaded later finds its models read, and its look is drawn from the load's last frame, never popping in after)
  void (async () => {
    for (const m of maps) {
      const want = [
        lookOf(m),
        ...new Set(m.layout.pieces.filter((p) => p.drawn).map((p) => pieceFile(m.data.scene, p.presence))),
      ];
      for (const f of want) if (files.exists(f)) await load(f);
    }
  })();
  // (every look of the game map's campaign maps, each at its place: the mine seen from Emberfall)
  const show = (ms: readonly CampaignMap[] | undefined): Promise<void> => {
    const drawn: Promise<void>[] = [];
    for (const s of shown) s.release();
    shown = [];
    for (const p of pieces) p.shape.release();
    pieces = [];
    const ticket = ++showing;
    for (const m of ms ?? []) {
      const [x, y, z] = placed(m.data.id, [0, 0, 0]);
      const file = lookOf(m);
      if (files.exists(file) && !gameDraws(m)) {
        drawn.push(
          load(file).then((model) => {
            if (!model || ticket !== showing) return;
            // (a look that cannot be drawn (a LimitError, a build without world models) is said; the others are drawn
            // and the loading screen let go all the same)
            try {
              shown.push(gfx.world.model(model, { x, y, z }, { maxDistance: LOOK_DISTANCE, yaw: turnOf(m.data.id) }));
            } catch (e: unknown) {
              log.warn(`maps: ${m.data.id}: its look not drawn: ${String(e)}`);
            }
          }),
        );
      }
      // (its pieces: a file a presence, at the same place as its look)
      const keys = new Map<string, Presence>();
      for (const p of m.layout.pieces) if (p.drawn) keys.set(pieceFile(m.data.scene, p.presence), p.presence);
      for (const [pf, presence] of keys) {
        if (!files.exists(pf)) {
          log.warn(
            `maps: ${m.data.id}: no ${pf} for its pieces by ${presence.not ? "!" : ""}${presence.flag} (export the map again)`,
          );
          continue;
        }
        drawn.push(
          load(pf).then((model) => {
            if (!model || ticket !== showing) return;
            try {
              const shape = gfx.world.model(model, { x, y, z }, { maxDistance: LOOK_DISTANCE, yaw: turnOf(m.data.id) });
              const visible = present(presence, flag);
              shape.setVisible(visible);
              pieces.push({ shape, presence, visible });
            } catch (e: unknown) {
              log.warn(
                `maps: ${m.data.id}: its pieces by ${presence.not ? "!" : ""}${presence.flag} not drawn: ${String(e)}`,
              );
            }
          }),
        );
      }
    }
    return Promise.all(drawn).then(() => undefined);
  };
  // (the loading screen kept up until the map's look and pieces are drawn: taken as a load begins, let go once the
  // loaded map's are, so nothing of the map pops in after the screen; the game lets it go after 10 s at most)
  let held: MapHold | null = null;
  const hold = () => {
    try {
      return holdMap();
    } catch (e: unknown) {
      log.warn(`maps: the loading screen not held: ${String(e)}`);
      return null;
    }
  };
  mapLoading.on(() => {
    held?.release();
    held = hold();
  });
  // (each piece shown or hidden as its flag changes; a solid one there keeps Link out of it)
  update.on(() => {
    for (const p of pieces) {
      const v = present(p.presence, flag);
      if (v !== p.visible) {
        p.visible = v;
        p.shape.setVisible(v);
      }
    }
    if (!group || going || place) return;
    const at = player.state()?.position;
    if (!at) return;
    for (const m of group) {
      for (const p of m.layout.pieces) {
        if (!p.box || !present(p.presence, flag)) continue;
        const out = keptOut(movedBox(m.data.id, p.box), at);
        if (out) {
          const ok = player.setPosition(out);
          // (said once a time he walks into it)
          if (keptBy !== p.name)
            log.info(
              `maps: Link kept out of ${p.name} in ${m.data.id} (there by ${p.presence.not ? "!" : ""}${p.presence.flag})${ok ? "" : ": not taken"}`,
            );
          keptBy = p.name;
          return;
        }
      }
    }
    keptBy = null;
  });
  // (the music and ambient: each file loaded once, streamed; a voice a file playing, fading to its volume)
  const sounds = new Map<string, ReturnType<typeof audio.load>>();
  // (`from`: the level a fade out started at, its rate from that level, constant: recomputed from the level each frame,
  // the fade was exponential, 5 to 6 s, and the old track played over the next map's or a round's music)
  let voices: {
    file: string;
    voice: Voice;
    at: number;
    to: number;
    age: number;
    fadeIn: number;
    from: number | null;
  }[] = [];
  // (a music in the map's music's place: a minigame's round; null for the map's own)
  let inPlace: string | null = null;
  const hear = (m: CampaignMap | undefined) => {
    const want: (readonly [string, number])[] = [];
    for (const [file, volume] of [
      [inPlace ?? m?.data.music, MUSIC_VOLUME],
      [m?.data.ambient, AMBIENT_VOLUME],
    ] as const) {
      if (file && files.exists(file)) want.push([file, volume]);
    }
    for (const v of voices) v.to = want.find(([f]) => f === v.file)?.[1] ?? 0;
    for (const [file, volume] of want) {
      if (voices.some((v) => v.file === file)) continue;
      try {
        if (!sounds.has(file)) sounds.set(file, audio.load(file, { stream: true }));
        const fadeIn = file === inPlace ? CUT_IN : FADE_IN;
        voices.push({
          file,
          voice: audio.play(sounds.get(file)!, { loop: true, volume: 0 }),
          at: 0,
          to: volume,
          age: 0,
          fadeIn,
          from: null,
        });
        log.info(
          `maps: ${m?.data.id ?? "no campaign map"}: ${file} plays${file === inPlace ? " (in the map's music's place)" : ""}`,
        );
      } catch (err) {
        log.warn(`maps: ${file}: ${String(err)}`);
      }
    }
  };
  update.on((e) => {
    if (!voices.length) return;
    voices = voices.filter((v) => {
      if (v.to < v.at) v.from ??= v.at;
      else v.from = null;
      const rate = v.to > v.at ? v.to / v.fadeIn : Math.max(v.from ?? v.at, 0.01) / FADE_OUT;
      v.at = v.to > v.at ? Math.min(v.to, v.at + rate * e.dt) : Math.max(v.to, v.at - rate * e.dt);
      if (v.to === 0 && v.at <= 0) {
        v.voice.stop();
        return false;
      }
      v.voice.setVolume(v.at);
      // (a stream is loading at first; still silent after a while, the log says so once)
      if (v.age < 3 && (v.age += e.dt) >= 3 && !v.voice.playing()) log.warn(`maps: ${v.file}: not playing`);
      return true;
    });
  });
  // (the campaign's meshes lit by the light of the map Link is in, else of the group's first that has one, at the hour;
  // looked at twice a second, set only when it changed; none outside the campaign's maps: Longshot's default)
  // (the light of the map Link is in, else of the group's first that has one: its map.json `light`, else its Blender
  // scene's Sun; and the lamps of the group's maps, lit by their flags, the nearest to Link)
  let lit: string | null = null;
  let lampsLit: string | null = null;
  let lightWait = 0;
  const canLight = has("gfx.world.setLight");
  const canLamps = has("gfx.world.setLamps");
  const keysOf = (m: CampaignMap | undefined) => m?.data.light ?? (m?.layout.sun?.length ? m.layout.sun : undefined);
  const lampOn = (l: Lamp) => (!l.presence || present(l.presence, flag)) && litAt(l, state().timeOfDay ?? 12);
  update.on((e) => {
    if (!canLight || (lightWait -= e.dt) > 0) return;
    lightWait = LIGHT_EVERY;
    const keys = keysOf(here) ?? keysOf(group?.find((m) => keysOf(m)));
    const light: Light | null = keys ? lightAt(keys, state().timeOfDay ?? 12) : null;
    const now = JSON.stringify(light);
    if (now !== lit) {
      lit = now;
      try {
        gfx.world.setLight(light);
      } catch (err) {
        log.warn(`maps: the light of ${here?.data.id ?? "no map"}: ${String(err)}`);
      }
    }
    if (!canLamps) return;
    const all = (group ?? []).flatMap((m) =>
      (m.layout.lamps ?? []).map((lamp) => ({ lamp, at: placed(m.data.id, lamp.position) })),
    );
    const p = player.state()?.position ?? null;
    const lamps = lampsNear(all, p, lampOn);
    // (moved only when the set lit changes: their places are fixed, so the same set is the same list)
    const nowLamps = JSON.stringify(lamps);
    if (nowLamps === lampsLit) return;
    lampsLit = nowLamps;
    try {
      gfx.world.setLamps(lamps.length ? lamps : null);
    } catch (err) {
      log.warn(`maps: the lamps of ${here?.data.id ?? "no map"}: ${String(err)}`);
    }
  });
  // (the grotto's way out ending at the shaft's top in this map (leaf.ts): what the game's flag should be, written yet)
  let leaf = { want: 0, done: true };
  // (only a campaign with such a grotto has the flag: the content stage declares it then, declareLeafOut)
  const leafy = maps.some(leafLeaves);
  // (a way the game refused while an event played: taken again each frame until the event is over; its asker's answer
  // is the retry's, settled false when a load or another way takes its place)
  let again: { run: () => void; settle: (ok: boolean) => void } | null = null;
  const dropAgain = () => {
    again?.settle(false);
    again = null;
  };
  // (which of the group's maps Link is in, by where he stands: its music, its exits)
  const enter = (m: CampaignMap | undefined) => {
    if (m === here) return;
    here = m;
    hear(here);
  };
  mapLoaded.on((e) => {
    group = byName.get(e.map);
    dropAgain();
    // (a grotto whose leaf rises into an exit: the game's way out ends at the shaft's top, the exit's load follows;
    // anywhere else the game's own (leaf.ts). The game's flag alone, never the playthrough's: set once in play after
    // each load, the game taking no write before)
    leaf = { want: group?.some(leafLeaves) ? 1 : 0, done: !leafy };
    const h = held ?? (group ? hold() : null);
    held = null;
    const t = Date.now();
    // (let go whatever the drawing did: a hold kept is 10 s of black at each load)
    void show(group)
      .catch((err: unknown) => log.warn(`maps: ${e.map}: its looks not drawn: ${String(err)}`))
      .finally(() => {
        if (h && group)
          log.info(`maps: ${e.map}: look and pieces drawn ${Date.now() - t} ms after the load: its screen let go`);
        h?.release();
      });
    rooms.setGroup(group);
    const was = going;
    // (the map arrived in; else the group's first, the one it is laid out from: Link's place corrects it next frame)
    const first = group ? placeOf(group[0].data.id).members[0] : undefined;
    enter(was && group?.includes(was.to) ? was.to : group?.find((m) => m.data.id === first));
    settle = SETTLE;
    going = null;
    if (!was) return;
    if (group?.includes(was.to)) {
      place = { id: was.to.data.id, start: was.start, after: PLACE_AFTER, at: was.at };
    } else {
      log.warn(`maps: ${was.to.data.id}: the game loaded ${e.map} in its place`);
    }
    was.arrived(here === was.to);
  });
  const goTo = async (id: string, arrival?: string, from?: string, at?: Vec3, retrying = false): Promise<boolean> => {
    const to = maps.find((m) => m.data.id === id);
    if (!to) {
      log.warn(`maps: no map ${id}`);
      return false;
    }
    let arrived: (ok: boolean) => void = () => {};
    const there = new Promise<boolean>((done) => (arrived = done));
    const mine = { to, start: arrivalIn(to, from ?? null, arrival), arrived, at };
    going = mine;
    // (the game's own arrival at the start named: Link there, facing its way, with the player's camera)
    let r: { done: boolean; why?: string | null };
    try {
      r = await travel(gameName(id), { start: mine.start.name });
    } catch (e) {
      // (a map the game does not list as a destination: its content not made, a failed load)
      r = { done: false, why: String(e) };
    }
    if (r.done) return there;
    const waits = /event is playing/.test(r.why ?? "");
    if (!waits) log.warn(`maps: ${from ?? "the beginning"} -> ${id}: not taken (${r.why ?? "?"})`);
    else if (!retrying) log.info(`maps: ${from ?? "the beginning"} -> ${id}: taken once the event playing ends`);
    if (going === mine) going = null;
    // (an event still playing (a grotto's way out ended black up its shaft): asked again every frame until it ends, so
    // the travel's own fade out follows the event's end at once and the shaft is not seen in between. The answer waits
    // for the retry's: false now, then a travel after it, was a caller's "not taken" with Link taken all the same)
    if (waits) {
      dropAgain();
      return new Promise<boolean>((done) => {
        again = { run: () => void goTo(id, arrival, from, at, true).then(done), settle: done };
      });
    }
    settle = SETTLE;
    return false;
  };
  update.on((e) => {
    if (!leaf.done) {
      const g = state();
      if (g.mode === "play" && !g.loading) {
        try {
          if (flags.get(`:${LEAF_LEAVES}`) !== leaf.want) flags.set(`:${LEAF_LEAVES}`, leaf.want);
          leaf.done = flags.get(`:${LEAF_LEAVES}`) === leaf.want;
        } catch (err) {
          log.warn(`maps: ${LEAF_LEAVES} not set: ${String(err)}`);
          leaf.done = true;
        }
      }
    }
    if (place) {
      const g = state();
      if (g.mode !== "play" || g.loading) return;
      place.after -= e.dt;
      if (place.after > 0) return;
      // (arrived at the start named, as the travel asked: left as he is; elsewhere (a game that took its own arrival),
      // put at it)
      const p = placed(place.id, place.at ?? place.start.position);
      const at = player.state()?.position;
      if (
        place.at ||
        !at ||
        Math.hypot(at.x - p[0], at.z - p[2]) > ARRIVED_WITHIN ||
        Math.abs(at.y - p[1]) > ARRIVED_WITHIN
      ) {
        const ok = player.setPosition({ x: p[0], y: p[1], z: p[2] });
        place.put?.(ok);
      } else place.put?.(true);
      place = null;
      return;
    }
    if (walking) {
      walking.left -= e.dt;
      if (walking.left > 0) return;
      const w = walking;
      walking = null;
      w.hold.off();
      w.go();
      return;
    }
    if (!group || going) return;
    if (again) {
      const a = again;
      again = null;
      return a.run();
    }
    const p = player.state()?.position;
    if (!p) return;
    if (group.length > 1) {
      const id = memberAt(group, p);
      if (id && id !== here?.data.id) enter(group.find((m) => m.data.id === id));
    }
    if (!here) return;
    settle -= e.dt;
    if (settle > 0) return;
    const from = here.data.id;
    // (an exit's box at its map's place; a seam only to a map of another game map: within one, it is walked over)
    const at = (b: Box) => inside(movedBox(from, b), p);
    const way =
      here.layout.exits.find((x) => at(x) && (!x.open || getFlag(`:${x.open}`) !== 0)) ??
      here.layout.joins.find((x) => at(x) && placeOf(x.to).game !== placeOf(from).game);
    if (!way) return;
    const target = "start" in way ? (way as { start: string }).start : undefined;
    // (a seam is walked over; an exit is walked into: Link goes on along his way in a moment, then the map changes)
    if (!("start" in way)) return void goTo(way.to, target, from);
    const c = movedBox(from, way).position;
    const d = { x: c[0] - p.x, z: c[2] - p.z };
    walking = {
      left: WALK_IN,
      go: () => void goTo(way.to, target, from),
      hold: pad.intercept((draft) => {
        const cam = camera.state();
        if (!cam) return;
        const s = stickFor(d, { x: cam.target.x - cam.position.x, z: cam.target.z - cam.position.z });
        draft.left.x = s.x;
        draft.left.y = s.y;
      }),
    };
  });
  // (a map of the campaign's already loaded when the maps started (their read takes a few frames, and a new game's
  // map can load in them): its look and its sound, as if it had just loaded)
  const now = state().map;
  if (now && byName.has(now)) {
    group = byName.get(now);
    void show(group).catch((err: unknown) => log.warn(`maps: ${now}: its looks not drawn: ${String(err)}`));
    // (its rooms and its grotto's leaf too, as its load would have set them)
    rooms.setGroup(group);
    leaf = { want: group?.some(leafLeaves) ? 1 : 0, done: !leafy };
    enter(group?.find((m) => m.data.id === placeOf(group![0].data.id).members[0]));
  }
  const visit = async (id: string, at: Vec3): Promise<boolean> => {
    // (in that map's group already: put there at once, as an arrival is, at the next frame in play)
    if (group?.some((m) => m.data.id === id) && !going) {
      return new Promise<boolean>(
        (put) => (place = { id, start: { name: "", position: at, turn: 0 }, after: 0, at, put }),
      );
    }
    if (!(await goTo(id, undefined, undefined, at))) return false;
    // (the map loaded: Link is put at `at` once it is in play)
    return new Promise<boolean>((put) => {
      if (place && place.id === id) place.put = put;
      else put(false);
    });
  };
  const music = (file: string | null): boolean => {
    if (file !== null && !files.exists(file)) {
      log.warn(`maps: ${file}: no such file, the map's music goes on`);
      return false;
    }
    if (file === inPlace) return true;
    inPlace = file;
    log.info(file ? `maps: ${file} in the map's music's place` : "maps: the map's music back");
    hear(here);
    return true;
  };
  return { goTo, here: () => (group ? here?.data.id : undefined), visit, rooms, music };
}
