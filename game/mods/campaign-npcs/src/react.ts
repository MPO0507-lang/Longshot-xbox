// The NPCs' reactions to an item Link shows (the items submod's `shown` event: an item with a place of its own in the
// item selector, used with ZL or ZR, held up over his head) or to a carriable brought (the quests submod's `brought`:
// put down by the NPC its step needs it brought to), as the game's characters react to a trade item shown them:
// each NPC of the map near him whose `reacts` names the item (and whose `while` holds) turns to him, plays its body's
// state once (the game's own plays of its body held off meanwhile: present.ts takes the reacting into its rules), its
// face, a sound of its folder, and sets its flag (a quest step's `needs`, a dialog's `when`).

import { animSlots, list, play, setRotation } from "longshot/actors";
import audio from "longshot/audio";
import { state as gameState, update } from "longshot/game";
import * as log from "longshot/log";
import { event } from "longshot/mods";

import { setFlag } from "../vendor/@longshot/campaign-lib@0.1.0/dist/flags/client.js";
import { MODS } from "../vendor/@longshot/campaign-lib@0.1.0/dist/data/mods.js";
import { type Npc, type Reaction, actionAt, holdsNow } from "../vendor/@longshot/campaign-lib@0.1.0/dist/npcs/npc.js";
import { copyHere } from "../vendor/@longshot/campaign-lib@0.1.0/dist/npcs/present.js";

/** The items submod's event: the item shown, its tier, where Link held it up. */
export const SHOWN = `${MODS.items}:shown`;
/** The quests submod's event: a carriable brought (put down by the NPC its step needs it brought to), where it lay:
 *  heard as a show (its item and tier the carriable's id). */
export const BROUGHT = `${MODS.quests}:brought`;
export type Shown = { readonly item: string; readonly tier: string; readonly at: { x: number; y: number; z: number } };

/** The NPCs reacting now: their copy's key, the NPC, and the seconds left. */
const reacting = new Map<string, { npc: Npc; left: number }>();
/** Called when the reacting change (present.ts: its rules set again). */
let changed: () => void = () => undefined;

/** Whether the NPC of this key is reacting now (present.ts: its pose not put back meanwhile). */
export const reactingNow = (key: string): boolean => reacting.has(key);
/** The keys reacting now. */
export const reactingKeys = (): readonly string[] => [...reacting.keys()];
/** What present.ts does when the reacting change. */
export function onReactingChanged(fn: () => void): void {
  changed = fn;
}

/** The reaction of this NPC to this show, if any: its first that names the item or the tier, holds by its `while`, and
 *  has Link near enough (in the ground's plane). */
export function reactionTo(npc: Npc, shown: Shown, at: { x: number; z: number } | null): Reaction | null {
  if (!npc.reacts || !at) return null;
  const d = Math.hypot(at.x - shown.at.x, at.z - shown.at.z);
  return npc.reacts.find((r) => (r.to === shown.item || r.to === shown.tier) && holdsNow(r) && d <= r.within) ?? null;
}

const sounds = new Map<string, ReturnType<typeof audio.load>>();

function react(npc: Npc, r: Reaction, shown: Shown): void {
  const here = copyHere(npc);
  if (!here?.position) return;
  const p = here.position;
  log.info(`npcs: ${npc.id} reacts to ${shown.tier}`);
  reacting.set(here.key, { npc, left: r.for });
  changed();
  try {
    // (turned to Link: 0 faces +z)
    setRotation(here.actor, {
      yaw: (Math.atan2(shown.at.x - p.x, shown.at.z - p.z) * 180) / Math.PI,
      pitch: 0,
      roll: 0,
    });
    if (r.play) play(here.actor, animSlots.body, r.play, { blend: 0.15, rate: 1 });
    if (r.expression) play(here.actor, animSlots.face, r.expression);
  } catch (e) {
    log.warn(`npcs: ${npc.id}'s reaction to ${shown.tier}: ${String(e)}`);
  }
  if (r.sound) {
    try {
      let s = sounds.get(r.sound);
      if (!s) sounds.set(r.sound, (s = audio.load(r.sound)));
      audio.playOn(s, here.actor, { near: 3, far: 30 });
    } catch (e) {
      log.warn(`npcs: ${npc.id}'s sound ${r.sound}: ${String(e)}`);
    }
  }
  if (r.set) setFlag(r.set, 1);
}

/** An NPC done reacting given back its day's animation there (a posed one its pose: present.ts), else standing. */
function back(key: string, npc: Npc): void {
  const a = actionAt(npc, gameState().timeOfDay ?? 12);
  if (a && "go" in a && a.pose) return;
  const actor = list({ key })[0]?.actor;
  if (!actor) return;
  try {
    play(actor, animSlots.body, (a && "go" in a && a.animation) || "Wait", { blend: 0.3 });
  } catch {
    // (a schedule's animation that is not a state of its graph: the game's schedule plays it again)
    try {
      play(actor, animSlots.body, "Wait", { blend: 0.3 });
    } catch (e) {
      log.warn(`npcs: ${npc.id} not given back its day: ${String(e)}`);
    }
  }
}

/** A show heard: each of these NPCs that reacts to it does, where its copy stands in Link's map. */
export function heard(npcs: readonly Npc[], shown: Shown): void {
  for (const npc of npcs) {
    const here = copyHere(npc);
    const r = reactionTo(npc, shown, here?.position ?? null);
    if (r) react(npc, r, shown);
  }
}

/** The reactions started: the shows heard, the reacting counted down. */
export function startReactions(npcs: readonly Npc[]): void {
  const reactive = npcs.filter((n) => n.reacts);
  if (!reactive.length) return;
  event<Shown>(SHOWN).on((shown) => heard(reactive, shown));
  event<Shown>(BROUGHT).on((shown) => heard(reactive, shown));
  update.on(({ dt }) => {
    if (!reacting.size) return;
    let ended = false;
    for (const [key, r] of reacting) {
      r.left -= dt;
      if (r.left > 0) continue;
      reacting.delete(key);
      ended = true;
      back(key, r.npc);
    }
    if (ended) changed();
  });
}
