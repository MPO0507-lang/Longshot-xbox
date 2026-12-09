// A quest in the game's own quest log (the Threads of Time, the Flame of Hope in the campaign): the game's challenge.
// A challenge is a row of the game's Challenge table (`Work/Challenge/<name>...`: its kind, its steps), its texts
// (`ChallengeMsg/Info_<name>.msbt`: `Name`, each step's text and `<step>_NextAction` hint, `Complete`) and its
// progress, the game's Enum flag `Step_<name>`: `NotReady` (not in the log), `Ready`, its steps, `Complete`. The quest's
// progress (its steps done, kept with the playthrough) says which value it is; the game does not save this flag (a
// mod's flags are never saved), so the runtime sets it again after each load. Pure: content and runtime use it.

import { MODS } from "../data/mods.ts";
import { hash, word } from "../data/names.ts";
import type { Quest, Step } from "./quest.ts";

/** Its name in the game: the campaign's word and the quest's id. */
export const challengeName = (q: Quest): string => `${word(MODS.quests)}_${q.id.replace(/-/g, "_")}`;

/** Its progress flag in the game. */
export const challengeFlag = (q: Quest): string => `Step_${challengeName(q)}`;

/** A step's value and label in the game. */
export const stepValue = (s: Step): string => s.id.replace(/-/g, "_");

export const NOT_READY = "NotReady";
export const READY = "Ready";
export const COMPLETE = "Complete";

/** Whether the quest is in the game's quest log: each of its steps has its `log`. */
export const logged = (q: Quest): boolean => q.steps.every((s) => s.log !== undefined);

/** The flag's values, in the game's order. */
export const challengeValues = (q: Quest): string[] => [NOT_READY, READY, ...q.steps.map(stepValue), COMPLETE];

/** The value for `done` steps done: `Ready` before the first (what the game's challenge system gives a challenge as a
 *  game loads; `NotReady` from there leaves the next step's banner and entry out), the last step done after,
 *  complete at the end. */
export function challengeValue(q: Quest, done: number): string {
  if (done <= 0) return READY;
  if (done >= q.steps.length) return COMPLETE;
  return stepValue(q.steps[done - 1]);
}

/** What a quest's flag should be now: its value's name and hash. */
export function wanted(q: Quest, done: number): { value: string; hash: number } {
  const value = challengeValue(q, done);
  return { value, hash: hash(value) };
}

/** Whether a quest's flag at `now` (a value's hash) is behind `value`: the flag is set only then. A hash that is none
 *  of its values is behind. */
export function behind(q: Quest, now: unknown, value: string): boolean {
  const values = challengeValues(q);
  return values.findIndex((v) => hash(v) === now) < values.indexOf(value);
}
