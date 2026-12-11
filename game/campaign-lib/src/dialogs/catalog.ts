// The dialogs system's catalog: the campaign's dialogs read through the data API, each in its NPC's folder
// (data/npcs/<npc>/dialog.json, beside its npc.json), each checked against the NPCs and quests it names: its NPC is
// the campaign's and the folder's (one dialog an NPC, its id the folder's name too), each step it names is that NPC's
// step of a quest, each action of its day an action of the NPC's, each item a tier of the campaign's (when the reader
// is given the items), its sounds are in its folder, every step of a campaign NPC's is said by its NPC's dialog, and
// an NPC that sells or hosts in its talk has the dialog (and the question) its talk needs.

import files from "../data/files.ts";

import { MODS } from "../data/mods.ts";
import { At, type Json, assetFiles, dataDir, parsed } from "../data/read.ts";
import { wants } from "../data/siblings.ts";
import { NPCS } from "../npcs/catalog.ts";
import type { Npc } from "../npcs/npc.ts";
import { type Dialog, readDialogFile } from "./dialog.ts";

/** Where the dialogs are: each NPC's folder (`dialog.json` beside its `npc.json`), as this mod reads it (`dataDir`: read
 *  when called, once a submod has said it is anchored at the data folder). */
export const dialogsDir = (): string => dataDir(NPCS);

/** A quest as the dialogs check it: its id and each step's id and NPC (the quests' own reader makes them: the campaign
 *  hands its quests over). */
export type QuestSteps = { readonly id: string; readonly steps: readonly { readonly id: string; readonly npc: string | null }[] };

/** What the dialogs are checked against: the NPCs and the quests' steps; and, when given (the dialogs submod gives
 *  them; a reader that has not read the items checks none), the campaign's items: each item a dialog names in lower
 *  case is one of their tiers. */
type Known = { readonly npcs: readonly Npc[]; readonly quests: readonly QuestSteps[]; readonly items?: readonly { readonly tiers: readonly { readonly id: string }[] }[] };

/** A name the data writes in lower case is the campaign's own (a tier's id); the game's are written as the game does. */
const OWN = /^[a-z]/;


/** A reader run to its end at once (the content stage), or a frame between its files (`pause`: the runtime's start,
 *  each step within the 5 ms a callback may run). */
function runAll<T>(g: Generator<void, T>): T {
  for (;;) {
    const r = g.next();
    if (r.done) return r.value;
  }
}
async function runSpread<T>(g: Generator<void, T>, pause: () => Promise<void>): Promise<T> {
  for (;;) {
    const r = g.next();
    if (r.done) return r.value;
    await pause();
  }
}

/** The campaign's dialogs, read and checked. `read`, `exists` and `list` are the campaign's files (a test hands its
 *  own: a dialog of its words, with no campaign to list). */
export function readDialogs(
  known: Known,
  read: (file: string) => string = files.textSync,
  exists: (file: string) => boolean = files.exists,
  list: (dir: string) => readonly string[] = files.list,
): Dialog[] {
  return runAll(dialogsRead(known, read, exists, list));
}

/** `readDialogs`, a frame between its dialogs (the runtime's start). */
export function readDialogsSpread(known: Known, read: (file: string) => string, pause: () => Promise<void>): Promise<Dialog[]> {
  return runSpread(dialogsRead(known, read, files.exists, files.list), pause);
}

