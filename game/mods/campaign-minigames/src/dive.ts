// The dive game's runtime: a round paid for, its targets set out (actors.spawn), each one Link picks up counted (the
// game removes it: actors.removed), won when none is left before the clock runs out, lost when it does or Link leaves
// the map. A win gives the prize of that win's count, kept in the save: handed to its host's talk when the host tells
// it (`award`: the host speaks to Link at once and gives it in the game's item-get), else given at once. With a `throw`, the host throws them out first:
// the camera on the pool and the controller the campaign's meanwhile, each target spawned at the host's hands and given
// the velocity that flies it to its place (the game's physics flies it, and sinks it in the water), the clock started
// once they are all out and down. With a `music`, it plays in the map's music's place from the clock's start to the
// round's end (the maps submod plays it: its export `music`), as the game's own minigames play theirs.

import type { Actor } from "longshot";
import { animSlots, info, list, play, remove, removed, setVelocity, spawn } from "longshot/actors";
import camera from "longshot/camera";
import { mapLoading, state as gameState, update } from "longshot/game";
import { pad } from "longshot/input";
import * as log from "longshot/log";
import player from "longshot/player";

import { originOf } from "../vendor/@longshot/campaign-lib@0.1.0/dist/maps/places.js";
import { addRupees, giveItem } from "../vendor/@longshot/campaign-lib@0.1.0/dist/items/purse.js";
import { getFlag, setFlag } from "../vendor/@longshot/campaign-lib@0.1.0/dist/flags/client.js";
import type { Item } from "../vendor/@longshot/campaign-lib@0.1.0/dist/items/item.js";
import { prizeIndex, winsFlag } from "../vendor/@longshot/campaign-lib@0.1.0/dist/minigames/catalog.js";
import type { Minigame, Prize } from "../vendor/@longshot/campaign-lib@0.1.0/dist/minigames/minigame.js";

/** The game's fall, metres a second each second, as a thrown target flies (measured in a run, 2026-12-04: rupees
 *  thrown for 9.8 landed at 0.73 of their way, every one: about 15). */
export const GRAVITY = 15;
/** Where a thrown target leaves the host: this high over its feet (metres), this far toward where it goes. */
const HAND_UP = 1.3;
const HAND_OUT = 0.5;
/** Seconds after the last throw lands before the clock starts: the targets sinking. */
const SINK = 1.4;

/** How much of its way along the ground a thrown target makes for the velocity that should take it all of it (the
 *  air and the water slowing it: measured in a run, 2026-12-04, with GRAVITY 15: 0.82 to 0.84 of it, every one). */
export const CARRY = 0.83;

/** The velocity that flies a thing from `a` to `b` in `t` seconds under GRAVITY (along the ground, CARRY made up). */
export function throwVelocity(
  a: { x: number; y: number; z: number },
  b: { x: number; y: number; z: number },
  t: number,
): { x: number; y: number; z: number } {
  return { x: (b.x - a.x) / t / CARRY, y: (b.y - a.y + 0.5 * GRAVITY * t * t) / t, z: (b.z - a.z) / t / CARRY };
}

export type DiveHooks = {
  /** The host's actor where Link is, if it is there. */
  readonly host?: () => Actor | undefined;
  /** A music in the map's music's place (the round's), null for the map's own again: the maps submod's `music`. */
  readonly music?: (file: string | null) => void;
  /** A sound played once (the round's win or lose). */
  readonly sound?: (file: string) => void;
  /** A win's prize handed on (its number among the game's `prizes`, from 1): `true` when its host's talk gives it (the
   *  host speaks to Link at once and its talk gives it in the game's item-get: the dialogs submod's `when.won`), `false`
   *  to have it given here, put in the pouch and the purse at once. Left out: given here. */
  readonly award?: (game: Minigame, n: number, prize: Prize) => boolean;
};

export type Outcome = { readonly won: boolean; readonly prize: Prize | null; readonly why: string };

type Round = {
  readonly game: Minigame;
  readonly keys: Set<string>;
  total: number;
  secondsLeft: number;
  /** Targets still being set out: the clock waits, and no win until they all are. */
  spawning: boolean;
  /** What the game took away while the targets were still being set out (a thrown one picked up or gone before the
   *  last is down): counted as picked up once they all are, never waited for. */
  readonly gone: Set<string>;
  readonly subs: { off(): void }[];
  readonly done: (o: Outcome) => void;
  /** The round's music started (at the clock's start): stopped at its end. */
  playing: boolean;
  readonly music?: (file: string | null) => void;
  readonly sound?: (file: string) => void;
  readonly award?: (game: Minigame, n: number, prize: Prize) => boolean;
};

