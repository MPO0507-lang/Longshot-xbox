// An edit's `presence` (data/mapedits, docs/mapedit.md): placements of a game map there only under a flag, kept at
// run time. The reader (what it refuses, by name; no patch made of it), and the mod alone over a campaign of the
// tests' (test/fixture-presence, made-up map and hashes): a pot whose campaign flag reads unset (no flags mod) taken
// away as its map loads, a gate there while the game's flag is clear and taken away in play once it is set, a pot of
// the same file elsewhere left alone.

import type { FakeGame, Tests } from "longshot/testing";

import type { Json } from "../vendor/@longshot/campaign-lib@0.1.0/dist/data/read.js";
import { patchesOf, presenceOf, readMapEditFile } from "../vendor/@longshot/campaign-lib@0.1.0/dist/maps/mapedit.js";
import { absent } from "./absent.ts";

const FILE = "data/mapedits/fake-village/mapedit.json";
const edit = (more: object): Json =>
  ({ format: "mapedit/2", id: "fake-village", map: "FakeVillage_Child", ...more }) as unknown as Json;
const POT = "Obj_Pot_Test_01";
const GATE = "Obj_Gate_Test_01";
const texts = (game: FakeGame) => game.logs.map((l) => l.text);
const until = async (game: FakeGame, done: () => boolean, frames = 240): Promise<boolean> => {
  for (let n = 0; n < frames && !done(); n++) await game.frames(1);
  return done();
};
const listed = (game: FakeGame, file: string) => game.actors({ file }).length;

export default {
  "presence reads, makes no patch, and names each mistake": (_game: FakeGame, assert) => {
    const e = readMapEditFile(
      FILE,
      edit({
        presence: [
          { hash: "0xb2", flag: ":PotShown" },
          { hash: "0xa1", flag: "TestGateOpen", not: true },
        ],
      }),
    );
    assert.deepEqual(e.presence, [
      { hash: "0xb2", flag: ":PotShown" },
      { hash: "0xa1", flag: "TestGateOpen", not: true },
    ]);
    assert.deepEqual(patchesOf(e), [], "nothing of the map's files changes");
    const kept = presenceOf([e], (p) => p.flag === "TestGateOpen");
    assert.deepEqual(
      kept.map((k) => [k.map, k.placement, k.what, k.there()]),
      [
        ["FakeVillage_Child", "00000000000000b2", "fake-village 0xb2", false],
        ["FakeVillage_Child", "00000000000000a1", "fake-village 0xa1", true],
      ],
    );
    const bad = (v: Json, want: RegExp) => assert.throws(() => readMapEditFile(FILE, v), want);
    bad(edit({ presence: [{ hash: "0xb2" }] }), /presence\[0\]\.flag: wants the flag/);
    bad(edit({ presence: [{ hash: "0xb2", flag: "a flag" }] }), /presence\[0\]\.flag/);
    bad(edit({ presence: [{ hash: "0xb2", flag: ":A", not: "yes" }] }), /presence\[0\]\.not: wants true or false/);
    bad(edit({ presence: [{ hash: "0xb2", flag: ":A", when: 1 }] }), /presence\[0\]: has no field "when"/);
    bad(
      edit({
        presence: [
          { hash: "0xb2", flag: ":A" },
          { hash: "0x00b2", flag: ":B" },
        ],
      }),
      /presence\[1\]\.hash: is presence\[0\]'s too/,
    );
    bad(
      edit({ dynamic: [{ op: "remove", hash: "0xb2" }], presence: [{ hash: "0xb2", flag: ":A" }] }),
      /presence\[0\]\.hash: is removed by this edit/,
    );
    bad(
      edit({ as: "OldVillage", presence: [{ hash: "0xb2", flag: ":A" }] }),
      /presence: is for the game's FakeVillage_Child itself/,
    );
  },

  "the mod alone keeps an edit's placements by their flags: taken away as the map loads, or in play once the flag says so":
    async (game: FakeGame, assert) => {
      absent(game, "flags", "items", "pickups", "shops", "start");
      game.addMod("test/fixture-presence");
      game.contentData({
        placements: {
          FakeVillage_Child: [
            { id: "00000000000000b2", actor: POT, position: [2, 0, 2] },
            { id: "00000000000000a1", actor: GATE, position: [-5, 0, 8] },
          ],
        },
      });
      game.setFlag("TestGateOpen", 0);
      await game.start();
      assert.ok(
        await until(game, () => texts(game).some((l) => /^maps: started$/.test(l)) || !!game.content?.error),
        String(game.content?.error),
      );
      assert.ok(texts(game).includes("maps: 2 placements of the game's maps kept by a flag"), texts(game).join(" | "));
      // (the village's actors as the game sets them up, and a pot of the same file in another map, which stays)
      game.setActor("elsewhere", { file: POT, position: { x: 2, y: 0, z: 2 } });
      game.enterMap("FakeField_Child");
      await game.frames(30);
      assert.equal(listed(game, POT), 1, "another map's pot: left alone");
      game.removeActor("elsewhere");
      await game.frames(2);
      game.setActor("pot", { file: POT, position: { x: 2.2, y: 0, z: 2 } });
      game.setActor("gate", { file: GATE, position: { x: -5, y: 0, z: 8 } });
      game.setPlayer({ position: { x: 0, y: 0, z: 0 } });
      await game.frames(2);
      assert.equal(listed(game, POT), 1, "the village's pot set up");
      game.enterMap("FakeVillage_Child");
      assert.ok(
        await until(game, () => listed(game, POT) === 0),
        `the pot taken away (no flags mod: :PotShown reads unset): ${texts(game)
          .filter((l) => /maps/.test(l))
          .join(" | ")}`,
      );
      assert.ok(
        texts(game).includes(
          `maps: village-flags 0xb2 not there in FakeVillage_Child (by its flag): ${POT} 00000000000000b2 taken away`,
        ),
        texts(game).join(" | "),
      );
      await game.frames(30);
      assert.equal(listed(game, GATE), 1, "the gate there while the game's flag is clear");
      game.setFlag("TestGateOpen", 1);
      assert.ok(await until(game, () => listed(game, GATE) === 0), "gone in play once the flag is set");
      assert.deepEqual(game.faults, []);
    },
} satisfies Tests;
