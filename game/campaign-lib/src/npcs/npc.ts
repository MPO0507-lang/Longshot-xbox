// The NPC structure, "flame.npc/4" (game/mods/campaign-npcs/docs/npc.md): a character of the campaign, its look (a game character it is
// a copy of), its name, its day across the maps (where it is from each hour, standing or walking), and what talking to
// it does; or a character the game placed, taken where it stands (`takes`): what its file states is changed, the rest
// stays the game's. Shared code of the NPCs submod: the campaign's dialogs, quests and scenes read the NPCs with it.

import {
  GAME_NAME,
  ID,
  type At,
  type Json,
  type Localized,
  type Versions,
  list,
  localized,
  number,
  object,
  optional,
  path,
  readFile,
  text,
} from "../data/read.ts";
// (a day's map of the campaign's own, `campaignMap`: there the runtime spawns the NPC (src/present.ts), at the map's
// own positions (its scene's metres, y up, lifted as the map is), as the game's schedules cannot be written into a
// mod's map yet)
import { campaignMap } from "../maps/names.ts";

export type Point = readonly [number, number, number];

/** One part of the day: from its hour, in its map, standing at a place (`go`) or walking a path (`walk`: its points;
 *  `path`: one drawn in a campaign map, by name). */
export type Action = {
  /** Its name, for a dialog's trigger to name it (`when.at`): one of the NPC's day. */
  readonly id?: string;
  /** Its start in hours: 6.5 for "6:30". */
  readonly at: number;
  readonly map: string;
  readonly gait: "walk" | "run";
  /** Where it leaves this map, in its metres, when the day's next action is in another map: with the look's `moves`,
   *  in a campaign map, it walks there, then is gone (Bolder out of his chamber's doorway). */
  readonly out?: Point;
  /** Held only while this campaign flag is set (`not`: while it is not): Bolder trapped in his chamber until freed;
   *  the smith mourning at his cold forge until Link first talks to him (`!quest.the-last-fire`: a quest's progress). */
  readonly while?: { readonly flag: string; readonly not?: true };
} & (
  | {
      readonly go: Point;
      readonly face?: number;
      readonly animation?: string;
      /** In a campaign map: a state of its look's animation graph it holds there (`Ball_Wait`: a Goron curled up),
       *  the game's own plays of its body held off (the NPCs submod's src/present.ts). */
      readonly pose?: string;
      /** With `pose`: the speed its pose plays at (1 its own; 0 held at its first frame: the smith bent over, his
       *  hands on his face, `Crouch_Ed` held), kept on its body (`actors.setAnimRate`). */
      readonly rate?: number;
      /** In a campaign map: a face animation of its look held there (`Face_Def_Sad_Wait`: `actors.faceNames` lists a
       *  look's), the game's own plays of its face held off. */
      readonly expression?: string;
      readonly sound?: WorkSound;
      /** In a campaign map: a path drawn in the map (its empties `walk = "<path>/<k>"`, game/mods/campaign-maps/docs/map.md) it
       *  walks along on its way here, from the end nearest to it: the campaign's maps have no navmesh to find a way. */
      readonly by?: string;
    }
  | { readonly walk: readonly Point[]; readonly closed: boolean }
  /** In a campaign map: a path drawn in the map, by name, walked round (closed) or there and back. */
  | { readonly path: string }
  /** A taken character whose file gives no day: the game's own day, which this reader does not know (one action,
   *  at every hour, in its map: so every reader of a day finds it there). */
  | { readonly own: true }
);

/** A character the game placed, taken where it stands: its actor (`Npc_Hylia_012_Child`), the game map it is placed
 *  in (`KakarikoVillage`; the NPC's `age` picks the map's file) and its placement there (16 hex digits, as
 *  `read.placements` and `mod catalog --maps` give it). */
export type Takes = { readonly actor: string; readonly map: string; readonly placement: string };

/** A path drawn in a map: its name (map.ts `WalkPath`). */
const PATH_NAME = /^[a-z][a-z0-9]*(-[a-z0-9]+)*$/;

/** A sound of its work at a place (the smith's anvil), played on it while it is there, every `every` seconds (a
 *  random time between the two). */
