// The pickup structure, "flame.pickup/1" (game/mods/campaign-pickups/docs/pickup.md): an item of the game's lying in one of the campaign's
// maps, or at a place of one of the game's own maps (`at`), taken as a piece of heart is (the game's Take, Link's
// item-get pose, the get box with the campaign's words): the Goron's Bracelet before the trapped Goron; the Star Iron
// where the Cinder Hall's guardian fell, once it has; a bottle by Zora's Domain's pool.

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

function readPickupObject(o: { readonly [key: string]: Json }, at: At): Pickup {
  object(o, at, ["format", "id", "gives", "appears", "name", "getMessage", "description", "flag", "at"]);
  const description = optional(o, "description", at, localized);
  const gives = text(o.gives, at.field("gives"));
  if (!ID.test(gives) && !GAME_NAME.test(gives)) at.field("gives").fail(`"${gives}" is neither a tier of the campaign's nor an item of the game's`);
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

export const PICKUP: Versions<Pickup> = { structure: "pickup", current: 1, migrate: {}, read: readPickupObject };

export function readPickupFile(file: string, value: Json): Pickup {
  return readFile(PICKUP, file, value);
}

/** The folder of the campaign's pickups, in its data folder (`dataDir(PICKUPS)` reads it). */
export const PICKUPS = "pickups";

/** The pickups submod: it makes each pickup's copy and swaps it for its item once taken. */
export const PICKUPS_MOD = MODS.pickups;

/** The campaign's pickups, read and checked (`checkPickups`). `tiers`: the ids of the campaign's items' tiers, for the
 *  mods that have read the items (the pickups' own content and entry): what a pickup gives is then checked too. */
export function readPickups(read: (file: string) => string = files.textSync, tiers?: ReadonlySet<string>): Pickup[] {
  const all = assetFiles(files.list, dataDir(PICKUPS), "pickup").map((file) => ({ file, pickup: readPickupFile(file, parsed(file, read(file))) }));
  checkPickups(all, tiers);
  return all.map((r) => r.pickup);
}

/** The pickups together: ids and flags each once; the flag a pickup that `appears` lies there by (`<Id>Lies`,
 *  `liesFlag`) no other pickup's flag, nor another's lies flag; and, with the campaign's tiers given, what each gives
 *  one of them or an item of the game's (a capital first, as the game names its own: a lower-case name that is no tier
 *  is a tier's id written wrong, said here and not found as the pickup is taken). A pickup that gives a tier asks for
 *  the items mod: refused by name when that mod is not in the game (../data/siblings.ts), whoever reads it. */
export function checkPickups(all: readonly { readonly file: string; readonly pickup: Pickup }[], tiers?: ReadonlySet<string>): void {
  const ids = new Map<string, string>();
  const flags = new Map<string, string>();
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
export const pickupItem = (p: Pickup): string => `Obj_${wordOf(PICKUPS_MOD)}_${gameId(p.id)}`;

/** The campaign's flag a pickup that `appears` lies there by: set while that flag is and it is not taken yet (the
 *  runtime keeps it, the placement's Presence follows it); `null` for one there from the start. */
export const liesFlag = (p: Pickup): string | null => (p.appears ? `${gameId(p.id)}Lies` : null);

/** Whether the game's map Link is in (`state().map`: `ZoraDomain`, or the game's `ZoraDomain_Child`) and his age are
 *  those of a pickup's place in a game map. */
export function atHere(at: GameAt, map: string | null | undefined, age: string | null | undefined): boolean {
  if (!map || !(map === at.map || map.startsWith(`${at.map}_`))) return false;
  return at.age === "both" || !age || age === at.age;
}
