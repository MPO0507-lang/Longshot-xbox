// The talks' runtime (src/talk.ts) over a dialog of the test's own, with no campaign: the trigger picked while Link
// stands by the NPC, the one the game's talk says held to its end, and what the talk does given to the trigger it
// said. The game's side is the test's: this mod's content flags as the talk's flow reads and sets them (a map here),
// and whether the game is in play. Game-free: no NPC is spawned, the NPC is where the test says.

import type { FakeGame, Tests } from "longshot/testing";

import type { Json } from "../vendor/@longshot/campaign-lib@0.1.0/dist/data/read.js";
import { type Trigger, names, readDialogFile } from "../vendor/@longshot/campaign-lib@0.1.0/dist/dialogs/dialog.js";
import { type Moment } from "../vendor/@longshot/campaign-lib@0.1.0/dist/dialogs/dialog.js";
import { readNpcFile } from "../vendor/@longshot/campaign-lib@0.1.0/dist/npcs/npc.js";
import { type Game, startDialogs } from "../src/talk.ts";

const npc = readNpcFile("npcs/keeper/npc.json", {
  format: "flame.npc/2",
  id: "keeper",
  name: "Keeper",
  look: "Npc_Test",
  age: "child",
  day: [{ map: "TestVillage", go: [0, 0, 0] }],
} as unknown as Json);
/** By day and by night, each its own words and its own gift's flag. */
const dialog = readDialogFile("npcs/keeper/dialog.json", {
  format: "flame.dialog/2",
  id: "keeper",
  npc: "keeper",
  triggers: [
    {
      id: "by-day",
      when: { unset: [":night"] },
      inquiries: ["Good day.", "Mind the well."],
      does: { set: [":greeted-by-day"] },
    },
    { id: "by-night", when: { flags: [":night"] }, inquiries: ["Good night."], does: { set: [":greeted-by-night"] } },
  ],
} as unknown as Json);
const [DAY, NIGHT] = [0, 1];

/** The runtime started over the test's game: its flags, its play, where the NPC and Link stand, the hour's flag. */
async function begin(game: FakeGame, linkAt = { x: 1, y: 0, z: 0 }, asked = { here: 0 }) {
  await game.start();
  game.loadSlot(0);
  game.enterMap("TestVillage", { timeOfDay: 9 });
  game.setPlayer({ position: linkAt });
  const flags = new Map<string, number>();
  const world = { night: false, inPlay: true };
  // (a write of the mod's is taken in play only, as the game's: out of play (a talk's event, an item-get, a menu) it
  // writes nothing. The flow's own sets, the test's `flags.set`, are the game's and land whatever the mode)
  const io: Game = {
    read: (id) => flags.get(id) ?? 0,
    write: (id, v) => {
      if (world.inPlay) flags.set(id, v);
    },
    inPlay: () => world.inPlay,
  };
  const done: string[][] = [];
  const moment = (): Moment => ({
    done: [],
    waiting: [],
    flag: (f) => f === ":night" && world.night,
    count: () => 0,
    hour: 9,
    at: null,
    going: null,
    held: () => 0,
    wears: () => false,
  });
  const talks = startDialogs(
    [dialog],
    [npc],
    {
      here: () => (asked.here++, [{ npc, at: { x: 0, y: 0, z: 0 }, key: null }]),
      moment,
      after: (_npc, said: readonly Trigger[]) => void done.push(said.map((t) => t.id)),
    },
    io,
  );
  await game.frames(30);
  return { flags, world, done, talks };
}

