// The blade's fire: the flames a tier's effects make of a model (the item's glb: one tongue of fire).
//
// - `idle` kind "aura": tongues of fire licking up both edges of the blade wherever it is (in Link's hand, on his back),
//   each made to follow the game's sword as the tier's mesh does (look.ts), so they stay on the blade through a swing:
//   each climbs from the guard to the tip, born small, biggest halfway, burnt out at the top, then born again, turned
//   to stand upright as fire does and flickering on its own; one burns at the tip.
// - `use` kind "trail" with a mesh (a sheet of fire the blade's length): each swing leaves a swept trail of fire, as the
//   fairy sword's is: sheets laid along the blade's path, each spanning the blade, its face across the swing, several
//   filling the arc between one frame's blade and the next, while the sword button is held and a little after (the
//   swing outlasts the press) and only while the blade moves; each fades out in 0.2 s.
//
// The game does not tell a mod that Link swings (no attack event): the trail follows the sword button, as the spin
// attack's halo does (halo.ts; REVISIT.md). The blade's place comes from the game's sword actor, read in the update:
// the trail is laid a frame behind the blade, which a trail is; the aura's upright turn uses that frame's turn too.

import actors from "longshot/actors";
import gfx from "longshot/gfx";
import { state as gameState, update } from "longshot/game";
import { pad } from "longshot/input";
import log from "longshot/log";
import player from "longshot/player";

import { SWORD } from "./halo.ts";
import type { Effect, Item, Mount } from "../vendor/@longshot/campaign-lib@0.1.0/dist/items/item.js";
import { NEAR_MOST, asTuned, isTierOf, mountShown } from "./look.ts";
import { type Model, modelOf } from "./models.ts";
import { anglesOf, matrixOf } from "./mount.ts";
import { tierOf } from "./runtime.ts";
import { staged, stageFrame } from "./stage.ts";

type Shape = ReturnType<typeof gfx.world.model>;
type Vec3 = { x: number; y: number; z: number };
type M = readonly number[];

/** Seconds a sheet of the trail burns, and how long a swing lays them after the press ends. */
export const SHEET_LIFE = 0.2;
export const SWING_AFTER = 0.3;
/** Where the trail's sheets start up the blade (metres from the grip's middle, in the tier's mesh's own axes, at the
 *  first tier: a higher tier's blade is longer), and how many sheets fill the arc between two frames. */
export const SHEET_ROOT = 0.08;
export const STEPS = 7;
/** The blade must move at least this far (metres, its middle) between two frames for a sheet: no swing, no trail. */
const MOVED = 0.004;
/** At most this many sheets burn at once. */
export const MOST_SHEETS = 200;
/** The aura's tongues: AURA_EACH up each edge (the blade's half-width out, metres), climbing it from AURA_FROM to
 *  AURA_TO in AURA_CLIMB seconds, each growing from nothing then burning out at the top, and one burning at the tip. */
const AURA_EDGE = 0.035;
const AURA_FROM = 0.06;
const AURA_TO = 0.5;
const AURA_EACH = 5;
const AURA_CLIMB = 0.55;
export const AURA_TONGUES = 2 * AURA_EACH + 1;

/** The 3x3 matrices' product and transpose (row by row). */
function mul(a: M, b: M): number[] {
  const out: number[] = [];
  for (let r = 0; r < 3; r++)
    for (let c = 0; c < 3; c++) out.push(a[r * 3] * b[c] + a[r * 3 + 1] * b[3 + c] + a[r * 3 + 2] * b[6 + c]);
  return out;
}
const transposed = (a: M): number[] => [a[0], a[3], a[6], a[1], a[4], a[7], a[2], a[5], a[8]];

type Sheet = { shape: Shape; t: number; color: string };

/** `#rrggbb` with an alpha of 0 to 1. */
const withAlpha = (color: string, a: number): string =>
  color.slice(0, 7) +
  Math.round(Math.max(0, Math.min(1, a)) * 255)
    .toString(16)
    .padStart(2, "0");

