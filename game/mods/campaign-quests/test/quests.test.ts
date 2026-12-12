// The quests submod with the campaign beside it: its content puts each logged quest in the game's quest log (a row of
// its Challenge table, the progress flag, the log's list, the texts); its debug page lists each quest's progress and its
// next step, and Reset takes a quest back to its start.

import type { AddedFakeMod, FakeGame, Tests } from "longshot/testing";

import { challengeFlag } from "../vendor/@longshot/campaign-lib@0.1.0/dist/quests/challenge.js";
import type { Quest } from "../vendor/@longshot/campaign-lib@0.1.0/dist/quests/quest.js";
import { FLAGS, inCampaign, ownPage, storedFlags } from "./campaign.ts";
import { fakeOnly } from "./fake.ts";

type Decl = {
  kind: string;
  def: { target?: string; description?: string; flags?: { name: string; values: string[] }[] };
};
// (its flag as the shared code names it, never written out here: the word in it is made from an id, which is not
// the same in every home of this mod)
const LAST_FIRE = challengeFlag({ id: "the-last-fire" } as Quest);
const decls = (game: FakeGame): Decl[] => (game.content?.plan as { decls: Decl[] }).decls;
const texts = (game: FakeGame) => game.ui.findAll({ kind: "Text" }).map((n) => String(n.text ?? ""));

/** The buttons of a mod's debug page that show no words: the kit's Button draws its children, and its `label` is
 *  only its name for the help box, so a Button given a label alone is an empty box. */
const emptyButtons = (game: FakeGame, mod: string): string[] =>
  game.ui
    .findAll({ kind: "Pressable" })
    .filter((b) => b.mod === game.ui.debugPage(mod)!.mod && b.props?.label && !game.ui.text(b).trim())
    .map((b) => String(b.props?.label));

export default fakeOnly(
  inCampaign({
    "each logged quest is a challenge of the game's quest log, made by this submod": async (game: FakeGame, assert) => {
      await game.start();
      const mine = decls(game).filter(
        (d) => d.kind === "patch" && d.def.description === "the-last-fire in the quest log",
      );
      assert.ok(
        mine.some((d) => /Challenge\.Product/.test(d.def.target ?? "")),
        "its row of the Challenge table",
      );
      assert.ok(
        mine.some((d) => /ChallengeMenuTable/.test(d.def.target ?? "")),
        "its entry in the log's list",
      );
      const flag = mine.flatMap((d) => d.def.flags ?? []).find((f) => f.name === LAST_FIRE);
      assert.ok(flag, "its progress flag");
      assert.deepEqual(flag!.values.slice(0, 3), ["NotReady", "Ready", "the_cold_forge"]);
      assert.ok(
        mine.some((d) => /^Mals\/USen/.test(d.def.target ?? "")),
        "its English texts",
      );
    },

    "the debug page: each quest's progress and next step; Reset": async (game: FakeGame, assert) => {
      await game.start();
      // (a playthrough three steps into The Last Fire, as the flags submod keeps it)
      (game.mod(FLAGS) as AddedFakeMod).seedStorage("save", { flags: { "quest.the-last-fire": 3 } }, { slot: 0 });
      game.loadSlot(0);
      game.enterMap("KakarikoVillage", { timeOfDay: 9 });
      await game.frames(5);
      await ownPage(game);
      assert.ok(texts(game).includes("the-last-fire"), texts(game).join(" | "));
      assert.ok(texts(game).includes("3 of 17"), texts(game).join(" | "));
      assert.ok(texts(game).includes("0 of 3"), "Wren's spiders not begun");
      game.ui.activate(game.ui.find({ kind: "Pressable", label: "Reset the-last-fire" }));
      await game.frames(5);
      assert.equal(storedFlags(game)["quest.the-last-fire"] ?? 0, 0, "reset: back to its start");
    },

    "every button of the debug page shows its words, not an empty box": async (game: FakeGame, assert) => {
      await game.start();
      game.loadSlot(0);
      game.enterMap("KakarikoVillage", { timeOfDay: 9 });
      await game.frames(5);
      await ownPage(game);
      assert.ok(game.ui.findAll({ kind: "Pressable", label: "Reset the-last-fire" }).length, "its Reset buttons");
      assert.deepEqual(emptyButtons(game, game.manifest.id), [], "every button shows its words");
    },
  }),
) satisfies Tests;
