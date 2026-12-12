// The siblings' helper (game/campaign-lib/src/data/siblings.ts, reach.ts), which every system mod asks before it
// reaches another, and a system with no HUD mod in the game. Tested here because this mod reads no campaign's data:
// the game holds this mod and what the test adds, nothing else. (The flags' own client with no flags mod is tested
// from the HUD mod, where the flags mod is not the tested one: game/mods/campaign-hud/test/siblings.test.ts.)

import * as longshot from "longshot";
import type { FakeGame, Tests } from "longshot/testing";

import { MODS } from "../vendor/@longshot/campaign-lib@0.1.0/dist/data/mods.js";
import { reach } from "../vendor/@longshot/campaign-lib@0.1.0/dist/data/reach.js";
import { At, DataError } from "../vendor/@longshot/campaign-lib@0.1.0/dist/data/read.js";
import { inGame, missing, nameOf, there, wants } from "../vendor/@longshot/campaign-lib@0.1.0/dist/data/siblings.js";

import { absent } from "./absent.ts";

function refused(read: () => unknown): string {
  try {
    read();
  } catch (e) {
    return e instanceof DataError ? e.message : `not a DataError: ${String(e)}`;
  }
  return "read";
}

/** A mod of the HUD's tests (it says lines through the shared client) beside this one; skipped where this mod's
 *  folder is alone. */
function teller(game: FakeGame) {
  try {
    return game.addMod("../campaign-hud/test/teller");
  } catch (e) {
    if (/No such file|no mod\.toml/.test(String(e)))
      game.skip("needs the HUD mod's folder beside this one (its test/teller)");
    throw e;
  }
}

export default {
  "a sibling that is not in the game: its feature is off, its exports null, data that asks for it refused by name; one that is there is told so":
    async (game: FakeGame, assert) => {
      // (a Longshot from before hasMod cannot say which mods are in the game: every sibling is taken as there)
      if (typeof (longshot as { hasMod?: unknown }).hasMod !== "function") {
        assert.equal(inGame(MODS.shops), true);
        return game.skip("this Longshot has no hasMod: every sibling is taken as there");
      }
      absent(game, "shops", "items");
      await game.start();
      await game.frames(2);
      assert.equal(nameOf(MODS.shops), "shops");
      assert.equal(nameOf("someone/else"), "someone/else");
      assert.equal(inGame(MODS.flags), true, "this mod itself");
      assert.equal(inGame(MODS.shops), false);
      assert.equal(there(MODS.flags, "keeping flags"), true);
      assert.equal(there(MODS.shops, "laying a shelf"), false);
      assert.equal(await reach(MODS.shops, "laying a shelf"), null);
      // (its line, "shops is not here: laying a shelf is off", once a feature, is in the asking mod's log: the test
      // below reads one, and each mod's own test/siblings.test.ts)
      const at = new At("data/npcs/smith/npc.json").field("sells");
      wants(at, MODS.flags, "a flag kept");
      assert.equal(
        refused(() => wants(at, MODS.shops, "a keeper's sale")),
        `data/npcs/smith/npc.json at sells: asks for a keeper's sale: the shops mod (${MODS.shops}) is not in this game`,
      );
      assert.equal(
        missing(MODS.items, 'the tier "ember-blade-1"'),
        `asks for the tier "ember-blade-1": the items mod (${MODS.items}) is not in this game`,
      );
      assert.deepEqual(game.faults, []);
    },

  "with no HUD mod in the game a system's lines are not shown and never sent, said once; nothing else changes": async (
    game: FakeGame,
    assert,
  ) => {
    absent(game, "hud");
    // (a system that says two lines and changes them, the HUD's test/teller, and no HUD mod)
    const mod = teller(game);
    await game.start();
    await game.frames(60);
    assert.deepEqual(
      mod.logs.map((l) => l.text),
      ["hud is not here: its lines over the game is off"],
      "once, for four lines said",
    );
    assert.deepEqual(mod.faults, []);
    assert.deepEqual(
      game.ui.findAll({ kind: "Text" }).map((n) => String(n.text ?? "")),
      [],
      "nothing drawn",
    );
  },
} satisfies Tests;
