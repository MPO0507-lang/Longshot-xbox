// The runtime with no campaign but the fixture (test/fixture): days Flame of Hope's data does not have (two joined
// maps, a turned one, a day that goes on to a scheduled map, a copy the game refuses), so they are tested whichever
// campaign the mod is played with, and when it is tested alone. The readers' answers are asked of this file's own copy
// of them, over days written here (their flags the test's); what the runtime does is the mod's own, over the fixture's
// NPCs (`walker`, `lodger`, `strider`), its flags and the item shown from stand-ins of the flags and items mods.

import { list } from "longshot/actors";
import type { FakeGame, FakeModStandIn, Tests } from "longshot/testing";
import { fakeOnly } from "./fake.ts";

import type { Json } from "../vendor/@longshot/campaign-lib@0.1.0/dist/data/read.js";
import { MODS } from "../vendor/@longshot/campaign-lib@0.1.0/dist/data/mods.js";
import { LIFT } from "../vendor/@longshot/campaign-lib@0.1.0/dist/maps/map.js";
import { mapGameName as gameName } from "../vendor/@longshot/campaign-lib@0.1.0/dist/maps/names.js";
import { type Place, setPlaces, setWalkPaths } from "../vendor/@longshot/campaign-lib@0.1.0/dist/maps/places.js";
import { checkMoves } from "../vendor/@longshot/campaign-lib@0.1.0/dist/npcs/catalog.js";
import { copyRef } from "../vendor/@longshot/campaign-lib@0.1.0/dist/npcs/names.js";
import {
  type Npc,
  actionAt,
  readFlagsWith,
  readNpcFile,
} from "../vendor/@longshot/campaign-lib@0.1.0/dist/npcs/npc.js";
import { copyHere, presentNow, spotNow } from "../vendor/@longshot/campaign-lib@0.1.0/dist/npcs/present.js";
import { doing, startCampaignNpcs } from "../src/present.ts";
import { fromGame, toGame } from "../src/spots.ts";
import { placeHere } from "../src/debug.tsx";
import { ONE_LEVEL, type Walking, lacks, navWay, step } from "../src/walks.ts";

// (what the fixture's NPCs ask of the sibling mods, each stood in where the test has not: a hider's seek is the
// minigames mod's, a place in a campaign map the maps mod's, a keeper's sale the shops mod's, a show the items mod's)
function standIns(game: FakeGame): void {
  const maps = { laid: () => null, music: () => false };
  for (const [name, exports] of [
    ["minigames", {}],
    ["maps", maps],
    ["shops", {}],
    ["items", {}],
  ] as const) {
    // (by the shared ids: the system mod's own when the mod is made one)
    const id = MODS[name];
    if (!game.mod(id)) game.fakeMod(id, { exports: exports as never });
  }
}

function made(game: FakeGame) {
  if (!game.content) throw new Error("no content stage: the mod's content module did not run");
  return game.content;
}

const said = (game: FakeGame) => game.logs.map((l) => l.text);

const FLAGS = MODS.flags;
const ITEMS = MODS.items;

/** The mod started over the fixture campaign, a playthrough loaded; the flags and items mods stood in: `flag` sets a
 *  campaign flag as the flags mod tells it, `items` emits the items mod's events. */
async function begin(game: FakeGame): Promise<{ flag(id: string, value: number): void; items: FakeModStandIn }> {
  const kept: { [name: string]: number } = {};
  const flags = game.fakeMod(FLAGS, {
    exports: { all: () => ({ ...kept }), set: (name: string, value: number) => ((kept[name] = value), true) },
  });
  const items = game.fakeMod(ITEMS);
  standIns(game);
  game.addMod("test/fixture");
  await game.start();
  for (let n = 0; n < 240 && !said(game).includes("npcs: started"); n++) await game.frames(1);
  game.loadSlot(0);
  return {
    flag(id, value) {
      kept[`:${id}`] = value;
      flags.emit("changed", { name: `:${id}`, value });
    },
    items,
  };
}

/** The fixture's map of the campaign, as the game names it. */
const TOWN = () => gameName("emberfall");
/** The mod's own spawn of a copy, once the game lists it. */
const spawnOf = (game: FakeGame, copy: string) =>
  game.spawned.live.find((s) => s.type === made(game).names[copy] && s.key && s.state !== "removing");
