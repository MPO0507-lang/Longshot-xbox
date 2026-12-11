// The minigame structure, "flame.minigame/2" (game/mods/campaign-minigames/docs/minigame.md): a game Link plays for a prize, its host, its fee
// and time, and what it is made of. One kind so far, "dive": things set out under water, all to be picked up in time.
// Version 2 adds `way: "game"`: one of the game's own minigames, its prizes changed in place (./game.ts reads it).

import {
  FLAG,
  GAME_NAME,
  ID,
  type At,
  type Json,
  type Localized,
  type Versions,
  list,
  localized,
  number,
  path,
  object,
  optional,
  readFile,
  text,
} from "../data/read.ts";

export type Vec3 = { readonly x: number; readonly y: number; readonly z: number };

/** One thing set out: the game's actor by its name, where it goes. */
export type Target = { readonly actor: string; readonly at: Vec3 };

/** How the host sets the targets out (a dive's: Nessa throws the rupees into her pool): the camera on it all from `eye`
 *  to `look` (measured as the targets are), the host playing `play` (one of its graph's states), each target thrown
 *  from its hands `every` seconds, flying `flight` seconds to its place (to over it at the height `land`, the water's
 *  surface: the water stops it there and it sinks onto its place), the clock started once they have all sunk. */
export type Throw = { readonly eye: Vec3; readonly look: Vec3; readonly play?: string; readonly every: number; readonly flight: number; readonly land?: number };
/** What a win gives: an item (a campaign tier by its id or the game's item by its name) and/or rupees. */
export type Prize = { readonly item?: string; readonly count: number; readonly rupees: number };

export type Minigame = {
  readonly id: string;
  readonly name: Localized;
  readonly kind: "dive";
  /** Who runs it: an NPC of the campaign by its id, or the game's own actor by its name. */
  readonly host?: string;
  readonly map?: string;
  /** Rupees a round costs. */
  readonly fee: number;
  /** Seconds a round lasts (of play: a menu or a pause stops the clock). */
  readonly time: number;
  /** What `targets[].at` is measured from: the map's origin, or where Link stands as the round starts. */
  readonly origin: "map" | "player";
  readonly targets: readonly Target[];
  /** What each win gives, in order: the first win `prizes[0]`, the second `prizes[1]`; the last one for every win after. */
  readonly prizes: readonly Prize[];
  /** Flags that must be set for it to be played. */
  readonly requires: readonly string[];
  /** The host throws the targets out as a round starts (else they are set out at their places at once). */
  readonly throw?: Throw;
  /** The round's music, a file of its folder (`minigames/<id>/round.ogg` as read): it plays in the map's music's place
   *  from the clock's start to the round's end, as the game's own minigames play theirs. */
  readonly music?: string;
  /** The sound of a win, a file of its folder: played once as the round is won, as the game's own minigames do. */
  readonly win?: string;
  /** The sound of a loss (time out, Link gone): played once as the round is lost. */
  readonly lose?: string;
};

function readVec(v: Json, at: At): Vec3 {
  const [x, y, z] = list(v, at, { min: 3, max: 3 }).map((n, i) => number(n, at.index(i), { min: -100000, max: 100000 }));
  return { x, y, z };
}

function readTarget(v: Json, at: At): Target {
  const o = object(v, at, ["actor", "at"]);
  return { actor: text(o.actor, at.field("actor"), { pattern: GAME_NAME }), at: readVec(o.at, at.field("at")) };
}

function readThrow(v: Json, at: At): Throw {
  const o = object(v, at, ["eye", "look", "play", "every", "flight", "land"]);
  const land = optional(o, "land", at, (x, a) => number(x, a, { min: -100000, max: 100000 }));
  const play = optional(o, "play", at, (x, a) => text(x, a, { pattern: /^[A-Za-z][A-Za-z0-9_]{0,63}$/ }));
  return {
    eye: readVec(o.eye, at.field("eye")),
    look: readVec(o.look, at.field("look")),
    ...(play !== undefined ? { play } : {}),
    every: optional(o, "every", at, (x, a) => number(x, a, { min: 0.1, max: 2 })) ?? 0.35,
    flight: optional(o, "flight", at, (x, a) => number(x, a, { min: 0.3, max: 3 })) ?? 1,
    ...(land !== undefined ? { land } : {}),
  };
}

