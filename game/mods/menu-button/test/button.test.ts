// The pause menu button's test, on the fake game (Longshot.exe mod test game/mods/menu-button): the mod starts without
// a fault, and its text stays in the game's language. The button on the page and its press are the game side's
// (game_core::pause_buttons' tests).

import type { Tests } from "longshot/testing";
import { pauseMenu } from "longshot/game";

export default {
  "the mod starts": async (game, assert) => {
    await game.frames(2);
    assert.equal(typeof pauseMenu.addButton, "function");
  },
  // (it sits among the game's own buttons, drawn with the game's font: the Menu language is not its language)
  "the button is in the game's language, whatever the menu's": async (game, assert) => {
    await game.frames(2);
    assert.deepEqual(game.menu.pauseButtons, ["Longshot Options"]);
    for (const menu of ["it", "ko", "ru"]) {
      game.menu.setLang(menu);
      await game.frames(2);
      assert.deepEqual(game.menu.pauseButtons, ["Longshot Options"], `with the menu in ${menu}`);
    }
  },
} satisfies Tests;
