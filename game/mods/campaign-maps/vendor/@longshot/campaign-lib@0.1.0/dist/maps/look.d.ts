import type { Vec3 } from "./map.js";
import type { CampaignMap } from "./read.js";
/** One piece of a map's look: its glTF (a path in the data), the game albedo it wears, its tint (`#rrggbb`, the
 *  Blender material's base colour; none in a look cut before tints were written), the game albedo it wears where the
 *  game draws it (`look`: a set whose own colour is the tinted one's; none: `texture`), where it stands. */
export type LookPiece = {
    readonly file: string;
    readonly texture: string;
    readonly color?: string;
    readonly look?: string;
    readonly position: Vec3;
};
/** Whether a map's look is the game's models: unless its map.json opts out (`"gameLook": false`), on a Longshot that
 *  makes models (the content stage and the entry ask the same, so they agree). */
export declare const lookByGame: (m: CampaignMap) => boolean;
/** A map's look pieces (none when its look was not cut: the world layer draws it). */
export declare function lookPieces(m: CampaignMap): LookPiece[];
/** Whether the game draws a map's look (not opted out, its look cut): the world layer then leaves it. Only whether
 *  the pieces are there, not read: the entry asks it in a game listener, where a file may not be read. */
export declare const drawnByGame: (m: CampaignMap) => boolean;