export type WorkSound = { readonly file: string; readonly every: readonly [number, number] };

/** How it reacts to an item Link shows near it (the items submod: an item with a place of its own in the item selector,
 *  used with ZL or ZR, held up over his head), or to a carriable brought to it (the quests submod: put down by it), as
 *  the game's characters react to a trade item shown them: it turns to him, plays a state of its body once, makes a
 *  sound, and sets a flag (a dialog's `when`). */
export type Reaction = {
  /** The item shown: its id, or one tier's id (`pearl`); or the carriable brought. */
  readonly to: string;
  /** How near Link it reacts (metres). */
  readonly within: number;
  /** Only while this campaign flag is set (`not`: while it is not), as an action's `while`. */
  readonly while?: { readonly flag: string; readonly not?: true };
  /** A state of its look's body, played once (`Act_Ocarina_Applause`: clapping). */
  readonly play?: string;
  /** A face animation of its look, played with it. */
  readonly expression?: string;
  /** A sound of its folder, played on it. */
  readonly sound?: string;
  /** The campaign's flag set to 1 (`:MaskSeen`). */
  readonly set?: string;
  /** How long it reacts before it goes back to what it did (seconds). */
  readonly for: number;
};
/** How it gets about in a campaign map, by a gait: a state of its look's body played while it walks (the game's
 *  `Def_Move_Walk`, `Def_Move_Run`; a Goron's roll `Goron_Move_Roll`) and its speed (metres a second, to match the
 *  animation's stride). */
export type Move = { readonly play: string; readonly speed: number };

/** What talking to it does, after what it says (its dialog's, data/npcs/<id>/dialog.json). */
export type Talk = { readonly shop?: string; readonly minigame?: string };

/** Where a placement stands: its point in the map (`[x, y, z]`) and, when given, the way it faces (degrees about y). */
export type Moved = { readonly go: Point; readonly face?: number };

/** One finer change of a taken character: a place its game day goes to (`anchor`: the game's `AnchorAction<n>`
 *  placement it is linked to, by its id) moved; or the path its game day walks (`rail`: its points) made anew. */
export type Change = ({ readonly anchor: string } & Moved) | { readonly rail: readonly Point[]; readonly closed: boolean };

export type Npc = {
  readonly id: string;
  /** Its name. A taken character's is the game's own unless its file gives one (`renamed`); left out, its actor's. */
  readonly name: Localized;
  /** The game's character it is a copy of (`Npc_Hylia_035_Child`): its model, animations and behaviour. A taken
   *  character's own actor. */
  readonly look: string;
  /** A character the game placed, taken where it stands (no copy is made): only what its file states is changed (its
   *  name, its day, its talk by a dialog); the rest of it stays the game's. */
  readonly takes?: Takes;
  /** A taken character whose file gives it a name: the game's own label of its name is replaced. */
  readonly renamed?: true;
  /** A taken character's placement moved (and turned): where the game places it, in every state of the story. */
  readonly place?: Moved;
  /** A taken character's finer changes, each its own part of the game's: a place of its game day moved (its anchor),
   *  the path its game day walks made anew (its rail). */
  readonly changes?: readonly Change[];
  /** Which version of the maps it lives in. */
  readonly age: "child" | "adult";
  /** Its day, in the order of the hours: each action holds until the next one's hour, the last through the night. */
  readonly day: readonly Action[];
  readonly talk?: Talk;
  /** Its voice (a `.wav` or `.ogg` of its folder: `voice.wav`), played on it when Link talks to it. */
  readonly voice?: string;
  /** The seek it hides in (a day's `{ "hide": "<seek>" }`): while it hides, at the spot picked for it there (its day's
   *  actions, one a spot, added where the NPCs are read: catalog.ts). */
  readonly hide?: string;
  /** Unseen: its body hidden once it is spawned (actors.setVisible), so it is a presence Link talks to where something
   *  of the map stands (the Flame Altar's: data/npcs/the-altar). Its body is still there, and still hit. */
  readonly unseen?: true;
  /** How it reacts to the items Link shows it. */
  readonly reacts?: readonly Reaction[];
  /** How it walks or runs in a campaign map (game/mods/campaign-npcs/src/walks.ts): from one place of its day to the next while Link
   *  is there, along its `walk` path, out of the map by its action's `out`. Without the gait's move, it is spawned at
   *  its next place instead. (In a game map the game walks it, by its own schedule.) */
  readonly moves?: { readonly walk?: Move; readonly run?: Move };
};

