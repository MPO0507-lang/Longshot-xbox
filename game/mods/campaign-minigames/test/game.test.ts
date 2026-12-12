// One of the game's own minigames changed in place (minigame/2, `way: "game"`), over a campaign of the tests'
// (test/fixture-game: made-up names and hashes): only the prizes its file states reach the game, each a reward of the
// game's own (rules.rewards: what the event gives, in the minigame's map, from its host's placement when the file names
// one). It is no round of the campaign's; the fixture campaign's own chest reward is set beside them (several mods'
// rewards at once). Rewards are shared by several mods: a randomizer that holds them alone leaves
// the prizes the game's, said in the log. The mod alone: no sibling in the game. And the game's own Zora diving game
// with its prize changed (test/model/zora-diving-prize.json) reads.

import type { FakeGame, Tests } from "longshot/testing";

import type { Json } from "../vendor/@longshot/campaign-lib@0.1.0/dist/data/read.js";
import { readGameMinigameFile } from "../vendor/@longshot/campaign-lib@0.1.0/dist/minigames/game.js";
import { readMinigameFile } from "../vendor/@longshot/campaign-lib@0.1.0/dist/minigames/minigame.js";
import { absent } from "./absent.ts";
import { prizeActor, setGamePrizes } from "../src/game.ts";
import zoraPrize from "./model/zora-diving-prize.json" with { type: "json" };

const said = (game: FakeGame) => game.logs.map((l) => l.text);

const fixtureSaid = (game: FakeGame) =>
  (game.mod("test/fixture-game") as unknown as { logs: { text: string }[] }).logs.map((l) => l.text);

/** The mod started over the fixture campaign (which rewards a chest of its own). On a Longshot from before the shared
 *  claim, rewards were one mod's at a time: whichever of the two came second was refused, and the test is skipped. */
