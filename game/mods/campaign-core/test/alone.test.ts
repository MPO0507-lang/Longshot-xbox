// The core with no other system mod in the game: every cross-check is off, said once each, and nothing faults.

import type { FakeGame, Tests } from "longshot/testing";

const SYSTEMS = [
  "battles",
  "cinematics",
  "dialogs",
  "finale",
  "flags",
  "hud",
  "items",
  "maps",
  "minigames",
  "npcs",
  "pickups",
  "quest-log",
  "quests",
  "scenes",
  "shops",
  "start",
];

export default {
  "the core with no other system in the game: each cross-check is said off once, no fault": async (
    game: FakeGame,
    assert,
  ) => {
    for (const n of SYSTEMS) game.systemMod(`campaign-${n}`, { absent: true });
    await game.start();
    for (let n = 0; n < 600 && !game.logs.some((l) => l.text === "campaign: every system started"); n++)
      await game.frames(1);
    const said = game.logs.map((l) => l.text);
    assert.ok(said.includes("campaign: every system started"), said.join(" | "));
    for (const system of ["items", "shops", "minigames", "npcs", "quests", "maps", "scenes"]) {
      assert.equal(
        said.filter((l) => l.startsWith(`${system} is not here: the cross-check of `)).length,
        1,
        `${system}: ${said.join(" | ")}`,
      );
    }
    assert.deepEqual(
      said.filter((l) => /fault|rror/.test(l)),
      [],
    );
    assert.deepEqual(game.faults, []);
  },
} satisfies Tests;
