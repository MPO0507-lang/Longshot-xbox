// A character the game placed, taken where it stands (npc/4 `takes`), moved: its placement (`place`), a place of its
// game day (`changes`' `anchor`) and the path its game day walks (`changes`' `rail`), each only where its file states
// it. Over a campaign of the tests' (test/fixture-moved: made-up names and hashes), the mod alone: the outputs hold one
// placement patch of the map's static file with exactly the stated ops, and a path for the rail; the character only
// named declares nothing. The reader's refusals by name; a version-3 file reads the same.

import * as longshot from "longshot";
import type { FakeGame, Tests } from "longshot/testing";
import { fakeOnly } from "./fake.ts";

import { At, type Json } from "../vendor/@longshot/campaign-lib@0.1.0/dist/data/read.js";
import { asks } from "../vendor/@longshot/campaign-lib@0.1.0/dist/npcs/catalog.js";
import { readNpcFile } from "../vendor/@longshot/campaign-lib@0.1.0/dist/npcs/npc.js";
import { takenPlacements } from "../src/declare.ts";
import { absent } from "./absent.ts";

const FILE = "npcs/miller/npc.json";
const TAKES = { actor: "Npc_Test_Miller", map: "TestVillage", placement: "00a1b2c3d4e5f609" };
const taken = (more: object = {}, format = "npc/4"): Json =>
  ({ format, id: "miller", takes: TAKES, age: "adult", ...more }) as unknown as Json;
function refused(v: Json): string {
  try {
    asks(readNpcFile(FILE, v), new At(FILE));
  } catch (e) {
    return String((e as Error).message ?? e);
  }
  return "read";
}
const said = (game: FakeGame) => game.logs.map((l) => l.text);

