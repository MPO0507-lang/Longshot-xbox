// The battles system's catalog: data/enemies and data/encounters, read through the data API and checked together
// (each foe an enemy of the campaign's or the game's, each mesh a file of the campaign's).

import files from "../data/files.ts";

import { At, type Json, assetFiles, dataDir } from "../data/read.ts";
import { gameId } from "../items/catalog.ts";
import { type Encounter, readEncounterFile } from "./encounter.ts";
import { type Enemy, isGameEnemy, readEnemyFile } from "./enemy.ts";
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

type Battles = { enemies: Enemy[]; encounters: Encounter[] };

export function readBattles(read: (file: string) => string = files.textSync): Battles {
  return runAll(battlesRead(read));
}

/** `readBattles`, a frame between its files (the runtime's start). */
export function readBattlesSpread(read: (file: string) => string, pause: () => Promise<void>): Promise<Battles> {
  return runSpread(battlesRead(read), pause);
}

function* battlesRead(read: (file: string) => string): Generator<void, Battles> {
  const enemies: Enemy[] = [];
  const ids = new Map<string, string>();
  for (const file of assetFiles(files.list, dataDir(ENEMIES), "enemy")) {
    const e = readEnemyFile(file, JSON.parse(read(file)) as Json);
    const other = ids.get(e.id);
    if (other) new At(file).field("id").fail(`the id "${e.id}" is ${other}'s too`);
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
    if (e.bones) need(e.bones, at.field("bones"));
    enemies.push(e);
    yield;
  }
  const encounters: Encounter[] = [];
  for (const file of assetFiles(files.list, dataDir(ENCOUNTERS), "encounter")) {
    const enc = readEncounterFile(file, JSON.parse(read(file)) as Json);
    enc.waves.forEach((w, i) =>
      w.foes.forEach((f, k) => {
        if (!isGameEnemy(f.enemy) && !ids.has(f.enemy)) new At(file).field("waves").index(i).field("foes").index(k).field("enemy").fail(`no enemy "${f.enemy}" in the enemies`);
      }),
    );
    encounters.push(enc);
    yield;
  }
  return { enemies, encounters };
}

/** What a foe is spawned as: the game's enemy, or the campaign enemy's copy (`:<id>`, made by the content part). */
export const spawnType = (enemy: string): string => (isGameEnemy(enemy) ? enemy : `:${gameId(enemy)}`);

/** The campaign flag that counts an encounter's wins. */
export const wonFlag = (enc: Encounter): string => `:won.${enc.id}`;
