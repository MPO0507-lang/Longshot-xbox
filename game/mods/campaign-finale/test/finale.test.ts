// The finale (game/mods/campaign-finale/docs/finale.md), with the campaign beside it: once the finale's flag is set (Flame of Hope's
// is AltarKindled, its kindling scene's seen flag), the credits roll page by page in the middle of the screen, the game's HUD hidden and Link held
// still, then all given back and CreditsSeen set: once. A load in the middle stops them unseen. The altar, its talk
// and its scene are tested with the campaign (its test/quests.test.ts, game/mods/campaign-scenes, game/mods/campaign-npcs).

import type { AddedFakeMod, FakeGame, Tests } from "longshot/testing";

import type { Json } from "../vendor/@longshot/campaign-lib@0.1.0/dist/data/read.js";
import { pageAt, readFinaleFile, said } from "../vendor/@longshot/campaign-lib@0.1.0/dist/finale/finale.js";
import { FLAGS, inCampaign, started, storedFlags } from "./campaign.ts";

function playthrough(game: FakeGame, flags: { [id: string]: number }): void {
  (game.mod(FLAGS) as AddedFakeMod).seedStorage("save", { flags: { "start.begun": 1, ...flags } }, { slot: 0 });
  game.loadSlot(0);
}

async function until(game: FakeGame, done: () => boolean, frames = 900): Promise<boolean> {
  for (let n = 0; n < frames && !done(); n += 5) await game.frames(5);
  return done();
}

const said_ = (game: FakeGame) => game.logs.map((l) => l.text);
const texts = (game: FakeGame) => game.ui.findAll({ kind: "Text" }).map((n) => String(n.text ?? ""));

