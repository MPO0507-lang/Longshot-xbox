// The published declarations of local/first-person 1.0.0, written by Longshot.exe mod types --lib from its manifest's "exports".
// A call to another mod is asynchronous: each export returns a Promise (docs/modding/mods-together.md).
declare module "mod:system/first-person" {
  /** Asks for the first-person view, for the calling mod. It is on, in play, while any mod's request (or the player's
   *   row) stands; a second call from the same mod changes nothing. The answer says whether it is on now (false while
   *   another mod holds the camera, before Link is in play, or while he aims). */
  export function enable(): Promise<Awaited<boolean>>;
  /** Takes the calling mod's request back. The view goes once no request stands. The answer says whether it is still
   *   on (another mod's request, or the player's row). */
  export function disable(): Promise<Awaited<boolean>>;
  /** Whether the view is on now (wanted, and not given to the game's aim). */
  export function isEnabled(): Promise<Awaited<boolean>>;
}
