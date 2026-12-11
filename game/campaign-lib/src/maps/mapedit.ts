// A campaign's edit of one of the game's maps (data/mapedits/<id>/mapedit.json, `flame.mapedit/2`: the maps submod's
// docs/mapedit.md): its placements removed, moved, turned, sized or made another actor, a parameter of theirs changed
// (`Dynamic/<key>`: a chest's drop, a door's flag), and new ones added, with their parameters or not, each named
// by its `Hash`, as Longshot's placement patches name them (its docs/modding/files.md, "Placements in a map"), and
// placements there only under a flag (`presence`, kept at run time: ../data/keep-presence.ts). Written
// by the catalog submod's Blender tool (game/campaign-tools/catalog/tools/game_map.py) from a working copy of the game map; the game's
// terrain, collision and baked light stay the game's. The maps submod's content part gives each layer's ops to
// longshot/content's `patch` (`patchesOf`).

import files from "../data/files.ts";

import { At, GAME_NAME, ID, type Json, type Versions, assetFiles, dataDir, list, number, object, readFile, text, parsed } from "../data/read.ts";
import { type Kept, type Presence, placementId, readPresence } from "../data/presence.ts";

/** The folder of the campaign's edits of game maps, in its data folder. */
export const MAPEDITS = "mapedits";

export type Layer = "static" | "dynamic";
export const LAYERS: readonly Layer[] = ["static", "dynamic"];

/** A value of a placement's parameters (its `Dynamic`): a text, a number or a yes/no, as the game's are. */
export type Param = string | number | boolean;
/** The types Longshot's patch may give a number set in a parameter (files.md: "`type` names another"). */
export const PARAM_TYPES = ["bool", "int", "uint", "float", "int64", "uint64", "double", "string"] as const;
export type ParamType = (typeof PARAM_TYPES)[number];

/** One op of Longshot's placement patch. */
export type PlacementOp =
  | { readonly op: "remove"; readonly hash: string }
  | { readonly op: "set"; readonly hash: string; readonly path: "Translate" | "Rotate" | "Scale" | "Gyaml"; readonly value: Json }
  /** A parameter of the placement (`Dynamic/Drop__DropActor`), its value's type the game's unless `type` names another. */
  | { readonly op: "set"; readonly hash: string; readonly path: `Dynamic/${string}`; readonly value: Param; readonly type?: ParamType }
  | { readonly op: "add"; readonly hash: string; readonly value: { readonly Gyaml: string; readonly Translate: readonly number[]; readonly Rotate: readonly number[]; readonly Scale: readonly number[]; readonly Dynamic?: { readonly [key: string]: Param } } };

export type MapEdit = {
  readonly id: string;
  /** The game map it changes (`KakarikoVillage_Child`, as `mod data --lists maps` names it). */
  readonly map: string;
  /** A map of the campaign's own made of that game map's files (`as`, its id: Longshot's content.map `from`), the edit
   *  applied to it; the game's map stays as it is. Left out, the edit is the game map's own. */
  readonly as?: string;
  readonly ops: { readonly [layer in Layer]: readonly PlacementOp[] };
  /** Placements of the game map there only under a flag (`presence`): kept at run time by the maps submod (a game
   *  placement cannot be given a Presence by a patch yet: ../data/keep-presence.ts). */
  readonly presence?: readonly PlacementPresence[];
};

/** A placement of the game map there only while a flag says so: its `Hash`, the flag, `not` for while it is clear. */
export type PlacementPresence = Presence & { readonly hash: string };

/** A game map's name: its folder, then its age and variant (`KakarikoVillage_Adult_Alternative`). */
const MAP_NAME = /^[A-Z][A-Za-z0-9]*(_[A-Za-z0-9]+)*$/;
const HASH = /^0x[0-9a-f]{1,16}$/;
/** A map of the campaign's own's id, as content.map takes one: a capital, then letters and digits. */
const OWN = /^[A-Z][A-Za-z0-9]{0,31}$/;
/** A parameter's key in a placement's `Dynamic` (`Drop__DropActor`, `IsOpened`), as the game writes it. */
const PARAM_KEY = /^[A-Za-z][A-Za-z0-9_]{0,63}$/;

function param(v: Json | undefined, at: At): Param {
  if (typeof v === "boolean") return v;
  if (typeof v === "number") return number(v, at);
  if (typeof v === "string") return text(v, at, { max: 256 });
  return at.fail("wants a text, a number or true/false (a placement's parameter)");
}

function params(v: Json | undefined, at: At): { [key: string]: Param } {
  if (v === null || v === undefined || typeof v !== "object" || Array.isArray(v)) return at.fail("wants an object, a parameter's key to its value");
  const out: { [key: string]: Param } = {};
  for (const [k, x] of Object.entries(v)) {
    if (!PARAM_KEY.test(k)) at.field(k).fail("is not a parameter's key (letters, digits and _, as the game writes them)");
    out[k] = param(x, at.field(k));
  }
  return out;
}

function three(v: Json | undefined, at: At): number[] {
  return list(v, at, { min: 3, max: 3 }).map((x, i) => number(x, at.index(i)));
}

