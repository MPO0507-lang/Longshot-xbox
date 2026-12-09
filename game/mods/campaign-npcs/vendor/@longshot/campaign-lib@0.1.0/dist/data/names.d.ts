/** A mod's word: "M" and the FNV-1a 32 of its id (Longshot's content plan `word`). */
export declare function word(modId: string): string;
/** The game's hash of a name (MurmurHash3 x86 32, seed 0, over its UTF-8 bytes): a flag's, or an enum value's, as
 *  `game.flags` reads and writes it. */
export declare function hash(name: string): number;
