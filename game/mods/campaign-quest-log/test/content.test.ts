// The quest log's name is the played campaign's: with no campaign nothing of the game's is renamed; with a campaign
// (the fixture, then Flame of Hope beside the mod) each label its data names is set to its texts; a file that is not
// as it should be is refused, naming what is wrong.

import type { FakeGame, Tests } from "longshot/testing";

import { forgetPrefix, formatPrefix } from "../vendor/@longshot/campaign-lib@0.1.0/dist/data/format.js";

import { FORMAT, readLabels } from "../src/labels.ts";

type Def = { readonly file: string; readonly label: string; readonly text: { readonly [language: string]: string } };

/** The texts the mod's content stage set. */
function texts(game: FakeGame): Def[] {
  if (!game.content) throw new Error("no content stage: the mod's content module did not run");
  if (game.content.error) throw new Error(String(game.content.error));
  return ((game.content.plan as { decls: { kind: string; def: Def }[] } | null)?.decls ?? [])
    .filter((d) => d.kind === "text")
    .map((d) => d.def);
}

export default {
  "with no campaign the game's quest log keeps its name": async (game: FakeGame, assert) => {
    await game.start();
    assert.deepEqual(texts(game), []);
  },
  "with a campaign, the quest log is named as its data says: each label it names, in its languages": async (
    game: FakeGame,
    assert,
  ) => {
    game.addMod("test/fixture");
    await game.start();
    assert.deepEqual(texts(game), [
      {
        file: "LayoutMsg/MenuOverlay_00.msbt",
        label: "ChallengeLog",
        text: { en: "Tale of the Test", fr: "Conte du test" },
      },
      { file: "StaticMsg/Reference.msbt", label: "NaviMemory", text: { en: "Tale of the Test" } },
    ]);
  },
  "beside Flame of Hope, the quest log is the Flame of Hope in the game's four labels": async (
    game: FakeGame,
    assert,
  ) => {
    try {
      game.addMod("../..");
    } catch (e) {
      if (/No such file|no mod\.toml/.test(String(e)))
        game.skip("needs Flame of Hope beside it: run inside the campaign");
      throw e;
    }
    await game.start();
    const set = texts(game);
    assert.deepEqual(
      set.map((t) => t.label),
      ["ChallengeLog", "Title_TimeTrail", "T_Guide_00", "NaviMemory"],
    );
    assert.ok(set.every((t) => t.text.en.includes("Flame of Hope") && /flamme de l'espoir/i.test(t.text.fr)));
  },
  "a quest-log file that is not as it should be is refused, naming what is wrong": (_game: FakeGame, assert) => {
    const label = { file: "LayoutMsg/MenuOverlay_00.msbt", label: "ChallengeLog", text: { en: "My Tale" } };
    assert.deepEqual(
      readLabels({ format: FORMAT, $schema: "quest-log.schema.json", "x-note": "mine", labels: [label] }),
      [label],
    );
    assert.deepEqual(readLabels({ format: FORMAT, labels: [] }), [], "no label: nothing renamed");
    assert.throws(
      () => readLabels({ format: "flame.quest-log/2", labels: [] }),
      /its format is "flame.quest-log\/2": wants "quest-log\/1" or "flame\.quest-log\/1"/,
    );
    assert.throws(() => readLabels({ format: FORMAT }), /labels wants a list/);
    assert.throws(() => readLabels({ format: FORMAT, labels: [], name: "My Tale" }), /has no field "name"/);
    assert.throws(
      () => readLabels({ format: FORMAT, labels: [{ ...label, file: "../secret.txt" }] }),
      /labels\[0\]\.file wants one of the game's message files/,
    );
    assert.throws(() => readLabels({ format: FORMAT, labels: [{ ...label, label: "" }] }), /labels\[0\]\.label/);
    assert.throws(
      () => readLabels({ format: FORMAT, labels: [{ ...label, text: "My Tale" }] }),
      /text wants its text by language/,
    );
    assert.throws(
      () => readLabels({ format: FORMAT, labels: [{ ...label, text: { fr: "Mon conte" } }] }),
      /wants its English text/,
    );
    assert.throws(
      () => readLabels({ format: FORMAT, labels: [{ ...label, text: { en: "My Tale", french: "Mon conte" } }] }),
      /"french" is not a language code/,
    );
    // (a step of the game's quest log, as long as the game words one: past the old 64, up to 400)
    const long = "Bring the forge's last ember to the smith before nightfall, and mind the thorns on the way.";
    assert.deepEqual(readLabels({ format: FORMAT, labels: [{ ...label, text: { en: long } }] })[0].text.en, long);
    assert.equal(
      readLabels({ format: FORMAT, labels: [{ ...label, text: { en: "x".repeat(400) } }] })[0].text.en.length,
      400,
    );
    assert.throws(
      () => readLabels({ format: FORMAT, labels: [{ ...label, text: { en: "x".repeat(401) } }] }),
      /labels\[0\]\.text\.en wants a text of at most 400 characters/,
    );
  },
  "the format is written with no prefix, with the toolbox's or with the campaign's own; another campaign's is refused":
    (_game: FakeGame, assert) => {
      const labels = [{ file: "LayoutMsg/MenuOverlay_00.msbt", label: "ChallengeLog", text: { en: "My Tale" } }];
      formatPrefix(null);
      assert.deepEqual(readLabels({ format: "quest-log/1", labels }), labels, "no prefix");
      assert.deepEqual(readLabels({ format: "flame.quest-log/1", labels }), labels, "the toolbox's");
      assert.throws(
        () => readLabels({ format: "myth.quest-log/1", labels }),
        /has the prefix "myth", which is not this campaign's/,
      );
      formatPrefix("myth");
      assert.deepEqual(readLabels({ format: "myth.quest-log/1", labels }), labels, "the campaign's own");
      assert.deepEqual(readLabels({ format: "quest-log/1", labels }), labels);
      assert.throws(
        () => readLabels({ format: "saga.quest-log/1", labels }),
        /write it "quest-log\/1" or "flame\.quest-log\/1" or "myth\.quest-log\/1"/,
      );
      forgetPrefix();
    },
  "a campaign with a prefix of its own: its quest log's file written with it is read at the start": async (
    game: FakeGame,
    assert,
  ) => {
    game.addMod("test/fixture-prefix");
    await game.start();
    assert.deepEqual(texts(game), [
      { file: "LayoutMsg/MenuOverlay_00.msbt", label: "ChallengeLog", text: { en: "Tale of the Myth" } },
    ]);
  },
} satisfies Tests;