function readPrize(v: Json, at: At): Prize {
  const o = object(v, at, ["item", "count", "rupees"]);
  const item = optional(o, "item", at, (x, a) => text(x, a));
  if (item !== undefined && !ID.test(item) && !GAME_NAME.test(item)) at.field("item").fail(`"${item}" is neither a tier of the campaign's nor an item of the game's`);
  const rupees = optional(o, "rupees", at, (x, a) => number(x, a, { min: 1, max: 999, whole: true })) ?? 0;
  if (item === undefined && rupees === 0) at.fail("gives nothing: wants an item, rupees or both");
  return {
    ...(item !== undefined ? { item } : {}),
    count: optional(o, "count", at, (x, a) => number(x, a, { min: 1, max: 99, whole: true })) ?? 1,
    rupees,
  };
}

function readMinigame(o: { readonly [key: string]: Json }, at: At): Minigame {
  object(o, at, ["format", "id", "name", "way", "kind", "host", "map", "fee", "time", "origin", "targets", "prizes", "requires", "throw", "music", "win", "lose"]);
  if (o.way !== undefined && o.way !== "round") at.field("way").fail('wants "round" here (a game minigame, "game", is the minigames mod\'s alone)');
  const kind = text(o.kind, at.field("kind"));
  if (kind !== "dive") at.field("kind").fail('wants "dive" (the one kind so far)');
  const host = optional(o, "host", at, (x, a) => text(x, a));
  if (host !== undefined && !ID.test(host) && !GAME_NAME.test(host)) at.field("host").fail(`"${host}" is neither an NPC of the campaign's nor an actor of the game's`);
  const map = optional(o, "map", at, (x, a) => text(x, a, { pattern: /^[A-Za-z][A-Za-z0-9_-]{0,63}$/ }));
  const origin = optional(o, "origin", at, (x, a) => text(x, a)) ?? "map";
  const thrown = optional(o, "throw", at, readThrow);
  const music = optional(o, "music", at, (x, a) => path(x, a, [".ogg", ".wav"]));
  const win = optional(o, "win", at, (x, a) => path(x, a, [".ogg", ".wav"]));
  const lose = optional(o, "lose", at, (x, a) => path(x, a, [".ogg", ".wav"]));
  if (thrown && host === undefined) at.field("throw").fail('is the host\'s: wants a "host"');
  if (origin !== "map" && origin !== "player") return at.field("origin").fail('wants "map" or "player"');
  return {
    id: text(o.id, at.field("id"), { pattern: ID, max: 40 }),
    name: localized(o.name ?? at.field("name").fail("wants its name"), at.field("name")),
    kind: "dive",
    ...(host !== undefined ? { host } : {}),
    ...(map !== undefined ? { map } : {}),
    fee: optional(o, "fee", at, (x, a) => number(x, a, { min: 0, max: 999, whole: true })) ?? 0,
    time: number(o.time, at.field("time"), { min: 5, max: 600 }),
    origin,
    // (16 a round: well within what a mod may have spawned at once, 64, with room for the other systems' actors)
    targets: list(o.targets, at.field("targets"), { min: 1, max: 16 }).map((x, i) => readTarget(x, at.field("targets").index(i))),
    prizes: list(o.prizes, at.field("prizes"), { min: 1, max: 8 }).map((x, i) => readPrize(x, at.field("prizes").index(i))),
    requires: (optional(o, "requires", at, (x, a) => list(x, a, { max: 16 })) ?? []).map((f, i) =>
      text(f, at.field("requires").index(i), { pattern: FLAG }),
    ),
    ...(thrown ? { throw: thrown } : {}),
    ...(music !== undefined ? { music } : {}),
    ...(win !== undefined ? { win } : {}),
    ...(lose !== undefined ? { lose } : {}),
  };
}

export const MINIGAME: Versions<Minigame> = { structure: "minigame", current: 2, migrate: { 1: (o) => o }, read: readMinigame };

export function readMinigameFile(file: string, value: Json): Minigame {
  return readFile(MINIGAME, file, value);
}