const SOUND = [".wav", ".ogg"];

function readWorkSound(v: Json, at: At): WorkSound {
  const o = object(v, at, ["file", "every"]);
  const every = list(o.every ?? at.field("every").fail("wants [least, most] seconds"), at.field("every"), { min: 2, max: 2 }).map((n, i) =>
    number(n, at.field("every").index(i), { min: 0.5, max: 600 }),
  );
  if (every[1] < every[0]) at.field("every").fail("wants the least first");
  return { file: path(o.file, at.field("file"), SOUND), every: [every[0], every[1]] };
}

const MAP = /^[A-Za-z][A-Za-z0-9_-]{0,63}$/;

function readHour(v: Json | undefined, at: At): number {
  if (typeof v === "number") return number(v, at, { min: 0, max: 23, whole: true });
  const m = /^(\d{1,2}):([0-5]\d)$/.exec(text(v, at));
  if (!m || Number(m[1]) > 23) at.fail('wants an hour: "6:30", "18:00" or a whole hour (20)');
  return Number(m![1]) + Number(m![2]) / 60;
}

function readPoint(v: Json, at: At): Point {
  const [x, y, z] = list(v, at, { min: 3, max: 3 }).map((n, i) => number(n, at.index(i), { min: -100000, max: 100000 }));
  return [x, y, z];
}

/** What a taken character's action may not have: the game walks it by its own schedule, in its own map, in every
 *  state of the story. */
const NOT_TAKEN: { readonly [key: string]: string } = {
  pose: "is a campaign map's (the game walks a taken character: its animation is \"animation\")",
  rate: "is a pose's, a campaign map's",
  expression: "is a campaign map's (held by the NPCs mod where it spawns a copy: a taken character is the game's)",
  path: "is a campaign map's drawn path (a taken character walks \"walk\": its points)",
  by: "is a campaign map's drawn path (the game finds a taken character's way)",
  out: "is a campaign map's (a taken character stays in its map)",
  while: "is not yet for a taken character (the game's schedule takes no flag of the campaign's): give its whole day",
};

