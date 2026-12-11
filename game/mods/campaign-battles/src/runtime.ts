// The battles system's runtime: an encounter starts when Link walks into its arena (or from the debug page), its waves
// spawned one after the other (actors.spawn), each foe down when the game says it died or took it away. A campaign
// enemy is dressed: its mesh (one model, or a rig's parts played by its clips: animate.ts) drawn following it with the
// game's look hidden, its stats as rules (its hits on Link, Link's on it), its sounds (sounds.ts) and its own moves
// (moves.ts). Won when the last wave is down: what it sets and gives. Lost when Link falls or leaves the map.

import type { Actor } from "longshot";
import {
  animSlots,
  animation,
  clearPose,
  damaged,
  died,
  list,
  play,
  remove,
  removed,
  clearAnimationRules,
  setAnimationRules,
  setLife,
  setPose,
  setVisible,
  spawn,
} from "longshot/actors";
import { rumble } from "longshot/input";
import files from "longshot/files";
import gfx from "longshot/gfx";
import { mapLoading, state as gameState, update } from "longshot/game";
import * as log from "longshot/log";
import player from "longshot/player";
import { damageDealt, damageTaken } from "longshot/rules";

import { nextFrame } from "../vendor/@longshot/campaign-lib@0.1.0/dist/data/frames.js";
import { onGround } from "../vendor/@longshot/campaign-lib@0.1.0/dist/data/ground.js";
import type { Json } from "../vendor/@longshot/campaign-lib@0.1.0/dist/data/read.js";
import { parsed } from "../vendor/@longshot/campaign-lib@0.1.0/dist/data/read.js";
import type { Item } from "../vendor/@longshot/campaign-lib@0.1.0/dist/items/item.js";
import { placed, turnOf, turned } from "../vendor/@longshot/campaign-lib@0.1.0/dist/maps/places.js";
import { campaignMap, inMap } from "../vendor/@longshot/campaign-lib@0.1.0/dist/maps/names.js";
import { flagsReady, getFlag, setFlag } from "../vendor/@longshot/campaign-lib@0.1.0/dist/flags/client.js";
import { addRupees, giveItem } from "../vendor/@longshot/campaign-lib@0.1.0/dist/items/purse.js";
import {
  type Rigged,
  playClip,
  releaseRig,
  rigOn,
  stepRig,
} from "../vendor/@longshot/campaign-lib@0.1.0/dist/rigs/animate.js";
import { spawnType, wonFlag } from "../vendor/@longshot/campaign-lib@0.1.0/dist/battles/catalog.js";
import type { Encounter } from "../vendor/@longshot/campaign-lib@0.1.0/dist/battles/encounter.js";
import { type Enemy, type PosedBone, thrown } from "../vendor/@longshot/campaign-lib@0.1.0/dist/battles/enemy.js";
import { type Bones, readBonesFile } from "../vendor/@longshot/campaign-lib@0.1.0/dist/battles/bones.js";
import { type Bone, type Moves, type World, movesFor, moving, stepBones, stepMoves, stopMoves } from "./moves.ts";
import { type Rig, readRigFile } from "../vendor/@longshot/campaign-lib@0.1.0/dist/rigs/rig.js";
import { loadSounds, soundAt, soundOn } from "./sounds.ts";

type Model = Awaited<ReturnType<typeof gfx.model>>;
type Off = { off?(): void; remove?(): unknown; release?(): void };
type V = { x: number; y: number; z: number };

export type Outcome = { readonly won: boolean; readonly why: string };

/** A campaign enemy's dressing on one foe. */
type Dressed = {
  readonly enemy: Enemy;
  shape: Off | null;
  rigged: Rigged | null;
  readonly moves: Moves | null;
  /** Seconds its death clip is still shown once it fell; null while it stands. */
  dying: number | null;
};

