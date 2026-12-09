// The maps' gimmicks (flame.gimmicks/1, data/maps/gimmicks.json; game/mods/campaign-maps/docs/map.md#gimmicks): how the game's own switches
// and torches tell the campaign they are on, and what a slingshot shot is. A placement with `on` is a copy of its game
// actor whose behaviour tree, once the actor is on (a floor switch pressed, a torch burning), also sets one of the
// campaign's flags: the tree is the game actor's own, its "on" branch (`node`'s child `link`, the game's `child`) led
// through a new node that runs that child and the flag's set together (maps/content.ts). The recipes name the game's
// trees and their nodes as the game has them; the campaign ships none of the game's bytes. A placement with `shot` sets
// its flag when a slingshot seed Link looses is aimed at it (maps/gimmicks.ts): the game's seed and its ammo, by name.
// `lights` say how one of the game's torches is lit by the campaign (one lit before, and lit again after a load; one lit
// by a flag): the game's own fire put at its flame for a moment, as fire touching it lights it in the game.

import files from "../data/files.ts";

import { At, GAME_NAME, type Json, list, number, object, optional, readFile, text } from "../data/read.ts";
import type { CampaignMap } from "./read.ts";

/** A game actor's "on" branch: its tree (`AI/<name>.root.ainb`, in the actor's own pack), the node whose child is taken
 *  when it is on, that child's index among the node's children, and the node it leads to in the game's tree. */
export type OnRecipe = { readonly actor: string; readonly tree: string; readonly node: number; readonly link: number; readonly child: number };
/** A slingshot shot: the game's seed actor (made when Link aims, taken away when it breaks), the item its ammo is, how
 *  near Link's line of sight a target's middle is to be hit (metres), how far at most, and how high over its feet its
 *  middle is (a wall web's, half its height). */
export type ShotRule = { readonly seed: string; readonly ammo: string; readonly near: number; readonly far: number; readonly lift: number };
/** How the campaign lights one of the game's torches (`actor`): the game's `fire` actor (its fire collider of a torch's
 *  flame) made `lift` metres over the torch's feet for `seconds`, then taken away; the torch catches as from any fire. */
export type LightRule = { readonly actor: string; readonly fire: string; readonly lift: number; readonly seconds: number };
/** How a placement with `falls` is held up and let fall (the game's chest is a fixed body a write does not move): the
 *  game's `carrier`, a moving body, made over it hidden, the placement bound to its `bone` (actors.attach, `above`
 *  metres under it), the carrier held at the mark and then moved down; the placement let go once down. */
export type FallRule = { readonly carrier: string; readonly bone: string; readonly above: number };

export type Gimmicks = { readonly on: readonly OnRecipe[]; readonly shot?: ShotRule; readonly lights?: readonly LightRule[]; readonly falls?: FallRule };

/** The file, in the maps' folder. */
export const GIMMICKS_FILE = "gimmicks.json";

const TREE = /^AI\/[A-Za-z0-9_]{1,80}\.root\.ainb$/;

const GIMMICKS = {
  structure: "gimmicks",
  current: 1,
  migrate: {},
  read: (o: { readonly [key: string]: Json }, at: At): Gimmicks => {
    object(o, at, ["format", "on", "shot", "lights", "falls"]);
    const on = list(o.on ?? [], at.field("on"), { max: 32 }).map((v, k): OnRecipe => {
      const here = at.field("on").index(k);
      const r = object(v, here, ["actor", "tree", "node", "link", "child"]);
      const whole = (name: string, max: number): number => number(r[name], here.field(name), { min: 0, max, whole: true });
      return {
        actor: text(r.actor, here.field("actor"), { pattern: GAME_NAME }),
        tree: text(r.tree, here.field("tree"), { pattern: TREE }),
        node: whole("node", 65534),
        link: whole("link", 255),
        child: whole("child", 65534),
      };
    });
    const actors = new Set<string>();
    for (const [k, r] of on.entries()) {
      if (actors.has(r.actor)) at.field("on").index(k).field("actor").fail(`is ${r.actor} again: one recipe an actor`);
      actors.add(r.actor);
    }
    const shot = optional(o, "shot", at, (v, here) => {
      const s = object(v, here, ["seed", "ammo", "near", "far", "lift"]);
      return {
        seed: text(s.seed, here.field("seed"), { pattern: GAME_NAME }),
        ammo: text(s.ammo, here.field("ammo"), { pattern: GAME_NAME }),
        near: number(s.near, here.field("near"), { min: 0.1, max: 10 }),
        far: number(s.far, here.field("far"), { min: 1, max: 200 }),
        lift: number(s.lift, here.field("lift"), { min: 0, max: 10 }),
      };
    });
    const lights = list(o.lights ?? [], at.field("lights"), { max: 16 }).map((v, k): LightRule => {
      const here = at.field("lights").index(k);
      const r = object(v, here, ["actor", "fire", "lift", "seconds"]);
      return {
        actor: text(r.actor, here.field("actor"), { pattern: GAME_NAME }),
        fire: text(r.fire, here.field("fire"), { pattern: GAME_NAME }),
        lift: number(r.lift, here.field("lift"), { min: 0, max: 10 }),
        seconds: number(r.seconds, here.field("seconds"), { min: 0.1, max: 10 }),
      };
    });
    const lit = new Set<string>();
    for (const [k, r] of lights.entries()) {
      if (lit.has(r.actor)) at.field("lights").index(k).field("actor").fail(`is ${r.actor} again: one way to light an actor`);
      lit.add(r.actor);
    }
    const falls = optional(o, "falls", at, (v, here) => {
      const f = object(v, here, ["carrier", "bone", "above"]);
      return {
        carrier: text(f.carrier, here.field("carrier"), { pattern: GAME_NAME }),
        bone: text(f.bone, here.field("bone"), { pattern: /^[!-~]{1,63}$/ }),
        above: number(f.above, here.field("above"), { min: 0, max: 5 }),
      };
    });
    return { on, ...(shot ? { shot } : {}), ...(lights.length ? { lights } : {}), ...(falls ? { falls } : {}) };
  },
};

