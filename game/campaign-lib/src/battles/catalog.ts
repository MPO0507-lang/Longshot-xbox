// The battles system's catalog: data/enemies and data/encounters, read through the data API and checked together
// (each foe an enemy of the campaign's or the game's, each mesh a file of the campaign's, each clip and mark a move or a
// cue names one of the enemy's bones file).

import files from "../data/files.ts";

import { At, type Json, assetFiles, dataDir, parsed } from "../data/read.ts";
import { wants } from "../data/siblings.ts";
import { campaignMap } from "../maps/names.ts";
import { gameId } from "../items/catalog.ts";
import type { Item } from "../items/item.ts";
import { type Encounter, readEncounterFile } from "./encounter.ts";
import { type Enemy, type TakenEnemy, isGameEnemy, readEnemyEntry } from "./enemy.ts";
import { type Bones, type BonesClip, readBonesFile } from "./bones.ts";
import { MODS } from "../data/mods.ts";

/** The battles' folders of the campaign's data (`dataDir(ENEMIES)`: `data/enemies` from the campaign). */
export const ENEMIES = "enemies";
export const ENCOUNTERS = "encounters";
/** The battles submod's id (its export: nothing yet; its content: the enemies' copies). */
export const BATTLES_MOD = MODS.battles;


/** A reader run to its end at once (the content stage), or a frame between its files (`pause`: the runtime's start,
 *  each step within the 5 ms a callback may run). */
function runAll<T>(g: Generator<void, T>): T {
  for (;;) {
    const r = g.next();
    if (r.done) return r.value;
  }
}
async function runSpread<T>(g: Generator<void, T>, pause: () => Promise<void>): Promise<T> {
  for (;;) {
    const r = g.next();
    if (r.done) return r.value;
    await pause();
  }
}

/** The campaign's enemies (`enemies`: its own and its copies), the game's enemies it takes (`taken`: changed in place),
 *  and its encounters. */
type Battles = { enemies: Enemy[]; encounters: Encounter[]; taken: TakenEnemy[] };

/** An enemy's moves and cues against its body's clips (its `bones` file, read): a `clip` step's clip is one of them
 *  (or its rig's, which this does not read), a wait's mark and a cue's mark are marks of the clip they are about, and
 *  no move waits for the end of a clip that loops. Each of these would otherwise pass in play without a word: the clip
 *  not played, the wait over at once (or never), the cue never heard. `at` is the enemy's file. */
export function checkClips(e: Enemy, bones: Bones, at: At): void {
  const names = Object.keys(bones.clips).join(", ") || "none";
  e.moves.forEach((m, i) => {
    let on: { name: string; clip: BonesClip } | null = null;
    m.steps.forEach((st, k) => {
      const a = at.field("moves").index(i).field("steps").index(k);
      if (st.step === "clip") {
        const clip = bones.clips[st.clip];
        if (!clip && !e.mesh?.rig) a.field("clip").fail(`"${st.clip}" is not a clip of ${e.bones} (it has ${names})`);
        on = clip ? { name: st.clip, clip } : null;
      } else if (st.step === "wait" && st.mark !== undefined) {
        const w = a.field("wait");
        // (the reader has seen a clip step before it: one of its bones' unless it is its rig's)
        const o = on as { name: string; clip: BonesClip } | null;
        if (!o) return w.fail(`waits on a clip of its rig: a move waits on a clip of ${e.bones} (it has ${names}), or in seconds`);
        if (st.mark === "end") {
          if (o.clip.loop) w.fail(`waits for the end of "${o.name}", which loops: the move would never go on`);
        } else if (!o.clip.marks.some((x) => x.name === st.mark)) {
          w.fail(`"${st.mark}" is not a mark of its clip "${o.name}" (it has ${o.clip.marks.map((x) => x.name).join(", ") || "none"})`);
        }
      }
    });
  });
  for (const [name, cues] of Object.entries(e.cues)) {
    cues.forEach((c, i) => {
      if (c.mark === undefined) return;
      const a = at.field("cues").field(name).index(i).field("mark");
      const clip = bones.clips[name];
      if (!clip) a.fail(`a mark is a clip's of ${e.bones}: it has no clip "${name}" (it has ${names})`);
      if (!clip.marks.some((x) => x.name === c.mark)) a.fail(`"${c.mark}" is not a mark of the clip "${name}" (it has ${clip.marks.map((x) => x.name).join(", ") || "none"})`);
    });
  }
}

/** The campaign's enemies and encounters, read and checked together. With the campaign's `items` (read by the caller),
 *  each prize's item is checked too (`checkPrizes`). */
export function readBattles(read: (file: string) => string = files.textSync, items?: readonly Item[]): Battles {
  return runAll(battlesRead(read, items));
}

/** `readBattles`, a frame between its files (the runtime's start). */
export function readBattlesSpread(read: (file: string) => string, pause: () => Promise<void>, items?: readonly Item[]): Promise<Battles> {
  return runSpread(battlesRead(read, items), pause);
}

/** An encounter's prizes against the campaign's items: an item written as an id of the campaign's (lower case) is one
 *  of its tiers; any other name is taken as the game's. `at` is the encounter's file. */