type Battle = {
  readonly enc: Encounter;
  wave: number;
  /** The foes still standing (the wave's count). */
  readonly keys: Set<string>;
  /** The asks still out for foes of this wave (the wave being spawned, each foe being made again): it is not down
   *  while one is (a count: two foes made again at once are two asks, the first answered leaves the other out). */
  spawning: number;
  readonly undo: Off[];
  /** The game types whose stats are rules already (dress): a rule is on a type, and the rules of one hit multiply, so
   *  two foes of a type, or one made again, are ruled once. */
  readonly ruled: Set<string>;
  readonly dressed: Map<string, Dressed>;
  readonly bones: Bone[];
  /** Foes whose game look is still to hide (its model comes a few frames after the spawn): frames left to try. */
  readonly toHide: Map<string, number>;
  /** Each foe standing as last seen (its type, place, facing, life, the campaign's enemy it is): one the game takes away
   *  alive is made again from it. */
  readonly seen: Map<string, Seen>;
  /** The foes that died (the game's `died`): taken away after, they are down. */
  readonly fallen: Set<string>;
  /** Foes made again, their life still to set once the game lists them. */
  readonly lifeToSet: Map<string, number>;
  /** What each foe was spawned as (the name `spawn` took: an actor's listed `type` is its life's name, not always
   *  that): one made again is spawned by it. */
  readonly madeAs: Map<string, string>;
};

/** `type` is what it was spawned as (the game's actor file, or the campaign's copy `:<GameId>`): what makes another. */
type Seen = {
  readonly type: string;
  readonly at: V;
  readonly yaw: number;
  readonly life: number | null;
  readonly enemy: string | null;
};

let battle: Battle | null = null;
/** Fallen foes whose death clip still plays after their battle ended (the last one's, as a win ends it at once). */
const lingering = new Map<string, Dressed>();
let last: Outcome | null = null;
const models = new Map<string, Model>();
const rigs = new Map<string, Rig>();

export const current = (): { id: string; wave: number; waves: number; left: number } | null =>
  battle && { id: battle.enc.id, wave: battle.wave + 1, waves: battle.enc.waves.length, left: battle.keys.size };
export const lastOutcome = (): Outcome | null => last;
export const wins = (enc: Encounter): number => getFlag(wonFlag(enc));

/** Why the encounter cannot start now, null when it can. */
export function cannotStart(enc: Encounter): string | null {
  if (battle) return `${battle.enc.id} is on`;
  // (the playthrough's flags not read yet, the first frames and after a load: what they hold is no playthrough's, or the
  //  one before's, and an encounter won in this one would start again over them)
  if (!flagsReady()) return "the playthrough's flags are not read yet";
  const missing = enc.requires.filter((f) => getFlag(f) === 0);
  if (missing.length) return `needs ${missing.join(", ")}`;
  if (!player.state()) return "Link is not in play";
  // (its foes are made at its arena's place: in another map that is a place of that map)
  if (!inMap(gameState().map, enc.arena.map)) return `Link is not in ${enc.arena.map}`;
  return null;
}

async function model(file: string, who: string): Promise<void> {
  if (models.has(file)) return;
  try {
    models.set(file, await gfx.model(file));
  } catch (err) {
    log.error(`${who}: ${file} could not be read: ${String(err)}`);
  }
}

/** The enemies' body clips by file (`bones.json`), once read. */
const bonesOf = new Map<string, Bones>();

/** The encounter that just ended (won, or lost when Link fell): none starts in its arena again until he is out of it
 *  (lying in it, or up again in it, it started and ended again every frame; a trial won, it started again at once). */
let endedIn: Encounter | null = null;

/** The campaign enemies' meshes, rigs and sounds read (off the game's thread), once. */
export async function loadAssets(enemies: readonly Enemy[]): Promise<void> {
  loadSounds(enemies);
  await nextFrame();
  for (const e of enemies) {
    if (e.mesh?.file) await model(e.mesh.file, e.id);
    if (e.mesh?.rig && !rigs.has(e.mesh.rig)) {
      try {
        // (the parse and the check each in a frame of their own: a rig is thousands of numbers)
        const raw = parsed(e.mesh.rig, await files.text(e.mesh.rig));
        await nextFrame();
        const rig = readRigFile(e.mesh.rig, raw);
        await nextFrame();
        rigs.set(e.mesh.rig, rig);
        for (const p of rig.parts) await model(p.file, e.id);
      } catch (err) {
        log.error(`${e.id}: its rig ${e.mesh.rig} could not be read: ${String(err)}`);
      }
    }
    for (const f of thrown(e)) await model(f, e.id);
    if (e.bones && !bonesOf.has(e.bones)) {
      try {
        bonesOf.set(e.bones, readBonesFile(e.bones, parsed(e.bones, await files.text(e.bones))));
      } catch (err) {
        log.error(`${e.id}: its bones ${e.bones} could not be read: ${String(err)}`);
      }
    }
  }
}

