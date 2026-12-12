// The quests system's runtime: which step of each quest is next, what it still needs, and talking to its NPC (the
// step done when everything is there: what it needs taken, its flags set, its reward given, the progress kept).

import { state } from "longshot/game";
import * as log from "longshot/log";

import type { Item } from "../items/item.ts";
import { getFlag, setAnyFlag, setFlag } from "../flags/client.ts";
import { addRupees, giveItem, holds, rupees, takeItem } from "../items/purse.ts";
import { broughtFlag } from "./carriable.ts";
import { progressFlag } from "./catalog.ts";
import type { Quest, Step } from "./quest.ts";
import { inMap } from "../maps/names.ts";

/** The game's map Link is in now (`state().map`), or null out of play or where the state is not to be read. */
function mapNow(): string | null {
  try {
    return state().map ?? null;
  } catch {
    return null;
  }
}


/** How many of its steps are done. */
export const stepsDone = (q: Quest): number => getFlag(progressFlag(q));

/** The next step, null when the quest is done. */
export const nextStep = (q: Quest): Step | null => q.steps[stepsDone(q)] ?? null;

/** What steps done in one pass have taken already: the game may show a take only from its next frame, so two steps of
 *  one pass never count the same items or rupees. */
export type Spent = { readonly items: Map<string, number>; rupees: number };

/** What the next step still needs, null when all is there. `spent`: what this pass has taken already. */
export function stillNeeds(campaign: readonly Item[], q: Quest, step: Step, spent?: Spent): string | null {
  // (a map reached: Link in it now, as the game names the map he is in; a campaign map by the game map the maps mod
  // made of it)
  if (step.needs.map !== undefined && !inMap(mapNow(), step.needs.map)) return `needs Link in ${step.needs.map}`;
  // (each once: a quest's first step may need the very flag the quest requires)
  const flags = [...new Set([...(stepsDone(q) === 0 ? q.requires : []), ...step.needs.flags])].filter((f) => getFlag(f) === 0);
  if (flags.length) return `needs ${flags.join(", ")}`;
  const away = step.needs.brought.filter((c) => getFlag(broughtFlag(c)) === 0);
  if (away.length) return `needs ${away.join(", ")} brought`;
  for (const [item, n] of Object.entries(step.needs.items)) {
    const h = Math.max(0, holds(campaign, item) - (spent?.items.get(item) ?? 0));
    if (h < n) return `needs ${n} ${item} (has ${h})`;
  }
  if (step.needs.rupees) {
    const had = rupees();
    if (had === null) return "Link is not in play";
    const r = Math.max(0, had - (spent?.rupees ?? 0));
    if (r < step.needs.rupees) return `needs ${step.needs.rupees} rupees (has ${r})`;
  }
  return null;
}

/** The next steps that are the NPC's, `<quest>/<step>`: the ones a talk would do now (all is there), and the ones still
 *  waiting on something. */
export function stepsOf(campaign: readonly Item[], quests: readonly Quest[], npc: string | null): { ready: string[]; waiting: string[] } {
  const ready: string[] = [];
  const waiting: string[] = [];
  for (const q of quests) {
    const step = nextStep(q);
    if (!step || step.npc !== npc) continue;
    (stillNeeds(campaign, q, step) ? waiting : ready).push(`${q.id}/${step.id}`);
  }
  return { ready, waiting };
}

/** Talking to an NPC for the quests: each quest whose next step is its own and has all it needs gets it done (what it
 *  needs taken, its flags set, its reward given); with `only`, just those steps (`<quest>/<step>`: the ones whose words
 *  were said, not another quest's step of the same NPC). Gives the steps done, `<quest>/<step>`. */
export function talkForQuests(campaign: readonly Item[], quests: readonly Quest[], npc: string, only?: readonly string[]): string[] {
  return doSteps(campaign, quests, npc, only);
}

