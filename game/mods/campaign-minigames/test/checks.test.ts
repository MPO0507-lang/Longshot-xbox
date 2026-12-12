// What the seeks' reader refuses, each with its file and its place: two hiders found by one flag, and two seeks whose
// ids and hiders spell the same flag names.

import type { FakeGame, Tests } from "longshot/testing";

import { DataError, type Json } from "../vendor/@longshot/campaign-lib@0.1.0/dist/data/read.js";
import {
  type Seek,
  checkFlagNames,
  readSeekFile,
  spotFlag,
} from "../vendor/@longshot/campaign-lib@0.1.0/dist/minigames/seek.js";

const seek = (id: string, hiders: { npc: string; found: string }[]): Seek =>
  readSeekFile(`seeks/${id}/seek.json`, {
    format: "flame.seek/1",
    id,
    name: "S",
    hiders,
    spots: hiders.map((_, i) => ({ map: "yard", at: [i, 0, 0] })),
  } as unknown as Json);

/** What is said of a read, as a data file's fault (its file and place first), or "read". */
function said(read: () => unknown): string {
  try {
    read();
    return "read";
  } catch (e) {
    return e instanceof DataError ? e.message : `not a data fault: ${String(e)}`;
  }
}

export default {
  "each hider of a seek is found by a flag of its own": (_game: FakeGame, assert) => {
    assert.equal(
      said(() =>
        seek("kids", [
          { npc: "rook", found: ":found-rook" },
          { npc: "wisp", found: ":found-wisp" },
        ]),
      ),
      "read",
    );
    assert.match(
      said(() =>
        seek("kids", [
          { npc: "rook", found: ":found" },
          { npc: "wisp", found: ":found" },
        ]),
      ),
      /^seeks\/kids\/seek\.json at hiders\[1\]\.found: ":found" is another hider's too/,
    );
  },

  "two seeks whose ids and hiders spell the same flags are refused, naming both": (_game: FakeGame, assert) => {
    const a = seek("kids", [{ npc: "old-rook", found: ":a" }]);
    const b = seek("kids-old", [{ npc: "rook", found: ":b" }]);
    assert.equal(
      spotFlag("kids", "old-rook"),
      spotFlag("kids-old", "rook"),
      "the same flag: an id's - is written _, as the join is",
    );
    const seen = new Map<string, string>();
    assert.equal(
      said(() => checkFlagNames(a, "seeks/kids/seek.json", seen)),
      "read",
    );
    assert.match(
      said(() => checkFlagNames(b, "seeks/kids-old/seek.json", seen)),
      /^seeks\/kids-old\/seek\.json at hiders\[0\]\.npc: "kids-old" and "rook" make the flag :Spot_kids_old_rook, which is seeks\/kids\/seek\.json \(old-rook\)'s too/,
    );
    assert.equal(
      said(() => checkFlagNames(seek("others", [{ npc: "rook", found: ":c" }]), "seeks/others/seek.json", seen)),
      "read",
      "another seek's own names",
    );
  },
} satisfies Tests;
