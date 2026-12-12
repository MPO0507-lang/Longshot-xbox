// The game's own cutscenes changed by a scene's file (scene/3), each only where it says so, over a campaign of the
// tests' (test/fixture-game: made-up event and flow names), the mod alone but for the flags and maps stand-ins: a game
// event played as a scene (game.playEvent), seen once the game takes it; a cutscene skipped by name (rules.skips,
// opt-in: the file's `skips`); a cutscene ended early under a flag (a flow patch: a check before the event, on to an end
// while the flag is set; a campaign flag stood for by the mod's own content flag, kept equal to it). The outputs hold
// those patches alone; a scene that states none of these changes nothing of the game's.

import type { FakeGame, Tests } from "longshot/testing";

import type { Json } from "../vendor/@longshot/campaign-lib@0.1.0/dist/data/read.js";
import { mapGameName } from "../vendor/@longshot/campaign-lib@0.1.0/dist/maps/names.js";
import { readSceneFile } from "../vendor/@longshot/campaign-lib@0.1.0/dist/scenes/scene.js";

const FLAGS = "system/campaign-flags";
const MAPS = "system/campaign-maps";
const said = (game: FakeGame) => game.logs.map((l) => l.text);
const YARD = mapGameName("yard");
const LAID = { places: [["yard", { game: "Yard", offset: [0, 0, 0], turn: 0, members: ["yard"] }]], grounds: [] };

async function begin(game: FakeGame) {
  const flags: { [name: string]: number } = {};
  const mod = game.fakeMod(FLAGS, {
    exports: { all: () => ({ ...flags }), set: (name: string, value: number) => ((flags[name] = value), true) },
  });
  game.fakeMod(MAPS, { exports: { laid: () => LAID, music: () => false } });
  game.fakeMod("test/driver", {});
  game.addMod("test/fixture-game");
  await game.start();
  for (let n = 0; n < 240 && !game.content?.error && !said(game).some((l) => /; started$/.test(l)); n++)
    await game.frames(1);
  game.loadSlot(0);
  mod.emit("reset", { flags: {} });
  game.enterMap(YARD, { timeOfDay: 9 });
  game.setPlayer({ position: { x: 0, y: 0, z: 0 } });
  await game.frames(5);
  return {
    flags,
    flag(name: string, value: number) {
      flags[name] = value;
      mod.emit("changed", { name, value });
    },
  };
}

type Flow = {
  target: string;
  flow: { op: string; id: string; before?: string; flag?: string; then?: string; action?: string }[];
};

