// The carriable structure (the quests submod's shared code), "flame.carriable/1" (game/mods/campaign-quests/docs/carriable.md): a
// thing of the campaign's that Link carries in his hands, never in his pouch, the way the game's cuccos are carried:
// the game's own liftable actor (`by`: the game's cucco) hidden, its look the carriable's mesh drawn on it, so lifting
// it, carrying it over his head, gliding down with it, putting it down and throwing it are the game's. A quest's step
// hands it to Link (`hands`: it lies at his feet as the step is done) and another's needs it brought (`needs.brought`:
// put down by the step's NPC while that step is next, and taken: gone from Link's hands and the world). Until then it
// lies where Link left it while he stays in its map, at its `home` after a load or once it is lost (fallen far below
// where he could fetch it).

import files from "../data/files.ts";

import { At, ID, type Json, type Localized, type Versions, assetFiles, dataDir, list, localized, number, object, optional, readFile, text, parsed } from "../data/read.ts";
import { MODS } from "../data/mods.ts";
import { wants } from "../data/siblings.ts";

type Point = readonly [number, number, number];

/** Where a carriable lies until it is carried: a campaign map's id and a point in that map's own metres. */
export type Home = { readonly map: string; readonly at: Point };

export type Carriable = {
  readonly id: string;
  readonly name: Localized;
  /** Its look: a glTF of its folder, drawn on the game's actor (as read: its path in the campaign). */
  readonly mesh: string;
  /** The look's size on the actor and where it sits on the actor's origin (metres, the actor's axes). */
  readonly scale: number;
  readonly offset: Point;
  /** The game's liftable actor it is carried as (the game's cucco: `Animal_Cucco`). */
  readonly by: string;
  readonly home: Home;
  /** How near the step's NPC it is put down to be brought (metres, along the ground). */
  readonly within: number;
  /** How far below where it was lifted it may fall before it is lost (metres): then it lies at its home again. */
  readonly lost: number;
  /** How near Link its actor is let go while it lies (metres): held still farther (a cucco would wander off), let go
   *  nearer, so the game's Pick Up can lift it (a held actor's liftable does not answer). */
  readonly wakes: number;
};

/** A game actor's name. */
const ACTOR = /^[A-Z][A-Za-z0-9_]{0,63}$/;

function point(v: Json, at: At, min = -10000, max = 10000): Point {
  const p = list(v, at, { min: 3, max: 3 }).map((n, i) => number(n, at.index(i), { min, max }));
  return [p[0], p[1], p[2]];
}

function readCarriable(o: { readonly [key: string]: Json }, at: At): Carriable {
  object(o, at, ["format", "id", "name", "mesh", "scale", "offset", "by", "home", "within", "lost", "wakes"]);
  const ha = at.field("home");
  const h = object(o.home ?? ha.fail("wants where it lies until carried"), ha, ["map", "at"]);
  return {
    id: text(o.id, at.field("id"), { pattern: ID, max: 24 }),
    name: localized(o.name ?? at.field("name").fail("wants its name"), at.field("name")),
    mesh: text(o.mesh ?? at.field("mesh").fail("wants its look (a .glb of its folder)"), at.field("mesh"), { pattern: /\.glb$/ }),
    scale: optional(o, "scale", at, (x, a) => number(x, a, { min: 0.05, max: 20 })) ?? 1,
    offset: optional(o, "offset", at, (x, a) => point(x, a, -5, 5)) ?? [0, 0, 0],
    by: optional(o, "by", at, (x, a) => text(x, a, { pattern: ACTOR })) ?? "Animal_Cucco",
    // (a campaign map's id, as data/maps names it: its game name is made of its words, so "meadow-" or "a--b" has none)
    home: { map: text(h.map, ha.field("map"), { pattern: ID, max: 64 }), at: point(h.at, ha.field("at")) },
    within: optional(o, "within", at, (x, a) => number(x, a, { min: 0.5, max: 20 })) ?? 2.5,
    lost: optional(o, "lost", at, (x, a) => number(x, a, { min: 1, max: 1000 })) ?? 15,
    wakes: optional(o, "wakes", at, (x, a) => number(x, a, { min: 0.5, max: 20 })) ?? 3,
  };
}

export const CARRIABLE: Versions<Carriable> = { structure: "carriable", current: 1, migrate: {}, read: readCarriable };

export function readCarriableFile(file: string, value: Json): Carriable {
  const c = readFile(CARRIABLE, file, value);
  // (its mesh read from its folder: the path the runtime loads)
  return { ...c, mesh: `${file.slice(0, file.lastIndexOf("/") + 1)}${c.mesh}` };
}

/** The folder of the campaign's carriables, in its data folder (`dataDir(CARRIABLES)` reads it). */
export const CARRIABLES = "carriables";

/** The campaign's carriables, read: ids each once. */
/** Whether the campaign has carriables (a campaign may have none: no data/carriables folder). */
export function hasCarriables(): boolean {
  try {
    return files.list(dataDir(CARRIABLES)).length > 0;
  } catch {
    return false;
  }
}

/** What a carriable asks of a sibling mod: its home is a place of one of the campaign's maps (the maps mod's). Refused
 *  by name when that mod is not in the game. */
export function carriableAsks(c: Carriable, file: string): void {
  wants(new At(file).field("home").field("map"), MODS.maps, `a carriable's home in the campaign map "${c.home.map}"`);
}

export function readCarriables(read: (file: string) => string = files.textSync): Carriable[] {
  if (!hasCarriables()) return [];
  const out: Carriable[] = [];
  const ids = new Map<string, string>();
  for (const file of assetFiles(files.list, dataDir(CARRIABLES), "carriable")) {
    const c = readCarriableFile(file, parsed(file, read(file)));
    // (its home is a place of one of the campaign's maps, which the maps mod makes and lays out: with none in the game
    // it lies nowhere, and the carriable asks)
    carriableAsks(c, file);
    if (ids.has(c.id)) new At(file).field("id").fail(`the id "${c.id}" is ${ids.get(c.id)}'s too`);
    ids.set(c.id, file);
    out.push(c);
  }
  return out;
}

/** The campaign flag set once a carriable is brought to the step that needs it (its `needs.brought`). */
export const broughtFlag = (id: string): string => `:brought.${id}`;
