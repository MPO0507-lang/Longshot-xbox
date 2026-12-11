// The campaign's edits of the game's maps (data/mapedits, docs/mapedit.md): read, and made Longshot placement patches
// of the right files, a layer each. Made-up map and hashes (test/model/mapedit).

import type { FakeGame, Tests } from "longshot/testing";

import type { Json } from "../vendor/@longshot/campaign-lib@0.1.0/dist/data/read.js";
import { mapFolder, patchesOf, readMapEditFile } from "../vendor/@longshot/campaign-lib@0.1.0/dist/maps/mapedit.js";
import model from "./model/mapedit/fake-village.json" with { type: "json" };
import { declareMapEdits } from "../src/mapedits.ts";
import { absent } from "./absent.ts";

const FILE = "data/mapedits/fake-village/mapedit.json";
const edit = (dynamic: Json[], format = "mapedit/2"): Json => ({
  format,
  id: "fake-village",
  map: "FakeVillage_Child",
  dynamic,
});

/** The mod alone (no sibling) over test/fixture-mapedit, its content stage run. */
async function edited(game: FakeGame): Promise<void> {
  absent(game, "flags", "items", "pickups", "shops", "start");
  game.addMod("test/fixture-mapedit");
  await game.start();
  for (let n = 0; n < 240 && !game.logs.some((l) => /started$/.test(l.text)) && !game.content?.error; n++)
    await game.frames(1);
}

