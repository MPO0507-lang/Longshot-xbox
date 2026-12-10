// The quest structure, "flame.quest/6" (game/mods/campaign-quests/docs/quest.md): steps in order, each done by talking to its NPC once what
// it needs is there; a step takes what it asks for, sets flags and gives a reward. Its progress is kept with the
// playthrough. What the NPC says is its dialog's (data/npcs/<id>/dialog.json: a trigger on the step), not the quest's. What the
// game's quest log says of it (the Mapmaking toolbox: the game's Threads of Time) is each step's `log`.

import {
  FLAG,
  GAME_NAME,
  ID,
  type At,
  type Json,
  type Localized,
  type Versions,
  list,
  localized,
  number,
  object,
  optional,
  readFile,
  text,
} from "../data/read.ts";

import { type Gift, itemName, readGift } from "../items/gift.ts";
export { type Gift, itemName, readGift };

/** What a step asks for: flags set, items held (the game's by name, a campaign tier by id), rupees, carriables
 *  brought (each put down by the step's NPC while the step is next: carriable.md), and the map Link is in (`map`: one
 *  of the game's by its name, or the campaign's by its id). */
export type Needs = {
  readonly map?: string;
  readonly flags: readonly string[];
  readonly items: { readonly [item: string]: number };
  readonly rupees: number;
  readonly brought: readonly string[];
};


/** What the game's quest log says once a step is done: what happened, and what to do next (the log's hint). */
export type Log = { readonly text: Localized; readonly next?: Localized };

export type Step = {
  readonly id: string;
  /** Who it is done with: an NPC of the campaign by its id, or the game's character by its name (a model); null: no one,
   *  it is done by itself as soon as all it needs is there (a web burnt: the flag its burning sets). */
  readonly npc: string | null;
  readonly needs: Needs;
  /** Whether the items and rupees it needs are taken (true) or only shown (false). */
  readonly takes: boolean;
  /** Flags that show the story has gone past it (a talk about a web, the web burnt already): once all are set while
   *  it is next, it is done with no talk (nothing taken; what it sets and gives still set and given). None: only its
   *  talk does it. */
  readonly past: readonly string[];
  /** Flags set to 1 as it is done: the campaign's own (`:id`), or the game's by name when the quest's file names them in
   *  its `writesGameFlags` (opt-in: a story flag can skip or replay the game's events). */
  readonly sets: readonly string[];
  readonly gives: readonly Gift[];
  /** Carriables handed to Link as it is done: each lies at his feet then (carriable.md). */
  readonly hands: readonly string[];
  /** Its entry in the game's quest log, once done; the last step's is the quest's, done. */
  readonly log?: Log;
};

export type Quest = {
  readonly id: string;
  readonly name: Localized;
  /** Where the game's quest log lists it: with the main story or the side events. */
  readonly kind: "main" | "side";
  /** Flags that must be set before its first step can be done. */
  readonly requires: readonly string[];
  readonly steps: readonly Step[];
  /** The game's own flags its steps set (`sets`), each named here by the file: the opt-in that lets a quest write the
   *  game's story. Empty: it writes the campaign's flags alone. */
  readonly writesGameFlags: readonly string[];
};

/** One of the game's own flags, by its name (no ":"). */
const GAME_FLAG = /^[A-Za-z][A-Za-z0-9_.]{0,63}$/;


/** A map Link is in: one of the campaign's by its id (lower case: `emberfall`), or one of the game's by its name (a
 *  capital first: `KakarikoVillage`; its age's file and variants are the same map). */
const MAP = /^([a-z][a-z0-9]*(-[a-z0-9]+)*|[A-Z][A-Za-z0-9]*(_[A-Za-z0-9]+)*)$/;

