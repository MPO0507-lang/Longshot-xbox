import { type Json, type Localized, type Versions } from "../data/read.js";
import { type Gift } from "../items/gift.js";
/** One line the NPC says: its text in the game's message box (read wrapped into the box's lines: `boxed`), with a sound of the dialog's folder (its path in the
 *  campaign, as read) played on the NPC as the line shows (none: the NPC's voice), the game's animation of its look
 *  (`ASName`: one its look's own talk plays, `TalkMonolog`) as it speaks, and a face (`actors.expression`). */
export type Inquiry = {
    readonly text: Localized;
    readonly sound?: string;
    readonly animation?: string;
    readonly expression?: string;
};
/** When a trigger speaks: every condition it names holds (none: always). `step` and `waiting` name a quest's step as
 *  `<quest>/<step>`: the step this talk does (its needs there), or the step next and still waiting on something. */
export type When = {
    readonly step?: string;
    readonly waiting?: string;
    readonly flags?: readonly string[];
    readonly unset?: readonly string[];
    /** From an hour to another (whole or "h:mm"; across midnight when the first is later). */
    readonly hours?: readonly [number, number];
    /** The action of the NPC's day it is at now, by its id (data/npcs: an action's `id`). */
    readonly at?: string;
    /** The action of the NPC's day it is on its way to, by its id: walking to its place, or walking its round (a `walk`
     *  path), in a campaign map (game/mods/campaign-npcs: `moves`). */
    readonly going?: string;
    /** Items Link has, each at least that many (the game's by name, a campaign tier by id). */
    readonly has?: {
        readonly [item: string]: number;
    };
    /** Items Link has none of. */
    readonly lacks?: readonly string[];
    /** What Link wears, any one of them: a head armor (a mask) of the game's by name, or a campaign tier by id
     *  (`tux-mask`): the game's villagers answer a mask (the Zora child and the Mask of Truth). */
    readonly wearing?: readonly string[];
    /** An item Link shows the NPC (the game's own show: the item picked in the pause menu, used before the NPC), by its
     *  campaign id or the game's name: said only then, in the NPC's show (its own event, the item's type the one its copy
     *  answers: Zelda's Letter's), never in its talk. Link has it. */
    readonly shown?: string;
    /** The NPC's minigame (its `talk.minigame`, by id), a round of it just won: said while that win's prize is owed
     *  (`:prize.<id>`, set by the minigames submod at the win; cleared once the talk that gives it is done). The NPC
     *  speaks to Link at once (the dialogs submod plays its talk with it as the starter: `game.playEvent`), as the game's
     *  own minigame hosts do, and the talk gives the prize in the game's item-get after its lines. */
    readonly won?: string;
    /** Which of the minigame's prizes (from 1, its `prizes` in order) the win owes: the trigger is said for that one
     *  only, and its talk gives it. With `won`, required. */
    readonly prize?: number;
};
/** What saying a trigger does, as its last line closes. */
export type Does = {
    readonly gives: readonly Gift[];
    readonly set: readonly string[];
    readonly clear: readonly string[];
};
/** The game's two-way question, asked by a trigger's last line: Link's two answers in the box (`yes`, `no`). Yes: the
 *  talk is done (its step, what it does, the NPC's shop or round of its minigame); for a minigame with a fee, only when
 *  Link has the fee (the game's own check), else the `short` lines. No: the `declined` lines. Either of those ends the
 *  talk with nothing done. */
