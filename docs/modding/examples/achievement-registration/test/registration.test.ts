import type { FakeGame, Tests } from "longshot/testing";

const award = "local/achievement-example:ten-rupees";
const title = "Carry Ten Rupees";
const unlocks = (mod: Pick<FakeGame, "logs">) =>
  mod.logs.filter(({ text }) => text === "Unlocked achievement: " + award).length;
const tick = (game: FakeGame) => game.frames(20, { dt: 0.1 });

async function showExample(game: FakeGame, direction: "previous" | "next"): Promise<void> {
  while (!game.ui.nodes("settings").some(({ text }) => text === title)) {
    const button = game.ui.query({ focusKey: "catalog-" + direction });
    if (!button || button.props?.disabled) throw new Error("The catalog did not show " + title);
    game.ui.activate(button);
    await game.frames(8);
  }
}

export default {
  "adds a catalog entry, displays absolute progress, and earns it once": {
    fake: true,
    run: async (game, assert) => {
      const achievements = game.systemMod("achievements").setSetting("achievements_enabled", true);
      game.ui.host("system/achievements", "settings");
      game.loadSlot(0).enterMap("test-field").setPlayer({ rupees: 4, maxRupees: 99 });
      await tick(game);

      await showExample(game, "next");
      await game.waitFor(() => game.ui.text().includes("4 / 10"), 180);
      assert.equal(unlocks(achievements), 0);

      game.setPlayer({ rupees: 2 });
      await game.waitFor(() => game.ui.text().includes("2 / 10"), 180);

      game.loadSlot(1).setPlayer({ rupees: 9 });
      await tick(game);
      await showExample(game, "next");
      await game.waitFor(() => game.ui.text().includes("9 / 10"), 180);
      assert.equal(unlocks(achievements), 0);

      game.setPlayer({ rupees: 25 });
      await game.waitFor(() => unlocks(achievements) === 1, 180);
      await game.frames(8);
      await showExample(game, "previous");
      await game.waitFor(() => game.ui.text().includes("10 / 10"), 180);

      game.setPlayer({ rupees: 1 });
      await tick(game);
      game.setPlayer({ rupees: 10 });
      await tick(game);
      assert.equal(unlocks(achievements), 1);
      assert.deepEqual(game.logs, []);
    },
  },

  "hides stopped mods' entries and restores their saved unlocks when enabled again": {
    fake: true,
    run: async (game, assert) => {
      const achievements = game.systemMod("achievements").setSetting("achievements_enabled", true).setSetting("notifications", false);
      game.ui.host("system/achievements", "settings");
      game.loadSlot(0).enterMap("test-field").setPlayer({ rupees: 10, maxRupees: 99 });
      await game.waitFor(() => unlocks(achievements) === 1 && game.ui.text().includes(title), 180);

      await game.turnOff();
      await tick(game);
      assert.ok(!game.ui.text().includes(title));
      assert.equal(unlocks(achievements), 1);

      game.setPlayer({ rupees: 0 });
      await game.turnOn();
      await tick(game);
      const text = game.ui.text();
      const exampleIndex = text.indexOf(title);
      assert.ok(exampleIndex > text.indexOf("Unlocked") && exampleIndex < text.indexOf("Locked"),
        "The returned achievement belongs in the Unlocked list");
      assert.equal(unlocks(achievements), 1);
    },
  },

  "does not accept reports until the player turns achievements on": {
    fake: true,
    run: async (game, assert) => {
      const achievements = game.systemMod("achievements");
      game.enterMap("test-field").setPlayer({ rupees: 10, maxRupees: 99 });
      await tick(game);
      assert.equal(unlocks(achievements), 0);
      assert.deepEqual(game.logs, []);

      game.setPlayer({ rupees: 0 });
      achievements.setSetting("achievements_enabled", true);
      await tick(game);
      assert.equal(unlocks(achievements), 0);

      game.setPlayer({ rupees: 10 });
      await tick(game);
      assert.equal(unlocks(achievements), 1);
    },
  },
} satisfies Tests;
