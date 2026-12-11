// The campaign enemies' sounds (longshot/audio): loaded once at the start, each enemy's by name, played on the enemy
// (heard from where it is, following it) or at a point.

import audio from "longshot/audio";
import * as log from "longshot/log";

import type { Enemy } from "../vendor/@longshot/campaign-lib@0.1.0/dist/battles/enemy.js";

type Sound = ReturnType<typeof audio.load>;
type Actor = Parameters<typeof audio.playOn>[1];

const loaded = new Map<string, Sound>();
const byEnemy = new Map<string, Map<string, Sound>>();

export function loadSounds(enemies: readonly Enemy[]): void {
  for (const e of enemies) {
    const m = new Map<string, Sound>();
    for (const [name, file] of Object.entries(e.sounds)) {
      let s = loaded.get(file);
      if (!s) {
        try {
          s = audio.load(file);
          loaded.set(file, s);
        } catch (err) {
          log.error(`${e.id}: its sound ${file} could not be loaded: ${String(err)}`);
          continue;
        }
      }
      m.set(name, s);
    }
    byEnemy.set(e.id, m);
  }
}

/** Plays an enemy's sound of that name on an actor (nothing when it has none of that name). */
export function soundOn(enemy: Enemy, name: string, actor: Actor): void {
  const s = byEnemy.get(enemy.id)?.get(name);
  if (s) audio.playOn(s, actor, { near: 4, far: 45 });
}

export function soundAt(enemy: Enemy, name: string, at: { x: number; y: number; z: number }): void {
  const s = byEnemy.get(enemy.id)?.get(name);
  if (s) audio.playAt(s, at, { near: 4, far: 45 });
}
