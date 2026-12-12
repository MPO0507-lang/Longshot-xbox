// Modelling the game: each structure this mod reads says one of the game's own events as it is (test/model/<structure>/:
// the game's names only, words of our own, made-up map names and places), and each reads. Game-free: the readers alone.

import type { FakeGame, Tests } from "longshot/testing";

import type { Json } from "../vendor/@longshot/campaign-lib@0.1.0/dist/data/read.js";
import { readCarriableFile } from "../vendor/@longshot/campaign-lib@0.1.0/dist/quests/carriable.js";
import { readQuestFile } from "../vendor/@longshot/campaign-lib@0.1.0/dist/quests/quest.js";
import cucco from "./model/carriable/kakariko-cucco.json" with { type: "json" };
import trades from "./model/quest/biggoron-trades.json" with { type: "json" };

export default {
  "quest (model): two of the Biggoron's Sword trades read": (_game: FakeGame, assert) => {
    const q = readQuestFile("test/model/quest/biggoron-trades.json", trades as unknown as Json);
    assert.deepEqual(
      q.steps.map((s) => [s.npc, Object.keys(s.needs.items)[0], s.gives[0].item]),
      [
        ["carpenters-boss", "Item_PoacherSaw", "Item_BrokenSword"],
        ["king-zora", "Item_Prescription", "Item_EyeballFrog"],
      ],
    );
  },
  "carriable (model): one of the Kakariko cucco keeper's cuccos, carried back to her as the game's own cucco": (
    _game: FakeGame,
    assert,
  ) => {
    const c = readCarriableFile("test/model/carriable/kakariko-cucco.json", cucco as Json);
    assert.equal(c.by, "Animal_Cucco", "the game's own cucco, carried as itself");
    assert.deepEqual(c.home, { map: "test-village", at: [12, 0, -4] });
    assert.equal(c.within, 3);
    assert.equal(c.mesh, "test/model/carriable/cucco.glb", "its look read from its folder");
    // (her step: the cucco brought to her; a step with no one to bring it to is refused)
    const q = readQuestFile("q.json", {
      format: "flame.quest/3",
      id: "cuccos",
      name: { en: "Cuccos" },
      steps: [{ id: "back", npc: "cucco-lady", needs: { brought: ["kakariko-cucco"] } }],
    } as Json);
    assert.deepEqual(q.steps[0].needs.brought, ["kakariko-cucco"]);
    assert.throws(
      () =>
        readQuestFile("q.json", {
          format: "flame.quest/3",
          id: "cuccos",
          name: { en: "Cuccos" },
          steps: [{ id: "back", needs: { brought: ["kakariko-cucco"] } }],
        } as Json),
      /nobody to bring it to/,
    );
  },
} satisfies Tests;
