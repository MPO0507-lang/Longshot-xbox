// The mod without its siblings (each optional: game/campaign-lib/docs/data.md, "Living without a sibling"), over
// two campaigns of the tests': one with no NPC and no dialog (test/fixture-none), one with a villager's dialog of one
// line (test/fixture-hello, which asks for the NPCs mod alone). The mod starts with no fault and says once what each
// missing sibling switches off; a dialog that asks for a missing sibling (it is an NPC's: the NPCs mod; a trigger on a
// quest's step: the quests mod; a prize told: the minigames mod; a tier given, held, worn or shown: the items mod) is
// refused by name. A sibling is absent when the test does not add it (absent.ts, for the mod as a system mod too). On
// a Longshot from before `hasMod` these skip themselves.

import type { FakeGame, Tests } from "longshot/testing";

import { MODS } from "../vendor/@longshot/campaign-lib@0.1.0/dist/data/mods.js";
import { type Json, anchoredAtData } from "../vendor/@longshot/campaign-lib@0.1.0/dist/data/read.js";
import { readDialogs } from "../vendor/@longshot/campaign-lib@0.1.0/dist/dialogs/catalog.js";
import { readNpcFile } from "../vendor/@longshot/campaign-lib@0.1.0/dist/npcs/npc.js";
import { absent, notHere } from "./absent.ts";

const said = (game: FakeGame) => game.logs.map((l) => l.text);
const fake = (game: FakeGame, name: keyof typeof MODS, exports: object = {}) =>
  game.fakeMod(MODS[name], { exports: exports as never });
const SIBLINGS = ["flags", "items", "maps", "minigames", "npcs", "quests", "shops"] as const;
const STAND: { [s: string]: object } = {
  flags: { all: () => ({}), set: () => true },
  maps: { laid: () => null, music: () => false },
};

/** The mod over a campaign of the tests', every sibling stood in but those named absent; started (or its content
 *  module refused its data: `game.content.error`). */
async function over(game: FakeGame, fixture: string, ...without: (keyof typeof MODS)[]): Promise<void> {
  absent(game, ...without);
  for (const s of SIBLINGS) if (!without.includes(s)) fake(game, s, STAND[s] ?? {});
  game.addMod(`test/${fixture}`);
  await game.start();
  await game.frames(1).catch(() => {});
  for (let n = 0; n < 240 && !game.content?.error && !said(game).some((l) => /; started$/.test(l)); n++)
    await game.frames(1).catch(() => {});
}

const FILE = "npcs/keeper/dialog.json";
const keeper = () =>
  readNpcFile("npcs/keeper/npc.json", {
    format: "npc/2",
    id: "keeper",
    name: "Keeper",
    look: "Npc_Zora_002",
    age: "child",
    day: [{ map: "TestVillage", go: [0, 0, 0] }],
  } as unknown as Json);