function* dialogsRead(known: Known, read: (file: string) => string, exists: (file: string) => boolean, list: (dir: string) => readonly string[]): Generator<void, Dialog[]> {
  const out: { file: string; d: Dialog }[] = [];
  const steps = new Map<string, string | null>(known.quests.flatMap((q) => q.steps.map((s) => [`${q.id}/${s.id}`, s.npc] as const)));
  const byNpc = new Map<string, string>();
  const tiers = known.items ? new Set(known.items.flatMap((it) => it.tiers.map((t) => t.id))) : null;
  for (const file of assetFiles(list, dialogsDir(), "dialog")) {
    const d = readDialogFile(file, parsed(file, read(file)));
    const at = new At(file);
    // (an item named in lower case is a tier of the campaign's: a name that is none is asked of the game at each pick,
    // which knows no such item)
    const tier = (name: string, where: At): void => {
      // (a tier of the campaign's is the items mod's to make: with none in the game the dialog asks; an item of the
      // game's own, written as the game names it, needs no mod)
      if (OWN.test(name)) wants(where, MODS.items, `the tier "${name}" (an item of the game's own, Item_Bottle, needs no items mod)`);
      if (tiers && OWN.test(name) && !tiers.has(name)) where.fail(`"${name}" is no tier of the campaign's items`);
    };
    // (a talk hangs on an NPC of the campaign's: a new one (`look`) is the NPCs mod's to make, so with none in the game
    // its dialog has no one to be said by, and asks; a character of the game's taken (`takes`) is the game's own, its
    // talk a patch of its schedule file, so it needs no NPCs mod)
    const npc = known.npcs.find((n) => n.id === d.npc);
    if (!npc?.takes) wants(at.field("npc"), MODS.npcs, `the dialog of the NPC "${d.npc}" (a new character's talk; one of the game's characters taken, "takes", needs no NPCs mod)`);
    if (!npc) at.field("npc").fail(`no NPC "${d.npc}" in data/npcs`);
    if (d.turn !== undefined && !npc!.takes) at.field("turn").fail(`${d.npc} is a new character (its "look"): its talk turns it to Link already; "turn" is for a character of the game's taken ("takes")`);
    if (d.while !== undefined && !npc!.takes) at.field("while").fail(`${d.npc} is a new character (its "look"): its talk is this dialog alone; "while" is for a character of the game's taken ("takes"), its own talk kept while the flag is clear`);
    const folder = file.split("/").at(-2);
    if (folder !== d.npc) at.field("npc").fail(`a dialog is in its NPC's folder: this one is in ${dialogsDir()}/${folder}, not ${dialogsDir()}/${d.npc}`);
    const other = byNpc.get(d.npc);
    if (other) at.field("npc").fail(`${other} is "${d.npc}"'s dialog already: one dialog an NPC`);
    byNpc.set(d.npc, file);
    // (its id names its lines' labels and its triggers' counts, `:said.<id>.<trigger>`: its folder's name, as its
    // NPC's, so no two dialogs share one)
    if (d.id !== folder) at.field("id").fail(`a dialog's id is its folder's name: "${folder}", not "${d.id}"`);
    // (the game's show plays the NPC's one show: it does not say which item was shown, so the triggers said there
    // answer one item)
    const shown = [...new Set(d.triggers.flatMap((t) => (t.when.shown !== undefined ? [t.when.shown] : [])))];
    if (shown.length > 1) at.field("triggers").fail(`answers ${shown.length} items shown (${shown.join(", ")}): an NPC's show answers one item (its triggers may differ by their other requirements)`);
    d.triggers.forEach((t, i) => {
      const ta = at.field("triggers").index(i);
      for (const k of ["step", "waiting"] as const) {
        const s = t.when[k];
        if (s === undefined) continue;
        // (a quest's step is the quests mod's: with none in the game no step is done or waited on, and the trigger asks)
        wants(ta.field("when").field(k), MODS.quests, `the quest step "${s}"`);
        if (!steps.has(s)) ta.field("when").field(k).fail(`no step "${s}" in data/quests`);
        // (a step done by itself (no NPC) may be waited on by any NPC: its words while the quest waits on it)
        else if (steps.get(s) !== d.npc && !(k === "waiting" && steps.get(s) === null)) ta.field("when").field(k).fail(`"${s}" is ${steps.get(s) ?? "no NPC"}'s step, not ${d.npc}'s`);
      }
      // (a taken character's day is the NPCs mod's schedule patch: with no NPCs mod it is the game's own, whose
      // actions have no ids; and the game walks it, telling no one where it is going)
      if (npc!.takes && t.when.at !== undefined) wants(ta.field("when").field("at"), MODS.npcs, `the action "${t.when.at}" of ${d.npc}'s day (its "day", which the NPCs mod gives the character)`);
      if (npc!.takes && t.when.going !== undefined) ta.field("when").field("going").fail(`${d.npc} is a character of the game's (its "takes"): the game walks it and does not say where it is going; "at" holds once it is there`);
      // (the game's show plays the character's ShowItemReplaceEventParam: a new character's copies get theirs from the
      // NPCs mod, a character of the game's taken from this dialog's own mod with its talk, in place of its own show)
      for (const k of ["at", "going"] as const) {
        const place = t.when[k];
        if (place !== undefined && !npc!.day.some((a) => a.id === place)) {
          ta.field("when").field(k).fail(`${d.npc}'s day has no action "${place}" (an action's "id" in its npc.json; a hider's spots are "hide")`);
        }
      }
      // (a round won is the minigames mod's to tell: with none in the game no prize is ever owed, and the trigger asks)
      if (t.when.won !== undefined) wants(ta.field("when").field("won"), MODS.minigames, `a prize of the minigame "${t.when.won}" told in a talk`);
      if (t.when.won !== undefined && npc!.talk?.minigame !== t.when.won) {
        ta.field("when").field("won").fail(`${d.npc} hosts ${npc!.talk?.minigame ? `"${npc!.talk.minigame}"` : "no minigame"}, not "${t.when.won}" (its npc.json's talk.minigame)`);
      }
      if (t.when.won !== undefined && t.ask) ta.field("ask").fail("a minigame's prize is given, not asked for");
      // (a prize is owed until its trigger is said: one passed over once used would leave it owed for good)
      if (t.when.won !== undefined && t.uses > 0) ta.field("uses").fail("a minigame's prize is told each time it is won: no uses");
      for (const name of Object.keys(t.when.has ?? {})) tier(name, ta.field("when").field("has"));
      (t.when.lacks ?? []).forEach((name, j) => tier(name, ta.field("when").field("lacks").index(j)));
      (t.when.wearing ?? []).forEach((name, j) => tier(name, ta.field("when").field("wearing").index(j)));
      if (t.when.shown !== undefined) tier(t.when.shown, ta.field("when").field("shown"));
      t.does.gives.forEach((g, j) => {
        if (g.item) tier(g.item, ta.field("does").field("gives").index(j).field("item"));
      });
      t.inquiries.forEach((q, j) => {
        if (q.sound && !exists(q.sound)) ta.field("inquiries").index(j).field("sound").fail(`${q.sound} is not in the campaign`);
      });
      for (const k of ["declined", "short"] as const) {
        (t.ask?.[k] ?? []).forEach((q, j) => {
          if (q.sound && !exists(q.sound)) ta.field("ask").field(k).index(j).field("sound").fail(`${q.sound} is not in the campaign`);
        });
      }
    });
    out.push({ file, d });
    yield;
  }
  // (an NPC that sells or hosts in its talk: its sale follows its dialog's words and a round its question's yes, so
  // without them its shop or its minigame is never reached, with nothing said of it)
  for (const npc of known.npcs) {
    if (!npc.talk) continue;
    const what = npc.talk.shop ? `sells "${npc.talk.shop}"` : `hosts "${npc.talk.minigame}"`;
    const own = out.find(({ d }) => d.npc === npc.id);
    const where = new At(own?.file ?? `${dialogsDir()}/${npc.id}/dialog.json`);
    if (!own) where.fail(`${npc.id} ${what} in its talk (its npc.json's talk) and has no dialog: it wants its words here`);
    else if (npc.talk.minigame && !own.d.triggers.some((t) => t.ask && t.when.step === undefined)) {
      where.field("triggers").fail(`${npc.id} ${what}: a round starts at the yes of a question, so one of its triggers asks ("ask"), on no quest step`);
    }
  }
  // (a step of a campaign NPC's with nothing said: its NPC would do it in silence)
  for (const [s, npc] of steps) {
    if (npc === null || !known.npcs.some((n) => n.id === npc)) continue;
    const said = out.some(({ d }) => d.npc === npc && d.triggers.some((t) => t.when.step === s));
    if (!said) new At(byNpc.get(npc) ?? `${dialogsDir()}/${npc}/dialog.json`).fail(`the step "${s}" is ${npc}'s: its dialog wants a trigger on it ("when": { "step": "${s}" })`);
  }
  return out.map((r) => r.d);
}