/** Where a point of the blade (`s` metres up its length) is in the world, on the sword at `at` turned `rotation`, with
 *  the item's mount. */
export function bladePoint(
  at: Vec3,
  rotation: { yaw: number; pitch: number; roll: number },
  mount: Item["mount"],
  s: number,
): Vec3 {
  const r = matrixOf(rotation);
  const m = matrixOf(mount);
  // (the mesh's +y up the blade, turned by the mount, then by the sword; the mount's offset in the sword's axes)
  const d = [m[1] * s, m[4] * s, m[7] * s];
  const [ox, oy, oz] = mount.offset;
  const l = [d[0] + ox, d[1] + oy, d[2] + oz];
  return {
    x: at.x + r[0] * l[0] + r[1] * l[1] + r[2] * l[2],
    y: at.y + r[3] * l[0] + r[4] * l[1] + r[5] * l[2],
    z: at.z + r[6] * l[0] + r[7] * l[1] + r[8] * l[2],
  };
}

/** The flames' runtime. */
export async function startFlames(items: readonly Item[]): Promise<void> {
  const fiery = items.filter((it) =>
    it.tiers.some((t) => t.effects.idle?.kind === "aura" || (t.effects.use?.kind === "trail" && t.effects.use.mesh)),
  );
  if (!fiery.length) return;
  const models = new Map<string, Model>();
  for (const it of fiery) {
    for (const t of it.tiers) {
      for (const e of [t.effects.idle, t.effects.use]) {
        if (!e?.mesh || models.has(e.mesh)) continue;
        try {
          models.set(e.mesh, await modelOf(e.mesh));
        } catch (err) {
          log.error(`${it.id}: the flames' mesh ${e.mesh} could not be read: ${String(err)}`);
        }
      }
    }
  }
  type Aura = {
    key: string;
    tier: number;
    mount: Mount;
    tongues: { shape: Shape; side: number; size: number; yaw: number; phase: number }[];
  };
  const auras = new Map<string, Aura>();
  const sheets: Sheet[] = [];
  const last = new Map<string, { root: Vec3; dir: Vec3 }>();
  let swinging = 0;
  let t = 0;
  /** Each item's own time for its aura (quicker while a scene scales its effects up). */
  const clocks = new Map<string, number>();
  const releaseAura = (id: string): void => {
    for (const g of auras.get(id)?.tongues ?? []) g.shape.release();
    auras.delete(id);
  };
  update.on((e) => {
    const dt = Math.min(0.1, Math.max(0, e.dt));
    stageFrame(dt);
    t += dt;
    const s = pad.state();
    // (the sword button swings only in play: held in the pause menu or a movie, it lays no trail)
    const g = gameState();
    const down = s.connected && s.buttons[SWORD] && g.mode === "play" && !g.loading;
    if (down) swinging = SWING_AFTER;
    else swinging = Math.max(0, swinging - dt);
    const p = player.state()?.position;
    // (the nearest first, as the looks list them: what Link holds is on him, and comes last in a crowded place's order)
    const list = p ? actors.list({ near: { position: p, within: 4 }, nearest: true, limit: NEAR_MOST }) : [];
    for (const it of fiery) {
      const st = staged(it.id);
      // (its effects scaled by a scene: the tongues larger and climbing quicker, its own time running faster)
      const ti = (clocks.get(it.id) ?? 0) + dt * Math.sqrt(st.effects);
      clocks.set(it.id, ti);
      const k = tierOf(it);
      const tier = k !== null && k >= 0 ? it.tiers[k] : undefined;
      const found = tier ? list.find((a) => isTierOf(it, String(a.file), tier)) : undefined;
      // (a sword whose place or turn the game could not read this frame: none to burn on)
      const sword =
        found?.position && found.rotation
          ? { key: found.key, actor: found.actor, position: found.position, rotation: found.rotation }
          : undefined;
      // (where the blade is on the sword: the mount its look is drawn by now, in his hand or sheathed, as fitted)
      const mount = (sword && mountShown(sword.key)) ?? asTuned(it).mount;
      // (the aura: its tongues made once the sword is there, each following it; let go with it)
      // (staged elsewhere by a scene: no fire on Link's)
      const aura = tier?.effects.idle?.kind === "aura" && !st.hidden ? tier.effects.idle : undefined;
      const model = aura?.mesh ? models.get(aura.mesh) : undefined;
      if (!sword || !aura || !model) {
        releaseAura(it.id);
      } else {
        const had = auras.get(it.id);
        if (!had || had.key !== sword.key || had.tier !== k || had.mount !== mount) {
          releaseAura(it.id);
          const made: Aura = { key: sword.key, tier: k!, mount, tongues: [] };
          for (let i = 0; i < AURA_TONGUES; i++) {
            const tip = i === AURA_TONGUES - 1;
            const side = i % 2 ? 1 : -1;
            // (each edge's tongues spread over the climb: one starting every AURA_CLIMB / AURA_EACH)
            const phase = tip ? 0 : (Math.floor(i / 2) + (side > 0 ? 0.5 : 0)) / AURA_EACH;
            const shape = gfx.world.model(
              model,
              auraPoint(mount, tip ? 0 : side * AURA_EDGE, tip ? AURA_TO : AURA_FROM),
              { scale: 0.001, color: aura.color, occlude: "hide" },
            );
            shape.follow(sword.actor);
            made.tongues.push({
              shape,
              side: tip ? 0 : side,
              size: aura.size * (tip ? 0.8 : 0.6 + 0.15 * ((i * 7) % 3)),
              yaw: (i * 137) % 360,
              phase,
            });
          }
          auras.set(it.id, made);
        }
        // (each tongue upright in the world: its turn on the sword undoes the sword's own, then a wavering yaw)
        const undo = transposed(matrixOf(sword.rotation));
        for (const g of auras.get(it.id)!.tongues) {
          const flick = 1 + 0.15 * Math.sin(ti * 19 + g.phase * 9) + 0.08 * Math.sin(ti * 41 + g.phase * 20);
          if (g.side === 0) {
            // (the tip's: burning in place)
            g.shape.setScale(Math.max(0.001, g.size * st.effects * flick));
          } else {
            // (an edge's: climbing, born small at the guard, biggest halfway, burnt out at the top)
            const c = (ti / AURA_CLIMB + g.phase) % 1;
            g.shape.moveTo(auraPoint(mount, g.side * AURA_EDGE * (1 - 0.4 * c), AURA_FROM + (AURA_TO - AURA_FROM) * c));
            g.shape.setScale(Math.max(0.001, g.size * st.effects * Math.sin(Math.PI * c) ** 0.8 * flick));
            g.shape.setStyle({ color: withAlpha(aura.color, Math.min(1, 3 * (1 - c)) * 0.9) });
          }
          g.shape.setRotation(
            anglesOf(mul(undo, matrixOf({ yaw: g.yaw + 40 * Math.sin(ti * 7 + g.phase * 6), pitch: 0, roll: 0 }))),
          );
        }
      }
      // (the trail: sheets of fire laid along the blade's path while it swings, each spanning the blade, its face
      // across the swing: one after another they make a swept surface of fire, as the fairy sword's trail is)
      const trail = tier?.effects.use?.kind === "trail" ? tier.effects.use : undefined;
      const tm = trail?.mesh ? models.get(trail.mesh) : undefined;
      const grow = 1 + 0.1 * (k ?? 0);
      const now = sword ? bladeLine(sword.position, sword.rotation, mount, SHEET_ROOT * grow) : undefined;
      const before = last.get(it.id);
      if (sword && now && before && trail && tm && swinging > 0) {
        const mid = (b: { root: Vec3; dir: Vec3 }): Vec3 => add(b.root, scale(b.dir, 0.2 * grow));
        const moved = sub(mid(now), mid(before));
        if (len(moved) >= MOVED) {
          for (let step = 1; step <= STEPS && sheets.length < MOST_SHEETS; step++) {
            const f = step / STEPS;
            const root = lerp(before.root, now.root, f);
            // (the blade turned right round between two frames: no direction halfway, no sheet there)
            const y = unit(lerp(before.dir, now.dir, f));
            const x = y && unit(sub(moved, scale(y, dot(moved, y))));
            if (!y || !x) continue;
            // (the sheet's own axes: its length (x) up the blade, its width (z) along the swing, its face (y) across)
            const n = cross(x, y);
            const turn = anglesOf([y.x, n.x, x.x, y.y, n.y, x.y, y.z, n.z, x.z]);
            sheets.push({
              shape: gfx.world.model(tm, root, {
                ...turn,
                scale: trail.size * grow,
                color: trail.color,
                occlude: "hide",
              }),
              t: -(1 - f) / 60,
              color: trail.color,
            });
          }
        }
      }
      if (now) last.set(it.id, now);
      else last.delete(it.id);
    }
    // (each sheet burns out: fading, the oldest first)
    for (let i = sheets.length - 1; i >= 0; i--) {
      const g = sheets[i];
      g.t += dt;
      const f = Math.max(0, g.t) / SHEET_LIFE;
      if (f >= 1) {
        g.shape.release();
        sheets.splice(i, 1);
        continue;
      }
      g.shape.setStyle({ color: withAlpha(g.color, (1 - f) ** 1.5) });
    }
  });
}

