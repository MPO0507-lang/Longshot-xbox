// The pickup structure, "flame.pickup/2" (game/mods/campaign-pickups/docs/pickup.md): an item of the game's lying in one of the campaign's
// maps, or at a place of one of the game's own maps (`at`), taken as a piece of heart is (the game's Take, Link's
// item-get pose, the get box with the campaign's words): the Goron's Bracelet before the trapped Goron; the Star Iron
// where the Cinder Hall's guardian fell, once it has; a bottle by Zora's Domain's pool. Or (`takes`, version 2) a chest
// or an item the game placed, changed where it is: only what the file states (what it gives, the get box's words, a
// flag set once it is opened; there only once a flag is set, `appears`); a file that only names it changes nothing.

import files from "../data/files.ts";

import { At, GAME_NAME, ID, type Json, type Localized, type Versions, assetFiles, boxed, dataDir, list, localized, number, object, optional, readFile, text, parsed } from "../data/read.ts";
import { gameId, wordOf } from "../items/catalog.ts";
import { MODS } from "../data/mods.ts";
import { wants } from "../data/siblings.ts";

export type Pickup = {
  readonly id: string;
  /** What Link gets: the game's item by its name (`Item_Gauntlet_Goron`) or a tier of the campaign's by its id
   *  (`rare-metal`): its model lies there and rises in his hands. */
  readonly gives: string;
  /** The campaign's flag it lies there only once set (the guardian down); else from the start. */
  readonly appears?: string;
  readonly name: Localized;
  readonly getMessage: Localized;
  readonly description?: Localized;
  /** The campaign's flag set once it is taken: it is no longer there, and a quest's step may need it. */
  readonly flag: string;
  /** Where it lies in one of the game's own maps (the runtime sets it there while Link is in that map); none: it lies
   *  in a campaign map, by an empty of that map naming it. */
  readonly at?: GameAt;
};

/** Which of a game map's two versions a pickup lies in (`at.age`): Link's age there. */
export type Age = "child" | "adult" | "both";

/** A place of one of the game's own maps: the map's name (`ZoraDomain`), where in its units (as
 *  `player.state().position` gives it standing there), and at which of Link's ages. */
export type GameAt = { readonly map: string; readonly position: readonly [number, number, number]; readonly age: Age };

/** A game map's name: a capital first (`ZoraDomain`); the campaign's own maps' ids are lower case (`emberfall`). */
const GAME_MAP = /^[A-Z][A-Za-z0-9_]{0,62}$/;

/** A chest or an item the game placed (`takes`): the game map it is in and its placement's id (16 hex digits, as
 *  `items.checked` and `mod catalog --maps` give it). */
export type Takes = { readonly map: string; readonly placement: string };

/** A chest or an item of the game's taken where the game placed it (pickup/2 `takes`): each field present changes that
 *  part of it, a field absent leaves it the game's. With `takes` alone nothing of it changes. */
export type TakenPickup = {
  readonly id: string;
  readonly takes: Takes;
  /** What it gives in place of the game's item (a game item, or a tier of the campaign's); none: the game's own. */
  readonly gives?: string;
  /** The get box's title and words (and caption) of what it gives, the campaign's; none: the given item's own. */
  readonly name?: Localized;
  readonly getMessage?: Localized;
  readonly description?: Localized;
  /** The campaign's flag set once it is opened or taken; none: no flag of the campaign's. */
  readonly flag?: string;
  /** The campaign's flag it is there only once set (its map's loading takes it away until then: ../data/presence.ts);
   *  none: there as the game has it. */
  readonly appears?: string;
};

const PLACEMENT = /^(0x)?[0-9a-fA-F]{16}$/;

function readTakes(v: Json, at: At): Takes {
  const o = object(v, at, ["map", "placement"]);
  const map = text(o.map, at.field("map"));
  if (/^[a-z]/.test(map)) at.field("map").fail(`"${map}" is one of the campaign's maps: \`takes\` is for a chest or an item the game placed, in one of its own maps`);
  if (!GAME_MAP.test(map)) at.field("map").fail(`"${map}" is not a game map's name (KokiriForest)`);
  const placement = text(o.placement ?? at.field("placement").fail("wants its placement's id (16 hex digits: items.checked's location, or mod catalog --maps, gives it)"), at.field("placement"), { pattern: PLACEMENT });
  return { map, placement: placement.replace(/^0x/, "").toLowerCase() };
}

