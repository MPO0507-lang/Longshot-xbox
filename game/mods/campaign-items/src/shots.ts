// The items' shots: a tier with `shot` (data/items: the Frost Slingshot's) changes what each of its shots is, as long
// as Link holds that tier. The game still shoots its own projectile (the slingshot's seed: its flight, its hit, its
// sound), and this draws the tier's mesh over it (the pellet of ice, following it: gfx's `follow`), the game's seed
// hidden. What a shot touches takes the shot's `damage` (`actors.damage`, from Link: besides the game's own hit, and
// even where the game's hit does nothing, as on a Moblin's armour) and is held still `freeze` seconds
// (`actors.freeze`) in the shot's ice: a rig of the item's (Blender clips, src/rigs/animate.ts) following the
// actor, its `form` played as it is held, `idle` while it is, `death` (the shatter) as it is let go. A shot on an
// actor held already holds it the full time again; one the shot's damage fells is left to the game (its death and its
// drops, not held back by the ice).
//
// What a shot touched (seen in runs): the game makes the seed when Link aims and keeps it in the sling (one actor,
// spawned then), and takes it away when it breaks on what it hits or on the ground; the list's place for it stays his
// hand in flight, and the game names Link as the source of its hit, not the seed (`damaged`, a Deku Baba's), and tells
// no hit at all where it does no damage. So a seed is fired when Link's `ammo` goes down while it is in the sling, and
// what it touched is, when it breaks, the nearest of the actors it can strike (`strikes`: their types' start) along
// the camera's line of sight (it flies to the sight's middle) within RAY_NEAR of the line, a body BODY_HIGH tall.

import type { Actor } from "longshot";
import { damage, freeze, list, removed, setVisible, spawned } from "longshot/actors";
import camera from "longshot/camera";
import files from "longshot/files";
import gfx from "longshot/gfx";
import { mapLoading, state as gameState, update } from "longshot/game";
import items from "longshot/items";
import * as log from "longshot/log";

import { nextFrame } from "../vendor/@longshot/campaign-lib@0.1.0/dist/data/frames.js";
import { parsed } from "../vendor/@longshot/campaign-lib@0.1.0/dist/data/read.js";
import {
  type Rigged,
  playClip,
  releaseRig,
  rigOn,
  stepRig,
} from "../vendor/@longshot/campaign-lib@0.1.0/dist/rigs/animate.js";
import { type Rig, readRigFile } from "../vendor/@longshot/campaign-lib@0.1.0/dist/rigs/rig.js";
import { own } from "../vendor/@longshot/campaign-lib@0.1.0/dist/items/catalog.js";
import type { Item, Shot, Tier } from "../vendor/@longshot/campaign-lib@0.1.0/dist/items/item.js";
import { type Model, modelOf } from "./models.ts";

type Shape = ReturnType<typeof gfx.world.model>;
type At = { readonly x: number; readonly y: number; readonly z: number };

/** How near the line of sight a body is to be touched (metres): its half width and the seed's. */
export const RAY_NEAR = 0.9;
/** How tall a body is counted from its feet, times its scale (metres): a Moblin's height. */
export const BODY_HIGH = 2.2;
/** How far a shot flies at most (metres). */
export const RAY_FAR = 40;

/** A struck actor held: its ice, the seconds left, and once let go the seconds its shatter has left. */
type Held = { actor: Actor; ice: Rigged | null; left: number; shatter: number | null };

/** The ranged tiers whose shots change, last tier first (Link holds the best one he has). */
export function rangedTiers(all: readonly Item[]): { readonly tier: Tier; readonly shot: Shot }[] {
  return all.flatMap((it) => it.tiers.flatMap((t) => (t.shot ? [{ tier: t, shot: t.shot }] : []))).reverse();
}

/** The shot of the ranged tier Link holds now, or null. */
export function shotHeld(
  ranged: readonly { tier: Tier; shot: Shot }[],
  held: (item: string) => number | null,
): Shot | null {
  return ranged.find((r) => (held(own(r.tier)) ?? 0) > 0)?.shot ?? null;
}

/** The body the line from `eye` through `look` touches first: each body a segment from its feet up BODY_HIGH times its
 *  scale, touched within RAY_NEAR, ahead of the eye and within RAY_FAR; null for none. */
export function touched<T extends { position: At | null; scale?: At | null }>(
  eye: At,
  look: At,
  bodies: readonly T[],
): T | null {
  const d = { x: look.x - eye.x, y: look.y - eye.y, z: look.z - eye.z };
  const n = Math.hypot(d.x, d.y, d.z);
  if (n < 1e-6) return null;
  const u = { x: d.x / n, y: d.y / n, z: d.z / n };
  let best: T | null = null;
  let bestT = Infinity;
  for (const b of bodies) {
    const p = b.position;
    if (!p) continue;
    const h = BODY_HIGH * (b.scale?.y ?? 1);
    // (the nearest points of the line and of the body's upright segment: closest approach of two lines, clamped)
    const w = { x: eye.x - p.x, y: eye.y - p.y, z: eye.z - p.z };
    const uy = u.y;
    const a = u.x * w.x + u.y * w.y + u.z * w.z;
    const den = 1 - uy * uy;
    let s = den > 1e-6 ? (w.y - uy * a) / den : 0; // (along the body, up from its feet)
    s = Math.max(0, Math.min(h, s));
    const t = Math.max(0, -(u.x * w.x + u.y * (w.y - s) + u.z * w.z)); // (along the line, from the eye)
    const c = { x: eye.x + u.x * t - p.x, y: eye.y + u.y * t - p.y - s, z: eye.z + u.z * t - p.z };
    if (t > RAY_FAR || Math.hypot(c.x, c.y, c.z) > RAY_NEAR || t >= bestT) continue;
    best = b;
    bestT = t;
  }
  return best;
}