function release(o: Off): void {
  if (o.release) o.release();
  else if (o.remove) o.remove();
  else o.off?.();
}

function undress(d: Dressed): void {
  if (d.shape) release(d.shape);
  d.shape = null;
  if (d.rigged) releaseRig(d.rigged);
  d.rigged = null;
  if (d.moves) stopMoves(d.moves);
}

function end(campaign: readonly Item[], won: boolean, why: string): void {
  const b = battle;
  if (!b) return;
  battle = null;
  ruleWalkers([]);
  endedIn = b.enc;
  for (const u of b.undo) release(u);
  for (const [key, d] of b.dressed) {
    if (d.dying !== null && d.dying > 0 && d.rigged) lingering.set(key, d);
    else undress(d);
  }
  for (const bone of b.bones) bone.shape.release();
  for (const k of b.keys) remove(k);
  if (won) {
    setFlag(wonFlag(b.enc), wins(b.enc) + 1);
    for (const f of b.enc.sets) setFlag(f, 1);
    for (const g of b.enc.gives) {
      if (g.item) giveItem(campaign, g.item, g.count);
      if (g.rupees) addRupees(g.rupees);
    }
  }
  last = { won, why };
  log.info(`${b.enc.id}: ${won ? "won" : "lost"} (${why})`);
}

/** A campaign enemy's look, stats, sounds and moves put on its spawned actor. */
function dress(b: Battle, key: string, e: Enemy): void {
  const a = list({ key })[0];
  if (!a) return;
  const d: Dressed = {
    enemy: e,
    shape: null,
    rigged: null,
    moves: e.moves.length || e.walk ? movesFor(e) : null,
    dying: null,
  };
  const mesh = e.mesh;
  if (mesh?.file && models.has(mesh.file)) {
    const [x, y, z] = mesh.offset;
    const shape = gfx.world.model(models.get(mesh.file)!, { x, y, z }, { scale: mesh.scale, yaw: mesh.yaw });
    shape.follow(a.actor);
    d.shape = shape;
  } else if (mesh?.rig && rigs.has(mesh.rig)) d.rigged = rigOn(a.actor, rigs.get(mesh.rig)!, mesh, models);
  if (mesh && (d.shape || d.rigged) && mesh.hideBase && !setVisible(a.actor, false)) b.toHide.set(key, 120);
  b.dressed.set(key, d);
  // (its stats as rules on its type: the game's life writes know the type, not the copy; once a type in a battle, as
  //  the rules of a hit multiply: a second foe of the type, or this one made again, has them already)
  if (b.ruled.has(a.type)) return;
  b.ruled.add(a.type);
  // (its attack on the game's own blows of its type, which the game marks as another's; its moves' hits, actors.damage's,
  //  marked the player's, are scaled where they are dealt: stepDressed's hurt)
  if (e.stats.attack !== 1)
    b.undo.push(damageTaken.add({ scale: e.stats.attack, where: { sourceKind: "other", source: { owner: a.type } } }));
  if (e.stats.guard !== 1) b.undo.push(damageDealt.add({ scale: e.stats.guard, where: { target: a.type } }));
  // (an own enemy's carrier fights only through the campaign's moves: its own blows, which the game marks as not the
  //  player's, do nothing; the moves' hits, actors.damage's, the game marks as the player's)
  if (e.own)
    b.undo.push(damageTaken.add({ scale: 0, last: true, where: { sourceKind: "other", source: { owner: a.type } } }));
}

/** An arena's point in the game: a campaign map's is its scene's, lifted and placed as the map is (`cinder-hall`); a game map's
 *  as written. */
const arenaAt = (enc: Encounter): readonly [number, number, number] =>
  campaignMap(enc.arena.map) ? placed(enc.arena.map, enc.arena.at) : enc.arena.at;

