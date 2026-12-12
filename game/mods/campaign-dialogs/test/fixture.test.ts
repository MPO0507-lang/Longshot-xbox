// The mod with a small campaign of its own (test/fixture: a manifest and one asset of each structure it reads), so
// its tests show it reads and plays a campaign's data when it is tested alone, out of Flame of Hope. The full suite
// runs inside the campaign (campaign.ts).

import type { FakeGame, Tests } from "longshot/testing";

/** The buttons of a mod's debug page that show no words: the kit's Button draws its children, and its `label` is
 *  only its name for the help box, so a Button given a label alone is an empty box. */
const emptyButtons = (game: FakeGame, mod: string): string[] =>
  game.ui
    .findAll({ kind: "Pressable" })
    .filter((b) => b.mod === game.ui.debugPage(mod)!.mod && b.props?.label && !game.ui.text(b).trim())
    .map((b) => String(b.props?.label));

/** The mod over test/fixture, the siblings its data asks for stood in, started. */
async function start(game: FakeGame): Promise<void> {
  // (the fixture's shop is a shelf, which asks for the maps mod: a stand-in says it is in the game)
  game.fakeMod("system/campaign-maps", { exports: { laid: () => null } });
  // (and its diver hides in a seek, which asks for the minigames mod)
  game.fakeMod("system/campaign-minigames", { exports: {} });
  // (and its quest's step is done with an NPC, which asks for the NPCs mod)
  game.fakeMod("system/campaign-npcs", { exports: {} });
  // (and its dialog does a quest's step and names items, which ask for the quests and items mods)
  game.fakeMod("system/campaign-quests", { exports: {} });
  game.fakeMod("system/campaign-items", { exports: {} });
  game.fakeMod("system/campaign-shops", { exports: {} });
  game.addMod("test/fixture");
  await game.start();
  for (let n = 0; n < 240 && !game.logs.some((l) => /started$/.test(l.text)); n++) await game.frames(1);
}

export default {
  "with a small campaign of its own, it reads that campaign's data and starts": {
    fake: true,
    run: async (game: FakeGame, assert) => {
      await start(game);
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
        logs.some((l) => /^dialogs: \d+ dialogs; started$/.test(l)),
        logs.join(" | "),
      );
    },
  },
  "its debug page speaks the menu's language: its texts are the mod's strings (strings/<lang>.json)": {
    fake: true,
    run: async (game: FakeGame, assert) => {
      game.menu.setLang("fr");
      await start(game);
      game.ui.openDebug(game.manifest.id);
      await game.frames(5);
      assert.equal(game.ui.debugPage(game.manifest.id)?.title, "Dialogues", "its title");
      const labels = game.ui.findAll({ kind: "Pressable" }).map((p) => String(p.props?.label));
      assert.ok(labels.includes("Parler à diver"), labels.join(" | "));
      assert.ok(
        game.ui.findAll({ kind: "Text" }).some((t) => t.text === "Discussions"),
        "its section",
      );
    },
  },

  "every button of the debug page shows its words, not an empty box": {
    fake: true,
    run: async (game: FakeGame, assert) => {
      await start(game);
      game.ui.openDebug(game.manifest.id);
      await game.frames(5);
      assert.ok(game.ui.findAll({ kind: "Pressable", label: "Talk to diver" }).length, "its Talk button");
      assert.deepEqual(emptyButtons(game, game.manifest.id), [], "every button shows its words");
    },
  },
} satisfies Tests;
