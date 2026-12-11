// The dialog structure, "flame.dialog/2" (game/mods/campaign-dialogs/docs/dialog.md): what an NPC says, as triggers (the moments it speaks:
// a quest's step done or waiting, flags set, the hours, the place of its day it is at, items Link has or lacks, a mask
// he wears, or
// nothing, its everyday words), each a list of inquiries (the lines it says in turn: a text, and with it a sound and an
// animation of the NPC's own), said a number of times at most (`uses`), and what saying it does (items and rupees given,
// flags set or cleared).

import { FLAG, ID, type At, type Json, type Localized, type Versions, boxed, list, localized, number, object, optional, path, readFile, text } from "../data/read.ts";
import { type Gift, itemName, readGift } from "../items/gift.ts";
import { prizeFlag } from "../minigames/catalog.ts";

/** One line the NPC says: its text in the game's message box (read wrapped into the box's lines: `boxed`), with a sound of the dialog's folder (its path in the
 *  campaign, as read) played on the NPC as the line shows (none: the NPC's voice), and the game's animation of its look
 *  (`ASName`: one its look's own talk plays, `TalkMonolog`) as it speaks. No face: refused (`expression`, Not yet). */
export type Inquiry = {
  readonly text: Localized;
  readonly sound?: string;
  readonly animation?: string;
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
  readonly has?: { readonly [item: string]: number };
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

const SOUND = [".wav", ".ogg"];
const CLIP = /^[A-Za-z][A-Za-z0-9_]{0,63}$/;
const STEP = /^[a-z][a-z0-9]*(-[a-z0-9]+)*\/[a-z][a-z0-9]*(-[a-z0-9]+)*$/;

/** An hour of the day, 0 up to 24 (midnight, the day's end: "24:00", nothing past it). */
function readHour(v: Json, at: At): number {
  if (typeof v === "number") return number(v, at, { min: 0, max: 24 });
  const m = /^(\d{1,2}):([0-5]\d)$/.exec(text(v, at));
  if (!m || Number(m[1]) > 24 || (Number(m[1]) === 24 && m[2] !== "00")) at.fail('wants an hour: "6:30", "18:00" or a whole hour (20), midnight "0:00" or "24:00"');
  return Number(m![1]) + Number(m![2]) / 60;
}

function readInquiry(v: Json, at: At): Inquiry {
  // (a bare text is an inquiry of that text alone)
  if (typeof v === "string") return { text: boxed(localized(v, at), at) };
  const o = object(v, at, ["text", "sound", "animation", "expression"]);
  const sound = optional(o, "sound", at, (x, a) => path(x, a, SOUND));
  const animation = optional(o, "animation", at, (x, a) => text(x, a, { pattern: CLIP }));
  // (a line shows in the game's talk, an event: a mod's face (`actors.expression`) plays in play only, so it would never
  // show. Refused, saying why, until a face the talk's flow plays itself is found: Not yet in the docs)
  if (o.expression !== undefined) {
    at.field("expression").fail("a line's face is not shown yet: the line shows in the game's talk, an event, and a mod's face (actors.expression) plays in play only; the line's animation (\"animation\", the talk's own ASName) plays");
  }
  return {
    text: boxed(localized(o.text ?? at.field("text").fail("wants what the NPC says"), at.field("text")), at.field("text")),
    ...(sound !== undefined ? { sound } : {}),
    ...(animation !== undefined ? { animation } : {}),
  };
}

function readFlags(v: Json, at: At): readonly string[] {
  return list(v, at, { min: 1, max: 16 }).map((f, i) => text(f, at.index(i), { pattern: FLAG }));
}

function readWhen(v: Json, at: At): When {
  const o = object(v, at, ["step", "waiting", "flags", "unset", "hours", "at", "going", "has", "lacks", "wearing", "shown", "won", "prize"]);
  const step = optional(o, "step", at, (x, a) => text(x, a, { pattern: STEP }));
  const waiting = optional(o, "waiting", at, (x, a) => text(x, a, { pattern: STEP }));
  if (step !== undefined && waiting !== undefined) at.fail('one of "step" (done now) and "waiting" (still needs)');
  const flags = optional(o, "flags", at, readFlags);
  const unset = optional(o, "unset", at, readFlags);
  const hours = optional(o, "hours", at, (x, a) => {
    // (midnight is one hour, written 0 or 24: read as 0 where the hours start and 24 where they end, so "from
    // midnight" and "to midnight" both hold as written. From midnight to midnight the other way round, 24 to 0, is no
    // time at all: refused, as two hours that are the same)
    const [f, t] = list(x, a, { min: 2, max: 2 }).map((h, i) => readHour(h, a.index(i)));
    if (f === t || (f === 24 && t === 0)) a.fail("wants two different hours");
    return [f === 24 ? 0 : f, t === 0 ? 24 : t] as const;
  });
  const place = optional(o, "at", at, (x, a) => text(x, a, { pattern: ID }));
  const going = optional(o, "going", at, (x, a) => text(x, a, { pattern: ID }));
  const has = optional(o, "has", at, (x, a) => {
    const m = object(x, a, Object.keys((x ?? {}) as object));
    const out: { [item: string]: number } = {};
    for (const [k, n] of Object.entries(m)) out[itemName(k, a)] = number(n, a.field(k), { min: 1, max: 999, whole: true });
    if (!Object.keys(out).length) a.fail("names no item");
    return out;
  });
  const lacks = optional(o, "lacks", at, (x, a) => list(x, a, { min: 1, max: 16 }).map((i, n) => itemName(i, a.index(n))));
  const wearing = optional(o, "wearing", at, (x, a) => list(x, a, { min: 1, max: 16 }).map((i, n) => itemName(i, a.index(n))));
  const shown = optional(o, "shown", at, (x, a) => itemName(x, a));
  const won = optional(o, "won", at, (x, a) => text(x, a, { pattern: ID, max: 40 }));
  const prize = optional(o, "prize", at, (x, a) => number(x, a, { min: 1, max: 8, whole: true }));
  if (won !== undefined && prize === undefined) at.field("prize").fail('wants which of the minigame\'s prizes the win owes (1: its first)');
  if (prize !== undefined && won === undefined) at.field("won").fail("wants the minigame whose prize it is");
  if (won !== undefined && shown !== undefined) at.field("won").fail("a show is Link's: a minigame won is its host's own talk");
  return {
    ...(step !== undefined ? { step } : {}),
    ...(waiting !== undefined ? { waiting } : {}),
    ...(flags !== undefined ? { flags } : {}),
    ...(unset !== undefined ? { unset } : {}),
    ...(hours !== undefined ? { hours } : {}),
    ...(going !== undefined ? { going } : {}),
    ...(place !== undefined ? { at: place } : {}),
    ...(has !== undefined ? { has } : {}),
    ...(lacks !== undefined ? { lacks } : {}),
    ...(wearing !== undefined ? { wearing } : {}),
    ...(shown !== undefined ? { shown } : {}),
    ...(won !== undefined ? { won, prize } : {}),
  };
}

function readDoes(v: Json, at: At): Does {
  const o = object(v, at, ["gives", "set", "clear"]);
  const own = (k: string) =>
    (optional(o, k, at, (x, a) => list(x, a, { min: 1, max: 16 })) ?? []).map((f, i) => {
      const s = text(f, at.field(k).index(i), { pattern: FLAG });
      if (!s.startsWith(":")) at.field(k).index(i).fail("the campaign sets its own flags only (\":id\")");
      return s;
    });
  return {
    gives: (optional(o, "gives", at, (x, a) => list(x, a, { min: 1, max: 8 })) ?? []).map((g, i) => readGift(g, at.field("gives").index(i))),
    set: own("set"),
    clear: own("clear"),
  };
}

const NOTHING: Does = { gives: [], set: [], clear: [] };

function readAsk(v: Json, at: At): Ask {
  const o = object(v, at, ["yes", "no", "declined", "short"]);
  const lines = (k: string) =>
    optional(o, k, at, (x, a) => list(x, a, { min: 1, max: 8 }).map((q, i) => readInquiry(q, a.index(i)))) ?? [];
  return {
    yes: localized(o.yes ?? at.field("yes").fail("wants Link's answer that says yes"), at.field("yes")),
    no: localized(o.no ?? at.field("no").fail("wants Link's answer that says no"), at.field("no")),
    declined: lines("declined"),
    short: lines("short"),
  };
}

function readTrigger(v: Json, at: At): Trigger {
  const o = object(v, at, ["id", "when", "inquiries", "ask", "uses", "does"]);
  const ask = optional(o, "ask", at, readAsk);
  const when = optional(o, "when", at, readWhen) ?? {};
  if (ask && when.shown !== undefined) at.field("ask").fail("a show asks nothing: the NPC's answer to an item shown is its lines and what it does");
  return {
    id: text(o.id, at.field("id"), { pattern: ID, max: 32 }),
    when,
    inquiries: list(o.inquiries, at.field("inquiries"), { min: 1, max: 16 }).map((x, i) => readInquiry(x, at.field("inquiries").index(i))),
    ...(ask !== undefined ? { ask } : {}),
    uses: optional(o, "uses", at, (x, a) => number(x, a, { min: 1, max: 999, whole: true })) ?? 0,
    does: optional(o, "does", at, readDoes) ?? NOTHING,
  };
}

function readDialog(o: { readonly [key: string]: Json }, at: At): Dialog {
  object(o, at, ["format", "id", "npc", "triggers", "turn", "while"]);
  const triggers = list(o.triggers, at.field("triggers"), { min: 1, max: 64 }).map((x, i) => readTrigger(x, at.field("triggers").index(i)));
  const seen = new Set<string>();
  triggers.forEach((t, i) => {
    if (seen.has(t.id)) at.field("triggers").index(i).field("id").fail(`"${t.id}" twice: a trigger's id is its own`);
    seen.add(t.id);
  });
  return {
    id: text(o.id, at.field("id"), { pattern: ID, max: 20 }),
    npc: text(o.npc, at.field("npc"), { pattern: ID, max: 20 }),
    triggers,
    ...(o.turn !== undefined ? { turn: o.turn === true || o.turn === false ? o.turn : at.field("turn").fail("is true or false") } : {}),
    ...(o.while !== undefined ? { while: text(o.while, at.field("while"), { pattern: FLAG }) } : {}),
  };
}

/** Version 1's `once: true` is `uses: 1`. */
function fromV1(o: { readonly [key: string]: Json }): { readonly [key: string]: Json } {
  if (!Array.isArray(o.triggers)) return o;
  const triggers = (o.triggers as readonly Json[]).map((t) => {
    if (t === null || typeof t !== "object" || Array.isArray(t)) return t;
    const { once, ...rest } = t as { readonly [key: string]: Json };
    return once === true ? { ...rest, uses: 1 } : once === false ? rest : t;
  });
  return { ...o, triggers };
}

export const DIALOG: Versions<Dialog> = { structure: "dialog", current: 2, migrate: { 1: fromV1 }, read: readDialog };

export function readDialogFile(file: string, value: Json): Dialog {
  return readFile(DIALOG, file, value);
}

/** The count of a trigger's times said (a trigger of `uses`). */
export const saidFlag = (d: Dialog, t: Trigger): string => `:said.${d.id}.${t.id}`;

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
export function holds(when: When, m: Moment): boolean {
  if (when.step !== undefined && !m.done.includes(when.step)) return false;
  if (when.waiting !== undefined && !m.waiting.includes(when.waiting)) return false;
  if (when.flags && !when.flags.every(m.flag)) return false;
  if (when.unset && when.unset.some(m.flag)) return false;
  if (when.hours) {
    const [from, to] = when.hours;
    const inside = from < to ? m.hour >= from && m.hour < to : m.hour >= from || m.hour < to;
    if (!inside) return false;
  }
  if (when.at !== undefined && when.at !== m.at) return false;
  if (when.going !== undefined && when.going !== m.going) return false;
  if (when.has && Object.entries(when.has).some(([item, n]) => m.held(item) < n)) return false;
  if (when.lacks && when.lacks.some((item) => m.held(item) > 0)) return false;
  if (when.wearing && !when.wearing.some(m.wears)) return false;
  if (when.shown !== undefined && m.held(when.shown) < 1) return false;
  if (when.won !== undefined && m.count(prizeFlag(when.won)) !== when.prize) return false;
  return true;
}

/** The triggers said at `m` (`shown`: in the NPC's show, its `when.shown` ones; else in its talk, the others), in order: every one that holds whose step is done now (a talk that does two quests' steps
 *  says both), else the first that holds; one said its `uses` times already is passed over. */
export function pick(d: Dialog, m: Moment, shown = false): readonly Trigger[] {
  const fresh = d.triggers.filter((t) => (t.when.shown !== undefined) === shown && !(t.uses > 0 && m.count(saidFlag(d, t)) >= t.uses) && holds(t.when, m));
  const steps = fresh.filter((t) => t.when.step !== undefined);
  if (steps.length) return steps;
  return fresh.length ? [fresh[0]] : [];
}


/** The names the content part gives a dialog's pieces in the game, and the runtime reads: by the dialog's place `d`
 *  among the campaign's (sorted by file) and each trigger's place `k` among all of theirs. Content flags and flow ids
 *  are letters and digits, 24 at most. */
export const names = {
  /** Set while Link stands by the NPC and this trigger is the one to say: the NPC's talk takes its branch. */
  say: (k: number): string => `Say${k}`,
  /** Set by the talk as the line shows (its sound and face are the runtime's). */
  line: (k: number, i: number): string => `Line${k}n${i}`,
  /** Set by the talk as its last line closes. */
  done: (d: number): string => `Done${d}`,
  /** Set by the NPC's show (its `when.shown` triggers' own event) as its last line closes. */
  shownDone: (d: number): string => `Shown${d}`,
  /** Set by a talk that ended with nothing done: a question answered no, or yes without the fee. */
  off: (d: number): string => `Off${d}`,
  /** Set by a talk with no trigger to say (it ends at once). */
  quiet: "Quiet",
  /** Stands for the campaign's flag a taken character's dialog is said under (its `while`, a `":id"`): kept equal to
   *  it by the runtime, read by the game's talk flow before it starts. */
  under: (d: number): string => `Under${d}`,
  /** The line's message label, in the campaign's talk file. */
  label: (dialog: Dialog, t: Trigger, i: number): string => `${dialog.id}_${t.id}_${i}`,
  /** An answer's label: the game names a question's answers by number, a label of four digits in the question's own
   *  file (`ChoiceLabel1` 7: "0007"). `n` from 1, each question's two in a row. */
  answer: (n: number): string => String(n).padStart(4, "0"),
};

/** The flag a taken character's dialog (`i`: its place among the campaign's) is said under, as its talk's check reads
 *  it: one of the game's by its name as written; the campaign's (`":id"`) by the content flag that stands for it
 *  (`names.under`). */
export const underReads = (d: Dialog, i: number): string => (d.while!.startsWith(":") ? `:${names.under(i)}` : d.while!);

/** Every line a trigger may say, each by its place `i` (its flag `Line<k>n<i>`, its label): its inquiries, then its
 *  question's `declined` lines, then its `short` ones. */
export function spoken(t: Trigger): readonly Inquiry[] {
  return [...t.inquiries, ...(t.ask?.declined ?? []), ...(t.ask?.short ?? [])];
}

/** Each dialog's triggers with their place among all the campaign's (`k`), in order. */
export function numbered(dialogs: readonly Dialog[]): { d: number; dialog: Dialog; triggers: { k: number; t: Trigger }[] }[] {
  let k = 0;
  return dialogs.map((dialog, d) => ({ d, dialog, triggers: dialog.triggers.map((t) => ({ k: k++, t })) }));
}