function readAction(v: Json, at: At, one: boolean, takes?: Takes): Action {
  if (takes && v !== null && typeof v === "object" && !Array.isArray(v)) {
    for (const k of Object.keys(NOT_TAKEN)) if ((v as { readonly [key: string]: Json })[k] !== undefined) at.field(k).fail(NOT_TAKEN[k]);
    const m = (v as { readonly [key: string]: Json }).map;
    if (m !== undefined && m !== takes.map) at.field("map").fail(`is "${takes.map}", the map it is taken in (its "takes"), or left out: a taken character stays in its map`);
    v = { ...(v as { readonly [key: string]: Json }), map: takes.map };
  }
  const o = object(v, at, ["id", "at", "map", "gait", "go", "face", "animation", "pose", "rate", "expression", "sound", "walk", "closed", "path", "by", "while", "out"]);
  const id = optional(o, "id", at, (x, a) => text(x, a, { pattern: ID, max: 32 }));
  const cond = optional(o, "while", at, (x, a) => text(x, a, { pattern: /^!?[A-Za-z][A-Za-z0-9_.-]{0,63}$/ }));
  const out = optional(o, "out", at, (x, a) => readPoint(x, a));
  if (out !== undefined && !campaignMap(text(o.map, at.field("map"), { pattern: MAP }))) at.field("out").fail("is a campaign map's (in a game map the game walks it)");
  const named = {
    ...(id !== undefined ? { id } : {}),
    ...(out !== undefined ? { out } : {}),
    ...(cond !== undefined ? { while: cond.startsWith("!") ? { flag: cond.slice(1), not: true as const } : { flag: cond } } : {}),
  };
  const hour = o.at === undefined && one ? 0 : readHour(o.at ?? at.field("at").fail("wants its hour"), at.field("at"));
  const map = text(o.map, at.field("map"), { pattern: MAP });
  const gait = optional(o, "gait", at, (x, a) => text(x, a)) ?? "walk";
  if (gait !== "walk" && gait !== "run") return at.field("gait").fail('wants "walk" or "run"');
  if ([o.go, o.walk, o.path].filter((x) => x !== undefined).length !== 1) at.fail('wants one of "go" (a place), "walk" (a path\'s points) and "path" (a path drawn in the map)');
  if (o.by !== undefined && o.go === undefined) at.field("by").fail('is the way to a place: with "go"');
  if ((o.by !== undefined || o.path !== undefined) && !campaignMap(map)) at.field(o.by !== undefined ? "by" : "path").fail("is a campaign map's drawn path (in a game map the game finds the way)");
  if (o.path !== undefined) {
    for (const k of ["face", "animation", "pose", "rate", "expression", "sound", "closed"]) if (o[k] !== undefined) at.field(k).fail(k === "closed" ? "is the drawn path's own (a point's closed)" : 'is a place\'s: with "go"');
    return { ...named, at: hour, map, gait, path: text(o.path, at.field("path"), { pattern: PATH_NAME }) };
  }
  if (o.go !== undefined) {
    if (o.closed !== undefined) at.field("closed").fail('is a path\'s: with "walk"');
    const by = optional(o, "by", at, (x, a) => text(x, a, { pattern: PATH_NAME }));
    const face = optional(o, "face", at, (x, a) => number(x, a, { min: -360, max: 360 }));
    const animation = optional(o, "animation", at, (x, a) => text(x, a, { pattern: /^[A-Za-z][A-Za-z0-9_]{0,63}$/ }));
    const sound = optional(o, "sound", at, readWorkSound);
    const pose = optional(o, "pose", at, (x, a) => text(x, a, { pattern: /^[A-Za-z][A-Za-z0-9_]{0,62}$/ }));
    if (pose !== undefined && !campaignMap(map)) at.field("pose").fail("is a campaign map's (a game map's schedule has its animation)");
    const rate = optional(o, "rate", at, (x, a) => number(x, a, { min: 0, max: 16 }));
    if (rate !== undefined && pose === undefined) at.field("rate").fail('is a pose\'s speed: with "pose"');
    const expression = optional(o, "expression", at, (x, a) => text(x, a, { pattern: /^[A-Za-z][A-Za-z0-9_]{0,62}$/ }));
    if (expression !== undefined && !campaignMap(map)) at.field("expression").fail("is a campaign map's (held by the NPCs submod where it spawns them)");
    return {
      ...named,
      at: hour,
      map,
      gait,
      go: readPoint(o.go, at.field("go")),
      ...(face !== undefined ? { face } : {}),
      ...(animation !== undefined ? { animation } : {}),
      ...(pose !== undefined ? { pose } : {}),
      ...(rate !== undefined ? { rate } : {}),
      ...(expression !== undefined ? { expression } : {}),
      ...(sound !== undefined ? { sound } : {}),
      ...(by !== undefined ? { by } : {}),
    };
  }
  for (const k of ["face", "animation", "pose", "rate", "expression", "sound"]) if (o[k] !== undefined) at.field(k).fail('is a place\'s: with "go"');
  const closed = optional(o, "closed", at, (x, a) => {
    if (typeof x !== "boolean") a.fail("wants true or false");
    return x as boolean;
  }) ?? false;
  const walk = list(o.walk, at.field("walk"), { min: closed ? 3 : 2, max: 64 }).map((p, i) => readPoint(p, at.field("walk").index(i)));
  return { ...named, at: hour, map, gait, walk, closed };
}