async function spawnedOf(game: FakeGame, copy: string) {
  for (let n = 0; n < 240 && !spawnOf(game, copy); n++) await game.frames(1);
  const it = spawnOf(game, copy);
  if (!it) throw new Error(`${copy} not spawned: ${JSON.stringify(game.spawned)} ${said(game).join(" | ")}`);
  return it;
}

/** An NPC of the test's: the fixture's `walker` (its copies are made by the fixture's content) with this day. */
const walker = (day: unknown[], more: { [field: string]: unknown } = {}, id = "walker"): Npc =>
  readNpcFile(`npcs/${id}/npc.json`, {
    format: "flame.npc/2",
    id,
    name: "Walker",
    look: "Npc_Hylia_003_Child",
    age: "child",
    day,
    ...more,
  } as unknown as Json);

/** Two campaign maps joined into one map of the game: `beta` moved 55 m north of `alpha`, and turned a quarter. */
const JOINED: [string, Place][] = [
  ["alpha", { game: "Alpha", offset: [0, 0, 0], turn: 0, members: ["alpha", "beta"] }],
  ["beta", { game: "Alpha", offset: [0, 0, -55], turn: 90, members: ["alpha", "beta"] }],
];

/** The test's own flags and places put back, whatever the test did. */
function reset(): void {
  readFlagsWith(() => false);
  setPlaces(new Map());
}

/** The runtime over the test's NPCs: their copies named in full, as a test is not the mod itself. */
const run = (npcs: readonly Npc[]) => startCampaignNpcs(npcs, () => true, copyRef);

const round = (p: readonly number[]) => p.map((n) => Math.round(n * 100) / 100);

