// The mod without its siblings (each optional: game/campaign-lib/docs/data.md, "Living without a sibling"), over
// a campaign of the tests' whose one quest asks for no other mod (test/fixture-toll: a step done by itself, rupees and
// an item of the game's own): it reads and declares its quests and starts with no fault, saying once what each missing
// sibling switches off; a quest that asks for a missing sibling (a step done with a new NPC of the campaign's, a tier it
// takes or gives, a carriable's home in a map of the campaign's) is refused by name, while a step done with a character
// of the game's taken (test/fixture-taken: its npc.json's `takes`) needs no NPCs mod. A sibling is absent when the test
// does not add it (absent.ts, for the mod as a system mod too). On a Longshot from before `hasMod` these skip themselves.

import type { FakeGame, Tests } from "longshot/testing";

import { MODS } from "../vendor/@longshot/campaign-lib@0.1.0/dist/data/mods.js";
import { type Json, anchoredAtData } from "../vendor/@longshot/campaign-lib@0.1.0/dist/data/read.js";
import { readQuests } from "../vendor/@longshot/campaign-lib@0.1.0/dist/quests/catalog.js";
import {
  carriableAsks,
  readCarriableFile,
  readCarriables,
} from "../vendor/@longshot/campaign-lib@0.1.0/dist/quests/carriable.js";
import { absent, notHere } from "./absent.ts";
import { fakeOnly } from "./fake.ts";

const said = (game: FakeGame) => game.logs.map((l) => l.text);
const fake = (game: FakeGame, name: keyof typeof MODS, exports: object = {}) =>
  game.fakeMod(MODS[name], { exports: exports as never });
const FLAGS = { all: () => ({}), set: () => true };
const LAID = { laid: () => null, music: () => false };
const SIBLINGS = ["flags", "items", "maps", "npcs"] as const;

/** The mod over the toll's campaign (or another of the tests'), every sibling stood in but those named absent;
 *  started (or refused: `game.content.error`). */
async function toll(game: FakeGame, ...without: (keyof typeof MODS)[]): Promise<void> {
  await over(game, "test/fixture-toll", ...without);
}
async function over(game: FakeGame, fixture: string, ...without: (keyof typeof MODS)[]): Promise<void> {
  absent(game, ...without);
  for (const s of SIBLINGS) if (!without.includes(s)) fake(game, s, s === "flags" ? FLAGS : s === "maps" ? LAID : {});
  game.addMod(fixture);
  await game.start();
  await game.frames(1).catch(() => {});
  for (let n = 0; n < 240 && !game.content?.error && !said(game).some((l) => /; started$/.test(l)); n++)
    await game.frames(1).catch(() => {});
}

/** What a quest of these steps is refused for ("read" when it is not), read as the catalog reads the campaign's. */
function asked(steps: unknown[]): string {
  anchoredAtData();
  const files: { [file: string]: string } = {
    "quests/q/quest.json": JSON.stringify({ format: "quest/4", id: "q", name: "Q", steps }),
  };
  try {
    readQuests(
      { items: [], npcs: [] },
      (file) => files[file],
      () => Object.keys(files),
    );
  } catch (e) {
    return String((e as Error).message ?? e);
  }
  return "read";
}

type Assert = {
  equal(a: unknown, b: unknown, m?: string): void;
  ok(v: unknown, m?: string): void;
  deepEqual(a: unknown, b: unknown, m?: string): void;
};
const ok = (game: FakeGame, assert: Assert) => {
  assert.equal(game.content?.error ?? null, null);
  assert.ok(said(game).includes("quests: 1 quests, 0 in the quest log; started"), said(game).join(" | "));
  assert.deepEqual(
    said(game).filter((l) => /does not answer|fault|rror/.test(l)),
    [],
  );
  assert.deepEqual(game.faults, []);
};

const BY_ITSELF = { id: "paid", needs: { rupees: 5 }, gives: [{ item: "Item_Heart" }, { rupees: 20 }] };