const FLAG_COND = /^!?[A-Za-z][A-Za-z0-9_.-]{0,63}$/;
const STATE = /^[A-Za-z][A-Za-z0-9_]{0,62}$/;
function readReaction(v: Json, at: At): Reaction {
  const o = object(v, at, ["to", "within", "while", "play", "expression", "sound", "set", "for"]);
  const cond = optional(o, "while", at, (x, a) => text(x, a, { pattern: FLAG_COND }));
  const play = optional(o, "play", at, (x, a) => text(x, a, { pattern: STATE }));
  const expression = optional(o, "expression", at, (x, a) => text(x, a, { pattern: STATE }));
  const sound = optional(o, "sound", at, (x, a) => path(x, a, SOUND));
  const set = optional(o, "set", at, (x, a) => text(x, a, { pattern: /^:[A-Za-z][A-Za-z0-9_.-]{0,63}$/ }));
  if (play === undefined && expression === undefined && sound === undefined && set === undefined) at.fail('wants what it does: "play", "expression", "sound" or "set"');
  return {
    to: text(o.to, at.field("to"), { pattern: ID }),
    within: optional(o, "within", at, (x, a) => number(x, a, { min: 0.5, max: 20 })) ?? 3,
    ...(cond !== undefined ? { while: cond.startsWith("!") ? { flag: cond.slice(1), not: true as const } : { flag: cond } } : {}),
    ...(play !== undefined ? { play } : {}),
    ...(expression !== undefined ? { expression } : {}),
    ...(sound !== undefined ? { sound } : {}),
    ...(set !== undefined ? { set } : {}),
    for: optional(o, "for", at, (x, a) => number(x, a, { min: 0.2, max: 20 })) ?? 2.5,
  };
}
function readMove(v: Json, at: At): Move {
  const o = object(v, at, ["play", "speed"]);
  return { play: text(o.play, at.field("play"), { pattern: STATE }), speed: number(o.speed, at.field("speed"), { min: 0.2, max: 12 }) };
}

function readTalk(v: Json, at: At): Talk {
  // ("says" was here: an NPC's words are its dialog's now, data/npcs/<id>/dialog.json)
  const o = object(v, at, ["shop", "minigame"]);
  const shop = optional(o, "shop", at, (x, a) => text(x, a, { pattern: ID }));
  const minigame = optional(o, "minigame", at, (x, a) => text(x, a, { pattern: ID }));
  if (shop === undefined && minigame === undefined) at.fail('wants "shop" or "minigame"');
  if (shop !== undefined && minigame !== undefined) at.fail('one of "shop" and "minigame"');
  return { ...(shop !== undefined ? { shop } : {}), ...(minigame !== undefined ? { minigame } : {}) };
}

const PLACEMENT = /^(0x)?[0-9a-fA-F]{16}$/;

function readTakes(v: Json, at: At): Takes {
  const t = object(v, at, ["actor", "map", "placement"]);
  const map = text(t.map, at.field("map"), { pattern: MAP });
  if (campaignMap(map)) at.field("map").fail(`"${map}" is a map of the campaign's: a character is taken where the game placed it, in a map of the game's (KakarikoVillage)`);
  const placement = text(t.placement ?? at.field("placement").fail("wants its placement's id (16 hex digits: the NPCs' debug page's \"Take this one\", or mod catalog --maps, gives it)"), at.field("placement"), { pattern: PLACEMENT });
  return { actor: text(t.actor, at.field("actor"), { pattern: GAME_NAME }), map, placement: placement.replace(/^0x/, "").toLowerCase() };
}

function readMoved(o: { readonly [key: string]: Json }, at: At): Moved {
  const face = optional(o, "face", at, (x, a) => number(x, a, { min: -360, max: 360 }));
  return { go: readPoint(o.go ?? at.field("go").fail("wants where: [x, y, z], in the map's units"), at.field("go")), ...(face !== undefined ? { face } : {}) };
}

/** One of a taken character's `changes`: a place of its game day moved (`anchor`, `go`, `face`), or its walked path
 *  made anew (`rail`, `closed`). A span of its day (`at`, `until`) is not yet: Longshot replaces a game character's
 *  day whole. */