let round: Round | null = null;
let last: Outcome | null = null;

/** The round being played: what is left and how long; null between rounds. */
export function current(): { id: string; left: number; total: number; secondsLeft: number } | null {
  // (while they are being set out none is the round's yet: every one is still to pick up, not picked up already)
  return (
    round && {
      id: round.game.id,
      left: round.spawning ? round.total : round.keys.size,
      total: round.total,
      secondsLeft: Math.max(0, round.secondsLeft),
    }
  );
}

/** How the last round ended. */
export const lastOutcome = (): Outcome | null => last;

/** How many times the game was won in this playthrough. */
export const wins = (game: Minigame): number => getFlag(winsFlag(game));

/** The prize the next win gives. */
export const nextPrize = (game: Minigame): Prize => game.prizes[prizeIndex(game, wins(game)) - 1];

/** Why a round cannot start now, `null` when it can. */
export function cannotStart(game: Minigame): string | null {
  if (round) return round.game.id === game.id ? "a round is on" : `${round.game.id} is being played`;
  const missing = game.requires.filter((f) => getFlag(f) === 0);
  if (missing.length) return `needs ${missing.join(", ")}`;
  const s = player.state();
  if (!s || s.rupees === null) return "Link is not in play";
  if (s.rupees < game.fee) return `${game.fee} rupees (has ${s.rupees})`;
  if (game.origin === "player" && !s.position) return "this game build does not tell where Link is";
  return null;
}

function end(won: boolean, why: string, campaign: readonly Item[]): void {
  const r = round;
  if (!r) return;
  round = null;
  for (const s of r.subs) s.off();
  for (const k of r.keys) remove(k);
  if (r.playing) r.music?.(null);
  // (a stopped round, Link gone or the game out of play, is lost too: the lose sound with it)
  const heard = won ? r.game.win : r.game.lose;
  if (heard) r.sound?.(heard);
  let prize: Prize | null = null;
  if (won) {
    // (the win counted first, kept with the playthrough: the prize of that number is given once, never again)
    const n = prizeIndex(r.game, wins(r.game));
    prize = r.game.prizes[n - 1];
    setFlag(winsFlag(r.game), wins(r.game) + 1);
    if (!r.award?.(r.game, n, prize)) {
      if (prize.item) giveItem(campaign, prize.item, prize.count);
      if (prize.rupees) addRupees(prize.rupees);
    }
  }
  last = { won, prize, why };
  log.info(`${r.game.id}: ${won ? "won" : "lost"} (${why})`);
  r.done(last);
}

