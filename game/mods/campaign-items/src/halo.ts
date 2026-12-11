// The spin attack's halo: a ring of flames around Link, its colour and its reach the tier's (an item tier's `spin`
// effect, kind "halo"). While the sword button is held the flames gather close around him and brighten; held long
// enough to charge the spin attack, then let go, they burst out to the tier's reach, turning as he spins, and burn
// out. A short press is a plain swing: the gathered flames go out.
//
// The game does not tell a mod that Link spins (no event, no state of his attack): the halo follows the spin attack's
// own input, the sword button held then let go, while Link holds an item with a halo. REVISIT.md: a spin attack event
// of Longshot's would replace it.

import gfx from "longshot/gfx";
import { pad } from "longshot/input";
import player from "longshot/player";
import { state as gameState, update } from "longshot/game";

import type { Effect, Item } from "../vendor/@longshot/campaign-lib@0.1.0/dist/items/item.js";
import { type Model, modelOf } from "./models.ts";
import { tierOf } from "./runtime.ts";

/** The button the sword is swung with: the game's sword button, Longshot's pad's `y` (seen in a game run: held, Link
 *  swings and charges the spin attack; `b` does nothing). The game's bindings are not readable by a mod yet. */
export const SWORD = "y";
/** Held this long, the flames start to gather; this long, the spin attack is charged (seconds). */
export const GATHER = 0.25;
export const CHARGE = 0.9;
/** The burst: out to the reach in OUT seconds, then burning out over FADE. */
const OUT = 0.3;
const FADE = 0.3;
/** Flames gathered around Link, and in the burst's ring. */
export const GATHERED = 8;
export const RING = 16;
/** The gathered flames' distance from Link (metres) and how fast the ring turns (degrees a second, his spin's way). */
const NEAR = 0.6;
const TURN = 540;

/** A flame of the halo: a picture (a billboard), or a tongue of fire (the effect's model, `size` its scale). */
type Flame = {
  readonly shape: ReturnType<typeof gfx.world.billboard> | ReturnType<typeof gfx.world.model>;
  readonly angle: number;
  readonly size: number | null;
};

/** The effects' models, read at the start (a model is read off the game's thread: not in the frame it is wanted). */
const models = new Map<string, Model>();
type Halo = {
  readonly effect: Effect;
  phase: "gathering" | "burst";
  t: number;
  flames: Flame[];
  ring: ReturnType<typeof gfx.world.circle> | null;
};

let halo: Halo | null = null;
let held = 0;

/** `#rrggbb` with an alpha of 0 to 1. */
const withAlpha = (color: string, a: number): string =>
  color.slice(0, 7) +
  Math.round(Math.max(0, Math.min(1, a)) * 255)
    .toString(16)
    .padStart(2, "0");

/** A colour halfway to white (`#rrggbb`). */
export const lightened = (color: string): string =>
  "#" +
  [1, 3, 5]
    .map((i) =>
      Math.round((parseInt(color.slice(i, i + 2), 16) + 255) / 2)
        .toString(16)
        .padStart(2, "0"),
    )
    .join("");

function clear(): void {
  if (!halo) return;
  for (const f of halo.flames) f.shape.release();
  halo.ring?.release();
  halo = null;
}

function flames(effect: Effect, n: number, size: number): Flame[] {
  const p = player.state()?.position ?? { x: 0, y: 0, z: 0 };
  return Array.from({ length: n }, (_, k) => {
    const angle = (360 * k) / n;
    const model = effect.mesh ? models.get(effect.mesh) : undefined;
    if (model) {
      return {
        shape: gfx.world.model(model, p, {
          yaw: angle,
          scale: size,
          color: withAlpha(effect.color, 0),
          occlude: "fade",
        }),
        angle,
        size,
      };
    }
    const shape = effect.image
      ? gfx.world.billboard(p, { image: effect.image, size, color: withAlpha(effect.color, 0), occlude: "fade" })
      : gfx.world.billboard(p, { size: size / 3, color: withAlpha(effect.color, 0), occlude: "fade" });
    return { shape, angle, size: null };
  });
}

/** Each flame at `radius` from Link, turned by `turn` degrees, in `color` at `alpha`, flickering. */
function place(h: Halo, radius: number, turn: number, alpha: number): void {
  const p = player.state()?.position;
  if (!p) return;
  h.flames.forEach((f, k) => {
    const a = ((f.angle + turn) * Math.PI) / 180;
    const flicker = 0.85 + 0.15 * Math.sin(h.t * 31 + k * 2.3);
    f.shape.moveTo({ x: p.x + Math.cos(a) * radius, y: p.y + 0.05, z: p.z + Math.sin(a) * radius });
    // (a tongue of fire has its colours: the tier's tint only warms it, lightened toward white)
    f.shape.setStyle({
      color: withAlpha(f.size !== null ? lightened(h.effect.color) : h.effect.color, alpha * flicker),
    });
    // (a tongue of fire: its height wavers, and it turns to face along the ring)
    if (f.size !== null && "setScale" in f.shape) {
      f.shape.setScale(f.size * (0.8 + 0.35 * flicker));
      f.shape.setRotation({ yaw: -(f.angle + turn), pitch: 0, roll: 0 });
    }
  });
  h.ring?.moveTo({ x: p.x, y: p.y + 0.05, z: p.z });
}

