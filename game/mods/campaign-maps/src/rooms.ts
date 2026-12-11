// The maps' rooms at runtime (game/mods/campaign-maps/docs/map.md, Rooms): each room of the game map Link is in drawn from its own
// file (room-<Name>.glb beside the scene) while he is within its `near`, its model let go when he is well past it (a
// dungeon too big to hold at once); shown or hidden, moved and turned about its pivot from code (the maps' export
// `room`: another mod's, or the debug page's), or by its animations (played, looped or scrubbed; and played by a
// campaign flag, its `when`). A room that `moves` keeps Link out of its boxes where they are now, as a piece does
// (pieces.ts); a fixed one's walls are the map's collision and stay where they were modelled.

import files from "longshot/files";
import gfx from "longshot/gfx";
import { state, update } from "longshot/game";
import * as log from "longshot/log";
import player from "longshot/player";

import type { Model, WorldShape } from "longshot";

import { keptOut } from "./pieces.ts";
import type { Room } from "../vendor/@longshot/campaign-lib@0.1.0/dist/maps/map.js";
import { roomFile } from "../vendor/@longshot/campaign-lib@0.1.0/dist/maps/map.js";
import type { CampaignMap } from "../vendor/@longshot/campaign-lib@0.1.0/dist/maps/read.js";
import {
  type Pose,
  REST,
  distanceTo,
  lookAt,
  poseOf,
  posedBoxes,
} from "../vendor/@longshot/campaign-lib@0.1.0/dist/maps/rooms.js";

import { flagsReady, getFlag } from "../vendor/@longshot/campaign-lib@0.1.0/dist/flags/client.js";

/** Metres past a room's `near` before its model is let go (so walking along its edge does not load it again and again). */
export const LET_GO = 10;
/** How far its look is drawn at most (metres: the look's own). */
const DRAW_DISTANCE = 400;

/** What another mod asks of a room (the export `room`): any of these, done in this order. */
export type RoomAsk = {
  /** Shown (true) or hidden (false): hidden, its look is not drawn and a moving room's boxes do not hold Link. */
  readonly shown?: boolean;
  /** Its pose set: the pivot's move from its rest (metres, the scene's axes) and its turn about it (degrees). Stops an
   *  animation playing. */
  readonly pose?: {
    readonly move?: readonly [number, number, number];
    readonly yaw?: number;
    readonly pitch?: number;
    readonly roll?: number;
  };
  /** An animation of its own played from its start (`at`: from there, in seconds; `rate`: its speed, below 0 back;
   *  `loop`), or stopped where it is (null). */
  readonly play?: {
    readonly anim: string;
    readonly at?: number;
    readonly rate?: number;
    readonly loop?: boolean;
  } | null;
  /** An animation's pose at a time (seconds): scrubbed, not played. */
  readonly scrub?: { readonly anim: string; readonly at: number };
};

/** A room as it is now: the debug page's and the export's answer. */
export type RoomNow = {
  readonly map: string;
  readonly room: string;
  readonly shown: boolean;
  readonly loaded: boolean;
  readonly pose: Pose;
  readonly playing: { readonly anim: string; readonly t: number; readonly rate: number; readonly loop: boolean } | null;
  readonly anims: readonly string[];
};

type Live = {
  readonly map: CampaignMap;
  readonly room: Room;
  shown: boolean;
  pose: Pose;
  playing: { anim: string; t: number; rate: number; loop: boolean } | null;
  model: Promise<Model | null> | null;
  shape: WorldShape | null;
  drawn: string;
  /** Its `when` flags as last seen (set or not). */
  seen: Map<string, boolean>;
};

const key = (map: string, room: string) => `${map}/${room}`;

/** Where a `when` flag puts its room as its map is entered: `seen` the flag as last seen there (undefined: never),
 *  `set` the flag now. "end": its animation's end, as if played before (the flag set before the first visit, or while
 *  Link was in another map); "start": its animation's start (seen set, unset now: another playthrough loaded); null: as
 *  it is. */