export default {
  "a game map's edit reads, and each layer is a placement patch of that layer's file, its notes left out": async (
    _game,
    assert,
  ) => {
    const e = readMapEditFile(FILE, model as unknown as Json);
    assert.equal(e.map, "FakeVillage_Adult_Alternative");
    assert.equal(mapFolder(e.map), "FakeVillage");
    const p = patchesOf(e);
    assert.deepEqual(
      p.map((x) => x.target),
      [
        "Banc/FakeVillage/FakeVillage_Adult_Alternative_Static.bcett.byml.zs",
        "Banc/FakeVillage/FakeVillage_Adult_Alternative_Dynamic.bcett.byml.zs",
      ],
    );
    assert.deepEqual(
      p[1].placements.map((o) => o.op),
      ["remove", "set", "set", "add"],
    );
    assert.ok(!JSON.stringify(p).includes("x-name"), "the notes are no op's");
    const add = p[1].placements[3] as { value: { Gyaml: string; Scale: readonly number[] } };
    assert.equal(add.value.Gyaml, "Animal_Cucco");
  },

  "an edit with no change of a layer makes no patch of it; a wrong op names where": async (_game, assert) => {
    const e = readMapEditFile(FILE, {
      format: "flame.mapedit/1",
      id: "fake-village",
      map: "FakeVillage_Child",
      dynamic: [],
    });
    assert.deepEqual(patchesOf(e), []);
    const bad = (v: Json, want: RegExp) => assert.throws(() => readMapEditFile(FILE, v), want);
    bad(
      {
        format: "flame.mapedit/1",
        id: "fake-village",
        map: "FakeVillage_Child",
        dynamic: [{ op: "set", hash: "0x1", path: "Links", value: [] }],
      },
      /dynamic\[0\]\.path/,
    );
    bad(
      {
        format: "flame.mapedit/1",
        id: "fake-village",
        map: "FakeVillage_Child",
        dynamic: [{ op: "remove", hash: "12" }],
      },
      /dynamic\[0\]\.hash/,
    );
    bad(
      {
        format: "flame.mapedit/1",
        id: "fake-village",
        map: "FakeVillage_Child",
        dynamic: [
          { op: "remove", hash: "0x1" },
          { op: "remove", hash: "0x1" },
        ],
      },
      /twice/,
    );
    bad({ format: "flame.mapedit/1", id: "other", map: "FakeVillage_Child" }, /folder/);
  },

  "an edit with as is a map of the campaign's own made of the game map, its changes patches of the copy's files":
    async (_game, assert) => {
      const e = readMapEditFile(FILE, { ...(model as unknown as { [k: string]: Json }), as: "OldVillage" } as Json);
      assert.equal(e.as, "OldVillage");
      const p = patchesOf(e, "Mab12cd_OldVillage");
      assert.deepEqual(
        p.map((x) => x.target),
        [
          "Banc/Mab12cd/Mab12cd_OldVillage_Static.bcett.byml.zs",
          "Banc/Mab12cd/Mab12cd_OldVillage_Dynamic.bcett.byml.zs",
        ],
      );
      assert.deepEqual(p[1].placements, patchesOf(e)[1].placements, "the same ops, by the game map's hashes");
      const made: Json[] = [];
      const put: string[] = [];
      const n = declareMapEdits(
        [e],
        ((d: Json) => (made.push(d), "Mab12cd_OldVillage")) as never,
        ((q: { target: string }) => void put.push(q.target)) as never,
      );
      assert.deepEqual(made, [{ id: "OldVillage", from: "FakeVillage_Adult_Alternative" }]);
      assert.equal(n, 2);
      assert.deepEqual(
        put,
        p.map((x) => x.target),
      );
      // (a copy with no change: the map made, no patch)
      const bare = readMapEditFile(FILE, {
        format: "flame.mapedit/1",
        id: "fake-village",
        map: "FakeVillage_Child",
        as: "Plain",
      });
      assert.equal(
        declareMapEdits([bare], (() => "Mab12cd_Plain") as never, (() => assert.fail("no patch")) as never),
        0,
      );
      assert.throws(
        () =>
          readMapEditFile(FILE, {
            format: "flame.mapedit/1",
            id: "fake-village",
            map: "FakeVillage_Child",
            as: "old-village",
          }),
        /at as: "old-village" is not of the form/,
      );
      // (a Longshot whose content.map makes no copy of a game map: said for the edit, not as a map lacking its base)
      assert.throws(
        () =>
          declareMapEdits(
            [e],
            (() => {
              throw new Error("map: base is required");
            }) as never,
            (() => undefined) as never,
          ),
        /data\/mapedits\/fake-village: "as": "OldVillage" asks for a copy of the game's FakeVillage_Adult_Alternative, which this Longshot did not make \(content\.map's from: Error: map: base is required\)/,
      );
    },

  "a placement's parameters (Dynamic) set in place and given to an added one reach the patch as written; version 1 reads as it did":
    async (_game, assert) => {
      const e = readMapEditFile(
        FILE,
        edit([
          { op: "set", hash: "0x1", path: "Dynamic/Drop__DropActor", value: "Obj_Rupee_Blue" },
          { op: "set", hash: "0x1", path: "Dynamic/Count", value: 3, type: "int" },
          { op: "set", hash: "0x2", path: "Dynamic/IsOpened", value: true },
          {
            op: "add",
            hash: "0x3",
            value: {
              Gyaml: "Obj_Pot_A_01",
              Translate: [0, 0, 0],
              Dynamic: { Drop__DropActor: "Obj_Rupee_Red", Count: 2 },
            },
          },
          { op: "add", hash: "0x4", value: { Gyaml: "Obj_Pot_A_01", Translate: [1, 0, 0] } },
        ]),
      );
      assert.deepEqual(
        patchesOf(e)[0].placements,
        [
          { op: "set", hash: "0x1", path: "Dynamic/Drop__DropActor", value: "Obj_Rupee_Blue" },
          { op: "set", hash: "0x1", path: "Dynamic/Count", value: 3, type: "int" },
          { op: "set", hash: "0x2", path: "Dynamic/IsOpened", value: true },
          {
            op: "add",
            hash: "0x3",
            value: {
              Gyaml: "Obj_Pot_A_01",
              Translate: [0, 0, 0],
              Rotate: [0, 0, 0],
              Scale: [1, 1, 1],
              Dynamic: { Drop__DropActor: "Obj_Rupee_Red", Count: 2 },
            },
          },
          {
            op: "add",
            hash: "0x4",
            value: { Gyaml: "Obj_Pot_A_01", Translate: [1, 0, 0], Rotate: [0, 0, 0], Scale: [1, 1, 1] },
          },
        ],
        "only what the file states: no Dynamic for the pot that has none, no type where none is named",
      );
      // (a version-1 file is the same file: the model, and the same ops under either version)
      const v1 = readMapEditFile(FILE, model as unknown as Json);
      const v2 = readMapEditFile(FILE, {
        ...(model as unknown as { [k: string]: Json }),
        format: "flame.mapedit/2",
      } as Json);
      assert.deepEqual(v1, v2);
      const bad = (v: Json, want: RegExp) => assert.throws(() => readMapEditFile(FILE, v), want);
      bad(edit([{ op: "set", hash: "0x1", path: "Dynamic/", value: 1 }]), /dynamic\[0\]\.path: wants Dynamic\/<key>/);
      bad(edit([{ op: "set", hash: "0x1", path: "Dynamic/A/B", value: 1 }]), /dynamic\[0\]\.path/);
      bad(
        edit([{ op: "set", hash: "0x1", path: "Dynamic/Drop", value: { a: 1 } }]),
        /dynamic\[0\]\.value: wants a text, a number or true\/false/,
      );
      bad(
        edit([{ op: "set", hash: "0x1", path: "Dynamic/Drop", value: 1, type: "vec3" }]),
        /dynamic\[0\]\.type: wants one of/,
      );
      bad(
        edit([{ op: "set", hash: "0x1", path: "Translate", value: [0, 0, 0], type: "float" }]),
        /dynamic\[0\]\.type: is for a set of a parameter/,
      );
      bad(
        edit([
          { op: "add", hash: "0x1", value: { Gyaml: "Obj_Pot_A_01", Translate: [0, 0, 0], Dynamic: { "bad key": 1 } } },
        ]),
        /value\.Dynamic\.bad key/,
      );
      bad(
        edit([
          { op: "set", hash: "0x1", path: "Dynamic/Drop", value: 1 },
          { op: "set", hash: "0x1", path: "Dynamic/Drop", value: 2 },
        ]),
        /twice/,
      );
      bad(edit([], "mapedit/3"), /format: is version 3/);
    },

  "the mod alone over edits of game maps: the outputs hold the stated changes only; an edit that only names a map declares nothing":
    async (game: FakeGame, assert) => {
      await edited(game);
      assert.equal(game.content?.error ?? null, null, String(game.content?.error));
      const c = game.content!;
      const placements = Object.values(c.outputs).filter(
        (o) => typeof o !== "string" && "placements" in o,
      ) as unknown as { target: string; placements: Json[] }[];
      assert.deepEqual(
        placements.map((p) => p.target),
        ["Banc/FakeVillage/FakeVillage_Child_Dynamic.bcett.byml.zs"],
        "one patch: the dynamic file of the map changed; none of the map only named",
      );
      assert.deepEqual(placements[0].placements, [
        { op: "set", hash: "0x1234567890abcdef", path: "Dynamic/Drop__DropActor", value: "Obj_Rupee_Blue" },
        { op: "set", hash: "0x0fedcba987654321", path: "Dynamic/EnableSaveFlag", value: false, type: "bool" },
        {
          op: "add",
          hash: "0x9f3c2a1b4d5e6f70",
          value: {
            Gyaml: "Obj_Pot_A_01",
            Translate: [1, 3, -2],
            Rotate: [0, 0, 0],
            Scale: [1, 1, 1],
            Dynamic: { Drop__DropActor: "Obj_Rupee_Red" },
          },
        },
      ]);
      const all = JSON.stringify(c.outputs);
      assert.ok(!all.includes("FakeField"), "the map only named: nothing of it");
      assert.ok(
        !/"kind":"(actor|map)"/.test(JSON.stringify(c.results)),
        `no actor or map made: ${JSON.stringify(c.results.map((r) => r.kind))}`,
      );
      const logs = game.logs.map((l) => l.text);
      assert.ok(
        logs.includes("maps: chest-drop changes the game's FakeVillage_Child: 0 static, 3 dynamic"),
        logs.join(" | "),
      );
      assert.ok(
        logs.includes("maps: named-only changes the game's FakeField_Adult: 0 static, 0 dynamic"),
        logs.join(" | "),
      );
      assert.deepEqual(
        logs.filter((l) => /fault|rror/.test(l)),
        [],
      );
    },
} satisfies Tests;
