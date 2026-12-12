// The data API's reader (game/campaign-lib/src/data/read.ts), where the items' review found it wanting: a data
// file that is not JSON is a broken file like any other, said with its name (the parser's own error has none).

import type { FakeGame, Tests } from "longshot/testing";

import * as data from "../vendor/@longshot/campaign-lib@0.1.0/dist/data/read.js";

export default {
  "a data file that is not JSON (a trailing comma) is said with its file": (_game: FakeGame, assert) => {
    let said = "(nothing thrown)";
    try {
      data.parsed("data/items/pearl/item.json", '{ "format": "flame.item/1", }');
    } catch (e) {
      said = e instanceof data.DataError ? e.message : `not a DataError: ${String(e)}`;
    }
    assert.match(said, /^data\/items\/pearl\/item\.json: is not JSON: /);
    assert.deepEqual(data.parsed("x.json", '{ "a": [1, null] }'), { a: [1, null] }, "JSON reads as it is");
  },

  "a campaign with an item file that is not JSON: its start names the file, and no item is made": async (
    game: FakeGame,
    assert,
  ) => {
    game.addMod("test/fixture-not-json");
    await game.start();
    // (the mod's entry reads the same file and fails the same way: the fault is the test's point, not its failure)
    await game.frames(30).catch(() => undefined);
    assert.match(
      String(game.content?.error),
      /items\/broken\/item\.json: is not JSON: /,
      "the content stage says which file",
    );
    assert.deepEqual(Object.keys(game.content?.names ?? {}), [], "nothing made of a broken catalog");
  },
} satisfies Tests;
