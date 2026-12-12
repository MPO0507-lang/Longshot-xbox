// The mod without its one sibling, the flags mod (optional: game/campaign-lib/docs/data.md, "Living without a
// sibling"), over the tests' small campaign: it starts, says once what is off, and the credits roll from the debug
// page only (no flag is ever set: nothing rolls them, nothing is kept). That is also the mod truly alone: it reaches
// no other. On a Longshot from before `hasMod` every sibling is taken as there: the test skips itself.

import type { FakeGame, Tests } from "longshot/testing";

import { absent } from "./absent.ts";

const said = (game: FakeGame) => game.logs.map((l) => l.text);

export default {
  "with no flags mod (truly alone): it starts with no fault, the credits never roll by themselves, and roll from the debug page, nothing kept":
    async (game: FakeGame, assert) => {
      absent(game, "flags");
      game.addMod("test/fixture");
      await game.start();
      for (let n = 0; n < 240 && !said(game).some((l) => /started$/.test(l)); n++) await game.frames(1);
      game.enterMap("Field", { timeOfDay: 9 });
      await game.frames(600);
      assert.equal(
        said(game).filter((l) => l.startsWith("finale: the credits roll (")).length,
        0,
        "no flag is ever set: nothing rolls them",
      );
      assert.deepEqual(
        said(game).filter((l) => /is not here/.test(l)),
        ["flags is not here: keeping the campaign's flags (each reads unset, none is set) is off"],
      );
      assert.deepEqual(
        said(game).filter((l) => /no flags mod keeps/.test(l)),
        ["finale: no flags mod keeps AltarKindled: the credits roll from the debug page only"],
      );
      game.ui.openDebug();
      await game.frames(5);
      game.ui.activate(game.ui.find({ kind: "Pressable", label: "Roll the credits" }));
      for (let n = 0; n < 1800 && !said(game).some((l) => l.startsWith("finale: the credits rolled")); n += 10)
        await game.frames(10);
      assert.ok(
        said(game).includes("finale: the credits rolled (AltarKindled not set: CreditsSeen left)"),
        said(game).join(" | "),
      );
      assert.equal(game.hudHidden, false, "the game's HUD back");
      assert.deepEqual(
        said(game).filter((l) => /does not answer|fault|rror/.test(l)),
        [],
      );
      assert.deepEqual(game.faults, []);
    },
} satisfies Tests;