export function arriving(seen: boolean | undefined, set: boolean): "end" | "start" | null {
  if (set) return seen === true ? null : "end";
  return seen === true ? "start" : null;
}

/** The rooms run: each room of every map kept (its pose, shown) for the whole run, drawn while its game map is the one
 *  loaded and Link is near. */
export function startRooms(maps: readonly CampaignMap[]) {
  const live = new Map<string, Live>();
  for (const m of maps) {
    for (const room of m.layout.rooms ?? []) {
      live.set(key(m.data.id, room.name), {
        map: m,
        room,
        shown: true,
        pose: REST,
        playing: null,
        model: null,
        shape: null,
        drawn: "",
        seen: new Map(),
      });
    }
  }
  // (the maps of the game map loaded: their rooms may be drawn)
  let group: readonly CampaignMap[] = [];
  let keptBy: string | null = null;
  // (a map entered: its rooms' `when` flags looked at once the playthrough's flags are read, right after a save's load
  // they are still the playthrough before's)
  let arrived = false;

  const letGo = (r: Live) => {
    r.shape?.release();
    r.shape = null;
    r.drawn = "";
    const model = r.model;
    r.model = null;
    void model?.then((m) => m?.release());
  };

  const draw = (r: Live) => {
    const { at, yaw, pitch, roll } = lookAt(r.map.data.id, r.room, r.pose);
    const now = JSON.stringify([r.shown, at, yaw, pitch, roll]);
    if (!r.shape || now === r.drawn) return;
    r.drawn = now;
    r.shape.setVisible(r.shown);
    r.shape.moveTo({ x: at[0], y: at[1], z: at[2] });
    r.shape.setRotation({ yaw, pitch, roll });
  };

  const load = (r: Live) => {
    const file = roomFile(r.map.data.scene, r.room.name);
    if (!files.exists(file)) {
      log.warn(`maps: ${r.map.data.id}: no ${file} for its room ${r.room.name} (export the map again)`);
      r.model = Promise.resolve(null);
      return;
    }
    const asked = (r.model = gfx
      .model(file)
      .catch((err: unknown) => (log.warn(`maps: ${file}: ${String(err)}`), null)));
    void asked.then((model) => {
      // (let go meanwhile, or another load since)
      if (!model || r.model !== asked) return;
      const { at, yaw, pitch, roll } = lookAt(r.map.data.id, r.room, r.pose);
      r.shape = gfx.world.model(
        model,
        { x: at[0], y: at[1], z: at[2] },
        { maxDistance: DRAW_DISTANCE, yaw, pitch, roll },
      );
      r.drawn = "";
      draw(r);
      log.info(`maps: ${r.map.data.id}'s room ${r.room.name} drawn`);
    });
  };

  const setGroup = (ms: readonly CampaignMap[] | undefined) => {
    group = ms ?? [];
    for (const r of live.values()) if (!group.includes(r.map)) letGo(r);
    arrived = group.length > 0;
  };

  // (a `when` flag on arriving: set, its animation at its end, as if played before; unset again, back at its start)
  const arrive = () => {
    for (const r of live.values()) {
      if (!group.includes(r.map)) continue;
      for (const w of r.room.when) {
        const set = getFlag(`:${w.flag}`) !== 0;
        const to = arriving(r.seen.get(w.flag), set);
        const anim = r.room.anims[w.anim];
        if (to === "start" && r.playing?.anim === w.anim) r.playing = null;
        if (to && !r.playing) r.pose = poseOf(anim, to === "end" ? anim.length : 0);
        r.seen.set(w.flag, set);
      }
    }
  };

  update.on((e) => {
    if (!group.length) return;
    if (arrived && flagsReady()) {
      arrived = false;
      arrive();
    }
    const dt = Math.min(0.1, Math.max(0, e.dt));
    const p = player.state()?.position ?? null;
    for (const r of live.values()) {
      if (!group.includes(r.map)) continue;
      // (its `when`: a flag set now plays its animation)
      for (const w of arrived ? [] : r.room.when) {
        const set = getFlag(`:${w.flag}`) !== 0;
        if (set && r.seen.get(w.flag) === false) {
          r.playing = { anim: w.anim, t: 0, rate: 1, loop: false };
          log.info(`maps: ${r.map.data.id}'s room ${r.room.name} plays ${w.anim} (${w.flag} set)`);
        }
        r.seen.set(w.flag, set);
      }
      if (r.playing) {
        const anim = r.room.anims[r.playing.anim];
        r.playing.t += dt * r.playing.rate;
        if (r.playing.loop && anim.length > 0) r.playing.t = ((r.playing.t % anim.length) + anim.length) % anim.length;
        r.pose = poseOf(anim, r.playing.t);
        // (played through: it stays at its end, or its start played back)
        if (
          !r.playing.loop &&
          (r.playing.rate > 0 ? r.playing.t >= anim.length : r.playing.rate < 0 && r.playing.t <= 0)
        )
          r.playing = null;
      }
      // (loaded near, let go well past)
      if (p) {
        const d = distanceTo(r.map.data.id, r.room, r.pose, p);
        if (!r.model && d <= r.room.near) load(r);
        else if (r.model && d > r.room.near + LET_GO) {
          letGo(r);
          log.info(`maps: ${r.map.data.id}'s room ${r.room.name} let go`);
        }
      }
      draw(r);
    }
    // (a moving room's boxes hold Link where they are now)
    const g = state();
    if (!p || g.mode !== "play" || g.loading) return;
    for (const r of live.values()) {
      if (!r.room.moves || !r.shown || !group.includes(r.map)) continue;
      for (const b of posedBoxes(r.map.data.id, r.room, r.pose)) {
        const out = keptOut(b, p);
        if (!out) continue;
        player.setPosition(out);
        if (keptBy !== r.room.name) log.info(`maps: Link kept out of the room ${r.room.name} in ${r.map.data.id}`);
        keptBy = r.room.name;
        return;
      }
    }
    keptBy = null;
  });

  const nowOf = (r: Live): RoomNow => ({
    map: r.map.data.id,
    room: r.room.name,
    shown: r.shown,
    loaded: r.shape !== null,
    pose: r.pose,
    playing: r.playing ? { ...r.playing } : null,
    anims: Object.keys(r.room.anims),
  });

  /** A room asked (shown, posed, played, scrubbed): what it is now, or an error said in words. */
  const ask = (map: string, room: string, a: RoomAsk): RoomNow => {
    const r = live.get(key(map, room));
    if (!r) throw new Error(`maps: ${map} has no room ${room}`);
    const anim = (name: string) => {
      const x = r.room.anims[name];
      if (!x)
        throw new Error(
          `maps: the room ${room} has no animation ${name} (${Object.keys(r.room.anims).join(", ") || "none"})`,
        );
      return x;
    };
    if (a.shown !== undefined) r.shown = a.shown;
    if (a.pose) {
      const n = (v: number | undefined, d: number) => (v !== undefined && Number.isFinite(v) ? v : d);
      const m = a.pose.move ?? r.pose.move;
      r.pose = {
        move: [n(m[0], 0), n(m[1], 0), n(m[2], 0)],
        yaw: n(a.pose.yaw, r.pose.yaw),
        pitch: n(a.pose.pitch, r.pose.pitch),
        roll: n(a.pose.roll, r.pose.roll),
      };
      r.playing = null;
    }
    if (a.play === null) r.playing = null;
    else if (a.play) {
      const x = anim(a.play.anim);
      const rate = a.play.rate ?? 1;
      r.playing = { anim: a.play.anim, t: a.play.at ?? (rate < 0 ? x.length : 0), rate, loop: a.play.loop === true };
      r.pose = poseOf(x, r.playing.t);
    }
    if (a.scrub) {
      r.playing = null;
      r.pose = poseOf(anim(a.scrub.anim), a.scrub.at);
    }
    r.drawn = "";
    draw(r);
    return nowOf(r);
  };

  return {
    setGroup,
    ask,
    /** Every room of the campaign as it is now. */
    all: (): RoomNow[] => [...live.values()].map(nowOf),
  };
}

export type Rooms = ReturnType<typeof startRooms>;