export function readGimmicksFile(file: string, value: Json): Gimmicks {
  return readFile(GIMMICKS, file, value);
}

/** The maps' gimmicks, read from `dir` (the maps' folder): none when the campaign has no such file. */
export function readGimmicks(dir: string): Gimmicks {
  const file = `${dir}/${GIMMICKS_FILE}`;
  return files.exists(file) ? readGimmicksFile(file, JSON.parse(files.textSync(file)) as Json) : { on: [] };
}

/** The same, for the runtime (whose script reads files asynchronously). */
export async function loadGimmicks(dir: string): Promise<Gimmicks> {
  const file = `${dir}/${GIMMICKS_FILE}`;
  return files.exists(file) ? readGimmicksFile(file, JSON.parse(await files.text(file)) as Json) : { on: [] };
}

/** One placement with `on`: its map, its index in the map's layout, its flag, and the flag of its own (its `own`, else
 *  `<flag>On<n>`, n from 1 in the maps' order: content.flag's ids are letters and digits) its tree sets; the flag is set once each of
 *  its placements' own is. The copy of its actor has that id too, its tree that id and `T`. */
export type OnPart = { readonly map: string; readonly index: number; readonly flag: string; readonly part: string; readonly recipe: OnRecipe };

/** Every placement with `on`, its recipe found: a placement whose actor has none throws, naming it. */
export function onParts(maps: readonly CampaignMap[], g: Gimmicks): OnPart[] {
  const count = new Map<string, number>();
  const out: OnPart[] = [];
  for (const m of maps) {
    m.layout.actors.forEach((a, index) => {
      if (!a.on) return;
      const recipe = g.on.find((r) => r.actor === a.actor);
      if (!recipe) {
        throw new Error(`maps/${m.data.id}: ${a.actor} is placed with on = "${a.on}", and maps/${GIMMICKS_FILE} has no recipe for it (its "on")`);
      }
      const n = (count.get(a.on) ?? 0) + 1;
      count.set(a.on, n);
      out.push({ map: m.data.id, index, flag: a.on, part: a.own ?? `${a.on}On${n}`, recipe });
    });
  }
  return out;
}

/** Every placement with `lit` has its actor's `lights` rule: one whose actor has none throws, naming it (the content
 *  stage's check: the runtime lights each by its rule). */
export function checkLit(maps: readonly CampaignMap[], g: Gimmicks): void {
  for (const m of maps) {
    for (const a of m.layout.actors) {
      if (a.lit && !g.lights?.some((r) => r.actor === a.actor)) {
        throw new Error(`maps/${m.data.id}: ${a.actor} is placed with lit = "${a.lit}", and maps/${GIMMICKS_FILE} has no "lights" rule for it`);
      }
    }
  }
}

/** The parts by the flag they make up. */
export function onGroups(parts: readonly OnPart[]): Map<string, OnPart[]> {
  const by = new Map<string, OnPart[]>();
  for (const p of parts) by.set(p.flag, [...(by.get(p.flag) ?? []), p]);
  return by;
}

/** The tree a part's actor runs: the recipe's tree, the "on" branch through `Both`, which runs the game's child and
 *  `Tell` (the flag's set: the game's own node class, as its trees set a flag) together. `full` is the flag's game name. */
export function onTree(p: OnPart, full: string) {
  return {
    id: `${p.part}T`,
    from: p.recipe.tree,
    add: [
      { id: "Tell", class: "OneShotSetNonStructGameDataBool", inputs: { GameDataFullName: full, Value: true, GameDataIndex: -1 } },
      { id: "Both", kind: "simultaneous" as const, children: ["Tell", p.recipe.child] },
    ],
    patch: [{ op: "link" as const, node: p.recipe.node, link: p.recipe.link, to: "Both" }],
  };
}

type V = { readonly x: number; readonly y: number; readonly z: number };

/** Whether a shot along Link's line of sight (from `eye` through `look`) hits a placement standing at `at`: the line
 *  passes within `near` of it (its middle, `lift` over its feet), ahead of the eye and within `far`. */
export function aimedAt(eye: V, look: V, at: V, near: number, far: number, lift = 0.5): boolean {
  const d = { x: look.x - eye.x, y: look.y - eye.y, z: look.z - eye.z };
  const n = Math.hypot(d.x, d.y, d.z);
  if (n < 1e-6) return false;
  const u = { x: d.x / n, y: d.y / n, z: d.z / n };
  const w = { x: at.x - eye.x, y: at.y + lift - eye.y, z: at.z - eye.z };
  const t = u.x * w.x + u.y * w.y + u.z * w.z;
  if (t < 0 || t > far) return false;
  return Math.hypot(w.x - u.x * t, w.y - u.y * t, w.z - u.z * t) <= near;
}
