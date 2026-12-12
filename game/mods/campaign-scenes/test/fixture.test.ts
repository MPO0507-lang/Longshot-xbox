// The mod with a small campaign of its own (test/fixture: a manifest and one asset of each structure it reads), so
// its tests show it reads and plays a campaign's data when it is tested alone, out of Flame of Hope. The full suite
// runs inside the campaign (campaign.ts).

import type { FakeGame, Tests } from "longshot/testing";

export default {
  "with a small campaign of its own, it reads that campaign's data and starts": async (game: FakeGame, assert) => {
    // (the fixture's scene plays in a map of its campaign's, which asks for the maps mod: stood in, it laid no map)
    game.fakeMod("system/campaign-maps", { exports: { laid: () => null, music: () => false } });
    game.addMod("test/fixture");
    await game.start();
    for (let n = 0; n < 240 && !game.logs.some((l) => /started$/.test(l.text)); n++) await game.frames(1);
    const logs = game.logs.map((l) => l.text);
    assert.deepEqual(
      logs.filter((l) => /fault|rror|no campaign/.test(l)),
      [],
      logs.join(" | "),
    );
    assert.equal(
      game.content?.error ?? null,
      null,
      `its content module read the fixture's data: ${game.content?.error}`,
    );
    assert.ok(
      logs.some((l) => /^scenes: 1 read; started$/.test(l)),
      logs.join(" | "),
    );
  },
} satisfies Tests;
