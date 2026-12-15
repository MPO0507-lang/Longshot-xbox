// Walk Check's tests, against the fake game, which has no collision to ask: what the mod does without one. What it draws over
// a real ground is a game run's to show.

import type { FakeGame, Tests } from "longshot/testing";

const press = async (game: FakeGame) => {
  game.input.holdKey("G");
  await game.frames(1);
  game.input.releaseKey("G");
  await game.frames(2);
};

export default {
  "without the game's collision nothing is drawn": {
    fake: true,
    run: async (game, assert) => {
      game.enterMap("test-field");
      game.setPlayer({ position: { x: 0, y: 0, z: 0 } });
      await press(game);
      assert.equal(game.gfx.world.shapes.length, 0);
      if (!game.hasFeature("world.capsuleCast"))
        assert.deepEqual(game.logs.map((l) => l.text), ["walk check: this build asks the game's collision nothing"]);
    },
  },

  "with no Link there is nothing to walk from": {
    fake: true,
    run: async (game, assert) => {
      await press(game);
      assert.equal(game.gfx.world.shapes.length, 0);
      // (the build's own refusal is for a Link who is there: without him nothing is said, so the guard is what stopped it)
      assert.deepEqual(game.logs.map((l) => l.text), []);
    },
  },
} satisfies Tests;
