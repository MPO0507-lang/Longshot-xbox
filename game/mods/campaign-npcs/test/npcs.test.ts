// The NPCs submod: each NPC is a copy of its game character in every map of its day, placed and scheduled there (the
// campaign's own maps too, by their game names); the copy in the map Link is in is taken away while the hour has the
// NPC elsewhere. One whose day in a campaign map the game's schedule cannot say yet (held by a flag, posed, walking
// out) is spawned there by the hour, turned to its facing, its work sound played at its place. Its talks are the campaign's
// (the campaign's test/talks.test.ts). A game character's day is modelled in test/model/npc/.

import type { AddedFakeMod, FakeGame, Tests } from "longshot/testing";
import { fakeOnly } from "./fake.ts";

import type { Json } from "../vendor/@longshot/campaign-lib@0.1.0/dist/data/read.js";
import { LIFT } from "../vendor/@longshot/campaign-lib@0.1.0/dist/maps/map.js";
import { mapGameName as gameName } from "../vendor/@longshot/campaign-lib@0.1.0/dist/maps/names.js";
import { actionAt, readFlagsWith, readNpcFile } from "../vendor/@longshot/campaign-lib@0.1.0/dist/npcs/npc.js";
import {
  SHOW_DONOR,
  copyGameName,
  copyRef,
  showRow,
  talkRow,
} from "../vendor/@longshot/campaign-lib@0.1.0/dist/npcs/names.js";
import { checkMoves } from "../vendor/@longshot/campaign-lib@0.1.0/dist/npcs/catalog.js";
import { shortestWay } from "../vendor/@longshot/campaign-lib@0.1.0/dist/maps/ways.js";
import { reactionTo } from "../src/react.ts";
import { ONE_LEVEL, type Walking, lacks, route, step, walkTo } from "../src/walks.ts";
import { byml } from "./byml.ts";
import { FLAGS, inCampaign, ownPage } from "./campaign.ts";
import boss from "./model/npc/carpenter-boss.json" with { type: "json" };
import diver from "./model/npc/zora-diver.json" with { type: "json" };
import villager from "./model/npc/kakariko-villager.json" with { type: "json" };

/** The content stage's result: this mod has a content module, so the fake game always has one. */
function made(game: FakeGame) {
  if (!game.content) throw new Error("no content stage: the mod's content module did not run");
  return game.content;
}

type Def = {
  id?: string;
  map?: string;
  actor?: string;
  talk?: string;
  actions?: { at?: string; walk?: string; go?: number[]; animation?: string; gait?: string }[];
};
const decls = (game: FakeGame, kind: string): Def[] =>
  (made(game).plan as { decls: { kind: string; def: Def }[] }).decls.filter((d) => d.kind === kind).map((d) => d.def);

const said = (game: FakeGame) => game.logs.map((l) => l.text);
const plays = (game: FakeGame, sound: string) => game.audio.plays.filter((p) => p.sound === sound);
const ANVIL = "npcs/smith/anvil.wav";

// (the items' tiers go in the sword's slot of the pause menu's table: without it the items submod's content stops)
const POUCH_TABLE = "UI/Pouch/PouchTable/PouchTable.game__ui__PouchTable.bgyml";
const withSwordSlot = (game: FakeGame) =>
  game.romfs.add(
    POUCH_TABLE,
    byml({
      EquipmentArray: [{ BtnName: "Pa_Sword", Actor: [{ ActorShort: "Weapon_Sword_Kokiri" }] }],
      ItemArray: [
        {
          BtnName: "Pa_SlingShot",
          Actor: [{ ActorShort: "Weapon_Range_SlingShot", PouchActorShort: "Pouch_Range_SlingShot" }],
        },
        { BtnName: "Pa_Trade", Actor: [{ ActorShort: "Item_AlarmCucco" }] },
      ],
    }),
  );

/** This submod's entry done starting: its own line said, within 4 s. */
async function started(game: FakeGame): Promise<void> {
  for (let n = 0; n < 240 && !game.logs.some((l) => l.text === "npcs: started"); n++) await game.frames(1);
}

/** A playthrough already taken to the campaign's start (slot 0 loaded with the start submod's flag, and `flags`): the
 *  NPCs are spawned in the campaign's maps only from then on. */
function begunPlaythrough(game: FakeGame, flags: { [id: string]: number } = {}): void {
  (game.mod(FLAGS) as AddedFakeMod).seedStorage("save", { flags: { "start.begun": 1, ...flags } }, { slot: 0 });
  game.loadSlot(0);
}

/** The maps submod done laying the campaign's maps out (its places, its walk paths, which the NPCs take from it). */
async function mapsLaid(game: FakeGame): Promise<void> {
  const maps = game.mod("system/campaign-maps") as AddedFakeMod;
  for (let n = 0; n < 1200 && !maps.logs.some((l) => l.text === "maps: started"); n++) await game.frames(1);
  await game.frames(70);
}