async function started(game: FakeGame, shared = true): Promise<void> {
  absent(game, "flags", "items", "maps", "hud", "dialogs");
  game.addMod("test/fixture-game");
  await game.start();
  for (let n = 0; n < 240 && !said(game).includes("minigames: started"); n++) await game.frames(1);
  await game.frames(2);
  if (
    shared &&
    [...fixtureSaid(game), ...said(game)].some((l) =>
      /(refused|stays the game's prize): .*holds the claim items\.rewards/.test(l),
    )
  ) {
    game.skip("this Longshot's rewards are one mod's at a time (before its shared claim items.rewards)");
  }
}

const file = (o: object) =>
  ({
    format: "flame.minigame/2",
    id: "g",
    name: "G",
    way: "game",
    map: "TestRange_Adult",
    prizes: [{ gives: "Item_A", item: "Item_B" }],
    ...o,
  }) as unknown as Json;
function why(f: () => unknown): string {
  try {
    f();
  } catch (e) {
    return String((e as Error).message);
  }
  return "";
}

export default {
  "a game minigame's prizes are handed to the game at the start, nothing else of it": async (
    game: FakeGame,
    assert,
  ) => {
    await started(game);
    const logs = said(game);
    // (a build with rules.rewards: both prizes set; one without says the game's prizes stay)
    assert.ok(
      logs.includes(
        "minigames: 2 of the game's minigame prizes give another thing: archery-prize Item_Test_Quiver -> Item_Test_Arrow, waterfall-prize Item_Test_Scale -> Item_Test_Pearl",
      ) ||
        logs.includes(
          "minigames: this game sets no rewards (rules.rewards): archery-prize, waterfall-prize keep the game's own prizes",
        ),
      logs.join(" | "),
    );
    assert.deepEqual(
      logs.filter((l) => /fault|rror|stays the game's/.test(l)),
      [],
    );
    assert.deepEqual(game.faults, []);
  },

  "two mods' rewards at once: the campaign's chest and the minigame's prizes, each its own place, all set": async (
    game: FakeGame,
    assert,
  ) => {
    await started(game);
    const own = fixtureSaid(game);
    assert.ok(own.includes("fixture: a chest rewarded"), own.join(" | "));
    assert.equal(
      game.dropFor("TestRange/00000000000000c3", "Item_Test_Rupee"),
      "Item_Test_Bomb",
      "the campaign's chest",
    );
    assert.ok(
      said(game).some((l) => l.startsWith("minigames: 2 of the game's minigame prizes give another thing")),
      said(game).join(" | "),
    );
    assert.deepEqual(game.faults, []);
  },

  "the prizes as the game takes them: what the event gives, in the map the game plays, from the host's placement; a count when stated":
    (_game: FakeGame, assert) => {
      const made: unknown[] = [];
      const waterfall = readGameMinigameFile(
        "w.json",
        file({
          id: "w",
          map: "TestWaterfall_Child",
          giver: "0xa1b2",
          prizes: [{ gives: "Item_Test_Scale", item: "Item_Test_Pearl" }],
        }),
      );
      const range = readGameMinigameFile(
        "r.json",
        file({ id: "r", prizes: [{ gives: "Item_Test_Quiver", item: "Item_Test_Arrow", count: 30 }] }),
      );
      assert.equal(
        setGamePrizes([waterfall, range], [], (r) => made.push(r)),
        2,
      );
      assert.deepEqual(made, [
        {
          where: { gives: "Item_Test_Scale", map: "TestWaterfall", giver: "000000000000a1b2" },
          give: { item: "Item_Test_Pearl" },
        },
        { where: { gives: "Item_Test_Quiver", map: "TestRange" }, give: { item: "Item_Test_Arrow", count: 30 } },
      ]);
    },

  "a prize another mod has the place of stays the game's; the others are set": (_game: FakeGame, assert) => {
    const both = readGameMinigameFile(
      "b.json",
      file({
        prizes: [
          { gives: "Item_A", item: "Item_B" },
          { gives: "Item_C", item: "Item_D" },
        ],
      }),
    );
    const made: unknown[] = [];
    const add = (r: { where: { gives: string } }) => {
      if (r.where.gives === "Item_A")
        throw new Error(
          "ClaimError: test/prizes's reward at the give of Item_A in TestRange is refused: other/chests has one there",
        );
      made.push(r);
    };
    assert.equal(setGamePrizes([both], [], add as never), 1, "one refused, the other set");
    assert.deepEqual(made, [{ where: { gives: "Item_C", map: "TestRange" }, give: { item: "Item_D" } }]);
  },

  "a randomizer holding the game's rewards alone: the prizes stay the game's, said, and the mod starts": async (
    game: FakeGame,
    assert,
  ) => {
    game.claimHeldBy("items.rewards", "other/randomizer");
    await started(game, false);
    const logs = said(game);
    assert.ok(
      logs.filter((l) =>
        /^minigames: (archery|waterfall)-prize: Item_Test_\w+ stays the game's prize: .*other\/randomizer/.test(l),
      ).length === 2 ||
        logs.includes(
          "minigames: this game sets no rewards (rules.rewards): archery-prize, waterfall-prize keep the game's own prizes",
        ),
      logs.join(" | "),
    );
    assert.ok(logs.includes("minigames: started"));
    assert.deepEqual(game.faults, []);
  },

  "a tier of the campaign's is given as the item the items mod makes of it; the game's item as itself": (
    _game: FakeGame,
    assert,
  ) => {
    const items = [{ id: "pearl", from: "Item_Test_Base", tiers: [{ id: "pearl-1" }] }];
    const name = prizeActor({ gives: "Item_A", item: "pearl-1" }, items as never);
    assert.ok(name.startsWith("Item_") && name !== "pearl-1", name);
    assert.equal(prizeActor({ gives: "Item_A", item: "Item_B" }, items as never), "Item_B");
  },

  "a game minigame's file: its map, host, giver and prizes alone; a round's fields, rupees and two prizes of one give refused":
    (_game: FakeGame, assert) => {
      const g = readGameMinigameFile("g.json", file({ host: "Npc_Test_Diver", giver: "0x1f" }));
      assert.deepEqual(g, {
        id: "g",
        name: "G",
        way: "game",
        host: "Npc_Test_Diver",
        map: "TestRange_Adult",
        giver: "0x1f",
        prizes: [{ gives: "Item_A", item: "Item_B" }],
      });
      assert.match(
        why(() => readGameMinigameFile("g.json", file({ fee: 10 }))),
        /at fee: is a round's: a game minigame \(way "game"\) keeps the game's own/,
      );
      assert.match(
        why(() => readGameMinigameFile("g.json", file({ targets: [] }))),
        /at targets: is a round's/,
      );
      assert.match(
        why(() => readGameMinigameFile("g.json", file({ prizes: [{ gives: "Item_A", rupees: 5 }] }))),
        /at prizes\[0\]\.rupees: is a round's prize/,
      );
      assert.match(
        why(() =>
          readGameMinigameFile(
            "g.json",
            file({
              prizes: [
                { gives: "Item_A", item: "Item_B" },
                { gives: "Item_A", item: "Item_C" },
              ],
            }),
          ),
        ),
        /at prizes\[1\]\.gives: is prize 0's too/,
      );
      assert.match(
        why(() => readGameMinigameFile("g.json", file({ map: "TestRange" }))),
        /at map/,
        "the map with its age",
      );
      assert.match(
        why(() => readGameMinigameFile("g.json", file({ host: "diver" }))),
        /at host/,
      );
      // (a round's reader refuses a game minigame: it is the minigames mod's alone)
      assert.match(
        why(() => readMinigameFile("g.json", file({}))),
        /at way: wants "round" here/,
      );
      // (a version 1 round reads as it is)
      const v1 = readMinigameFile("v1.json", {
        format: "flame.minigame/1",
        id: "r",
        name: "R",
        kind: "dive",
        time: 10,
        targets: [{ actor: "Obj_A", at: [0, 0, 0] }],
        prizes: [{ rupees: 5 }],
      } as unknown as Json);
      assert.equal(v1.kind, "dive");
    },

  "minigame (model): the game's Zora diving game, its prize changed in place, reads": (_game: FakeGame, assert) => {
    const g = readGameMinigameFile("test/model/zora-diving-prize.json", zoraPrize as unknown as Json);
    assert.deepEqual(
      { way: g.way, host: g.host, map: g.map, prizes: g.prizes },
      {
        way: "game",
        host: "Npc_Zora_002",
        map: "ZoraDomain_Child",
        prizes: [{ gives: "Item_Scale_Silver", item: "Item_Scale_Gold" }],
      },
    );
  },
} satisfies Tests;