function readAt(v: Json, at: At): GameAt {
  const o = object(v, at, ["map", "position", "age"]);
  const map = text(o.map, at.field("map"));
  if (/^[a-z]/.test(map)) at.field("map").fail(`"${map}" is one of the campaign's maps: one of its own maps lays a pickup with an empty (pickup = "<id>", game/mods/campaign-maps/docs/map.md), \`at\` is for the game's maps`);
  if (!GAME_MAP.test(map)) at.field("map").fail(`"${map}" is not a game map's name (ZoraDomain)`);
  const [x, y, z] = list(o.position ?? at.field("position").fail("wants where, [x, y, z]"), at.field("position"), { min: 3, max: 3 }).map((n, i) =>
    number(n, at.field("position").index(i), { min: -100000, max: 100000 }),
  );
  const age = optional(o, "age", at, (x, a) => {
    const t = text(x, a);
    if (t !== "child" && t !== "adult" && t !== "both") a.fail(`is "child", "adult" or "both", not "${t}"`);
    return t as Age;
  });
  return { map, position: [x, y, z], age: age ?? "both" };
}

/** A campaign flag's id, as the maps name one (`presence`, `gone`). */
const FLAG_ID = /^[A-Za-z][A-Za-z0-9_]{0,63}$/;

const GIVES = (gives: string, at: At): string => {
  if (!ID.test(gives) && !GAME_NAME.test(gives)) at.fail(`"${gives}" is neither a tier of the campaign's nor an item of the game's`);
  return gives;
};

function readTakenObject(o: { readonly [key: string]: Json }, at: At): TakenPickup {
  object(o, at, ["format", "id", "takes", "gives", "appears", "name", "getMessage", "description", "flag", "at"]);
  if (o.at !== undefined) at.field("at").fail("a pickup that takes one of the game's stays where the game placed it: `at` is for a new one");
  const gives = optional(o, "gives", at, (x, a) => GIVES(text(x, a), a));
  const name = optional(o, "name", at, localized);
  const getMessage = optional(o, "getMessage", at, (x, a) => boxed(localized(x, a), a));
  const description = optional(o, "description", at, localized);
  // (the get box's words are those of what it gives: ours only with a gift of ours, and then a title and words both)
  const texts = [name, getMessage, description].some((t) => t !== undefined);
  if (texts && gives === undefined) at.field("gives").fail("wants what it gives: the get box's words are given with it (left out, the game's item and its own words stay)");
  if (texts && name === undefined) at.field("name").fail("wants the get box's title too (or no words of ours at all: the given item's own)");
  if (texts && getMessage === undefined) at.field("getMessage").fail("wants the get box's words too (or no words of ours at all: the given item's own)");
  const flag = optional(o, "flag", at, (x, a) => text(x, a, { pattern: FLAG_ID }));
  const appears = optional(o, "appears", at, (x, a) => text(x, a, { pattern: FLAG_ID }));
  if (appears !== undefined && appears === flag) at.field("appears").fail(`"${appears}" is its own flag, set once it is opened: the flag it waits for is another`);
  return {
    id: text(o.id, at.field("id"), { pattern: ID, max: 24 }),
    takes: readTakes(o.takes, at.field("takes")),
    ...(gives !== undefined ? { gives } : {}),
    ...(name !== undefined ? { name } : {}),
    ...(getMessage !== undefined ? { getMessage } : {}),
    ...(description !== undefined ? { description } : {}),
    ...(flag !== undefined ? { flag } : {}),
    ...(appears !== undefined ? { appears } : {}),
  };
}

function readPickupObject(o: { readonly [key: string]: Json }, at: At): Pickup {
  object(o, at, ["format", "id", "gives", "appears", "name", "getMessage", "description", "flag", "at"]);
  const description = optional(o, "description", at, localized);
  const gives = GIVES(text(o.gives, at.field("gives")), at.field("gives"));
  const appears = optional(o, "appears", at, (x, a) => text(x, a, { pattern: FLAG_ID }));
  const where = optional(o, "at", at, readAt);
  return {
    id: text(o.id, at.field("id"), { pattern: ID, max: 24 }),
    gives,
    ...(appears !== undefined ? { appears } : {}),
    name: localized(o.name ?? at.field("name").fail("wants its name"), at.field("name")),
    getMessage: boxed(localized(o.getMessage ?? at.field("getMessage").fail("wants the get box's words"), at.field("getMessage")), at.field("getMessage")),
    ...(description !== undefined ? { description } : {}),
    flag: text(o.flag, at.field("flag"), { pattern: FLAG_ID }),
    ...(where !== undefined ? { at: where } : {}),
  };
}

