// The published declarations of system/progress 0.2.0, written by Longshot.exe mod types --lib from its manifest's "exports".
// A call to another mod is asynchronous: each export returns a Promise (docs/modding/mods-together.md).
declare module "mod:system/progress" {
  /** For other mods (an achievements mod): done and all of each kind of line (chests, Pieces of Heart, Gold Skulltulas,
   *   story steps...), in the whole game and area by area as the window lists them, and the story's current chapter (0 the
   *   first); null with no save loaded, an error when Progress's catalogue cannot be read. The game's values read last,
   *   at most 3 s old: a call reads the game again when they are older (about a millisecond, counted to the caller), else
   *   starts a read (one a second at most, whatever the calls), whose change of a count the event "changed" tells. Needs
   *   the caller's state.read (PermissionError without it). `heart` counts the bosses' Heart Containers with the Pieces
   *   of Heart. */
  export function totals(): Promise<Awaited<Promise<{ chapter: number; all: Record<string, { done: number; total: number; }>; areas: Record<string, Record<string, { done: number; total: number; }>>; } | null>>>;
}
