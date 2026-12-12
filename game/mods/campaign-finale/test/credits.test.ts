// The credits with a small campaign of the tests' (test/fixture) and a stand-in for the flags mod, so they are played
// with the mod's folder out of Flame of Hope too: rolled from the debug page, and what is kept at their end.

import type { FakeGame, Tests } from "longshot/testing";

const FLAGS = "system/campaign-flags";

/** The finale over the fixture campaign, in play in a map, the flags mod stood in by `flags` (what it keeps). */
async function playing(game: FakeGame, flags: { [name: string]: number }, fixture = "test/fixture"): Promise<void> {
  game.addMod(fixture);
  const mod = game.fakeMod(FLAGS, {
    exports: { all: () => ({ ...flags }), set: (name: string, value: number) => ((flags[name] = value), true) },
  });
  await game.start();
  for (let n = 0; n < 240 && !game.logs.some((l) => /started$/.test(l.text)); n++) await game.frames(1);
  game.enterMap("Field", { timeOfDay: 9 });
  // (a playthrough in play: the flags mod tells its flags, as it does at each change of playthrough)
  mod.emit("reset", { flags: { ...flags } });
  await game.frames(5);
}

const said = (game: FakeGame) => game.logs.map((l) => l.text);

/** The buttons of a mod's debug page that show no words: the kit's Button draws its children, and its `label` is
 *  only its name for the help box, so a Button given a label alone is an empty box. */
const emptyButtons = (game: FakeGame, mod: string): string[] =>
  game.ui
    .findAll({ kind: "Pressable" })
    .filter((b) => b.mod === game.ui.debugPage(mod)!.mod && b.props?.label && !game.ui.text(b).trim())
    .map((b) => String(b.props?.label));

async function rollFromThePage(game: FakeGame): Promise<void> {
  game.ui.openDebug();
  await game.frames(5);
  game.ui.activate(game.ui.find({ kind: "Pressable", label: "Roll the credits" }));
  for (let n = 0; n < 1800 && !said(game).some((l) => l.startsWith("finale: the credits rolled")); n += 10)
    await game.frames(10);
}

export default {
  "rolled from the debug page before the finale's flag is set, the credits are not marked seen: they still roll after the kindling":
    async (game: FakeGame, assert) => {
      const kept: { [name: string]: number } = {};
      await playing(game, kept);
      await rollFromThePage(game);
      assert.ok(
        said(game).some((l) => l.startsWith("finale: the credits roll (")),
        said(game).join(" | "),
      );
      assert.ok(
        said(game).some((l) => l.startsWith("finale: the credits rolled")),
        said(game).join(" | "),
      );
      assert.deepEqual(kept, {}, "a look at the pages: nothing of the playthrough changed");
      assert.equal(game.hudHidden, false, "the game's HUD back");
    },

  "once the finale's flag is set they roll by themselves, and are kept as seen by the flags mod": async (
    game: FakeGame,
    assert,
  ) => {
    const kept: { [name: string]: number } = { ":AltarKindled": 1 };
    await playing(game, kept);
    for (let n = 0; n < 1800 && !said(game).some((l) => l.startsWith("finale: the credits rolled")); n += 10)
      await game.frames(10);
    assert.equal(kept[":CreditsSeen"], 1);
    assert.ok(said(game).includes("finale: the credits rolled, CreditsSeen set"), said(game).join(" | "));
    await game.frames(300);
    assert.equal(said(game).filter((l) => l.startsWith("finale: the credits roll (")).length, 1, "once");
  },

  "an ending on one of the game's own flags: they roll once the game's story sets it, kept seen by the campaign's flag; the game's flag only read":
    async (game: FakeGame, assert) => {
      game.setFlag("Event.TestDoorOpen", 0, { kind: "bool" });
      const kept: { [name: string]: number } = {};
      await playing(game, kept, "test/fixture-game");
      await game.frames(120);
      assert.ok(!said(game).some((l) => l.startsWith("finale: the credits roll (")), "the game's door shut: none");
      game.setFlag("Event.TestDoorOpen", 1, { kind: "bool" });
      for (let n = 0; n < 900 && !said(game).some((l) => l.startsWith("finale: the credits rolled")); n += 10)
        await game.frames(10);
      assert.ok(said(game).includes("finale: the credits rolled, ThanksSeen set"), said(game).join(" | "));
      assert.deepEqual(kept, { ":ThanksSeen": 1 }, "the campaign's seen flag alone kept");
      assert.deepEqual(
        game.writes.filter((w) => w.call === "game.flags.set"),
        [],
        "nothing of the game's written",
      );
      assert.equal(game.flag("Event.TestDoorOpen"), 1);
      await game.frames(300);
      assert.equal(said(game).filter((l) => l.startsWith("finale: the credits roll (")).length, 1, "once");
    },

  "every button of the debug page shows its words, not an empty box": async (game: FakeGame, assert) => {
    await playing(game, {});
    game.ui.openDebug();
    await game.frames(5);
    assert.ok(game.ui.findAll({ kind: "Pressable", label: "Roll the credits" }).length, "its button");
    assert.deepEqual(emptyButtons(game, game.manifest.id), [], "every button shows its words");
  },
} satisfies Tests;