/** The shots' runtime: their meshes and ice rigs read once, then each shot followed and what it touches struck. */
export async function startShots(all: readonly Item[]): Promise<void> {
  const ranged = rangedTiers(all);
  if (!ranged.length) return;
  const models = new Map<string, Model>();
  const rigs = new Map<string, Rig>();
  const load = async (file: string): Promise<void> => {
    if (models.has(file)) return;
    try {
      models.set(file, await modelOf(file));
    } catch (e) {
      log.error(`items: ${file} could not be read: ${String(e)}`);
    }
  };
  for (const { shot } of ranged) {
    if (shot.mesh) await load(shot.mesh);
    if (shot.ice && !rigs.has(shot.ice.rig)) {
      try {
        const raw = parsed(shot.ice.rig, await files.text(shot.ice.rig));
        await nextFrame();
        const rig = readRigFile(shot.ice.rig, raw);
        rigs.set(shot.ice.rig, rig);
        for (const p of rig.parts) await load(p.file);
      } catch (e) {
        log.error(`items: the ice ${shot.ice.rig} could not be read: ${String(e)}`);
      }
    }
  }
  log.info(`items: ${ranged.length} ranged tier(s) change their shots (${ranged.map((r) => r.tier.id).join(", ")})`);

  // (each seed of the shot's: its pellet, and whether it was fired; the ammo Link had last frame)
  const seeds = new Map<string, { shape: Shape | null; fired: boolean }>();
  let ammo: number | null = null;
  const held = new Map<string, Held>();
  const now = (): Shot | null => shotHeld(ranged, (i) => items.held(i));

  spawned.on((e) => {
    const shot = now();
    if (!shot || e.file !== shot.actor) return;
    const a = list({ key: e.key })[0];
    if (!a) return;
    const m = shot.mesh ? models.get(shot.mesh) : undefined;
    let shape: Shape | null = null;
    if (m) {
      shape = gfx.world.model(m, { x: 0, y: 0, z: 0 });
      shape.follow(a.actor);
      setVisible(a.actor, false);
    }
    seeds.set(e.key, { shape, fired: !shot.ammo });
  });

  const letGo = (key: string, h: Held): void => {
    if (h.ice) releaseRig(h.ice);
    held.delete(key);
  };

  /** What the shot touched: its damage dealt, and held in its ice. */
  const strike = (
    shot: Shot,
    target: { actor: Actor; key: string; type: string; life: number | null; scale: At | null },
    link: Actor,
  ): void => {
    if (shot.damage > 0) damage(target.actor, shot.damage, link);
    // (felled by the shot's damage: left to the game)
    if (shot.freeze <= 0 || (target.life !== null && target.life <= shot.damage)) return;
    const h = held.get(target.key);
    if (h && h.shatter === null) {
      h.left = shot.freeze;
      return;
    }
    if (h) letGo(target.key, h);
    if (!freeze(target.actor, true)) return;
    const rig = shot.ice && rigs.get(shot.ice.rig);
    const scale = (shot.ice?.scale ?? 1) * (target.scale?.x ?? 1);
    // (the ice is drawn round the struck actor, which stays shown inside it)
    const ice = rig ? rigOn(target.actor, rig, { scale, yaw: 0, offset: [0, 0, 0], hideBase: false }, models) : null;
    if (ice) playClip(ice, "form");
    held.set(target.key, { actor: target.actor, ice, left: shot.freeze, shatter: null });
    log.info(`items: ${target.type} struck by ${shot.actor}: ${shot.damage} damage, frozen ${shot.freeze} s`);
  };

  removed.on((e) => {
    const s = seeds.get(e.key);
    if (s) {
      s.shape?.release();
      seeds.delete(e.key);
      const shot = now();
      const cam = camera.state();
      const link = list({ type: "Player", limit: 1 })[0];
      // (loosed this frame: the ammo already down, the update not yet run)
      const n = shot?.ammo ? items.held(shot.ammo) : null;
      const fired = s.fired || (n !== null && ammo !== null && n < ammo);
      if (fired && shot && cam && link?.position) {
        const near = { position: link.position, within: RAY_FAR };
        const bodies = shot.strikes
          .flatMap((typePrefix) => list({ typePrefix, near, nearest: true, limit: 32 }))
          .filter((a) => a.key !== link.key);
        const t = touched(cam.position, cam.target, bodies);
        if (t) strike(shot, t, link.actor);
      }
    }
    const h = held.get(e.key);
    if (h) letGo(e.key, h);
  });

  mapLoading.on(() => {
    for (const s of seeds.values()) s.shape?.release();
    seeds.clear();
    ammo = null;
    for (const [k, h] of held) letGo(k, h);
  });

  update.on((f) => {
    if (gameState().mode !== "play") return;
    const dt = Math.min(0.1, Math.max(0, f.dt));
    const shot = now();
    if (shot?.ammo) {
      const n = items.held(shot.ammo);
      // (the ammo went down: the seed in the sling is loosed)
      if (n !== null && ammo !== null && n < ammo) for (const s of seeds.values()) s.fired = true;
      ammo = n;
    }
    for (const [k, h] of held) {
      if (h.shatter === null) {
        h.left -= dt;
        if (h.left <= 0) {
          freeze(h.actor, false);
          if (!h.ice?.rig.clips.death) {
            letGo(k, h);
            continue;
          }
          playClip(h.ice, "death");
          h.shatter = h.ice.rig.clips.death.length;
        }
      } else {
        h.shatter -= dt;
        if (h.shatter <= 0) {
          letGo(k, h);
          continue;
        }
      }
      if (h.ice) stepRig(h.ice, dt, { speed: 0, behaviour: null }, () => {});
    }
  });
}
