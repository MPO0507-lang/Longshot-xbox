// The campaign's edits of the game's maps (data/mapedits, docs/mapedit.md): read, and made Longshot placement patches
// of the right files, a layer each. Made-up map and hashes (test/model/mapedit).

import type { Tests } from "longshot/testing";

import type { Json } from "@longshot/campaign-lib/data/read";
import { mapFolder, patchesOf, readMapEditFile } from "../vendor/@longshot/campaign-lib@0.1.0/dist/maps/mapedit.js";
import model from "./model/mapedit/fake-village.json" with { type: "json" };
import { declareMapEdits } from "../src/mapedits.ts";

const FILE = "data/mapedits/fake-village/mapedit.json";

export default {
  "a game map's edit reads, and each layer is a placement patch of that layer's file, its notes left out": async (_game, assert) => {
    const e = readMapEditFile(FILE, model as unknown as Json);
    assert.equal(e.map, "FakeVillage_Adult_Alternative");
    assert.equal(mapFolder(e.map), "FakeVillage");
    const p = patchesOf(e);
    assert.deepEqual(p.map((x) => x.target), [
      "Banc/FakeVillage/FakeVillage_Adult_Alternative_Static.bcett.byml.zs",
      "Banc/FakeVillage/FakeVillage_Adult_Alternative_Dynamic.bcett.byml.zs",
    ]);
    assert.deepEqual(p[1].placements.map((o) => o.op), ["remove", "set", "set", "add"]);
    assert.ok(!JSON.stringify(p).includes("x-name"), "the notes are no op's");
    const add = p[1].placements[3] as { value: { Gyaml: string; Scale: readonly number[] } };
    assert.equal(add.value.Gyaml, "Animal_Cucco");
  },

  "an edit with no change of a layer makes no patch of it; a wrong op names where": async (_game, assert) => {
    const e = readMapEditFile(FILE, { format: "flame.mapedit/1", id: "fake-village", map: "FakeVillage_Child", dynamic: [] });
    assert.deepEqual(patchesOf(e), []);
    const bad = (v: Json, want: RegExp) => assert.throws(() => readMapEditFile(FILE, v), want);
    bad({ format: "flame.mapedit/1", id: "fake-village", map: "FakeVillage_Child", dynamic: [{ op: "set", hash: "0x1", path: "Links", value: [] }] }, /dynamic\[0\]\.path/);
    bad({ format: "flame.mapedit/1", id: "fake-village", map: "FakeVillage_Child", dynamic: [{ op: "remove", hash: "12" }] }, /dynamic\[0\]\.hash/);
    bad({ format: "flame.mapedit/1", id: "fake-village", map: "FakeVillage_Child", dynamic: [{ op: "remove", hash: "0x1" }, { op: "remove", hash: "0x1" }] }, /twice/);
    bad({ format: "flame.mapedit/1", id: "other", map: "FakeVillage_Child" }, /folder/);
  },

  "an edit with as is a map of the campaign's own made of the game map, its changes patches of the copy's files": async (_game, assert) => {
    const e = readMapEditFile(FILE, { ...(model as unknown as { [k: string]: Json }), as: "OldVillage" } as Json);
    assert.equal(e.as, "OldVillage");
    const p = patchesOf(e, "Mab12cd_OldVillage");
    assert.deepEqual(p.map((x) => x.target), [
      "Banc/Mab12cd/Mab12cd_OldVillage_Static.bcett.byml.zs",
      "Banc/Mab12cd/Mab12cd_OldVillage_Dynamic.bcett.byml.zs",
    ]);
    assert.deepEqual(p[1].placements, patchesOf(e)[1].placements, "the same ops, by the game map's hashes");
    const made: Json[] = [];
    const put: string[] = [];
    const n = declareMapEdits([e], ((d: Json) => (made.push(d), "Mab12cd_OldVillage")) as never, ((q: { target: string }) => void put.push(q.target)) as never);
    assert.deepEqual(made, [{ id: "OldVillage", from: "FakeVillage_Adult_Alternative" }]);
    assert.equal(n, 2);
    assert.deepEqual(put, p.map((x) => x.target));
    // (a copy with no change: the map made, no patch)
    const bare = readMapEditFile(FILE, { format: "flame.mapedit/1", id: "fake-village", map: "FakeVillage_Child", as: "Plain" });
    assert.equal(declareMapEdits([bare], (() => "Mab12cd_Plain") as never, (() => assert.fail("no patch")) as never), 0);
    assert.throws(() => readMapEditFile(FILE, { format: "flame.mapedit/1", id: "fake-village", map: "FakeVillage_Child", as: "old-village" }), /at as: "old-village" is not of the form/);
    // (a Longshot whose content.map makes no copy of a game map: said for the edit, not as a map lacking its base)
    assert.throws(() => declareMapEdits([e], (() => {
      throw new Error("map: base is required");
    }) as never, (() => undefined) as never), /data\/mapedits\/fake-village: "as": "OldVillage" asks for a copy of the game's FakeVillage_Adult_Alternative, which this Longshot did not make \(content\.map's from: Error: map: base is required\)/);
  },
} satisfies Tests;
