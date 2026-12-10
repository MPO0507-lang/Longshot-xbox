import type { Item } from "../items/item.js";
import type { Quest, Step } from "./quest.js";
/** How many of its steps are done. */
export declare const stepsDone: (q: Quest) => number;
/** The next step, null when the quest is done. */
export declare const nextStep: (q: Quest) => Step | null;
/** What steps done in one pass have taken already: the game may show a take only from its next frame, so two steps of
 *  one pass never count the same items or rupees. */
export type Spent = {
    readonly items: Map<string, number>;
    rupees: number;
};
/** What the next step still needs, null when all is there. `spent`: what this pass has taken already. */
export declare function stillNeeds(campaign: readonly Item[], q: Quest, step: Step, spent?: Spent): string | null;
/** The next steps that are the NPC's, `<quest>/<step>`: the ones a talk would do now (all is there), and the ones still
 *  waiting on something. */
export declare function stepsOf(campaign: readonly Item[], quests: readonly Quest[], npc: string | null): {
    ready: string[];
    waiting: string[];
};
/** Talking to an NPC for the quests: each quest whose next step is its own and has all it needs gets it done (what it
 *  needs taken, its flags set, its reward given); with `only`, just those steps (`<quest>/<step>`: the ones whose words
 *  were said, not another quest's step of the same NPC). Gives the steps done, `<quest>/<step>`. */
export declare function talkForQuests(campaign: readonly Item[], quests: readonly Quest[], npc: string, only?: readonly string[]): string[];
/** Whether the story has gone past a talk's step: every flag of its `past` set (the web it speaks of burnt already). */
export declare const gonePast: (step: Step) => boolean;
/** The next steps done by themselves, as a talk does them: the ones with no npc whose needs are all there now, and
 *  the talks the story has gone past (`past`: done with no talk, nothing taken), one after the other until a quest's
 *  next step waits for something (a playthrough that did things out of order catches up at once). Gives the steps done,
 *  `<quest>/<step>`. */
export declare function stepsByThemselves(campaign: readonly Item[], quests: readonly Quest[]): string[];
/** A quest back to its start (the debug page): its progress and the campaign's flags its steps set cleared (the game's
 *  own it wrote stay: clearing a story flag could replay the game's events). */
export declare function resetQuest(q: Quest): void;