export default fakeOnly({
  "in two joined maps (one map of the game), an NPC's copy is found whichever of its copies stands there": async (
    game: FakeGame,
    assert,
  ) => {
    await begin(game);
    setPlaces(new Map(JOINED));
    let moved = true;
    readFlagsWith((id) => id === "Moved" && moved);
    const npc = walker([
      { at: 0, map: "alpha", go: [0, 0, 0], while: "!Moved" },
      { at: 0, map: "beta", go: [1, 0, 1], while: "Moved" },
    ]);
    game.enterMap(gameName("alpha"), { timeOfDay: 9 });
    assert.equal(gameName("beta"), gameName("alpha"), "joined: one map of the game");
    // (its copy of the second map stands there: a hider at a spot of that map, the first map's copy never made)
    game.setActor("second", { file: made(game).names.Walker1, position: { x: 1, y: LIFT, z: -54 } });
    await game.frames(2);
    assert.ok(copyHere(npc), "found, though its first map's copy is not there");
    assert.equal(presentNow([npc]).length, 1);
    // (walked over the seam, the same actor: its day is the first map's now, its copy still the second's)
    moved = false;
    assert.equal(spotNow(npc, 9, gameName("alpha"))?.copy, "Walker0");
    assert.equal(presentNow([npc]).length, 1, "still found: any of its copies in this map of the game");
    assert.ok(copyHere(npc));
    reset();
  },
  "an NPC stood in a map of the game's is found there too, where the game has its copy: its talk, its host's key":
    async (game: FakeGame, assert) => {
      await begin(game);
      const npc = walker([
        { at: "6:00", map: "TestVillage", go: [5, 0, 5] },
        { at: "20:00", map: "TestField", go: [0, 0, 0] },
      ]);
      game.enterMap("TestVillage", { timeOfDay: 9 });
      await game.frames(2);
      assert.deepEqual(presentNow([npc]), [], "its copy not in the game yet");
      // (the game walks it by its schedule: found where it stands, not at its data's place)
      game.setActor("villager", { file: made(game).names.Walker0, position: { x: 7, y: 0, z: 6 } });
      await game.frames(2);
      const found = presentNow([npc]);
      assert.equal(found.length, 1, "found in a map of the game's");
      assert.deepEqual([found[0].at, typeof found[0].key], [{ x: 7, y: 0, z: 6 }, "string"]);
      // (at night its day has it in the field: a copy still listed in the village is not it)
      game.setState({ timeOfDay: 21 });
      await game.frames(2);
      assert.deepEqual(presentNow([npc]), []);
      reset();
    },
  "an NPC the runtime spawns faces as its map is turned among the maps it is joined to": async (
    game: FakeGame,
    assert,
  ) => {
    await begin(game);
    setPlaces(new Map(JOINED));
    const npc = walker([{ map: "beta", go: [1, 0, 2], face: 180, while: "!Gone" }]);
    const spot = spotNow(npc, 9, gameName("alpha"));
    assert.equal(spot?.yaw, 270, "its face and the map's turn, as a scheduled copy's");
    assert.deepEqual(round([spot!.at.x, spot!.at.y, spot!.at.z]), [2, LIFT, -56], "placed as the map is");
    reset();
  },
  "a spot of the data's and where the game has it: a campaign map's lifted, turned and moved; a game map's as it is": (
    _game: FakeGame,
    assert,
  ) => {
    setPlaces(new Map(JOINED));
    assert.deepEqual(round(toGame("alpha", [6.5, 0, 9])), [6.5, LIFT, 9]);
    assert.deepEqual(round(toGame("beta", [6.5, 0, 9])), [9, LIFT, -61.5], "turned a quarter, then moved");
    assert.deepEqual(
      round(fromGame("beta", toGame("beta", [6.5, 0.25, 9]))),
      [6.5, 0.25, 9],
      "and back: the data's line",
    );
    assert.deepEqual(fromGame("KakarikoVillage", [3, 4, 5]), [3, 4, 5]);
    assert.deepEqual(toGame("KakarikoVillage", [3, 4, 5]), [3, 4, 5]);
    reset();
  },
  "a copy the game refuses to be asked for is left, with no fault": async (game: FakeGame) => {
    await begin(game);
    // (`ghost` has no copy in the content: the game's spawn throws for it, as it does past its limits or in a co-op
    // room. A fault in the look would fail this test: the runner's budget is a mod's)
    const ghost = walker([{ map: "alpha", go: [0, 0, 0], while: "!Gone" }], {}, "ghost");
    startCampaignNpcs([ghost]);
    game.enterMap(gameName("alpha"), { timeOfDay: 9 });
    await game.frames(120);
    reset();
  },
  "an NPC spawned here whose day goes on to a map where the game keeps it by its schedule is taken away here": async (
    game: FakeGame,
    assert,
  ) => {
    await begin(game);
    // (the lodger: held by a flag in the town, spawned there by the runtime; plain in `meadow` from 20:00, the game's there)
    game.enterMap(TOWN(), { timeOfDay: 9 });
    await spawnedOf(game, "Lodger0");
    game.setState({ timeOfDay: 20.5 });
    await game.frames(120);
    assert.equal(
      spawnOf(game, "Lodger0"),
      undefined,
      `in the meadow from 20:00: not left standing in the town: ${JSON.stringify(game.spawned.live)}`,
    );
  },
  "a copy the game keeps by its schedule in a campaign map is taken away while its NPC's day has it in another map":
    async (game: FakeGame, assert) => {
      await begin(game);
      // (the walker: the town by day, the meadow from 20:00, plain in both: the game places a copy in each)
      game.enterMap(TOWN(), { timeOfDay: 22 });
      game.setActor("walker-in-town", { file: made(game).names.Walker0, position: { x: 2, y: LIFT, z: 2 } });
      await game.frames(30);
      assert.ok(said(game).includes("walker: in meadow at this hour, not in emberfall"), said(game).join(" | "));
      // (by day it is the town's: left there)
      game.enterMap(TOWN(), { timeOfDay: 9 });
      game.setActor("walker-in-town", { file: made(game).names.Walker0, position: { x: 2, y: LIFT, z: 2 } });
      await game.frames(30);
      assert.equal(said(game).filter((l) => l.startsWith("walker: in ")).length, 1, "not taken away at its own hours");
    },
  "a look without a move's state is put at its place; another look with a state of that name still walks": async (
    game: FakeGame,
    assert,
  ) => {
    await begin(game);
    game.enterMap(TOWN(), { timeOfDay: 9 });
    const key = (await spawnedOf(game, "Strider0")).key!;
    // (the fake game's looks have Idle, Walk and Roll: a move of a state none has)
    const move = { play: "Test_Move_Hop", speed: 1 };
    const way = (look: string): Walking => ({
      points: [
        { x: 0, y: LIFT, z: 0 },
        { x: 0, y: LIFT, z: 5 },
      ],
      d: 0,
      length: 5,
      move,
      then: { kind: "stand" },
      look,
    });
    assert.equal(step(key, way("Npc_Without_Hop"), 0.1), true, "at its end at once");
    assert.equal(lacks(move, "Npc_Without_Hop"), true);
    assert.equal(lacks(move, "Npc_Other_Look"), false, "known of that look alone");
  },
  "a walker shown an item it reacts to stands and reacts: not walked on, nor turned back to its way, until it is done":
    async (game: FakeGame, assert) => {
      const { flag, items } = await begin(game);
      game.enterMap(TOWN(), { timeOfDay: 9 });
      const it = await spawnedOf(game, "Strider0");
      const moves = () => game.actorWrites.filter((w) => w.key === it.testKey && w.position);
      const body = () => game.animation(it.testKey).slots[0]?.name;
      flag("Moved", 1);
      for (let n = 0; n < 120 && body() !== "Walk"; n++) await game.frames(1);
      await game.frames(30);
      assert.equal(body(), "Walk", `walking to its second place: ${said(game).join(" | ")}`);
      // (Link shows the pearl beside it)
      const p = moves().at(-1)!.position!;
      items.emit("shown", { item: "pearl", tier: "pearl", at: { x: p.x + 1, y: p.y, z: p.z } });
      for (let n = 0; n < 30 && !said(game).includes("npcs: strider reacts to pearl"); n++) await game.frames(1);
      assert.ok(said(game).includes("npcs: strider reacts to pearl"), said(game).join(" | "));
      await game.frames(2);
      const stood = moves().length;
      await game.frames(20);
      assert.equal(moves().length, stood, "stands while it reacts");
      assert.equal(body(), "Roll", "its reaction on its body, not its walk again");
      await game.frames(120);
      assert.ok(moves().length > stood + 30, "walks on once it is done");
      assert.equal(body(), "Walk");
    },
  "an NPC asleep whose day moved it on, and that never wakes though Link stands by it, is made again at its new place":
    async (game: FakeGame, assert) => {
      const { flag } = await begin(game);
      game.enterMap(TOWN(), { timeOfDay: 9 });
      const it = await spawnedOf(game, "Strider0");
      // (the game takes the copy out of its list: asleep, or gone for good; its day moves on meanwhile)
      game.setPlayer({ position: { x: 20, y: LIFT, z: 1 } });
      game.removeActor(it.testKey);
      await game.frames(30);
      assert.ok(
        said(game).some((l) => l.startsWith("npcs: strider asleep")),
        said(game).join(" | "),
      );
      flag("Moved", 1);
      // (Link by where it stood: it is given 10 looks, 5 s, to wake)
      await game.frames(8 * 60);
      const again = game.spawned.live.filter((s) => s.type === made(game).names.Strider0 && s.testKey !== it.testKey);
      assert.equal(again.length, 1, `made again: ${JSON.stringify(game.spawned)} ${said(game).join(" | ")}`);
      assert.deepEqual([again[0].position.x, again[0].position.z], [20, 30], "at its new place");
    },
  "a way the game's navmesh does not take to the end is walked to where the navmesh ends: never on through the ground to a place on another level":
    (_game: FakeGame, assert) => {
      const from = { x: 0, y: 0, z: 0 };
      // (the town's floor, its path toward a grotto 5 m below stopped at the floor's edge, 10 m on)
      const edge = { x: 10, y: 0, z: 0 };
      const grotto = { x: 12, y: -5, z: 0 };
      const partial = { points: [from, { x: 5, y: 0, z: 0 }, edge], complete: false };
      const below = navWay(from, grotto, partial, false, false);
      assert.equal(
        below,
        null,
        `no way to the grotto: the caller puts the walker there, never walks it through the floor: ${JSON.stringify(below)}`,
      );
      // (a place a step off the navmesh's end, on its level: walked to the end, then on to the place)
      const step = { x: 11, y: ONE_LEVEL / 2, z: 0 };
      assert.deepEqual(navWay(from, step, partial, false, false), [from, { x: 5, y: 0, z: 0 }, edge, step]);
      // (a whole way: its ends the two places themselves, as before)
      assert.deepEqual(
        navWay(
          from,
          edge,
          {
            points: [
              { x: 0.1, y: 0, z: 0 },
              { x: 5, y: 0, z: 0 },
              { x: 9.9, y: 0, z: 0 },
            ],
            complete: true,
          },
          true,
          false,
        ),
        [from, { x: 5, y: 0, z: 0 }, edge],
      );
    },
  "an NPC the runtime spawns in a campaign map whose day goes on to another map, scheduled or the game's, wants its look's move: it walks out, never vanishes":
    (_game: FakeGame, assert) => {
      // (held by a flag in the town, spawned there; then plain in the meadow, where the game keeps it by its schedule)
      const toScheduled = walker([
        { at: 0, map: "emberfall", go: [4, 0, 4], while: "!Away" },
        { at: "20:00", map: "meadow", go: [1, 0, 1] },
      ]);
      assert.throws(() => checkMoves([toScheduled]), /between maps.*moves\.walk/);
      // (then in a map of the game's own)
      const day = [
        { at: 0, map: "emberfall", go: [4, 0, 4], pose: "Sit" },
        { at: "20:00", map: "TestVillage", go: [1, 0, 1] },
      ];
      assert.throws(() => checkMoves([walker(day)]), /between maps.*moves\.walk/);
      checkMoves([walker(day, { moves: { walk: { play: "Walk", speed: 1 } } })]);
      // (a plain day in two maps: the game's schedule in each, the runtime moves nothing)
      checkMoves([
        walker([
          { at: 0, map: "emberfall", go: [4, 0, 4] },
          { at: "20:00", map: "meadow", go: [1, 0, 1] },
        ]),
      ]);
    },
  "an NPC whose every action is under a flag is nowhere while none holds: never placed from the start": async (
    game: FakeGame,
    assert,
  ) => {
    const { flag } = await begin(game);
    // (the reader's answer, over the fixture's newcomer's day: its flag the test's)
    let arrived = false;
    readFlagsWith((id) => id === "Arrived" && arrived);
    const day = walker([{ at: 0, map: "emberfall", go: [3, 0, 3], while: "Arrived" }]);
    assert.equal(actionAt(day, 9), null, "no action of its day holds");
    assert.equal(spotNow(day, 9, TOWN()), null);
    arrived = true;
    assert.equal(actionAt(day, 9)?.map, "emberfall");
    reset();
    // (the mod's runtime over the fixture's newcomer: not in the town until its flag is set)
    game.enterMap(TOWN(), { timeOfDay: 9 });
    await spawnedOf(game, "Strider0");
    await game.frames(60);
    assert.equal(
      spawnOf(game, "Newcomer0"),
      undefined,
      `not spawned before its flag: ${JSON.stringify(game.spawned.live)}`,
    );
    flag("Arrived", 1);
    await spawnedOf(game, "Newcomer0");
  },
  "an NPC walking out of the map whose day brings it back before it is gone walks back to its place: never removed at the way out and made again":
    async (game: FakeGame, assert) => {
      const { flag } = await begin(game);
      game.enterMap(TOWN(), { timeOfDay: 9 });
      const it = await spawnedOf(game, "Rover0");
      flag("Gone", 1);
      for (let n = 0; n < 120 && !said(game).includes("npcs: rover walks out of the map, toward meadow"); n++)
        await game.frames(1);
      assert.ok(said(game).includes("npcs: rover walks out of the map, toward meadow"), said(game).join(" | "));
      // (a second on its way, 2 m of the 30: its day turned back)
      await game.frames(60);
      flag("Gone", 0);
      // (past the time it would have taken to reach the way out, 15 s)
      await game.frames(20 * 60);
      const rovers = [...game.spawned.live, ...game.spawned.ended].filter((s) => s.type === made(game).names.Rover0);
      assert.deepEqual(
        rovers.map((s) => s.testKey),
        [it.testKey],
        `the same actor all along: ${JSON.stringify(game.spawned)} ${said(game).join(" | ")}`,
      );
      assert.ok(!said(game).includes("npcs: rover left the map"), said(game).join(" | "));
      const at = game.actorWrites.filter((w) => w.key === it.testKey && w.position).at(-1)?.position;
      assert.deepEqual([at?.x, at?.z], [-10, 0], `back at its place: ${JSON.stringify(at)}`);
    },
  "an NPC's animation at its place, refused while the game is not in play (a menu, a scene), is played once it is":
    async (game: FakeGame, assert) => {
      await begin(game);
      game.enterMap(TOWN(), { timeOfDay: 9 });
      await game.frames(2);
      game.setActor("arrived", { file: made(game).names.Newcomer0, position: { x: 3, y: LIFT, z: 3 } });
      await game.frames(2);
      const key = list({ file: copyRef("Newcomer0") })[0]?.key;
      assert.ok(key, "listed");
      // (the menu open as it gets to its place: the game takes no play then)
      game.setState({ mode: "paused" });
      doing(key!, "Roll", "newcomer");
      await game.frames(30);
      game.setState({ mode: "play" });
      for (let n = 0; n < 60 && game.animation("arrived").slots[0]?.name !== "Roll"; n++) await game.frames(1);
      assert.equal(
        game.animation("arrived").slots[0]?.name,
        "Roll",
        `its action's animation, once in play: ${said(game).join(" | ")}`,
      );
    },
  "a walker whose move the game would not play for a while is put at its place for that walk alone: its look still walks after":
    async (game: FakeGame, assert) => {
      await begin(game);
      game.enterMap(TOWN(), { timeOfDay: 9 });
      const key = (await spawnedOf(game, "Strider0")).key!;
      const move = { play: "Walk", speed: 1 };
      const way = (): Walking => ({
        points: [
          { x: 0, y: LIFT, z: 0 },
          { x: 0, y: LIFT, z: 50 },
        ],
        d: 0,
        length: 50,
        move,
        then: { kind: "stand" },
        look: "Npc_Busy_Look",
      });
      // (the game out of play: `play` answers false every frame, its look's state not in question)
      game.setState({ mode: "paused" });
      const first = way();
      let ended = false;
      for (let n = 0; n < 40 && !ended; n++) ended = step(key, first, 0.016);
      assert.ok(ended, "that walk put at its place");
      game.setState({ mode: "play" });
      assert.equal(lacks(move, "Npc_Busy_Look"), false, "its look is not taken to lack Walk");
      const second = way();
      assert.equal(step(key, second, 0.016), false, "the next walk of that look walks");
      assert.ok(second.d > 0 && second.d < 50);
    },
  "the debug page's Place here answers only for the NPC's map Link is in, and not for a path the map draws": async (
    game: FakeGame,
    assert,
  ) => {
    await begin(game);
    const npc = walker([{ at: 0, map: "emberfall", go: [1, 0, 1] }]);
    // (Link in a map of the game's, not the NPC's: his spot is no line of its map)
    game.enterMap("TestVillage", { timeOfDay: 9 });
    game.setPlayer({ position: { x: 5, y: 0, z: 5 } });
    await game.frames(2);
    assert.match(await placeHere(npc), /not in emberfall/);
    // (in its map: its data's line)
    game.enterMap(TOWN(), { timeOfDay: 9 });
    game.setPlayer({ position: { x: 5, y: LIFT, z: 5 } });
    await game.frames(2);
    assert.equal(await placeHere(npc), "walker day[0] (emberfall) go: [5,0,5]");
    // (a path the map draws by name: its points are the map's empties, no line of the data's)
    setWalkPaths([
      [
        "emberfall",
        [
          {
            name: "loop",
            points: [
              [0, 0, 0],
              [4, 0, 0],
            ],
            closed: false,
          },
        ],
      ],
    ]);
    const round = walker([{ at: 0, map: "emberfall", path: "loop" }]);
    assert.match(await placeHere(round), /drawn path "loop"/);
    setWalkPaths([]);
    reset();
  },
  "the debug page's buttons show their words (the kit's Button shows its children; its label is only the help box's)":
    async (game: FakeGame, assert) => {
      await begin(game);
      game.ui.openDebug(game.manifest.id);
      for (let n = 0; n < 30 && game.ui.findAll({ kind: "Pressable" }).length === 0; n++) await game.frames(1);
      const buttons = game.ui
        .findAll({ kind: "Pressable" })
        .filter((b) => /Ground|Place|Take/.test(String(b.props?.label)));
      assert.ok(buttons.length >= 3, `the page's buttons: ${buttons.length}`);
      for (const b of buttons)
        assert.equal(game.ui.text(b), String(b.props?.label), `the words shown on "${b.props?.label}"`);
    },
} satisfies Tests);