export default inCampaign({
  "the credits roll once the altar is kindled: page by page, the game's HUD hidden and Link held, then given back, once":
    async (game: FakeGame, assert) => {
      await game.start();
      await started(game);
      assert.ok(said_(game).includes("finale: flame-altar read, 4 credits pages; started"), said_(game).join(" | "));
      playthrough(game, { AltarLit: 1, AltarKindled: 1 });
      game.input.setPad({ buttons: { a: true } });
      game.enterMap("test-field", { timeOfDay: 9 });
      assert.ok(
        await until(game, () => texts(game).includes("Flame of Hope")),
        `the first page: ${said_(game).join(" | ")}`,
      );
      assert.ok(texts(game).includes("A campaign for Longshot"));
      assert.equal(game.hudHidden, true, "the game's HUD hidden");
      assert.equal(game.input.gameReads.buttons.a, false, "Link held still");
      assert.ok(await until(game, () => texts(game).includes("Made by")), "the next page");
      assert.ok(texts(game).includes("MagicBean"), texts(game).join(" | "));
      assert.ok(!texts(game).some((t) => t.includes("@")), "no address in the credits");
      assert.ok(await until(game, () => texts(game).includes("Thank you for playing"), 1200), "the last page");
      assert.ok(await until(game, () => storedFlags(game).CreditsSeen === 1), "rolled to their end: seen");
      await game.frames(5);
      assert.equal(texts(game).includes("Thank you for playing"), false, "taken away");
      assert.equal(game.hudHidden, false, "the game's HUD back");
      assert.equal(game.input.gameReads.buttons.a, true, "the controller given back");
      await game.frames(300);
      assert.equal(
        said_(game).filter((t) => t.startsWith("finale: the credits roll (")).length,
        1,
        `once: ${said_(game)
          .filter((t) => t.startsWith("finale"))
          .join(" | ")}`,
      );
    },

  "a load in the middle stops them unseen: they roll again": async (game: FakeGame, assert) => {
    await game.start();
    await started(game);
    playthrough(game, { AltarLit: 1, AltarKindled: 1 });
    game.enterMap("test-field", { timeOfDay: 9 });
    assert.ok(await until(game, () => texts(game).includes("Flame of Hope")), "rolling");
    game.setState({ mode: "loading" });
    await game.frames(3);
    assert.ok(said_(game).includes("finale: the credits stopped before their end: they roll again"));
    assert.equal(game.hudHidden, false);
    game.enterMap("test-field", { timeOfDay: 9 });
    assert.ok(
      await until(game, () => said_(game).filter((t) => t.startsWith("finale: the credits roll (")).length === 2),
      "again",
    );
    assert.equal(storedFlags(game).CreditsSeen ?? 0, 0);
  },

  "no credits before the altar is kindled, nor once seen": async (game: FakeGame, assert) => {
    await game.start();
    await started(game);
    playthrough(game, { AltarLit: 1 });
    game.enterMap("test-field", { timeOfDay: 9 });
    await game.frames(240);
    assert.equal(texts(game).includes("Flame of Hope"), false, "lit, the scene not over: none");
    playthrough(game, { AltarKindled: 1, CreditsSeen: 1 });
    game.enterMap("test-field", { timeOfDay: 9 });
    await game.frames(240);
    assert.ok(!said_(game).some((t) => t.startsWith("finale: the credits roll (")), "seen: none");
  },

  "finale: its flags each its own, the credits' pages by the clock, their colours, a text in the menu's language": (
    _game: FakeGame,
    assert,
  ) => {
    const base = {
      format: "flame.finale/2",
      id: "f",
      when: "Ended",
      credits: {
        page: 5,
        seen: "Seen",
        pages: [
          { title: { en: "The Last Fire", fr: "Le Dernier Feu" }, lines: ["a"] },
          { title: "B", lines: ["b"] },
        ],
      },
    };
    const f = readFinaleFile("f.json", base as unknown as Json);
    assert.equal(f.when, ":Ended", "a version 2 file's id: the campaign's flag of that id");
    assert.equal(f.credits.seen, ":Seen");
    assert.equal(f.credits.after, 1, "a second after the flag by default");
    assert.deepEqual([pageAt(f, 0), pageAt(f, 5.1), pageAt(f, 9.9), pageAt(f, 10)], [0, 1, 1, null]);
    assert.equal(said(f.credits.pages[0].title, "fr"), "Le Dernier Feu");
    assert.equal(said(f.credits.pages[0].title, "pt-BR"), "The Last Fire", "English for a language it lacks");
    assert.deepEqual(
      f.credits.style,
      { title: "#ffb347", line: "#ffffff", box: "#000000c8" },
      "no style: the mod's colours",
    );
    const styled = readFinaleFile("f.json", {
      ...base,
      credits: { ...base.credits, style: { title: "#88ccff", box: "#101020" } },
    } as unknown as Json);
    assert.deepEqual(
      styled.credits.style,
      { title: "#88ccff", line: "#ffffff", box: "#101020" },
      "each colour optional",
    );
    assert.throws(
      () =>
        readFinaleFile("x.json", {
          ...base,
          credits: { ...base.credits, style: { title: "orange" } },
        } as unknown as Json),
      /x\.json at credits\.style\.title/,
    );
    assert.throws(
      () => readFinaleFile("x.json", { ...base, credits: { ...base.credits, seen: "Ended" } } as unknown as Json),
      /would never roll/,
    );
    assert.throws(
      () => readFinaleFile("x.json", { ...base, credits: { ...base.credits, pages: [] } } as unknown as Json),
      /pages/,
    );
    assert.throws(
      () => readFinaleFile("x.json", { ...base, when: ":Ended" } as unknown as Json),
      /x\.json at when/,
      "version 2: an id, without the colon",
    );
    assert.throws(
      () => readFinaleFile("x.json", { ...base, map: "m" } as unknown as Json),
      /has no field "map"/,
      "the altar's fields are no longer the format's",
    );
    assert.equal(
      readFinaleFile("f.json", { ...base, format: "finale/2" } as unknown as Json).when,
      ":Ended",
      "with no prefix",
    );
  },

  "finale: a version 1 file reads still: the flag its credits waited for (altar.kindled) is `when`, the altar and its lore left out":
    (_game: FakeGame, assert) => {
      const v1 = {
        format: "flame.finale/1",
        id: "f",
        map: "m",
        "x-note": "mine",
        altar: {
          at: [0, 0, 0],
          lit: "Lit",
          kindled: "Kindled",
          look: { cold: "Obj_A", lit: "Obj_B", grass: "Obj_C", stone: "Tex_D" },
        },
        lore: { title: { en: "The Last Fire", fr: "Le Dernier Feu" }, text: "Once." },
        credits: { after: 1.5, page: 5, seen: "Seen", pages: [{ title: "A", lines: ["a"] }] },
      };
      const v2 = { format: "flame.finale/2", id: "f", when: "Kindled", credits: v1.credits };
      assert.deepEqual(
        readFinaleFile("f.json", v1 as unknown as Json),
        readFinaleFile("f.json", v2 as unknown as Json),
      );
      assert.equal(
        readFinaleFile("f.json", v1 as unknown as Json).when,
        ":Kindled",
        "not its lit flag: the credits rolled after the kindling",
      );
      assert.throws(
        () => readFinaleFile("x.json", { ...v1, credits: { ...v1.credits, seen: "Kindled" } } as unknown as Json),
        /would never roll/,
      );
      assert.throws(
        () => readFinaleFile("x.json", { ...v1, altar: {} } as unknown as Json),
        /x\.json at when/,
        "a version 1 file with no kindled flag",
      );
    },

  "finale/3: `when` the campaign's flag with its colon or one of the game's by name; `seen` the campaign's alone; a version 2 file reads the same":
    (_game: FakeGame, assert) => {
      const credits = { page: 5, seen: ":Seen", pages: [{ title: "A", lines: ["a"] }] };
      const v3 = (o: object) =>
        readFinaleFile("f.json", {
          format: "flame.finale/3",
          id: "f",
          when: ":Ended",
          credits,
          ...o,
        } as unknown as Json);
      assert.deepEqual([v3({}).when, v3({}).credits.seen], [":Ended", ":Seen"]);
      assert.equal(v3({ when: "Event.TestDoorOpen" }).when, "Event.TestDoorOpen", "one of the game's own, by its name");
      assert.throws(
        () => v3({ credits: { ...credits, seen: "Event.TestSeen" } }),
        /f\.json at credits\.seen/,
        "the game's flags are never the finale's to write",
      );
      assert.throws(() => v3({ credits: { ...credits, seen: ":Ended" } }), /would never roll/);
      const v2 = readFinaleFile("f.json", {
        format: "flame.finale/2",
        id: "f",
        when: "Ended",
        credits: { ...credits, seen: "Seen" },
      } as unknown as Json);
      assert.deepEqual(v2, v3({}), "the same finale");
    },
}) satisfies Tests;
