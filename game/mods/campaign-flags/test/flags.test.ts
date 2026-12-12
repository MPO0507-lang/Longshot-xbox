// The flags' tests, on the fake game: the store's rules (plain functions), and what the others hear at a change of
// playthrough. The flags as a system has them (set, read back, kept by a save) are in client.test.ts.

import type { Tests } from "longshot/testing";
import { flagsOf, isName, isValue, storedOf } from "../src/store.ts";

export default {
  "a flag is the campaign's own by its id, a whole number": (_game, assert) => {
    for (const ok of [":SmithDone", ":found-rook", ":Spot_kids_kid-rook", ":Hides_kids_kid-rook_3"])
      assert.ok(isName(ok), ok);
    for (const bad of ["SmithDone", ":", ":1st", ":a b", `:${"x".repeat(65)}`, "Event.Something"])
      assert.ok(!isName(bad), bad);
    assert.ok(isValue(0) && isValue(-1) && isValue(0x7fffffff));
    assert.ok(!isValue(0.5) && !isValue(0x80000000) && !isValue(Number.NaN));
  },

  "the save's flags read back by their ids, a stray entry left out, and kept by id again": (_game, assert) => {
    assert.deepEqual(flagsOf({ ":A": 1, B: 2, ":C": "x", ":D": 1.5 }), { ":A": 1, ":B": 2 });
    assert.deepEqual(storedOf({ ":A": 1, ":wins.ember-pool-dive": 2 }), { A: 1, "wins.ember-pool-dive": 2 });
    assert.deepEqual(flagsOf(null), {});
    assert.deepEqual(flagsOf([1]), {});
  },

  "starts with nothing but storage, and says each change of playthrough to the others": async (game, assert) => {
    const ear = game.fakeMod("local/ear").on("system/campaign-flags:reset", () => {});
    game.seedStorage("save", { flags: { KidsFound: 1 } }, { slot: 0 });
    await game.start();
    game.loadSlot(0);
    await game.frames(2);
    assert.deepEqual(game.faults, []);
    assert.deepEqual(ear.heard.at(-1)?.data, { flags: { ":KidsFound": 1 } });
  },
} satisfies Tests;
