import files from "longshot/files";
import settings from "longshot/settings";
import { formatRefused } from "../data/format.js";
export const gameLook = () => settings.get("gameLook") === true;
export const lookByGame = (m) => m.data.gameLook === true || gameLook();
export function lookPieces(m) {
    const dir = m.data.scene.replace(/[^/]*$/, "");
    const path = piecesFile(m);
    if (!files.exists(path))
        return [];
    const doc = JSON.parse(files.textSync(path));
    const refused = formatRefused(doc.format, "look-pieces", 1);
    if (refused)
        throw new Error(`${path}: format ${doc.format}: ${refused}`);
    if (!Array.isArray(doc.pieces))
        throw new Error(`${path}: no pieces (export the map again)`);
    doc.pieces.forEach((p, k) => {
        const ok = p !== null && typeof p === "object" && typeof p.file === "string" && typeof p.texture === "string" &&
            Array.isArray(p.position) && p.position.length === 3 && p.position.every((v) => typeof v === "number" && Number.isFinite(v));
        if (!ok)
            throw new Error(`${path}: pieces[${k}] wants a file, a texture and a position of three numbers (export the map again)`);
    });
    return doc.pieces.map((p) => ({
        file: dir + p.file,
        texture: p.texture,
        ...(p.color ? { color: p.color } : {}),
        ...(p.look ? { look: p.look } : {}),
        position: [p.position[0], p.position[1], p.position[2]],
    }));
}
const piecesFile = (m) => `${m.data.scene.replace(/[^/]*$/, "")}look/pieces.json`;
export const drawnByGame = (m) => lookByGame(m) && files.exists(piecesFile(m));
