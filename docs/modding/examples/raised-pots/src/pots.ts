// What Raised Pots' entry keeps for its content module (content.remember), the key and the shape both read.

/** The key the pots are kept under. */
export const KEY = "pots";

/** One pot as the entry read it from the player's own game: its map file, its placement id and where it stands. */
export type Pot = { readonly file: string; readonly id: string; readonly position: readonly [number, number, number] };