/** A pickup file: one lying in a map (`placed`), or one of the game's taken (`taken`). */
export type PickupFile = { readonly placed: Pickup } | { readonly taken: TakenPickup };

// (2: `takes`, one of the game's changed in place; a version-1 file reads as it did)
export const PICKUP: Versions<PickupFile> = {
  structure: "pickup",
  current: 2,
  migrate: { 1: (v) => v },
  read: (o, at) => ("takes" in o ? { taken: readTakenObject(o, at) } : { placed: readPickupObject(o, at) }),
};

/** A pickup lying in a map (one that takes one of the game's is refused: `readTakenPickupFile`). */
export function readPickupFile(file: string, value: Json): Pickup {
  const r = readFile(PICKUP, file, value);
  if ("taken" in r) new At(file).field("takes").fail("takes one of the game's: not a pickup lying in a map");
  return (r as { placed: Pickup }).placed;
}

/** A pickup that takes one of the game's chests or items (`takes`). */
export function readTakenPickupFile(file: string, value: Json): TakenPickup {
  const r = readFile(PICKUP, file, value);
  if ("placed" in r) new At(file).field("takes").fail("wants the chest or item of the game's it takes");
  return (r as { taken: TakenPickup }).taken;
}

/** The folder of the campaign's pickups, in its data folder (`dataDir(PICKUPS)` reads it). */
export const PICKUPS = "pickups";

/** The pickups submod: it makes each pickup's copy and swaps it for its item once taken. */
export const PICKUPS_MOD = MODS.pickups;

/** The campaign's pickups, read and checked (`checkPickups`). `tiers`: the ids of the campaign's items' tiers, for the
 *  mods that have read the items (the pickups' own content and entry): what a pickup gives is then checked too. */
export function readPickups(read: (file: string) => string = files.textSync, tiers?: ReadonlySet<string>): Pickup[] {
  return readAllPickups(read, tiers).placed;
}

/** The campaign's pickups, both kinds: those lying in its maps or at a place of a game map (`placed`), and the game's
 *  chests and items it takes (`taken`), read and checked together (one id and one flag a pickup, whichever kind). */
export function readAllPickups(read: (file: string) => string = files.textSync, tiers?: ReadonlySet<string>): { placed: Pickup[]; taken: TakenPickup[] } {
  const all = assetFiles(files.list, dataDir(PICKUPS), "pickup").map((file) => ({ file, read: readFile(PICKUP, file, parsed(file, read(file))) }));
  const placed = all.flatMap((r) => ("placed" in r.read ? [{ file: r.file, pickup: r.read.placed }] : []));
  const taken = all.flatMap((r) => ("taken" in r.read ? [{ file: r.file, pickup: r.read.taken }] : []));
  checkPickups(placed, tiers, taken);
  return { placed: placed.map((r) => r.pickup), taken: taken.map((r) => r.pickup) };
}

/** The pickups together: ids and flags each once; the flag a pickup that `appears` lies there by (`<Id>Lies`,
 *  `liesFlag`) no other pickup's flag, nor another's lies flag; and, with the campaign's tiers given, what each gives
 *  one of them or an item of the game's (a capital first, as the game names its own: a lower-case name that is no tier
 *  is a tier's id written wrong, said here and not found as the pickup is taken). A pickup that gives a tier asks for
 *  the items mod: refused by name when that mod is not in the game (../data/siblings.ts), whoever reads it. */
