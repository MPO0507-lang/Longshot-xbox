// The campaign's flags, shared by its systems: kept in this mod's storage.save (key "flags", by id), so the game's save keeps
// them with the playthrough and a load brings them back. The others call `all` (the playthrough's flags, at their start)
// and `set`; they hear `changed` (a flag set: { name, value }) and `reset` (the playthrough changed: a load, a new
// game, the title: { flags }), and keep a copy of their own to read in their frame (the shared package's client,
// game/campaign-lib/src/flags/client.ts, which also refuses a write on the title screen: this mod holds `storage`
// alone and does not know it).

import { event } from "longshot/mods";
import { save } from "longshot/storage";

import { type Flags, flagsOf, isName, isValue, storedOf } from "./store.ts";

const KEY = "flags";

/** Heard by the others as "system/campaign-flags:changed". */
const changed = event<{ name: string; value: number }>("changed");
/** Heard by the others as "system/campaign-flags:reset": every flag, as the playthrough now has them. */
const reset = event<{ flags: Flags }>("reset");

/** The playthrough's flags: name (":id") to value; {} when none is set, as on the title screen. */
export function all(): { readonly [name: string]: number } {
  return flagsOf(save.get(KEY));
}

/** A flag set (":id" to a whole number of 32 bits), kept when the game saves. False when the game's data refuses it
 *  (its quota). A new game has no slot until its first save: its flags are the playthrough's all the same. On the
 *  title screen there is no playthrough, and the game's data is there all the same: a flag set there is kept in it, and
 *  may still be there in the playthrough begun next (a caller checks `game.state().mode` first, as the shared client
 *  does). */
export function set(name: string, value: number): boolean {
  if (!isName(name)) throw new Error(`${name}: a campaign flag is ":" and its id`);
  if (!isValue(value)) throw new Error(`${name}: ${value} is not a whole number of 32 bits`);
  const now = all();
  if (now[name] === value) return true;
  try {
    save.set(KEY, storedOf({ ...now, [name]: value }));
  } catch {
    return false;
  }
  changed.emit({ name, value });
  return true;
}

save.loaded.on(() => reset.emit({ flags: all() }));
