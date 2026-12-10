// The maps' looks as the game's own models (game/mods/campaign-maps/docs/map.md, The look as the game's models): each piece of a
// map's look/pieces.json (cut by tools/export_map.py's look_pieces, by material and 16 m cell) is made a model of the
// campaign's on the player's PC: its glTF in a copy of a game model of one rigid shape whose material samples an
// albedo, a normal and a roughness map, those three named the piece's game textures instead (its look set where its
// material names one, a set whose own colour is the tinted one's, else its CmnTex_..._Alb; the _Nrm and _Rgh of the
// same set), and placed where it stands as a static actor. The game draws it with its own
// light, shadows, fog and upscaler; no texture is shipped. The readers, shared: the content module declares the pieces
// (src/game-look.ts), the entry leaves the world layer's look out where the game draws it. A map is drawn so when its
// map.json says `"gameLook": true`, or every map when the setting gameLook is on; else the world layer draws it.
import files from "longshot/files";
import settings from "longshot/settings";

import { formatRefused } from "../data/format.ts";
import type { Vec3 } from "./map.ts";
import type { CampaignMap } from "./read.ts";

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

/** Whether every map's look is the game's models (the setting; read once, at the content stage). */
export const gameLook = (): boolean => settings.get("gameLook") === true;

/** Whether a map's look is the game's models: its map.json says so (a map whose game look is right), or the setting
 *  does for every map. */
export const lookByGame = (m: CampaignMap): boolean => m.data.gameLook === true || gameLook();

/** A map's look pieces (none when its look was not cut: the world layer draws it). */
export function lookPieces(m: CampaignMap): LookPiece[] {
  const dir = m.data.scene.replace(/[^/]*$/, "");
  const path = piecesFile(m);
  if (!files.exists(path)) return [];
  const doc = JSON.parse(files.textSync(path)) as {
    format: string;
    pieces: { file: string; texture: string; color?: string; look?: string; position: number[] }[];
  };
  const refused = formatRefused(doc.format, "look-pieces", 1);
  if (refused) throw new Error(`${path}: format ${doc.format}: ${refused}`);
  // (the exporter's file: checked all the same, a piece of the wrong shape named, not a fault further on)
  if (!Array.isArray(doc.pieces)) throw new Error(`${path}: no pieces (export the map again)`);
  doc.pieces.forEach((p, k) => {
    const ok = p !== null && typeof p === "object" && typeof p.file === "string" && typeof p.texture === "string" &&
      Array.isArray(p.position) && p.position.length === 3 && p.position.every((v) => typeof v === "number" && Number.isFinite(v));
    if (!ok) throw new Error(`${path}: pieces[${k}] wants a file, a texture and a position of three numbers (export the map again)`);
  });
  return doc.pieces.map((p) => ({
    file: dir + p.file,
    texture: p.texture,
    ...(p.color ? { color: p.color } : {}),
    ...(p.look ? { look: p.look } : {}),
    position: [p.position[0], p.position[1], p.position[2]] as Vec3,
  }));
}

/** A map's look/pieces.json, there once the exporter cut its look. */
const piecesFile = (m: CampaignMap): string => `${m.data.scene.replace(/[^/]*$/, "")}look/pieces.json`;

/** Whether the game draws a map's look (the setting on, its look cut): the world layer then leaves it. Only whether
 *  the pieces are there, not read: the entry asks it in a game listener, where a file may not be read. */
export const drawnByGame = (m: CampaignMap): boolean => lookByGame(m) && files.exists(piecesFile(m));
