// The quests' steps done by themselves (a step with no npc: a web burnt, a rock lifted; and a talk's step the story
// has gone past, its `past` flags), checked a few times a second in play (game/campaign-lib/src/quests/runtime.ts's
// stepsByThemselves). The steps done in a talk are the talk's (the campaign's dialogs, through the same shared runtime).

import { state, update } from "longshot/game";

import type { Item } from "../vendor/@longshot/campaign-lib@0.1.0/dist/items/item.js";
import type { Quest } from "../vendor/@longshot/campaign-lib@0.1.0/dist/quests/quest.js";
import { stepsByThemselves } from "../vendor/@longshot/campaign-lib@0.1.0/dist/quests/runtime.js";

/** How often, in seconds of play. */
const EVERY = 0.25;

/** Whether any step of these quests is done with no talk: one with no npc, or a talk's step with `past` flags. */
export const anyByItself = (quests: readonly Quest[]): boolean =>
  quests.some((q) => q.steps.some((s) => s.npc === null || s.past.length > 0));

export function startStepsByThemselves(items: readonly Item[], quests: readonly Quest[]): void {
  if (!anyByItself(quests)) return;
  let since = 0;
  update.on((e) => {
    const s = state();
    if (s.mode !== "play" || s.loading) return;
    since += e.dt;
    if (since < EVERY) return;
    since = 0;
    stepsByThemselves(items, quests);
  });
}
