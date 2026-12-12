// The debug page "Maps" as the player sees it, over the mod's small campaign (test/fixture): its buttons show their
// words. (Its closing is the game's: the fake game's host closes a debug page by game.ui.closeDebug() alone, not by
// the player's Back or close box, so a test here could not tell a page that closes from one that does not.)

import type { FakeGame, Tests } from "longshot/testing";

/** The page opened, the maps read and started, and every component of it drawn. */
async function openPage(game: FakeGame): Promise<void> {
  game.addMod("test/fixture");
  await game.start();
  for (let n = 0; n < 240 && !game.logs.some((l) => /^maps: started$/.test(l.text)); n++) await game.frames(1);
  game.ui.openDebug(game.manifest.id);
  await game.frames(1);
  for (let n = 0; n < 240 && (game.ui.pending || !game.ui.findAll({ kind: "Pressable" }).length); n++) {
    await game.frames(1);
  }
}

export default {
  "every button of the debug page shows its words, not an empty box": async (game: FakeGame, assert) => {
    await openPage(game);
    const buttons = game.ui.findAll({ kind: "Pressable" });
    assert.ok(
      buttons.some((b) => b.props?.label === "Teleport: Arrival"),
      `a Teleport button for the fixture's arrival: ${JSON.stringify(buttons.map((b) => b.props?.label))}`,
    );
    for (const b of buttons) {
      // (the kit's Button draws its children; its `label` is only its name for the help box)
      assert.equal(game.ui.text(b), b.props?.label, `the button named ${String(b.props?.label)} shows its name`);
    }
  },
} satisfies Tests;
