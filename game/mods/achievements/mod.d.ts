// The published declarations of system/achievements 0.2.0, written by Longshot.exe mod types --lib from its manifest's "exports".
// A call to another mod is asynchronous: each export returns a Promise (docs/modding/mods-together.md).
declare module "mod:system/achievements" {
  /** Registers a Green, Blue or Red Rupee achievement for the calling mod and returns its full id.
   *  Use a permanent local id of up to 64 characters. Start with a lowercase letter or digit and use
   *  lowercase letters, digits, hyphens or underscores. Registering the same id updates the definition.
   *  Supply localized titles of up to 100 characters and descriptions and hints of up to 360 characters.
   *  The target defaults to 1. Counters are shown by default for targets above 1.
   *  Hidden achievements display their optional hint until earned. */
  export function register(definition: { readonly id: string; readonly tier: "green" | "blue" | "red"; readonly title: string; readonly description: string; readonly target?: number; readonly track?: boolean; readonly hidden?: boolean; readonly hint?: string; }): Promise<Awaited<string>>;
  /** Reports the absolute count for a registered local id. Returns false while achievements are disabled.
   *  Reaching the target saves the unlock to the player profile. Throws QuotaError if its unlock history is full. */
  export function reportProgress(id: string, count: number): Promise<Awaited<boolean>>;
}
