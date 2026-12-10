// The campaign's flags: its own (`:SmithDone`, a quest's step done, an offer's purchases), kept with the playthrough
// by the flags submod (game/mods/campaign-flags: system/campaign-flags, which every system shares them through), and the
// game's by their names (game.flags, read only here). Data names them; nothing declares them ahead: a flag never set
// reads 0.
//
// A call to another mod is asynchronous, a system reads its flags in its frame: this keeps a copy, filled from the
// submod's `all` at the start and at each change of playthrough (its `reset`), kept current by its `changed`, and
// written at once by `setFlag` (then sent to the submod). Until the copy is filled, `setFlag` writes nothing (false, as
// with no playthrough): a system never counts a step over flags it has not read yet.
//
// A mod that uses this names the flags submod in its `dependencies`, optional (`"? <its id> >= 0.1.0"`), and holds
// `state.read` (the game's flags, the title screen) and `storage` (a load is heard as it happens: nothing is written
// over the playthrough left meanwhile).
//
// With no flags mod in the game (not installed, or off: ../data/siblings.ts) the mod runs and keeps nothing: the copy is
// ready at once and empty, so every campaign flag reads unset (0), `setFlag` refuses (false) and the log says so once.
// What waits for the flags does not wait; what a flag would have kept (a step done, a purchase) is not kept. The game's
// own flags read as always.
//
// Set a flag through `setFlag` here, not through the flags submod's own export `set`: the export does not know the
// title screen (it holds `storage` alone) and takes a flag there, which may still be there in the playthrough begun
// next; `setFlag` refuses there. A mod that calls the export itself checks the game's mode first.
//
// The game's own flags (its story's switches and counters, by their names) are read here as always, and are written
// only through `setGameFlag`, by a mod that holds `state.write` and for a file that says it writes them (the user's
// rule: opt-in per file, the structure's docs warning that a story flag can skip or replay the game's events). Inside
// the campaign's saves only: a campaign's submods run in its playthroughs alone. `watchFlag` hears a change of either
// kind of flag.

import { flagChanged, flags as game, state } from "longshot/game";
import * as log from "longshot/log";
import { event, load } from "longshot/mods";
import { save } from "longshot/storage";
import { MODS } from "../data/mods.ts";
import { there } from "../data/siblings.ts";

const LIB = MODS.flags;

/** The flags mod is in this game. Without it (said once here): every campaign flag unset, none set. */
const here = there(LIB, "keeping the campaign's flags (each reads unset, none is set)");

type Lib = {
  all(): Promise<{ readonly [name: string]: number }>;
  set(name: string, value: number): Promise<boolean>;
};
// (loaded, not imported: the campaign's tests import the systems' modules on their own, where no mod is a dependency)
let lib: Promise<Lib | null> | null = null;
const flagsLib = (): Promise<Lib | null> => (lib ??= (load(LIB) as Promise<Lib | null>).catch(() => null));
const all = async (): Promise<{ readonly [name: string]: number }> => {
  const l = await flagsLib();
  if (!l) throw new Error(`${LIB} is not running`);
  return l.all();
};
const set = async (name: string, value: number): Promise<boolean> => (await flagsLib())?.set(name, value) ?? false;

let copy: { [name: string]: number } = {};
/** The copy is the playthrough's (filled since the last change of playthrough). */
let ready = false;
/** Writes sent and not yet heard back: an older `changed` does not undo a newer write. */
const sent = new Map<string, number>();
/** Bumped at each refill, so an older `all` answering late is dropped. */
let generation = 0;

function fill(flags: { readonly [name: string]: number }): void {
  copy = { ...flags, ...Object.fromEntries(sent) };
  ready = true;
}

/** Said once: the flags submod does not answer. */
let unanswered = false;

function refill(): void {
  // (no flags mod: the copy is the empty one, ready)
  if (!here) return void fill({});
  const g = ++generation;
  ready = false;
  all().then(
    (flags) => g === generation && fill(flags),
    () => {
      // (the submod is not running, or stopped: the copy stays not ready, so no write is taken nor said to be kept,
      // and what waits for the flags waits)
      if (unanswered) return;
      unanswered = true;
      log.warn(`flags: ${LIB} does not answer: the flags this mod sets are kept nowhere, and each reads as it last was (0 from its start)`);
    },
  );
}

/** A write the flags submod did not keep (it answered false, or the call failed): no longer waited for, and the
 *  playthrough's flags read again, so the copy is what is kept. */
function notKept(name: string, value: number): void {
  if (sent.get(name) === value) sent.delete(name);
  refill();
}

event<{ name: string; value: number }>(`${LIB}:changed`).on(({ name, value }) => {
  const mine = sent.get(name);
  if (mine !== undefined) {
    if (mine !== value) return; // (an older write of ours; the newer is on its way)
    sent.delete(name);
  }
  copy[name] = value;
});
event<{ flags: { readonly [name: string]: number } }>(`${LIB}:reset`).on(({ flags }) => {
  generation++;
  sent.clear();
  fill(flags);
});
try {
  // (another playthrough: heard here at the frame's acquire phase, before the submod's reset, so nothing is written
  //  over the old copy meanwhile; a mod without storage waits for the reset alone)
  save.loaded.on(() => {
    if (!here) return;
    generation++;
    ready = false;
  });
} catch {
  // (no storage permission)
}
refill();

/** The copy has the playthrough's flags (false for the first frames, and after a load until the submod says; with no
 *  flags mod in the game, true at once: the empty copy is all there is). */
