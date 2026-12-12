// The quests in the game's own quest log (under the campaign's name): the log opened (the game opens it in its story, which a
// campaign's new game skips), and each logged quest's challenge flag (game/campaign-lib/src/quests/challenge.ts) kept up with its
// progress. A step's talk moves the flag itself (the game's challenge action, its banner shown); the game does not save
// a mod's flag, so after each load it is back at its start: in play, a few times a second, each flag behind its quest's
// progress is set (game.flags, an enum by its value's hash), and a flag ahead is left. No window of the campaign's:
// the game's own menu shows the quests.

import { flags, state, update } from "longshot/game";
import * as log from "longshot/log";

import { hash } from "../vendor/@longshot/campaign-lib@0.1.0/dist/data/names.js";
import { getFlag } from "../vendor/@longshot/campaign-lib@0.1.0/dist/flags/client.js";
import {
  NOT_READY,
  behind,
  challengeFlag,
  challengeValues,
  logged,
  wanted,
} from "../vendor/@longshot/campaign-lib@0.1.0/dist/quests/challenge.js";
import type { Quest } from "../vendor/@longshot/campaign-lib@0.1.0/dist/quests/quest.js";
import { stepsDone } from "../vendor/@longshot/campaign-lib@0.1.0/dist/quests/runtime.js";

/** The game's flags that open its quest log's tab: the story's opening of it done, and the tab seen once (its
 *  first opening's animation then played no more). */
const OPENED = ["UI_IsFinishChallengeMenuOpenEvent", "UI_IsOpenChallengeMenuOnce"];

/** How often the flags are looked at, in seconds of play. */
const EVERY = 0.25;

export function startQuestLog(quests: readonly Quest[]): void {
  const logs = quests.filter(logged);
  if (!logs.length) return;
  let since = 0;
  const said = new Map<string, string>();
  /** Each quest's wanted value at the last look (its index in the flag's values): gone back (the debug page's reset, a
   *  load of an older save, its `requires` cleared again while none of its steps is done), its flag is put back too,
   *  though ahead. */
  const seen = new Map<string, number>();
  update.on((e) => {
    const s = state();
    if (s.mode !== "play" || s.loading) return;
    since += e.dt;
    if (since < EVERY) return;
    since = 0;
    // (the game's quest log opened, as its story opens it (Saria's talk at the Lost Woods): without, its tab is
    // "???" and "Unavailable right now.")
    for (const f of OPENED) {
      if (flags.has(f) && !flags.get(f)) {
        try {
          flags.set(f, 1);
        } catch (err: unknown) {
          if (!said.has(f)) log.warn(`quest log: ${f}: ${String(err)}`);
          said.set(f, "");
        }
      }
    }
    for (const q of logs) {
      const flag = challengeFlag(q);
      if (!flags.has(flag)) continue;
      const done = stepsDone(q);
      // (a quest whose `requires` are not all set yet stays out of the log: a side quest shows from its start)
      const open = done > 0 || q.requires.every((f) => getFlag(f) !== 0);
      const w = open ? wanted(q, done) : { value: NOT_READY, hash: hash(NOT_READY) };
      // (gone back: the value wanted now is before the last one, not only fewer steps done (a quest at 0 steps whose
      // `requires` were cleared goes from Ready back to NotReady))
      const at = challengeValues(q).indexOf(w.value);
      const back = at < (seen.get(q.id) ?? at);
      seen.set(q.id, at);
      // (only ever forward, but when the quest went back: a step's talk moves the flag itself, through the game's
      // challenge action (its banner shown), a moment before the quest counts the step done)
      if (!back && !behind(q, flags.get(flag), w.value)) continue;
      if (back) said.delete(q.id);
      try {
        if (flags.set(flag, w.hash) && said.get(q.id) !== w.value) {
          said.set(q.id, w.value);
          log.info(`quest log: ${q.id} at ${w.value}`);
        }
      } catch (err: unknown) {
        // (said once a value: the flag stays behind, and is tried again at each look)
        if (said.get(q.id) !== w.value) log.warn(`quest log: ${q.id}: ${String(err)}`);
        said.set(q.id, w.value);
      }
    }
  });
}
