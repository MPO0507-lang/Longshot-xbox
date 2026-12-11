// The data reader's top of a file (the package's data/read.ts `readFile`, every structure's): a data file may name
// its JSON Schema for an editor (`"$schema"`, as each structure's schema allows at its top), which no structure
// reads; any other key the structure has not is still refused, and so is `$schema` deeper in the file. Game-free.

import type { FakeGame, Tests } from "longshot/testing";

import type { Json } from "../vendor/@longshot/campaign-lib@0.1.0/dist/data/read.js";
import { readNpcFile } from "../vendor/@longshot/campaign-lib@0.1.0/dist/npcs/npc.js";

const npc = (more: { [key: string]: unknown } = {}, action: { [key: string]: unknown } = {}): Json =>
  ({
    format: "flame.npc/2",
    id: "x",
    name: "X",
    look: "Npc_Test",
    age: "child",
    day: [{ map: "TestVillage", go: [0, 0, 0], ...action }],
    ...more,
  }) as unknown as Json;

export default {
  "data: a file may name its JSON Schema at its top; the structure reads as without it": (_game: FakeGame, assert) => {
    const plain = readNpcFile("npcs/x/npc.json", npc());
    assert.deepEqual(
      readNpcFile("npcs/x/npc.json", npc({ $schema: "../../../mods/npcs/schemas/npc.schema.json" })),
      plain,
    );
    // (an older version's file too: its migration never sees the key)
    assert.equal(
      readNpcFile("npcs/x/npc.json", {
        ...(npc({ $schema: "npc.schema.json" }) as object),
        format: "flame.npc/1",
      } as Json).id,
      "x",
    );
    assert.throws(() => readNpcFile("npcs/x/npc.json", npc({ $schema: 3 })), /\$schema.*text/, "its address is a text");
  },
  "data: another key the structure has not is still refused, and $schema deeper in the file": (
    _game: FakeGame,
    assert,
  ) => {
    assert.throws(() => readNpcFile("npcs/x/npc.json", npc({ schema: "npc.schema.json" })), /no field "schema"/);
    assert.throws(() => readNpcFile("npcs/x/npc.json", npc({ $id: "x" })), /no field "\$id"/);
    assert.throws(
      () => readNpcFile("npcs/x/npc.json", npc({}, { $schema: "npc.schema.json" })),
      /no field "\$schema"/,
      "an action's: not the file's top",
    );
    // (a note of the maker's own is still any key beginning x-)
    assert.equal(readNpcFile("npcs/x/npc.json", npc({ "x-note": "kept out of the read" })).id, "x");
  },
  "data: a day's action out of order, or naming an action above, is said at its own place in the file, a hiding above it":
    (_game: FakeGame, assert) => {
      const go = (at: string, more: { [key: string]: unknown } = {}) => ({
        map: "TestVillage",
        go: [0, 0, 0],
        at,
        ...more,
      });
      const day = (...actions: unknown[]) => npc({ day: actions });
      assert.throws(
        () => readNpcFile("npcs/x/npc.json", day({ hide: "tag" }, go("8:00"), go("6:00"))),
        /at day\[2\]\.at: comes before the action above it/,
      );
      assert.throws(
        () => readNpcFile("npcs/x/npc.json", day(go("6:00", { id: "a" }), { hide: "tag" }, go("8:00", { id: "a" }))),
        /at day\[2\]\.id: "a" names an action above already/,
      );
      // (no hiding: the places as before)
      assert.throws(
        () => readNpcFile("npcs/x/npc.json", day(go("8:00"), go("6:00"))),
        /at day\[1\]\.at: comes before the action above it/,
      );
    },
} satisfies Tests;
