// The published declarations of system/campaign-maps 0.1.0, written by Longshot.exe mod types --lib from its manifest's "exports".
// A call to another mod is asynchronous: each export returns a Promise (docs/modding/mods-together.md).
declare module "mod:system/campaign-maps" {
  /** Link taken to a campaign map's arrival (`arrival`, else the map's first): true once he is there (shared/names.ts
   *   says which map he is in). Another mod's call: it needs `state.write` (the game's travel), else PermissionError. */
  export function goTo(map: string, arrival?: string | null): Promise<Awaited<Promise<boolean>>>;
  /** The maps as laid out (shared/laid.ts), for the mods placing things in them: null when none was read. */
  export function laid(): Promise<Awaited<Promise<{ readonly places: readonly (readonly [string, { readonly game: string; readonly offset: readonly [number, number, number]; readonly turn: number; readonly members: readonly string[]; }])[]; readonly grounds: readonly { readonly id: string; readonly x0: number; readonly x1: number; readonly z0: number; readonly z1: number; }[]; readonly walks?: readonly (readonly [string, readonly { readonly name: string; readonly points: readonly (readonly [number, number, number])[]; readonly closed: boolean; }[]])[]; readonly ways?: readonly (readonly [string, { readonly exits: readonly { readonly to: string; readonly start: string; readonly at: readonly [number, number, number]; }[]; readonly arrivals: readonly { readonly name: string; readonly at: readonly [number, number, number]; }[]; readonly seams: readonly { readonly to: string; readonly at: readonly [number, number, number]; }[]; }])[]; } | null>>>;
  /** A music in the place of the map's music, wherever Link is (a file of the campaign's data folder: a minigame's round's,
   *   `minigames/<id>/round.ogg`), the map's ambient going on under it; null brings the map's music back. Another mod's
   *   call: the minigames' rounds; it needs `audio` of its caller, else PermissionError. False when the file is not there
   *   or no map was read. */
  export function music(file: string | null): Promise<Awaited<Promise<boolean>>>;
  /** A room of a campaign map (game/mods/campaign-maps/docs/map.md, Rooms) asked from another mod: shown or hidden, posed (its pivot
   *   moved, turned about it), one of its animations played, stopped or scrubbed; what it is now. Throws, in words, for a
   *   map or room or animation there is not. It needs `gfx.world` of its caller (the room is drawn), else PermissionError. */
  export function room(map: string, name: string, ask: { readonly shown?: boolean; readonly pose?: { readonly move?: readonly [number, number, number]; readonly yaw?: number; readonly pitch?: number; readonly roll?: number; }; readonly play?: { readonly anim: string; readonly at?: number; readonly rate?: number; readonly loop?: boolean; } | null; readonly scrub?: { readonly anim: string; readonly at: number; }; }): Promise<Awaited<Promise<{ readonly map: string; readonly room: string; readonly shown: boolean; readonly loaded: boolean; readonly pose: { readonly move: readonly [number, number, number]; readonly yaw: number; readonly pitch: number; readonly roll: number; }; readonly playing: { readonly anim: string; readonly t: number; readonly rate: number; readonly loop: boolean; } | null; readonly anims: readonly string[]; }>>>;
  /** Every room of the campaign's maps as it is now. */
  export function rooms(): Promise<Awaited<Promise<{ readonly map: string; readonly room: string; readonly shown: boolean; readonly loaded: boolean; readonly pose: { readonly move: readonly [number, number, number]; readonly yaw: number; readonly pitch: number; readonly roll: number; }; readonly playing: { readonly anim: string; readonly t: number; readonly rate: number; readonly loop: boolean; } | null; readonly anims: readonly string[]; }[]>>>;
}
