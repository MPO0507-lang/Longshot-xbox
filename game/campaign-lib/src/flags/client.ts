// The campaign's flags: its own (`:SmithDone`, a quest's step done, an offer's purchases), kept with the playthrough
// by the flags submod (game/mods/campaign-flags: system/campaign-flags, which every system shares them through), and the
// game's by their names (game.flags, read only here). Data names them; nothing declares them ahead: a flag never set
// reads 0.
//
// A call to another mod is asynchronous, a system reads its flags in its frame: this keeps a copy, filled from the
// submod's `all` at the start and at each change of playthrough (its `reset`), kept current by its `changed`, and
// written at once by `setFlag` (then sent to the submod). Until the copy is filled, `setFlag` writes nothing (false, as
// with no playthrough): a system never counts a step over flags it has not read yet.

import { flags as game, state } from "longshot/game";
import { event, load } from "longshot/mods";
import { save } from "longshot/storage";
import { MODS } from "../data/mods.ts";

const LIB = MODS.flags;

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

function refill(): void {
  const g = ++generation;
  ready = false;
  all().then(
    (flags) => g === generation && fill(flags),
    () => {}, // (the submod stopped: the campaign stops with it)
  );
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
    generation++;
    ready = false;
  });
} catch {
  // (no storage permission)
}
refill();

/** The copy has the playthrough's flags (false for the first frames, and after a load until the submod says). */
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

/** One of the campaign's own flags set (`:id`), kept when the game saves. False when there is no playthrough to keep it
 *  in (the title screen), or its flags are not read yet. A new game has no slot until its first save: its flags are the
 *  playthrough's all the same. */
export function setFlag(name: string, value: number): boolean {
  if (!name.startsWith(":")) throw new Error(`${name}: the campaign writes its own flags only (":id")`);
  if (!ready || state().mode === "title") return false;
  if (copy[name] === value) return true;
  copy[name] = value;
  sent.set(name, value);
  set(name, value).then(
    (kept) => {
      if (!kept) refill(); // (the playthrough went: read again)
    },
    () => {},
  );
  return true;
}