/** The burst now, at Link, with this effect: the debug page's, and the spin attack's when it is let go charged. */
export function burst(effect: Effect): void {
  clear();
  const p = player.state()?.position;
  if (!p) return;
  halo = { effect, phase: "burst", t: 0, flames: flames(effect, RING, effect.mesh ? 1.4 : 0.9), ring: null };
  halo.ring = gfx.world.circle({ x: p.x, y: p.y + 0.05, z: p.z }, NEAR, {
    color: withAlpha(effect.color, 0.9),
    width: 6,
    occlude: "fade",
  });
}

/** The halo's state, for the debug page and the tests: none, its phase, and how far its flames are. */
export function haloNow(): { phase: "gathering" | "burst"; radius: number } | null {
  if (!halo) return null;
  return { phase: halo.phase, radius: halo.phase === "burst" ? radiusAt(halo) : NEAR };
}

const radiusAt = (h: Halo): number => NEAR + (h.effect.size - NEAR) * Math.min(1, h.t / OUT) ** 0.6;

function step(dt: number): void {
  const h = halo;
  if (!h) return;
  h.t += dt;
  if (h.phase === "gathering") {
    // (brighter as the charge fills; charged, a steady blaze)
    const fill = Math.min(1, held / CHARGE);
    place(h, NEAR * (1.2 - 0.2 * fill), h.t * 90, 0.25 + 0.65 * fill);
    return;
  }
  const out = Math.min(1, h.t / OUT);
  const alpha = h.t < OUT ? 1 : 1 - (h.t - OUT) / FADE;
  if (alpha <= 0) {
    clear();
    return;
  }
  const r = radiusAt(h);
  place(h, r, h.t * TURN, alpha);
  h.ring?.setStyle({ color: withAlpha(h.effect.color, alpha * 0.8) });
  // (the ring on the ground goes out with the flames: a circle's radius is its own, so it is made again as it grows)
  if (h.ring && out < 1) {
    const p = player.state()?.position;
    if (p) {
      h.ring.release();
      h.ring = gfx.world.circle({ x: p.x, y: p.y + 0.05, z: p.z }, r, {
        color: withAlpha(h.effect.color, alpha * 0.8),
        width: 6,
        occlude: "fade",
      });
    }
  }
}

/** The tier of a halo Link holds now: the highest he has of an item whose tiers have one. */
function haloHeld(items: readonly Item[]): Effect | null {
  for (const it of items) {
    if (!it.tiers.some((t) => t.effects.spin)) continue;
    const k = tierOf(it);
    if (k === null || k < 0) continue;
    const e = it.tiers[k].effects.spin;
    if (e) return e;
  }
  return null;
}

/** The halo's runtime: the sword button watched each frame; the tier read once, when it goes down. */
export function startHalo(items: readonly Item[]): void {
  if (!items.some((it) => it.tiers.some((t) => t.effects.spin))) return;
  // (the halos' models read now, off the frame: until one is read, its flames are the picture's)
  for (const it of items) {
    for (const t of it.tiers) {
      const m = t.effects.spin?.mesh;
      if (m && !models.has(m))
        modelOf(m).then(
          (x) => models.set(m, x),
          () => undefined,
        );
    }
  }
  let down = false;
  let effect: Effect | null = null;
  update.on((e) => {
    const dt = Math.min(0.1, Math.max(0, e.dt));
    const s = pad.state();
    // (the sword button charges a spin only in play: held in the pause menu, a movie or a load, it gathers nothing, and
    // flames gathering as play is left go out)
    const g = gameState();
    const now = s.connected && s.buttons[SWORD] && g.mode === "play" && !g.loading;
    if (now && !down) {
      held = 0;
      effect = player.state() ? haloHeld(items) : null;
    }
    if (now && effect) {
      held += dt;
      if (held >= GATHER && !halo)
        halo = {
          effect,
          phase: "gathering",
          t: 0,
          flames: flames(effect, GATHERED, effect.mesh ? 0.8 : 0.5),
          ring: null,
        };
    }
    if (!now && down && effect) {
      // (let go in play: the charged spin's burst; play left with the button down: no spin, the flames go out)
      if (held >= CHARGE && g.mode === "play" && !g.loading) burst(effect);
      else if (halo?.phase === "gathering") clear();
      effect = null;
    }
    down = now;
    step(dt);
  });
}