export default {
  "the outputs hold the stated ends alone: one flow patch of the gate's flow, a check before each event, the campaign's flag stood for":
    async (game: FakeGame, assert) => {
      await begin(game);
      assert.equal(game.content?.error ?? null, null, String(game.content?.error));
      const outputs = Object.values(game.content!.outputs).filter((o) => typeof o !== "string") as unknown as (Flow & {
        flags?: { name: string }[];
      })[];
      const flows = outputs.filter((o) => o.flow);
      assert.deepEqual(
        flows.map((f) => f.target),
        ["Event/EventFlow/Dm_Test_Gate.bfevfl.zs"],
        "the gate's flow alone: the ring's event and the plain scene change no flow",
      );
      assert.deepEqual(
        flows[0].flow.filter((o) => o.op === "branch").map((o) => [o.before, o.flag, o.then]),
        [
          ["Event7", ":EndGate0", "EndGate0Done"],
          ["Event9", "Event.TestGateBroken", "EndGate1Done"],
        ],
      );
      assert.deepEqual(
        flows[0].flow.filter((o) => o.op === "action").map((o) => [o.id, o.action]),
        [
          ["EndGate0Done", "EventWait"],
          ["EndGate1Done", "EventWait"],
        ],
      );
      const declared = outputs.flatMap((o) => o.flags ?? []).map((f) => f.name);
      assert.equal(declared.length, 1, `one content flag, for the campaign's :GateHeld: ${JSON.stringify(declared)}`);
      assert.ok(/EndGate0$/.test(declared[0]), declared[0]);
      assert.ok(
        said(game).includes(
          "scenes: 2 of the game's cutscenes ended early under a flag, in 1 flows (1 flags of the campaign's stood for)",
        ),
        said(game).join(" | "),
      );
    },

  // (fake only: the game's skips and events are the fake game's tables)
  "a cutscene skipped by name, said; a game event played as a scene, seen once the game takes it; the stand-in flag kept equal":
    {
      fake: true,
      run: async (game: FakeGame, assert) => {
        const t = await begin(game);
        await game.frames(2);
        assert.deepEqual(game.skips, ["Dm_Test_Intro"], "the gate's file skips the intro, nothing else");
        assert.equal(game.requestEvent("Dm_Test_Intro"), "skipped");
        assert.equal(game.requestEvent("Dm_Test_Bell"), "played", "the ring's event is played, not skipped");
        assert.ok(
          said(game).includes("scenes: gate skips the game's event Dm_Test_Intro (its file's skips)"),
          said(game).join(" | "),
        );
        // (the ring: asked once its flag is set, by Link; seen once the game takes it)
        t.flag(":RingNow", 1);
        await game.frames(30);
        assert.deepEqual(
          game.events,
          [{ name: "Dm_Test_Bell", starter: null }],
          `asked once: ${said(game).join(" | ")}`,
        );
        assert.equal(t.flags[":RingSeen"], undefined, "not seen before the game takes it");
        game.playEvents(true);
        await game.frames(30);
        assert.equal(t.flags[":RingSeen"], 1, "seen");
        assert.ok(
          said(game).includes("scenes: ring played the game's event Dm_Test_Bell, RingSeen set"),
          said(game).join(" | "),
        );
        await game.frames(60);
        assert.deepEqual(game.events, [], "never again");
        // (the gate's :GateHeld stood for in the game's flags while in play: the fake game's table given the mod's content
        // flag, as the game's would hold it)
        game.setFlag(":EndGate0", 0, { kind: "bool" });
        await game.frames(30);
        assert.equal(game.flag(":EndGate0"), 0, "clear: not set");
        t.flag(":GateHeld", 1);
        await game.frames(30);
        assert.equal(game.flag(":EndGate0"), 1, `set as the campaign's is: ${said(game).join(" | ")}`);
        t.flag(":GateHeld", 0);
        await game.frames(30);
        assert.equal(game.flag(":EndGate0"), 0, "and cleared with it");
        assert.ok(
          !game.writes.some((w) => JSON.stringify(w).includes("Event.TestGateBroken")),
          "the game's own flag only read",
        );
        assert.deepEqual(game.faults, []);
      },
    },

  "flame.scene/3: an event, skips and ends read; refused by name; a version 2 file reads the same": (
    _game: FakeGame,
    assert,
  ) => {
    const shots = [{ for: 1, eye: [0, 1, 0], look: [0, 0, 1] }];
    const v3 = (o: object) =>
      readSceneFile("s.json", {
        format: "flame.scene/3",
        id: "s",
        map: "m",
        starts: ":Go",
        seen: ":Seen",
        ...o,
      } as unknown as Json);
    assert.deepEqual(v3({ event: { name: "Dm_Test", starter: "smith" } }).event, { name: "Dm_Test", starter: "smith" });
    assert.deepEqual([v3({ shots }).skips, v3({ shots }).ends], [[], []], "none stated: nothing of the game's");
    const refused = (o: object): string => {
      try {
        v3(o);
        return "read";
      } catch (e) {
        return String((e as Error).message);
      }
    };
    assert.ok(
      /wants its "shots", a "cinematic" or a game "event", one of them/.test(refused({ shots, event: "Dm_Test" })),
    );
    assert.ok(/at skippable: is a scene of ours'/.test(refused({ event: "Dm_Test", skippable: false })));
    assert.ok(/at skips\[1\]: skips Dm_A already/.test(refused({ shots, skips: ["Dm_A", "Dm_A"] })));
    assert.ok(/at skips\[0\]: is the event this scene plays/.test(refused({ event: "Dm_A", skips: ["Dm_A"] })));
    assert.ok(/at ends\[0\]\.while: wants the flag/.test(refused({ shots, ends: [{ flow: "F", before: "Event1" }] })));
    assert.ok(
      /at ends\[1\]: ends F before Event1 already/.test(
        refused({
          shots,
          ends: [
            { flow: "F", before: "Event1", while: ":A" },
            { flow: "F", before: "Event1", while: ":B" },
          ],
        }),
      ),
    );
    assert.ok(/at event\.name/.test(refused({ event: { name: "Dm Test" } })));
    const v2 = { id: "s", map: "m", starts: ":Go", seen: ":Seen", shots };
    assert.deepEqual(
      readSceneFile("s.json", { format: "flame.scene/2", ...v2 } as unknown as Json),
      readSceneFile("s.json", { format: "flame.scene/3", ...v2 } as unknown as Json),
    );
  },
} satisfies Tests;
