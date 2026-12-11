// The published declarations of system/campaign-npcs 0.1.0, written by Longshot.exe mod types --lib from its manifest's "exports".
// A call to another mod is asynchronous: each export returns a Promise (docs/modding/mods-together.md).
declare module "mod:system/campaign-npcs" {
  /** The NPCs spawned where Link is now, by id: their actors' keys. Another mod's call (one that starts after the last
   *   change was told). */
  export function here(): Promise<Awaited<{ [npc: string]: string; }>>;
}
