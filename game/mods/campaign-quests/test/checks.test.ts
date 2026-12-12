// What the quests' reader and catalog refuse (the package's quests/quest.ts and quests/catalog.ts), over a quest file
// of the test's own: a mistake a mapmaker can make is said when the data is read, naming the file and the field,
// never found in play as a quest that cannot go on. Game-free: no campaign.

import type { FakeGame, Tests } from "longshot/testing";

import { type Json, anchoredAtData } from "../vendor/@longshot/campaign-lib@0.1.0/dist/data/read.js";
import { assumeSiblings } from "../vendor/@longshot/campaign-lib@0.1.0/dist/data/siblings.js";
import { readNpcFile } from "../vendor/@longshot/campaign-lib@0.1.0/dist/npcs/npc.js";
import { readCarriableFile } from "../vendor/@longshot/campaign-lib@0.1.0/dist/quests/carriable.js";
import { readQuests } from "../vendor/@longshot/campaign-lib@0.1.0/dist/quests/catalog.js";
import { readQuestFile } from "../vendor/@longshot/campaign-lib@0.1.0/dist/quests/quest.js";
import { stillNeeds } from "../vendor/@longshot/campaign-lib@0.1.0/dist/quests/runtime.js";

const keeper = readNpcFile("npcs/keeper/npc.json", {
  format: "flame.npc/2",
  id: "keeper",
  name: "Keeper",
  look: "Npc_Test",
  age: "child",
  day: [{ map: "TestVillage", go: [0, 0, 0] }],
} as unknown as Json);
const cucco = readCarriableFile("carriables/lost-cucco/carriable.json", {
  format: "flame.carriable/1",
  id: "lost-cucco",
  name: { en: "Lost Cucco" },
  mesh: "cucco.glb",
  home: { map: "test-village", at: [4, 0, 6] },
} as Json);

/** The campaign's quests read from files of the test's own (`<id>`: its steps), checked as the catalog does. */
function read(quests: { [id: string]: unknown[] }) {
  // (as the quests submod reads: anchored at the campaign's data folder)
  anchoredAtData();
  const files = Object.fromEntries(
    Object.entries(quests).map(([id, steps]) => [
      `quests/${id}/quest.json`,
      JSON.stringify({ format: "flame.quest/4", id, name: { en: id }, steps }),
    ]),
  );
  return readQuests(
    { items: [], npcs: [keeper], carriables: [cucco] },
    (file) => files[file],
    () => Object.keys(files),
  );
}

const HANDS = { id: "asked", npc: "keeper", hands: ["lost-cucco"] };
const BRINGS = { id: "home-again", npc: "keeper", needs: { brought: ["lost-cucco"] } };

export default {
  "a carriable's route is one the runtime can play: handed by one step, brought to one, that one an NPC of the campaign's":
    (_game: FakeGame, assert) => {
      // (the quests read with no game started: the mods their steps ask for are taken as there)
      assumeSiblings("all");
      try {
        assert.equal(read({ cuccos: [HANDS, BRINGS] }).length, 1);
        assert.throws(
          () => read({ cuccos: [HANDS, { ...BRINGS, npc: "Npc_Hylia_Cucco_Lady" }] }),
          /steps\[1\]\.npc: "Npc_Hylia_Cucco_Lady" is a character of the game's: .*Take it with an npc\.json of its own/,
        );
        assert.throws(
          () => read({ cuccos: [HANDS, BRINGS], others: [{ ...HANDS, id: "again" }] }),
          /hands.*"lost-cucco" is handed by cuccos\/asked already/,
        );
        assert.throws(
          () => read({ cuccos: [HANDS, BRINGS, { ...BRINGS, id: "once-more" }] }),
          /"lost-cucco" is brought to cuccos\/home-again already/,
        );
        assert.throws(
          () => read({ cuccos: [{ ...HANDS, hands: ["lost-goat"] }, BRINGS] }),
          /"lost-goat" is no carriable/,
        );
      } finally {
        // (the game is asked again by the tests after this one)
        assumeSiblings(null);
      }
    },
  "a step's needs that are not as they should be are said with the file and the field": (_game: FakeGame, assert) => {
    const quest = (needs: unknown) =>
      readQuestFile("quests/q/quest.json", {
        format: "flame.quest/4",
        id: "q",
        name: "Q",
        steps: [{ id: "a", npc: "keeper", needs }],
      } as unknown as Json);
    assert.deepEqual(quest({ items: { Item_Bomb: 5 } }).steps[0].needs.items, { Item_Bomb: 5 });
    assert.throws(() => quest({ items: null }), /quests\/q\/quest\.json at steps\[0\]\.needs\.items: wants an object/);
    assert.throws(() => quest({ items: ["Item_Bomb"] }), /needs\.items: wants an object/);
  },
  "a step writes one of the game's own flags only when its file says so (writesGameFlags); a version-4 file reads as it was":
    (_game: FakeGame, assert) => {
      const quest = (o: object) =>
        readQuestFile("quests/q/quest.json", { format: "flame.quest/5", id: "q", name: "Q", ...o } as unknown as Json);
      const opened = { id: "a", npc: "keeper", sets: [":Done", "Event.TestGateOpen"] };
      assert.throws(
        () => quest({ steps: [opened] }),
        /quests\/q\/quest\.json at steps\[0\]\.sets\[1\]: "Event\.TestGateOpen" is one of the game's own flags: .*"writesGameFlags": \["Event\.TestGateOpen"\]/,
        "not opted in: refused, by name",
      );
      assert.deepEqual(quest({ writesGameFlags: ["Event.TestGateOpen"], steps: [opened] }).steps[0].sets, [
        ":Done",
        "Event.TestGateOpen",
      ]);
      assert.throws(
        () => quest({ writesGameFlags: ["Event.TestGateOpen", "Event.TestOther"], steps: [opened] }),
        /writesGameFlags\[1\]: "Event\.TestOther": no step sets it/,
      );
      assert.throws(
        () => quest({ writesGameFlags: [":Done"], steps: [opened] }),
        /writesGameFlags\[0\]/,
        "a campaign flag is no game flag",
      );
      // (version 4: no writesGameFlags, its sets the campaign's alone, read as they were; a game flag there refused as before)
      const v4 = readQuestFile("quests/q/quest.json", {
        format: "flame.quest/4",
        id: "q",
        name: "Q",
        steps: [{ id: "a", npc: "keeper", sets: [":Done"] }],
      } as unknown as Json);
      assert.deepEqual([v4.steps[0].sets, v4.writesGameFlags], [[":Done"], []]);
      assert.throws(
        () =>
          readQuestFile("quests/q/quest.json", {
            format: "flame.quest/4",
            id: "q",
            name: "Q",
            steps: [opened],
          } as unknown as Json),
        /is one of the game's own flags/,
      );
    },
  "what a step still needs names a flag once, though the quest requires it and the step needs it": (
    _game: FakeGame,
    assert,
  ) => {
    const q = readQuestFile("quests/q/quest.json", {
      format: "flame.quest/6",
      id: "q",
      name: "Q",
      requires: [":RockLifted"],
      steps: [{ id: "the-hole", needs: { flags: [":RockLifted", ":Other"] } }],
    } as unknown as Json);
    assert.equal(stillNeeds([], q, q.steps[0]), "needs :RockLifted, :Other");
  },
} satisfies Tests;