function readChange(v: Json, at: At, takes: Takes): Change {
  if (v !== null && typeof v === "object" && !Array.isArray(v) && ((v as { [k: string]: Json }).at !== undefined || (v as { [k: string]: Json }).until !== undefined)) {
    at.field((v as { [k: string]: Json }).at !== undefined ? "at" : "until").fail(`is a span of its day, not yet (Longshot replaces a game character's day whole): give its whole "day"`);
  }
  const o = object(v, at, ["anchor", "go", "face", "rail", "closed"]);
  if ((o.anchor === undefined) === (o.rail === undefined)) at.fail('wants one of "anchor" (a place of its game day moved) and "rail" (the path its game day walks, made anew)');
  if (o.anchor !== undefined) {
    if (o.closed !== undefined) at.field("closed").fail(`is a rail's: with "rail"`);
    const anchor = text(o.anchor, at.field("anchor"), { pattern: PLACEMENT }).replace(/^0x/, "").toLowerCase();
    if (anchor === takes.placement) at.field("anchor").fail(`is the character's own placement: "place" moves it`);
    return { anchor, ...readMoved(o, at) };
  }
  for (const k of ["go", "face"]) if (o[k] !== undefined) at.field(k).fail(`is a place's: with "anchor"`);
  const closed = optional(o, "closed", at, (x, a) => {
    if (typeof x !== "boolean") a.fail("wants true or false");
    return x as boolean;
  }) ?? false;
  return { rail: list(o.rail, at.field("rail"), { min: closed ? 3 : 2, max: 64 }).map((p, i) => readPoint(p, at.field("rail").index(i))), closed };
}

/** A character the game placed, taken where it stands. A field present changes that part of it, a field absent leaves
 *  it the game's: with `takes` alone nothing of it changes (the file names it: a quest's step, a scene's shot). */
function readTaken(o: { readonly [key: string]: Json }, at: At): Npc {
  for (const [k, why] of [
    ["look", "a taken character has its own body (its actor's): no look"],
    ["moves", "the game walks a taken character by its own schedule: no moves"],
    ["unseen", "a taken character is the game's, seen as the game shows it"],
  ] as const) {
    if (o[k] !== undefined) at.field(k).fail(why);
  }
  object(o, at, ["format", "id", "takes", "name", "age", "day", "place", "changes", "talk", "voice", "reacts"]);
  const age = text(o.age, at.field("age"));
  if (age !== "child" && age !== "adult") return at.field("age").fail('wants "child" or "adult": which of its map\'s two files it is placed in');
  const takes = readTakes(o.takes, at.field("takes"));
  const all = o.day === undefined ? [] : list(o.day, at.field("day"), { min: 1, max: 10 });
  all.forEach((x, i) => {
    if (x !== null && typeof x === "object" && !Array.isArray(x) && "hide" in x) at.field("day").index(i).fail("hides in a seek: not a taken character (the seek's spots are held by a flag, which the game's schedule does not take)");
  });
  const day: Action[] = all.length ? all.map((x, i) => readAction(x, at.field("day").index(i), all.length === 1, takes)) : [{ at: 0, map: takes.map, gait: "walk", own: true }];
  for (let i = 1; i < day.length; i++) {
    if (day[i].at <= day[i - 1].at) at.field("day").index(i).field("at").fail("comes before the action above it: the day is in the order of the hours");
  }
  day.forEach((a, i) => {
    if (a.id !== undefined && day.findIndex((b) => b.id === a.id) < i) at.field("day").index(i).field("id").fail(`"${a.id}" names an action above already`);
  });
  // (what the game's schedule of one character holds: one path, 9 places, 10 actions)
  if (day.filter((a) => "walk" in a).length > 1) at.field("day").fail(`walks two paths in ${takes.map}: one a map`);
  if (day.filter((a) => "go" in a).length > 9) at.field("day").fail(`goes to more than 9 places in ${takes.map}`);
  const talk = optional(o, "talk", at, readTalk);
  const voice = optional(o, "voice", at, (x, a) => path(x, a, SOUND));
  const reacts = optional(o, "reacts", at, (x, a) => list(x, a, { min: 1, max: 8 }).map((r, i) => readReaction(r, a.index(i))));
  const name = optional(o, "name", at, (x, a) => localized(x, a));
  const place = optional(o, "place", at, (x, a) => readMoved(object(x, a, ["go", "face"]), a));
  const changes = optional(o, "changes", at, (x, a) => list(x, a, { min: 1, max: 10 }).map((c, i) => readChange(c, a.index(i), takes)));
  // (a day of ours goes to its own places and walks its own path: the game's anchors and rail are not walked then)
  if (changes !== undefined && o.day !== undefined) at.field("changes").fail(`changes the game's own day (its places, its path): with a "day" of yours, change that day instead`);
  changes?.forEach((c, i) => {
    if ("rail" in c && changes.findIndex((d) => "rail" in d) < i) at.field("changes").index(i).field("rail").fail("is changes' second rail: a character walks one path a map");
    if ("anchor" in c && changes.findIndex((d) => "anchor" in d && d.anchor === c.anchor) < i) at.field("changes").index(i).field("anchor").fail(`moves ${c.anchor} again: one change a place`);
  });
  return {
    id: text(o.id, at.field("id"), { pattern: ID, max: 20 }),
    name: name ?? takes.actor,
    look: takes.actor,
    takes,
    ...(name !== undefined ? { renamed: true as const } : {}),
    ...(place !== undefined ? { place } : {}),
    ...(changes !== undefined ? { changes } : {}),
    age,
    day,
    ...(talk !== undefined ? { talk } : {}),
    ...(voice !== undefined ? { voice } : {}),
    ...(reacts !== undefined ? { reacts } : {}),
  };
}