export default {
  "the trigger to say is picked while Link stands by: its say flag up, the others down; its talk done is its own": {
    fake: true,
    run: async (game: FakeGame, assert) => {
      const { flags, done } = await begin(game);
      assert.deepEqual([flags.get(names.say(DAY)), flags.get(names.say(NIGHT)) ?? 0], [1, 0], "by day");
      // (the game's talk: its first line, its second, its end)
      flags.set(names.line(DAY, 0), 1);
      await game.frames(2);
      flags.set(names.line(DAY, 1), 1);
      await game.frames(2);
      flags.set(names.done(0), 1);
      await game.frames(2);
      assert.deepEqual(done, [["by-day"]]);
    },
  },
  "the game's talk says the trigger it read as it started: a pick changed in that moment does not take its end": {
    fake: true,
    run: async (game: FakeGame, assert) => {
      const { flags, world, done } = await begin(game);
      assert.equal(flags.get(names.say(DAY)), 1, "by day chosen: the game's talk, started now, reads it");
      // (night falls as A is pressed: the pick moves on before the game's first line shows)
      world.night = true;
      await game.frames(15);
      assert.deepEqual(
        [flags.get(names.say(DAY)), flags.get(names.say(NIGHT))],
        [0, 1],
        "the pick chose by-night since",
      );
      flags.set(names.line(DAY, 0), 1);
      await game.frames(2);
      assert.equal(
        flags.get(names.line(DAY, 0)),
        0,
        "by-day's line taken: its sound and face played, its flag put down",
      );
      flags.set(names.done(0), 1);
      await game.frames(2);
      assert.deepEqual(done, [["by-day"]], "what was said is what is done: never by-night's gift for by-day's words");
      // (then the pick is by-night's again)
      await game.frames(30);
      assert.deepEqual([flags.get(names.say(DAY)), flags.get(names.say(NIGHT))], [0, 1]);
    },
  },
  "a talk's flags the game refused to clear in its event are cleared back in play: the next talk is seen whole": {
    fake: true,
    run: async (game: FakeGame, assert) => {
      const { flags, world, done } = await begin(game);
      /** One talk of by-day's as the game plays it: its event (out of play) sets each line's flag, then the done flag,
       *  and goes on a while after it (a keeper's sale, an item-get); then the game is back in play. */
      const talk = async () => {
        world.inPlay = false;
        flags.set(names.line(DAY, 0), 1);
        await game.frames(2);
        flags.set(names.line(DAY, 1), 1);
        await game.frames(2);
        flags.set(names.done(0), 1);
        await game.frames(60);
        world.inPlay = true;
        await game.frames(30);
      };
      await talk();
      assert.deepEqual(
        [flags.get(names.line(DAY, 0)), flags.get(names.line(DAY, 1)), flags.get(names.done(0))],
        [0, 0, 0],
        "back in play, by-day picked again: its flags cleared for its next talk",
      );
      await talk();
      assert.deepEqual(done, [["by-day"], ["by-day"]], "the second talk's end seen too: what it does done again");
    },
  },
  "what a talk does is done once the game is back in play: never in its event, where the game takes no rupees and no flag of its own":
    {
      fake: true,
      run: async (game: FakeGame, assert) => {
        const { flags, world, done } = await begin(game);
        world.inPlay = false;
        flags.set(names.line(DAY, 0), 1);
        await game.frames(2);
        flags.set(names.line(DAY, 1), 1);
        await game.frames(2);
        // (its end, then the event goes on: an item-get, a keeper's sale)
        flags.set(names.done(0), 1);
        await game.frames(30);
        assert.deepEqual(
          done,
          [],
          "nothing done in the talk's event (addRupees, a game flag, a step's price would be refused there)",
        );
        world.inPlay = true;
        await game.frames(2);
        assert.deepEqual(done, [["by-day"]], "done as the game is in play again, once");
        await game.frames(30);
        assert.deepEqual(done, [["by-day"]], "and only once");
      },
    },
  "a talk begun is the game's until it ends, however long its box stays open: not let go after five minutes": {
    fake: true,
    timeout: 320 * 60,
    run: async (game: FakeGame, assert) => {
      // (Link away from the NPC, its talk played to him: a round's prize told at once)
      const { flags, world, done, talks } = await begin(game, { x: 40, y: 0, z: 0 });
      assert.equal(talks.hold("keeper", dialog.triggers[DAY]), true);
      await game.frames(2);
      flags.set(names.line(DAY, 0), 1);
      world.inPlay = false;
      // (the box left open more than the 300 s a talk that never ends is given)
      await game.frames(310 * 60);
      flags.set(names.done(0), 1);
      await game.frames(2);
      world.inPlay = true;
      await game.frames(2);
      assert.deepEqual(done, [["by-day"]], "its end seen, what it does done");
    },
  },
  "a talk let go after five minutes in play is let go whole: held again and let go again, the pick is free": {
    fake: true,
    timeout: 320 * 60,
    run: async (game: FakeGame, assert) => {
      // (Link by the keeper; his by-day talk held (a prize told at once), its first line seen, then never its end in play:
      // the game lost it)
      const { flags, world, talks } = await begin(game);
      assert.equal(talks.hold("keeper", dialog.triggers[DAY]), true);
      await game.frames(2);
      flags.set(names.line(DAY, 0), 1);
      await game.frames(310 * 60);
      // (held again for a prize, its event not played: let go)
      assert.equal(talks.hold("keeper", dialog.triggers[DAY]), true, "held again");
      talks.letGo("keeper");
      world.night = true;
      await game.frames(30);
      assert.deepEqual(
        [flags.get(names.say(DAY)), flags.get(names.say(NIGHT))],
        [0, 1],
        "let go: the pick chooses by-night as night falls",
      );
    },
  },
  "where the NPCs stand is asked at a pick and as a line shows, not every frame (each asks the game's list of every NPC)":
    {
      fake: true,
      run: async (game: FakeGame, assert) => {
        const asked = { here: 0 };
        const { flags } = await begin(game, undefined, asked);
        asked.here = 0;
        // (a second with no talk going on: a pick every 0.2 s)
        await game.frames(60);
        assert.ok(asked.here <= 6, `asked ${asked.here} times in 60 frames`);
        // (a line shows: its sound played on the NPC where it stands)
        asked.here = 0;
        flags.set(names.line(DAY, 0), 1);
        await game.frames(1);
        assert.equal(asked.here, 1, "asked as the line shows");
      },
    },
} satisfies Tests;
