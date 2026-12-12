// The mod with a small campaign of its own (test/fixture: a manifest and one asset of each structure it reads), so
// its tests show it reads and plays a campaign's data when it is tested alone, out of Flame of Hope. The full suite
// runs inside the campaign (campaign.ts).

import type { FakeGame, Tests } from "longshot/testing";

export default {
  "with a small campaign of its own, it reads that campaign's data and starts": async (game: FakeGame, assert) => {
    game.addMod("test/fixture");
    // (the fixture's minigame is played in a map of its campaign's: the maps mod stood in, it laid no map)
    game.fakeMod("system/campaign-maps", { exports: { laid: () => null, music: () => false } });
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
      logs.some((l) => /^minigames: started$/.test(l)),
      logs.join(" | "),
    );
  },

  "with no host's talk to tell it (no dialogs submod), a win's prize is given at once": async (
    game: FakeGame,
    assert,
  ) => {
    game.addMod("test/fixture");
    // (the fixture's minigame is played in a map of its campaign's: the maps mod stood in, it laid no map)
    game.fakeMod("system/campaign-maps", { exports: { laid: () => null, music: () => false } });
    await game.start();
    for (let n = 0; n < 240 && !game.logs.some((l) => /started$/.test(l.text)); n++) await game.frames(1);
    game.loadSlot(0);
    game.enterMap("test-pool");
    game.setPlayer({ rupees: 50, maxRupees: 99, position: { x: 100, y: 0, z: 100 } });
    await game.frames(2);
    game.ui.openDebug(game.manifest.id);
    for (let n = 0; n < 120 && !game.ui.findAll({ kind: "Pressable", label: "Start ember-pool-dive" }).length; n++)
      await game.frames(1);
    game.ui.activate(game.ui.find({ kind: "Pressable", label: "Start ember-pool-dive" }));
    game.ui.closeDebug();
    await game.frames(2 * 60 + 5);
    for (const t of game.spawned.live.filter((l) => /^Obj_Rupee_/.test(l.type)).map((l) => l.testKey))
      game.removeActor(t);
    await game.frames(3);
    assert.equal(
      game.player()?.rupees,
      60,
      `the fee paid, the prize's 20 rupees given by the round: ${JSON.stringify(game.player())}`,
    );
    assert.equal(game.events.length, 0, "no talk asked for");
  },
} satisfies Tests;
