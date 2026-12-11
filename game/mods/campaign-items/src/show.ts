// The campaign's own show: a tier with a place of its own in the item selector used the campaign's way (its item's
// `slot: "own"` and `use: "own"`) is chosen there (L1) and used with ZL or ZR: Link holds it up, its mesh raised over his
// head in a warm glow for a moment, and the event `shown` tells who listens (the NPCs submod: the NPCs near him that
// react to it, their `reacts`) which tier and where. An item used the game's way (`use: "game"`, the default) is not
// registered here: the game's own use of its `from` plays (a trade item held up, the event of the character that wants
// its type: the dialogs' `when.shown`).

import { has } from "longshot";
import audio from "longshot/audio";
import gfx from "longshot/gfx";
import { state as gameState, update } from "longshot/game";
import { pad } from "longshot/input";
import inventory from "longshot/items";
import log from "longshot/log";
import { event } from "longshot/mods";
import player from "longshot/player";

import { gameId, own } from "../vendor/@longshot/campaign-lib@0.1.0/dist/items/catalog.js";
import type { Item, Tier } from "../vendor/@longshot/campaign-lib@0.1.0/dist/items/item.js";
import { meshOf } from "./look.ts";
import { modelOf } from "./models.ts";

type Shape = ReturnType<typeof gfx.world.model> | ReturnType<typeof gfx.world.billboard>;
/** What `shown` carries: the tier's id and where Link held it up (the game's metres). */
export type Shown = { readonly item: string; readonly tier: string; readonly at: { x: number; y: number; z: number } };

/** How long the tier is held up (seconds): raised, held, lowered. */
export const SHOW_FOR = 2.2;
/** How high over Link's feet it is held (metres: over a child's head). */
const OVER = 1.55;
/** Its rise and fall (seconds). */
const RISE = 0.35;
/** The glow's colour, warm white. */
const GLOW = "#fff2c8";

const shown = event<Shown>("shown");
const sounds = new Map<string, ReturnType<typeof audio.load>>();

/** The shown tier, its time and its shapes; null while none is. */
let showing: { tier: string; t: number; mesh: Shape | null; glow: Shape } | null = null;

/** Whether a tier is shown now: the debug page's and the tests'. */
export const showingNow = (): string | null => showing?.tier ?? null;

function end(): void {
  if (!showing) return;
  showing.mesh?.release();
  showing.glow.release();
  showing = null;
}

/** A tier held up now: drawn over Link, and told. */
export async function show(it: Item, tier: Tier): Promise<void> {
  const p = player.state()?.position;
  if (!p || showing) return;
  const at = { x: p.x, y: p.y + OVER, z: p.z };
  const mesh = meshOf(it, tier);
  const glow = gfx.world.billboard(at, { size: 0.7, color: GLOW + "00", occlude: "fade" });
  showing = { tier: tier.id, t: 0, mesh: null, glow };
  log.info(`items: ${tier.id} shown`);
  shown.emit({ item: it.id, tier: tier.id, at });
  if (it.shown) {
    try {
      let snd = sounds.get(it.shown);
      if (!snd) sounds.set(it.shown, (snd = audio.load(it.shown)));
      audio.play(snd);
    } catch (e) {
      log.warn(`items: ${it.id}'s sound ${it.shown}: ${String(e)}`);
    }
  }
  if (mesh) {
    const model = await modelOf(mesh).catch(() => null);
    if (model && showing?.tier === tier.id) showing.mesh = gfx.world.model(model, at, { scale: 1, occlude: "fade" });
  }
}

/** One frame of the shown tier: raised over Link's head, turning, its glow breathing, then lowered and gone. */
function step(dt: number): void {
  if (!showing) return;
  showing.t += dt;
  const t = showing.t;
  if (t >= SHOW_FOR) return end();
  const p = player.state()?.position;
  if (!p) return end();
  const up = Math.min(1, t / RISE, (SHOW_FOR - t) / RISE);
  const at = { x: p.x, y: p.y + OVER - 0.35 * (1 - up), z: p.z };
  showing.glow.moveTo(at);
  const a = Math.round(255 * up * (0.55 + 0.15 * Math.sin(t * 6)));
  showing.glow.setStyle({ color: GLOW + Math.max(0, Math.min(255, a)).toString(16).padStart(2, "0") });
  if (showing.mesh) {
    showing.mesh.moveTo(at);
    if ("setRotation" in showing.mesh) showing.mesh.setRotation({ yaw: t * 90, pitch: 0, roll: 0 });
  }
}

/** The tiers of the items with a place of their own made usable (the game's selector chooses them), and shown when used
 *  with ZL or ZR while chosen, in play. */
export function startShows(items: readonly Item[]): void {
  const usable = items
    .filter((it) => it.slot === "own" && it.use === "own")
    .flatMap((it) =>
      it.tiers.filter((t) => t.game === undefined).map((t) => ({ it, tier: t, ref: `:${gameId(t.id)}` })),
    );
  if (!usable.length) return;
  if (!has("items.registerUsable") || !has("items.isSelected")) {
    log.warn("items: this game has no usable items of a mod: shown items are not");
    return;
  }
  for (const u of usable) {
    try {
      inventory.registerUsable(u.ref);
    } catch (e) {
      log.warn(`items: ${u.tier.id} not usable: ${String(e)}`);
    }
  }
  let down = false;
  update.on((e) => {
    step(Math.min(0.1, Math.max(0, e.dt)));
    const s = pad.state();
    const now = s.connected && (s.buttons.zl || s.buttons.zr);
    const pressed = now && !down;
    down = now;
    if (!pressed || showing) return;
    const g = gameState();
    if (g.mode !== "play" || g.loading) return;
    for (const u of usable) {
      let chosen = false;
      try {
        chosen = inventory.isSelected(u.ref) && (inventory.held(own(u.tier)) ?? 0) > 0;
      } catch {
        chosen = false;
      }
      if (chosen) {
        void show(u.it, u.tier);
        return;
      }
    }
  });
}