function startWave(campaign: readonly Item[], b: Battle, enemies: readonly Enemy[]): void {
  const w = b.enc.waves[b.wave];
  const [ox, oy, oz] = arenaAt(b.enc);
  // (a campaign map turned in its group of joined maps: the foes' places from the arena's point, and their facings,
  //  turned with it, as everything of that map is)
  const turn = campaignMap(b.enc.arena.map) ? turnOf(b.enc.arena.map) : 0;
  b.spawning++;
  Promise.all(
    w.foes.map(async (f) => {
      const [fx, fy, fz] = turned(f.at, turn);
      // (on the ground the navmesh has there: an arena's offsets are the data's, its ground the map's)
      const position = await onGround({ x: ox + fx, y: oy + fy, z: oz + fz });
      const type = spawnType(f.enemy);
      // (a foe the game refuses at the ask, the mod's limit of spawns or a co-op room, is one it made none of: the
      //  others of the wave are still the battle's, to count and to take away at its end)
      const key = await spawn({ type, position, rotation: { yaw: f.yaw + turn } }).catch((err: unknown) => {
        log.error(`${b.enc.id}: ${f.enemy} could not be spawned: ${String(err)}`);
        return null;
      });
      if (!key) return false;
      if (battle !== b) {
        remove(key);
        return false;
      }
      // (the battle's from the moment it is made, not once the whole wave is: one that falls, or that the game takes
      //  away, while another of its wave is still being made is counted then, where a key added later would never be)
      b.keys.add(key);
      b.madeAs.set(key, type);
      const e = enemies.find((x) => x.id === f.enemy);
      if (e) dress(b, key, e);
      return true;
    }),
  )
    .then((made) => {
      if (battle !== b) return;
      b.spawning--;
      if (!made.some((m) => m)) return end(campaign, false, "the game made none of a wave's foes");
      // (every foe of it down already, while the last was being made)
      waveDown(campaign, b, enemies);
    })
    .catch((err: unknown) => {
      log.error(`${b.enc.id}: a wave could not be spawned: ${String(err)}`);
      if (battle === b) end(campaign, false, "a wave could not be spawned");
    });
}

/** A foe the game took away alive (its own AI's doing: not a fall): made again where it was last seen, with the life it
 *  had and its dressing; the wave waits for it. Gone for good only if the game makes none. */
function again(campaign: readonly Item[], b: Battle, key: string, last: Seen, enemies: readonly Enemy[]): void {
  b.keys.delete(key);
  b.seen.delete(key);
  b.spawning++;
  log.warn(
    `${b.enc.id}: ${last.enemy ?? last.type} taken away by the game with its life left (${last.life ?? "?"}): made again where it was`,
  );
  b.madeAs.delete(key);
  spawn({ type: last.type, position: last.at, rotation: { yaw: last.yaw } })
    .then((k) => {
      if (battle !== b) {
        if (k) remove(k);
        return;
      }
      b.spawning--;
      if (!k) {
        log.error(`${b.enc.id}: the game did not make ${last.type} again: counted down`);
        b.keys.add(key);
        return down(campaign, key, enemies);
      }
      b.keys.add(k);
      b.madeAs.set(k, last.type);
      if (last.life !== null) b.lifeToSet.set(k, last.life);
      const e = last.enemy ? enemies.find((x) => x.id === last.enemy) : undefined;
      if (e) dress(b, k, e);
    })
    .catch((err: unknown) => {
      log.error(`${b.enc.id}: a foe could not be made again: ${String(err)}`);
      if (battle === b) {
        b.spawning--;
        b.keys.add(key);
        down(campaign, key, enemies);
      }
    });
}

/** A foe down (fallen or taken away): the wave counts it; the next wave, or the win, when it was the last. */
function down(campaign: readonly Item[], key: string, enemies: readonly Enemy[]): void {
  const b = battle;
  if (!b || !b.keys.delete(key)) return;
  b.toHide.delete(key);
  waveDown(campaign, b, enemies);
}

/** The wave is down once none of its foes stands and none is being made: the next wave, or the win after the last. */
function waveDown(campaign: readonly Item[], b: Battle, enemies: readonly Enemy[]): void {
  if (b.keys.size > 0 || b.spawning > 0) return;
  b.wave++;
  if (b.wave >= b.enc.waves.length) end(campaign, true, `all ${b.enc.waves.length} waves down`);
  else startWave(campaign, b, enemies);
}

/** A foe fell: a rigged one plays its death clip (shown until the game takes the body away, or the clip's end and a
 *  second); another plays its `death` sound. */