const HELLO = { id: "hello", inquiries: ["Hello."] };
/** What the keeper's dialog of these triggers is refused for ("read" when it is not), read as the catalog reads it. */
function asked(...triggers: object[]): string {
  anchoredAtData();
  try {
    readDialogs(
      { npcs: [keeper()], quests: [] },
      () => JSON.stringify({ format: "dialog/2", id: "keeper", npc: "keeper", triggers: [...triggers, HELLO] }),
      () => true,
      () => [FILE],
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
const ok = (game: FakeGame, assert: Assert, dialogs = 1) => {
  assert.equal(game.content?.error ?? null, null);
  assert.ok(said(game).includes(`dialogs: ${dialogs} dialogs; started`), said(game).join(" | "));
  assert.deepEqual(
    said(game).filter((l) => /does not answer|fault|rror|not told/.test(l)),
    [],
  );
  assert.deepEqual(game.faults, []);
};

export default {
  "with no NPCs mod: a new character's dialog (its look) is refused by name; the new characters are not read": {
    fake: true,
    run: async (game: FakeGame, assert) => {
      await over(game, "fixture-hello", "npcs");
      assert.equal(
        String(game.content?.error ?? "")
          .replace(/^.*?(?=npcs\/)/, "")
          .replace(/ \(at DataError .*$/, ""),
        `npcs/keeper/dialog.json at npc: asks for the dialog of the NPC "keeper" (a new character's talk; one of the game's characters taken, "takes", needs no NPCs mod): the npcs mod (${MODS.npcs}) is not in this game`,
      );
      assert.deepEqual(notHere(game), [
        "npcs is not here: the new characters' talks (a character of the game's taken talks all the same) is off",
      ]);
    },
  },

  "with no quests mod: a talk with no step is made; a trigger on a quest's step is refused by name": {
    fake: true,
    run: async (game: FakeGame, assert) => {
      await over(game, "fixture-hello", "quests");
      ok(game, assert);
      assert.deepEqual(notHere(game), ["quests is not here: a quest's step done in a talk is off"]);
      assert.equal(
        asked({ id: "step", when: { step: "q/s" }, inquiries: ["Done."] }),
        `${FILE} at triggers[0].when.step: asks for the quest step "q/s": the quests mod (${MODS.quests}) is not in this game`,
      );
      assert.equal(
        asked({ id: "wait", when: { waiting: "q/s" }, inquiries: ["Not yet."] }),
        `${FILE} at triggers[0].when.waiting: asks for the quest step "q/s": the quests mod (${MODS.quests}) is not in this game`,
      );
    },
  },

  "with no minigames mod: a talk is made; a prize told in a talk is refused by name": {
    fake: true,
    run: async (game: FakeGame, assert) => {
      await over(game, "fixture-hello", "minigames");
      ok(game, assert);
      assert.deepEqual(notHere(game), [
        "minigames is not here: a round started from a talk, a prize told in one is off",
      ]);
      assert.equal(
        asked({ id: "won", when: { won: "dive", prize: 1 }, inquiries: ["Yours."] }),
        `${FILE} at triggers[0].when.won: asks for a prize of the minigame "dive" told in a talk: the minigames mod (${MODS.minigames}) is not in this game`,
      );
    },
  },

  "with no items mod: a talk that gives the game's own items is made; a tier given, held, worn or shown is refused by name":
    {
      fake: true,
      run: async (game: FakeGame, assert) => {
        await over(game, "fixture-hello", "items");
        ok(game, assert);
        assert.deepEqual(notHere(game), [
          "items is not here: a talk that gives, or asks for, an item of the campaign's is off",
        ]);
        const tier = (where: string, name: string) =>
          `${FILE} at triggers[0].${where}: asks for the tier "${name}" (an item of the game's own, Item_Bottle, needs no items mod): the items mod (${MODS.items}) is not in this game`;
        assert.equal(
          asked({
            id: "gift",
            does: { gives: [{ item: "Item_Heart" }, { rupees: 5 }] },
            when: { has: { Item_Bottle: 1 }, wearing: ["Armor_Child_Mask_Keaton"] },
            inquiries: ["Here."],
          }),
          "read",
        );
        assert.equal(
          asked({ id: "gift", does: { gives: [{ item: "ember-blade-1" }] }, inquiries: ["Here."] }),
          tier("does.gives[0].item", "ember-blade-1"),
        );
        assert.equal(
          asked({ id: "has", when: { has: { pearl: 1 } }, inquiries: ["You have it."] }),
          tier("when.has", "pearl"),
        );
        assert.equal(
          asked({ id: "worn", when: { wearing: ["tux-mask"] }, inquiries: ["Nice mask."] }),
          tier("when.wearing[0]", "tux-mask"),
        );
        assert.equal(asked({ id: "shown", when: { shown: "pearl" }, inquiries: ["Oh!"] }), tier("when.shown", "pearl"));
      },
    },

  "with no shops mod, no maps mod or no flags mod: a talk is made; each says once what is off": {
    fake: true,
    run: async (game: FakeGame, assert) => {
      await over(game, "fixture-hello", "shops", "maps", "flags");
      ok(game, assert);
      assert.deepEqual([...notHere(game)].sort(), [
        "flags is not here: keeping the campaign's flags (each reads unset, none is set) is off",
        "maps is not here: talks in the campaign's own maps (where the maps mod laid them) is off",
        "shops is not here: a keeper's sale in its talk is off",
      ]);
    },
  },

  "truly alone (no sibling at all), in a campaign with no dialog: it starts and makes no talk, no fault": {
    fake: true,
    run: async (game: FakeGame, assert) => {
      await over(game, "fixture-none", ...SIBLINGS);
      ok(game, assert, 0);
      for (const sibling of ["items", "maps", "minigames", "npcs", "quests", "shops"])
        assert.ok(
          notHere(game).some((l) => l.startsWith(`${sibling} is not here: `)),
          `${sibling}: ${notHere(game).join(" | ")}`,
        );
    },
  },
} satisfies Tests;