/** A round started: the fee paid, the targets set out. Settles with how it ended, or throws why it could not start. */
export async function startDive(campaign: readonly Item[], game: Minigame, hooks: DiveHooks = {}): Promise<Outcome> {
  const why = cannotStart(game);
  if (why) throw new Error(why);
  const s = player.state()!;
  if (game.fee > 0 && !player.set({ rupees: s.rupees! - game.fee })) throw new Error("the game is not in play");
  // (a campaign map's origin is its scene's, wherever its group put it; a game map's its own)
  const m = game.map !== undefined ? originOf(game.map) : null;
  const o = game.origin === "player" ? s.position! : m ? { x: m[0], y: m[1], z: m[2] } : { x: 0, y: 0, z: 0 };
  const map = gameState().map;
  return new Promise<Outcome>((done) => {
    const r: Round = {
      game,
      keys: new Set(),
      total: game.targets.length,
      secondsLeft: game.time,
      spawning: true,
      gone: new Set(),
      subs: [],
      done,
      playing: false,
      music: hooks.music,
      sound: hooks.sound,
      award: hooks.award,
    };
    round = r;
    r.subs.push(
      update.on((f) => {
        if (r.spawning) return; // (the clock starts once they are out)
        // (the game's frames go on while its pause menu is open: the clock is of play, and stands still with the game)
        if (gameState().mode === "paused") return;
        r.secondsLeft -= f.dt;
        if (r.secondsLeft <= 0) end(false, "time ran out", campaign);
      }),
      mapLoading.on(() => end(false, "Link left the map", campaign)),
      removed.on((e) => {
        // (while they are being set out the keys are not the round's yet: what goes now is remembered)
        if (r.spawning) return void r.gone.add(e.key);
        if (!r.keys.delete(e.key)) return;
        if (gameState().map !== map) return end(false, "Link left the map", campaign);
        if (r.keys.size === 0) end(true, `all ${r.total} in ${(game.time - r.secondsLeft).toFixed(1)} s`, campaign);
      }),
    );
    const at = (t: { x: number; y: number; z: number }) => ({ x: o.x + t.x, y: o.y + t.y, z: o.z + t.z });
    const settle = (keys: (string | null)[]) => {
      const made = keys.filter((k): k is string => k !== null);
      if (round !== r) {
        for (const k of made) remove(k);
        return;
      }
      // (one the game took away while the others were still set out is picked up already: its end was told then, and
      //  would never be told again)
      for (const k of made) if (!r.gone.has(k)) r.keys.add(k);
      r.total = made.length;
      r.spawning = false;
      if (made.length === 0) {
        // (a round with nothing to pick up is no round: its fee back)
        if (game.fee > 0 && !addRupees(game.fee))
          log.warn(`${game.id}: its fee of ${game.fee} rupees could not be given back`);
        return end(false, "the game made none of its targets", campaign);
      }
      if (r.keys.size === 0) return end(true, `all ${r.total} as they were set out`, campaign);
      // (the clock starts: the round's music with it)
      if (game.music && r.music) {
        r.playing = true;
        r.music(game.music);
      }
    };
    const fail = (e: unknown) => {
      log.error(`${game.id}: its targets could not be set out: ${String(e)}`);
      if (round === r) end(false, "its targets could not be set out", campaign);
    };
    const host = game.throw ? hooks.host?.() : undefined;
    const from = host ? info(host)?.position : null;
    if (game.throw && host && from) {
      thrown(r, game, host, from, at).then(settle, fail);
      return;
    }
    // (all asked at once: the game makes each up to a second after its ask)
    Promise.all(game.targets.map((t) => spawn({ type: t.actor, position: at(t.at) }))).then(settle, fail);
  });
}

/** The targets thrown out by the host, one every `every` seconds, the camera on it all; settles with their keys once
 *  they are down (or the round is over). */
async function thrown(
  r: Round,
  game: Minigame,
  host: Actor,
  from: { x: number; y: number; z: number },
  at: (t: { x: number; y: number; z: number }) => { x: number; y: number; z: number },
): Promise<(string | null)[]> {
  const t = game.throw!;
  const view = camera.override({ blendSeconds: 0.8 });
  view.setPosition(at(t.eye));
  view.setTarget(at(t.look));
  const hold = pad.intercept((d) => d.cancel());
  const release = () => {
    try {
      view.release();
    } catch {
      // (taken back by the game already)
    }
    hold.off();
  };
  const wait = (seconds: number) =>
    new Promise<void>((done) => {
      let left = seconds;
      const sub = update.on((f) => {
        left -= f.dt;
        if (left > 0 && round === r) return;
        sub.off();
        done();
      });
    });
  const keys: Promise<string | null>[] = [];
  try {
    if (t.play) {
      try {
        play(host, animSlots.body, t.play);
      } catch (e) {
        log.warn(`${game.id}: its host has no state ${t.play}: ${String(e)}`);
      }
    }
    await wait(0.6);
    for (const target of game.targets) {
      if (round !== r) break;
      const to = at({ x: target.at.x, y: t.land ?? target.at.y, z: target.at.z });
      const d = Math.hypot(to.x - from.x, to.z - from.z) || 1;
      const hand = {
        x: from.x + ((to.x - from.x) / d) * HAND_OUT,
        y: from.y + HAND_UP,
        z: from.z + ((to.z - from.z) / d) * HAND_OUT,
      };
      const key = spawn({ type: target.actor, position: hand });
      keys.push(key);
      // (flown once the game lists it: a frame or a few after the spawn; its flight from where it is then)
      void key.then(async (k) => {
        for (let i = 0; k && i < 30; i++) {
          const a = list({ key: k })[0];
          const p = a?.position;
          if (a && p) {
            setVelocity(a.actor, throwVelocity(p, to, t.flight));
            return;
          }
          await wait(0);
        }
      });
      await wait(t.every);
    }
    const all = await Promise.all(keys);
    await wait(t.flight + SINK);
    return all;
  } finally {
    release();
    if (round !== r) for (const k of await Promise.all(keys)) if (k) remove(k);
  }
}

/** The round given up (the debug page, the host's "stop"). */
export function stopDive(campaign: readonly Item[]): void {
  end(false, "stopped", campaign);
}
