// The runtime with no campaign but the fixture (test/fixture): days Flame of Hope's data does not have (two joined
// maps, a turned one, a day that goes on to a scheduled map, a copy the game refuses), so they are tested whichever
// campaign the mod is played with, and when it is tested alone. The readers' answers are asked of this file's own copy
// of them, over days written here (their flags the test's); what the runtime does is the mod's own, over the fixture's
// NPCs (`walker`, `lodger`, `strider`), its flags and the item shown from stand-ins of the flags and items mods.

import type { FakeGame, FakeModStandIn, Tests } from "longshot/testing";

import type { Json } from "@longshot/campaign-lib/data/read";
import { LIFT } from "../vendor/@longshot/campaign-lib@0.1.0/dist/maps/map.js";
import { mapGameName as gameName } from "../vendor/@longshot/campaign-lib@0.1.0/dist/maps/names.js";
import { type Place, setPlaces } from "../vendor/@longshot/campaign-lib@0.1.0/dist/maps/places.js";
import { copyRef } from "../vendor/@longshot/campaign-lib@0.1.0/dist/npcs/names.js";
import { type Npc, readFlagsWith, readNpcFile } from "../vendor/@longshot/campaign-lib@0.1.0/dist/npcs/npc.js";
import { copyHere, presentNow, spotNow } from "../vendor/@longshot/campaign-lib@0.1.0/dist/npcs/present.js";
import { startCampaignNpcs } from "../src/present.ts";
import { fromGame, toGame } from "../src/spots.ts";
import { type Walking, lacks, step } from "../src/walks.ts";

// (what the fixture's NPCs ask of the sibling mods, each stood in where the test has not: a hider's seek is the
// minigames mod's, a place in a campaign map the maps mod's, a keeper's sale the shops mod's, a show the items mod's)
function standIns(game: FakeGame): void {
  const maps = { laid: () => null, music: () => false };
  for (const [name, exports] of [["minigames", {}], ["maps", maps], ["shops", {}], ["items", {}]] as const) {
    const id = `magicbean/flame-of-hope.${name}`;
    if (!game.mod(id)) game.fakeMod(id, { exports: exports as never });
  }
}


function made(game: FakeGame) {
  if (!game.content) throw new Error("no content stage: the mod's content module did not run");
  return game.content;
}

const said = (game: FakeGame) => game.logs.map((l) => l.text);

const FLAGS = "system/campaign-flags";
const ITEMS = "system/campaign-items";

/** The mod started over the fixture campaign, a playthrough loaded; the flags and items mods stood in: `flag` sets a
 *  campaign flag as the flags mod tells it, `items` emits the items mod's events. */