function readNeeds(v: Json, at: At): Needs {
  const o = object(v, at, ["map", "flags", "items", "rupees", "brought"]);
  const map = optional(o, "map", at, (x, a) => text(x, a, { pattern: MAP, max: 64 }));
  const items: { [k: string]: number } = {};
  if (o.items !== undefined) {
    const ia = at.field("items");
    // (its keys are the items' names: any, once it is known to be an object)
    const named = o.items !== null && typeof o.items === "object" && !Array.isArray(o.items) ? Object.keys(o.items) : [];
    for (const [k, n] of Object.entries(object(o.items, ia, named))) items[itemName(k, ia)] = number(n, ia.field(k), { min: 1, max: 999, whole: true });
  }
  return {
    ...(map !== undefined ? { map } : {}),
    flags: (optional(o, "flags", at, (x, a) => list(x, a, { max: 16 })) ?? []).map((f, i) => text(f, at.field("flags").index(i), { pattern: FLAG })),
    items,
    rupees: optional(o, "rupees", at, (x, a) => number(x, a, { min: 1, max: 999, whole: true })) ?? 0,
    brought: (optional(o, "brought", at, (x, a) => list(x, a, { min: 1, max: 4 })) ?? []).map((c, i) => text(c, at.field("brought").index(i), { pattern: ID, max: 24 })),
  };
}


function readLog(v: Json, at: At): Log {
  const o = object(v, at, ["text", "next"]);
  const next = optional(o, "next", at, localized);
  return { text: localized(o.text ?? at.field("text").fail("wants what happened"), at.field("text")), ...(next !== undefined ? { next } : {}) };
}

function readStep(v: Json, at: At): Step {
  const o = object(v, at, ["id", "npc", "needs", "takes", "past", "sets", "gives", "hands", "log"]);
  const npc = o.npc === undefined ? null : text(o.npc, at.field("npc"));
  // (a step is done in its NPC's talk, which the dialogs mod gives an NPC of data/npcs: a character of the game's named
  // here would have no talk of ours, and its quest would wait on it in silence. It is taken by an npc.json of its own
  // (`takes`), which changes nothing of it by itself, and named by that file's id)
  if (npc !== null && !ID.test(npc) && GAME_NAME.test(npc)) {
    at.field("npc").fail(`"${npc}" is a character of the game's: a step is done in the talk of an NPC of data/npcs. Take it with an npc.json of its own ("takes": { "actor": "${npc}", "map", "placement" }: it stays the game's but for what that file states) and name that NPC's id here`);
  }
  if (npc !== null && !ID.test(npc)) at.field("npc").fail(`"${npc}" is not an NPC's id (lower-case words joined by "-")`);
  const takes = optional(o, "takes", at, (x, a) => {
    if (typeof x !== "boolean") a.fail("wants true or false");
    return x as boolean;
  }) ?? true;
  const step: Step = {
    id: text(o.id, at.field("id"), { pattern: ID, max: 40 }),
    npc,
    needs: optional(o, "needs", at, readNeeds) ?? { flags: [], items: {}, rupees: 0, brought: [] },
    takes,
    past: (optional(o, "past", at, (x, a) => list(x, a, { min: 1, max: 16 })) ?? []).map((f, i) => text(f, at.field("past").index(i), { pattern: FLAG })),
    // (the campaign's own flags, and the game's the quest's file says it writes: checked by readQuest)
    sets: (optional(o, "sets", at, (x, a) => list(x, a, { max: 16 })) ?? []).map((f, i) => text(f, at.field("sets").index(i), { pattern: FLAG })),
    gives: (optional(o, "gives", at, (x, a) => list(x, a, { max: 8 })) ?? []).map((g, i) => readGift(g, at.field("gives").index(i))),
    hands: (optional(o, "hands", at, (x, a) => list(x, a, { min: 1, max: 4 })) ?? []).map((c, i) => text(c, at.field("hands").index(i), { pattern: ID, max: 24 })),
    ...(o.log !== undefined ? { log: readLog(o.log, at.field("log")) } : {}),
  };
  // (done by itself: with something to wait for, or it would be done the moment it is next)
  if (npc === null && step.needs.map === undefined && !step.needs.flags.length && !Object.keys(step.needs.items).length && !step.needs.rupees && !step.needs.brought.length) {
    at.fail("a step with no npc is done by itself once what it needs is there: it wants needs (a map reached, a flag, an item)");
  }
  // (gone past: a talk's step; a step done by itself has no talk to go past, its needs are what it waits for)
  if (npc === null && step.past.length) at.field("past").fail("a step with no npc is done by itself: it has no talk to go past");
  // (brought to its NPC: a step with no one has no one to put it down by)
  if (npc === null && step.needs.brought.length) at.field("needs").field("brought").fail("a step with no npc: nobody to bring it to");
  return step;
}