export type Ask = {
    readonly yes: Localized;
    readonly no: Localized;
    readonly declined: readonly Inquiry[];
    readonly short: readonly Inquiry[];
};
export type Trigger = {
    readonly id: string;
    readonly when: When;
    readonly inquiries: readonly Inquiry[];
    /** The last line asks: Link answers yes or no. */
    readonly ask?: Ask;
    /** Said at most this many times in a playthrough, then passed over (its count, `:said.<dialog>.<trigger>`); 0: no
     *  end. */
    readonly uses: number;
    readonly does: Does;
};
export type Dialog = {
    readonly id: string;
    /** The NPC who speaks (data/npcs). */
    readonly npc: string;
    /** In the order they are tried: the first that holds is said. */
    readonly triggers: readonly Trigger[];
    /** A character of the game's taken (npc/3 `takes`): whether its talk starts with it turning to Link, as the game's
     *  own talks do (true when left out; `false` for one that keeps facing its work). Not for a new character, whose
     *  copy's talk turns it already. */
    readonly turn?: boolean;
    /** A character of the game's taken (npc/3 `takes`): its talk is this dialog (and a keeper's sale in it) only while
     *  this flag is set, its own whole game talk (its shop, its game, its task) while it is clear: the campaign's flag
     *  (`":id"`) or one of the game's by its name. Left out: this dialog always, in place of its own. Not for a new
     *  character (`look`), whose talk is ours alone. */
    readonly while?: string;
};
export declare const DIALOG: Versions<Dialog>;
export declare function readDialogFile(file: string, value: Json): Dialog;
/** The count of a trigger's times said (a trigger of `uses`). */
export declare const saidFlag: (d: Dialog, t: Trigger) => string;
/** What the talk knows as it picks a trigger: the steps it just did and the steps waiting (`<quest>/<step>`), the
 *  flags (a count read as a number), the hour, the action of its day the NPC is at (its id), what Link holds. */
export type Moment = {
    readonly done: readonly string[];
    readonly waiting: readonly string[];
    readonly flag: (name: string) => boolean;
    readonly count: (name: string) => number;
    readonly hour: number;
    readonly at: string | null;
    /** The action it is on its way to (`goingNow`), or null. */
    readonly going: string | null;
    readonly held: (item: string) => number;
    /** Whether Link wears this now (the game's by name, a campaign tier by id). */
    readonly wears: (item: string) => boolean;
};
/** Whether `when` holds at `m`. */
export declare function holds(when: When, m: Moment): boolean;
/** The triggers said at `m` (`shown`: in the NPC's show, its `when.shown` ones; else in its talk, the others), in order: every one that holds whose step is done now (a talk that does two quests' steps
 *  says both), else the first that holds; one said its `uses` times already is passed over. */
export declare function pick(d: Dialog, m: Moment, shown?: boolean): readonly Trigger[];
/** The names the content part gives a dialog's pieces in the game, and the runtime reads: by the dialog's place `d`
 *  among the campaign's (sorted by file) and each trigger's place `k` among all of theirs. Content flags and flow ids
 *  are letters and digits, 24 at most. */
export declare const names: {
    /** Set while Link stands by the NPC and this trigger is the one to say: the NPC's talk takes its branch. */
    say: (k: number) => string;
    /** Set by the talk as the line shows (its sound and face are the runtime's). */
    line: (k: number, i: number) => string;
    /** Set by the talk as its last line closes. */
    done: (d: number) => string;
    /** Set by the NPC's show (its `when.shown` triggers' own event) as its last line closes. */
    shownDone: (d: number) => string;
    /** Set by a talk that ended with nothing done: a question answered no, or yes without the fee. */
    off: (d: number) => string;
    /** Set by a talk with no trigger to say (it ends at once). */
    quiet: string;
    /** Stands for the campaign's flag a taken character's dialog is said under (its `while`, a `":id"`): kept equal to
     *  it by the runtime, read by the game's talk flow before it starts. */
    under: (d: number) => string;
    /** The line's message label, in the campaign's talk file. */
    label: (dialog: Dialog, t: Trigger, i: number) => string;
    /** An answer's label: the game names a question's answers by number, a label of four digits in the question's own
     *  file (`ChoiceLabel1` 7: "0007"). `n` from 1, each question's two in a row. */
    answer: (n: number) => string;
};
/** The flag a taken character's dialog (`i`: its place among the campaign's) is said under, as its talk's check reads
 *  it: one of the game's by its name as written; the campaign's (`":id"`) by the content flag that stands for it
 *  (`names.under`). */
export declare const underReads: (d: Dialog, i: number) => string;
/** Every line a trigger may say, each by its place `i` (its flag `Line<k>n<i>`, its label): its inquiries, then its
 *  question's `declined` lines, then its `short` ones. */
export declare function spoken(t: Trigger): readonly Inquiry[];
/** Each dialog's triggers with their place among all the campaign's (`k`), in order. */
export declare function numbered(dialogs: readonly Dialog[]): {
    d: number;
    dialog: Dialog;
    triggers: {
        k: number;
        t: Trigger;
    }[];
}[];
