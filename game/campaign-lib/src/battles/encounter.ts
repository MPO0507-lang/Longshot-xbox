// The encounter structure, "flame.encounter/1" (game/mods/campaign-battles/docs/encounter.md): a battle in waves (the game's enemies by name,
// the campaign's by id), started when Link walks into its arena once what it waits for is set; won when the last
// wave is down, with what it sets and gives.

import { FLAG, ID, type At, type Json, type Localized, type Versions, list, localized, number, object, optional, readFile, text } from "../data/read.ts";
import { isGameEnemy } from "./enemy.ts";
import { type Gift, readGift } from "../items/gift.ts";
export { type Gift, readGift };

export type Foe = { readonly enemy: string; readonly at: readonly [number, number, number]; readonly yaw: number };
export type Wave = { readonly foes: readonly Foe[] };

export type Encounter = {
  readonly id: string;
  readonly name: Localized;
  /** Where it starts: Link within `radius` metres of `at` in `map`. Foes' `at` are from this point. */
  readonly arena: { readonly map: string; readonly at: readonly [number, number, number]; readonly radius: number };
  readonly requires: readonly string[];
  readonly waves: readonly Wave[];
  readonly sets: readonly string[];
  readonly gives: readonly Gift[];
  /** Fought again each time Link walks back into its arena (a trial), its `gives` each win; otherwise once won, done. */
  readonly repeat: boolean;
};

const point = (v: Json, at: At, max: number): [number, number, number] =>
  list(v, at, { min: 3, max: 3 }).map((n, i) => number(n, at.index(i), { min: -max, max })) as [number, number, number];

function readFoe(v: Json, at: At): Foe {
  const o = object(v, at, ["enemy", "at", "yaw"]);
  const enemy = text(o.enemy, at.field("enemy"));
  if (!ID.test(enemy) && !isGameEnemy(enemy)) at.field("enemy").fail(`"${enemy}" is neither an enemy of the campaign's nor the game's (Enemy_...)`);
  return { enemy, at: point(o.at, at.field("at"), 100), yaw: optional(o, "yaw", at, (x, a) => number(x, a, { min: -360, max: 360 })) ?? 0 };
}

function readEncounter(o: { readonly [key: string]: Json }, at: At): Encounter {
  object(o, at, ["format", "id", "name", "arena", "requires", "waves", "sets", "gives", "repeat"]);
  const a = object(o.arena ?? at.field("arena").fail("wants its arena"), at.field("arena"), ["map", "at", "radius"]);
  const waves = list(o.waves, at.field("waves"), { min: 1, max: 8 }).map((w, i) => {
    const wa = at.field("waves").index(i);
    const wo = object(w, wa, ["foes"]);
    // 16: what a mod may have spawned at once
    return { foes: list(wo.foes, wa.field("foes"), { min: 1, max: 16 }).map((f, k) => readFoe(f, wa.field("foes").index(k))) };
  });
  return {
    id: text(o.id, at.field("id"), { pattern: ID, max: 40 }),
    name: localized(o.name ?? at.field("name").fail("wants its name"), at.field("name")),
    arena: {
      map: text(a.map, at.field("arena").field("map"), { pattern: /^[A-Za-z][A-Za-z0-9_-]{0,63}$/ }),
      at: point(a.at, at.field("arena").field("at"), 100000),
      radius: optional(a, "radius", at.field("arena"), (x, r) => number(x, r, { min: 1, max: 100 })) ?? 8,
    },
    requires: (optional(o, "requires", at, (x, r) => list(x, r, { max: 16 })) ?? []).map((f, i) => text(f, at.field("requires").index(i), { pattern: FLAG })),
    waves,
    sets: (optional(o, "sets", at, (x, r) => list(x, r, { max: 16 })) ?? []).map((f, i) => text(f, at.field("sets").index(i), { pattern: /^:[A-Za-z][A-Za-z0-9._-]{0,63}$/ })),
    gives: (optional(o, "gives", at, (x, r) => list(x, r, { max: 8 })) ?? []).map((g, i) => readGift(g, at.field("gives").index(i))),
    repeat: optional(o, "repeat", at, (x, r) => (typeof x === "boolean" ? x : r.fail("wants true or false"))) ?? false,
  };
}

export const ENCOUNTER: Versions<Encounter> = { structure: "encounter", current: 1, migrate: {}, read: readEncounter };

export function readEncounterFile(file: string, value: Json): Encounter {
  return readFile(ENCOUNTER, file, value);
}
