// A campaign that holds maps and nothing else (test/fixture-maps-only: no data/pickups, no data/shops, no data/start):
// the maps read the structures laid in them (the pickups, the shelf shops) and the start, and a structure the campaign
// does not have is none of it. The shared reader's list (game/campaign-lib/src/data/files.ts) says so for every
// system: a folder that is not there lists nothing.

import type { FakeGame, Tests } from "longshot/testing";

export default {
  "a campaign with maps and no other structure: its map is read and made, and the maps start": async (
    game: FakeGame,
    assert,
  ) => {
    game.addMod("test/fixture-maps-only");
    await game.start();
    for (let n = 0; n < 240 && !game.logs.some((l) => /started$/.test(l.text)); n++) await game.frames(1);
    const logs = game.logs.map((l) => l.text);
    assert.equal(
      game.content?.error ?? null,
      null,
      `its content module ran with no pickups, shops or start folder: ${game.content?.error}`,
    );
    assert.deepEqual(
      logs.filter((l) => /fault|rror|no campaign|not read/.test(l)),
      [],
      logs.join(" | "),
    );
    assert.ok(logs.includes("maps: 1 maps read, 1 made; 0 pickups, 0 shelves laid"), logs.join(" | "));
    assert.ok(logs.includes("maps: started"), logs.join(" | "));
  },
} satisfies Tests;
