// A campaign's edit of one of the game's maps (data/mapedits/<id>/mapedit.json, `flame.mapedit/1`: the maps submod's
// docs/mapedit.md): its placements removed, moved, turned, sized or made another actor, and new ones added, each named
// by its `Hash`, as Longshot's placement patches name them (its docs/modding/files.md, "Placements in a map"). Written
// by the catalog submod's Blender tool (game/campaign-tools/catalog/tools/game_map.py) from a working copy of the game map; the game's
// terrain, collision and baked light stay the game's. The maps submod's content part gives each layer's ops to
// longshot/content's `patch` (`patchesOf`).

import files from "../data/files.ts";

import { At, GAME_NAME, ID, type Json, type Versions, assetFiles, dataDir, list, number, object, readFile, text, parsed } from "../data/read.ts";

/** The folder of the campaign's edits of game maps, in its data folder. */
export const MAPEDITS = "mapedits";

export type Layer = "static" | "dynamic";
export const LAYERS: readonly Layer[] = ["static", "dynamic"];

/** One op of Longshot's placement patch. */
export type PlacementOp =
  | { readonly op: "remove"; readonly hash: string }
  | { readonly op: "set"; readonly hash: string; readonly path: "Translate" | "Rotate" | "Scale" | "Gyaml"; readonly value: Json }
  | { readonly op: "add"; readonly hash: string; readonly value: { readonly Gyaml: string; readonly Translate: readonly number[]; readonly Rotate: readonly number[]; readonly Scale: readonly number[] } };

export type MapEdit = {
  readonly id: string;
  /** The game map it changes (`KakarikoVillage_Child`, as `mod data --lists maps` names it). */
  readonly map: string;
  /** A map of the campaign's own made of that game map's files (`as`, its id: Longshot's content.map `from`), the edit
   *  applied to it; the game's map stays as it is. Left out, the edit is the game map's own. */
  readonly as?: string;
  readonly ops: { readonly [layer in Layer]: readonly PlacementOp[] };
};

/** A game map's name: its folder, then its age and variant (`KakarikoVillage_Adult_Alternative`). */
const MAP_NAME = /^[A-Z][A-Za-z0-9]*(_[A-Za-z0-9]+)*$/;
const HASH = /^0x[0-9a-f]{1,16}$/;
/** A map of the campaign's own's id, as content.map takes one: a capital, then letters and digits. */
const OWN = /^[A-Z][A-Za-z0-9]{0,31}$/;

function three(v: Json | undefined, at: At): number[] {
  return list(v, at, { min: 3, max: 3 }).map((x, i) => number(x, at.index(i)));
}

function opOf(v: Json, at: At): PlacementOp {
  const o = object(v, at, ["op", "hash", "path", "value"]);
  const hash = text(o.hash, at.field("hash"), { pattern: HASH });
  switch (o.op) {
    case "remove":
      return { op: "remove", hash };
    case "set": {
      const path = text(o.path, at.field("path"));
      if (path === "Gyaml") return { op: "set", hash, path, value: text(o.value, at.field("value"), { pattern: GAME_NAME }) };
      if (path !== "Translate" && path !== "Rotate" && path !== "Scale") return at.field("path").fail("wants Translate, Rotate, Scale or Gyaml");
      return { op: "set", hash, path, value: three(o.value, at.field("value")) };
    }
    case "add": {
      const w = object(o.value, at.field("value"), ["Gyaml", "Translate", "Rotate", "Scale"]);
      const va = at.field("value");
      return {
        op: "add", hash, value: {
          Gyaml: text(w.Gyaml, va.field("Gyaml"), { pattern: GAME_NAME }),
          Translate: three(w.Translate, va.field("Translate")),
          Rotate: w.Rotate === undefined ? [0, 0, 0] : three(w.Rotate, va.field("Rotate")),
          Scale: w.Scale === undefined ? [1, 1, 1] : three(w.Scale, va.field("Scale")),
        },
      };
    }
    default:
      return at.field("op").fail("wants remove, set or add");
  }
}

export const MAPEDIT: Versions<MapEdit> = {
  structure: "mapedit",
  current: 1,
  migrate: {},
  read(o, at) {
    object(o, at, ["format", "id", "map", "as", "static", "dynamic"]);
    const id = text(o.id, at.field("id"), { pattern: ID });
    const map = text(o.map, at.field("map"), { pattern: MAP_NAME });
    const as = o.as === undefined ? undefined : text(o.as, at.field("as"), { pattern: OWN });
    const ops = {} as { [layer in Layer]: PlacementOp[] };
    for (const layer of LAYERS) {
      const la = at.field(layer);
      ops[layer] = o[layer] === undefined ? [] : list(o[layer], la).map((v, i) => opOf(v, la.index(i)));
      const seen = new Set<string>();
      for (const [i, op] of ops[layer].entries()) {
        const key = op.op === "set" ? `${op.hash} ${op.path}` : op.hash;
        if (seen.has(key)) la.index(i).fail(`changes ${key} twice`);
        seen.add(key);
      }
    }
    return as === undefined ? { id, map, ops } : { id, map, as, ops };
  },
};

export function readMapEditFile(file: string, value: Json): MapEdit {
  const e = readFile(MAPEDIT, file, value);
  const folder = file.split("/").slice(-2, -1)[0];
  if (folder !== undefined && file.includes("/") && folder !== e.id) new At(file).field("id").fail(`is "${e.id}", its folder "${folder}"`);
  return e;
}

/** Every edit of a game map the campaign has (a broken one throws, naming the file). */
export function readMapEdits(): MapEdit[] {
  // (a campaign with no edit has no folder of them: files.list throws NotFoundError; files.exists is for files)
  let listed: readonly string[];
  try {
    listed = files.list(dataDir(MAPEDITS));
  } catch (e) {
    if (e instanceof Error && e.name === "NotFoundError") return [];
    throw e;
  }
  return assetFiles(() => listed, dataDir(MAPEDITS), "mapedit").map((file) => readMapEditFile(file, parsed(file, files.textSync(file))));
}

/** A game map's folder under `Banc/`: its name without its age and variant (`KakarikoVillage_Adult_Alternative` is in
 *  `KakarikoVillage`), as `mod catalog` finds it. */
export function mapFolder(map: string): string {
  return map.replace(/_(Alternative|MQ)$/, "").replace(/_(Child|Adult)$/, "");
}

/** An edit's patches, as longshot/content's `patch` takes them: one a layer that has ops, its target that layer's
 *  file of the game map, or of its copy when the edit has `as` (`own`: the copy's game name, `M<word>_<as>`, which
 *  content.map gave: its file in `Banc/<word>/`). Its ops name the game map's hashes either way (Longshot moves the
 *  copy's baked bodies with them, then makes its hashes its own). */
export function patchesOf(e: MapEdit, own?: string): { target: string; description: string; placements: PlacementOp[] }[] {
  const folder = own === undefined ? mapFolder(e.map) : own.split("_")[0];
  const name = own ?? e.map;
  return LAYERS.filter((l) => e.ops[l].length).map((l) => ({
    target: `Banc/${folder}/${name}_${l === "static" ? "Static" : "Dynamic"}.bcett.byml.zs`,
    description: `${e.id}: the campaign's changes to ${own === undefined ? e.map : `${own} (a copy of ${e.map})`}'s ${l} placements`,
    placements: [...e.ops[l]],
  }));
}