function readNpc(o: { readonly [key: string]: Json }, at: At): Npc {
  if (o.takes !== undefined) return readTaken(o, at);
  object(o, at, ["format", "id", "name", "look", "age", "day", "talk", "voice", "unseen", "reacts", "moves"]);
  if (o.look === undefined) at.fail('wants one of "look" (a new character: the game\'s character it is a copy of) and "takes" (a character the game placed, taken where it stands)');
  const age = text(o.age, at.field("age"));
  if (age !== "child" && age !== "adult") return at.field("age").fail('wants "child" or "adult"');
  const all = list(o.day, at.field("day"), { min: 1, max: 16 });
  // (a hiding: its seek named; its places are the seek's, added once the seeks are read)
  const hides = all.flatMap((x, i) => (x !== null && typeof x === "object" && !Array.isArray(x) && "hide" in x ? [i] : []));
  if (hides.length > 1) at.field("day").index(hides[1]).fail("hides twice: one seek a day");
  const hide = hides.length
    ? text(object(all[hides[0]], at.field("day").index(hides[0]), ["hide"]).hide, at.field("day").index(hides[0]).field("hide"), { pattern: ID, max: 24 })
    : undefined;
  // (each action's place in the file's day, hidings counted: what an error names)
  const places = all.map((_, i) => i).filter((i) => !hides.includes(i));
  if (!places.length) at.field("day").fail("only hides: wants its own place too, where it is when not hiding");
  const day = places.map((i) => readAction(all[i], at.field("day").index(i), places.length === 1));
  // (two actions may start at one hour when their `while` tells them apart: one held while a flag is set, one while not)
  const apart = (x: Action, y: Action): boolean => !!x.while && !!y.while && x.while.flag === y.while.flag && !x.while.not !== !y.while.not;
  for (let i = 1; i < day.length; i++) {
    if (day[i].at < day[i - 1].at || (day[i].at === day[i - 1].at && !apart(day[i], day[i - 1]))) {
      at.field("day").index(places[i]).field("at").fail("comes before the action above it: the day is in the order of the hours");
    }
  }
  day.forEach((a, i) => {
    if (a.id !== undefined && day.findIndex((b) => b.id === a.id) < i) at.field("day").index(places[i]).field("id").fail(`"${a.id}" names an action above already`);
  });
  const maps = new Map<string, Action[]>();
  for (const a of day) maps.set(a.map, [...(maps.get(a.map) ?? []), a]);
  for (const [map, acts] of maps) {
    // (what the game's schedule of one character in one map holds: one path, 9 places, 10 actions)
    if (acts.filter((a) => "walk" in a || "path" in a).length > 1) at.field("day").fail(`walks two paths in ${map}: one a map`);
    if (acts.filter((a) => "go" in a).length > 9) at.field("day").fail(`goes to more than 9 places in ${map}`);
    if (acts.length > 10) at.field("day").fail(`has more than 10 actions in ${map}`);
  }
  if (maps.size > 4) at.field("day").fail("goes through more than 4 maps");
  const talk = optional(o, "talk", at, readTalk);
  const voice = optional(o, "voice", at, (x, a) => path(x, a, SOUND));
  const unseen = optional(o, "unseen", at, (x, a) => (x === true || x === false ? x : a.fail("is true or false")));
  const reacts = optional(o, "reacts", at, (x, a) => list(x, a, { min: 1, max: 8 }).map((r, i) => readReaction(r, a.index(i))));
  const moves = optional(o, "moves", at, (x, a) => {
    const m = object(x, a, ["walk", "run"]);
    const walk = optional(m, "walk", a, readMove);
    const run = optional(m, "run", a, readMove);
    if (!walk && !run) a.fail('wants "walk" or "run"');
    return { ...(walk ? { walk } : {}), ...(run ? { run } : {}) };
  });
  return {
    id: text(o.id, at.field("id"), { pattern: ID, max: 20 }),
    name: localized(o.name ?? at.field("name").fail("wants its name"), at.field("name")),
    look: text(o.look, at.field("look"), { pattern: GAME_NAME }),
    age,
    day,
    ...(talk !== undefined ? { talk } : {}),
    ...(voice !== undefined ? { voice } : {}),
    ...(hide !== undefined ? { hide } : {}),
    ...(unseen ? { unseen: true as const } : {}),
    ...(reacts !== undefined ? { reacts } : {}),
    ...(moves !== undefined ? { moves } : {}),
  };
}

