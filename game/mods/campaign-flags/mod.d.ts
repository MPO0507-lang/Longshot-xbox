// The published declarations of system/campaign-flags 0.1.0, written by Longshot.exe mod types --lib from its manifest's "exports".
// A call to another mod is asynchronous: each export returns a Promise (docs/modding/mods-together.md).
declare module "mod:system/campaign-flags" {
  /** The playthrough's flags: name (":id") to value; {} when none is set, as on the title screen. */
  export function all(): Promise<Awaited<{ readonly [name: string]: number; }>>;
  /** A flag set (":id" to a whole number of 32 bits), kept when the game saves. False when the game's data refuses it
   *   (its quota). A new game has no slot until its first save: its flags are the playthrough's all the same. On the
   *   title screen there is no playthrough, and the game's data is there all the same: a flag set there is kept in it, and
   *   may still be there in the playthrough begun next (a caller checks `game.state().mode` first, as the shared client
   *   does). */
  export function set(name: string, value: number): Promise<Awaited<boolean>>;
}