export default fakeOnly(
  inCampaign({
    "an NPC whose day in a campaign map is plain is placed in it with the game's schedule; one held by a flag is a copy alone, spawned by the runtime":
      async (game: FakeGame, assert) => {
        withSwordSlot(game);
        await game.start();
        await started(game);
        assert.equal(made(game).error, null);
        const n = made(game).names;
        // (the diver's day is the Ember Mine's alone now: by day at the pool, by night round it; a game map's copy and its
        // schedule are the model's, test/model/npc)
        assert.ok(n.Diver0 && !n.Diver1 && n.Smith0, `a copy a map: ${JSON.stringify(n)}`);
        const sched = decls(game, "schedule");
        assert.ok(
          sched.some((d) => d.actor === n.Diver0 && d.map === gameName("emberfall")),
          `the diver's Ember Mine: the game's schedule, in the campaign map's game name: ${JSON.stringify(sched)}`,
        );
        assert.ok(
          !sched.some((d) => d.actor === n.Smith0),
          "the smith's Emberfall, held by the quest's flag: no schedule, the runtime spawns him",
        );
        // (the copies are this submod's: named by its word; each talks through its dialog's talk, the campaign's row)
        assert.equal(n.Smith0, copyGameName("Smith0"), `named by the NPCs submod: ${n.Smith0}`);
        assert.match(n.Smith0, /^Npc_M[0-9a-f]{8}_Smith0$/);
        assert.equal(copyRef("Smith0"), "system/campaign-npcs:Smith0");
        const copies = decls(game, "actor");
        assert.equal(
          copies.find((d) => d.id === "Smith0")?.talk,
          talkRow("smith"),
          JSON.stringify(copies.map((d) => [d.id, d.talk])),
        );
        assert.match(talkRow("kid-rook"), /^M[0-9a-f]{8}_Talk_kid_rook$/, "an id's - as _");
      },
    "the smith, who answers the pearl shown (his dialog's when.shown), wants Zelda's Letter's type as the guard does: his copy's ShowItemReplaceEventParam, its event his show row":
      async (game: FakeGame, assert) => {
        await game.start();
        await started(game);
        const copies = decls(game, "actor") as {
          id?: string;
          gameParams?: { [entry: string]: { from?: string; set?: { [path: string]: unknown } } };
        }[];
        const smith = copies.find((d) => d.id === "Smith0");
        assert.deepEqual(smith?.gameParams, {
          ShowItemReplaceEventParam: {
            from: SHOW_DONOR,
            set: {
              "ShowItemReplaceEventParamList/0/EventName": `Work/Event/EventSetting/${showRow("smith")}.engine__event__EventSettingParam.gyml`,
            },
          },
        });
        assert.equal(SHOW_DONOR, "Npc_Hylia_Soldier_003");
        assert.match(showRow("smith"), /^M[0-9a-f]{8}_Show_smith$/);
        // (an NPC answering no item shown: no entry of its own)
        assert.equal(copies.find((d) => d.id === "Diver0")?.gameParams, undefined);
      },
    "the diver's day is the game's schedule in the Ember Mine: by day at the pool, diving; from 19:00 round it on the map's drawn path, all where the mine lies in the game":
      async (game: FakeGame, assert) => {
        withSwordSlot(game);
        await game.start();
        await started(game);
        assert.equal(made(game).error, null);
        const n = made(game).names;
        // (the mine joins the town: one map of the game, Emberfall's)
        const map = gameName("emberfall");
        const at = decls(game, "place").find((d) => d.actor === n.Diver0) as Def & {
          position: number[];
          layer?: string;
          age?: string;
        };
        assert.ok(
          at && at.map === map && at.layer === "static" && at.age === "child",
          `placed in the map's static placements: ${JSON.stringify(at)}`,
        );
        const day = decls(game, "schedule").find((d) => d.actor === n.Diver0)!;
        assert.deepEqual(
          day.actions!.map((a) => [a.at, a.go ? "go" : "walk", a.animation ?? null]),
          [
            ["6:00", "go", "Act_Dive"],
            ["19:00", "walk", null],
          ],
        );
        // (the pool's place moved as the mine is, beside the town: its own (6.5, 0, 9), lifted, where the placement starts)
        const pool = day.actions![0].go!;
        assert.deepEqual(at.position, pool, "her placement at her first place");
        assert.equal(pool[1], LIFT, "lifted as the map is");
        // (her round: the map's own drawn path, its rail in the same map, moved by the same place)
        const rail = decls(game, "path").find((d) => d.id?.startsWith("Diver0")) as Def & {
          points: number[][];
          closed?: boolean;
        };
        assert.ok(rail && rail.map === map && rail.points.length >= 4 && rail.closed === true, JSON.stringify(rail));
        assert.equal(typeof day.actions![1].walk, "string", "the night walks the rail path() made");
        // (the round and the pool moved by one place: the rail's first point as far from the pool as in the map's own metres)
        const mine = (d: number[]) => [
          Math.round((d[0] - pool[0] + 6.5) * 10) / 10,
          Math.round((d[2] - pool[2] + 9) * 10) / 10,
        ];
        assert.ok(
          Math.hypot(mine(rail.points[0])[0] - 6.5, mine(rail.points[0])[1] - 9) < 30,
          `the round about the pool: ${JSON.stringify(rail.points)}`,
        );
      },
    "a placed NPC is the game's: nothing spawned for it, while one held by a flag in the same town still is": async (
      game: FakeGame,
      assert,
    ) => {
      await game.start();
      await started(game);
      begunPlaythrough(game, { "quest.the-last-fire": 1 });
      await mapsLaid(game);
      game.enterMap(gameName("emberfall"), { timeOfDay: 9 });
      await game.frames(120);
      const types = game.spawned.live.map((s) => s.type);
      assert.ok(
        !types.includes(made(game).names.Diver0) &&
          !types.includes(made(game).names.Courier0) &&
          !types.includes(made(game).names.Herbalist0),
        `the placed ones not spawned: ${JSON.stringify(types)}`,
      );
      assert.ok(
        types.includes(made(game).names.Smith0),
        `the smith, held by the quest's flag, spawned: ${JSON.stringify(types)}`,
      );
    },
    "a talk stops a walker where it is: on again once the game is back in play": async (game: FakeGame, assert) => {
      await game.start();
      await started(game);
      const miner = () => game.spawned.live.find((s) => s.type === made(game).names.Miner0 && s.key);
      begunPlaythrough(game);
      await mapsLaid(game);
      game.enterMap(gameName("goron-chamber"), { timeOfDay: 9 });
      for (let n = 0; n < 120 && !miner(); n++) await game.frames(1);
      const key = miner()!.testKey;
      game.setFaces(key, ["Run", "Walk", "Ball_Wait", "Wait"]);
      // (the boulder blown: freed, he runs to his place by the doorway, his look's own run)
      // (the boulder blown: the playthrough's flags, read again from a save that has it)
      (game.mod(FLAGS) as AddedFakeMod).seedStorage(
        "save",
        { flags: { "start.begun": 1, BoulderBlown: 1 } },
        { slot: 1 },
      );
      game.loadSlot(1);
      for (let n = 0; n < 120 && !said(game).some((l) => l.startsWith("npcs: miner walks")); n++) await game.frames(1);
      assert.ok(
        said(game).some((l) => l.startsWith("npcs: miner walks")),
        said(game).join(" | "),
      );
      const writes = () => game.actorWrites.filter((w) => w.key === key && w.position).length;
      game.setState({ mode: "movie" });
      await game.frames(5);
      const held = writes();
      await game.frames(30);
      assert.equal(writes(), held, "not moved while the talk is on");
      game.setState({ mode: "play" });
      await game.frames(10);
      assert.ok(writes() > held, "walking again");
    },
    "a look without its move's state is put at its place, at once, and that state not tried again": async (
      game: FakeGame,
      assert,
    ) => {
      await game.start();
      await started(game);
      const smith = () => game.spawned.live.find((s) => s.type === made(game).names.Smith0 && s.key);
      begunPlaythrough(game, { "quest.the-last-fire": 1 });
      await mapsLaid(game);
      game.enterMap(gameName("emberfall"), { timeOfDay: 9 });
      for (let n = 0; n < 120 && !smith(); n++) await game.frames(1);
      // (its key in the actors' list, as the runtime walks it)
      const key = smith()!.key!;
      // (the fake game's looks have Idle, Walk and Roll: a move of a state none has)
      const move = { play: "Test_Move_Glide", speed: 1 };
      const way = () => ({
        points: [
          { x: 0, y: 0, z: 0 },
          { x: 0, y: 0, z: 5 },
        ],
        d: 0,
        length: 5,
        move,
        then: { kind: "stand" as const },
      });
      assert.equal(step(key, way(), 0.1), true, "at its end at once");
      assert.equal(lacks(move), true, "known missing: said once (the runtime's log), then not tried again");
      assert.equal(step(key, way(), 0.1), true, "the next walk too");
    },
    "a new playthrough's NPCs wait for its start: the travel to the start's arrival loads the map again": async (
      game: FakeGame,
      assert,
    ) => {
      await game.start();
      await started(game);
      game.loadSlot(0);
      game.enterMap(gameName("emberfall"), { timeOfDay: 9 });
      // (less than the start's 2 s of play before its travel: the game's new game is in the map, not at its start yet)
      await game.frames(90);
      assert.equal(
        game.spawned.live.length + game.spawned.ended.length,
        0,
        "no NPC spawned before the start's own load",
      );
    },
    "in Emberfall the smith stands at the forge, spawned by the hour; none in a map of the game's; at night at the well":
      async (game: FakeGame, assert) => {
        await game.start();
        await started(game);
        const smiths = () => game.spawned.live.filter((s) => s.type === made(game).names.Smith0);
        begunPlaythrough(game, { "quest.the-last-fire": 1 });
        game.enterMap(gameName("emberfall"), { timeOfDay: 9 });
        await game.frames(90);
        assert.equal(smiths().length, 1, JSON.stringify(game.spawned));
        assert.deepEqual(
          [smiths()[0].position.x, smiths()[0].position.y, smiths()[0].position.z],
          [7.5, LIFT, -5],
          "at the forge, lifted as the map is",
        );
        game.enterMap("test-field", { timeOfDay: 9 });
        await game.frames(90);
        assert.equal(smiths().length, 0, "none in a map of the game's");
        game.enterMap(gameName("emberfall"), { timeOfDay: 22 });
        await game.frames(90);
        assert.deepEqual(
          smiths().map((s) => [s.position.x, s.position.z]),
          [[-4, 1]],
          "at the well at night (Link come in then: he is there)",
        );
      },
    "the smith mourns at his cold forge until Link first talks to him: bent over his hands, held still, his face sad, sobbing; then his day":
      async (game: FakeGame, assert) => {
        await game.start();
        await started(game);
        const smith = () => game.spawned.live.find((s) => s.type === made(game).names.Smith0 && s.key);
        begunPlaythrough(game);
        game.enterMap(gameName("emberfall"), { timeOfDay: 22 });
        for (let n = 0; n < 120 && !smith(); n++) await game.frames(1);
        const at = smith()!;
        assert.deepEqual([at.position.x, at.position.z], [7.5, -5], "at the forge, even at night");
        game.setFaces(at.testKey, ["Crouch_Ed", "Face_Def_Sad_Blink"]);
        await game.frames(60);
        const a = game.animation(at.testKey);
        assert.equal(a.slots[0].name, "Crouch_Ed", "bent over his hands");
        assert.equal(a.slots[0].rate, 0, "held still");
        assert.equal(a.slots[4].name, "Face_Def_Sad_Blink", "his face sad");
        assert.equal(game.playAnimation(at.testKey, 0, "Wait"), false, "the game's own plays of his body held off");
        await game.frames(6 * 60);
        assert.ok(plays(game, "npcs/smith/sob.wav").length >= 1, "sobbing");
        // (once Link has talked to him, the quest's first step done: his day as it is, by the well at night: the test
        // above, its playthrough begun with that step)
      },
    "a reaction: the NPC's first whose item, flag and distance hold": async (_game: FakeGame, assert) => {
      const npc = readNpcFile("data/npcs/smith/npc.json", {
        format: "flame.npc/2",
        id: "smith",
        name: "Brann",
        look: "Npc_Hylia_035_Child",
        age: "child",
        day: [{ map: "KakarikoVillage", go: [0, 0, 0] }],
        reacts: [
          {
            to: "pearl",
            within: 4,
            while: "!PearlShown",
            play: "Act_Ocarina_Applause",
            sound: "wonder.wav",
            set: ":PearlShown",
          },
          { to: "ember", play: "Wait" },
        ],
      } as Json);
      let shown = false;
      readFlagsWith((id) => id === "PearlShown" && shown);
      const at = { x: 0, y: 0, z: 0 };
      const show = (tier: string, item: string, x: number) => ({ item, tier, at: { x, y: 1.5, z: 0 } });
      assert.equal(reactionTo(npc, show("pearl", "pearl", 3), at)?.set, ":PearlShown", "shown 3 m away");
      assert.equal(reactionTo(npc, show("pearl", "pearl", 5), at), null, "too far");
      assert.equal(
        reactionTo(npc, show("ember", "ember", 2), at)?.play,
        "Wait",
        "another item: its own reaction, 3 m by default",
      );
      shown = true;
      assert.equal(reactionTo(npc, show("pearl", "pearl", 1), at), null, "once: its flag set");
      assert.equal(npc.reacts?.[0].for, 2.5, "2.5 s by default");
      readFlagsWith(() => false);
    },
    "a map's loading screen is held for its NPCs: the hold taken as the load begins, the NPCs placed under it": async (
      game: FakeGame,
      assert,
    ) => {
      await game.start();
      await started(game);
      begunPlaythrough(game);
      game.enterMap(gameName("emberfall"), { timeOfDay: 9 });
      await game.frames(90);
      const smith = game.spawned.live.find((s) => s.type === made(game).names.Smith0);
      assert.ok(smith?.key, "the smith placed");
      const warned = (game.logs ?? []).filter((l: { text: string }) => l.text.includes("loading screen not held"));
      assert.equal(warned.length, 0, `held without a fault: ${JSON.stringify(warned)}`);
    },
    "a campaign NPC is turned to its facing once the game has it: the spawn's rotation is not kept by every look":
      async (game: FakeGame, assert) => {
        await game.start();
        await started(game);
        begunPlaythrough(game);
        game.enterMap(gameName("emberfall"), { timeOfDay: 9 });
        await game.frames(90);
        const smith = game.spawned.live.find((s) => s.type === made(game).names.Smith0);
        assert.ok(smith?.key, JSON.stringify(game.spawned));
        // (the child Goron, spawned facing +z, was found at -180 in the game: its facing is set again once it is listed)
        assert.ok(
          game.actorWrites.some((w) => w.key === smith!.testKey && w.rotation?.yaw === 0),
          `turned to its face, 0: ${JSON.stringify(game.actorWrites)}`,
        );
      },
    "a walker's way on a map of the game is the game's path over its navmesh; with no navmesh, a straight line on one level":
      async (game: FakeGame, assert) => {
        await game.start();
        // (two areas of a game map's navmesh meeting at x 0, a step of 0.3 m: the way turns where they meet)
        game.navmesh([
          { min: { x: -10, z: -10 }, max: { x: 0, z: 10 }, y: 0 },
          { min: { x: 0, z: 0 }, max: { x: 10, z: 10 }, y: 0.3 },
        ]);
        const way = await route({ x: -5, y: 0, z: -5 }, { x: 5, y: 0.3, z: 5 });
        assert.ok(way.length > 2, `the game's path turns where the areas meet: ${JSON.stringify(way)}`);
        assert.deepEqual(
          [way[0], way[way.length - 1]],
          [
            { x: -5, y: 0, z: -5 },
            { x: 5, y: 0.3, z: 5 },
          ],
          "its ends the two places",
        );
        // (no navmesh at an end: a campaign map's, or a spot off it)
        assert.deepEqual(
          await route({ x: 50, y: 0, z: 50 }, { x: 60, y: 0.2, z: 50 }),
          [
            { x: 50, y: 0, z: 50 },
            { x: 60, y: 0.2, z: 50 },
          ],
          "straight on one level",
        );
        assert.deepEqual(
          await route({ x: 50, y: 0, z: 50 }, { x: 60, y: ONE_LEVEL + 3, z: 50 }),
          [{ x: 60, y: ONE_LEVEL + 3, z: 50 }],
          "another level: put there",
        );
      },
    "a kid found far from home goes home through the maps between: out by its way toward the next map, in by the last one's":
      (_game: FakeGame, assert) => {
        // (the campaign's maps as they lead to each other: the hideout only by Emberfall's hole, the hall by the chamber)
        const leads: { [m: string]: string[] } = {
          emberfall: ["ember-mine", "goron-chamber", "kids-hideout"],
          "ember-mine": ["emberfall"],
          "goron-chamber": ["emberfall", "cinder-hall"],
          "cinder-hall": ["goron-chamber"],
          "kids-hideout": ["emberfall"],
        };
        const next = (m: string) => leads[m] ?? [];
        assert.deepEqual(
          shortestWay(next, "ember-mine", "kids-hideout"),
          ["ember-mine", "emberfall", "kids-hideout"],
          "from the mine: out toward Emberfall, in from it",
        );
        assert.deepEqual(shortestWay(next, "cinder-hall", "kids-hideout"), [
          "cinder-hall",
          "goron-chamber",
          "emberfall",
          "kids-hideout",
        ]);
        assert.deepEqual(
          shortestWay(next, "emberfall", "kids-hideout"),
          ["emberfall", "kids-hideout"],
          "joined: straight in",
        );
        assert.deepEqual(shortestWay(next, "emberfall", "emberfall"), ["emberfall"]);
        assert.equal(shortestWay(next, "emberfall", "nowhere"), null, "no way: none made up");
      },
    "a walker leaving its map walks to the end of the navmesh toward its way out, or on its own level: never put there":
      async (game: FakeGame, assert) => {
        await game.start();
        const move = { play: "Walk", speed: 1.5 };
        const ask = async (to: { x: number; y: number; z: number }) => {
          const w: Walking = walkTo({ x: 0, y: 0, z: 0 }, to, move as never, { kind: "leave" }, () => true);
          // (the navmesh asked a metre at a time back from the way out: a frame each)
          for (let k = 0; k < 60 && !w.points; k++) await game.frames(1);
          return w.points;
        };
        // (the town's floor, and its way out down a shaft beyond the floor's edge: Emberfall's hole into the kids' hideout)
        game.navmesh([{ min: { x: -10, z: -10 }, max: { x: 10, z: 10 }, y: 0 }]);
        const shaft = { x: 15, y: -18, z: 0 };
        const way = await ask(shaft);
        const end = way![way!.length - 1];
        assert.ok(
          Math.abs(end.y) < 0.01 && end.x <= 10.01,
          `to the floor's edge, not down the shaft: ${JSON.stringify(way)}`,
        );
        // (no navmesh at all: straight on its own level toward it)
        game.navmesh([]);
        assert.deepEqual(
          await ask(shaft),
          [
            { x: 0, y: 0, z: 0 },
            { x: 15, y: 0, z: 0 },
          ],
          "on its own level, never put down the shaft",
        );
        // (the shaft's own floor under the way out, also the navmesh's (Emberfall's, 3.5 m down): still to the rim, walked)
        game.navmesh([
          { min: { x: -10, z: -10 }, max: { x: 10, z: 10 }, y: 0 },
          { min: { x: 13, z: -2 }, max: { x: 17, z: 2 }, y: -3.5 },
        ]);
        const rim = await ask({ x: 15, y: -3.5, z: 0 });
        const last = rim![rim!.length - 1];
        assert.ok(
          rim!.length >= 2 && Math.abs(last.y) < 0.01 && last.x <= 10.01,
          `to the rim on its own level, walked: ${JSON.stringify(rim)}`,
        );
        // (a doorway on the floor: to the doorway itself)
        game.navmesh([{ min: { x: -10, z: -10 }, max: { x: 10, z: 10 }, y: 0 }]);
        const door = await ask({ x: 8, y: 0, z: 0 });
        assert.deepEqual(door![door!.length - 1], { x: 8, y: 0, z: 0 });
      },
    "a walker with a drawn path takes the game's path over the navmesh where there is a whole one, the drawn path where not":
      async (game: FakeGame, assert) => {
        await game.start();
        const via = [
          { x: 0, y: 0, z: 8 },
          { x: 4, y: 0, z: 8 },
        ];
        const move = { play: "Walk", speed: 1.5 };
        const ask = async (from: { x: number; y: number; z: number }, to: { x: number; y: number; z: number }) => {
          const w: Walking = walkTo(from, to, move as never, { kind: "stand" }, () => true, via);
          for (let k = 0; k < 10 && !w.points; k++) await game.frames(1);
          return w.points;
        };
        // (a campaign map's navmesh, the game's made as it loads: one floor)
        game.navmesh([{ min: { x: -10, z: -10 }, max: { x: 10, z: 10 }, y: 0 }]);
        const over = await ask({ x: -5, y: 0, z: 0 }, { x: 5, y: 0, z: 0 });
        assert.ok(
          over && !over.some((p) => p.z === 8),
          `the navmesh's way, not by the drawn path: ${JSON.stringify(over)}`,
        );
        // (an end off the navmesh: no whole way, the drawn path)
        const drawn = await ask({ x: -5, y: 0, z: 0 }, { x: 50, y: 0, z: 0 });
        assert.deepEqual(
          drawn,
          [{ x: -5, y: 0, z: 0 }, ...via, { x: 50, y: 0, z: 0 }],
          "on the drawn path at its near end",
        );
        // (a round's leg, no drawn path given: straight)
        const leg = walkTo(
          { x: 0, y: 0, z: 0 },
          { x: 3, y: 0, z: 0 },
          move as never,
          { kind: "stand" },
          () => true,
          [],
        );
        assert.deepEqual(leg.points, [
          { x: 0, y: 0, z: 0 },
          { x: 3, y: 0, z: 0 },
        ]);
      },
    "the debug page puts an NPC's spot on the ground: in a campaign map, in the map's own metres": async (
      game: FakeGame,
      assert,
    ) => {
      await game.start();
      await started(game);
      game.loadSlot(0);
      game.enterMap(gameName("emberfall"), { timeOfDay: 9 });
      game.navmesh([{ min: { x: -20, z: -20 }, max: { x: 20, z: 20 }, y: LIFT + 0.5 }]);
      game.setPlayer({ position: { x: 7, y: LIFT + 1, z: -4 } });
      await ownPage(game);
      game.ui.activate(game.ui.find({ kind: "Pressable", label: "Ground smith" }));
      await game.frames(3);
      assert.ok(
        said(game).includes("smith day[0] [7.5,0,-5]: ground at [7.5,0.5,-5], 0.5 m off"),
        said(game).join(" | "),
      );
      game.ui.activate(game.ui.find({ kind: "Pressable", label: "Place smith here" }));
      await game.frames(3);
      assert.ok(said(game).includes("npc spot: smith day[0] (emberfall) go: [7,0.5,-4]"), said(game).join(" | "));
    },
    "in a map joined beside another (the Ember Mine, north of the town) the debug page's spots are still the map's own metres":
      async (game: FakeGame, assert) => {
        await game.start();
        await started(game);
        game.loadSlot(0);
        await mapsLaid(game);
        game.enterMap(gameName("emberfall"), { timeOfDay: 9 });
        // (where the game has the diver's pool: the mine's own (6.5, 0, 9), lifted and moved as the mine is)
        const pool = (
          decls(game, "place").find((d) => d.actor === made(game).names.Diver0) as Def & { position: number[] }
        ).position;
        assert.ok(Math.abs(pool[2] - 9) > 20, `the mine lies away from the town's origin: ${JSON.stringify(pool)}`);
        // (walkable ground about the pool only, half a metre over its spot)
        game.navmesh([
          { min: { x: pool[0] - 10, z: pool[2] - 10 }, max: { x: pool[0] + 10, z: pool[2] + 10 }, y: LIFT + 0.5 },
        ]);
        game.setPlayer({ position: { x: pool[0] - 0.5, y: LIFT + 1, z: pool[2] - 1 } });
        await ownPage(game);
        game.ui.activate(game.ui.find({ kind: "Pressable", label: "Ground diver" }));
        await game.frames(3);
        assert.ok(
          said(game).includes("diver day[0] [6.5,0,9]: ground at [6.5,0.5,9], 0.5 m off"),
          said(game)
            .filter((l) => l.includes("diver day"))
            .join(" | "),
        );
        game.ui.activate(game.ui.find({ kind: "Pressable", label: "Place diver here" }));
        await game.frames(3);
        assert.ok(
          said(game).includes("npc spot: diver day[0] (ember-mine) go: [6,0.5,8]"),
          said(game)
            .filter((l) => l.includes("npc spot"))
            .join(" | "),
        );
      },
    "the diver's splash is heard while she is at the pool: her place where the mine lies in the game": async (
      game: FakeGame,
      assert,
    ) => {
      await game.start();
      await started(game);
      begunPlaythrough(game);
      await mapsLaid(game);
      game.enterMap(gameName("emberfall"), { timeOfDay: 9 });
      // (the game keeps her there by her schedule; the fake game has no schedules, so the test stands her copy at the pool)
      const pool = (
        decls(game, "place").find((d) => d.actor === made(game).names.Diver0) as Def & { position: number[] }
      ).position;
      game.setActor("diver-at-pool", {
        file: made(game).names.Diver0,
        position: { x: pool[0], y: pool[1], z: pool[2] },
      });
      await game.frames(12 * 60);
      assert.ok(
        plays(game, "npcs/diver/splash.wav").length >= 1,
        `splashing (every 6 to 10 s): ${JSON.stringify(game.audio.plays.map((x) => x.sound))}`,
      );
    },
    "the smith's anvil rings while he stands at the forge, not while he is away from it": async (
      game: FakeGame,
      assert,
    ) => {
      await game.start();
      await started(game);
      begunPlaythrough(game, { "quest.the-last-fire": 1 });
      game.enterMap(gameName("emberfall"), { timeOfDay: 9 });
      await game.frames(6 * 60);
      const rang = plays(game, ANVIL);
      assert.ok(rang.length >= 1 && rang.length <= 4, `rang ${rang.length} times in 6 s (every 2.5 to 5 s)`);
      const smith = game.spawned.live.find((x) => x.type === made(game).names.Smith0)!;
      assert.ok(rang[0].actor === smith.testKey || rang[0].actor === smith.key, `on him: ${rang[0].actor}`);
      game.setActor(smith.testKey, { file: `:${made(game).names.Smith0}`, position: { x: 0, y: LIFT, z: 10 } });
      await game.frames(30);
      const before = plays(game, ANVIL).length;
      await game.frames(6 * 60);
      assert.equal(plays(game, ANVIL).length, before, "away from the forge: no anvil");
    },
    "at 21:00 the smith walks from the forge to the well, the same actor: his eyes on his work, then up at the night sky":
      async (game: FakeGame, assert) => {
        await game.start();
        await started(game);
        begunPlaythrough(game, { "quest.the-last-fire": 1 });
        await mapsLaid(game);
        game.enterMap(gameName("emberfall"), { timeOfDay: 20.9 });
        const find = () => game.spawned.live.find((x) => x.type === made(game).names.Smith0 && x.key);
        for (let n = 0; n < 240 && !find(); n++) await game.frames(1);
        const smith = find()!;
        // (his look's states, as the game has them)
        game.setFaces(smith.testKey, ["Wait", "Walk", "Run", "Act_GazeDown", "Act_LookUp"]);
        await game.frames(5);
        assert.equal(
          game.animation(smith.testKey).slots[0]?.name,
          "Act_GazeDown",
          `at the forge: ${said(game)
            .filter((l) => l.includes("smith"))
            .join(" | ")}`,
        );
        const spawns = game.spawned.live.length + game.spawned.ended.length;
        const at = () => game.actorWrites.filter((w) => w.key === smith.testKey && w.position).map((w) => w.position!);
        const before = at().length;
        game.setState({ timeOfDay: 21.1 });
        for (let n = 0; n < 30 && !said(game).includes("npcs: smith walks to its next place (well)"); n++)
          await game.frames(1);
        assert.ok(said(game).includes("npcs: smith walks to its next place (well)"), said(game).join(" | "));
        await game.frames(10);
        assert.equal(game.animation(smith.testKey).slots[0]?.name, "Walk", "his look's walk");
        // (forge to well: 13 m at 1.1 m/s)
        await game.frames(16 * 60);
        const walked = at().slice(before);
        assert.ok(walked.length > 100, `walked, a step a frame: ${walked.length} moves`);
        const steps = walked.slice(1).map((p, i) => Math.hypot(p.x - walked[i].x, p.z - walked[i].z));
        assert.ok(Math.max(...steps) < 0.2, `never a jump: longest step ${Math.max(...steps)}`);
        const end = walked[walked.length - 1];
        assert.ok(Math.hypot(end.x + 4, end.z - 1) < 0.6, `at the well: ${end.x},${end.z}`);
        assert.equal(game.animation(smith.testKey).slots[0]?.name, "Act_LookUp", "up at the sky");
        assert.equal(game.spawned.live.length + game.spawned.ended.length, spawns, "not made again: the same actor");
        assert.ok(find()?.testKey === smith.testKey, "still there");
      },
    "an NPC whose day moves on while the game keeps it asleep is not made again: it wakes the same, then does its new action":
      async (game: FakeGame, assert) => {
        await game.start();
        await started(game);
        begunPlaythrough(game, { "quest.the-last-fire": 1 });
        game.enterMap(gameName("emberfall"), { timeOfDay: 20.9 });
        const find = () => game.spawned.live.find((x) => x.type === made(game).names.Smith0 && x.key);
        for (let n = 0; n < 240 && !find(); n++) await game.frames(1);
        const smith = find()!;
        // (Link away: the game takes the copy out of its list, asleep)
        game.setPlayer({ position: { x: 7.5, y: LIFT, z: 30 } });
        game.removeActor(smith.testKey);
        await game.frames(30);
        assert.ok(
          said(game).some((l) => l.startsWith("npcs: smith asleep")),
          said(game).join(" | "),
        );
        const spawns = game.spawned.live.length + game.spawned.ended.length;
        game.setState({ timeOfDay: 21.1 });
        await game.frames(60);
        assert.equal(game.spawned.live.length + game.spawned.ended.length, spawns, "not made again while asleep");
        // (Link back: the game lists it again, awake)
        game.setActor("smith-awake", { file: made(game).names.Smith0, position: { x: 7.5, y: LIFT, z: -5 } });
        game.setFaces("smith-awake", ["Wait", "Walk", "Act_GazeDown", "Act_LookUp"]);
        await game.frames(30);
        assert.ok(said(game).includes("npcs: smith awake"), said(game).join(" | "));
        assert.ok(
          said(game).includes("npcs: smith walks to its next place (well)"),
          "awake, he walks to the well: " + said(game).join(" | "),
        );
        assert.equal(game.spawned.live.length + game.spawned.ended.length, spawns, "the same actor");
      },
    "an NPC the runtime moves between places or maps without its look's move is refused: it always walks": (
      _game: FakeGame,
      assert,
    ) => {
      const day = [
        { at: 0, map: "emberfall", go: [0, 0, 0] },
        { at: "21:00", map: "emberfall", go: [5, 0, 0], while: "SomeFlag" },
      ];
      const npc = readNpcFile("data/npcs/x/npc.json", {
        format: "flame.npc/2",
        id: "x",
        name: { en: "X" },
        look: "Npc_Test",
        age: "child",
        day,
      } as unknown as Json);
      assert.throws(() => checkMoves([npc]), /moves\.walk.*always walks/);
      const walker = readNpcFile("data/npcs/x/npc.json", {
        format: "flame.npc/2",
        id: "x",
        name: { en: "X" },
        look: "Npc_Test",
        age: "child",
        day,
        moves: { walk: { play: "Walk", speed: 1 } },
      } as unknown as Json);
      checkMoves([walker]);
      const unseen = readNpcFile("data/npcs/x/npc.json", {
        format: "flame.npc/2",
        id: "x",
        name: { en: "X" },
        look: "Npc_Test",
        age: "child",
        day,
        unseen: true,
      } as unknown as Json);
      checkMoves([unseen]);
      // (one place in each of two maps: it walks out of one and into the other)
      const two = [
        { at: 0, map: "emberfall", go: [0, 0, 0], while: "SomeFlag" },
        { at: "21:00", map: "ember-mine", go: [0, 0, 0], while: "SomeFlag" },
      ];
      const traveller = readNpcFile("data/npcs/x/npc.json", {
        format: "flame.npc/2",
        id: "x",
        name: { en: "X" },
        look: "Npc_Test",
        age: "child",
        day: two,
      } as unknown as Json);
      assert.throws(() => checkMoves([traveller]), /between maps.*moves\.walk/);
    },
    "Bolder, his day moved from his chamber to the mine while Link is in the mine, walks in from the chamber's way: never made at his place":
      async (game: FakeGame, assert) => {
        await game.start();
        await started(game);
        // (his copy in the mine, the mine's own: Miner1 or after)
        const miner = () =>
          game.spawned.live.find((s) => /Miner\d/.test(s.type) && s.type !== made(game).names.Miner0 && s.key);
        begunPlaythrough(game, { BoulderBlown: 1 });
        await mapsLaid(game);
        // (the mine is joined to the town: one game map, the town's name; this test's own copy of the names has no places)
        game.enterMap(gameName("emberfall"), { timeOfDay: 9 });
        await game.frames(60);
        assert.ok(!miner(), "in his chamber: not in the mine");
        (game.mod(FLAGS) as AddedFakeMod).seedStorage(
          "save",
          { flags: { "start.begun": 1, BoulderBlown: 1, BolderLeft: 1 } },
          { slot: 1 },
        );
        game.loadSlot(1);
        for (let n = 0; n < 240 && !miner(); n++) await game.frames(1);
        assert.ok(said(game).includes("npcs: miner comes in from goron-chamber"), said(game).join(" | "));
        const b = miner()!;
        game.setFaces(b.testKey, ["Wait", "Walk", "Run"]);
        const at = () => game.actorWrites.filter((w) => w.key === b.testKey && w.position).map((w) => w.position!);
        const from = b.position;
        await game.frames(30 * 60);
        const walked = at();
        assert.ok(walked.length > 60, `walked in: ${walked.length} moves`);
        const end = walked[walked.length - 1];
        assert.ok(
          Math.hypot(end.x - from.x, end.z - from.z) > 3,
          `from the chamber's way (${from.x},${from.z}) to his place (${end.x},${end.z})`,
        );
        const steps = walked.slice(1).map((p, i) => Math.hypot(p.x - walked[i].x, p.z - walked[i].z));
        assert.ok(Math.max(...steps) < 0.2, `never a jump: longest step ${Math.max(...steps)}`);
        // (at his place, with no animation of his action's: his walk taken off his body, the game's standing his again)
        assert.ok(said(game).includes("npcs: miner at its place"), said(game).join(" | "));
        assert.notEqual(game.animation(b.testKey).slots[0]?.name, "Walk", "not walking on past his place");
      },
    "an unseen NPC (the Flame Altar's presence) is spawned at its spot, then its body hidden: the game's Talk prompt on it":
      async (game: FakeGame, assert) => {
        await game.start();
        await started(game);
        begunPlaythrough(game);
        game.enterMap(gameName("emberfall"), { timeOfDay: 9 });
        const find = () => game.spawned.live.find((s) => s.type === made(game).names.TheAltar0 && s.key);
        for (let n = 0; n < 120 && !find(); n++) await game.frames(1);
        const altar = find();
        assert.ok(altar, `spawned: ${JSON.stringify(game.spawned)}`);
        assert.deepEqual([altar!.position.x, altar!.position.z], [12, 10], "before the altar's brazier");
        // (the fake game's spawns have no model until a test gives one: setVisible answers false without)
        game.setActor(altar!.testKey, { visible: true });
        await game.frames(10);
        assert.ok(
          game.actorWrites.some((w) => w.key === altar!.testKey && w.visible === false),
          `its body hidden: ${altar!.testKey} ${said(game)
            .filter((t) => /altar|npcs:/.test(t))
            .join(" | ")}`,
        );
        assert.ok(said(game).includes("npcs: the-altar unseen"));
        const smith = game.spawned.live.find((s) => s.type === made(game).names.Smith0);
        assert.ok(!game.actorWrites.some((w) => w.key === smith?.testKey && w.visible === false), "the others seen");
      },
    "npc: unseen is true or false": (_game: FakeGame, assert) => {
      const base = {
        format: "flame.npc/2",
        id: "x",
        name: "X",
        look: "Npc_Goron_010_Child",
        age: "child",
        day: [{ map: "M", go: [0, 0, 0] }],
      };
      assert.equal(readNpcFile("x.json", { ...base, unseen: true }).unseen, true);
      assert.equal(readNpcFile("x.json", { ...base, unseen: false }).unseen, undefined);
      assert.throws(() => readNpcFile("x.json", { ...base, unseen: "yes" }), /true or false/);
    },
    "npc: a part of its day held while a flag is set, another while not, at the same hour": (
      _game: FakeGame,
      assert,
    ) => {
      const base = { format: "flame.npc/2", id: "x", name: "X", look: "Npc_Goron_010_Child", age: "child" };
      const day = [
        { id: "trapped", at: 0, map: "chamber", while: "!Freed", go: [0, 0, 0] },
        { id: "free", at: 0, map: "mine", while: "Freed", go: [1, 0, 0] },
      ];
      const npc = readNpcFile("x.json", { ...base, day });
      let freed = false;
      readFlagsWith((id) => id === "Freed" && freed);
      assert.equal(actionAt(npc, 9)?.id, "trapped", "pinned until freed");
      freed = true;
      assert.equal(actionAt(npc, 9)?.id, "free", "then at its mine");
      readFlagsWith(() => false);
      assert.throws(
        () => readNpcFile("x.json", { ...base, day: [day[0], { ...day[1], while: "!Freed" }] }),
        /order of the hours/,
        "the same hour, both while not: one too many",
      );
      assert.throws(() => readNpcFile("x.json", { ...base, day: [{ ...day[0], while: "Not a flag" }] }), /while/);
    },
    "npc: a sound is a place's, and its file must be a sound": (_game: FakeGame, assert) => {
      const base = { format: "flame.npc/2", id: "x", name: "X", look: "Npc_Zora_002", age: "child" };
      assert.throws(
        () =>
          readNpcFile("x.json", {
            ...base,
            day: [
              {
                map: "M",
                walk: [
                  [0, 0, 0],
                  [1, 0, 0],
                ],
                sound: { file: "a.wav", every: [1, 2] },
              },
            ],
          }),
        /place's/,
      );
      assert.throws(
        () =>
          readNpcFile("x.json", {
            ...base,
            day: [{ map: "M", go: [0, 0, 0], sound: { file: "a.png", every: [1, 2] } }],
          }),
        /wav/,
      );
      assert.throws(
        () =>
          readNpcFile("x.json", {
            ...base,
            day: [{ map: "M", go: [0, 0, 0], sound: { file: "a.wav", every: [5, 2] } }],
          }),
        /least first/,
      );
      assert.throws(
        () => readNpcFile("x.json", { ...base, voice: "v.mp3", day: [{ map: "M", go: [0, 0, 0] }] }),
        /wav/,
      );
    },
    "npc (model): a Zora diving by day, its own animation": (_game: FakeGame, assert) => {
      const npc = readNpcFile("test/model/npc/zora-diver.json", diver as Json);
      const day = actionAt(npc, 10);
      assert.ok(day && "go" in day && day.animation === "Act_Dive");
    },
    "npc (model): a Kakariko villager walks home at night, its look's own walk": (_game: FakeGame, assert) => {
      const npc = readNpcFile("test/model/npc/kakariko-villager.json", villager as Json);
      assert.deepEqual(npc.moves?.walk, { play: "Walk", speed: 1.1 });
      assert.equal(actionAt(npc, 12)?.id, "square");
      const home = actionAt(npc, 20);
      assert.equal(home?.id, "home");
      assert.equal(home?.gait, "walk", "walked to, not appearing there");
    },
    "npc: a move is its look's state and a speed; an action's out is a campaign map's": (_game: FakeGame, assert) => {
      const base = {
        format: "flame.npc/2",
        id: "test-walker",
        name: "Walker",
        look: "Npc_Hylia_035_Child",
        age: "child",
      };
      assert.throws(
        () =>
          readNpcFile("x.json", {
            ...base,
            moves: { walk: { play: "Walk", speed: 50 } },
            day: [{ map: "KakarikoVillage", go: [0, 0, 0] }],
          } as Json),
        /speed/,
      );
      assert.throws(() =>
        readNpcFile("x.json", { ...base, moves: {}, day: [{ map: "KakarikoVillage", go: [0, 0, 0] }] } as Json),
      );
      assert.throws(
        () =>
          readNpcFile("x.json", { ...base, day: [{ map: "KakarikoVillage", go: [0, 0, 0], out: [0, 0, 5] }] } as Json),
        /campaign map/,
      );
    },
    "npc (model): the carpenters' boss's day reads": (_game: FakeGame, assert) => {
      const npc = readNpcFile("test/model/npc/carpenter-boss.json", boss as Json);
      assert.equal(actionAt(npc, 10)?.at, 6);
      assert.equal(actionAt(npc, 2)?.at, 18, "the night is the evening's");
    },
  }),
) satisfies Tests;