/** Whether the story has gone past a talk's step: every flag of its `past` set (the web it speaks of burnt already). */
export const gonePast = (step: Step): boolean => step.npc !== null && step.past.length > 0 && step.past.every((f) => getFlag(f) !== 0);

/** The next steps done by themselves, as a talk does them: the ones with no npc whose needs are all there now, and
 *  the talks the story has gone past (`past`: done with no talk, nothing taken), one after the other until a quest's
 *  next step waits for something (a playthrough that did things out of order catches up at once). Gives the steps done,
 *  `<quest>/<step>`. */
export function stepsByThemselves(campaign: readonly Item[], quests: readonly Quest[]): string[] {
  const done: string[] = [];
  // (one tally for the whole look: its rounds are all this frame's, before any take shows)
  const spent: Spent = { items: new Map(), rupees: 0 };
  for (;;) {
    const more = [...doSteps(campaign, quests, null, undefined, spent), ...passSteps(campaign, quests)];
    if (!more.length) return done;
    done.push(...more);
  }
}

function passSteps(campaign: readonly Item[], quests: readonly Quest[]): string[] {
  const done: string[] = [];
  for (const q of quests) {
    const step = nextStep(q);
    if (!step || !gonePast(step)) continue;
    // (a quest not begun waits for what it requires, as its first talk would)
    if (stepsDone(q) === 0 && q.requires.some((f) => getFlag(f) === 0)) continue;
    if (!setFlag(progressFlag(q), stepsDone(q) + 1)) continue; // (no playthrough to keep it in)
    finish(campaign, step);
    log.info(`${q.id}: ${step.id} gone past (${step.past.join(", ")}): done with no talk (${stepsDone(q)} of ${q.steps.length})`);
    done.push(`${q.id}/${step.id}`);
  }
  return done;
}

/** What a step done leaves: its flags set (the game's too, those its quest's file says it writes: the reader checked),
 *  its reward given, and the carriables it needs brought taken as brought (gone past, it was done without them: they
 *  are no longer out). */
function finish(campaign: readonly Item[], step: Step): void {
  for (const c of step.needs.brought) setFlag(broughtFlag(c), 1);
  for (const f of step.sets) setAnyFlag(f, 1);
  for (const g of step.gives) {
    if (g.item) giveItem(campaign, g.item, g.count);
    if (g.rupees) addRupees(g.rupees);
  }
}

/** `spent`: what this pass has taken so far, added to as steps take (a second step is never paid with what the first
 *  one took). */
function doSteps(campaign: readonly Item[], quests: readonly Quest[], npc: string | null, only?: readonly string[], spent: Spent = { items: new Map(), rupees: 0 }): string[] {
  const done: string[] = [];
  for (const q of quests) {
    const step = nextStep(q);
    if (!step || step.npc !== npc || stillNeeds(campaign, q, step, spent)) continue;
    if (only && !only.includes(`${q.id}/${step.id}`)) continue;
    if (!setFlag(progressFlag(q), stepsDone(q) + 1)) continue; // (no playthrough to keep it in)
    if (step.takes) {
      for (const [item, n] of Object.entries(step.needs.items)) {
        takeItem(campaign, item, n);
        spent.items.set(item, (spent.items.get(item) ?? 0) + n);
      }
      if (step.needs.rupees) {
        addRupees(-step.needs.rupees);
        spent.rupees += step.needs.rupees;
      }
    }
    finish(campaign, step);
    log.info(`${q.id}: ${step.id} done (${stepsDone(q)} of ${q.steps.length})`);
    done.push(`${q.id}/${step.id}`);
  }
  return done;
}

/** A quest back to its start (the debug page): its progress and the campaign's flags its steps set cleared (the game's
 *  own it wrote stay: clearing a story flag could replay the game's events). */
export function resetQuest(q: Quest): void {
  setFlag(progressFlag(q), 0);
  for (const s of q.steps) for (const f of [...s.sets.filter((f) => f.startsWith(":")), ...s.needs.brought.map(broughtFlag)]) setFlag(f, 0);
}