function opOf(v: Json, at: At): PlacementOp {
  const o = object(v, at, ["op", "hash", "path", "value", "type"]);
  const hash = text(o.hash, at.field("hash"), { pattern: HASH });
  const path = o.op === "set" ? text(o.path, at.field("path")) : undefined;
  const dynamic = path?.startsWith("Dynamic/") === true;
  if (o.type !== undefined && !dynamic) at.field("type").fail("is for a set of a parameter (a Dynamic/<key> path) only");
  switch (o.op) {
    case "remove":
      return { op: "remove", hash };
    case "set": {
      if (path === "Gyaml") return { op: "set", hash, path, value: text(o.value, at.field("value"), { pattern: GAME_NAME }) };
      if (path !== undefined && dynamic) {
        const key = path.slice("Dynamic/".length);
        if (!PARAM_KEY.test(key)) return at.field("path").fail("wants Dynamic/<key>, the key a parameter's (letters, digits and _)");
        const value = param(o.value, at.field("value"));
        if (o.type === undefined) return { op: "set", hash, path: `Dynamic/${key}`, value };
        const type = text(o.type, at.field("type"));
        if (!(PARAM_TYPES as readonly string[]).includes(type)) return at.field("type").fail(`wants one of ${PARAM_TYPES.join(", ")}`);
        return { op: "set", hash, path: `Dynamic/${key}`, value, type: type as ParamType };
      }
      if (path !== "Translate" && path !== "Rotate" && path !== "Scale") return at.field("path").fail("wants Translate, Rotate, Scale, Gyaml or Dynamic/<key>");
      return { op: "set", hash, path, value: three(o.value, at.field("value")) };
    }
    case "add": {
      const w = object(o.value, at.field("value"), ["Gyaml", "Translate", "Rotate", "Scale", "Dynamic"]);
      const va = at.field("value");
      const value = {
        Gyaml: text(w.Gyaml, va.field("Gyaml"), { pattern: GAME_NAME }),
        Translate: three(w.Translate, va.field("Translate")),
        Rotate: w.Rotate === undefined ? [0, 0, 0] : three(w.Rotate, va.field("Rotate")),
        Scale: w.Scale === undefined ? [1, 1, 1] : three(w.Scale, va.field("Scale")),
      };
      // (its parameters only when stated: an actor added without them has the game's defaults)
      return { op: "add", hash, value: w.Dynamic === undefined ? value : { ...value, Dynamic: params(w.Dynamic, va.field("Dynamic")) } };
    }
    default:
      return at.field("op").fail("wants remove, set or add");
  }
}

export const MAPEDIT: Versions<MapEdit> = {
  structure: "mapedit",
  // (2: a placement's parameters, `Dynamic/<key>` sets and an added placement's `Dynamic`; a version-1 file reads as it did)
  current: 2,
  migrate: { 1: (v) => v },
  read(o, at) {
    object(o, at, ["format", "id", "map", "as", "static", "dynamic", "presence"]);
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
    const pa = at.field("presence");
    const presence = o.presence === undefined ? undefined : list(o.presence, pa, { max: 64 }).map((v, i) => {
      const a = pa.index(i);
      const w = object(v, a, ["hash", "flag", "not"]);
      const hash = text(w.hash ?? a.field("hash").fail("wants the placement's Hash (0x and hex digits)"), a.field("hash"), { pattern: HASH });
      const { hash: _, ...rest } = w;
      return { hash, ...readPresence(rest, a) };
    });
    if (presence !== undefined) {
      // (a copy's placements are given hashes of their own: its run-time names are not the game map's)
      if (as !== undefined) pa.fail(`is for the game's ${map} itself: a copy made with "as" has placements of its own ids (not yet)`);
      const seen = new Map<string, number>();
      presence.forEach((p, i) => {
        const other = seen.get(placementId(p.hash));
        if (other !== undefined) pa.index(i).field("hash").fail(`is presence[${other}]'s too: one flag a placement`);
        seen.set(placementId(p.hash), i);
        const removed = LAYERS.some((l) => ops[l].some((op) => op.op === "remove" && placementId(op.hash) === placementId(p.hash)));
        if (removed) pa.index(i).field("hash").fail(`is removed by this edit: a placement removed is never there`);
      });
    }
    const out = as === undefined ? { id, map, ops } : { id, map, as, ops };
    return presence === undefined ? out : { ...out, presence };
  },
};

export function readMapEditFile(file: string, value: Json): MapEdit {
  const e = readFile(MAPEDIT, file, value);
  const folder = file.split("/").slice(-2, -1)[0];
  if (folder !== undefined && file.includes("/") && folder !== e.id) new At(file).field("id").fail(`is "${e.id}", its folder "${folder}"`);
  return e;
}

/** The placements the edits keep there only under a flag (`presence`), as ../data/keep-presence.ts takes them; `on`
 *  says whether one is there now (null: not known yet). */
export function presenceOf(edits: readonly MapEdit[], on: (p: Presence) => boolean | null): Kept[] {
  return edits.flatMap((e) =>
    (e.presence ?? []).map((p) => ({ map: e.map, placement: placementId(p.hash), what: `${e.id} ${p.hash}`, there: () => on(p) })),
  );
}

/** Every edit of a game map the campaign has (a broken one throws, naming the file). `read`: a file's text (the
 *  runtime's, from loadData; the content stage reads at once). */
export function readMapEdits(read: (file: string) => string = files.textSync): MapEdit[] {
  // (a campaign with no edit has no folder of them: files.list throws NotFoundError; files.exists is for files)
  let listed: readonly string[];
  try {
    listed = files.list(dataDir(MAPEDITS));
  } catch (e) {
    if (e instanceof Error && e.name === "NotFoundError") return [];
    throw e;
  }
  return assetFiles(() => listed, dataDir(MAPEDITS), "mapedit").map((file) => readMapEditFile(file, parsed(file, read(file))));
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