export function checkPrizes(enc: Encounter, items: readonly Item[], at: At): void {
  const tiers = new Set(items.flatMap((it) => it.tiers.map((t) => t.id)));
  enc.gives.forEach((g, i) => {
    if (g.item && /^[a-z]/.test(g.item) && !tiers.has(g.item)) at.field("gives").index(i).field("item").fail(`"${g.item}" is no tier of the campaign's items`);
  });
}

function* battlesRead(read: (file: string) => string, items?: readonly Item[]): Generator<void, Battles> {
  const enemies: Enemy[] = [];
  const taken: TakenEnemy[] = [];
  const ids = new Map<string, string>();
  const takenIds = new Map<string, string>();
  const takers = new Map<string, string>();
  for (const file of assetFiles(files.list, dataDir(ENEMIES), "enemy")) {
    const r = readEnemyEntry(file, parsed(file, read(file)));
    const id = "taken" in r ? r.taken.id : r.enemy.id;
    const other = ids.get(id) ?? takenIds.get(id);
    if (other) new At(file).field("id").fail(`the id "${id}" is ${other}'s too`);
    if ("taken" in r) {
      // (one change of a game actor a mod: Longshot's changeActor; two files would be two changes of every one of it)
      const twin = takers.get(r.taken.takes);
      if (twin) new At(file).field("takes").fail(`${twin} takes ${r.taken.takes} already`);
      takers.set(r.taken.takes, file);
      takenIds.set(id, file);
      taken.push(r.taken);
      yield;
      continue;
    }
    const e = r.enemy;
    ids.set(e.id, file);
    const at = new At(file);
    const need = (f: string, where: At) => {
      if (!files.exists(f)) where.fail(`${f} is not in the campaign`);
    };
    if (e.mesh?.file) need(e.mesh.file, at.field("mesh").field("file"));
    if (e.mesh?.rig) need(e.mesh.rig, at.field("mesh").field("rig"));
    for (const [k, f] of Object.entries(e.sounds)) need(f, at.field("sounds").field(k));
    e.moves.forEach((m, i) =>
      m.steps.forEach((st, k) => {
        if (st.step === "spawn") need(st.mesh, at.field("moves").index(i).field("steps").index(k).field("spawn"));
      }),
    );
    if (e.bones) {
      need(e.bones, at.field("bones"));
      // (its clips' file read here too, a frame of its own at the runtime's start: what its moves and cues name in it)
      yield;
      checkClips(e, readBonesFile(e.bones, parsed(e.bones, read(e.bones))), at);
    }
    enemies.push(e);
    yield;
  }
  const encounters: Encounter[] = [];
  const encIds = new Map<string, string>();
  for (const file of assetFiles(files.list, dataDir(ENCOUNTERS), "encounter")) {
    const enc = readEncounterFile(file, parsed(file, read(file)));
    // (two encounters of one id would count their wins in one flag, `:won.<id>`: one won, the other never starts)
    const twin = encIds.get(enc.id);
    if (twin) new At(file).field("id").fail(`the id "${enc.id}" is ${twin}'s too`);
    encIds.set(enc.id, file);
    // (what an encounter asks of a sibling mod: an arena in one of the campaign's maps is the maps mod's to make, a
    // prize that is a tier of the campaign's the items mod's. Refused by name when that mod is not in the game; an
    // arena in a map of the game's and a prize of the game's own need no mod)
    if (campaignMap(enc.arena.map)) wants(new At(file).field("arena").field("map"), MODS.maps, `an arena in the campaign map "${enc.arena.map}" (one in a map of the game's own, KakarikoVillage, needs no maps mod)`);
    enc.gives.forEach((g, i) => {
      if (g.item && /^[a-z]/.test(g.item)) wants(new At(file).field("gives").index(i).field("item"), MODS.items, `the tier "${g.item}" (a prize of the game's own, Item_Heart, or rupees, needs no items mod)`);
    });
    if (items) checkPrizes(enc, items, new At(file));
    enc.waves.forEach((w, i) =>
      w.foes.forEach((f, k) => {
        const at = new At(file).field("waves").index(i).field("foes").index(k).field("enemy");
        const t = taken.find((x) => x.id === f.enemy);
        // (a taken enemy is the game's own, changed everywhere: a foe of it is the game's enemy by its name)
        if (t) at.fail(`"${f.enemy}" takes the game's ${t.takes}: name the game's enemy ("${t.takes}"), every one of which it changes`);
        if (!isGameEnemy(f.enemy) && !ids.has(f.enemy)) at.fail(`no enemy "${f.enemy}" in the enemies`);
      }),
    );
    encounters.push(enc);
    yield;
  }
  return { enemies, encounters, taken };
}

/** What a foe is spawned as: the game's enemy, or the campaign enemy's copy (`:<id>`, made by the content part). */
export const spawnType = (enemy: string): string => (isGameEnemy(enemy) ? enemy : `:${gameId(enemy)}`);

/** The campaign flag that counts an encounter's wins. */
export const wonFlag = (enc: Encounter): string => `:won.${enc.id}`;