/** The sheets of a trail an effect lays each frame of a swing, for the tests. */
export const sheetsPerFrame = (e: Effect | undefined): number => (e?.kind === "trail" && e.mesh ? STEPS : 0);

/** The blade on the sword at `at` turned `rotation`, with the item's mount: the world point `s` metres up it, and its
 *  direction (the mesh's +y) in the world. */
function bladeLine(
  at: Vec3,
  rotation: { yaw: number; pitch: number; roll: number },
  mount: Item["mount"],
  s: number,
): { root: Vec3; dir: Vec3 } {
  const root = bladePoint(at, rotation, mount, s);
  const dir = unit(sub(bladePoint(at, rotation, mount, s + 1), root)) ?? { x: 0, y: 1, z: 0 };
  return { root, dir };
}

const add = (a: Vec3, b: Vec3): Vec3 => ({ x: a.x + b.x, y: a.y + b.y, z: a.z + b.z });
const sub = (a: Vec3, b: Vec3): Vec3 => ({ x: a.x - b.x, y: a.y - b.y, z: a.z - b.z });
const scale = (a: Vec3, k: number): Vec3 => ({ x: a.x * k, y: a.y * k, z: a.z * k });
const dot = (a: Vec3, b: Vec3): number => a.x * b.x + a.y * b.y + a.z * b.z;
const len = (a: Vec3): number => Math.sqrt(dot(a, a));
const lerp = (a: Vec3, b: Vec3, f: number): Vec3 => add(a, scale(sub(b, a), f));
const cross = (a: Vec3, b: Vec3): Vec3 => ({
  x: a.y * b.z - a.z * b.y,
  y: a.z * b.x - a.x * b.z,
  z: a.x * b.y - a.y * b.x,
});
/** `a` made a metre long, or undefined when it is (nearly) nothing. */
function unit(a: Vec3): Vec3 | undefined {
  const l = len(a);
  return l < 1e-6 ? undefined : scale(a, 1 / l);
}

/** Where an aura's tongue sits on the sword (its offset in the sword's axes): `x` across the blade, `s` up it. */
function auraPoint(mount: Item["mount"], x: number, s: number): Vec3 {
  const m = matrixOf(mount);
  const [ox, oy, oz] = mount.offset;
  return { x: ox + m[0] * x + m[1] * s, y: oy + m[3] * x + m[4] * s, z: oz + m[6] * x + m[7] * s };
}