export default fakeOnly({
  "with no NPCs mod: a step done by itself reads; a step done with a new NPC of the campaign's is refused by name":
    async (game: FakeGame, assert) => {
      await toll(game, "npcs");
      ok(game, assert);
      assert.deepEqual(notHere(game), ["npcs is not here: a step done with a new NPC of the campaign's is off"]);
      assert.equal(asked([BY_ITSELF]), "read");
      assert.equal(
        asked([{ id: "asked", npc: "keeper" }]),
        `quests/q/quest.json at steps[0].npc: asks for a step done with the NPC "keeper" (a step with no npc, done by itself, or with a character of the game's taken, its npc.json's "takes", needs no NPCs mod): the npcs mod (${MODS.npcs}) is not in this game`,
      );
    },

  "with no NPCs mod: a step done with a character of the game's taken (its npc.json's takes) reads and starts": async (
    game: FakeGame,
    assert,
  ) => {
    await over(game, "test/fixture-taken", "npcs");
    ok(game, assert);
    assert.deepEqual(notHere(game), ["npcs is not here: a step done with a new NPC of the campaign's is off"]);
  },

  "a step naming a character of the game's by its actor is refused by name: it is taken by an npc.json first": async (
    game: FakeGame,
    assert,
  ) => {
    await toll(game);
    assert.equal(
      asked([{ id: "asked", npc: "Npc_Test_Smith", needs: { rupees: 5 } }]),
      `quests/q/quest.json at steps[0].npc: "Npc_Test_Smith" is a character of the game's: a step is done in the talk of an NPC of data/npcs. Take it with an npc.json of its own ("takes": { "actor": "Npc_Test_Smith", "map", "placement" }: it stays the game's but for what that file states) and name that NPC's id here`,
    );
  },

  "with no items mod: a step on the game's own items and rupees reads; a tier it needs or gives is refused by name":
    async (game: FakeGame, assert) => {
      await toll(game, "items");
      ok(game, assert);
      assert.deepEqual(notHere(game), [
        "items is not here: a step that takes or gives an item of the campaign's is off",
      ]);
      assert.equal(asked([{ ...BY_ITSELF, needs: { items: { Item_Bottle: 1 } } }]), "read");
      assert.equal(
        asked([{ ...BY_ITSELF, needs: { items: { "ember-blade-1": 1 } } }]),
        `quests/q/quest.json at steps[0].needs.items.ember-blade-1: asks for the tier "ember-blade-1" (an item of the game's own, Item_Bottle, needs no items mod): the items mod (${MODS.items}) is not in this game`,
      );
      assert.equal(
        asked([{ ...BY_ITSELF, gives: [{ rupees: 5 }, { item: "ember-blade-2" }] }]),
        `quests/q/quest.json at steps[0].gives[1].item: asks for the tier "ember-blade-2" (a gift of the game's own, Item_Heart, or rupees, needs no items mod): the items mod (${MODS.items}) is not in this game`,
      );
    },

  "with no maps mod: the quests are read and started; a carriable (its home in a map of the campaign's) is refused by name":
    async (game: FakeGame, assert) => {
      await toll(game, "maps");
      ok(game, assert);
      assert.deepEqual(notHere(game), ["maps is not here: a carriable (it lies in a map of the campaign's) is off"]);
      assert.deepEqual(readCarriables(), [], "a campaign with no carriable asks for nothing");
      // (the catalog's check of each carriable it reads, on one of the test's own)
      const cucco = readCarriableFile("carriables/lost-cucco/carriable.json", {
        format: "carriable/1",
        id: "lost-cucco",
        name: "Lost Cucco",
        mesh: "cucco.glb",
        home: { map: "test-village", at: [4, 0, 6] },
      } as Json);
      let asks = "read";
      try {
        carriableAsks(cucco, "carriables/lost-cucco/carriable.json");
      } catch (e) {
        asks = String((e as Error).message ?? e);
      }
      assert.equal(
        asks,
        `carriables/lost-cucco/carriable.json at home.map: asks for a carriable's home in the campaign map "test-village": the maps mod (${MODS.maps}) is not in this game`,
      );
    },

  "with no flags mod: it starts; nothing keeps a quest's progress, no step is done (each said once)": async (
    game: FakeGame,
    assert,
  ) => {
    await toll(game, "flags");
    game.enterMap("Field", { timeOfDay: 9 });
    game.setPlayer({ rupees: 99, maxRupees: 99 });
    await game.frames(120);
    ok(game, assert);
    assert.deepEqual(notHere(game), [
      "flags is not here: keeping the campaign's flags (each reads unset, none is set) is off",
    ]);
    assert.deepEqual(
      said(game).filter((l) => /^quests: no flags mod/.test(l)),
      ["quests: no flags mod keeps a quest's progress: no step is done, the quest log shows each quest's beginning"],
    );
    assert.equal(game.player()?.rupees ?? 99, 99, "nothing taken for a step that cannot be kept done");
  },

  "truly alone (no flags, items, maps or NPCs mod): its quest of steps done by themselves is read and started, no fault":
    async (game: FakeGame, assert) => {
      await toll(game, "flags", "items", "maps", "npcs");
      game.enterMap("Field", { timeOfDay: 9 });
      await game.frames(60);
      ok(game, assert);
      for (const sibling of SIBLINGS)
        assert.ok(
          notHere(game).some((l) => l.startsWith(`${sibling} is not here: `)),
          `${sibling}: ${notHere(game).join(" | ")}`,
        );
    },
}) satisfies Tests;