export function checkPickups(all: readonly { readonly file: string; readonly pickup: Pickup }[], tiers?: ReadonlySet<string>,
  taken: readonly { readonly file: string; readonly pickup: TakenPickup }[] = []): void {
  const ids = new Map<string, string>();
  const flags = new Map<string, string>();
  const places = new Map<string, string>();
  for (const { file, pickup: p } of taken) {
    if (ids.has(p.id)) new At(file).field("id").fail(`the id "${p.id}" is ${ids.get(p.id)}'s too`);
    ids.set(p.id, file);
    if (p.flag !== undefined) {
      if (flags.has(p.flag)) new At(file).field("flag").fail(`the flag "${p.flag}" is ${flags.get(p.flag)}'s too`);
      flags.set(p.flag, file);
    }
    // (one file a placement: two would give two things for one chest, the later one silently)
    if (places.has(p.takes.placement)) new At(file).field("takes.placement").fail(`${p.takes.placement} is taken by ${places.get(p.takes.placement)} already`);
    places.set(p.takes.placement, file);
    if (p.gives === undefined) continue;
    if (/^[a-z]/.test(p.gives)) wants(new At(file).field("gives"), MODS.items, `the tier "${p.gives}" (one of the game's own items, Item_Bomb, needs no items mod)`);
    if (tiers && /^[a-z]/.test(p.gives) && !tiers.has(p.gives)) new At(file).field("gives").fail(`"${p.gives}" is no tier of the campaign's items (the game's items are named as the game names them: Item_Bomb)`);
  }
  for (const { file, pickup: p } of all) {
    if (ids.has(p.id)) new At(file).field("id").fail(`the id "${p.id}" is ${ids.get(p.id)}'s too`);
    if (flags.has(p.flag)) new At(file).field("flag").fail(`the flag "${p.flag}" is ${flags.get(p.flag)}'s too`);
    ids.set(p.id, file);
    flags.set(p.flag, file);
    // (a tier of the campaign's is an item the items mod makes: with no items mod in the game there is none to give.
    // The game's own items, a capital first, need no mod)
    if (/^[a-z]/.test(p.gives)) wants(new At(file).field("gives"), MODS.items, `the tier "${p.gives}" (a pickup of one of the game's own items, Item_Bottle, needs no items mod)`);
    if (tiers && /^[a-z]/.test(p.gives) && !tiers.has(p.gives)) new At(file).field("gives").fail(`"${p.gives}" is no tier of the campaign's items (the game's items are named as the game names them: Item_Bottle)`);
  }
  const lies = new Map<string, string>();
  for (const { file, pickup: p } of all) {
    const flag = liesFlag(p);
    if (!flag) continue;
    const other = flags.get(flag) ?? lies.get(flag);
    if (other) new At(file).field("id").fail(`"${p.id}" lies there by the flag ${flag}, which is ${other}'s too: another id, or another flag there`);
    if (flag === p.appears) new At(file).field("appears").fail(`"${flag}" is the flag the pickup itself lies there by: the flag it waits for is another`);
    lies.set(flag, file);
  }
}

/** The game item made of it, as the pickups submod makes it (a copy of the piece of heart: `Obj_<word>_<Id>`, the
 *  submod's word), for the maps (a placement) and the runtime. */
export const pickupItem = (p: { readonly id: string }): string => `Obj_${wordOf(PICKUPS_MOD)}_${gameId(p.id)}`;

/** The campaign's flag a pickup that `appears` lies there by: set while that flag is and it is not taken yet (the
 *  runtime keeps it, the placement's Presence follows it); `null` for one there from the start. */
export const liesFlag = (p: Pickup): string | null => (p.appears ? `${gameId(p.id)}Lies` : null);

/** A taken pickup's place as `items.checked` and `rules.rewards` name it: `<map>/<placement id>`. */
export const takenLocation = (p: TakenPickup): string => `${p.takes.map}/${p.takes.placement}`;

/** Whether a taken pickup gives through a copy of the piece of heart made for it (the get box's words are the
 *  campaign's), not the given item itself (its own words). */
export const takenCopied = (p: TakenPickup): boolean => p.gives !== undefined && p.name !== undefined;

/** The game's own flag that says one of its chests is open: the switch `IsTreasureBoxOpen.<its placement id, in
 *  decimal>` (the game's rule, the same for every chest it placed: 0 until opened, then 1; every save has one for each
 *  chest). A place that is not a chest (a piece of heart, a collectible) has none: `flags.has` says no. */
export const gameOpenedFlag = (p: TakenPickup): string => `IsTreasureBoxOpen.${BigInt(`0x${p.takes.placement}`).toString()}`;

/** Whether the game's map Link is in (`state().map`: `ZoraDomain`, or the game's `ZoraDomain_Child`) and his age are
 *  those of a pickup's place in a game map. */
export function atHere(at: GameAt, map: string | null | undefined, age: string | null | undefined): boolean {
  if (!map || !(map === at.map || map.startsWith(`${at.map}_`))) return false;
  return at.age === "both" || !age || age === at.age;
}

