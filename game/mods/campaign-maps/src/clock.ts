// The campaign's day at the player's speed (the setting "Time speed", mod.toml): the game's clock runs at its own pace
// (a 12-minute day where it runs), and every half second of play the hour is set on by (speed - 1) times what the game's
// own clock went on meanwhile (game.setTime, the game's own set). So the clock stands where the game's stands (a
// village, a dungeon, a menu, a pause, a load, a scene) at any speed, and what follows the hour (the NPCs' days, the sky,
// the maps' light and lamps) follows it as it is. A jump of the game's own (a song, a sleep, another mod's set) is
// taken as it is, never multiplied. Midnight is the game's own: a set never crosses it (stopped just short going on,
// at it going back), so the game turns its day itself.

import { has } from "longshot";
import { setTime, state as gameState, update } from "longshot/game";
import settings from "longshot/settings";
import * as log from "longshot/log";

/** The setting's choices (mod.toml's options, in order: "0.5x", "1x", "2x", "4x"), as multipliers of the game's pace. */
export const SPEEDS: readonly number[] = [0.5, 1, 2, 4];
/** The setting's id (mod.toml). */
export const SPEED_SETTING = "time_speed";
/** Seconds of play between two sets. */
export const EVERY = 0.5;
/** The most the game's own clock goes on in one frame that is still its pace: more is a jump of its own. */
const JUMP = 0.25;
const SECOND = 1 / 3600;

/** The hours from `a` on to `b` round the clock: negative when `b` is a little behind `a`. */
export function hoursBetween(a: number, b: number): number {
  let d = b - a;
  if (d > 12) d -= 24;
  if (d < -12) d += 24;
  return d;
}

/** What the driver keeps between frames. */
export type Drive = {
  /** The hour last read; null out of play. */
  last: number | null;
  /** The hour last set, read back from the next frame on; null when none is pending. */
  set: number | null;
  /** The game's own going on since the last set (hours). */
  own: number;
  /** Seconds of play since the last set. */
  age: number;
};

export function newDrive(): Drive {
  return { last: null, set: null, own: 0, age: 0 };
}

/** One frame: the game's own going on counted; every EVERY s of play, the hour to set (null: none). `now` the hour
 *  read (null: none), `playing` whether the game is in play, `dt` the frame's seconds, `speed` the multiplier. */
export function tick(d: Drive, now: number | null, playing: boolean, dt: number, speed: number): number | null {
  if (!playing || now === null) {
    d.last = null;
    d.set = null;
    d.own = 0;
    d.age = 0;
    return null;
  }
  const from = d.set ?? d.last;
  d.set = null;
  d.last = now;
  if (from === null) return null;
  const went = hoursBetween(from, now);
  if (went < 0 || went > JUMP) {
    // (a jump of the game's own, or a set of another's: taken as it is)
    d.own = 0;
    d.age = 0;
    return null;
  }
  if (speed === 1) {
    d.own = 0;
    d.age = 0;
    return null;
  }
  d.own += went;
  d.age += dt;
  if (d.age < EVERY) return null;
  const extra = (speed - 1) * d.own;
  d.own = 0;
  d.age = 0;
  if (Math.abs(extra) < SECOND) return null;
  // (midnight the game's own: going on, stopped a second short of it; going back, at it)
  const to = Math.min(24 - SECOND, Math.max(0, now + extra));
  if (Math.abs(to - now) < SECOND) return null;
  return to;
}

/** The multiplier the player chose: the setting is its option's index (1 for an unknown one). */
export function speedOf(choice: unknown): number {
  return typeof choice === "number" ? (SPEEDS[choice] ?? 1) : 1;
}

/** The clock driven at the player's speed from now on. On a Longshot without the game's set of the hour
 *  (`game.setTime`), the day goes at the game's own pace: said once, the setting does nothing. */
export function startClock(): void {
  if (!has("game.setTime")) {
    log.info("maps: this Longshot has no game.setTime: the day goes at the game's own pace (Time speed does nothing)");
    return;
  }
  const d = newDrive();
  let said = 1;
  update.on((e) => {
    const s = gameState();
    const speed = speedOf(settings.get(SPEED_SETTING));
    if (speed !== said) {
      log.info(`maps: the day at ${speed}x the game's pace`);
      said = speed;
    }
    const to = tick(d, s.timeOfDay ?? null, s.mode === "play" && !s.loading, e.dt, speed);
    if (to === null) return;
    if (setTime(to)) d.set = to;
  });
}