export default fakeOnly({
  "moved: the outputs hold the stated placement ops alone, in the map's static file; the character only named, nothing":
    async (game: FakeGame, assert) => {
      if (typeof (longshot as { hasMod?: unknown }).hasMod === "function")
        absent(game, "flags", "items", "maps", "minigames", "start", "shops", "quests", "dialogs");
      game.addMod("test/fixture-moved");
      await game.start();
      for (let n = 0; n < 240 && !said(game).includes("npcs: started") && !game.content?.error; n++)
        await game.frames(1);
      assert.equal(game.content?.error ?? null, null, String(game.content?.error));
      const c = game.content!;
      assert.deepEqual(
        c.results.map((r) => r.kind).sort(),
        ["patch", "path"],
        "the miller's rail and his placements; nothing for the baker",
      );
      const patches = Object.values(c.outputs).filter((o) => typeof o !== "string" && "placements" in o) as unknown as {
        target: string;
        placements: Json[];
      }[];
      assert.deepEqual(
        patches.map((p) => p.target),
        ["Banc/TestVillage/TestVillage_Adult_Static.bcett.byml.zs"],
      );
      const railId = JSON.stringify(patches[0].placements).match(/"rail":"(0x[0-9a-f]+)"/)?.[1];
      assert.ok(railId, `the miller follows the new rail: ${JSON.stringify(patches[0].placements)}`);
      assert.deepEqual(
        patches[0].placements,
        [
          { op: "set", hash: "0x00a1b2c3d4e5f609", path: "Translate", value: [10, 0, -4] },
          { op: "set", hash: "0x00a1b2c3d4e5f609", path: "Rotate", value: [0, Math.PI, 0] },
          { op: "set", hash: "0x00000000000000c2", path: "Translate", value: [14, 1, -2] },
          { op: "set", hash: "0x00a1b2c3d4e5f609", rail: railId },
        ],
        "his placement moved and turned, his second place moved (not turned: no face stated), his rail; nothing else",
      );
      const plan = JSON.stringify(c.plan);
      assert.ok(
        !plan.includes("Npc_Test_Baker") && !plan.includes("00a1b2c3d4e5f60a"),
        "the baker: named, nothing declared",
      );
      assert.ok(
        !plan.includes('"schedule"') && !plan.includes("Npc_Test_Miller_Name"),
        "the miller's day and name stay the game's",
      );
      assert.ok(
        said(game).some((l) => /2 of the game's own taken \(0 with a day of ours, 1 with placements changed\)/.test(l)),
        said(game).join(" | "),
      );
      assert.deepEqual(game.faults, []);
    },

  "moved: only what is stated, op by op": (_game: FakeGame, assert) => {
    const ops = (more: object, rail: string | null = null) =>
      takenPlacements(readNpcFile(FILE, taken(more)), rail)?.placements ?? null;
    assert.equal(ops({}), null, "takes alone: no patch");
    assert.deepEqual(
      ops({ place: { go: [1, 2, 3] } }),
      [{ op: "set", hash: "0x00a1b2c3d4e5f609", path: "Translate", value: [1, 2, 3] }],
      "moved, its rotation the game's",
    );
    assert.deepEqual(
      ops({ changes: [{ anchor: "00000000000000C3", go: [0, 0, 0], face: 90 }] }),
      [
        { op: "set", hash: "0x00000000000000c3", path: "Translate", value: [0, 0, 0] },
        { op: "set", hash: "0x00000000000000c3", path: "Rotate", value: [0, Math.PI / 2, 0] },
      ],
      "one place moved and turned; its own placement the game's",
    );
    assert.deepEqual(
      ops(
        {
          changes: [
            {
              rail: [
                [0, 0, 0],
                [4, 0, 0],
              ],
            },
          ],
        },
        "0xabc",
      ),
      [{ op: "set", hash: "0x00a1b2c3d4e5f609", rail: "0xabc" }],
    );
  },

  "moved: refused by name; a version-3 file reads the same": (_game: FakeGame, assert) => {
    for (const [more, why] of [
      [{ place: { face: 90 } }, /at place\.go: wants where/],
      [{ changes: [{ anchor: "00000000000000c2" }] }, /at changes\[0\]\.go: wants where/],
      [{ changes: [{ go: [0, 0, 0] }] }, /at changes\[0\]: wants one of "anchor".*and "rail"/],
      [
        { changes: [{ anchor: "00a1b2c3d4e5f609", go: [0, 0, 0] }] },
        /at changes\[0\]\.anchor: is the character's own placement: "place" moves it/,
      ],
      [
        {
          changes: [
            { anchor: "00000000000000c2", go: [0, 0, 0] },
            { anchor: "0x00000000000000C2", go: [1, 0, 0] },
          ],
        },
        /at changes\[1\]\.anchor: moves 00000000000000c2 again/,
      ],
      [
        {
          changes: [
            {
              rail: [
                [0, 0, 0],
                [1, 0, 0],
              ],
            },
            {
              rail: [
                [0, 0, 0],
                [2, 0, 0],
              ],
            },
          ],
        },
        /at changes\[1\]\.rail: is changes' second rail/,
      ],
      [
        {
          changes: [
            {
              rail: [
                [0, 0, 0],
                [1, 0, 0],
              ],
              closed: true,
            },
          ],
        },
        /at changes\[0\]\.rail/,
      ],
      [
        { changes: [{ at: "12:00", until: "14:00", go: [0, 0, 0] }] },
        /at changes\[0\]\.at: is a span of its day, not yet/,
      ],
      [
        {
          changes: [
            {
              rail: [
                [0, 0, 0],
                [1, 0, 0],
              ],
            },
          ],
          day: [{ go: [0, 0, 0] }],
        },
        /at changes: changes the game's own day .*with a "day" of yours/,
      ],
    ] as const) {
      const r = refused(taken(more));
      assert.ok(why.test(r), `${JSON.stringify(more)}: ${r}`);
    }
    assert.deepEqual(
      readNpcFile(FILE, taken({ name: "Miller" }, "npc/3")),
      readNpcFile(FILE, taken({ name: "Miller" })),
      "version 3 reads as 4",
    );
  },
} satisfies Tests);