async function begin(game: FakeGame): Promise<{ flag(id: string, value: number): void; items: FakeModStandIn }> {
  const kept: { [name: string]: number } = {};
  const flags = game.fakeMod(FLAGS, { exports: { all: () => ({ ...kept }), set: (name: string, value: number) => ((kept[name] = value), true) } });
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
const spawnOf = (game: FakeGame, copy: string) => game.spawned.live.find((s) => s.type === made(game).names[copy] && s.key && s.state !== "removing");
async function spawnedOf(game: FakeGame, copy: string) {
  for (let n = 0; n < 240 && !spawnOf(game, copy); n++) await game.frames(1);
  const it = spawnOf(game, copy);
  if (!it) throw new Error(`${copy} not spawned: ${JSON.stringify(game.spawned)} ${said(game).join(" | ")}`);
  return it;
}

/** An NPC of the test's: the fixture's `walker` (its copies are made by the fixture's content) with this day. */
const walker = (day: unknown[], more: { [field: string]: unknown } = {}, id = "walker"): Npc =>
  readNpcFile(`npcs/${id}/npc.json`, { format: "flame.npc/2", id, name: "Walker", look: "Npc_Hylia_003_Child", age: "child", day, ...more } as unknown as Json);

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

export default {
  "in two joined maps (one map of the game), an NPC's copy is found whichever of its copies stands there": async (game: FakeGame, assert) => {
    await begin(game);
    setPlaces(new Map(JOINED));
    let moved = true;
    readFlagsWith((id) => id === "Moved" && moved);
    const npc = walker([{ at: 0, map: "alpha", go: [0, 0, 0], while: "!Moved" }, { at: 0, map: "beta", go: [1, 0, 1], while: "Moved" }]);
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
  "an NPC stood in a map of the game's is found there too, where the game has its copy: its talk, its host's key": async (game: FakeGame, assert) => {
    await begin(game);
    const npc = walker([{ at: "6:00", map: "TestVillage", go: [5, 0, 5] }, { at: "20:00", map: "TestField", go: [0, 0, 0] }]);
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
  "an NPC the runtime spawns faces as its map is turned among the maps it is joined to": async (game: FakeGame, assert) => {
    await begin(game);
    setPlaces(new Map(JOINED));
    const npc = walker([{ map: "beta", go: [1, 0, 2], face: 180, while: "!Gone" }]);
    const spot = spotNow(npc, 9, gameName("alpha"));
    assert.equal(spot?.yaw, 270, "its face and the map's turn, as a scheduled copy's");
    assert.deepEqual(round([spot!.at.x, spot!.at.y, spot!.at.z]), [2, LIFT, -56], "placed as the map is");
    reset();
  },
  "a spot of the data's and where the game has it: a campaign map's lifted, turned and moved; a game map's as it is": (_game: FakeGame, assert) => {
    setPlaces(new Map(JOINED));
    assert.deepEqual(round(toGame("alpha", [6.5, 0, 9])), [6.5, LIFT, 9]);
    assert.deepEqual(round(toGame("beta", [6.5, 0, 9])), [9, LIFT, -61.5], "turned a quarter, then moved");
    assert.deepEqual(round(fromGame("beta", toGame("beta", [6.5, 0.25, 9]))), [6.5, 0.25, 9], "and back: the data's line");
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
  "an NPC spawned here whose day goes on to a map where the game keeps it by its schedule is taken away here": async (game: FakeGame, assert) => {
    await begin(game);
    // (the lodger: held by a flag in the town, spawned there by the runtime; plain in `meadow` from 20:00, the game's there)
    game.enterMap(TOWN(), { timeOfDay: 9 });
    await spawnedOf(game, "Lodger0");
    game.setState({ timeOfDay: 20.5 });
    await game.frames(120);
    assert.equal(spawnOf(game, "Lodger0"), undefined, `in the meadow from 20:00: not left standing in the town: ${JSON.stringify(game.spawned.live)}`);
  },
  "a copy the game keeps by its schedule in a campaign map is taken away while its NPC's day has it in another map": async (game: FakeGame, assert) => {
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
  "a look without a move's state is put at its place; another look with a state of that name still walks": async (game: FakeGame, assert) => {
    await begin(game);
    game.enterMap(TOWN(), { timeOfDay: 9 });
    const key = (await spawnedOf(game, "Strider0")).key!;
    // (the fake game's looks have Idle, Walk and Roll: a move of a state none has)
    const move = { play: "Test_Move_Hop", speed: 1 };
    const way = (look: string): Walking => ({ points: [{ x: 0, y: LIFT, z: 0 }, { x: 0, y: LIFT, z: 5 }], d: 0, length: 5, move, then: { kind: "stand" }, look });
    assert.equal(step(key, way("Npc_Without_Hop"), 0.1), true, "at its end at once");
    assert.equal(lacks(move, "Npc_Without_Hop"), true);
    assert.equal(lacks(move, "Npc_Other_Look"), false, "known of that look alone");
  },
  "a walker shown an item it reacts to stands and reacts: not walked on, nor turned back to its way, until it is done": async (game: FakeGame, assert) => {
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
  "an NPC asleep whose day moved it on, and that never wakes though Link stands by it, is made again at its new place": async (game: FakeGame, assert) => {
    const { flag } = await begin(game);
    game.enterMap(TOWN(), { timeOfDay: 9 });
    const it = await spawnedOf(game, "Strider0");
    // (the game takes the copy out of its list: asleep, or gone for good; its day moves on meanwhile)
    game.setPlayer({ position: { x: 20, y: LIFT, z: 1 } });
    game.removeActor(it.testKey);
    await game.frames(30);
    assert.ok(said(game).some((l) => l.startsWith("npcs: strider asleep")), said(game).join(" | "));
    flag("Moved", 1);
    // (Link by where it stood: it is given 10 looks, 5 s, to wake)
    await game.frames(8 * 60);
    const again = game.spawned.live.filter((s) => s.type === made(game).names.Strider0 && s.testKey !== it.testKey);
    assert.equal(again.length, 1, `made again: ${JSON.stringify(game.spawned)} ${said(game).join(" | ")}`);
    assert.deepEqual([again[0].position.x, again[0].position.z], [20, 30], "at its new place");
  },
} satisfies Tests;