function readQuest(o: { readonly [key: string]: Json }, at: At): Quest {
  object(o, at, ["format", "id", "name", "kind", "requires", "steps", "writesGameFlags"]);
  const kind = optional(o, "kind", at, (x, a) => {
    if (x !== "main" && x !== "side") a.fail(`wants "main" or "side"`);
    return x as "main" | "side";
  }) ?? "side";
  const steps = list(o.steps, at.field("steps"), { min: 1, max: 32 }).map((x, i) => readStep(x, at.field("steps").index(i)));
  // (the game's flags it writes: named by the file, each set by a step; a step setting one the file does not name is
  // refused, so no quest writes the game's story by a typo of a campaign flag's ":")
  const writesAt = at.field("writesGameFlags");
  const writes = (optional(o, "writesGameFlags", at, (x, a) => list(x, a, { min: 1, max: 16 })) ?? []).map((f, i) => text(f, writesAt.index(i), { pattern: GAME_FLAG }));
  writes.forEach((f, i) => {
    if (writes.indexOf(f) !== i) writesAt.index(i).fail(`"${f}" is there twice`);
    if (!steps.some((s) => s.sets.includes(f))) writesAt.index(i).fail(`"${f}": no step sets it (a step's sets)`);
  });
  steps.forEach((s, i) =>
    s.sets.forEach((f, j) => {
      if (!f.startsWith(":") && !writes.includes(f)) {
        at.field("steps").index(i).field("sets").index(j).fail(`"${f}" is one of the game's own flags: a quest writes the game's story only when its file says so, "writesGameFlags": ["${f}"] (it can skip or replay the game's events: quest.md), or name a flag of the campaign's (":${f}")`);
      }
    }),
  );
  const seen = new Set<string>();
  steps.forEach((s, i) => {
    if (seen.has(s.id)) at.field("steps").index(i).field("id").fail(`the step "${s.id}" is there twice`);
    seen.add(s.id);
  });
  return {
    id: text(o.id, at.field("id"), { pattern: ID, max: 40 }),
    name: localized(o.name ?? at.field("name").fail("wants its name"), at.field("name")),
    kind,
    requires: (optional(o, "requires", at, (x, a) => list(x, a, { max: 16 })) ?? []).map((f, i) => text(f, at.field("requires").index(i), { pattern: FLAG })),
    steps,
    writesGameFlags: writes,
  };
}

/** Version 1's steps had their words, `says` and `waiting`: they are the NPC's dialog's now (data/npcs/<id>/dialog.json, a trigger on
 *  the step), not carried over. */
function fromV1(o: { readonly [key: string]: Json }): { readonly [key: string]: Json } {
  if (!Array.isArray(o.steps)) return o;
  const steps = (o.steps as readonly Json[]).map((s) => {
    if (s === null || typeof s !== "object" || Array.isArray(s)) return s;
    const { says: _says, waiting: _waiting, ...rest } = s as { readonly [key: string]: Json };
    return rest;
  });
  return { ...o, steps };
}

/** Version 3 added the quest's `kind` and its steps' `log` (the game's quest log), version 4 a step's `past`, version 5
 *  the quest's `writesGameFlags` (a step's `sets` on the game's own flags, opt-in), version 6 a step's `needs.map` (a
 *  map reached), all optional: a file of versions 2 to 5 is one of version 6 as it is. */
export const QUEST: Versions<Quest> = { structure: "quest", current: 6, migrate: { 1: fromV1, 2: (o) => o, 3: (o) => o, 4: (o) => o, 5: (o) => o }, read: readQuest };

export function readQuestFile(file: string, value: Json): Quest {
  return readFile(QUEST, file, value);
}
