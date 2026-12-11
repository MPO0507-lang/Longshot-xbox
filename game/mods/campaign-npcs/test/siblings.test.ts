// The mod without its siblings (each optional: game/campaign-lib/docs/data.md, "Living without a sibling"), over
// a campaign of the tests' whose one NPC lives in a map of the game's own (test/fixture-town): it makes and keeps that
// NPC with no fault, saying once what each missing sibling switches off; an NPC that asks for a missing sibling (a
// place in a map of the campaign's, a seek to hide in, a talk that sells or starts a round, a reaction to an item
// shown or a carriable brought) is refused by name. A sibling is absent when the test does not add it (absent.ts, for
// the mod as a system mod too). On a Longshot from before `hasMod` these skip themselves.

import type { FakeGame, Tests } from "longshot/testing";
import { fakeOnly } from "./fake.ts";

import { MODS } from "../vendor/@longshot/campaign-lib@0.1.0/dist/data/mods.js";
import { At, type Json } from "../vendor/@longshot/campaign-lib@0.1.0/dist/data/read.js";
import { asks, hiding } from "../vendor/@longshot/campaign-lib@0.1.0/dist/npcs/catalog.js";
import { readNpcFile } from "../vendor/@longshot/campaign-lib@0.1.0/dist/npcs/npc.js";
import { absent, notHere } from "./absent.ts";

const said = (game: FakeGame) => game.logs.map((l) => l.text);
const fake = (game: FakeGame, name: keyof typeof MODS, exports: object = {}) =>
  game.fakeMod(MODS[name], { exports: exports as never });
const FLAGS = { all: () => ({}), set: () => true };
const LAID = { laid: () => null, music: () => false };
const SIBLINGS = ["flags", "items", "maps", "minigames", "start"] as const;

/** The mod over the town, every sibling stood in but those named absent; started. */
async function town(game: FakeGame, ...without: (keyof typeof MODS)[]): Promise<void> {
  absent(game, ...without);
  for (const s of [...SIBLINGS, "shops", "quests", "dialogs"] as const)
    if (!without.includes(s)) fake(game, s, s === "flags" ? FLAGS : s === "maps" ? LAID : {});
  game.addMod("test/fixture-town");
  await game.start();
  for (let n = 0; n < 240 && !said(game).includes("npcs: started"); n++) await game.frames(1);
}

const BASE = { format: "npc/2", id: "villager", name: "A Villager", look: "Npc_Zora_002", age: "child" };
const TOWN = [{ at: "8:00", map: "TestVillage", go: [4, 0, 10] }];
/** What an NPC of this data is refused for ("read" when it is not), as the catalog's reader asks. */
function asked(npc: object): string {
  const file = "npcs/villager/npc.json";
  try {
    asks(readNpcFile(file, { ...BASE, day: TOWN, ...npc } as unknown as Json), new At(file));
  } catch (e) {
    return String((e as Error).message ?? e);
  }
  return "read";
}

const ok = (
  game: FakeGame,
  assert: {
    equal(a: unknown, b: unknown, m?: string): void;
    ok(v: unknown, m?: string): void;
    deepEqual(a: unknown, b: unknown, m?: string): void;
  },
) => {
  assert.equal(game.content?.error ?? null, null);
  assert.ok(said(game).includes("npcs: started"), said(game).join(" | "));
  assert.deepEqual(
    said(game).filter((l) => /does not answer|fault|rror/.test(l)),
    [],
  );
  assert.deepEqual(game.faults, []);
};

