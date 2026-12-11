// Played with no campaign (installed on its own, its anchored data folder resolving to nothing): it starts, says so
// once and reads nothing, with no fault (the lib's data/files.ts). The fake game has no campaign unless a test adds one.

import type { FakeGame, Tests } from "longshot/testing";

export default {
  "played with no campaign: it starts, reads nothing and says so": async (game: FakeGame, assert) => {
    await game.start();
    await game.frames(120);
    const logs = game.logs.map((l) => l.text);
    assert.deepEqual(
      logs.filter((l) => /fault|rror/.test(l)),
      [],
    );
    assert.ok(logs.includes("no campaign: this mod has no data to read, and does nothing"), logs.join(" | "));
  },
} satisfies Tests;
