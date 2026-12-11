// The NPCs' own sounds (longshot/audio), on top of the game's: the copied characters keep their animations' sounds
// (steps, gestures). A place's work sound plays on the NPC's copy while it stands there (within 2.5 m of the place),
// every so often. (Its voice, when Link talks to it: shared/voice.ts, the talk's.)

import audio from "longshot/audio";
import { state as gameState, update } from "longshot/game";
import * as log from "longshot/log";

import { inMap } from "../vendor/@longshot/campaign-lib@0.1.0/dist/maps/names.js";
import { type Npc, actionAt } from "../vendor/@longshot/campaign-lib@0.1.0/dist/npcs/npc.js";
import { copyHere } from "../vendor/@longshot/campaign-lib@0.1.0/dist/npcs/present.js";
import { toGame } from "./spots.ts";

type Sound = ReturnType<typeof audio.load>;

const loaded = new Map<string, Sound>();

function sound(file: string, who: string): Sound | null {
  let s = loaded.get(file);
  if (!s) {
    try {
      s = audio.load(file);
      loaded.set(file, s);
    } catch (err) {
      log.error(`${who}: its sound ${file} could not be loaded: ${String(err)}`);
      return null;
    }
  }
  return s;
}

const between = ([lo, hi]: readonly [number, number]): number => lo + Math.random() * (hi - lo);

/** The work sounds started: each NPC's next one counted down while its copy stands at a place that has one. */
export function startNpcSounds(npcs: readonly Npc[]): void {
  for (const npc of npcs) {
    for (const a of npc.day) if ("go" in a && a.sound) sound(a.sound.file, npc.id);
  }
  const next = new Map<string, number>();
  let look = 0;
  update.on(({ dt }) => {
    // (the copies looked for 4 times a second, the countdowns every frame)
    look -= dt;
    const scan = look <= 0;
    if (scan) look = 0.25;
    const s = gameState();
    const hour = s.timeOfDay;
    if (hour === null || hour === undefined) return;
    for (const npc of npcs) {
      const a = actionAt(npc, hour);
      if (!a || !("go" in a) || !a.sound || !inMap(s.map, a.map)) {
        next.delete(npc.id);
        continue;
      }
      const left = (next.get(npc.id) ?? between(a.sound.every) / 2) - dt;
      if (left > 0 || !scan) {
        next.set(npc.id, Math.max(left, 0));
        continue;
      }
      const here = copyHere(npc);
      const p = here?.position;
      // (its place where the game has it: a campaign map's is moved to the map's place among those it is joined to)
      const place = toGame(a.map, a.go);
      const there = p && Math.hypot(p.x - place[0], p.z - place[2]) < 2.5;
      if (here && there) {
        const snd = sound(a.sound.file, npc.id);
        if (snd) audio.playOn(snd, here.actor, { near: 3, far: 30 });
        next.set(npc.id, between(a.sound.every));
      } else next.set(npc.id, 0);
    }
  });
}