function fell(key: string): void {
  const d = battle?.dressed.get(key);
  if (!d || d.dying !== null) return;
  if (d.moves) stopMoves(d.moves);
  const a = list({ key })[0];
  // (a move's pose let go: it falls in the game's own animation)
  if (a && (d.enemy.bones || d.enemy.moves.some((m) => m.steps.some((x) => x.step === "pose")))) {
    try {
      clearPose(a.actor);
    } catch {
      // (gone already)
    }
  }
  if (d.rigged) {
    playClip(d.rigged, "death");
    d.dying = (d.rigged.rig.clips.death?.length ?? 0) + 1;
  } else {
    d.dying = 0;
    if (a) soundOn(d.enemy, "death", a.actor);
  }
}

function hit(key: string): void {
  const d = battle?.dressed.get(key);
  if (!d || d.dying !== null) return;
  if (d.rigged) {
    if (!(d.moves && moving(d.moves))) playClip(d.rigged, "hit");
  } else {
    const a = list({ key })[0];
    if (a) soundOn(d.enemy, "hurt", a.actor);
  }
}

/** The controller rumbled by a foe's blow (a move's impact). */
function shake(strength: number, seconds: number): void {
  try {
    rumble({ strength, seconds });
  } catch (e) {
    log.warn(`battles: a rumble: ${String(e)}`);
  }
}

/** Link hit by a foe's move: through the game's own damage path (actors.damage on him, as from the foe), so his
 *  defense, Heart protection, the damage rules and his invulnerability after a hit hold as for the game's own hits. */
function hurtLink(damage: number, from: Actor): void {
  const link = list({ type: "Player", limit: 1 })[0];
  if (!link || (link.life ?? 0) <= 0) return;
  try {
    if (!link.actor.damage(damage, from)) log.warn(`battles: a hit of ${damage} on Link was not taken (the foe gone?)`);
  } catch (e) {
    log.warn(`battles: a hit on Link: ${String(e)}`);
  }
}

/** Link's body states while his shield is up: the game raises it while he targets (ZL), its lock-on states
 *  (`LockOnWait`, `LockOnMove...`: seen in a run, 2026-12-04; there is no guard button of its own). */
export const GUARD = /^LockOn/;
/** The game's shields, as the actor Link wears while one is equipped (`Weapon_Shield_Deku`). */
export const SHIELD = /^Weapon_Shield_/;
/** How near Link his worn shield's actor is (metres). */
const WORN = 1.5;
/** How far off Link's facing a blow may come from and still meet his shield, degrees either side. */
export const SHIELD_ARC = 70;

/** Whether Link's shield is up (a shield equipped, his body in a lock-on state) and turned toward `from`. */
function linkBlocks(from: V): boolean {
  // (the game has one Player; the fake game's tests may give a second for his facing: each read where it is)
  const all = list({ type: "Player", limit: 4 });
  const link = all.find((a) => a.rotation && a.position);
  if (!link?.position || !link.rotation) return false;
  const guarding = all.some((a) => {
    try {
      const state = animation(a.actor)?.[animSlots.body]?.name;
      return !!state && GUARD.test(state);
    } catch {
      return false;
    }
  });
  if (!guarding) return false;
  // (a shield equipped: the game puts its actor on him; none, the lock-on is only a stance)
  const worn = list({ near: { position: link.position, within: WORN }, limit: 32 }).some((a) => SHIELD.test(a.file));
  if (!worn) return false;
  const to = (Math.atan2(from.x - link.position.x, from.z - link.position.z) * 180) / Math.PI;
  const off = Math.abs(((to - link.rotation.yaw + 540) % 360) - 180);
  return off <= SHIELD_ARC;
}

/** A game animation state played on a foe's body (a walk's `state`); a name its graph lacks is said once. */
const unplayable = new Set<string>();
function tryPlay(body: Actor, state: string, who: string): void {
  try {
    play(body, animSlots.body, state);
  } catch (e) {
    if (!unplayable.has(`${who}/${state}`)) log.warn(`battles: ${who} cannot play ${state}: ${String(e)}`);
    unplayable.add(`${who}/${state}`);
  }
}

/** A foe's guard up (a move's `guard` step): Link's hits on its type do nothing until the returned function lets it
 *  down (or the battle ends). */