/** Version 1's `talk.says`: its words are the NPC's dialog's now (data/npcs/<id>/dialog.json), not carried over; a talk that only
 *  said something is gone. */
function fromV1(o: { readonly [key: string]: Json }): { readonly [key: string]: Json } {
  const talk = o.talk;
  if (talk === null || typeof talk !== "object" || Array.isArray(talk)) return o;
  const { says: _says, ...rest } = talk as { readonly [key: string]: Json };
  const { talk: _talk, ...others } = o;
  return Object.keys(rest).length ? { ...others, talk: rest } : others;
}

/** Version 3 adds `takes`: a version-2 file is a `look` NPC, read as it is. Version 4 (2026-12-10) adds a taken
 *  character's `place` and `changes`: a version-3 file reads as it is. */
export const NPC: Versions<Npc> = { structure: "npc", current: 4, migrate: { 1: fromV1, 2: (o) => o, 3: (o) => o }, read: readNpc };

/** Whether a taken character's file gives it a day: without one its day is the game's own (`own`). */
export const ownDay = (npc: Npc): boolean => npc.day.some((a) => "own" in a);

export function readNpcFile(file: string, value: Json): Npc {
  return readFile(NPC, file, value);
}

/** How the runtime reads a campaign flag by its id (the flags submod's client); until it says, every flag reads unset
 *  (the content stage). Each mod running this file has its own: the NPCs submod's entry and the campaign's each say. */
let flagSet: (id: string) => boolean = () => false;
export function readFlagsWith(read: (id: string) => boolean): void {
  flagSet = read;
}

/** Whether an action holds now by its `while`. */
export const holdsNow = (a: { readonly while?: { readonly flag: string; readonly not?: true } }): boolean => !a.while || flagSet(a.while.flag) !== Boolean(a.while.not);

/** What its day has it do at this hour: of the actions holding now (their `while`), the last started by then (the
 *  last of the day before the first); null when none holds (a day wholly under flags, none set as it wants): the NPC
 *  is nowhere then, until one holds. */
export function actionAt(npc: Npc, hour: number): Action | null {
  const day = npc.day.filter(holdsNow);
  if (!day.length) return null;
  let a = day[day.length - 1];
  for (const x of day) if (x.at <= hour) a = x;
  return a;
}

/** The maps of its day, in the order first gone to. */
export const mapsOf = (npc: Npc): string[] => [...new Set(npc.day.map((a) => a.map))];
