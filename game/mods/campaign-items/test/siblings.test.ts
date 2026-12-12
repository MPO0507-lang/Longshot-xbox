// The mod without its siblings (README, "Works alone / with"). It reaches one, the flags: without the flags mod it
// starts, makes and plays its items the same, says once what is off, and an upgrade that waits for a campaign flag
// reads as waiting (nothing keeps the flag); the data that names the flag is read as it is. With the flags mod
// beside it, the same upgrade is ready once the flag is set. Over a small campaign of the tests' own (test/fixture).

import type { AddedFakeMod, FakeGame, Tests } from "longshot/testing";

import { absent, beside, notHere } from "./absent.ts";

const FLAGS = "system/campaign-flags";
const PAGE = "system/campaign-items";

/** The buttons of a mod's debug page that show no words: the kit's Button draws its children, and its `label` is
 *  only its name for the help box, so a Button given a label alone is an empty box. */
const emptyButtons = (game: FakeGame, mod: string): string[] =>
  game.ui
    .findAll({ kind: "Pressable" })
    .filter((b) => b.mod === game.ui.debugPage(mod)!.mod && b.props?.label && !game.ui.text(b).trim())
    .map((b) => String(b.props?.label));

/** The fixture played, Link holding the smith's plain blade and the Giant's Knife, the items' debug page open: its texts. */
async function page(game: FakeGame): Promise<string[]> {
  game.addMod("test/fixture");
  await game.start();
  for (let n = 0; n < 240 && !game.logs.some((l) => /^items: started$/.test(l.text)); n++) await game.frames(1);
  game.enterMap("test-field");
  game.loadSlot(0);
  game.setHeld("Item_Sword_Kokiri", 1);
  game.setHeld("Item_Sword_Giant", 1);
  await game.frames(4);
  game.ui.openDebug(PAGE);
  await game.frames(2);
  for (let n = 0; n < 120 && game.ui.pending; n++) await game.frames(1);
  return game.ui.findAll({ kind: "Text" }).map((n) => String((n as { text?: string }).text ?? ""));
}

export default {
  "without the flags mod (the mod truly alone: its one sibling): it starts with no fault, says so once, makes the items, and an upgrade that waits for a campaign flag says nothing keeps it":
    async (game: FakeGame, assert) => {
      absent(game, "flags");
      const texts = await page(game);
      const logs = game.logs.map((l) => l.text);
      assert.deepEqual(game.faults, []);
      assert.deepEqual(
        logs.filter((l) => /fault|rror/.test(l)),
        [],
        logs.join(" | "),
      );
      assert.equal(game.content?.error ?? null, null, "an item whose upgrade names a campaign flag is read as it is");
      assert.deepEqual(notHere(game), [
        "flags is not here: keeping the campaign's flags (each reads unset, none is set) is off",
      ]);
      assert.ok(logs.includes("items: started"));
      assert.ok(
        texts.some((t) => t === "Next: needs :SmithDone (no flags mod is in this game to keep a campaign flag)"),
        texts.join(" | "),
      );
      assert.ok(
        texts.some((t) => /^Next: needs 1 Item_ClaimCheck/.test(t)),
        `an upgrade that needs no flag is as ever: ${texts.join(" | ")}`,
      );
    },

  "with the flags mod beside it, the same upgrade is ready once its flag is set": async (game: FakeGame, assert) => {
    beside(game, "flags");
    (game.mod(FLAGS) as AddedFakeMod | null)?.seedStorage("save", { flags: { SmithDone: 1 } }, { slot: 0 });
    const texts = await page(game);
    assert.deepEqual(notHere(game), []);
    assert.ok(
      texts.some((t) => t === "Next: forged-blade"),
      texts.join(" | "),
    );
    assert.deepEqual(game.faults, []);
  },

  "every button of the debug page shows its words, not an empty box": async (game: FakeGame, assert) => {
    absent(game, FLAGS);
    await page(game);
    assert.ok(
      game.ui.findAll({ kind: "Pressable" }).some((b) => b.mod === game.ui.debugPage(PAGE)!.mod),
      "its buttons",
    );
    assert.deepEqual(emptyButtons(game, PAGE), [], "every button shows its words");
  },
} satisfies Tests;