function guardUp(type: string): (() => void) | null {
  const b = battle;
  if (!b) return null;
  const rule = damageDealt.add({ scale: 0, last: true, where: { target: type } }) as Off;
  b.undo.push(rule);
  let up = true;
  return () => {
    if (!up) return;
    up = false;
    try {
      release(rule);
    } catch {
      // (let go already: the battle's end lets all its rules go)
    }
    const i = b.undo.indexOf(rule);
    if (i >= 0) b.undo.splice(i, 1);
  };
}

/** The foes the campaign walks in their walk's game state now: the game's own plays of their bodies cancelled (its AI
 *  would play its standing state over the walk at each update), the mod's whole list set again at each change. */
let walkersRuled = "";
function ruleWalkers(keys: readonly string[]): void {
  const now = [...keys].sort().slice(0, 16).join(",");
  if (now === walkersRuled) return;
  walkersRuled = now;
  try {
    if (now) setAnimationRules(now.split(",").map((key) => ({ key, slot: animSlots.body, cancel: true })));
    else clearAnimationRules();
  } catch (e) {
    log.warn(`battles: walkers' bodies not held: ${String(e)}`);
  }
}

/** Each dressed foe's frame: its rig posed, its moves run (while a battle stands), its death clip counted down. */
function stepDressed(dressed: Map<string, Dressed>, dt: number, link: V | null, bones: Bone[] | null): void {
  const walkers: string[] = [];
  for (const [key, d] of dressed) {
    const a = list({ key })[0];
    if (!a) continue;
    const sound = (name: string, at: V | null) => (at ? soundAt(d.enemy, name, at) : soundOn(d.enemy, name, a.actor));
    // (a walking enemy's speed is the campaign's: the game's is of the place it is held to)
    const speed = d.enemy.walk && d.moves ? d.moves.walking : (a.speed ?? null);
    if (d.rigged) stepRig(d.rigged, dt, { speed, behaviour: a.behaviour ?? null }, (name) => sound(name, null));
    if (bones && d.moves && d.dying === null && a.position) {
      const rigged = d.rigged;
      const body = a.actor;
      const pose = (bones: readonly PosedBone[]) => {
        try {
          if (bones.length)
            setPose(
              body,
              bones.map((b) => ({ bone: b.bone, rotation: b.turn, mode: "add" as const })),
            );
          else clearPose(body);
        } catch (e) {
          log.warn(`battles: ${d.enemy.id}'s pose: ${String(e)}`);
        }
      };
      const clips = d.enemy.bones ? bonesOf.get(d.enemy.bones) : undefined;
      // (its moves' hits times its attack: actors.damage's hits are marked the player's, never its type's rule's)
      const hurt = (n: number, from: Actor) => hurtLink(Math.max(0, Math.round(n * d.enemy.stats.attack)), from);
      const w: World = {
        link,
        hurt,
        blocks: linkBlocks,
        sound,
        models,
        pose,
        rumble: shake,
        state: () => animation(body)?.[animSlots.body]?.name ?? null,
        animate: (n: string) => void tryPlay(body, n, d.enemy.id),
        behaviour: () => a.behaviour ?? null,
        guard: () => guardUp(a.type),
        ...(clips ? { bones: clips } : {}),
        ...(rigged ? { clip: (n: string) => rigged.rig.clips[n] && playClip(rigged, n) } : {}),
      };
      stepMoves(d.enemy, d.moves, { actor: a.actor, position: a.position }, dt, w, bones);
      if (d.moves.walking > 0 && d.enemy.walk?.state) walkers.push(key);
    }
    if (d.dying !== null) {
      d.dying -= dt;
      if (d.dying <= 0) {
        undress(d);
        dressed.delete(key);
      }
    }
  }
  if (bones) ruleWalkers(walkers);
}

