// A cinematic's file, read and checked (game/campaign-lib/src/cinematics/cinematic.ts): the Flame Altar's, as Blender exported it, and the
// faults a file can have.

import type { FakeGame, Tests } from "longshot/testing";

import { readCinematic } from "../vendor/@longshot/campaign-lib@0.1.0/dist/cinematics/cinematic.js";
import drawn from "./model/cinematic/sword-drawn.json" with { type: "json" };
import cheer from "./model/cinematic/carpenters-cheer.json" with { type: "json" };

/** A made-up cinematic of `length` seconds: the camera still, looking ahead (one key). */
function made(length: number, more: object = {}): object {
  return { format: "flame.cinematic/1", length, camera: [[0, 0, 1, -3, 0, 1, 0, 40]], ...more };
}

export default {
  "a cinematic reads: its camera, props, pictures, Link and events": (_game: FakeGame, assert) => {
    const c = readCinematic(
      "c.json",
      made(1, {
        props: [
          {
            item: "ember-blade-3",
            frames: [
              [0, 0, 0, 0, 0, 0, 0, 1, 0],
              [0.5, 0, 1, 0, 0, 0, 0, 1, 1],
              [1, 0, 1, 0, 0, 0, 0, 1, 1],
            ],
          },
        ],
        fx: [
          {
            image: "spark.png",
            count: 4,
            rise: 1,
            frames: [
              [0, 0, 0, 0, 0],
              [0.5, 0, 0, 0, 0.1],
              [1, 0, 0, 0, 0],
            ],
          },
          { image: "glow.png", bone: "weapon", frames: [[0, 0, 0, 0, 0.3]] },
        ],
        link: { at: [0, 0, 1], face: 180 },
        events: [
          { t: 0, sound: "hush.wav" },
          { t: 0.5, play: "CutS3" },
          { t: 0.5, look: "ember-blade", effects: 2, over: 0.3 },
          { t: 1, set: "Lit" },
          { t: 1, play: null },
        ],
      }),
    );
    assert.equal(c.camera.length, 1);
    assert.equal(c.props[0].item, "ember-blade-3");
    assert.deepEqual(
      [c.fx[0].count, c.fx[0].rise, c.fx[0].spread, c.fx[1].bone, c.fx[1].along],
      [4, 1, 0, "weapon", [0, 0, 0.5]],
    );
    assert.deepEqual(c.link, { at: [0, 0, 1], face: 180 });
    assert.deepEqual(
      c.events.map((e) => Object.keys(e)[1]),
      ["sound", "play", "look", "set", "play"],
    );
  },

  "an NPC's body in a cinematic (version 2): the campaign's by its id, or a character of the game's by its actor's name; a version 1 file reads as it did":
    (_game: FakeGame, assert) => {
      const c = readCinematic("c.json", {
        ...made(2, {
          events: [
            { t: 0, play: "Act_Hammer", npc: "Npc_Test_Smith" },
            { t: 1, play: "Talk", npc: "smith" },
            { t: 2, play: null, npc: "Npc_Test_Smith" },
          ],
        }),
        format: "flame.cinematic/2",
      });
      assert.deepEqual(c.events, [
        { t: 0, play: "Act_Hammer", npc: "Npc_Test_Smith" },
        { t: 1, play: "Talk", npc: "smith" },
        { t: 2, play: null, npc: "Npc_Test_Smith" },
      ]);
      // (a bare play is Link's, as before)
      const v1 = readCinematic("c.json", made(1, { events: [{ t: 0, play: "CutS3" }] }));
      assert.deepEqual(v1.events, [{ t: 0, play: "CutS3" }]);
    },

  "a cinematic's faults: its frames each its length's, its events in their order, its files its folder's": (
    _game: FakeGame,
    assert,
  ) => {
    const fault = (v: object, why: RegExp) => {
      try {
        readCinematic("c.json", v);
        assert.ok(false, `read: ${JSON.stringify(v).slice(0, 80)}`);
      } catch (e) {
        assert.ok(why.test(String(e)), String(e));
      }
    };
    fault({ ...made(1), camera: [[0, 1, -3, 0, 1, 0, 40]] }, /camera\[0\]: wants a list of a time and 7 numbers/);
    fault({ ...made(1), camera: [[0.5, 0, 1, -3, 0, 1, 0, 40]] }, /camera\[0\]\[0\]: the first key is at 0 s/);
    fault(
      {
        ...made(1),
        camera: [
          [0, 0, 1, -3, 0, 1, 0, 40],
          [0, 0, 1, -3, 0, 1, 0, 40],
        ],
      },
      /each key later than the one before/,
    );
    fault(
      {
        ...made(1),
        camera: [
          [0, 0, 1, -3, 0, 1, 0, 40],
          [2, 0, 1, -3, 0, 1, 0, 40],
        ],
      },
      /past the cinematic's length/,
    );
    fault(
      made(1, {
        events: [
          { t: 1, set: "A" },
          { t: 0.5, set: "B" },
        ],
      }),
      /events\[1\]\.t: is before the event before it/,
    );
    fault(
      made(1, { events: [{ t: 0, sound: "../game.wav" }] }),
      /sound: wants a text matching|file of the cinematic.s folder/,
    );
    fault(made(1, { events: [{ t: 0, set: "A", play: "B" }] }), /wants one of "sound", "set", "play" or "look"/);
    fault(made(1, { events: [{ t: 0, look: "ember-blade" }] }), /a look wants "hidden", "effects" or both/);
    fault({ ...made(1), camera: [[0, 0, 1, 0, 0, 1, 0, 40]] }, /looks at its own eye/);
    fault({ ...made(1), format: "flame.cinematic/3" }, /wants "cinematic\/2" or "flame\.cinematic\/2"/);
    fault(made(1, { events: [{ t: 0, play: "Act_Hammer", npc: "the smith" }] }), /events\[0\]\.npc/);
    fault(made(1, { events: [{ t: 0, set: "A", npc: "smith" }] }), /npc: is not a field of a "set" event/);
  },

  "an event takes its own kind's fields only; pictures along a bone want the bone": (_game: FakeGame, assert) => {
    const said = (v: object): string => {
      try {
        readCinematic("c.json", v);
        return "read";
      } catch (e) {
        return String((e as Error).message);
      }
    };
    assert.equal(
      said(
        made(1, {
          events: [
            { t: 0, sound: "hush.wav", at: [0, 1, 0], volume: 0.5 },
            { t: 0.5, look: "ember-blade", hidden: true, over: 0.3 },
            { t: 1, set: "Lit", "x-why": "a note" },
          ],
        }),
      ),
      "read",
    );
    assert.equal(
      said(made(1, { events: [{ t: 0, set: "Lit", volume: 0.5 }] })),
      'c.json.events[0].volume: is not a field of a "set" event',
    );
    assert.equal(
      said(made(1, { events: [{ t: 0, sound: "hush.wav", hidden: true }] })),
      'c.json.events[0].hidden: is not a field of a "sound" event',
    );
    assert.equal(
      said(made(1, { events: [{ t: 0, play: "CutS3", over: 1 }] })),
      'c.json.events[0].over: is not a field of a "play" event',
    );
    assert.equal(
      said(made(1, { fx: [{ image: "glow.png", along: [0, 0, 1], frames: [[0, 0, 0, 0, 0.3]] }] })),
      'c.json.fx[0].along: is along a bone of Link\'s: wants its "bone"',
    );
    assert.equal(
      said({ ...made(1), $schema: "../schemas/cinematic.schema.json" }),
      "read",
      "its top may name its schema",
    );
  },

  "a cinematic (model): the sword drawn from its pedestal": (_game: FakeGame, assert) => {
    const c = readCinematic("test/model/cinematic/sword-drawn.json", drawn);
    assert.equal(c.length, 8);
    assert.equal(c.camera.length, 4, "the camera down from above and round to Link's side");
    assert.deepEqual(c.link, { at: [0, 0, -0.9], face: 0 }, "Link before the pedestal, facing it");
    assert.deepEqual(
      c.events.map((e) => Object.keys(e)[1]),
      ["play", "sound", "sound", "set", "play"],
    );
    assert.equal(c.fx[0].rise, 1.2, "the light rising round the blade");
  },

  "a cinematic (model): a character of the game's in it, the carpenters' boss cheering": (_game: FakeGame, assert) => {
    const c = readCinematic("test/model/cinematic/carpenters-cheer.json", cheer);
    assert.deepEqual(
      c.events.flatMap((e) => ("npc" in e && e.npc ? [`${e.npc} ${e.play}`] : [])),
      ["Npc_Test_CarpenterBoss Act_Watch", "Npc_Test_CarpenterBoss Act_Cheer", "Npc_Test_CarpenterBoss null"],
    );
  },

  "alone, with no other mod and no campaign, it starts with no fault; a cinematic's format reads bare or with the toolbox's word":
    async (game, assert) => {
      await game.start();
      await game.frames(10);
      assert.deepEqual(game.faults, []);
      assert.deepEqual(
        game.logs.filter((l) => /fault|rror/.test(l.text)),
        [],
      );
      assert.equal(readCinematic("c.json", { ...made(1), format: "cinematic/1" } as never).length, 1, "no prefix");
      assert.equal(readCinematic("c.json", made(1) as never).length, 1, "flame.cinematic/1");
    },
} satisfies Tests;