export default fakeOnly({
  "with no maps mod: an NPC of the game's own maps is made and kept; a place of its day in a map of the campaign's is refused by name":
    async (game: FakeGame, assert) => {
      await town(game, "maps");
      ok(game, assert);
      assert.deepEqual(notHere(game), ["maps is not here: an NPC in a map of the campaign's is off"]);
      assert.equal(asked({}), "read", "a day in the game's own maps asks for nothing");
      assert.equal(
        asked({ day: [...TOWN, { at: "20:00", map: "emberfall", go: [0, 0, 0] }] }),
        `npcs/villager/npc.json at day: asks for a place of its day in the campaign map "emberfall" (a day in the game's own maps, KakarikoVillage, needs no maps mod): the maps mod (${MODS.maps}) is not in this game`,
      );
    },

  "with no minigames mod: no seek is read (said once); a day that hides in a seek, or a talk that starts a round, is refused by name":
    async (game: FakeGame, assert) => {
      await town(game, "minigames");
      ok(game, assert);
      assert.deepEqual(notHere(game), ["minigames is not here: an NPC hiding in a seek is off"]);
      assert.equal(
        asked({ talk: { minigame: "dive" } }),
        `npcs/villager/npc.json at talk.minigame: asks for a talk that starts the minigame "dive": the minigames mod (${MODS.minigames}) is not in this game`,
      );
      // (a hider's day is given its seek's spots by the catalog, which asks first)
      let hides = "read";
      try {
        hiding(
          readNpcFile("npcs/villager/npc.json", { ...BASE, day: [...TOWN, { hide: "kids" }] } as unknown as Json),
          [],
          new At("npcs/villager/npc.json"),
        );
      } catch (e) {
        hides = String((e as Error).message ?? e);
      }
      assert.equal(
        hides,
        `npcs/villager/npc.json at day: asks for a day that hides in the seek "kids": the minigames mod (${MODS.minigames}) is not in this game`,
      );
    },

  "with no shops mod: a talk that sells is refused by name; an NPC with no such talk reads": async (
    game: FakeGame,
    assert,
  ) => {
    await town(game, "shops");
    ok(game, assert);
    assert.equal(
      asked({ talk: { shop: "forge" } }),
      `npcs/villager/npc.json at talk.shop: asks for a talk that sells the shop "forge": the shops mod (${MODS.shops}) is not in this game`,
    );
    assert.equal(asked({}), "read");
  },

  "with no items mod: a reaction reads while the quests mod may bring what it reacts to": async (
    game: FakeGame,
    assert,
  ) => {
    await town(game, "items");
    ok(game, assert);
    assert.equal(
      asked({ reacts: [{ to: "lost-cucco", within: 6, play: "Roll", for: 1 }] }),
      "read",
      "a carriable brought is the quests mod's to tell",
    );
  },

  "with neither the items mod nor the quests mod: a reaction to a tier or a carriable is refused, naming both": async (
    game: FakeGame,
    assert,
  ) => {
    await town(game, "items", "quests");
    ok(game, assert);
    assert.equal(
      asked({ reacts: [{ to: "pearl", within: 6, play: "Roll", for: 1 }] }),
      `npcs/villager/npc.json at reacts[0].to: asks for a reaction to "pearl" shown or brought: the items mod (${MODS.items}) is not in this game, nor the quests mod (${MODS.quests}), which tells a carriable brought`,
    );
  },

  "with no start mod: it starts, and its NPCs wait for no beginning": async (game: FakeGame, assert) => {
    await town(game, "start");
    ok(game, assert);
    assert.deepEqual(notHere(game), []);
  },

  "with no flags mod: it starts; a `while` reads its flag unset and a reaction sets nothing (the flags' line, once)":
    async (game: FakeGame, assert) => {
      await town(game, "flags");
      game.enterMap("TestVillage", { timeOfDay: 9 });
      await game.frames(60);
      ok(game, assert);
      assert.deepEqual(notHere(game), [
        "flags is not here: keeping the campaign's flags (each reads unset, none is set) is off",
      ]);
    },

  "truly alone (no flags, items, maps, minigames, start, shops, quests or dialogs mod): its NPC of the game's own map is made and kept, no fault":
    async (game: FakeGame, assert) => {
      await town(game, "flags", "items", "maps", "minigames", "start", "shops", "quests", "dialogs");
      game.enterMap("TestVillage", { timeOfDay: 9 });
      await game.frames(60);
      ok(game, assert);
      assert.ok(
        said(game).some((l) => /^npcs: 1 NPCs, 1 copies placed/.test(l)),
        said(game).join(" | "),
      );
      for (const sibling of ["flags", "maps", "minigames"])
        assert.ok(
          notHere(game).some((l) => l.startsWith(`${sibling} is not here: `)),
          `${sibling}: ${notHere(game).join(" | ")}`,
        );
    },

  "with no dialogs mod: an NPC with a dialog stands and walks, and says nothing: its copy is given no talk (said once)":
    async (game: FakeGame, assert) => {
      await town(game, "dialogs");
      ok(game, assert);
      assert.deepEqual(notHere(game), ["dialogs is not here: an NPC's talk (its dialog.json) is off"]);
      const keeper = (
        game.content!.plan as { decls: { kind: string; def: { talk?: string; gameParams?: unknown } }[] }
      ).decls.filter((d) => d.kind === "actor");
      assert.equal(keeper.length, 1);
      assert.deepEqual(
        [keeper[0].def.talk, keeper[0].def.gameParams],
        [undefined, undefined],
        "no talk row, no show: only the dialogs mod makes them",
      );
    },
} satisfies Tests);