/** One frame of the battle's foes: their looks hidden, their rigs posed, their moves run, the bones flown. */
function step(b: Battle, dt: number, link: V | null): void {
  for (const key of b.keys) {
    const a = list({ key })[0];
    if (!a?.position) continue;
    const life = b.lifeToSet.get(key);
    if (life !== undefined && setLife(a.actor, life)) b.lifeToSet.delete(key);
    b.seen.set(key, {
      type: b.madeAs.get(key) ?? (a.file || a.type),
      at: { ...a.position },
      yaw: a.rotation?.yaw ?? 0,
      life: a.life ?? null,
      enemy: b.dressed.get(key)?.enemy.id ?? null,
    });
  }
  for (const [key, n] of b.toHide) {
    const a = list({ key })[0];
    if (a && setVisible(a.actor, false)) b.toHide.delete(key);
    else if (n <= 1) {
      b.toHide.delete(key);
      log.warn(`${b.enc.id}: a foe's game look could not be hidden under its mesh`);
    } else b.toHide.set(key, n - 1);
  }
  stepDressed(b.dressed, dt, link, b.bones);
  if (b.bones.length) {
    const w: World = { link, hurt: hurtLink, blocks: linkBlocks, sound: () => {}, models };
    stepBones(b.bones, dt, w, (at) => {
      const thrower = [...b.dressed.values()].find((d) => d.enemy.sounds["bone-hit"]);
      if (thrower) soundAt(thrower.enemy, "bone-hit", at);
    });
  }
}

/** An encounter started now (its arena's point is where the foes are measured from). */
export function startEncounter(campaign: readonly Item[], enc: Encounter, enemies: readonly Enemy[]): string | null {
  const why = cannotStart(enc);
  if (why) return why;
  const b: Battle = {
    enc,
    wave: 0,
    keys: new Set(),
    spawning: 0,
    undo: [],
    ruled: new Set(),
    dressed: new Map(),
    bones: [],
    toHide: new Map(),
    seen: new Map(),
    fallen: new Set(),
    lifeToSet: new Map(),
    madeAs: new Map(),
  };
  battle = b;
  log.info(`${enc.id}: the battle starts`);
  startWave(campaign, b, enemies);
  return null;
}

export function stopEncounter(campaign: readonly Item[]): void {
  end(campaign, false, "stopped");
}

/** The system's runtime: arenas watched, foes' ends heard, a fall or a map change ending the battle. */
export function startBattles(
  campaign: readonly Item[],
  encounters: readonly Encounter[],
  enemies: readonly Enemy[],
): void {
  died.on((e) => {
    battle?.fallen.add(e.key);
    fell(e.key);
    down(campaign, e.key, enemies);
  });
  damaged.on((e) => hit(e.key));
  removed.on((e) => {
    const gone = lingering.get(e.key);
    if (gone) {
      undress(gone);
      lingering.delete(e.key);
    }
    const d = battle?.dressed.get(e.key);
    if (d) {
      undress(d);
      battle?.dressed.delete(e.key);
    }
    // (taken away by the game with its life left, never fallen: not down, made again where it was)
    const b = battle;
    const last = b?.seen.get(e.key);
    if (b && b.keys.has(e.key) && !b.fallen.has(e.key) && last && (last.life ?? 1) > 0)
      return again(campaign, b, e.key, last, enemies);
    down(campaign, e.key, enemies);
  });
  mapLoading.on(() => {
    end(campaign, false, "Link left the map");
    for (const d of lingering.values()) undress(d);
    lingering.clear();
    // (a map loading, the one left or this one again after a fall or a load, has taken Link out of the arena: where he
    //  arrives, the encounter may start as it would in a game just started)
    endedIn = null;
  });
  update.on((f) => {
    const s = player.state();
    if (lingering.size) stepDressed(lingering, f.dt, null, null);
    if (battle) {
      if (s?.life === 0) {
        return end(campaign, false, "Link fell");
      }
      step(battle, f.dt, s?.position ?? null);
      return;
    }
    const at = s?.position;
    if (!at || s?.life === 0) return;
    const map = gameState().map;
    const within = (enc: Encounter): boolean => {
      const [x, y, z] = arenaAt(enc);
      return (at.x - x) ** 2 + (at.y - y) ** 2 + (at.z - z) ** 2 <= enc.arena.radius ** 2;
    };
    if (endedIn) {
      if (inMap(map, endedIn.arena.map) && within(endedIn)) return;
      endedIn = null;
    }
    for (const enc of encounters) {
      if (!inMap(map, enc.arena.map) || (wins(enc) > 0 && !enc.repeat)) continue;
      const inside = within(enc);
      if (inside && cannotStart(enc) === null) {
        log.info(`${enc.id}: Link walked into its arena (${at.x.toFixed(1)}, ${at.y.toFixed(1)}, ${at.z.toFixed(1)})`);
        startEncounter(campaign, enc, enemies);
        return;
      }
    }
  });
}