export function flagsReady(): boolean {
  return ready;
}

/** A flag's value: the campaign's own by `:id`, else the game's by its name; 0 for one never set or not known. */
export function getFlag(name: string): number {
  if (name.startsWith(":")) return copy[name] ?? 0;
  try {
    return game.get(name);
  } catch {
    return 0;
  }
}

/** A name the flags submod keeps (its store's rule, game/mods/campaign-flags/src/store.ts): ":" then a letter, then letters,
 *  digits, "_", "-" and ".", at most 64 after the ":". */
const NAME = /^:[A-Za-z][A-Za-z0-9_.-]{0,63}$/;

/** Said once: a flag set with no flags mod is kept nowhere. */
let saidRefused = false;

function refused(name: string): false {
  if (!saidRefused) {
    saidRefused = true;
    log.info(`flags: "${name}" is not set, nor any flag after it: no flags mod (${LIB}) is in this game to keep it`);
  }
  return false;
}

/** Whether the campaign's flags are kept at all: the flags mod is in this game. Without it every flag reads unset and
 *  `setFlag` refuses; a system asks this to say what it then does not keep. */
export function flagsKept(): boolean {
  return here;
}

/** One of the campaign's own flags set (`:id`, to a whole number of 32 bits), kept when the game saves. False when
 *  there is no playthrough to keep it in (the title screen), its flags are not read yet, or no flags mod is in the game
 *  (said once in the log). A new game has no slot
 *  until its first save: its flags are the playthrough's all the same. A name or a value the flags submod does not
 *  keep throws here, as it is set (it would be refused there a frame later, and lost at the next load).
 *  This, not the flags submod's export `set`, is how a mod sets a flag: the export takes one on the title screen too
 *  (call it only after checking the game's mode yourself). */
export function setFlag(name: string, value: number): boolean {
  if (!name.startsWith(":")) throw new Error(`${name}: the campaign writes its own flags only (":id")`);
  if (!NAME.test(name)) throw new Error(`${name}: a campaign flag is ":", a letter, then letters, digits, "_", "-" and ".", at most 64`);
  if (!Number.isInteger(value) || value < -0x80000000 || value > 0x7fffffff) throw new Error(`${name}: ${value} is not a whole number of 32 bits`);
  if (!here) return refused(name);
  if (!ready || state().mode === "title") return false;
  if (copy[name] === value) return true;
  copy[name] = value;
  sent.set(name, value);
  set(name, value).then(
    (kept) => {
      if (!kept) notKept(name, value); // (the playthrough went: read again)
    },
    () => notKept(name, value), // (the submod stopped)
  );
  return true;
}

/** Said once each: a game flag the game refused to write. */
const saidGame = new Set<string>();

/** One of the game's own flags written (its name, `Event.Something`: a switch 0 or 1, a counter, an enum's value hash),
 *  kept when the game saves, in the campaign's playthrough. The mod holds `state.write`, and writes only a flag a data
 *  file says it writes (each structure's `writesGameFlags`): a story flag can skip or replay the game's events. False
 *  when the game is not in play now (try again later), and when the game refuses it: a name it does not have, a flag
 *  it does not let a mod write, a value outside its range (said once in the log, by name). A campaign flag's name
 *  (`:id`) throws: that is `setFlag`'s. */
export function setGameFlag(name: string, value: number): boolean {
  if (name.startsWith(":")) throw new Error(`${name}: a campaign flag is set with setFlag`);
  if (!Number.isInteger(value) || value < -0x80000000 || value > 0xffffffff) throw new Error(`${name}: ${value} is not a whole number of 32 bits`);
  try {
    if (state().mode !== "play") return false;
    if (game.get(name) === value) return true;
    return game.set(name, value);
  } catch (e) {
    if (!saidGame.has(name)) {
      saidGame.add(name);
      log.warn(`flags: the game's flag ${name} is not written (${e instanceof Error ? `${e.name}: ${e.message}` : String(e)})`);
    }
    return false;
  }
}

/** A flag set, either kind: the campaign's own (`:id`) by `setFlag`, the game's (its name) by `setGameFlag`. A caller
 *  that writes the game's checks first that its file says so. */
export const setAnyFlag = (name: string, value: number): boolean => (name.startsWith(":") ? setFlag(name, value) : setGameFlag(name, value));

/** Told each change of one flag, either kind, with its value now: the campaign's own (`:id`) as the flags submod keeps
 *  it (a set; not a load, which `flagsReady` and a read tell), the game's (its name) as the game's `flagChanged`
 *  sees it (once a frame; the first read tells nothing). A game name the game does not have, or a mod without
 *  `state.read`, is told nothing (said once in the log). `off()` stops it. */
export function watchFlag(name: string, listener: (value: number) => void): { off(): void } {
  if (name.startsWith(":")) {
    const sub = event<{ name: string; value: number }>(`${LIB}:changed`).on((e) => {
      if (e.name === name) listener(e.value);
    });
    return { off: () => sub.off() };
  }
  try {
    const sub = flagChanged.on((e) => listener(e.value), { flag: name });
    return { off: () => sub.off() };
  } catch (e) {
    if (!saidGame.has(name)) {
      saidGame.add(name);
      log.warn(`flags: the game's flag ${name} is not watched (${e instanceof Error ? `${e.name}: ${e.message}` : String(e)})`);
    }
    return { off: () => {} };
  }
}
